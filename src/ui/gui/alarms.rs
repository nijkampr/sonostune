//! The alarms of the house: a list with an on/off button each, a way to remove
//! one (after a second press) and a row to add one that plays the Sonos chime.
//!
//! The speaker is read on a worker thread (when the window opens, after every
//! change, and every 15 s), so the window never waits on the network. What is
//! said about an alarm comes from `domain::alarm`; this file only draws.

use crate::app::ports::Device;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use eframe::egui;

use super::theme::{mono, mono_sized, primary, folded, toggle, MUTED, PAPER};
use crate::app::alarms::{self, Listing};
use crate::app::favourites;
use crate::domain::library::Entry;
use crate::domain::now::clean_text;
use crate::domain::alarm::{Recurrence, TimeOfDay, DEFAULT_VOLUME};
use crate::i18n::{list_comma, msg};

const EVERY: Duration = Duration::from_secs(15);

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
    /// The favourite to play, by its place in the list that was shown and the title shown there, or the chime.
    Add(TimeOfDay, Recurrence, Option<(usize, String)>, Vec<String>),
    /// The part is on the screen again: read now.
    Look,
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
    /// What the new alarm plays: 0 is the chime, n is the nth favourite.
    music: usize,
    /// What is typed in the add row.
    time: String,
    /// Which of the menu's choices is picked.
    days: usize,
    /// The other rooms that ring with the new alarm, by name.
    with: Vec<String>,
    /// The alarm whose remove button was pressed once.
    confirm: Option<String>,
}

impl Alarms {
    pub fn start(ctx: &egui::Context, sp: Arc<dyn Device>) -> Alarms {
        let (list_tx, list_rx) = channel();
        let (job_tx, job_rx) = channel::<Job>();
        let (msg_tx, msg_rx) = channel();
        let (fav_tx, fav_rx) = channel();
        let ctx = ctx.clone();
        let (shown, gate) = super::shown::Part::new();
        thread::spawn(move || {
            let me = sp.player().clone();
            let mut job: Option<Job> = None;
            let mut entries: Vec<Entry> = Vec::new();
            loop {
                if let Some(j) = job.take() {
                    // the speaker's list as it is now, not as it was a few seconds ago
                    let fresh = match &j {
                        Job::Add(_, _, Some(_), _) => read_favourites(&*sp, &mut entries, &fav_tx),
                        _ => Ok(()),
                    };
                    let look = matches!(j, Job::Look);
                    let said = match j {
                        _ if fresh.is_err() => Err(fresh.unwrap_err()),
                        Job::Look => Ok(String::new()),
                        Job::Set(id, on) => alarms::set_enabled_under(&*sp, &*super::store(), &me, &id, on),
                        Job::Remove(id) => alarms::remove_under(&*sp, &*super::store(), &me, &id),
                        Job::Add(time, days, None, with) => alarms::add_under(&*sp, &*super::store(), &me, time, &days, DEFAULT_VOLUME, None, &with),
                        Job::Add(time, days, Some((index, title)), with) => alarms::program_at(&entries, index, &title).and_then(|p| alarms::add_under(&*sp, &*super::store(), &me, time, &days, DEFAULT_VOLUME, Some(&p), &with)),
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
        Alarms { shown, listing: None, problem: None, list_rx, job_tx, msg_rx, fav_rx, favourites: Vec::new(), music: 0, time: String::new(), days: 0, with: Vec::new(), confirm: None }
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
                    self.with.retain(|w| l.rooms.contains(w));
                    self.listing = Some(l);
                    self.problem = None;
                }
                // what is shown stays as it was
                Err(e) => self.problem = Some(e),
            }
        }
        let mut said = Vec::new();
        if let Some(list) = self.fav_rx.try_iter().last() {
            // the pick follows its favourite; one that can't be found again is cleared, and that is said
            match alarms::keep_pick(&self.favourites, self.music.checked_sub(1), &list) {
                Ok(pick) => self.music = pick.map_or(0, |i| i + 1),
                Err(e) => {
                    self.music = 0;
                    said.push(Err(e));
                }
            }
            self.favourites = list;
        }
        said.extend(self.msg_rx.try_iter());
        said
    }

    /// Draws the section. Returns a sentence for the status line when what was typed can't be used.
    pub fn ui(&mut self, ui: &mut egui::Ui) -> Option<Result<String, String>> {
        if !folded(ui, "alarms", &msg!("window-section-alarms"), None) {
            return None;
        }
        // only a part that is open is on the screen: the worker reads for it then
        self.shown.drawn();
        if let Some(p) = &self.problem {
            ui.label(mono_sized(msg!("window-alarms-cant-read"), 10.5).color(PAPER)).on_hover_text(p);
        }
        let Some(listing) = self.listing.clone() else {
            if self.problem.is_none() {
                ui.label(mono(msg!("window-alarms-reading")));
            }
            return None;
        };
        let mut job = None;
        if listing.rows.is_empty() {
            ui.label(mono(msg!("window-alarms-none")));
        }
        for r in &listing.rows {
            let a = &r.alarm;
            ui.horizontal(|ui| {
                let on = a.enabled;
                if toggle(ui, &if on { msg!("window-switch-on") } else { msg!("window-switch-off") }, on).on_hover_text(if on { msg!("window-alarm-turn-off-tip") } else { msg!("window-alarm-turn-on-tip") }).clicked() {
                    job = Some(Job::Set(a.id.clone(), !on));
                }
                ui.label(mono(a.time_words()).color(if on { PAPER } else { MUTED }));
                ui.label(mono_sized(a.days().words(), 10.5).color(if on { PAPER } else { MUTED }));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.confirm.as_deref() == Some(a.id.as_str()) {
                        if toggle(ui, &msg!("window-alarm-keep"), false).clicked() {
                            self.confirm = None;
                        }
                        if primary(ui, &msg!("window-alarm-yes-remove"), false).clicked() {
                            job = Some(Job::Remove(a.id.clone()));
                            self.confirm = None;
                        }
                    } else if toggle(ui, &msg!("window-alarm-remove"), false).on_hover_text(msg!("window-alarm-remove-tip")).clicked() {
                        self.confirm = Some(a.id.clone());
                    }
                });
            });
            ui.label(mono_sized(alarm_detail(&a.plays(), a.volume_percent().map(|v| v as i64), r.room.as_deref()), 10.0).color(MUTED));
            if let Some(also) = also_in(r) {
                ui.label(mono_sized(also, 10.0).color(MUTED));
            }
            ui.add_space(4.0);
        }
        if listing.unreadable > 0 {
            ui.label(mono_sized(unreadable_note(listing.unreadable), 10.0).color(MUTED));
        }

        let mut said = None;
        let presets = Recurrence::presets();
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.time).hint_text("07:30").desired_width(52.0));
            egui::ComboBox::from_id_salt("alarm_days").selected_text(mono_sized(presets[self.days].words(), 11.0)).show_ui(ui, |ui| {
                for (i, p) in presets.iter().enumerate() {
                    ui.selectable_value(&mut self.days, i, p.words());
                }
            });
            if !self.favourites.is_empty() {
                let shown = |i: usize| if i == 0 { msg!("window-alarm-music-chime") } else { clean_text(&self.favourites[i - 1]) };
                let picked = egui::ComboBox::from_id_salt("alarm_music").width(150.0).selected_text(mono_sized(shown(self.music), 11.0)).show_ui(ui, |ui| {
                    for i in 0..=self.favourites.len() {
                        ui.selectable_value(&mut self.music, i, shown(i));
                    }
                });
                // the box is narrow: the whole title is on hover
                picked.response.on_hover_text(shown(self.music));
            }
            // another room can only ring with an alarm that repeats, so the choice is not there for "once"
            if !listing.rooms.is_empty() && presets[self.days] != Recurrence::Once {
                let shown = if self.with.is_empty() { msg!("window-alarm-with-none") } else { msg!("window-alarm-with-picked", rooms = list_comma(&self.with.iter().map(|w| clean_text(w)).collect::<Vec<_>>())) };
                let picked = egui::ComboBox::from_id_salt("alarm_with").width(150.0).selected_text(mono_sized(shown, 11.0)).show_ui(ui, |ui| {
                    for room in &listing.rooms {
                        let mut on = self.with.contains(room);
                        if ui.checkbox(&mut on, clean_text(room)).changed() {
                            if on {
                                self.with.push(room.clone());
                            } else {
                                self.with.retain(|w| w != room);
                            }
                        }
                    }
                });
                picked.response.on_hover_text(msg!("window-alarm-with-tip"));
            }
            if primary(ui, &msg!("window-alarm-add"), false).on_hover_text(msg!("window-alarm-add-tip")).clicked() {
                match (TimeOfDay::parse_typed(&self.time), alarms::pick_to_add(&self.favourites, self.music.checked_sub(1))) {
                    (Ok(t), Ok(pick)) => {
                        let with = if presets[self.days] == Recurrence::Once { Vec::new() } else { self.with.clone() };
                        job = Some(Job::Add(t, presets[self.days].clone(), pick, with));
                        self.time.clear();
                        self.with.clear();
                    }
                    (Err(e), _) | (_, Err(e)) => said = Some(Err(e)),
                }
            }
        });
        ui.label(mono_sized(msg!("window-alarm-footnote", volume = (DEFAULT_VOLUME as i64)), 10.0).color(MUTED));
        if let Some(j) = job {
            let _ = self.job_tx.send(j);
        }
        said
    }
}

/// The line under an alarm that rings in other rooms too, or nothing.
fn also_in(r: &alarms::Row) -> Option<String> {
    match (r.with.is_empty(), r.alarm.linked()) {
        (false, _) => Some(msg!("window-alarm-also", rooms = list_comma(&r.with.iter().map(|w| clean_text(w)).collect::<Vec<_>>()))),
        (true, true) => Some(msg!("window-alarm-also-grouped")),
        (true, false) => None,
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
    fn the_footnote_names_the_volume() {
        assert_eq!(msg!("window-alarm-footnote", volume = (DEFAULT_VOLUME as i64)), format!("times are the speaker's own clock. new alarms play the sonos chime or the favourite you pick, at volume {DEFAULT_VOLUME}."));
    }

    #[test]
    fn the_look_job_reads_again_and_says_nothing() {
        let sp: Arc<dyn Device> = Arc::new(crate::app::fakes::FakeSpeaker::new());
        let a = Alarms::start(&egui::Context::default(), sp);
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
}
