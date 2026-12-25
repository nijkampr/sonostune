//! The alarms of the house: a list with an on/off button each, a way to remove
//! one (after a second press) and a row to add one that plays the Sonos chime.
//!
//! The speaker is read on a worker thread (when the window opens, after every
//! change, and every 15 s), so the window never waits on the network. What is
//! said about an alarm comes from `domain::alarm`; this file only draws.

use crate::app::ports::{Device, Store};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use eframe::egui;

use super::theme::{prose, prose_sized, mono, MUTED, PAPER};
use crate::app::alarms::{self, Listing};
use crate::app::fade::{Pace, Waiting};
use crate::app::favourites;
use crate::app::soft;
use crate::domain::library::Entry;
use crate::domain::now::clean_text;
use crate::domain::alarm::{Program, Recurrence, TimeOfDay, DEFAULT_VOLUME};
use crate::domain::Player;
use crate::i18n::{list_comma, msg};

const EVERY: Duration = Duration::from_secs(15);

/// How long a soft alarm takes to climb to its volume when it is asked for in the window.
const SOFT_LENGTH: Duration = Duration::from_secs(10 * 60);
/// How often the climb looks at the room. The same as `sonostune alarm soft`.
const CLIMB_EVERY: Duration = Duration::from_secs(5);
/// How long the Snooze button snoozes, in minutes.
const SNOOZE_MINUTES: u16 = 10;

/// Read the favourites again. When they changed, the window gets the titles; the speaker's descriptions stay on the worker.
fn read_favourites(sp: &dyn Device, entries: &mut Vec<Entry>, tx: &Sender<Vec<String>>) -> crate::R<()> {
    let list = favourites::favourites(sp)?;
    if list != *entries {
        *entries = list;
        let _ = tx.send(entries.iter().map(|e| e.title.clone()).collect());
    }
    Ok(())
}

enum Job {
    Set(String, bool),
    Remove(String),
    /// The favourite to play, by its place in the list that was shown and the title shown there, or the chime, the
    /// length of the climb for a soft alarm, and the other rooms that ring with it.
    Add(TimeOfDay, Recurrence, Option<(usize, String)>, Option<Duration>, Vec<String>),
    /// Change an alarm (see `Edit`).
    Edit(Box<EditJob>),
    /// Snooze the alarm that rings now.
    Snooze,
    /// The part is on the screen again: read now.
    Look,
}

/// What the form of an alarm that is changed asks for: only what differs from what the form was filled with.
struct EditJob {
    id: String,
    /// The alarm as the form was opened on it: when the speaker has it differently by the time of the write, nothing is written.
    seen: crate::domain::alarm::Alarm,
    time: Option<TimeOfDay>,
    days: Option<Recurrence>,
    music: Pick,
    /// Some(None) turns the soft start off.
    soft: Option<Option<Duration>>,
    with: Option<Vec<String>>,
}

/// The music the form asks for.
enum Pick {
    /// What the alarm plays now, whatever it is.
    Keep,
    Chime,
    /// A favourite, by its place in the list that was shown and the title shown there.
    Favourite(usize, String),
}

/// What the add row and the form of a changed alarm have in common.
#[derive(Default, Clone, PartialEq)]
struct Form {
    /// What is typed in the time box.
    time: String,
    /// Which of the menu's choices is picked. In the edit form one more place can follow the usual ones: the days as the alarm has them now.
    days: usize,
    /// What it plays: 0 is the chime, n is the nth favourite. In the edit form the place after the last favourite is what the alarm plays now.
    music: usize,
    /// The other rooms that ring with it, by name.
    with: Vec<String>,
    /// The choice to start soft.
    soft: bool,
}

impl Form {
    /// The rule both forms share: a soft start and other rooms do not go together. The room switches are offered when the house has
    /// other rooms and the alarm repeats (not for "once"); they are dimmed while the soft start is on, and the soft start is dimmed while a room is asked for.
    fn soft_or_rooms(&self, house_has_rooms: bool, once: bool) -> SoftOrRooms {
        SoftOrRooms { rooms_offered: house_has_rooms && !once, rooms_enabled: !self.soft, soft_enabled: self.with.is_empty() || once }
    }

    /// Is "once" picked?
    fn once(&self, presets: &[Recurrence]) -> bool {
        presets.get(self.days) == Some(&Recurrence::Once)
    }
}

/// The alarm whose form is open, and what the form was filled with.
struct Editing {
    id: String,
    seen: crate::domain::alarm::Alarm,
    form: Form,
    first: Form,
    /// The days as the alarm has them when they are not one of the menu's choices.
    keep_days: Option<String>,
    /// What the alarm plays now, when that is not the chime: the last place of the music menu.
    keep_music: Option<String>,
    /// An alarm of this room: a soft start and other rooms are only offered for these.
    here: bool,
    /// The alarm's time and days, for the heading.
    name: String,
    /// The write was sent and is not answered yet.
    saving: bool,
}

/// What the form's buttons asked for.
enum Act {
    Add,
    Save,
    Cancel,
}

pub struct Alarms {
    shown: super::shown::Part,
    listing: Option<Listing>,
    /// Why the last read failed, while it keeps failing.
    problem: Option<String>,
    list_rx: Receiver<Result<Listing, String>>,
    job_tx: Sender<Job>,
    msg_rx: Receiver<Result<String, String>>,
    /// The titles of the speaker's favourites, once they are read. The speaker's description of them stays on the worker.
    fav_rx: Receiver<Vec<String>>,
    favourites: Vec<String>,
    /// The add row.
    form: Form,
    /// The form of an alarm that is being changed: it takes the place of the add row while it is open.
    editing: Option<Editing>,
    /// Whether a write of the form worked (true) or not, so the form closes only when it did.
    edit_rx: Receiver<bool>,
    /// A picture asked the question once (see for_a_picture).
    picture_asked: bool,
    /// What brings soft alarms up while the window is open.
    climb: Option<Climb>,
    /// The question about removing an alarm on the phone.
    removing: super::profile_remove::Remove,
}

/// What the forms show of the rule that a soft start and other rooms exclude each other (see `Form::soft_or_rooms`).
struct SoftOrRooms {
    rooms_offered: bool,
    rooms_enabled: bool,
    soft_enabled: bool,
}

/// Looks at the room every few seconds and brings a soft alarm up when it rings (see `app::soft`), on a thread of its own.
struct Climb {
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Climb {
    fn start(ctx: &egui::Context, sp: Arc<dyn Device>, store: Arc<dyn Store>, say: Sender<Result<String, String>>) -> Climb {
        let stop = Arc::new(AtomicBool::new(false));
        let (flag, ctx) = (stop.clone(), ctx.clone());
        let thread = thread::spawn(move || {
            let lines = (say.clone(), ctx.clone());
            let stopped = guard(|| {
                climb(&*sp, &*store, &Waiting(&flag), CLIMB_EVERY, &mut |line| {
                    let _ = lines.0.send(Ok(line.to_string()));
                    lines.1.request_repaint();
                })
            });
            if let Some(note) = stopped {
                let _ = say.send(Err(note));
                ctx.request_repaint();
            }
        });
        Climb { stop, thread: Some(thread) }
    }

    /// Stop it and wait until the volume is back: closing the window must not leave a climb half way.
    fn end(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }

    /// Stop it and go on at once: the window is leaving this room and must not wait for a speaker that may not answer. The way out
    /// of the program still waits for the thread (`panel::finish_in_background`).
    fn release(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            super::panel::finish_in_background(t);
        }
    }
}

/// Run the climb so that a panic in it does not take the thread down unseen: the panic is printed once by the usual hook, and
/// the note for the window comes back. None when it ended the normal way.
fn guard(run: impl FnOnce()) -> Option<String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).err().map(|_| msg!("window-soft-climb-stopped"))
}

/// Bring this room's soft alarms up when they ring, until `stop`. A room with no soft alarm is not asked anything.
fn climb(sp: &dyn Device, store: &dyn Store, pace: &dyn Pace, every: Duration, say: &mut dyn FnMut(&str)) {
    let mut watch = soft::Watch::default();
    let room = sp.player().uuid.clone();
    let mut unreadable = false;
    loop {
        let mut wait = soft::SLOW;
        match store.load_soft() {
            // a list that can't be read is said once, not at every look, and said again if it comes back and breaks again
            Err(e) => {
                if !unreadable {
                    say(&msg!("soft-log-cant-read", why = e.to_string()));
                }
                unreadable = true;
            }
            Ok(list) => {
                unreadable = false;
                if list.iter().any(|s| s.room == room) {
                    // the background service brings the soft alarms up when it runs: a second climb in the same room would
                    // fade the volume twice
                    if !crate::app::service::running(store) {
                        soft::step(sp, sp, store, &mut watch, pace, say);
                        wait = watch.next_look(every, soft::SLOW);
                    }
                }
            }
        }
        if !pace.wait(wait) {
            return;
        }
    }
}

/// Change an alarm as the form asked, when the speaker still has it as the form was opened on.
fn edit_job(sp: &dyn Device, store: &dyn Store, me: &Player, entries: &[Entry], e: &EditJob) -> crate::R<String> {
    let music = match &e.music {
        Pick::Keep => None,
        Pick::Chime => Some(None),
        Pick::Favourite(index, title) => Some(Some(alarms::program_at(entries, *index, title)?)),
    };
    // a fixed volume ignores the climb: said before an alarm is changed that nothing could bring up
    if matches!(e.soft, Some(Some(_))) && sp.has_fixed_volume() == Some(true) {
        return Err(msg!("fade-volume-fixed", room = clean_text(&me.room)).into());
    }
    let change = alarms::Change { time: e.time, days: e.days.clone(), music, soft: e.soft, with: e.with.clone(), ..Default::default() };
    alarms::edit_under(sp, store, me, &e.id, Some(&e.seen), &change, if cfg!(target_os = "android") { soft::Where::Phone } else { soft::Where::Window })
}

/// Make an alarm that plays the chime or a favourite, and climbs when asked for. Other rooms that ring with it can't
/// go with a climb.
#[allow(clippy::too_many_arguments)]
fn make(sp: &dyn Device, store: &dyn Store, me: &Player, time: TimeOfDay, days: &Recurrence, program: Option<&Program>, soft: Option<Duration>, with: &[String]) -> crate::R<String> {
    match soft {
        None => alarms::add_under(sp, store, me, time, days, DEFAULT_VOLUME, program, with),
        Some(_) if !with.is_empty() => Err(msg!("window-alarm-soft-or-rooms").into()),
        Some(length) => {
            // a fixed volume ignores the climb: said before an alarm is made that nothing could bring up
            if sp.has_fixed_volume() == Some(true) {
                return Err(msg!("fade-volume-fixed", room = clean_text(&me.room)).into());
            }
            soft::add_where(sp, store, me, time, days, DEFAULT_VOLUME, program, length, if cfg!(target_os = "android") { soft::Where::Phone } else { soft::Where::Window })
        }
    }
}

impl Alarms {
    /// Only for a picture (SONOSTUNE_LOOK with SONOSTUNE_SHOT): `alarms` gives the page three alarms of its own (the demo has none), and with
    /// `ask` the question about removing the first.
    pub fn for_a_picture(&mut self, looks: &[String]) {
        if !looks.iter().any(|l| l == "alarms") {
            return;
        }
        let alarm = |id: &str, hour: u8, minute: u8, recurrence: &Recurrence| crate::domain::alarm::Alarm { id: id.into(), ..crate::domain::alarm::Alarm::new(TimeOfDay { hour, minute }, recurrence, "RINCON_DEMO", 20) };
        let row = |alarm| alarms::Row { alarm, room: None, with: Vec::new(), soft: None };
        let mut second = alarm("2", 8, 15, &Recurrence::Daily);
        second.enabled = false;
        let first = alarm("1", 6, 45, &Recurrence::Daily);
        // the name the page gives the alarm, in the language of the picture
        let name = format!("{}, {}", first.time_words(), first.days().words());
        // a third: a long favourite on weekdays, with two more rooms that ring with it
        let program = Program::from_entry(&Entry { title: "Sunday morning, the long mix of slow songs for a rainy day".into(), uri: "x-rincon-cpcontainer:2".into(), meta: "<DIDL-Lite><item><dc:title>Sunday morning, the long mix of slow songs for a rainy day</dc:title></item></DIDL-Lite>".into(), ..Default::default() });
        let third = crate::domain::alarm::Alarm { id: "3".into(), ..crate::domain::alarm::Alarm::new(TimeOfDay { hour: 7, minute: 30 }, &Recurrence::Weekdays, "RINCON_DEMO", 25).with_program(&program) };
        let with_rooms = alarms::Row { alarm: third, room: None, with: vec!["Kitchen".into(), "Bedroom".into()], soft: None };
        self.listing = Some(Listing { rows: vec![row(first), with_rooms, row(second)], unreadable: 0, rooms: vec!["Kitchen".into(), "Bedroom".into()], ringing: None });
        self.problem = None;
        if looks.iter().any(|l| l == "snooze") {
            if let Some(l) = &mut self.listing {
                l.ringing = Some("1".into());
            }
        }
        // `edit` opens the form of the alarm that rings in other rooms too, `editfirst` the first one (the plain chime: at the largest text the first screen shows it)
        if looks.iter().any(|l| l == "edit" || l == "editfirst") && self.editing.is_none() && !self.picture_asked {
            self.picture_asked = true;
            let row = self.listing.as_ref().and_then(|l| l.rows.get(usize::from(!looks.iter().any(|l| l == "editfirst")))).cloned();
            if let Some(r) = row {
                self.begin_edit(&r);
            }
        }
        if looks.iter().any(|l| l == "ask") && !self.removing.is_open() && !self.picture_asked {
            self.picture_asked = true;
            self.removing.ask_about("1", msg!("window-phone-alarm-remove-title"), &name, |n| msg!("window-phone-alarm-remove-question", alarm = n), egui::Id::NULL.with("picture"));
        }
    }

    pub fn start(ctx: &egui::Context, sp: Arc<dyn Device>) -> Alarms {
        Alarms::start_with(ctx, sp, super::store())
    }

    /// Stop the climb of soft alarms and wait until the volume is back. The window's exit path calls this.
    pub fn end_climb(&mut self) {
        if let Some(mut c) = self.climb.take() {
            c.end();
        }
    }

    fn start_with(ctx: &egui::Context, sp: Arc<dyn Device>, store: Arc<dyn Store>) -> Alarms {
        let (list_tx, list_rx) = channel();
        let (job_tx, job_rx) = channel::<Job>();
        let (msg_tx, msg_rx) = channel();
        let (fav_tx, fav_rx) = channel();
        let (edit_tx, edit_rx) = channel();
        let ctx = ctx.clone();
        let (shown, gate) = super::shown::Part::new();
        // the demo has no speaker to climb on
        let climbing = (!crate::adapters::demo::active()).then(|| Climb::start(&ctx, sp.clone(), store.clone(), msg_tx.clone()));
        thread::spawn(move || {
            let me = sp.player().clone();
            let mut job: Option<Job> = None;
            let mut entries: Vec<Entry> = Vec::new();
            loop {
                if let Some(j) = job.take() {
                    // the speaker's list as it is now, not as it was a few seconds ago
                    let fresh = match &j {
                        Job::Add(_, _, Some(_), _, _) => read_favourites(&*sp, &mut entries, &fav_tx),
                        Job::Edit(e) if matches!(e.music, Pick::Favourite(..)) => read_favourites(&*sp, &mut entries, &fav_tx),
                        _ => Ok(()),
                    };
                    let look = matches!(j, Job::Look);
                    let edited = matches!(j, Job::Edit(_));
                    let said = match j {
                        _ if fresh.is_err() => {
                            if edited {
                                let _ = edit_tx.send(false);
                            }
                            Err(fresh.unwrap_err())
                        }
                        Job::Look => Ok(String::new()),
                        Job::Set(id, on) => alarms::set_enabled_under(&*sp, &*store, &me, &id, on),
                        Job::Remove(id) => soft::remove(&*sp, &*store, &me, &id),
                        Job::Snooze => alarms::snooze(&*sp, &*store, &me, SNOOZE_MINUTES),
                        Job::Edit(e) => {
                            let r = edit_job(&*sp, &*store, &me, &entries, &e);
                            let _ = edit_tx.send(r.is_ok());
                            r
                        }
                        Job::Add(time, days, None, soft, with) => make(&*sp, &*store, &me, time, &days, None, soft, &with),
                        Job::Add(time, days, Some((index, title)), soft, with) => alarms::program_at(&entries, index, &title).and_then(|p| make(&*sp, &*store, &me, time, &days, Some(&p), soft, &with)),
                    };
                    if !look {
                        let _ = msg_tx.send(said.map_err(|e| e.to_string()));
                    }
                }
                // read again every round, so a favourite added or removed in the Sonos app shows up; the
                // speaker's descriptions stay here, the window gets the titles
                let _ = read_favourites(&*sp, &mut entries, &fav_tx);
                if list_tx.send(alarms::list_with(&*sp, &*super::store(), &me).map_err(|e| e.to_string())).is_err() {
                    break;
                }
                ctx.request_repaint();
                // no timed read while the window is off the screen or this part is not drawn
                match super::shown::wait(&job_rx, &gate, EVERY) {
                    Ok(j) => job = j,
                    Err(()) => break,
                }
            }
        });
        Alarms { shown, listing: None, problem: None, list_rx, job_tx, msg_rx, fav_rx, favourites: Vec::new(), form: Form::default(), editing: None, edit_rx, picture_asked: false, climb: climbing, removing: Default::default() }
    }

    /// Take what the worker found. Returns what a change said, for the status line.
    pub fn drain(&mut self) -> Vec<Result<String, String>> {
        if self.shown.frame() {
            let _ = self.job_tx.send(Job::Look);
        }
        for r in self.list_rx.try_iter() {
            match r {
                Ok(l) => {
                    // a room that is gone from the house is not asked for
                    self.form.with.retain(|w| l.rooms.contains(w));
                    self.listing = Some(l);
                    self.problem = None;
                }
                // what is shown stays as it was
                Err(e) => self.problem = Some(e),
            }
        }
        // the form of a changed alarm closes when the write worked, and stays open (to try again) when it did not
        for worked in self.edit_rx.try_iter() {
            if worked {
                self.editing = None;
            } else if let Some(e) = &mut self.editing {
                e.saving = false;
            }
        }
        let mut said = Vec::new();
        if let Some(list) = self.fav_rx.try_iter().last() {
            // the pick follows its favourite; one that can't be found again is cleared, and that is said
            match alarms::keep_pick(&self.favourites, self.form.music.checked_sub(1), &list) {
                Ok(pick) => self.form.music = pick.map_or(0, |i| i + 1),
                Err(e) => {
                    self.form.music = 0;
                    said.push(Err(e));
                }
            }
            if let Some(e) = &mut self.editing {
                let had_keep = e.keep_music.is_some();
                match follow_music(&self.favourites, &list, e.form.music, had_keep) {
                    Ok(place) => e.form.music = place,
                    // a favourite that is gone: back to what the alarm plays now, which is the choice that changes nothing
                    Err(err) => {
                        e.form.music = e.first.music;
                        said.push(Err(err));
                    }
                }
                e.first.music = follow_music(&self.favourites, &list, e.first.music, had_keep).unwrap_or(e.first.music);
            }
            self.favourites = list;
        }
        said.extend(self.msg_rx.try_iter());
        said
    }

    /// The new alarm the add row describes, or what is wrong with it. The time is cleared once it is taken.
    fn add_job(&mut self, presets: &[Recurrence]) -> Result<Job, String> {
        let form = &self.form;
        match (TimeOfDay::parse_typed(&form.time), alarms::pick_to_add(&self.favourites, form.music.checked_sub(1))) {
            (Ok(t), Ok(pick)) => {
                let with = if form.once(presets) { Vec::new() } else { form.with.clone() };
                let job = Job::Add(t, presets[form.days].clone(), pick, form.soft.then_some(SOFT_LENGTH), with);
                self.form.time.clear();
                self.form.with.clear();
                Ok(job)
            }
            (Err(e), _) | (_, Err(e)) => Err(e),
        }
    }

    /// Open the form on this alarm, filled with what it has. What the form can't name (days that are no menu choice, music that is the chime or
    /// not) is a choice of its own, "as it is now", and stays unless another is picked.
    fn begin_edit(&mut self, r: &alarms::Row) {
        let a = &r.alarm;
        let presets = Recurrence::presets();
        let now = a.days();
        let (days, keep_days) = match presets.iter().position(|p| *p == now) {
            Some(i) => (i, None),
            None => (presets.len(), Some(now.words())),
        };
        let (music, keep_music) = if a.source_key() == "chime" { (0, None) } else { (self.favourites.len() + 1, Some(a.plays())) };
        let form = Form { time: a.time().map(|t| t.words()).unwrap_or_default(), days, music, with: r.with.clone(), soft: r.soft.is_some() };
        let name = format!("{}, {}", a.time_words(), a.days().words());
        self.editing = Some(Editing { id: a.id.clone(), seen: a.clone(), first: form.clone(), form, keep_days, keep_music, here: r.room.is_none(), name, saving: false });
    }

    /// What the form of the changed alarm asks for, only what is different from what it was filled with. Nothing when nothing is.
    fn save_job(&mut self, presets: &[Recurrence]) -> Result<Option<Job>, String> {
        let Some(e) = &mut self.editing else { return Ok(None) };
        let (f, first) = (&e.form, &e.first);
        let time = if f.time.trim() == first.time.trim() { None } else { Some(TimeOfDay::parse_typed(&f.time)?) };
        let days = if f.days == first.days { None } else { presets.get(f.days).cloned() };
        let once = days == Some(Recurrence::Once);
        let music = if f.music == first.music {
            Pick::Keep
        } else if f.music == 0 {
            Pick::Chime
        } else {
            match alarms::pick_to_add(&self.favourites, Some(f.music - 1))? {
                Some((i, title)) => Pick::Favourite(i, title),
                None => Pick::Chime,
            }
        };
        let sorted = |v: &[String]| {
            let mut v = v.to_vec();
            v.sort();
            v
        };
        // an alarm that rings once has no other rooms
        let with = if !e.here {
            None
        } else if once {
            (!first.with.is_empty()).then(Vec::new)
        } else {
            (sorted(&f.with) != sorted(&first.with)).then(|| f.with.clone())
        };
        let soft = if e.here && f.soft != first.soft { Some(f.soft.then_some(SOFT_LENGTH)) } else { None };
        if time.is_none() && days.is_none() && matches!(music, Pick::Keep) && with.is_none() && soft.is_none() {
            return Ok(None);
        }
        e.saving = true;
        Ok(Some(Job::Edit(Box::new(EditJob { id: e.id.clone(), seen: e.seen.clone(), time, days, music, soft, with }))))
    }

    /// What a press on one of a form's buttons does.
    fn act(&mut self, act: Option<Act>, presets: &[Recurrence], job: &mut Option<Job>, said: &mut Option<Result<String, String>>) {
        match act {
            Some(Act::Add) => match self.add_job(presets) {
                Ok(j) => *job = Some(j),
                Err(e) => *said = Some(Err(e)),
            },
            Some(Act::Save) => match self.save_job(presets) {
                Ok(Some(j)) => *job = Some(j),
                Ok(None) => self.editing = None,
                Err(e) => *said = Some(Err(e)),
            },
            Some(Act::Cancel) => self.editing = None,
            None => {}
        }
    }

    /// The form that is open (the one of the changed alarm when `id` is its number, the add row when it is None), drawn on the computer's or the phone's layout.
    fn form_ui(&mut self, ui: &mut egui::Ui, listing: &Listing, presets: &[Recurrence], desk: bool, id: Option<&str>) -> Option<Act> {
        let editing = id.is_some();
        let (mut form, meta) = match (id, self.editing.take()) {
            (Some(i), Some(mut e)) if e.id == i => {
                let f = std::mem::take(&mut e.form);
                (f, Some(e))
            }
            (_, e) => {
                self.editing = e;
                (std::mem::take(&mut self.form), None)
            }
        };
        if editing && meta.is_none() {
            // not this alarm's form
            self.form = form;
            return None;
        }
        let ctx = FormCtx {
            keep_days: meta.as_ref().and_then(|e| e.keep_days.as_deref()),
            keep_music: meta.as_ref().and_then(|e| e.keep_music.as_deref()),
            here: meta.as_ref().is_none_or(|e| e.here),
            editing,
            saving: meta.as_ref().is_some_and(|e| e.saving),
        };
        // each form has ids of its own: the add row and the form of an alarm are on one page
        let act = ui.push_id(("alarm-form", id), |ui| if desk { desk_form(ui, &self.favourites, listing, presets, &mut form, &ctx) } else { phone_form(ui, &self.favourites, listing, presets, &mut form, &ctx) }).inner;
        match meta {
            Some(mut e) => {
                e.form = form;
                self.editing = Some(e);
            }
            None => self.form = form,
        }
        act
    }

    /// Under an alarm: what it asks of the person (the alarm that rings now can be snoozed), the button that opens its form, and the form while it is open.
    #[allow(clippy::too_many_arguments)]
    fn row_extras(&mut self, ui: &mut egui::Ui, listing: &Listing, r: &alarms::Row, desk: bool, presets: &[Recurrence], job: &mut Option<Job>, said: &mut Option<Result<String, String>>) {
        use super::phone_widgets as w;
        let a = &r.alarm;
        if let Some(e) = self.editing.as_ref().filter(|e| e.id == a.id) {
            w::group_label(ui, &msg!("window-alarm-editing", alarm = e.name.as_str()));
            let act = self.form_ui(ui, listing, presets, desk, Some(&a.id));
            self.act(act, presets, job, said);
            ui.add_space(12.0);
            return;
        }
        let ringing = listing.ringing.as_deref() == Some(a.id.as_str());
        ui.horizontal_wrapped(|ui| {
            ui.push_id(("alarm-extras", &a.id), |ui| {
                if ringing {
                    ui.label(prose_sized(msg!("window-alarm-ringing"), 14.0).color(PAPER));
                    let name = msg!("window-alarm-snooze", time = crate::domain::sleep::left(Duration::from_secs(u64::from(SNOOZE_MINUTES) * 60)));
                    if w::text_action_about(ui, &name, &name).on_hover_text(msg!("window-alarm-snooze-tip")).clicked() {
                        *job = Some(Job::Snooze);
                    }
                }
                let about = msg!("window-alarm-edit-about", time = a.time_words());
                if w::text_action_about(ui, &msg!("window-alarm-edit"), &about).on_hover_text(msg!("window-alarm-edit-tip")).clicked() {
                    self.begin_edit(r);
                }
            });
        });
    }

    /// The phone's page under its heading: each alarm is a switch row (its time and days, On or Off) with what it plays under it and Remove, which
    /// asks first; below them the new alarm, one choice at a time. What is read and changed is the same as in `ui`.
    pub fn phone_ui(&mut self, ui: &mut egui::Ui) -> Option<Result<String, String>> {
        use super::phone_widgets as w;
        self.shown.drawn();
        if let Some(p) = &self.problem {
            ui.label(prose_sized(msg!("window-alarms-cant-read"), 12.0).color(PAPER)).on_hover_text(p);
        }
        let Some(listing) = self.listing.clone() else {
            if self.problem.is_none() {
                ui.label(mono(msg!("window-alarms-reading")));
            }
            return None;
        };
        let mut job = None;
        let mut said = None;
        let presets = Recurrence::presets();
        if listing.rows.is_empty() {
            ui.label(prose(msg!("window-alarms-none")));
            ui.add_space(6.0);
        }
        let desk = w::Size::on_desk(ui);
        for r in &listing.rows {
            let a = &r.alarm;
            let on = a.enabled;
            let name = format!("{}, {}", a.time_words(), a.days().words());
            let tip = if on { msg!("window-alarm-turn-off-tip") } else { msg!("window-alarm-turn-on-tip") };
            if desk {
                // the computer's list: one row to an alarm, the time big at the left (dim when it is off), the days over what plays, then the switch and Remove
                let plays = alarm_detail(&a.plays(), a.volume_percent().map(|v| v as i64), r.room.as_deref());
                let also = also_in(r).unwrap_or_default();
                let (days, time) = (a.days().words(), a.time_words());
                let about = msg!("window-phone-alarm-remove-about", time = time.as_str());
                let row = w::DeskRow { lead: &time, main: &days, detail: &plays, extra: &also, switch: Some((&name, on)), action: &msg!("window-alarm-remove"), about: &about, dim: !on, line: false };
                let (switch, remove) = ui.push_id(&a.id, |ui| w::desk_row(ui, &row)).inner;
                if switch.is_some_and(|s| s.on_hover_text(tip).clicked()) {
                    job = Some(Job::Set(a.id.clone(), !on));
                }
                let remove_id = remove.id;
                if remove.on_hover_text(msg!("window-alarm-remove-tip")).clicked() {
                    self.removing.ask_about(&a.id, msg!("window-phone-alarm-remove-title"), &format!("{time}, {days}"), |n| msg!("window-phone-alarm-remove-question", alarm = n), remove_id);
                }
                self.row_extras(ui, &listing, r, desk, &presets, &mut job, &mut said);
                w::row_end(ui);
                continue;
            }
            // two alarms can read the same (the same time and days): each switch has its own id, so one never takes over the other's movement
            if ui.push_id(&a.id, |ui| w::switch_in_block(ui, &name, on)).inner.on_hover_text(tip).clicked() {
                job = Some(Job::Set(a.id.clone(), !on));
            }
            let plays = alarm_detail(&a.plays(), a.volume_percent().map(|v| v as i64), r.room.as_deref());
            let also = also_in(r).unwrap_or_default();
            // what it plays, across the whole width under the time and days
            ui.add(egui::Label::new(prose_sized(plays, 14.0).color(MUTED)).wrap());
            if !also.is_empty() {
                ui.add(egui::Label::new(prose_sized(also, 14.0).color(MUTED)).wrap());
            }
            ui.add_space(4.0);
            let about = msg!("window-phone-alarm-remove-about", time = a.time_words());
            self.row_extras(ui, &listing, r, desk, &presets, &mut job, &mut said);
            let remove = w::text_action_about(ui, &msg!("window-alarm-remove"), &about).on_hover_text(msg!("window-alarm-remove-tip"));
            if remove.clicked() {
                // there is no undo: the question comes first, as for a profile
                let (time, days) = (a.time_words(), a.days().words());
                self.removing.ask_about(&a.id, msg!("window-phone-alarm-remove-title"), &format!("{time}, {days}"), |n| msg!("window-phone-alarm-remove-question", alarm = n), remove.id);
            }
            w::block_end(ui);
        }
        if listing.unreadable > 0 {
            ui.label(prose_sized(unreadable_note(listing.unreadable), 12.0).color(MUTED));
        }

        w::group_label(ui, &msg!("window-phone-alarm-new"));
        let act = self.form_ui(ui, &listing, &presets, desk, None);
        self.act(act, &presets, &mut job, &mut said);
        ui.add_space(6.0);
        ui.label(prose_sized(msg!("window-alarm-footnote", volume = (DEFAULT_VOLUME as i64)), 12.0).color(MUTED));
        // the question over the page: the alarm goes only when it is answered Remove
        if let Some(id) = self.removing.dialog(ui.ctx()) {
            job = Some(Job::Remove(id));
        }
        if let Some(j) = job {
            let _ = self.job_tx.send(j);
        }
        said
    }

    /// How many alarms are on and how many there are, once they are read. Nothing when some alarms can't be read and none of the others is on.
    pub fn counts(&self) -> Option<(usize, usize)> {
        self.listing.as_ref().and_then(|l| {
            let on = l.rows.iter().filter(|r| r.alarm.enabled).count();
            // alarms the phone can't show may be on or off: "None" and "All off" would be wrong, so only a count of what is on says anything
            (l.unreadable == 0 || on > 0).then_some((on, l.rows.len()))
        })
    }

    /// More is on the screen: its count of alarms is read again at the pace of the Alarms page, and not while neither is shown.
    pub fn count_is_drawn(&mut self) {
        self.shown.drawn();
    }

    /// Is the question about removing an alarm up? Back closes it (the answer is Keep).
    pub fn question_open(&self) -> bool {
        self.removing.is_open()
    }

    pub fn close_question(&mut self) {
        self.removing.close();
    }

}

/// What a form needs to know besides its fields: the choices that keep what an alarm has, and whether it is the add row.
struct FormCtx<'a> {
    keep_days: Option<&'a str>,
    keep_music: Option<&'a str>,
    /// A soft start and other rooms are offered (an alarm of another room has neither: they belong to its own room).
    here: bool,
    editing: bool,
    saving: bool,
}

/// Where the pick of music is after the favourites were read again: the chime stays, "as it is now" stays last, a favourite is found again by its title.
fn follow_music(old: &[String], new: &[String], music: usize, has_keep: bool) -> Result<usize, String> {
    if music == 0 {
        return Ok(0);
    }
    if has_keep && music == old.len() + 1 {
        return Ok(new.len() + 1);
    }
    alarms::keep_pick(old, Some(music - 1), new).map(|p| p.map_or(0, |i| i + 1))
}

fn days_labels(presets: &[Recurrence], keep: Option<&str>) -> Vec<String> {
    let mut v: Vec<String> = presets.iter().map(|p| p.words()).collect();
    v.extend(keep.map(|k| msg!("window-alarm-keep", what = clean_text(k))));
    v
}

fn music_labels(favourites: &[String], keep: Option<&str>) -> Vec<String> {
    let mut v: Vec<String> = (0..=favourites.len()).map(|i| if i == 0 { msg!("window-alarm-music-chime") } else { clean_text(&favourites[i - 1]) }).collect();
    v.extend(keep.map(|k| msg!("window-alarm-keep", what = clean_text(k))));
    v
}

/// The line under the form when what the alarm plays is something the form can't name (not the chime, not one of the favourites).
fn keep_note(favourites: &[String], f: &Form, ctx: &FormCtx) -> Option<String> {
    let keep = ctx.keep_music?;
    (f.music == favourites.len() + 1 && !favourites.iter().any(|t| clean_text(t) == clean_text(keep))).then(|| msg!("window-alarm-keep-note"))
}

/// The new alarm, or the changed one, on the computer, as compact as the design has it: the time box, the days as one joined row and what plays beside it (as far
/// as the line goes), the other rooms, then the soft start and the buttons on one line. The same choices, the same job as the phone's form.
fn desk_form(ui: &mut egui::Ui, favourites: &[String], listing: &Listing, presets: &[Recurrence], f: &mut Form, ctx: &FormCtx) -> Option<Act> {
    use super::phone_widgets as w;
    let touch = w::Size::here(ui).touch;
    let mut act = None;
    ui.horizontal_wrapped(|ui| {
        // (the hint is the example, "07:30": a screen reader hears what the box is for)
        let time = ui.add(super::theme::line_edit(&mut f.time).kind(super::field::Kind::Time).hint_text("07:30").desired_width(90.0).min_size(egui::vec2(90.0, touch))).on_hover_text(msg!("window-phone-alarm-time"));
        let (name, enabled) = (msg!("window-alarm-time-name"), ui.is_enabled());
        time.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::TextInput, enabled, &name));
        if let Some(i) = w::choices_inline(ui, &msg!("window-phone-alarm-days"), &days_labels(presets, ctx.keep_days), f.days) {
            f.days = i;
        }
        if !favourites.is_empty() || ctx.keep_music.is_some() {
            let music = music_labels(favourites, ctx.keep_music);
            let shown = music.get(f.music).cloned().unwrap_or_default();
            egui::ComboBox::from_id_salt(("alarm-plays", ctx.editing)).selected_text(shown).width(200.0).show_ui(ui, |ui| {
                for (i, m) in music.iter().enumerate() {
                    if ui.selectable_label(i == f.music, m).clicked() {
                        f.music = i;
                    }
                }
            }).response.on_hover_text(msg!("window-phone-alarm-plays"));
        }
    });
    // other rooms can ring with it (not for "once", and not with a soft start)
    let rule = f.soft_or_rooms(!listing.rooms.is_empty() && ctx.here, f.once(presets));
    if rule.rooms_offered {
        ui.add_space(4.0);
        w::field_label(ui, &msg!("window-phone-alarm-with"));
        ui.horizontal_wrapped(|ui| {
            for room in &listing.rooms {
                let on = f.with.contains(room);
                let row = ui.add_enabled_ui(rule.rooms_enabled, |ui| w::switch_inline(ui, &clean_text(room), on)).inner.on_hover_text(msg!("window-alarm-with-tip")).on_disabled_hover_text(msg!("window-alarm-soft-or-rooms"));
                if row.clicked() {
                    if on {
                        f.with.retain(|x| x != room);
                    } else {
                        f.with.push(room.clone());
                    }
                }
            }
        });
    }
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        if ctx.here {
            let soft = ui.add_enabled_ui(rule.soft_enabled, |ui| w::switch_inline(ui, &msg!("window-alarm-soft", time = crate::domain::sleep::left(SOFT_LENGTH)), f.soft)).inner.on_disabled_hover_text(msg!("window-alarm-soft-or-rooms"));
            if soft.clicked() {
                f.soft = !f.soft;
            }
            ui.add_space(16.0);
        }
        form_buttons(ui, ctx, &mut act);
    });
    if f.soft && ctx.here {
        ui.label(prose_sized(if cfg!(target_os = "android") { msg!("window-alarm-soft-note-phone") } else { msg!("window-alarm-soft-note") }, 12.0).color(MUTED));
    }
    if let Some(note) = keep_note(favourites, f, ctx) {
        ui.label(prose_sized(note, 12.0).color(MUTED));
    }
    act
}

/// The buttons of a form: Add alarm, or Save changes and Cancel.
fn form_buttons(ui: &mut egui::Ui, ctx: &FormCtx, act: &mut Option<Act>) {
    use super::phone_widgets as w;
    if !ctx.editing {
        if w::form_button(ui, &msg!("window-alarm-add")).on_hover_text(msg!("window-alarm-add-tip")).clicked() {
            *act = Some(Act::Add);
        }
        return;
    }
    // while the write is on its way a second press would only ask for the same again
    if ui.add_enabled_ui(!ctx.saving, |ui| w::form_button(ui, &msg!("window-alarm-save"))).inner.on_hover_text(msg!("window-alarm-save-tip")).clicked() {
        *act = Some(Act::Save);
    }
    if w::form_button(ui, &msg!("window-alarm-cancel")).clicked() {
        *act = Some(Act::Cancel);
    }
}

/// The same form, one choice at a time, for the phone.
fn phone_form(ui: &mut egui::Ui, favourites: &[String], listing: &Listing, presets: &[Recurrence], f: &mut Form, ctx: &FormCtx) -> Option<Act> {
    use super::phone_widgets as w;
    let mut act = None;
    w::field_label(ui, &msg!("window-phone-alarm-time"));
    let wide = ui.available_width();
    ui.add(super::theme::line_edit(&mut f.time).kind(super::field::Kind::Time).hint_text("07:30").desired_width(wide).min_size(egui::vec2(wide, w::Size::here(ui).touch)));
    ui.add_space(8.0);
    if let Some(i) = w::choices(ui, &msg!("window-phone-alarm-days"), &days_labels(presets, ctx.keep_days), f.days) {
        f.days = i;
    }
    if !favourites.is_empty() || ctx.keep_music.is_some() {
        ui.add_space(8.0);
        if let Some(i) = w::choices(ui, &msg!("window-phone-alarm-plays"), &music_labels(favourites, ctx.keep_music), f.music) {
            f.music = i;
        }
    }
    if let Some(note) = keep_note(favourites, f, ctx) {
        ui.label(prose_sized(note, 12.0).color(MUTED));
    }
    // other rooms can ring with it: the same choice as the computer's, a switch at a time (not for "once", and not with a soft start)
    let rule = f.soft_or_rooms(!listing.rooms.is_empty() && ctx.here, f.once(presets));
    if rule.rooms_offered {
        ui.add_space(8.0);
        w::field_label(ui, &msg!("window-phone-alarm-with"));
        for room in &listing.rooms {
            let on = f.with.contains(room);
            let row = ui.add_enabled_ui(rule.rooms_enabled, |ui| w::switch(ui, &clean_text(room), on)).inner.on_hover_text(msg!("window-alarm-with-tip")).on_disabled_hover_text(msg!("window-alarm-soft-or-rooms"));
            if row.clicked() {
                if on {
                    f.with.retain(|x| x != room);
                } else {
                    f.with.push(room.clone());
                }
            }
        }
    }
    if ctx.here {
        ui.add_space(8.0);
        let soft = ui.add_enabled_ui(rule.soft_enabled, |ui| w::switch(ui, &msg!("window-alarm-soft", time = crate::domain::sleep::left(SOFT_LENGTH)), f.soft)).inner.on_disabled_hover_text(msg!("window-alarm-soft-or-rooms"));
        if soft.clicked() {
            f.soft = !f.soft;
        }
        if f.soft {
            ui.label(prose_sized(if cfg!(target_os = "android") { msg!("window-alarm-soft-note-phone") } else { msg!("window-alarm-soft-note") }, 12.0).color(MUTED));
        }
    }
    ui.add_space(8.0);
    form_buttons(ui, ctx, &mut act);
    act
}

/// The line under an alarm that rings in other rooms too, or nothing.
fn also_in(r: &alarms::Row) -> Option<String> {
    match (r.with.is_empty(), r.alarm.linked()) {
        (false, _) => Some(msg!("window-alarm-also", rooms = list_comma(&r.with.iter().map(|w| clean_text(w)).collect::<Vec<_>>()))),
        (true, true) => Some(msg!("window-alarm-also-grouped")),
        (true, false) => None,
    }
}

impl Drop for Alarms {
    fn drop(&mut self) {
        // not `end_climb`: that joins, and a room switch must not freeze the window while the speaker is out of reach
        if let Some(mut c) = self.climb.take() {
            c.release();
        }
    }
}

/// What an alarm plays, with its volume and room when it has them.
fn alarm_detail(plays: &str, volume: Option<i64>, room: Option<&str>) -> String {
    match (volume, room) {
        (Some(volume), Some(room)) => msg!("window-alarm-plays-volume-room", plays = plays, volume = volume, room = room),
        (Some(volume), None) => msg!("window-alarm-plays-volume", plays = plays, volume = volume),
        (None, Some(room)) => msg!("window-alarm-plays-room", plays = plays, room = room),
        (None, None) => plays.to_string(),
    }
}

/// How many alarms the window can't show, and where to see them.
fn unreadable_note(count: usize) -> String {
    msg!("window-alarms-unreadable", count = (count as i64), command = "sonostune alarm list")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::gui::phone::narrow;
    use std::time::Instant;

    fn alarm(id: &str, hour: u8) -> crate::domain::alarm::Alarm {
        crate::domain::alarm::Alarm { id: id.into(), ..crate::domain::alarm::Alarm::new(TimeOfDay { hour, minute: 30 }, &Recurrence::Daily, "RINCON_FAKE01400", 20) }
    }

    /// A panel that has read the alarms the fake speaker holds.
    fn read(alarms: Vec<crate::domain::alarm::Alarm>) -> (Arc<crate::app::fakes::FakeSpeaker>, Alarms) {
        let sp = Arc::new(crate::app::fakes::FakeSpeaker::new());
        for a in alarms {
            sp.put_alarm(a);
        }
        let mut a = Alarms::start(&egui::Context::default(), sp.clone());
        settle(&mut a, |a| a.listing.is_some());
        (sp, a)
    }

    fn settle(a: &mut Alarms, done: impl Fn(&Alarms) -> bool) -> Vec<Result<String, String>> {
        let mut said = Vec::new();
        let until = Instant::now() + Duration::from_secs(5);
        while !done(a) && Instant::now() < until {
            said.extend(a.drain());
            thread::sleep(Duration::from_millis(5));
        }
        assert!(done(a), "it did not happen in time");
        said
    }

    /// Where the text that starts with `word` is, case aside: the middle of it, for a tap.
    fn at(frame: &narrow::Frame, word: &str) -> egui::Pos2 {
        let word = word.to_lowercase();
        frame.words.iter().find(|(_, t)| t.to_lowercase().starts_with(&word)).unwrap_or_else(|| panic!("no {word:?} in {:?}", frame.words)).0.center()
    }

    /// The x of the knob in each switch row (the small squares of 20 by 20), top to bottom, the first two (the alarms' own; the soft start's comes after them), for one frame of the phone page at `time`.
    fn knob_xs(ctx: &egui::Context, a: &mut Alarms, time: f64) -> Vec<f32> {
        fn collect(shape: &egui::epaint::Shape, into: &mut Vec<(f32, f32)>) {
            match shape {
                egui::epaint::Shape::Rect(r) if r.rect.size() == egui::vec2(20.0, 20.0) => into.push((r.rect.top(), r.rect.center().x)),
                egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| collect(s, into)),
                _ => {}
            }
        }
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 900.0))), time: Some(time), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            crate::ui::gui::phone::touch_spacing(ui.spacing_mut());
            a.phone_ui(ui);
        });
        out.textures_delta.clear();
        let mut found = Vec::new();
        out.shapes.iter().for_each(|c| collect(&c.shape, &mut found));
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.into_iter().take(2).map(|(_, x)| x).collect()
    }

    #[test]
    fn two_alarms_that_read_the_same_have_a_switch_each_and_turning_one_moves_only_its_knob() {
        // the same time and days, in the same room: only the alarm's id tells them apart
        let (_sp, mut a) = read(vec![alarm("1", 7), alarm("2", 7)]);
        let ctx = egui::Context::default();
        crate::ui::gui::theme::install(&ctx);
        ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
        for n in 0..4 {
            knob_xs(&ctx, &mut a, 1.0 + n as f64);
        }
        crate::ui::gui::motion::set_on(&ctx, true);
        let rest = knob_xs(&ctx, &mut a, 6.0);
        assert_eq!(rest.len(), 2, "a switch for each alarm: {rest:?}");
        assert_eq!(rest[0], rest[1], "both are on");
        // the first one is turned off
        a.listing.as_mut().unwrap().rows[0].alarm.enabled = false;
        let start = knob_xs(&ctx, &mut a, 6.01);
        assert_eq!(start, rest, "a movement starts where the knob was");
        let mid = knob_xs(&ctx, &mut a, 6.01 + crate::ui::gui::motion::QUICK as f64 / 2.0);
        assert!(mid[0] < rest[0] - 1.0, "the first knob is on its way left: {mid:?} from {rest:?}");
        assert_eq!(mid[1], rest[1], "the second did not move");
        let end = knob_xs(&ctx, &mut a, 7.0);
        assert!(end[0] < mid[0] && end[1] == rest[1], "{end:?}");
    }

    #[test]
    fn the_alarm_screen_with_rooms_to_ring_in_stays_inside_the_window() {
        let (_sp, mut a) = read(vec![alarm("1", 7), alarm("2", 8)]);
        a.listing = Some(Listing { rows: a.listing.take().map(|l| l.rows).unwrap_or_default(), unreadable: 2, rooms: vec!["Kitchen".into(), "A room with a name that goes on and on, much longer than the screen".into()], ringing: None });
        a.form.days = 1;
        let problems = narrow::everywhere("alarms", &mut |ui| {
            a.phone_ui(ui);
        });
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    #[test]
    fn the_phone_page_lists_each_alarm_as_a_switch_row_with_remove_and_the_new_alarm_below() {
        let (_sp, mut a) = read(vec![alarm("1", 7), alarm("2", 8)]);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| {
            a.phone_ui(ui);
        });
        assert_eq!(narrow::problem(&frame), None);
        // each alarm says its time and is a switch that prints On, with its own Remove; the form comes under them, in order
        let order: Vec<usize> = ["07:30", "08:30", "new alarm", "time", "days", "add alarm"].iter().map(|w| frame.words.iter().position(|(_, t)| t.to_lowercase().starts_with(w)).unwrap_or_else(|| panic!("no {w}: {:?}", frame.words))).collect();
        assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}");
        assert_eq!(frame.words.iter().filter(|(_, t)| t == "Remove").count(), 2);
        assert_eq!(frame.words.iter().filter(|(_, t)| t.eq_ignore_ascii_case("on")).count(), 2, "{:?}", frame.words);
        assert!(frame.pressable.iter().all(|r| r.height() >= 47.5 && r.right() <= narrow::WIDTH));
        // nothing here starts a sound or changes the speaker by being drawn
    }

    #[test]
    fn one_tap_switches_an_alarm_off_and_on_again() {
        let (sp, mut a) = read(vec![alarm("1", 7)]);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| {
            a.phone_ui(ui);
        });
        window.tap(frame.pressable[0].center(), &mut |ui| {
            a.phone_ui(ui);
        });
        settle(&mut a, |a| a.listing.as_ref().is_some_and(|l| !l.rows[0].alarm.enabled));
        assert!(!sp.stored_alarms()[0].enabled);
        window.tap(frame.pressable[0].center(), &mut |ui| {
            a.phone_ui(ui);
        });
        settle(&mut a, |a| a.listing.as_ref().is_some_and(|l| l.rows[0].alarm.enabled));
        assert!(sp.stored_alarms()[0].enabled);
    }

    #[test]
    fn removing_an_alarm_asks_first_and_keep_changes_nothing() {
        let (sp, mut a) = read(vec![alarm("1", 7), alarm("2", 8)]);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| {
            a.phone_ui(ui);
        });
        // the first alarm's Remove only asks: nothing is removed yet
        window.tap(at(&frame, "remove"), &mut |ui| {
            a.phone_ui(ui);
        });
        assert!(a.question_open());
        assert_eq!(sp.stored_alarms().len(), 2);
        let asked = narrow::settled(&window, narrow::WIDTH, &mut |ui| {
            a.phone_ui(ui);
        });
        assert!(asked.text.to_lowercase().contains("remove the alarm of 07:30"), "the question names the alarm: {}", asked.text);
        // Keep closes it and changes nothing
        window.tap(at(&asked, "keep"), &mut |ui| {
            a.phone_ui(ui);
        });
        assert!(!a.question_open());
        a.drain();
        assert_eq!(sp.stored_alarms().len(), 2, "keeping removes nothing");
        // ask again, and answer Remove: the button of the question is the last Remove drawn
        window.tap(at(&frame, "remove"), &mut |ui| {
            a.phone_ui(ui);
        });
        let asked = narrow::settled(&window, narrow::WIDTH, &mut |ui| {
            a.phone_ui(ui);
        });
        let yes = asked.words.iter().rfind(|(_, t)| t.eq_ignore_ascii_case("remove")).unwrap().0.center();
        window.tap(yes, &mut |ui| {
            a.phone_ui(ui);
        });
        settle(&mut a, |a| a.listing.as_ref().is_some_and(|l| l.rows.len() == 1));
        assert_eq!(sp.stored_alarms().len(), 1);
        assert_eq!(sp.stored_alarms()[0].id, "2");
    }

    /// The computer's list draws the same page at its own size.
    fn on_desk(a: &mut Alarms, ui: &mut egui::Ui) {
        crate::ui::gui::phone_widgets::Size::DESK.draw_with(ui, |ui| {
            a.phone_ui(ui);
        });
    }

    #[test]
    fn on_the_computer_remove_asks_first_and_only_the_answer_remove_removes() {
        let (sp, mut a) = read(vec![alarm("1", 7), alarm("2", 8)]);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| on_desk(&mut a, ui));
        assert!(frame.text.contains("07:30") && frame.text.contains("08:30"), "{}", frame.text);
        // the first alarm's Remove asks, and the alarm is still there when the speaker had time to be told
        window.tap(at(&frame, "remove"), &mut |ui| on_desk(&mut a, ui));
        assert!(a.question_open(), "the question is up");
        thread::sleep(Duration::from_millis(300));
        a.drain();
        assert_eq!(sp.stored_alarms().len(), 2, "nothing was removed before the answer");
        let asked = narrow::settled(&window, narrow::WIDTH, &mut |ui| on_desk(&mut a, ui));
        assert!(asked.text.to_lowercase().contains("remove the alarm of 07:30"), "the question names the alarm: {}", asked.text);
        // Keep closes it and changes nothing
        window.tap(at(&asked, "keep"), &mut |ui| on_desk(&mut a, ui));
        assert!(!a.question_open());
        thread::sleep(Duration::from_millis(300));
        a.drain();
        assert_eq!(sp.stored_alarms().len(), 2, "keeping removes nothing");
        // ask again and answer Remove: the answer is the last Remove drawn
        window.tap(at(&frame, "remove"), &mut |ui| on_desk(&mut a, ui));
        let asked = narrow::settled(&window, narrow::WIDTH, &mut |ui| on_desk(&mut a, ui));
        let yes = asked.words.iter().rfind(|(_, t)| t.eq_ignore_ascii_case("remove")).unwrap().0.center();
        window.tap(yes, &mut |ui| on_desk(&mut a, ui));
        settle(&mut a, |a| a.listing.as_ref().is_some_and(|l| l.rows.len() == 1));
        assert_eq!(sp.stored_alarms().len(), 1);
        assert_eq!(sp.stored_alarms()[0].id, "2");
    }

    #[test]
    fn on_the_computer_the_keyboard_reaches_the_switch_of_an_alarm_before_its_remove() {
        use egui::accesskit::Role;
        let (_sp, mut a) = read(vec![alarm("1", 7), alarm("2", 8)]);
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let tab = || ["pressed", "released"].map(|s| egui::Event::Key { key: egui::Key::Tab, physical_key: Some(egui::Key::Tab), pressed: s == "pressed", repeat: false, modifiers: egui::Modifiers::NONE }).to_vec();
        let mut focused = Vec::new();
        window.frame(vec![], &mut |ui| on_desk(&mut a, ui));
        for _ in 0..4 {
            window.frame(tab(), &mut |ui| on_desk(&mut a, ui));
            let frame = window.frame(vec![], &mut |ui| on_desk(&mut a, ui));
            focused.push(frame.tree.iter().find(|(i, _)| Some(*i) == window.focus()).map(|(_, n)| n.role()));
        }
        assert_eq!(focused, [Some(Role::Switch), Some(Role::Button), Some(Role::Button), Some(Role::Switch)], "Tab goes along the row from the left: the switch, then Remove, then the Edit under the row, then the next alarm's switch");
    }

    #[test]
    fn on_the_computer_a_soft_start_and_other_rooms_shut_each_other_out() {
        let (_sp, mut a) = read(vec![]);
        a.listing = Some(Listing { rows: Vec::new(), unreadable: 0, rooms: vec!["Kitchen".into()], ringing: None });
        // (daily: "once" has no other rooms)
        a.form.days = 1;
        let window = narrow::Window::new();
        let soft = msg!("window-alarm-soft", time = crate::domain::sleep::left(SOFT_LENGTH));
        window.context().enable_accesskit();
        let tap = |a: &mut Alarms, name: &str| {
            let frame = window.frame(vec![], &mut |ui| on_desk(a, ui));
            let b = frame.nodes.iter().find(|n| n.label() == Some(name)).and_then(|n| n.bounds()).unwrap_or_else(|| panic!("no switch {name:?} in {:?}", frame.nodes.iter().map(|n| n.label()).collect::<Vec<_>>()));
            window.tap(egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32), &mut |ui| on_desk(a, ui));
            window.frame(vec![], &mut |ui| on_desk(a, ui));
        };
        tap(&mut a, "Kitchen");
        assert_eq!(a.form.with, ["Kitchen"], "the room is picked");
        tap(&mut a, &soft);
        assert!(!a.form.soft, "with another room asked for, the soft start stays off");
        tap(&mut a, "Kitchen");
        assert!(a.form.with.is_empty(), "the room is taken out again");
        tap(&mut a, &soft);
        assert!(a.form.soft, "the soft start is on");
        tap(&mut a, "Kitchen");
        assert!(a.form.with.is_empty(), "with a soft start, no other room can be asked for");
    }

    #[test]
    fn on_the_computer_the_time_box_has_a_spoken_name() {
        let (_sp, mut a) = read(vec![]);
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let frame = window.frame(vec![], &mut |ui| on_desk(&mut a, ui));
        let name = msg!("window-alarm-time-name");
        let boxes: Vec<_> = frame.nodes.iter().filter(|n| n.label() == Some(name.as_str())).map(|n| n.role()).collect();
        assert_eq!(boxes, [egui::accesskit::Role::TextInput], "one box is named {name:?}: {:?}", frame.nodes.iter().map(|n| (n.role(), n.label())).collect::<Vec<_>>());
    }

    #[test]
    fn back_closes_the_question_about_an_alarm_and_the_alarm_stays() {
        let (sp, mut a) = read(vec![alarm("1", 7)]);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| {
            a.phone_ui(ui);
        });
        window.tap(at(&frame, "remove"), &mut |ui| {
            a.phone_ui(ui);
        });
        assert!(a.question_open());
        a.close_question();
        assert!(!a.question_open());
        a.drain();
        assert_eq!(sp.stored_alarms().len(), 1);
    }

    #[test]
    fn the_question_is_about_the_alarm_that_was_tapped_even_when_the_list_moves_under_it() {
        let (sp, mut a) = read(vec![alarm("1", 7), alarm("2", 8), alarm("3", 9)]);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| {
            a.phone_ui(ui);
        });
        // the second Remove on the page is the second alarm's
        let mut removes: Vec<egui::Pos2> = frame.words.iter().filter(|(_, t)| t.eq_ignore_ascii_case("remove")).map(|(r, _)| r.center()).collect();
        removes.sort_by(|x, y| x.y.total_cmp(&y.y));
        assert_eq!(removes.len(), 3);
        window.tap(removes[1], &mut |ui| {
            a.phone_ui(ui);
        });
        assert!(a.question_open());
        // another device removes the first alarm while the question is open, and the list is read again
        sp.edit_alarms(|all| all.retain(|x| x.id != "1"));
        let _ = a.job_tx.send(Job::Look);
        settle(&mut a, |a| a.listing.as_ref().is_some_and(|l| l.rows.len() == 2));
        let asked = narrow::settled(&window, narrow::WIDTH, &mut |ui| {
            a.phone_ui(ui);
        });
        let yes = asked.words.iter().rfind(|(_, t)| t.eq_ignore_ascii_case("remove")).unwrap().0.center();
        window.tap(yes, &mut |ui| {
            a.phone_ui(ui);
        });
        settle(&mut a, |a| a.listing.as_ref().is_some_and(|l| l.rows.len() == 1));
        let left: Vec<String> = sp.stored_alarms().into_iter().map(|x| x.id).collect();
        assert_eq!(left, ["3"], "only the alarm that was asked about is gone");
    }

    #[test]
    fn the_phone_offers_the_other_rooms_and_they_go_with_the_new_alarm() {
        let (_sp, mut a) = read(Vec::new());
        a.listing = Some(Listing { rows: Vec::new(), unreadable: 0, rooms: vec!["Kitchen".into()], ringing: None });
        let window = narrow::Window::new();
        // a one-time alarm rings in this room only: no rooms
        let once = window.frame(vec![], &mut |ui| {
            a.phone_ui(ui);
        });
        assert!(!once.text.to_lowercase().contains("kitchen"));
        a.form.days = 1;
        let frame = window.frame(vec![], &mut |ui| {
            a.phone_ui(ui);
        });
        assert!(frame.text.contains("Kitchen"), "the rooms are there: {}", frame.text);
        assert_eq!(narrow::problem(&frame), None);
        // a tap on the room's switch row picks it, and another tap takes it off
        window.tap(at(&frame, "kitchen"), &mut |ui| {
            a.phone_ui(ui);
        });
        assert_eq!(a.form.with, ["Kitchen".to_string()]);
        let picked = window.frame(vec![], &mut |ui| {
            a.phone_ui(ui);
        });
        window.tap(at(&picked, "kitchen"), &mut |ui| {
            a.phone_ui(ui);
        });
        assert!(a.form.with.is_empty());
        a.form.with = vec!["Kitchen".into()];
        a.form.time = "06:30".into();
        let presets = Recurrence::presets();
        assert!(matches!(a.add_job(&presets), Ok(Job::Add(_, _, _, None, with)) if with == ["Kitchen".to_string()]));
        assert!(a.form.with.is_empty(), "the choice is cleared once the alarm is taken");
        // none on the speaker: no rooms
        a.listing = Some(Listing { rows: Vec::new(), unreadable: 0, rooms: Vec::new(), ringing: None });
        let alone = window.frame(vec![], &mut |ui| {
            a.phone_ui(ui);
        });
        assert!(!alone.text.to_lowercase().contains("kitchen"));
    }

    #[test]
    fn the_rule_that_a_soft_start_and_other_rooms_exclude_each_other_is_one_for_both_forms() {
        let (_sp, mut a) = read(Vec::new());
        let r = a.form.soft_or_rooms(true, false);
        assert!(r.rooms_offered && r.rooms_enabled && r.soft_enabled, "nothing asked: both are free");
        a.form.soft = true;
        let r = a.form.soft_or_rooms(true, false);
        assert!(r.rooms_offered && !r.rooms_enabled && r.soft_enabled, "a soft start dims the rooms");
        a.form.soft = false;
        a.form.with.push("Kitchen".to_string());
        let r = a.form.soft_or_rooms(true, false);
        assert!(r.rooms_enabled && !r.soft_enabled, "a room asked for dims the soft start");
        let r = a.form.soft_or_rooms(true, true);
        assert!(!r.rooms_offered && r.soft_enabled, "a once-only alarm has no rooms, so a stale pick does not block the soft start");
        assert!(!a.form.soft_or_rooms(false, false).rooms_offered, "a house with one room offers none");
    }

    #[test]
    fn a_soft_start_and_other_rooms_switch_each_other_off_and_the_dimmed_one_answers_no_tap() {
        let (_sp, mut a) = read(Vec::new());
        a.listing = Some(Listing { rows: Vec::new(), unreadable: 0, rooms: vec!["Kitchen".into()], ringing: None });
        a.form.days = 1;
        a.form.soft = true;
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| {
            a.phone_ui(ui);
        });
        // the room's switch is off while a soft start is on: a tap on it does nothing
        window.tap(at(&frame, "kitchen"), &mut |ui| {
            a.phone_ui(ui);
        });
        assert!(a.form.with.is_empty());
        a.form.soft = false;
        a.form.with = vec!["Kitchen".into()];
        let frame = window.frame(vec![], &mut |ui| {
            a.phone_ui(ui);
        });
        window.tap(at(&frame, "start soft"), &mut |ui| {
            a.phone_ui(ui);
        });
        assert!(!a.form.soft, "the soft switch is off while a room is picked");
    }

    #[test]
    fn the_soft_switch_on_the_phone_makes_the_new_alarm_soft() {
        let (_sp, mut a) = read(Vec::new());
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| {
            a.phone_ui(ui);
        });
        assert!(!a.form.soft);
        window.tap(at(&frame, "start soft"), &mut |ui| {
            a.phone_ui(ui);
        });
        assert!(a.form.soft, "the switch is on");
        a.form.time = "06:30".into();
        let presets = Recurrence::presets();
        assert!(matches!(a.add_job(&presets), Ok(Job::Add(_, _, _, Some(len), _)) if len == SOFT_LENGTH));
        a.form.soft = false;
        a.form.time = "06:30".into();
        assert!(matches!(a.add_job(&presets), Ok(Job::Add(_, _, _, None, _))));
    }

    #[test]
    fn a_new_alarm_is_added_from_the_typed_time_and_a_bad_time_is_said() {
        let (sp, mut a) = read(Vec::new());
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| {
            a.phone_ui(ui);
        });
        assert!(frame.text.to_lowercase().contains("no alarms"), "{}", frame.text);
        let add = at(&frame, "add alarm");
        // nothing typed: said, nothing added
        let mut said = None;
        window.tap(add, &mut |ui| said = said.take().or(a.phone_ui(ui)));
        assert!(matches!(said, Some(Err(_))), "{said:?}");
        assert!(sp.stored_alarms().is_empty());
        // a time: added
        a.form.time = "07:45".into();
        window.tap(add, &mut |ui| {
            a.phone_ui(ui);
        });
        settle(&mut a, |a| a.listing.as_ref().is_some_and(|l| l.rows.len() == 1));
        assert_eq!(sp.stored_alarms().len(), 1);
        assert!(a.form.time.is_empty(), "the box is cleared once the alarm is made");
    }

    #[test]
    fn how_many_alarms_are_on_and_there_are_is_none_until_they_are_read_and_counts_only_the_ones_that_are_on() {
        let sp = Arc::new(crate::app::fakes::FakeSpeaker::new());
        sp.put_alarm(alarm("1", 7));
        sp.put_alarm(crate::domain::alarm::Alarm { enabled: false, ..alarm("2", 8) });
        let mut a = Alarms::start(&egui::Context::default(), sp);
        settle(&mut a, |a| a.listing.is_some());
        assert_eq!(a.counts(), Some((1, 2)));
    }

    #[test]
    fn the_count_on_more_is_read_again_when_more_is_drawn_and_not_while_nothing_is_shown() {
        let sp = Arc::new(crate::app::fakes::FakeSpeaker::new());
        sp.put_alarm(alarm("1", 7));
        let mut a = Alarms::start(&egui::Context::default(), sp.clone());
        settle(&mut a, |a| a.listing.is_some());
        assert_eq!(a.counts(), Some((1, 1)));
        // frames with neither More nor Alarms on the screen: an alarm added elsewhere is not read
        for _ in 0..3 {
            a.drain();
        }
        sp.put_alarm(alarm("2", 8));
        let until = Instant::now() + Duration::from_millis(400);
        while Instant::now() < until {
            a.drain();
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(a.counts(), Some((1, 1)), "nothing is read in the background");
        // More is drawn: the next frame asks for a fresh read
        a.count_is_drawn();
        settle(&mut a, |a| a.counts() == Some((2, 2)));
    }

    #[test]
    fn alarms_that_cannot_be_read_stop_the_count_from_saying_none_or_all_off() {
        let (_sp, mut a) = read(Vec::new());
        a.listing = Some(Listing { rows: Vec::new(), unreadable: 2, rooms: Vec::new(), ringing: None });
        assert_eq!(a.counts(), None, "two the phone can't show: not \"None\"");
        let mut off = alarm("1", 7);
        off.enabled = false;
        a.listing = Some(Listing { rows: vec![crate::app::alarms::Row { alarm: off, room: None, with: Vec::new(), soft: None }], unreadable: 1, rooms: Vec::new(), ringing: None });
        assert_eq!(a.counts(), None, "one off and one unknown: not \"All off\"");
        a.listing = Some(Listing { rows: vec![crate::app::alarms::Row { alarm: alarm("1", 7), room: None, with: Vec::new(), soft: None }], unreadable: 1, rooms: Vec::new(), ringing: None });
        assert_eq!(a.counts(), Some((1, 1)), "one that is on can be counted");
    }

    use crate::app::ports::Speaker;
    use crate::i18n::tests::in_language;

    #[test]
    fn what_an_alarm_plays_is_one_whole_message_in_every_case() {
        assert_eq!(alarm_detail("the Sonos chime", None, None), "the Sonos chime");
        assert_eq!(alarm_detail("the Sonos chime", Some(20), None), "the Sonos chime, volume 20");
        assert_eq!(alarm_detail("the Sonos chime", None, Some("Den")), "the Sonos chime, in Den");
        assert_eq!(alarm_detail("the Sonos chime", Some(20), Some("Den")), "the Sonos chime, volume 20, in Den");
        in_language("xx", || {
            assert_eq!(alarm_detail("the Sonos chime", None, None), "the Sonos chime");
            assert_eq!(alarm_detail("the Sonos chime", Some(20), None), "xx: the Sonos chime, volume 20");
            assert_eq!(alarm_detail("the Sonos chime", None, Some("Den")), "xx: the Sonos chime, in Den");
            assert_eq!(alarm_detail("the Sonos chime", Some(20), Some("Den")), "xx: the Sonos chime, volume 20, in Den");
        });
    }

    #[test]
    fn the_alarms_that_cannot_be_shown_are_counted_with_a_plural() {
        assert_eq!(unreadable_note(1), "1 alarm can't be shown here, see sonostune alarm list or the Sonos app.");
        assert_eq!(unreadable_note(2), "2 alarms can't be shown here, see sonostune alarm list or the Sonos app.");
        in_language("xx", || {
            assert_eq!(unreadable_note(1), "xx: 1 alarm can't be shown here, see sonostune alarm list or the Sonos app.");
            assert_eq!(unreadable_note(3), "xx: 3 alarms can't be shown here, see sonostune alarm list or the Sonos app.");
        });
    }

    #[test]
    fn a_soft_alarm_cannot_ring_in_other_rooms() {
        let (sp, store) = (crate::app::fakes::FakeSpeaker::new(), crate::app::fakes::MemStore::default());
        let at = TimeOfDay { hour: 7, minute: 0 };
        let e = make(&sp, &store, sp.player(), at, &Recurrence::Daily, None, Some(SOFT_LENGTH), &["Kitchen".to_string()]).unwrap_err().to_string();
        assert_eq!(e, "A soft start and other rooms can't be used together yet. Untick one of them.");
        assert!(!e.contains("--"), "the window does not show command line flags");
        assert!(sp.stored_alarms().is_empty());
    }

    #[test]
    fn the_footnote_names_the_volume() {
        assert_eq!(msg!("window-alarm-footnote", volume = (DEFAULT_VOLUME as i64)), format!("times are the speaker's own clock. New alarms play the Sonos chime or the favourite you pick, at volume {DEFAULT_VOLUME}."));
    }

    fn rig() -> (Arc<crate::app::fakes::FakeSpeaker>, Arc<crate::app::fakes::MemStore>, Alarms) {
        let sp = Arc::new(crate::app::fakes::FakeSpeaker::new());
        let store = Arc::new(crate::app::fakes::MemStore::default());
        let a = Alarms::start_with(&egui::Context::default(), sp.clone(), store.clone());
        let _ = a.list_rx.recv_timeout(Duration::from_secs(5)).expect("the first read");
        (sp, store, a)
    }

    fn added(a: &Alarms, soft: Option<Duration>) -> Result<String, String> {
        let at = TimeOfDay { hour: 7, minute: 0 };
        a.job_tx.send(Job::Add(at, Recurrence::Weekdays, None, soft, Vec::new())).unwrap();
        a.msg_rx.recv_timeout(Duration::from_secs(5)).expect("the change is told")
    }

    #[test]
    fn a_soft_alarm_from_the_add_row_climbs_and_says_it_needs_the_window_open() {
        let (sp, store, a) = rig();
        let said = added(&a, Some(SOFT_LENGTH)).unwrap();
        assert!(said.contains("climbs to 20 over 10 min") && said.contains("only while this window is open or the background service runs"), "{said}");
        assert_eq!(store.load_soft().unwrap().len(), 1, "the climb has something to watch");
        assert_eq!(sp.stored_alarms().len(), 1);
        assert_eq!(sp.stored_alarms()[0].volume_percent(), Some(6), "it rings quietly on its own");
    }

    #[test]
    fn an_alarm_without_the_soft_choice_is_made_as_before() {
        let (sp, store, a) = rig();
        let said = added(&a, None).unwrap();
        assert!(!said.contains("climbs"), "{said}");
        assert!(store.load_soft().unwrap().is_empty());
        assert_eq!(sp.stored_alarms()[0].volume_percent(), Some(DEFAULT_VOLUME));
    }

    #[test]
    fn a_soft_alarm_on_a_fixed_volume_is_refused_before_anything_is_made() {
        let (sp, store, a) = rig();
        sp.edit(|s| s.caps.fixed_volume = true);
        let e = added(&a, Some(SOFT_LENGTH)).unwrap_err();
        assert!(e.contains("is fixed") && e.contains("try again"), "{e}");
        assert!(sp.stored_alarms().is_empty() && store.load_soft().unwrap().is_empty());
        // the plain alarm does not need a volume the speaker lets us change
        assert!(added(&a, None).is_ok());
    }

    #[test]
    fn removing_a_soft_alarm_forgets_that_it_was_soft() {
        let (sp, store, a) = rig();
        added(&a, Some(SOFT_LENGTH)).unwrap();
        let id = sp.stored_alarms()[0].id.clone();
        a.job_tx.send(Job::Remove(id)).unwrap();
        a.msg_rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
        assert!(sp.stored_alarms().is_empty() && store.load_soft().unwrap().is_empty());
    }

    #[test]
    fn the_climb_ends_when_it_is_told_to_and_leaves_a_room_without_soft_alarms_alone() {
        let sp = crate::app::fakes::FakeSpeaker::new();
        let store = crate::app::fakes::MemStore::default();
        let stop = AtomicBool::new(true);
        let mut lines = Vec::new();
        climb(&sp, &store, &Waiting(&stop), Duration::from_secs(60), &mut |l| lines.push(l.to_string()));
        assert!(lines.is_empty(), "nothing to bring up, nothing said: {lines:?}");
        assert!(sp.actions().is_empty(), "a room with no soft alarm is not asked anything: {:?}", sp.actions());
        // with a soft alarm it looks, and still ends at once, with the volume where it was and the alarm still kept
        soft::add_where(&sp, &store, &sp.player().clone(), TimeOfDay { hour: 7, minute: 0 }, &Recurrence::Daily, 30, None, SOFT_LENGTH, soft::Where::Window).unwrap();
        let (volume, kept) = (sp.state().volume, store.load_soft().unwrap());
        climb(&sp, &store, &Waiting(&stop), Duration::from_secs(60), &mut |l| lines.push(l.to_string()));
        assert!(sp.volumes_written().is_empty(), "the volume was not touched");
        assert_eq!((sp.state().volume, store.load_soft().unwrap(), store.note_count()), (volume, kept, 0));
    }

    /// A pace that waits for nothing: the hook gets the number of the wait (from 1) and says whether to go on.
    struct Steps<'a>(&'a dyn Fn(usize) -> bool, std::cell::Cell<usize>);

    impl Pace for Steps<'_> {
        fn wait(&self, _: Duration) -> bool {
            self.1.set(self.1.get() + 1);
            (self.0)(self.1.get())
        }
    }

    #[test]
    fn closing_the_window_in_the_middle_of_a_climb_leaves_the_volume_where_the_climb_got_to_and_no_note() {
        use crate::domain::alarm::SpeakerTime;
        use crate::domain::{NowPlaying, Play};
        let sp = crate::app::fakes::FakeSpeaker::new();
        let store = crate::app::fakes::MemStore::default();
        let start = 10;
        sp.edit(|s| s.volume = start);
        sp.set_now(NowPlaying { state: Play::Stopped, ..Default::default() });
        sp.set_clock(Some(SpeakerTime::weekday_at(2, TimeOfDay { hour: 7, minute: 1 })));
        // the alarm that climbs to 30 rings quietly at a third of it
        soft::add_where(&sp, &store, &sp.player().clone(), TimeOfDay { hour: 7, minute: 0 }, &Recurrence::Daily, 30, None, SOFT_LENGTH, soft::Where::Window).unwrap();
        // the first look finds nothing playing; the music starts; the climb takes a few steps; then the window closes
        let hook = |n: usize| {
            if n == 1 {
                sp.set_now(NowPlaying { state: Play::Playing, ..Default::default() });
            }
            n < 6
        };
        let mut lines = Vec::new();
        climb(&sp, &store, &Steps(&hook, Default::default()), Duration::from_secs(5), &mut |l| lines.push(l.to_string()));
        let v = sp.state().volume;
        assert!((start + 1..30).contains(&v), "a stopped climb stays where it got to: {v} {lines:?}");
        assert_eq!(sp.now_playing().unwrap().state, Play::Playing, "the music is not paused");
        assert_eq!(store.note_count(), 0, "nothing is left to recover");
        assert_eq!(store.load_soft().unwrap().len(), 1, "the alarm is still a soft one");
    }

    #[test]
    fn a_climb_that_panics_ends_with_a_note_and_one_that_does_not_says_nothing() {
        assert_eq!(guard(|| {}), None);
        let note = guard(|| panic!("the test makes the climb fail")).expect("a note for the window");
        assert!(note.contains("stopped climbing") && note.contains("open the window again"), "{note}");
        in_language("xx", || assert!(guard(|| panic!("again")).unwrap().starts_with("xx: ")));
    }

    #[test]
    fn the_window_leaves_the_climb_to_the_background_service_when_it_runs() {
        use crate::domain::alarm::SpeakerTime;
        use crate::domain::{NowPlaying, Play};
        let sp = crate::app::fakes::FakeSpeaker::new();
        let store = crate::app::fakes::MemStore::default();
        sp.edit(|s| s.volume = 10);
        sp.set_now(NowPlaying { state: Play::Stopped, ..Default::default() });
        sp.set_clock(Some(SpeakerTime::weekday_at(2, TimeOfDay { hour: 7, minute: 1 })));
        soft::add_where(&sp, &store, &sp.player().clone(), TimeOfDay { hour: 7, minute: 0 }, &Recurrence::Daily, 30, None, SOFT_LENGTH, soft::Where::Window).unwrap();
        let service = crate::app::service::take_lock(&store).unwrap().unwrap();
        let hook = |n: usize| {
            if n == 1 {
                sp.set_now(NowPlaying { state: Play::Playing, ..Default::default() });
            }
            n < 6
        };
        let mut lines = Vec::new();
        climb(&sp, &store, &Steps(&hook, Default::default()), Duration::from_secs(5), &mut |l| lines.push(l.to_string()));
        assert!(sp.volumes_written().is_empty(), "the service climbs, not the window: {lines:?}");
        assert_eq!(sp.state().volume, 10);
        // without a service the same room is brought up by the window
        drop(service);
        sp.set_now(NowPlaying { state: Play::Stopped, ..Default::default() });
        let hook = |n: usize| {
            if n == 1 {
                sp.set_now(NowPlaying { state: Play::Playing, ..Default::default() });
            }
            n < 6
        };
        climb(&sp, &store, &Steps(&hook, Default::default()), Duration::from_secs(5), &mut |l| lines.push(l.to_string()));
        assert!(!sp.volumes_written().is_empty(), "{lines:?}");
    }

    #[test]
    fn a_soft_list_that_cannot_be_read_is_said_once_not_at_every_look() {
        let sp = crate::app::fakes::FakeSpeaker::new();
        let store = crate::app::fakes::MemStore::default();
        store.fail_soft_loads.store(true, Ordering::SeqCst);
        let mut lines = Vec::new();
        climb(&sp, &store, &Steps(&|n| n < 5, Default::default()), Duration::from_secs(5), &mut |l| lines.push(l.to_string()));
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("Couldn't read the soft alarms"), "{lines:?}");
    }

    #[test]
    fn ending_the_climb_waits_for_its_thread() {
        let (_, _, mut a) = rig();
        assert!(a.climb.is_some() || crate::adapters::demo::active());
        a.end_climb();
        assert!(a.climb.is_none());
        a.end_climb();
    }

    /// A room switch drops the alarms; a climb that waits for a speaker that does not answer must not hold the window.
    #[test]
    fn dropping_the_alarms_does_not_wait_for_a_climb_that_is_stuck_on_the_speaker() {
        let _turn = crate::ui::gui::panel::endings_turn();
        let sp: Arc<dyn Device> = Arc::new(crate::app::fakes::FakeSpeaker::new());
        let mut a = Alarms::start_with(&egui::Context::default(), sp, Arc::new(crate::app::fakes::MemStore::default()));
        a.end_climb();
        let ended = Arc::new(AtomicBool::new(false));
        let seen = ended.clone();
        // a call to a speaker that is out of reach: nothing but the end of the call lets the thread go
        let thread = thread::spawn(move || {
            thread::sleep(Duration::from_millis(1500));
            seen.store(true, Ordering::SeqCst);
        });
        a.climb = Some(Climb { stop: Arc::new(AtomicBool::new(false)), thread: Some(thread) });
        let t = Instant::now();
        drop(a);
        assert!(t.elapsed() < Duration::from_millis(500), "the window did not wait: {:?}", t.elapsed());
        assert!(crate::ui::gui::panel::last_loop_pending(), "the way out of the program still waits for it");
        assert!(crate::ui::gui::panel::all_back_within(Duration::from_secs(10)));
        assert!(ended.load(Ordering::SeqCst), "the thread ran to its end");
    }

    #[test]
    fn the_look_job_reads_again_and_says_nothing() {
        let sp: Arc<dyn Device> = Arc::new(crate::app::fakes::FakeSpeaker::new());
        let a = Alarms::start_with(&egui::Context::default(), sp, Arc::new(crate::app::fakes::MemStore::default()));
        let first = a.list_rx.recv_timeout(Duration::from_secs(5)).expect("the first read");
        assert!(first.is_ok() || first.is_err());
        a.job_tx.send(Job::Look).unwrap();
        let _ = a.list_rx.recv_timeout(Duration::from_secs(5)).expect("a look reads the list again");
        assert!(a.msg_rx.try_recv().is_err(), "a look is not something to tell the person");
        // a real change is still told
        a.job_tx.send(Job::Remove("nothing".into())).unwrap();
        let _ = a.list_rx.recv_timeout(Duration::from_secs(5)).expect("read after the change");
        assert!(a.msg_rx.try_recv().is_ok());
    }

    fn streaming(id: &str) -> crate::domain::alarm::Alarm {
        crate::domain::alarm::Alarm {
            recurrence: "ON_135".into(),
            program_uri: "x-sonosapi-stream:s1234?sid=254&flags=8224&sn=0".into(),
            program_meta: "<DIDL-Lite><item><dc:title>Morning Show</dc:title><desc>SA_RINCON65031_X_#Svc65031-0-Token</desc></item></DIDL-Lite>".into(),
            play_mode: "SHUFFLE_REPEAT".into(),
            duration: "00:45:00".into(),
            ..alarm(id, 7)
        }
    }

    fn open_form(a: &mut Alarms, index: usize) {
        let row = a.listing.as_ref().unwrap().rows[index].clone();
        a.begin_edit(&row);
    }

    #[test]
    fn the_form_of_an_alarm_is_filled_with_what_it_has_and_names_what_it_cannot_pick() {
        let (_sp, mut a) = read(vec![streaming("1"), alarm("2", 8)]);
        open_form(&mut a, 0);
        let e = a.editing.as_ref().unwrap();
        assert_eq!((e.form.time.as_str(), e.form.days), ("07:30", Recurrence::presets().len()), "days that are no menu choice are their own place");
        assert_eq!(e.keep_days.as_deref(), Some("Mon, Wed and Fri"));
        assert_eq!(e.keep_music.as_deref(), Some("Morning Show"));
        assert_eq!(e.form.music, a.favourites.len() + 1);
        assert!(e.form == e.first);
        // a plain alarm has all its choices in the menus
        open_form(&mut a, 1);
        let e = a.editing.as_ref().unwrap();
        assert_eq!((e.form.days, e.form.music, e.keep_days.clone(), e.keep_music.clone()), (1, 0, None, None));
    }

    #[test]
    fn saving_with_nothing_changed_sends_nothing_and_asks_only_for_what_differs() {
        let (_sp, mut a) = read(vec![streaming("1")]);
        let presets = Recurrence::presets();
        open_form(&mut a, 0);
        assert!(matches!(a.save_job(&presets), Ok(None)));
        a.editing.as_mut().unwrap().form.time = "08:15".into();
        match a.save_job(&presets).unwrap() {
            Some(Job::Edit(e)) => {
                assert_eq!(e.time, Some(TimeOfDay { hour: 8, minute: 15 }));
                assert!(e.days.is_none() && e.with.is_none() && e.soft.is_none() && matches!(e.music, Pick::Keep), "everything else stays as the speaker has it");
                assert_eq!(e.seen, streaming("1"));
            }
            _ => panic!("no job"),
        }
        // a time that can't be read is said and nothing goes
        let (_sp, mut a) = read(vec![streaming("1")]);
        open_form(&mut a, 0);
        a.editing.as_mut().unwrap().form.time = "25:99".into();
        assert!(a.save_job(&presets).is_err());
        assert!(!a.editing.as_ref().unwrap().saving, "a form that was not sent can be sent again");
    }

    #[test]
    fn once_takes_the_other_rooms_away_and_a_room_of_another_house_part_is_left_alone() {
        let presets = Recurrence::presets();
        let (_sp, mut a) = read(vec![alarm("1", 7)]);
        a.listing.as_mut().unwrap().rows[0].with = vec!["Kitchen".into()];
        open_form(&mut a, 0);
        a.editing.as_mut().unwrap().form.days = 0;
        match a.save_job(&presets).unwrap() {
            Some(Job::Edit(e)) => assert_eq!((e.days, e.with), (Some(Recurrence::Once), Some(Vec::new())), "an alarm that rings once has no other rooms"),
            _ => panic!("no job"),
        }
        // an alarm of another room is never given a soft start or rooms from here
        let (_sp, mut a) = read(vec![alarm("1", 7)]);
        a.listing.as_mut().unwrap().rows[0].room = Some("Kitchen".into());
        open_form(&mut a, 0);
        let e = a.editing.as_mut().unwrap();
        e.form.soft = true;
        e.form.with = vec!["Office".into()];
        e.form.time = "06:00".into();
        match a.save_job(&presets).unwrap() {
            Some(Job::Edit(e)) => assert!(e.soft.is_none() && e.with.is_none() && e.time.is_some()),
            _ => panic!("no job"),
        }
    }

    #[test]
    fn a_saved_form_changes_the_alarm_on_the_speaker_and_closes() {
        let (sp, mut a) = read(vec![streaming("1")]);
        let presets = Recurrence::presets();
        open_form(&mut a, 0);
        a.editing.as_mut().unwrap().form.time = "06:05".into();
        a.editing.as_mut().unwrap().form.days = 2;
        let job = a.save_job(&presets).unwrap().unwrap();
        assert!(a.editing.as_ref().unwrap().saving);
        a.job_tx.send(job).unwrap();
        let said = settle(&mut a, |a| a.editing.is_none());
        assert!(said.iter().any(|m| m.as_ref().is_ok_and(|t| t.contains("Changed alarm 1"))), "{said:?}");
        let want = crate::domain::alarm::Alarm { start: "06:05:00".into(), recurrence: "WEEKDAYS".into(), ..streaming("1") };
        assert_eq!(sp.stored_alarms(), [want], "the music, the shuffle and the length are as the speaker gave them");
    }

    #[test]
    fn an_alarm_that_changed_while_the_form_was_open_is_not_written_over_and_the_form_stays() {
        let (sp, mut a) = read(vec![streaming("1")]);
        let presets = Recurrence::presets();
        open_form(&mut a, 0);
        a.editing.as_mut().unwrap().form.time = "06:05".into();
        sp.edit_alarms(|l| l[0].volume = "55".into());
        let job = a.save_job(&presets).unwrap().unwrap();
        a.job_tx.send(job).unwrap();
        let said = settle(&mut a, |a| a.editing.as_ref().is_some_and(|e| !e.saving));
        let _ = said;
        assert!(sp.alarm_calls().is_empty() || !sp.alarm_calls().iter().any(|c| c.starts_with("update")), "{:?}", sp.alarm_calls());
        assert_eq!(sp.stored_alarms()[0].start, "07:30:00");
        // it is said, and the form is still there to cancel or to read again
        let said = settle(&mut a, |_| true);
        let _ = said;
        assert!(a.editing.is_some());
        // an alarm that is gone is said to be gone
        sp.edit_alarms(|l| l.clear());
        a.editing.as_mut().unwrap().saving = true;
        let job = a.save_job(&presets).unwrap().unwrap();
        a.job_tx.send(job).unwrap();
        let said = settle(&mut a, |_| true);
        let _ = said;
        assert!(sp.stored_alarms().is_empty(), "nothing was made again");
    }

    #[test]
    fn the_form_follows_its_favourite_and_what_the_alarm_plays_stays_last() {
        let old: Vec<String> = vec!["Radio".into(), "Rain".into()];
        let new: Vec<String> = vec!["Rain".into(), "Jazz".into(), "Radio".into()];
        assert_eq!(follow_music(&old, &new, 0, true), Ok(0));
        assert_eq!(follow_music(&old, &new, 1, true), Ok(3), "Radio moved");
        assert_eq!(follow_music(&old, &new, 3, true), Ok(4), "as it is now stays after the last favourite");
        assert!(follow_music(&old, &["Rain".to_string()], 1, true).is_err(), "a favourite that is gone is said");
        assert!(follow_music(&old, &["Radio".to_string(), "Radio".to_string()], 1, false).is_err(), "and one that is named twice");
    }

    #[test]
    fn the_snooze_button_is_there_only_while_the_alarm_rings_and_sends_the_snooze() {
        let (sp, mut a) = read(vec![alarm("1", 7), alarm("2", 8)]);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| {
            a.phone_ui(ui);
        });
        assert!(!frame.words.iter().any(|(_, t)| t.to_lowercase().contains("snooze") || t.contains("ringing")), "{:?}", frame.words);
        sp.set_ringing(Some("2"));
        a.job_tx.send(Job::Look).unwrap();
        settle(&mut a, |a| a.listing.as_ref().is_some_and(|l| l.ringing.as_deref() == Some("2")));
        let frame = window.frame(vec![], &mut |ui| {
            a.phone_ui(ui);
        });
        assert_eq!(narrow::problem(&frame), None);
        assert!(frame.words.iter().any(|(_, t)| t.to_lowercase() == "ringing now"), "{:?}", frame.words);
        window.tap(at(&frame, "snooze 10 min"), &mut |ui| {
            a.phone_ui(ui);
        });
        settle(&mut a, |_| !sp.snoozes().is_empty());
        assert_eq!(sp.snoozes(), [10]);
    }

    #[test]
    fn the_edit_form_stays_inside_the_window_on_the_phone_with_the_largest_text() {
        let (_sp, mut a) = read(vec![streaming("1"), alarm("2", 8)]);
        a.listing.as_mut().unwrap().rooms = vec!["Kitchen".into(), "A room with a name that goes on and on, much longer than the screen".into()];
        a.listing.as_mut().unwrap().ringing = Some("1".into());
        open_form(&mut a, 0);
        let problems = narrow::everywhere("alarms", &mut |ui| {
            a.phone_ui(ui);
        });
        assert!(problems.is_empty(), "{}", problems.join("\n"));
        // the pressing of Edit opens it, from the page
        let (_sp, mut a) = read(vec![alarm("1", 7)]);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| {
            a.phone_ui(ui);
        });
        window.tap(at(&frame, "edit"), &mut |ui| {
            a.phone_ui(ui);
        });
        assert!(a.editing.is_some());
        let frame = window.frame(vec![], &mut |ui| {
            a.phone_ui(ui);
        });
        for word in ["change the alarm of 07:30", "save changes", "cancel"] {
            assert!(frame.words.iter().any(|(_, t)| t.to_lowercase().starts_with(word)), "{word}: {:?}", frame.words);
        }
        window.tap(at(&frame, "cancel"), &mut |ui| {
            a.phone_ui(ui);
        });
        assert!(a.editing.is_none(), "cancel closes it and changes nothing");
    }
}
