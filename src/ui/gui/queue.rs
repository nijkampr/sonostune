//! The speaker's own queue: the tracks in order, with the one that plays
//! marked, and buttons to play one, move it up or down, take it out, keep the
//! queue as a Sonos playlist or empty it (after a second press).
//!
//! The speaker is read on a worker thread (when the window opens, on "reload"
//! and after every change), so the window never waits on the network. Every
//! change is asked of the state of the queue the list was read in: a queue that
//! changed in the Sonos app is turned down and the list is read again. A room
//! that plays together with others shows the queue of the room that leads the
//! group. What is said comes from `app::queue_edit`; this file only draws.

use crate::app::ports::Device;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread;

use eframe::egui;

use super::theme::{prose, prose_sized, mono, mono_sized, primary, folded, toggle, ACCENT, MUTED, PAPER};
use crate::app::queue_edit::{self, Emptying, Snapshot};
use crate::domain::now::clean_text;
use crate::domain::playqueue::{self as pq, Block};
use crate::i18n::msg;
use crate::R;


/// The least a track's button is worth next to the remove button. With less room the remove button goes under the track.
const MIN_TRACK_WIDTH: f32 = 140.0;

enum Job {
    Reload,
    Play(Snapshot, usize),
    Remove(Snapshot, usize),
    Move(Snapshot, usize, usize),
    /// The room the person was asked about.
    Clear(String),
    /// The room the list was read from, the name, and whether the person agreed to a second playlist with it.
    Save(String, String, bool),
}

/// The queue as read, and what to tell about whose it is.
struct Shown {
    snap: Snapshot,
    /// Set when this room follows another one: whose queue this is.
    lead: Option<String>,
}

enum Said {
    Read(Result<Shown, String>),
    Done(Result<String, String>),
    /// A playlist with this name (the name typed) exists: ask before making a second one.
    Taken(String),
}

pub struct QueuePanel {
    shown: Option<Shown>,
    /// Why the last read failed, until a read works.
    problem: Option<String>,
    said_rx: Receiver<Said>,
    job_tx: Sender<Job>,
    /// A job is out: the buttons wait for the list to be read again.
    busy: bool,
    /// Emptying was pressed once: waiting for the second press.
    confirm_clear: bool,
    /// The phone: the track whose remove button was pressed once, waiting for the second press.
    confirm_remove: Option<usize>,
    /// The name typed for a playlist. It stays until saving works.
    name: String,
    /// A save is out: the name is cleared when it worked.
    saving: bool,
    /// What to ask when the name is taken.
    taken: Option<String>,
    /// The worker crashed and this was said.
    ended: bool,
}

/// The queue to work on: this room's, or the room that leads its group.
fn target(sp: &Arc<dyn Device>) -> R<(Arc<dyn Device>, Option<String>)> {
    let t = queue_edit::target(super::network(), &**sp)?;
    // the room we picked, when it leads or plays alone (always, in the demo); otherwise the room that leads
    let leader: Arc<dyn Device> = if t.player == *sp.player() { sp.clone() } else { Arc::new(crate::adapters::upnp::UpnpSpeaker::new(t.player)) };
    Ok((leader, t.note))
}

/// The window reads the list again by itself, so it need not name a command.
fn in_words(e: Box<dyn std::error::Error + Send + Sync>) -> String {
    let said = e.to_string();
    if queue_edit::is_changed(&*e) {
        return msg!("window-queue-changed");
    }
    said
}

impl QueuePanel {
    pub fn start(ctx: &egui::Context, sp: Arc<dyn Device>) -> QueuePanel {
        let (said_tx, said_rx) = channel();
        let (job_tx, job_rx) = channel::<Job>();
        let _ = job_tx.send(Job::Reload);
        let ctx = ctx.clone();
        thread::spawn(move || {
            while let Ok(job) = job_rx.recv() {
                let (q, lead) = match target(&sp) {
                    Ok(t) => t,
                    Err(e) => {
                        if said_tx.send(Said::Read(Err(e.to_string()))).is_err() {
                            break;
                        }
                        ctx.request_repaint();
                        continue;
                    }
                };
                let edit = match job {
                    Job::Reload => None,
                    Job::Play(s, n) => Some(queue_edit::play(&*q, &s, n)),
                    Job::Remove(s, n) => Some(queue_edit::remove(&*q, &s, Block { first: n, last: n })),
                    Job::Move(s, from, to) => Some(queue_edit::move_track(&*q, &s, from, to)),
                    Job::Clear(room) => Some(queue_edit::clear(&*q, &room)),
                    Job::Save(room, name, agreed) => match queue_edit::save_checked(&*q, &room, &name, agreed) {
                        Ok(queue_edit::Saved::Done(said)) => Some(Ok(said)),
                        Ok(queue_edit::Saved::NameTaken(_)) => {
                            let _ = said_tx.send(Said::Taken(clean_text(&name)));
                            None
                        }
                        Err(e) => Some(Err(e)),
                    },
                };
                if let Some(r) = edit {
                    let _ = said_tx.send(Said::Done(r.map_err(in_words)));
                }
                // the list is read again after every change: its update id is old now
                let read = queue_edit::read(&*q).map(|snap| Shown { snap, lead }).map_err(in_words);
                if said_tx.send(Said::Read(read)).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        QueuePanel { shown: None, problem: None, said_rx, job_tx, busy: true, confirm_clear: false, confirm_remove: None, name: String::new(), saving: false, taken: None, ended: false }
    }

    /// Take what the worker found. Returns what each change said, for the status line.
    /// Has the list been read (or said why it can't be)?
    #[cfg(test)]
    pub fn has_read(&self) -> bool {
        self.shown.is_some() || self.problem.is_some()
    }

    pub fn drain(&mut self) -> Vec<Result<String, String>> {
        let mut notes = Vec::new();
        let (said, gone) = super::take_all(&self.said_rx);
        if gone && !std::mem::replace(&mut self.ended, true) {
            self.busy = false;
            notes.push(Err(super::worker_gone()));
        }
        for s in said {
            match s {
                Said::Read(Ok(shown)) => {
                    self.shown = Some(shown);
                    self.problem = None;
                    self.busy = false;
                }
                // what is shown stays as it was
                Said::Read(Err(e)) => {
                    self.problem = Some(e);
                    self.busy = false;
                }
                Said::Done(r) => {
                    if std::mem::take(&mut self.saving) && r.is_ok() {
                        self.name.clear();
                    }
                    notes.push(r);
                }
                Said::Taken(name) => {
                    self.saving = false;
                    self.taken = Some(msg!("window-queue-name-taken", name = name));
                }
            }
        }
        notes
    }

    fn send(&mut self, job: Job) {
        self.busy = true;
        self.confirm_clear = false;
        self.confirm_remove = None;
        self.taken = None;
        self.saving = matches!(job, Job::Save(..));
        let _ = self.job_tx.send(job);
    }

    /// The phone's screen: each track is a button that plays it, with a button beside it that takes it out. What
    /// is read, and every change, is the same as in `ui`; moving, emptying and saving a playlist stay on the computer.
    pub fn phone_ui(&mut self, ui: &mut egui::Ui) {
        super::theme::section(ui, &msg!("window-section-queue"), self.shown.as_ref().map(|s| mono(&s.snap.room)));
        if let Some(p) = &self.problem {
            ui.label(prose_sized(msg!("window-queue-cant-read"), 12.0).color(PAPER)).on_hover_text(p);
            if super::phone::wide_button(ui, &msg!("window-try-again")).clicked() {
                self.send(Job::Reload);
            }
        }
        let Some(shown) = &self.shown else {
            if self.problem.is_none() {
                ui.label(mono(msg!("window-queue-reading")));
            }
            return;
        };
        let snap = shown.snap.clone();
        if let Some(lead) = &shown.lead {
            ui.label(prose_sized(lead, 12.0).color(MUTED));
        }
        let mut job = None;
        ui.add_enabled_ui(!self.busy, |ui| {
            if snap.tracks.is_empty() {
                ui.label(mono(msg!("window-queue-empty")));
                ui.label(prose_sized(msg!("window-queue-empty-hint"), 12.0).color(MUTED));
            }
            for (i, t) in snap.tracks.iter().enumerate() {
                let n = i + 1;
                let playing = snap.current == Some(n);
                let text = msg!("window-queue-row", place = (n as i64), track = pq::label(t));
                ui.horizontal_wrapped(|ui| {
                    let gap = ui.spacing().item_spacing.x;
                    let full = ui.available_width();
                    // the remove button is as wide as its word, whole; the track gets what is left, and when that is too little for a
                    // title the button goes under it
                    let remove_text = msg!("window-queue-remove");
                    let remove = super::theme::width_of(ui, mono_sized(&remove_text, 13.0)) + 2.0 * ui.spacing().button_padding.x + 2.0;
                    let beside = full - remove - gap;
                    let stacked = beside < MIN_TRACK_WIDTH;
                    let width = if stacked { full } else { beside };
                    if super::phone::list_button(ui, &text, width, playing).on_hover_text(msg!("window-queue-play-tip")).clicked() {
                        job = Some(Job::Play(snap.clone(), n));
                    }
                    // a finger lands on this one by accident: the first press asks
                    let width = if stacked { full } else { remove };
                    if super::phone::button_of_width(ui, &remove_text, width, self.confirm_remove == Some(n)).on_hover_text(msg!("window-queue-remove-tip")).clicked() {
                        self.confirm_remove = Some(n);
                    }
                });
                ui.label(mono_sized(pq::length(t), 10.0).color(MUTED));
                if self.confirm_remove == Some(n) {
                    if super::phone::wide_button(ui, &msg!("window-phone-queue-yes-remove")).clicked() {
                        job = Some(Job::Remove(snap.clone(), n));
                    }
                    if super::phone::wide_button(ui, &msg!("window-queue-keep-it")).clicked() {
                        self.confirm_remove = None;
                    }
                }
            }
            ui.add_space(6.0);
            if super::phone::wide_button(ui, &msg!("window-reload")).on_hover_text(msg!("window-queue-reload-tip")).clicked() {
                job = Some(Job::Reload);
            }
        });
        if let Some(j) = job {
            self.send(j);
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        if !folded(ui, "queue", &msg!("window-section-queue"), self.shown.as_ref().map(|s| mono(&s.snap.room))) {
            return;
        }
        if let Some(p) = &self.problem {
            ui.label(prose_sized(msg!("window-queue-cant-read"), 12.0).color(PAPER)).on_hover_text(p);
            if toggle(ui, &msg!("window-try-again"), false).clicked() {
                self.send(Job::Reload);
            }
        }
        let Some(shown) = &self.shown else {
            if self.problem.is_none() {
                ui.label(mono(msg!("window-queue-reading")));
            }
            return;
        };
        let snap = shown.snap.clone();
        if let Some(lead) = &shown.lead {
            ui.label(prose_sized(lead, 12.0).color(MUTED));
        }
        let mut job = None;
        ui.add_enabled_ui(!self.busy, |ui| {
            if snap.tracks.is_empty() {
                ui.label(mono(msg!("window-queue-empty")));
                ui.label(prose_sized(msg!("window-queue-empty-hint"), 12.0).color(MUTED));
            }
            egui::ScrollArea::vertical().id_salt("queue_rows").max_height(240.0).show(ui, |ui| {
                for (i, t) in snap.tracks.iter().enumerate() {
                    let n = i + 1;
                    ui.horizontal(|ui| {
                        let playing = snap.current == Some(n);
                        if toggle(ui, &msg!("window-play"), playing).on_hover_text(msg!("window-queue-play-tip")).clicked() {
                            job = Some(Job::Play(snap.clone(), n));
                        }
                        if n > 1 && toggle(ui, &msg!("window-queue-up"), false).on_hover_text(msg!("window-queue-up-tip")).clicked() {
                            job = Some(Job::Move(snap.clone(), n, n - 1));
                        }
                        if n < snap.tracks.len() && toggle(ui, &msg!("window-queue-down"), false).on_hover_text(msg!("window-queue-down-tip")).clicked() {
                            job = Some(Job::Move(snap.clone(), n, n + 1));
                        }
                        if toggle(ui, &msg!("window-queue-remove"), false).on_hover_text(msg!("window-queue-remove-tip")).clicked() {
                            job = Some(Job::Remove(snap.clone(), n));
                        }
                        let text = msg!("window-queue-row", place = (n as i64), track = pq::label(t));
                        let line = if playing { mono(text).color(ACCENT) } else { mono(text).color(PAPER) };
                        // the title is cut short to leave room for the length after it, which stays on the row
                        let length = mono_sized(pq::length(t), 10.0).color(MUTED);
                        let room = (ui.available_width() - super::theme::width_of(ui, length.clone()) - ui.spacing().item_spacing.x).max(40.0);
                        ui.scope(|ui| {
                            ui.set_max_width(room);
                            ui.add(egui::Label::new(line).truncate());
                        });
                        ui.label(length);
                    });
                }
            });
            ui.horizontal(|ui| {
                if toggle(ui, &msg!("window-reload"), false).on_hover_text(msg!("window-queue-reload-tip")).clicked() {
                    job = Some(Job::Reload);
                }
                if !snap.tracks.is_empty() && toggle(ui, &msg!("window-queue-empty-it-ask"), self.confirm_clear).clicked() {
                    self.confirm_clear = !self.confirm_clear;
                }
            });
            if self.confirm_clear {
                let ask = Emptying { room: snap.room.clone(), tracks: snap.tracks.len() };
                ui.label(prose(ask.notice()).color(ACCENT));
                ui.horizontal(|ui| {
                    if primary(ui, &msg!("window-queue-empty-it"), false).clicked() {
                        job = Some(Job::Clear(snap.room.clone()));
                    }
                    if toggle(ui, &msg!("window-queue-keep-it"), false).clicked() {
                        self.confirm_clear = false;
                    }
                });
            }
            if !snap.tracks.is_empty() {
                ui.horizontal(|ui| {
                    ui.add(super::theme::line_edit(&mut self.name).hint_text(msg!("window-queue-name-hint")).desired_width(140.0_f32.max(super::theme::hint_room(ui, &msg!("window-queue-name-hint")))));
                    let ready = !self.name.trim().is_empty();
                    if ui.add_enabled(ready, egui::Button::new(mono(msg!("window-queue-save")))).on_hover_text(msg!("window-queue-save-tip")).clicked() {
                        job = Some(Job::Save(snap.room.clone(), self.name.trim().to_string(), false));
                    }
                });
                if let Some(ask) = &self.taken {
                    ui.label(prose(ask).color(ACCENT));
                    ui.horizontal(|ui| {
                        if primary(ui, &msg!("window-queue-save-another"), false).clicked() {
                            job = Some(Job::Save(snap.room.clone(), self.name.trim().to_string(), true));
                        }
                        if toggle(ui, &msg!("window-cancel"), false).clicked() {
                            self.taken = None;
                        }
                    });
                }
            }
        });
        if let Some(j) = job {
            self.send(j);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::FakeSpeaker;
    use crate::i18n::tests::in_language;
    use crate::ui::gui::phone::narrow;
    use std::time::{Duration, Instant};

    /// A panel that has read the fake speaker's queue of `n` songs.
    fn read(n: usize) -> (Arc<FakeSpeaker>, QueuePanel) {
        let sp = Arc::new(FakeSpeaker::new());
        sp.fill_queue(n);
        let mut q = QueuePanel::start(&egui::Context::default(), sp.clone());
        settle(&mut q);
        assert!(q.shown.is_some(), "the queue was read");
        (sp, q)
    }

    fn settle(q: &mut QueuePanel) {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            q.drain();
            if !q.busy || Instant::now() > until {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn the_phone_screen_has_a_play_and_a_remove_button_for_each_track_in_a_narrow_window() {
        let (_sp, mut q) = read(6);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| q.phone_ui(ui));
        assert_eq!(frame.pressable.len(), 6 * 2 + 1, "two for each track, and reload");
        assert_eq!(narrow::problem(&frame), None);
        // the track and its remove button share a row without spilling over
        assert!(frame.pressable.iter().all(|r| r.right() <= narrow::WIDTH));
    }

    #[test]
    fn tapping_a_track_plays_it() {
        let (sp, mut q) = read(4);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| q.phone_ui(ui));
        // the third track is the fifth button: its own, after two for each of the tracks before it
        window.tap(frame.pressable[4].center(), &mut |ui| q.phone_ui(ui));
        settle(&mut q);
        assert!(sp.queue_log().iter().any(|l| l.contains('3')), "{:?}", sp.queue_log());
    }

    #[test]
    fn the_remove_button_takes_out_that_track_only_after_a_second_press() {
        let (sp, mut q) = read(3);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| q.phone_ui(ui));
        // the remove button of the second track asks first: nothing is removed
        window.tap(frame.pressable[3].center(), &mut |ui| q.phone_ui(ui));
        settle(&mut q);
        assert_eq!(sp.queue().len(), 3);
        let asked = window.frame(vec![], &mut |ui| q.phone_ui(ui));
        assert_eq!(asked.pressable.len(), frame.pressable.len() + 2, "yes and keep");
        assert_eq!(narrow::problem(&asked), None);
        // keep: back as it was, still nothing removed
        window.tap(asked.pressable[5].center(), &mut |ui| q.phone_ui(ui));
        assert_eq!(q.confirm_remove, None);
        assert_eq!(sp.queue().len(), 3);
        let again = window.frame(vec![], &mut |ui| q.phone_ui(ui));
        assert_eq!(again.pressable.len(), frame.pressable.len());
        // ask again, then yes (the button right under the second track's row)
        window.tap(again.pressable[3].center(), &mut |ui| q.phone_ui(ui));
        let asked = window.frame(vec![], &mut |ui| q.phone_ui(ui));
        window.tap(asked.pressable[4].center(), &mut |ui| q.phone_ui(ui));
        settle(&mut q);
        let left: Vec<_> = sp.queue().into_iter().map(|e| e.info.title).collect();
        assert_eq!(left, ["Old 0", "Old 2"]);
        let after = window.frame(vec![], &mut |ui| q.phone_ui(ui));
        assert_eq!(after.pressable.len(), 2 * 2 + 1);
    }

    #[test]
    fn an_empty_queue_says_so_and_still_offers_reload() {
        let (_sp, mut q) = read(0);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| q.phone_ui(ui));
        assert_eq!(frame.pressable.len(), 1);
        assert_eq!(narrow::problem(&frame), None);
    }

    #[test]
    fn a_queue_that_changed_is_known_by_its_kind_not_its_words() {
        let changed: Box<dyn std::error::Error + Send + Sync> = Box::new(queue_edit::QueueChanged { refused: true });
        assert_eq!(in_words(changed), "The queue changed in the Sonos app. The list is up to date now. Try again.");
        // the very same words from another kind of error are not taken for it
        let lookalike: Box<dyn std::error::Error + Send + Sync> = queue_edit::changed_text().into();
        assert_eq!(in_words(lookalike), queue_edit::changed_text());
        in_language("xx", || {
            let changed: Box<dyn std::error::Error + Send + Sync> = Box::new(queue_edit::QueueChanged { refused: false });
            assert_eq!(in_words(changed), "xx: The queue changed in the Sonos app. The list is up to date now. Try again.");
        });
    }

    #[test]
    fn a_playlist_name_that_is_taken_is_asked_about_in_the_window_s_own_words() {
        assert_eq!(msg!("window-queue-name-taken", name = "Mix"), "There is already a Sonos playlist called \"Mix\". Saving makes a second one with the same name.");
        in_language("xx", || {
            assert_eq!(msg!("window-queue-name-taken", name = "Mix"), "xx: There is already a Sonos playlist called \"Mix\". Saving makes a second one with the same name.");
            assert_eq!(msg!("window-queue-row", place = 3_i64, track = "Song"), "xx: 3  Song");
        });
    }
}
