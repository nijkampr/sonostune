//! Scenes on the Rooms page (the phone's and the computer's): a list with a Run button each, the question before a run that
//! needs a yes, Undo after a run, a form that saves the rooms as they play now, and Remove.
//!
//! All of it is drawn here and nothing is decided here: `app::scene_window` says what a run needs, what it came to and what a
//! sentence is. Every call to a speaker and every read or write of the list is on a worker thread of its own, so the window never
//! waits on it. The window does not close in the middle of a run: `busy` is true from the press until the work is over (however
//! it ends), and the close waits for it, so no room stays half changed.

use crate::app::ports::{Device, QueueSpeaker, Store};
use crate::app::scene::Keep;
use crate::app::scene_window::{self as work, Done, Options, Page, Question, Saved, Went};
use crate::domain::now::clean_text;
use crate::domain::Player;
use crate::i18n::msg;
use eframe::egui;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use super::phone_widgets as w;
use super::profile_remove::Remove;
use super::theme::{capitalised, line_edit, prose_sized, MUTED, PAPER, WARN};

/// How other rooms are opened: the real speaker of that room, or the made-up one of the demo.
pub type Opener = Arc<dyn Fn(Player) -> Box<dyn QueueSpeaker> + Send + Sync>;

/// One piece of work that is not over: counted from the press, and over when this is dropped, however the work ends (a panic too).
pub(super) struct Ticket(Arc<AtomicUsize>);

impl Drop for Ticket {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

enum Job {
    Reload,
    Options,
    Run(String, Option<Question>),
    Undo,
    Save(String, Keep, bool),
    Remove(String),
}

enum Said {
    Page(Page),
    Options(Options),
    Went(Went),
    Undone(Done),
    Saved(Saved),
    Removed(Result<String, String>),
}

/// What the page says it is doing while the worker works.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Work {
    Run(String),
    Undo,
    Save(String),
    Remove(String),
}

/// What is asked, while a question is up.
enum Pending {
    Run(String, Question),
    Remove(String),
    Replace(String, Keep),
}

/// What the last press came to: lines of words, and whether Undo is offered.
struct Shown {
    text: String,
    ok: bool,
    undoable: bool,
}

/// Where the page says what a press is doing and what it came to: beside what was pressed, so it is in view on a long page.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Place {
    /// Above the list.
    Top,
    /// Under the scene with this name (above the list when it is gone).
    Row(String),
    /// Under the form's Save.
    Form,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Sound {
    AsItIs,
    ThisRoom,
    Profile,
}

struct Form {
    name: String,
    sound: Sound,
    profile: usize,
    /// 0 is no music, then the favourites in the speaker's order.
    favourite: usize,
}

pub struct Scenes {
    job_tx: Sender<(Job, Ticket)>,
    said_rx: Receiver<(Said, Option<String>)>,
    /// Set (under the lock the worker sends with) when the page is gone: what the worker says after that is kept for the next room, and what
    /// it said before and nobody read is kept when the page goes.
    gone: Arc<Mutex<bool>>,
    /// The room the page is for.
    room: String,
    busy: Arc<AtomicUsize>,
    /// Reads of the list or of what the form offers that are not over. They change nothing, so a closing window does not wait for them.
    reads: Arc<AtomicUsize>,
    demo: bool,
    page: Option<Page>,
    options: Option<Options>,
    options_asked: bool,
    working: Option<Work>,
    shown: Option<Shown>,
    place: Place,
    form: Form,
    asking: Remove,
    pending: Option<Pending>,
    /// The name and the keep of the Save that is in flight or waits for a yes to replacing.
    saving: Option<(String, Keep)>,
    /// The worker is gone and this was said.
    ended: bool,
    /// A picture's own list is shown: what the worker reads does not replace it.
    pictured: bool,
}

impl Scenes {
    pub fn start(ctx: &egui::Context, sp: Arc<dyn Device>, store: Arc<dyn Store>, open: Opener, demo: bool) -> Scenes {
        let (job_tx, job_rx) = channel::<(Job, Ticket)>();
        let (said_tx, said_rx) = channel::<(Said, Option<String>)>();
        let gone = Arc::new(Mutex::new(false));
        let room = sp.player().room.clone();
        let busy = Arc::new(AtomicUsize::new(0));
        let ctx = ctx.clone();
        if demo && store.load_scenes().map(|l| l.is_empty()).unwrap_or(false) {
            // the one made-up scene to try; the demo keeps nothing of what a person saves
            let _ = store.save_scenes(&[crate::adapters::demo::evening()]);
        }
        let (gone_in, room_in) = (gone.clone(), room.clone());
        thread::spawn(move || {
            let open_room = |p: Player| open(p);
            while let Ok((job, _ticket)) = job_rx.recv() {
                // a page that is gone does not stop work that was asked for: the loop ends when nobody can ask any more.
                // What nobody is there to hear is kept for the next room (`unheard`), with the name of the scene it was about.
                let send = |said: Said, scene: Option<&str>| {
                    let gone = gone_in.lock().unwrap_or_else(|e| e.into_inner());
                    let said = (said, scene.map(str::to_string));
                    if *gone {
                        keep_unheard(&said, &room_in);
                    } else if let Err(std::sync::mpsc::SendError(said)) = said_tx.send(said) {
                        keep_unheard(&said, &room_in);
                    }
                };
                match job {
                    Job::Reload => send(Said::Page(work::page(&*store)), None),
                    Job::Options => send(Said::Options(work::options(&*sp, &*store)), None),
                    Job::Run(name, answer) => send(Said::Went(work::run(&*sp, &open_room, &*store, &name, answer.as_ref())), Some(&name)),
                    Job::Undo => send(Said::Undone(work::undo(&*sp, &open_room, &*store)), None),
                    Job::Save(name, keep, replace) => {
                        let saved = work::save(&*sp, &open_room, &*store, &name, &keep, replace);
                        let again = matches!(saved, Saved::Said(_));
                        send(Said::Saved(saved), Some(&name));
                        if again {
                            send(Said::Page(work::page(&*store)), None);
                        }
                    }
                    Job::Remove(name) => {
                        let removed = work::remove(&*store, &name);
                        let again = removed.is_ok();
                        send(Said::Removed(removed), Some(&name));
                        if again {
                            send(Said::Page(work::page(&*store)), None);
                        }
                    }
                }
                ctx.request_repaint();
            }
        });
        let scenes = Scenes {
            job_tx,
            said_rx,
            gone,
            room,
            busy,
            reads: Arc::new(AtomicUsize::new(0)),
            demo,
            page: None,
            options: None,
            options_asked: false,
            working: None,
            shown: None,
            place: Place::Top,
            form: Form { name: String::new(), sound: Sound::AsItIs, profile: 0, favourite: 0 },
            asking: Remove::default(),
            pending: None,
            saving: None,
            ended: false,
            pictured: false,
        };
        scenes.read(Job::Reload);
        scenes
    }

    /// Read something again. The page says nothing about it, and it is not work that a closing window waits for.
    fn read(&self, job: Job) {
        self.hand_in(job, &self.reads);
    }

    /// Something else changed the list (a restore): read it again, and what the form offers when it was read before.
    pub fn read_again(&self) {
        self.read(Job::Reload);
        if self.options_asked {
            self.read(Job::Options);
        }
    }

    fn hand_in(&self, job: Job, count: &Arc<AtomicUsize>) {
        count.fetch_add(1, Ordering::SeqCst);
        let _ = self.job_tx.send((job, Ticket(count.clone())));
    }

    fn send(&mut self, job: Job, doing: Work) {
        // nobody works any more: say it again, and wait for nothing
        if self.ended {
            self.shown = Some(Shown { text: super::worker_gone(), ok: false, undoable: false });
            return;
        }
        self.working = Some(doing);
        self.shown = None;
        self.hand_in(job, &self.busy);
    }

    /// Work that is not over until the answer is dropped (tests).
    #[cfg(test)]
    pub(super) fn pretend_work(&self) -> Ticket {
        self.busy.fetch_add(1, Ordering::SeqCst);
        Ticket(self.busy.clone())
    }

    /// Is something being done to a speaker or to the list? The window does not close until it is over.
    pub fn busy(&self) -> bool {
        self.busy.load(Ordering::SeqCst) > 0
    }

    /// Wait until the work is over, or `limit` has passed.
    pub fn stop_and_wait(&self, limit: Duration) {
        let until = Instant::now() + limit;
        while self.busy() && Instant::now() < until {
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// The page goes away: a thread that ends when the work that was asked for is over, if there is any.
    pub fn hand_over(&self) -> Option<thread::JoinHandle<()>> {
        let busy = self.busy.clone();
        self.busy().then(|| {
            thread::spawn(move || {
                while busy.load(Ordering::SeqCst) > 0 {
                    thread::sleep(Duration::from_millis(20));
                }
            })
        })
    }

    /// Is the question up? Back closes it (the answer is no).
    pub fn question_open(&self) -> bool {
        self.asking.is_open()
    }

    pub fn close_question(&mut self) {
        self.asking.close();
        self.pending = None;
    }

    /// Take what the worker found.
    pub fn drain(&mut self) {
        let (said, gone) = super::take_all(&self.said_rx);
        for (s, _) in said {
            self.took(s);
        }
        if gone && !std::mem::replace(&mut self.ended, true) {
            self.working = None;
            self.shown = Some(Shown { text: super::worker_gone(), ok: false, undoable: false });
        }
    }

    fn took(&mut self, said: Said) {
        match said {
            Said::Page(_) if self.pictured => {}
            Said::Page(p) => self.page = Some(p),
            Said::Options(o) => {
                // the favourite that was picked follows its title; one that is gone is no longer picked
                let title = |o: &Options, n: usize| n.checked_sub(1).and_then(|i| o.favourites.as_ref().ok()?.get(i).cloned());
                let picked = self.options.as_ref().and_then(|old| title(old, self.form.favourite));
                self.form.favourite = picked.and_then(|t| o.favourites.as_ref().ok()?.iter().position(|n| *n == t)).map_or(0, |i| i + 1);
                // so does the profile: a new one can come before it in the list
                let profile = self.options.as_ref().and_then(|old| old.profiles.get(self.form.profile));
                match profile.map(|p| o.profiles.iter().position(|n| n == p)) {
                    Some(Some(i)) => self.form.profile = i,
                    // the one that was picked is gone: a profile by the same place in the list would be a sound nobody picked, so none is
                    Some(None) => {
                        self.form.profile = 0;
                        if self.form.sound == Sound::Profile {
                            self.form.sound = Sound::AsItIs;
                        }
                    }
                    None => self.form.profile = self.form.profile.min(o.profiles.len().saturating_sub(1)),
                }
                self.options = Some(o);
            }
            Said::Went(Went::Ask(q)) => {
                if let Some(Work::Run(name)) = self.working.take() {
                    let said = q.text();
                    self.asking.ask_about_with("run", msg!("window-scene-run-title"), &name, move |n| msg!("window-scene-run-question", said = said.as_str(), name = n), egui::Id::NULL.with("scenes-run"), (msg!("window-scene-run-yes"), msg!("window-scene-run-no")));
                    self.pending = Some(Pending::Run(name, q));
                }
            }
            Said::Went(Went::Done(d)) => {
                self.working = None;
                self.shown = Some(Shown { text: d.text, ok: d.ok, undoable: d.undoable });
            }
            Said::Went(Went::Stopped(text)) => {
                self.working = None;
                self.shown = Some(Shown { text, ok: false, undoable: false });
            }
            Said::Undone(d) => {
                self.working = None;
                self.shown = Some(Shown { text: d.text, ok: d.ok, undoable: d.undoable });
            }
            Said::Saved(Saved::Said(text)) => {
                self.working = None;
                self.form.name.clear();
                self.shown = Some(Shown { text, ok: true, undoable: false });
            }
            Said::Saved(Saved::Exists(name)) => {
                self.working = None;
                if let Some((_, keep)) = self.saving.clone() {
                    self.pending = Some(Pending::Replace(name.clone(), keep));
                }
                self.asking.ask_about_with("replace", msg!("window-scene-replace-title"), &name, |n| msg!("window-scene-replace-question", name = n), egui::Id::NULL.with("scenes-replace"), (msg!("window-scene-replace-yes"), msg!("window-scene-replace-no")));
            }
            Said::Saved(Saved::Stopped(text)) => {
                self.working = None;
                self.shown = Some(Shown { text, ok: false, undoable: false });
                // what the form offers may be old (a favourite that is gone): read it again
                self.read(Job::Options);
            }
            Said::Removed(Err(text)) => {
                self.working = None;
                self.shown = Some(Shown { text, ok: false, undoable: false });
            }
            Said::Removed(Ok(text)) => {
                self.working = None;
                self.shown = Some(Shown { text, ok: true, undoable: false });
            }
        }
    }
}

/// What a worker answer says that a person who has left the page still has to hear: a failure, a run that was only partly done, and a
/// question that nobody can answer any more (it counts as not run). A success and a read say nothing.
fn unheard(said: &Said) -> Option<String> {
    match said {
        Said::Went(Went::Ask(_)) | Said::Saved(Saved::Exists(_)) => Some(msg!("window-scene-not-run")),
        Said::Went(Went::Done(d)) | Said::Undone(d) if !d.ok => Some(d.text.clone()),
        Said::Went(Went::Stopped(text)) | Said::Saved(Saved::Stopped(text)) | Said::Removed(Err(text)) => Some(text.clone()),
        _ => None,
    }
}

/// Keep what `unheard` finds for the next room's status line, with the room it was given in and the scene it was about.
fn keep_unheard((said, scene): &(Said, Option<String>), room: &str) {
    let Some(said) = unheard(said) else { return };
    let room = clean_text(room);
    super::panel::keep_left_said(match scene {
        Some(scene) => msg!("window-left-said-scene", room = room, scene = clean_text(scene), said = said),
        None => msg!("window-left-said", room = room, said = said),
    });
}

impl Drop for Scenes {
    fn drop(&mut self) {
        // under the worker's lock: an answer it sent before is read here, and one it sends after is kept by the worker
        let mut gone = self.gone.lock().unwrap_or_else(|e| e.into_inner());
        *gone = true;
        for said in super::take_all(&self.said_rx).0 {
            keep_unheard(&said, &self.room);
        }
    }
}

impl Scenes {
    /// The count of work that is not over, to ask after the page is gone.
    pub(super) fn busy_count(&self) -> Arc<AtomicUsize> {
        self.busy.clone()
    }

    fn keep_of(&self) -> Keep {
        let mut keep = Keep::default();
        match self.form.sound {
            Sound::AsItIs => {}
            Sound::ThisRoom => keep.sound = true,
            Sound::Profile => keep.profile = self.options.as_ref().and_then(|o| o.profiles.get(self.form.profile)).cloned(),
        }
        if self.form.favourite > 0 {
            // by its title, so a list that changed since it was read here can't give another one; by its number only where a title doesn't say which
            let titles = self.options.as_ref().and_then(|o| o.favourites.as_ref().ok()).map_or(&[][..], |l| l);
            let title = titles.get(self.form.favourite - 1).map(|t| t.trim().to_string());
            let same = |t: &String| titles.iter().filter(|o| o.trim().to_lowercase() == t.to_lowercase()).count();
            keep.favourite = Some(title.filter(|t| !t.is_empty() && t.parse::<usize>().is_err() && same(t) == 1).unwrap_or_else(|| self.form.favourite.to_string()));
        }
        keep
    }

    /// The demo keeps nothing: a save or a remove says so and goes nowhere.
    fn refuse_in_demo(&mut self) -> bool {
        if self.demo {
            self.shown = Some(Shown { text: msg!("window-scene-demo-no-save"), ok: false, undoable: false });
        }
        self.demo
    }

    /// Run: a press on a scene.
    pub(super) fn press_run(&mut self, name: &str) {
        if self.working.is_some() || self.asking.is_open() {
            return;
        }
        self.place = Place::Row(name.to_string());
        self.send(Job::Run(name.to_string(), None), Work::Run(name.to_string()));
    }

    pub(super) fn press_undo(&mut self) {
        if self.working.is_some() || self.asking.is_open() {
            return;
        }
        self.send(Job::Undo, Work::Undo);
    }

    /// Remove asks first.
    pub(super) fn press_remove(&mut self, name: &str) {
        if self.working.is_some() || self.asking.is_open() {
            return;
        }
        self.place = Place::Row(name.to_string());
        if self.refuse_in_demo() {
            return;
        }
        self.pending = Some(Pending::Remove(name.to_string()));
        self.asking.ask_about("remove", msg!("window-scene-remove-title"), name, |n| msg!("window-scene-remove-question", name = n), egui::Id::NULL.with("scenes-remove"));
    }

    pub(super) fn press_save(&mut self) {
        if self.working.is_some() || self.asking.is_open() {
            return;
        }
        self.place = Place::Form;
        if self.refuse_in_demo() {
            return;
        }
        let name = self.form.name.trim().to_string();
        if name.is_empty() {
            self.shown = Some(Shown { text: msg!("window-scene-save-no-name"), ok: false, undoable: false });
            return;
        }
        let keep = self.keep_of();
        self.saving = Some((name.clone(), keep.clone()));
        self.send(Job::Save(name.clone(), keep, false), Work::Save(name));
    }

    /// The answer to the question that is up: yes does it, anything else leaves everything as it is.
    fn answered(&mut self, yes: bool) {
        match (self.pending.take(), yes) {
            (Some(Pending::Run(name, q)), true) => self.send(Job::Run(name.clone(), Some(q)), Work::Run(name)),
            (Some(Pending::Remove(name)), true) => self.send(Job::Remove(name.clone()), Work::Remove(name)),
            (Some(Pending::Replace(name, keep)), true) => self.send(Job::Save(name.clone(), keep, true), Work::Save(name)),
            _ => {}
        }
    }

    /// What a press is doing, or what it came to. True when Undo was pressed.
    fn status_ui(&self, ui: &mut egui::Ui) -> bool {
        if let Some(doing) = &self.working {
            let said = match doing {
                Work::Run(n) => msg!("window-scene-running", name = clean_text(n)),
                Work::Undo => msg!("window-scene-undoing"),
                Work::Save(n) => msg!("window-scene-saving", name = clean_text(n)),
                Work::Remove(n) => msg!("window-scene-removing", name = clean_text(n)),
            };
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(18.0).color(MUTED));
                ui.add(egui::Label::new(prose_sized(said, 14.0)).wrap());
            });
            ui.add_space(6.0);
        }
        let mut undo = false;
        if let Some(shown) = &self.shown {
            ui.add_space(8.0);
            for (i, line) in shown.text.lines().enumerate() {
                let colour = if i == 0 && !shown.ok { WARN } else if i == 0 { PAPER } else { MUTED };
                ui.add(egui::Label::new(prose_sized(line, if i == 0 { 14.0 } else { 12.0 }).color(colour)).wrap());
            }
            if shown.undoable {
                ui.add_enabled_ui(self.working.is_none() && !self.asking.is_open(), |ui| {
                    if w::text_action_about(ui, &capitalised(&msg!("window-undo")), &msg!("window-scene-undo-about")).on_hover_text(msg!("window-scene-undo-tip")).clicked() {
                        undo = true;
                    }
                });
            }
        }
        undo
    }

    /// The scenes under their heading, on the Rooms page.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        if !self.options_asked && !self.demo {
            self.options_asked = true;
            self.read(Job::Options);
        }
        w::group_label(ui, &msg!("window-scenes-title"));
        w::note(ui, &msg!("window-scenes-intro"));
        ui.add_space(6.0);
        let idle = self.working.is_none() && !self.asking.is_open();
        let mut run = None;
        let mut remove = None;
        let mut undo = false;
        let in_list = |name: &str| matches!(&self.page, Some(Page::Scenes(rows)) if rows.iter().any(|r| r.name == name));
        let damaged = matches!(self.page, Some(Page::Damaged(_)));
        let at_top = match &self.place {
            Place::Top => true,
            Place::Row(name) => !in_list(name),
            Place::Form => damaged,
        };
        if at_top {
            undo |= self.status_ui(ui);
        }
        match &self.page {
            None => {
                ui.add(egui::Label::new(prose_sized(msg!("window-scenes-reading"), 12.0).color(MUTED)).wrap());
            }
            Some(Page::Damaged(text)) => {
                ui.add(egui::Label::new(prose_sized(text, 14.0).color(WARN)).wrap());
            }
            Some(Page::Scenes(rows)) if rows.is_empty() => {
                ui.add(egui::Label::new(prose_sized(msg!("window-scenes-none"), 14.0).color(PAPER)).wrap());
            }
            Some(Page::Scenes(rows)) => {
                for row in rows {
                    let name = clean_text(&row.name);
                    ui.add_enabled_ui(idle, |ui| {
                        let about = msg!("window-scene-run-about", name = name.as_str());
                        if w::name_detail_action_open(ui, &name, &row.holds, &msg!("window-scene-run"), &about).0.clicked() {
                            run = Some(row.name.clone());
                        }
                        let about = msg!("window-scene-remove-about", name = name.as_str());
                        if w::text_action_about(ui, &msg!("window-scene-remove"), &about).clicked() {
                            remove = Some(row.name.clone());
                        }
                    });
                    if matches!(&self.place, Place::Row(n) if *n == row.name) {
                        undo |= self.status_ui(ui);
                    }
                    w::end_row(ui);
                }
            }
        }
        if !damaged {
            self.form_ui(ui, idle);
            if self.place == Place::Form {
                undo |= self.status_ui(ui);
            }
        }
        // the question over the page, one at a time
        let was_open = self.asking.is_open();
        match self.asking.dialog(ui.ctx()) {
            Some(_) => self.answered(true),
            None if was_open && !self.asking.is_open() => self.answered(false),
            None => {}
        }
        if let Some(name) = run {
            self.press_run(&name);
        }
        if let Some(name) = remove {
            self.press_remove(&name);
        }
        if undo {
            self.press_undo();
        }
    }

    /// The form that saves the rooms as they play now.
    fn form_ui(&mut self, ui: &mut egui::Ui, idle: bool) {
        w::group_label(ui, &msg!("window-scene-save-heading"));
        w::note(ui, &msg!("window-scene-save-note"));
        ui.add_space(6.0);
        let mut save = false;
        ui.add_enabled_ui(idle, |ui| {
            let hint = msg!("window-scene-name-hint");
            let width = ui.available_width();
            let edit = ui.add(line_edit(&mut self.form.name).id_salt("scene-name").hint_text(hint.as_str()).desired_width(width));
            let name = hint.clone();
            let enabled = ui.is_enabled();
            edit.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::TextInput, enabled, &name));
            let sounds = [msg!("window-scene-sound-as-is"), msg!("window-scene-sound-this-room"), msg!("window-scene-sound-profile")];
            let at = match self.form.sound {
                Sound::AsItIs => 0,
                Sound::ThisRoom => 1,
                Sound::Profile => 2,
            };
            if let Some(i) = w::choices(ui, &msg!("window-scene-sound-label"), &sounds, at) {
                self.form.sound = [Sound::AsItIs, Sound::ThisRoom, Sound::Profile][i];
            }
            if self.form.sound == Sound::Profile {
                let profiles: Vec<String> = self.options.as_ref().map(|o| o.profiles.iter().map(|p| capitalised(p)).collect()).unwrap_or_default();
                if let Some(i) = w::choices(ui, &msg!("window-scene-profile-label"), &profiles, self.form.profile) {
                    self.form.profile = i;
                }
            }
            match self.options.as_ref().map(|o| &o.favourites) {
                Some(Ok(list)) if !list.is_empty() => {
                    let mut all = vec![msg!("window-scene-favourite-none")];
                    all.extend(list.iter().map(|t| clean_text(t)));
                    if let Some(i) = w::choices(ui, &msg!("window-scene-favourite-label"), &all, self.form.favourite) {
                        self.form.favourite = i;
                    }
                }
                Some(Err(text)) => w::note(ui, text),
                _ => {}
            }
            ui.add_space(6.0);
            save = w::button_filled(ui, &msg!("window-scene-save")).clicked();
        });
        if save {
            self.press_save();
        }
    }
}

impl Scenes {
    /// Only for a picture (SONOSTUNE_LOOK with SONOSTUNE_SHOT): `scenes` gives the page three scenes (one with a long name and sixteen rooms),
    /// and with `ran` what a run said (with Undo), `partly` a run that did not finish, `ask` the question before a run, `none` no scene at all
    /// and `damaged` a list that can't be read.
    pub fn for_a_picture(&mut self, looks: &[String]) {
        use crate::domain::scene::{Scene, SceneRoom};
        let has = |k: &str| looks.iter().any(|l| l == k);
        if !has("scenes") {
            return;
        }
        let rooms = |n: usize| (1..=n).map(|i| SceneRoom { uuid: format!("RINCON_{i}"), room: format!("Room number {i}"), volume: Some(10 + i as i64) }).collect::<Vec<_>>();
        let scenes = [
            Scene { name: "Evening".into(), rooms: rooms(2), profile: Some("Music".into()), favourite: None },
            Scene { name: "Sunday morning slow songs and long walks".into(), rooms: rooms(16), profile: None, favourite: Some("Jazz".into()) },
            Scene { name: "Dinner".into(), rooms: rooms(1), profile: None, favourite: None },
        ];
        let rows = if has("none") { Vec::new() } else { scenes.iter().map(|s| work::Row { name: s.name.clone(), holds: crate::app::scene::holds(s) }).collect() };
        self.pictured = true;
        self.page = Some(if has("damaged") { Page::Damaged(msg!("window-scenes-damaged")) } else { Page::Scenes(rows) });
        self.options = Some(Options { profiles: vec!["film".into(), "late".into(), "music".into(), "party".into()], favourites: Ok(vec!["Radio 2".into(), "Jazz".into()]) });
        self.options_asked = true;
        self.place = Place::Row("Evening".into());
        if has("ran") {
            self.shown = Some(Shown { text: format!("{}\n  {}\n  {}\n  {}\n  {}\n{}", msg!("scene-on", name = "Evening"), msg!("scene-plan-volume", room = "Room number 1", level = 20), msg!("scene-profile-unused", profile = "Sunday morning slow songs"), msg!("scene-profile-unsupported", profile = "Music", count = 2_i64, rooms = "Room number 1 and Room number 2"), msg!("scene-plan-together", lead = "Room number 1"), msg!("window-scene-undo-hint")), ok: true, undoable: true });
        }
        if has("partly") {
            self.shown = Some(Shown { text: format!("{}\n  {}\n  {}", msg!("scene-partly-on", name = "Evening"), msg!("scene-plan-volume", room = "Room number 1", level = 20), msg!("window-scene-undo-failed-group", room = "Room number 2", why = "no answer")), ok: false, undoable: true });
        }
        if has("ask") && !self.asking.is_open() {
            let q = Question::new(vec!["Room number 1".into(), "Room number 2".into()], None, Some(("Room number 1".into(), "Jazz".into(), 12)));
            let said = q.text();
            self.asking.ask_about_with("run", msg!("window-scene-run-title"), "Evening", move |n| msg!("window-scene-run-question", said = said.as_str(), name = n), egui::Id::NULL.with("scenes-run"), (msg!("window-scene-run-yes"), msg!("window-scene-run-no")));
            self.pending = Some(Pending::Run("Evening".into(), q));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeSpeaker, MemStore};
    use crate::app::ports::{Speaker, Store};
    use crate::domain::scene::{Scene, SceneRoom};

    fn player(room: &str, uuid: &str, n: u8) -> Player {
        Player { address: format!("192.0.2.{n}"), uuid: uuid.into(), room: room.into() }
    }

    /// Kitchen (the page's room), Living Room and Office, each alone, at 10, 15 and 30, and a scene "Dinner" for the first two at 20 and 25.
    struct House {
        sp: Arc<FakeSpeaker>,
        living: Arc<FakeSpeaker>,
        store: Arc<MemStore>,
        scenes: Scenes,
    }

    fn house_with(demo: bool, seed: bool) -> House {
        let (k, l, o) = (player("Kitchen", "RINCON_K", 1), player("Living Room", "RINCON_L", 2), player("Office", "RINCON_O", 3));
        let sp = Arc::new(FakeSpeaker::with_player(k.clone()));
        let living = Arc::new(FakeSpeaker::with_player(l.clone()));
        let office = Arc::new(FakeSpeaker::with_player(o.clone()));
        sp.plays_session("x-rincon-queue:RINCON_K#0");
        living.plays_session("x-rincon-queue:RINCON_L#0");
        office.plays_session("x-rincon-queue:RINCON_O#0");
        sp.set_layout_rooms(vec![k.clone(), l.clone(), o.clone()]);
        for (p, v) in [(&k, 10), (&l, 15), (&o, 30)] {
            sp.set_room_volume(p, v).unwrap();
        }
        let store = Arc::new(MemStore::default());
        if seed {
            let rooms = vec![SceneRoom { uuid: "RINCON_K".into(), room: "Kitchen".into(), volume: Some(20) }, SceneRoom { uuid: "RINCON_L".into(), room: "Living Room".into(), volume: Some(25) }];
            store.save_scenes(&[Scene { name: "Dinner".into(), rooms, profile: None, favourite: None }]).unwrap();
        }
        let (a, b, c) = (sp.clone(), living.clone(), office.clone());
        let open: Opener = Arc::new(move |p: Player| match p.uuid.as_str() {
            "RINCON_L" => Box::new(b.clone()) as Box<dyn QueueSpeaker>,
            "RINCON_O" => Box::new(c.clone()),
            _ => Box::new(a.clone()),
        });
        let scenes = Scenes::start(&egui::Context::default(), sp.clone(), store.clone(), open, demo);
        House { sp, living, store, scenes }
    }

    fn house() -> House {
        house_with(false, true)
    }

    impl House {
        /// Take in what the worker says until `until` holds (a failure after five seconds).
        fn wait(&mut self, what: &str, until: impl Fn(&Scenes) -> bool) {
            let limit = Instant::now() + Duration::from_secs(5);
            loop {
                self.scenes.drain();
                if until(&self.scenes) {
                    return;
                }
                assert!(Instant::now() < limit, "gave up waiting for {what}");
                thread::sleep(Duration::from_millis(5));
            }
        }
        fn settle(&mut self) {
            self.wait("the worker to be idle", |s| !s.busy() && s.reads.load(Ordering::SeqCst) == 0 && s.working.is_none());
        }
        fn volumes(&self) -> (i64, i64) {
            (self.sp.volume_of("RINCON_K"), self.sp.volume_of("RINCON_L"))
        }
        fn said(&self) -> String {
            self.scenes.shown.as_ref().map(|s| s.text.clone()).unwrap_or_default()
        }
    }

    // the list

    #[test]
    fn the_page_reads_the_list_on_the_worker() {
        let mut h = house();
        h.wait("the list", |s| s.page.is_some());
        let Some(Page::Scenes(rows)) = &h.scenes.page else { panic!("scenes expected") };
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "Dinner");
    }

    #[test]
    fn a_damaged_list_shows_what_to_do_and_a_save_never_writes_over_it() {
        let h0 = house_with(false, true);
        h0.store.fail_scene_loads.store(true, std::sync::atomic::Ordering::SeqCst);
        let mut h = h0;
        h.scenes.read(Job::Reload);
        h.wait("the damaged list", |s| matches!(s.page, Some(Page::Damaged(_))));
        let Some(Page::Damaged(text)) = &h.scenes.page else { unreachable!() };
        assert!(!text.contains(".txt") && !text.contains("sonostune "), "{text}");
        // a save is stopped, and the damaged list is as it was
        h.scenes.form.name = "Late".into();
        h.scenes.press_save();
        h.settle();
        assert!(!h.scenes.shown.as_ref().unwrap().ok, "{}", h.said());
        h.store.fail_scene_loads.store(false, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(h.store.load_scenes().unwrap().len(), 1, "nothing was written over it");
    }

    // running

    #[test]
    fn one_tap_runs_a_scene_and_says_what_was_done_with_undo_offered() {
        let mut h = house();
        h.scenes.press_run("Dinner");
        assert!(h.scenes.busy() && h.scenes.working == Some(Work::Run("Dinner".into())), "the page says it works from the press");
        h.settle();
        assert_eq!(h.volumes(), (20, 25));
        let shown = h.scenes.shown.as_ref().unwrap();
        assert!(shown.ok && shown.undoable, "{}", shown.text);
        assert!(!shown.text.contains("sonostune "), "{}", shown.text);
    }

    #[test]
    fn while_a_scene_runs_a_second_press_starts_nothing() {
        let mut h = house();
        h.scenes.press_run("Dinner");
        h.scenes.press_run("Dinner");
        h.scenes.press_undo();
        h.scenes.press_save();
        h.settle();
        assert_eq!(h.volumes(), (20, 25));
        // one run, so one undo step, and Undo was never sent: the volumes are still the scene's
        assert!(h.scenes.shown.as_ref().unwrap().undoable);
    }

    #[test]
    fn a_scene_that_needs_a_yes_asks_first_and_the_answer_decides() {
        let mut h = house();
        h.living.plays_session(&player("Living Room", "RINCON_L", 2).tv_uri());
        h.scenes.press_run("Dinner");
        h.wait("the question", |s| s.question_open());
        assert_eq!(h.volumes(), (10, 15), "nothing changed before the answer");
        assert!(h.scenes.working.is_none(), "the page waits for the person, not for the worker");
        // no
        h.scenes.close_question();
        h.settle();
        assert!(!h.scenes.question_open());
        assert_eq!(h.volumes(), (10, 15));
        // again, and yes
        h.scenes.press_run("Dinner");
        h.wait("the question", |s| s.question_open());
        h.scenes.asking.close();
        h.scenes.answered(true);
        h.settle();
        assert_eq!(h.volumes(), (20, 25), "after the yes it ran");
    }

    #[test]
    fn a_run_that_stops_says_so_and_offers_no_undo() {
        let mut h = house();
        h.sp.group_at(&player("Living Room", "RINCON_L", 2), &[(&player("Living Room", "RINCON_L", 2), 15), (&player("Office", "RINCON_O", 3), 30)]);
        h.sp.set_layout_rooms(vec![player("Kitchen", "RINCON_K", 1), player("Living Room", "RINCON_L", 2), player("Office", "RINCON_O", 3)]);
        h.scenes.press_run("Dinner");
        h.settle();
        let shown = h.scenes.shown.as_ref().unwrap();
        assert!(!shown.ok && !shown.undoable && shown.text.contains("Office"), "{}", shown.text);
        assert_eq!(h.volumes(), (10, 15));
    }

    #[test]
    fn undo_puts_back_and_then_is_gone() {
        let mut h = house();
        h.scenes.press_run("Dinner");
        h.settle();
        h.scenes.press_undo();
        h.settle();
        assert_eq!(h.volumes(), (10, 15));
        let shown = h.scenes.shown.as_ref().unwrap();
        assert!(shown.ok && !shown.undoable, "{}", shown.text);
    }

    // saving and removing

    #[test]
    fn save_keeps_the_group_clears_the_name_and_shows_the_scene() {
        let mut h = house();
        h.wait("the list", |s| s.page.is_some());
        h.scenes.form.name = "  Late  ".into();
        h.scenes.press_save();
        h.settle();
        assert!(h.scenes.shown.as_ref().unwrap().ok, "{}", h.said());
        assert!(h.scenes.form.name.is_empty());
        let names: Vec<String> = h.store.load_scenes().unwrap().into_iter().map(|s| s.name).collect();
        assert_eq!(names, ["Dinner", "Late"]);
        let Some(Page::Scenes(rows)) = &h.scenes.page else { panic!("scenes expected") };
        assert_eq!(rows.len(), 2, "the list on the page is read again");
    }

    #[test]
    fn a_name_is_needed_and_nothing_is_sent_without_one() {
        let mut h = house();
        h.scenes.form.name = "   ".into();
        h.scenes.press_save();
        assert!(h.scenes.working.is_none());
        let shown = h.scenes.shown.as_ref().unwrap();
        assert!(!shown.ok && !shown.text.is_empty());
        h.settle();
        assert_eq!(h.store.load_scenes().unwrap().len(), 1);
    }

    #[test]
    fn a_name_that_is_taken_asks_before_replacing() {
        let mut h = house();
        h.scenes.form.name = "dinner".into();
        h.scenes.press_save();
        h.wait("the question", |s| s.question_open());
        assert_eq!(h.store.load_scenes().unwrap()[0].rooms.len(), 2, "the old scene is kept while the question is up");
        // no: nothing changes
        h.scenes.close_question();
        h.settle();
        assert_eq!(h.store.load_scenes().unwrap()[0].name, "Dinner");
        // yes: it is replaced by the rooms as they are
        h.scenes.form.name = "dinner".into();
        h.scenes.press_save();
        h.wait("the question", |s| s.question_open());
        h.scenes.asking.close();
        h.scenes.answered(true);
        h.settle();
        let all = h.store.load_scenes().unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].rooms.len(), 1, "Kitchen plays alone now, so the new scene has one room");
    }

    #[test]
    fn remove_asks_and_only_a_yes_removes() {
        let mut h = house();
        h.wait("the list", |s| s.page.is_some());
        h.scenes.press_remove("Dinner");
        assert!(h.scenes.question_open());
        h.scenes.close_question();
        h.settle();
        assert_eq!(h.store.load_scenes().unwrap().len(), 1);
        h.scenes.press_remove("Dinner");
        h.scenes.asking.close();
        h.scenes.answered(true);
        h.settle();
        assert!(h.store.load_scenes().unwrap().is_empty());
        let Some(Page::Scenes(rows)) = &h.scenes.page else { panic!("scenes expected") };
        assert!(rows.is_empty());
        assert!(h.sp.changes().is_empty(), "no speaker was touched");
    }

    #[test]
    fn the_form_keeps_what_it_is_asked_to() {
        let mut h = house();
        h.wait("the list", |s| s.page.is_some());
        h.scenes.read(Job::Options);
        h.wait("the options", |s| s.options.is_some());
        h.scenes.form.sound = Sound::ThisRoom;
        assert!(h.scenes.keep_of().sound);
        h.scenes.form.sound = Sound::Profile;
        h.scenes.form.profile = 2;
        assert_eq!(h.scenes.keep_of().profile.as_deref(), Some("music"));
        h.scenes.form.sound = Sound::AsItIs;
        assert!(h.scenes.keep_of().profile.is_none() && !h.scenes.keep_of().sound);
    }

    // the demo

    /// The list of favourites can change after the form read it: the scene keeps the one that was picked, never what has its number now.
    #[test]
    fn the_favourite_that_was_picked_is_kept_by_its_title() {
        let mut h = house();
        h.wait("the list", |s| s.page.is_some());
        let options = |l: &[&str]| Options { profiles: vec!["music".into()], favourites: Ok(l.iter().map(|t| t.to_string()).collect()) };
        h.scenes.took(Said::Options(options(&["Radio 2", "Jazz", "538", "Mix", "mix"])));
        let keeps = |h: &mut House, n: usize| {
            h.scenes.form.favourite = n;
            h.scenes.keep_of().favourite
        };
        assert_eq!(keeps(&mut h, 0), None);
        assert_eq!(keeps(&mut h, 2).as_deref(), Some("Jazz"));
        assert_eq!(keeps(&mut h, 3).as_deref(), Some("3"), "a title that reads as a number goes by its number");
        assert_eq!(keeps(&mut h, 5).as_deref(), Some("5"), "and so do two with the same title");
        assert_eq!(keeps(&mut h, 4).as_deref(), Some("4"), "also when only the capitals tell them apart, whichever of the two is picked");
        h.scenes.form.favourite = 2;
        h.scenes.took(Said::Options(options(&["News", "Radio 2", "Jazz"])));
        assert_eq!(h.scenes.form.favourite, 3, "the pick follows its title");
        h.scenes.took(Said::Options(options(&["News", "Radio 2", "Other"])));
        // a profile that is new comes before the one that was picked: the same one stays picked
        h.scenes.form.profile = 0;
        h.scenes.took(Said::Options(Options { profiles: vec!["evening".into(), "music".into()], ..options(&["News"]) }));
        assert_eq!(h.scenes.form.profile, 1, "music is still picked");
        // the one that was picked is gone from the list (a restore can change it): nothing is picked, and the scene would keep no sound
        h.scenes.form.sound = Sound::Profile;
        h.scenes.took(Said::Options(Options { profiles: vec!["evening".into(), "quiet".into()], ..options(&["News"]) }));
        assert_eq!(h.scenes.form.sound, Sound::AsItIs, "the sound is not another profile by its place in the list");
        assert_eq!(h.scenes.keep_of().profile, None);
        // one that is still there stays picked as a profile
        h.scenes.form.sound = Sound::Profile;
        h.scenes.form.profile = 1;
        h.scenes.took(Said::Options(Options { profiles: vec!["evening".into(), "quiet".into()], ..options(&["News"]) }));
        assert_eq!((h.scenes.form.sound, h.scenes.keep_of().profile.as_deref()), (Sound::Profile, Some("quiet")));
        assert_eq!(h.scenes.form.favourite, 0, "gone: nothing is picked");
    }

    #[test]
    fn what_a_press_came_to_is_said_beside_what_was_pressed() {
        let mut h = house();
        h.wait("the list", |s| s.page.is_some());
        h.scenes.press_run("Dinner");
        h.settle();
        assert_eq!(h.scenes.place, Place::Row("Dinner".into()));
        h.scenes.press_undo();
        h.settle();
        assert_eq!(h.scenes.place, Place::Row("Dinner".into()), "Undo is said where Undo was");
        h.scenes.press_save();
        assert_eq!(h.scenes.place, Place::Form, "also when there is no name yet");
        // drawn in every place, also for a scene that is gone and a list that can't be read
        let first = h.said().lines().next().unwrap().to_string();
        for place in [Place::Top, Place::Row("Dinner".into()), Place::Row("Gone".into()), Place::Form] {
            for damaged in [false, true] {
                h.scenes.place = place.clone();
                h.scenes.page = Some(if damaged { Page::Damaged("can't be read".into()) } else { work::page(&*h.store) });
                let ctx = egui::Context::default();
                let mut out = ctx.run_ui(egui::RawInput::default(), |ui| h.scenes.ui(ui));
                out.textures_delta.clear(); // egui stops the test when nobody takes the pictures
                let count = out.shapes.iter().filter(|c| matches!(&c.shape, egui::Shape::Text(t) if t.galley.text() == first)).count();
                assert_eq!(count, 1, "{place:?}, damaged {damaged}");
            }
        }
    }

    #[test]
    fn the_demo_shows_its_made_up_scene_and_saves_and_removes_nothing() {
        let store = Arc::new(MemStore::default());
        let sp = Arc::new(FakeSpeaker::new());
        let open: Opener = Arc::new({
            let sp = sp.clone();
            move |_| Box::new(sp.clone())
        });
        let mut scenes = Scenes::start(&egui::Context::default(), sp, store.clone(), open, true);
        let limit = Instant::now() + Duration::from_secs(5);
        while scenes.page.is_none() && Instant::now() < limit {
            scenes.drain();
            thread::sleep(Duration::from_millis(5));
        }
        let Some(Page::Scenes(rows)) = &scenes.page else { panic!("scenes expected") };
        assert_eq!(rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["Evening"]);
        scenes.form.name = "Mine".into();
        scenes.press_save();
        assert!(!scenes.shown.as_ref().unwrap().ok && scenes.working.is_none(), "refused, and nothing was sent");
        scenes.press_remove("Evening");
        assert!(!scenes.question_open(), "no question about something that is not done");
        assert!(!scenes.shown.as_ref().unwrap().text.contains("sonostune "));
        assert_eq!(store.load_scenes().unwrap().len(), 1);
        assert_eq!(store.load_scenes().unwrap()[0].name, "Evening");
    }

    // closing the window

    /// A slow read of the list must not keep a window open, and a press must, also when it still waits behind that read.
    #[test]
    fn a_window_waits_for_what_was_pressed_and_not_for_a_read() {
        let mut h = house();
        h.settle();
        // a worker that never gets round to anything
        let (tx, _never) = channel();
        h.scenes.job_tx = tx;
        h.scenes.read(Job::Reload);
        h.scenes.read(Job::Options);
        assert!(!h.scenes.busy() && h.scenes.hand_over().is_none(), "a read changes nothing, so nothing waits for it");
        h.scenes.press_run("Dinner");
        assert!(h.scenes.busy(), "a pressed scene is waited for");
    }

    #[test]
    fn a_ticket_ends_the_work_even_when_the_work_panics() {
        let busy = Arc::new(AtomicUsize::new(1));
        let ticket = Ticket(busy.clone());
        let result = thread::spawn(move || {
            let _t = ticket;
            panic!("the work went wrong");
        })
        .join();
        assert!(result.is_err());
        assert_eq!(busy.load(Ordering::SeqCst), 0, "a panic does not leave the window waiting for ever");
    }

    /// When the worker is gone, every press says so and the page never waits for an answer that can't come.
    #[test]
    fn a_page_whose_worker_is_gone_says_so_on_every_press_and_stays_usable() {
        let mut h = house();
        h.wait("the list", |s| s.page.is_some());
        // the worker's ends of both lines go, as when it panicked
        h.scenes.job_tx = channel().0;
        h.scenes.said_rx = channel().1;
        h.scenes.press_run("Dinner");
        for _ in 0..3 {
            h.scenes.drain();
            assert!(h.scenes.working.is_none() && !h.scenes.busy(), "nothing is waited for");
            assert_eq!(h.said(), crate::ui::gui::worker_gone());
            h.scenes.shown = None;
            h.scenes.press_run("Dinner");
        }
    }

    #[test]
    fn closing_in_the_middle_of_a_run_waits_for_it_and_leaves_no_room_half_changed() {
        let mut h = house();
        h.wait("the list", |s| s.page.is_some());
        // the first volume waits for this test, so a fast run can't be over before it looks
        let (go, gate) = channel::<()>();
        let gate = std::sync::Mutex::new(gate);
        h.sp.after_step(move |step| {
            if step == "volume" {
                let _ = gate.lock().unwrap().recv_timeout(Duration::from_secs(20));
            }
        });
        h.scenes.press_run("Dinner");
        // the window is told to close right now: it must wait, and the wait ends with the run over
        assert!(h.scenes.busy(), "busy from the press, before the worker has begun");
        let release = thread::spawn(move || {
            thread::sleep(Duration::from_millis(100));
            drop(go);
        });
        h.scenes.stop_and_wait(Duration::from_secs(20));
        assert!(!h.scenes.busy());
        release.join().unwrap();
        assert_eq!(h.volumes(), (20, 25), "all of the rooms, not some");
        assert!(h.store.load_scene_undo().unwrap().is_some(), "and the way back was kept");
    }

    #[test]
    fn a_run_goes_on_when_the_page_is_gone() {
        let h = house();
        let busy = h.scenes.busy.clone();
        let mut scenes = h.scenes;
        scenes.press_run("Dinner");
        drop(scenes);
        let limit = Instant::now() + Duration::from_secs(5);
        while busy.load(Ordering::SeqCst) > 0 && Instant::now() < limit {
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(busy.load(Ordering::SeqCst), 0);
        assert_eq!((h.sp.volume_of("RINCON_K"), h.sp.volume_of("RINCON_L")), (20, 25));
        assert!(h.store.load_scene_undo().unwrap().is_some());
    }

    // what nobody is there to hear

    use crate::ui::gui::panel::{endings_turn, left_said, take_left_said};

    /// What was kept for the next room about this scene (other tests may leave things there too).
    fn kept_about(scene: &str) -> Vec<String> {
        left_said().into_iter().filter(|s| s.contains(&format!("scene {scene}:"))).collect()
    }

    fn playlist() -> crate::domain::library::Entry {
        crate::domain::library::Entry { id: "SQ:1".into(), title: "Playlist".into(), uri: "file:///jukebox/1.m3u".into(), meta: "<DIDL-Lite/>".into(), kind: crate::domain::library::Kind::Playlist, ..Default::default() }
    }

    /// A run that is partly done after the page was left: the worker keeps what it comes to, with the room and the scene.
    #[test]
    fn a_run_that_fails_after_the_page_is_gone_is_kept_for_the_next_room() {
        let _turn = endings_turn();
        take_left_said();
        let mut h = house();
        h.wait("the list", |s| s.page.is_some());
        let (go, gate) = channel::<()>();
        let (started_tx, started) = channel::<()>();
        let gate = std::sync::Mutex::new(gate);
        h.sp.after_step(move |step| {
            if step == "volume" {
                let _ = started_tx.send(());
                let _ = gate.lock().unwrap().recv_timeout(Duration::from_secs(20));
            }
        });
        h.sp.fail_volume_of("RINCON_L");
        let busy = h.scenes.busy.clone();
        h.scenes.press_run("Dinner");
        started.recv_timeout(Duration::from_secs(20)).expect("the run is under way");
        drop(h.scenes);
        assert!(kept_about("Dinner").is_empty(), "nothing to say yet");
        go.send(()).unwrap();
        let until = Instant::now() + Duration::from_secs(20);
        while busy.load(Ordering::SeqCst) > 0 && Instant::now() < until {
            thread::sleep(Duration::from_millis(5));
        }
        let kept = kept_about("Dinner");
        assert_eq!(kept.len(), 1, "{kept:?}");
        assert!(kept[0].starts_with("Earlier in Kitchen, scene Dinner: ") && kept[0].contains("Living Room"), "{kept:?}");
        assert!(!kept[0].contains("sonostune "), "no command to type: {kept:?}");
    }

    /// What the worker said and nobody read is kept when the page goes: a stop, and a question that nobody can answer (not run).
    #[test]
    fn an_answer_nobody_read_is_kept_when_the_page_goes_and_a_question_counts_as_not_run() {
        let _turn = endings_turn();
        take_left_said();
        let mut h = house();
        h.wait("the list", |s| s.page.is_some());
        // a scene that needs a yes: its favourite would replace the songs in the queue
        let rooms = vec![SceneRoom { uuid: "RINCON_K".into(), room: "Kitchen".into(), volume: Some(20) }];
        h.store.save_scenes(&[Scene { name: "Mix".into(), rooms, profile: None, favourite: Some("Playlist".into()) }]).unwrap();
        h.sp.put_library(crate::app::favourites::FAVOURITES, vec![playlist()]);
        h.sp.add_item_to_queue(&crate::domain::Media { uri: "x-file-cifs://a".into(), meta: String::new() }).unwrap();
        h.scenes.press_run("Mix");
        let until = Instant::now() + Duration::from_secs(5);
        while h.scenes.busy() && Instant::now() < until {
            thread::sleep(Duration::from_millis(5));
        }
        assert!(!h.scenes.busy(), "the worker has answered");
        h.scenes.working = None;
        h.scenes.press_run("Gone");
        while h.scenes.busy() && Instant::now() < until {
            thread::sleep(Duration::from_millis(5));
        }
        assert!(kept_about("Mix").is_empty() && kept_about("Gone").is_empty(), "the page is still here to hear it");
        let sp = h.sp.clone();
        drop(h);
        let ask = kept_about("Mix");
        assert_eq!(ask.len(), 1, "{ask:?}");
        assert!(ask[0].starts_with("Earlier in Kitchen, scene Mix: ") && ask[0].contains("was not done"), "{ask:?}");
        assert_eq!(sp.queue_size().unwrap(), 1, "nothing was changed");
        assert_eq!(kept_about("Gone").len(), 1, "a scene that is not there is said too: {:?}", left_said());
    }

    /// A success, and a read, say nothing to nobody.
    #[test]
    fn a_success_after_the_page_is_gone_says_nothing() {
        let _turn = endings_turn();
        take_left_said();
        let mut h = house();
        h.wait("the list", |s| s.page.is_some());
        let busy = h.scenes.busy.clone();
        h.scenes.press_run("Dinner");
        let until = Instant::now() + Duration::from_secs(5);
        while busy.load(Ordering::SeqCst) > 0 && Instant::now() < until {
            thread::sleep(Duration::from_millis(5));
        }
        let volumes = h.volumes();
        drop(h.scenes);
        assert!(kept_about("Dinner").is_empty() && !left_said().iter().any(|s| s.contains("Kitchen") && s.contains("Dinner")), "{:?}", left_said());
        assert_eq!(volumes, (20, 25));
    }

    /// Undo and Remove are kept too, a remove with its scene's name and an undo without one.
    #[test]
    fn an_undo_and_a_remove_that_fail_after_the_page_is_gone_are_kept() {
        let _turn = endings_turn();
        take_left_said();
        keep_unheard(&(Said::Undone(work::Done { text: "Couldn't put it back".into(), ok: false, undoable: true }), None), "Kitchen");
        keep_unheard(&(Said::Removed(Err("Couldn't remove it".into())), Some("Dinner".into())), "Kitchen");
        keep_unheard(&(Said::Removed(Ok("Removed".into())), Some("Dinner".into())), "Kitchen");
        keep_unheard(&(Said::Undone(work::Done { text: "Back".into(), ok: true, undoable: false }), None), "Kitchen");
        let kept = left_said();
        assert!(kept.contains(&"Earlier in Kitchen: Couldn't put it back".to_string()), "{kept:?}");
        assert!(kept.contains(&"Earlier in Kitchen, scene Dinner: Couldn't remove it".to_string()), "{kept:?}");
        assert!(!kept.iter().any(|s| s.contains("Removed") || s.contains("Back")), "a success says nothing: {kept:?}");
        take_left_said();
    }

    /// The scene an Undo was for may be removed while it ran: its answer is still drawn, above the list.
    #[test]
    fn the_undo_of_a_scene_that_was_removed_meanwhile_is_still_shown() {
        let mut h = house();
        h.wait("the list", |s| s.page.is_some());
        h.scenes.press_run("Dinner");
        h.settle();
        h.store.save_scenes(&[]).unwrap();
        h.scenes.read(Job::Reload);
        h.wait("the list without it", |s| matches!(&s.page, Some(Page::Scenes(rows)) if rows.is_empty()));
        h.scenes.press_undo();
        h.settle();
        assert_eq!(h.scenes.place, Place::Row("Dinner".into()), "Undo is said where the scene was");
        let first = h.said().lines().next().unwrap().to_string();
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| h.scenes.ui(ui));
        out.textures_delta.clear();
        let count = out.shapes.iter().filter(|c| matches!(&c.shape, egui::Shape::Text(t) if t.galley.text() == first)).count();
        assert_eq!(count, 1, "{first}");
    }
}
