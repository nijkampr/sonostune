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

use super::theme::{prose, prose_sized, mono, MUTED, PAPER};
use crate::app::queue_edit::{self, Emptying, Snapshot};
use crate::domain::now::clean_text;
use crate::domain::playqueue::{self as pq, Block};
use crate::i18n::msg;
use crate::R;


enum Job {
    Reload,
    Play(Snapshot, usize),
    Remove(Snapshot, usize),
    Move(Snapshot, usize, usize),
    /// The room the person was asked about.
    Clear(String),
    /// The room the list was read from, the name, and whether the person agreed to a second playlist with it.
    Save(String, String, bool),
    /// Crossfade on or off, on the speaker that holds the queue.
    Crossfade(bool),
}

/// The queue as read, and what to tell about whose it is.
struct Shown {
    snap: Snapshot,
    /// Set when this room follows another one: whose queue this is.
    lead: Option<String>,
    /// Crossfade as the speaker has it; None when it has none to show (a queue that is not there, or a speaker that says no).
    crossfade: Option<bool>,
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
    /// The phone: the place of the row that is open, with Play from here and Remove under it. A new reading of the list closes it (the
    /// place may hold another song now), and so does any change.
    open_row: Option<usize>,
    /// The phone: the question "Remove this track?" while it is up, and the place of the track it is about. A new reading of the list
    /// closes it, so a Remove can never take out another song than the one that was asked about.
    removing: super::profile_remove::Remove,
    removing_place: Option<usize>,
    /// The row that was just opened: the page is scrolled to it and its buttons once (so a person can scroll away again).
    scroll_open: Option<usize>,
    /// Only for a picture: the row was opened once.
    picture_opened: bool,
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
                    Job::Crossfade(on) => Some(crate::app::playmode::change_at(&*q, crate::domain::playmode::Change::Crossfade(on)).map(|d| d.said)),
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
                let read = queue_edit::read(&*q).map(|snap| Shown { crossfade: q.play_modes().ok().map(|m| m.crossfade), snap, lead }).map_err(in_words);
                if said_tx.send(Said::Read(read)).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        QueuePanel { shown: None, problem: None, said_rx, job_tx, busy: true, confirm_clear: false, open_row: None, removing: Default::default(), removing_place: None, scroll_open: None, picture_opened: false, name: String::new(), saving: false, taken: None, ended: false }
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
                    // the place may hold another song now: Remove must never sit under a song that was not the one tapped
                    self.open_row = None;
                    self.close_question();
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
        self.open_row = None;
        self.close_question();
        self.taken = None;
        self.saving = matches!(job, Job::Save(..));
        let _ = self.job_tx.send(job);
    }

    /// The phone's screen: each track is a row. A tap on a row opens it, with Play from here and Remove under it (a second tap on the row closes
    /// it); nothing plays or goes by a tap on the row alone. What is read, and every change, is the same as in `ui`; moving, emptying and saving
    /// a playlist stay on the computer.
    /// The whole page in one go: what a test draws (the window draws the heading apart from the rows).
    #[cfg(test)]
    pub fn phone_ui(&mut self, ui: &mut egui::Ui) {
        self.phone_title(ui);
        self.phone_list(ui);
    }

    /// The way back and the heading: the window keeps them at the top of the screen while the rows scroll under them.
    pub fn phone_title(&self, ui: &mut egui::Ui) {
        super::phone_chrome::screen_title(ui, &msg!("window-phone-queue"));
    }

    /// The rows, the question and the buttons under the heading.
    pub fn phone_list(&mut self, ui: &mut egui::Ui) {
        self.list(ui, false);
    }

    /// The computer's Queue tab: the same rows and the same questions, and what stays on the computer: a track up or down in its open row, emptying
    /// the queue (after a question) and saving it as a playlist.
    pub fn desk_list(&mut self, ui: &mut egui::Ui) {
        self.list(ui, true);
    }

    fn list(&mut self, ui: &mut egui::Ui, desk: bool) {
        /// A button as wide as the page on the phone; on the computer a text action, which does not stretch across a wide page.
        fn act(ui: &mut egui::Ui, desk: bool, label: &str) -> egui::Response {
            if desk {
                super::phone_widgets::text_action(ui, label)
            } else {
                super::phone_widgets::button(ui, label)
            }
        }
        if let Some(p) = &self.problem {
            ui.label(prose_sized(msg!("window-queue-cant-read"), 12.0).color(PAPER)).on_hover_text(p);
            if act(ui, desk, &msg!("window-try-again")).clicked() {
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
        let crossfade = shown.crossfade;
        if let Some(lead) = &shown.lead {
            ui.label(prose_sized(lead, 12.0).color(MUTED));
        }
        let mut job = None;
        ui.add_enabled_ui(!self.busy, |ui| {
            if snap.tracks.is_empty() {
                // a screen of its own: what it is and what to do, not a list with a line missing
                ui.add_space(24.0);
                ui.label(prose_sized(msg!("window-phone-queue-empty"), 22.0).color(PAPER));
                ui.add_space(8.0);
                ui.label(prose_sized(if desk { msg!("window-queue-empty-hint-desk", expert = super::expert::key(super::expert::on_in(ui.ctx()))) } else { msg!("window-phone-queue-empty-hint") }, 14.0).color(MUTED));
                ui.add_space(16.0);
            }
            // crossfade belongs to the queue, so it stands above it, and only where the speaker has one
            if let Some(on) = crossfade {
                if super::phone_widgets::switch(ui, &msg!("window-crossfade"), on).on_hover_text(msg!("window-crossfade-tip")).clicked() {
                    job = Some(Job::Crossfade(!on));
                }
            }
            for (i, t) in snap.tracks.iter().enumerate() {
                let n = i + 1;
                let playing = snap.current == Some(n);
                let open = self.open_row == Some(n);
                let label = msg!("window-queue-row", place = (n as i64), track = pq::label(t));
                let row = super::phone_widgets::queue_row(ui, &n.to_string(), &pq::label(t), &pq::length(t), &label, playing, open).on_hover_text(msg!("window-phone-queue-row-tip"));
                if row.clicked() {
                    self.open_row = if open { None } else { Some(n) };
                    self.scroll_open = self.open_row;
                }
                if open {
                    ui.add_space(4.0);
                    let buttons_top = ui.cursor().top();
                    // the computer has them on one line, wrapped only when there is no room (the page does not jump when a song opens); the phone
                    // has one under the other, each as wide as the page
                    let row_act = |ui: &mut egui::Ui, desk: bool, label: &str| if desk { super::phone_widgets::text_action_even(ui, label) } else { act(ui, desk, label) };
                    let mut buttons = |ui: &mut egui::Ui| {
                        if desk {
                            // the words' own padding makes the gaps, so they are all the same
                            ui.spacing_mut().item_spacing.x = 0.0;
                        }
                        let gap = |ui: &mut egui::Ui| {
                            if !desk {
                                ui.add_space(4.0);
                            }
                        };
                        // the song that plays is already playing: it only has Remove
                        if !playing {
                            if row_act(ui, desk, &msg!("window-phone-queue-play-here")).on_hover_text(msg!("window-queue-play-tip")).clicked() {
                                job = Some(Job::Play(snap.clone(), n));
                            }
                            gap(ui);
                        }
                        if desk {
                            if n > 1 {
                                if row_act(ui, desk, &msg!("window-queue-up")).on_hover_text(msg!("window-queue-up-tip")).clicked() {
                                    job = Some(Job::Move(snap.clone(), n, n - 1));
                                }
                                gap(ui);
                            }
                            if n < snap.tracks.len() {
                                if row_act(ui, desk, &msg!("window-queue-down")).on_hover_text(msg!("window-queue-down-tip")).clicked() {
                                    job = Some(Job::Move(snap.clone(), n, n + 1));
                                }
                                gap(ui);
                            }
                        }
                        let remove = row_act(ui, desk, &msg!("window-queue-remove")).on_hover_text(msg!("window-queue-remove-tip"));
                        // a screen reader hears which track it takes out (and the question's own Remove, which is the same word, has no such name)
                        let track = pq::label(t);
                        let about = msg!("window-profile-remove-tip", name = track.as_str());
                        remove.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, about.as_str()));
                        if remove.clicked() {
                            // there is no undo: the question comes first, as for a profile
                            // the question names the song by its title when it has one (the artist is what a screen reader hears besides)
                            let named = if t.title.trim().is_empty() { track.clone() } else { t.title.trim().to_string() };
                            self.removing.ask_about("track", msg!("window-queue-remove-title"), &named, |t| msg!("window-queue-remove-question", track = t), remove.id);
                            self.removing.also_hear(&track);
                            self.removing_place = Some(n);
                        }
                    };
                    if desk {
                        ui.horizontal_wrapped(buttons);
                    } else {
                        buttons(ui);
                    }
                    ui.add_space(8.0);
                    if self.scroll_open == Some(n) {
                        // once, when the row opened: the row with its buttons in view, and when they do not all fit the buttons win
                        self.scroll_open = None;
                        let bottom = ui.cursor().top();
                        let whole = egui::Rect::from_min_max(egui::pos2(row.rect.left(), row.rect.top()), egui::pos2(row.rect.right(), bottom));
                        let target = if whole.height() <= ui.clip_rect().height() { whole } else { egui::Rect::from_min_max(egui::pos2(row.rect.left(), buttons_top), whole.max) };
                        ui.scroll_to_rect(target, None);
                    }
                }
            }
            ui.add_space(6.0);
            // on the computer Reload and Empty the queue are two words on one line
            let mut empty_asked = false;
            ui.horizontal_wrapped(|ui| {
                if act(ui, desk, &msg!("window-reload")).on_hover_text(msg!("window-queue-reload-tip")).clicked() {
                    job = Some(Job::Reload);
                }
                if desk && !snap.tracks.is_empty() {
                    ui.add_space(16.0);
                    empty_asked = act(ui, desk, &msg!("window-queue-empty-it-ask")).clicked();
                }
            });
            if desk && !snap.tracks.is_empty() {
                if empty_asked {
                    self.confirm_clear = !self.confirm_clear;
                }
                if self.confirm_clear {
                    let ask = Emptying { room: snap.room.clone(), tracks: snap.tracks.len() };
                    ui.add_space(4.0);
                    ui.label(prose(ask.notice()).color(PAPER));
                    ui.add_space(4.0);
                    if super::phone_widgets::button_filled(ui, &msg!("window-queue-keep-it")).clicked() {
                        self.confirm_clear = false;
                    }
                    ui.add_space(4.0);
                    if act(ui, desk, &msg!("window-queue-empty-it")).clicked() {
                        job = Some(Job::Clear(snap.room.clone()));
                    }
                }
                ui.add_space(12.0);
                // the name box and Save on one line (the box takes what Save leaves)
                let save = msg!("window-queue-save");
                let tail = super::theme::width_of(ui, super::theme::prose_sized(&save, 16.0)).max(super::phone::TOUCH) + ui.spacing().item_spacing.x;
                let mut saved = false;
                ui.horizontal(|ui| {
                    ui.add(super::theme::line_edit(&mut self.name).hint_text(msg!("window-queue-name-hint")).desired_width((ui.available_width() - tail).max(80.0)));
                    // there is nothing to save under no name: the action is grey until there is one
                    let ready = !self.name.trim().is_empty();
                    saved = ui.add_enabled_ui(ready, |ui| super::phone_widgets::text_action(ui, &save)).inner.on_hover_text(msg!("window-queue-save-tip")).on_disabled_hover_text(msg!("window-queue-save-tip")).clicked();
                });
                if saved && !self.name.trim().is_empty() {
                    job = Some(Job::Save(snap.room.clone(), self.name.trim().to_string(), false));
                }
                if let Some(ask) = &self.taken {
                    ui.add_space(4.0);
                    ui.label(prose(ask).color(PAPER));
                    ui.add_space(4.0);
                    if super::phone_widgets::button_filled(ui, &msg!("window-cancel")).clicked() {
                        self.taken = None;
                    }
                    ui.add_space(4.0);
                    if act(ui, desk, &msg!("window-queue-save-another")).clicked() {
                        job = Some(Job::Save(snap.room.clone(), self.name.trim().to_string(), true));
                    }
                }
            }
        });
        // the question over the page: Remove is only sent when it is answered Remove
        if self.removing.dialog(ui.ctx()).is_some() {
            if let Some(n) = self.removing_place.take() {
                job = Some(Job::Remove(snap.clone(), n));
            }
        }
        if let Some(j) = job {
            self.send(j);
        }
    }

    fn close_question(&mut self) {
        self.removing.close();
        self.removing_place = None;
    }

    /// Is a row of the phone's queue open, or the question about removing a track up? Back closes the question first, then the row.
    pub fn row_open(&self) -> bool {
        self.open_row.is_some() || self.removing.is_open()
    }

    /// Back: close the question (the answer is Keep), or else the open row.
    pub fn close_row(&mut self) {
        if self.removing.is_open() {
            self.close_question();
        } else {
            self.open_row = None;
        }
    }

    /// The question about removing a track is up.
    #[cfg(test)]
    fn question_up(&self) -> bool {
        self.removing.is_open()
    }

    /// Only for a picture (SONOSTUNE_LOOK with SONOSTUNE_SHOT): `row` opens the second row of the queue, `remove` also asks about removing it,
    /// `playing-row` opens the row of the song that plays, `empty` empties the list.
    pub fn for_a_picture(&mut self, looks: &[String]) {
        if looks.iter().any(|l| l == "empty") {
            if let Some(shown) = &mut self.shown {
                shown.snap.tracks.clear();
                shown.snap.current = None;
            }
        }
        let tracks = self.shown.as_ref().map_or(0, |s| s.snap.tracks.len());
        if looks.iter().any(|l| l == "row" || l == "remove") && tracks > 1 && !self.picture_opened {
            self.picture_opened = true;
            self.open_row = Some(2);
            self.scroll_open = self.open_row;
            if looks.iter().any(|l| l == "remove") {
                let mut track = self.shown.as_ref().map(|s| s.snap.tracks[1].title.clone()).unwrap_or_default();
                if looks.iter().any(|l| l == "longname") {
                    track = "song ".repeat(60).trim().to_string();
                }
                self.removing.ask_about("track", msg!("window-queue-remove-title"), &track, |t| msg!("window-queue-remove-question", track = t), egui::Id::NULL.with("picture"));
                self.removing_place = Some(2);
            }
        }
        if looks.iter().any(|l| l == "last-row") && tracks > 0 && !self.picture_opened {
            self.picture_opened = true;
            self.open_row = Some(tracks);
            self.scroll_open = self.open_row;
        }
        if looks.iter().any(|l| l == "playing-row") && tracks > 0 && !self.picture_opened {
            self.picture_opened = true;
            self.open_row = Some(self.shown.as_ref().and_then(|s| s.snap.current).unwrap_or(1));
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
        sp.refuse_modes(true);
        let mut q = QueuePanel::start(&egui::Context::default(), sp.clone());
        settle(&mut q);
        assert!(q.shown.is_some(), "the queue was read");
        (sp, q)
    }

    #[test]
    fn crossfade_is_a_switch_above_the_queue_only_where_the_speaker_has_it_and_a_tap_changes_only_that() {
        let sp = Arc::new(FakeSpeaker::new());
        sp.fill_queue(2);
        let mut q = QueuePanel::start(&egui::Context::default(), sp.clone());
        settle(&mut q);
        assert_eq!(q.shown.as_ref().unwrap().crossfade, Some(false));
        q.send(Job::Crossfade(true));
        settle(&mut q);
        assert_eq!(sp.modes_now().crossfade, true);
        assert_eq!(sp.mode_log(), vec!["crossfade true".to_string()]);
        let (_, none) = read(2);
        assert_eq!(none.shown.as_ref().unwrap().crossfade, None);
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

    fn show(q: &mut QueuePanel, window: &narrow::Window) -> narrow::Frame {
        window.frame(vec![], &mut |ui| q.phone_ui(ui))
    }

    #[test]
    fn the_phone_screen_has_one_row_for_each_track_and_nothing_else_until_a_row_is_opened() {
        let (_sp, mut q) = read(6);
        let window = narrow::Window::new();
        let frame = show(&mut q, &window);
        assert_eq!(frame.pressable.len(), 6 + 1, "a row for each track, and reload");
        assert_eq!(narrow::problem(&frame), None);
        assert!(frame.pressable.iter().all(|r| r.right() <= narrow::WIDTH));
    }

    #[test]
    fn a_tap_on_a_track_opens_play_from_here_and_remove_and_plays_nothing() {
        let (sp, mut q) = read(4);
        let window = narrow::Window::new();
        let frame = show(&mut q, &window);
        let before = sp.queue_log().len();
        window.tap(frame.pressable[2].center(), &mut |ui| q.phone_ui(ui));
        settle(&mut q);
        assert_eq!(sp.queue_log().len(), before, "a tap on the row changes nothing: {:?}", sp.queue_log());
        assert!(q.row_open());
        let opened = show(&mut q, &window);
        assert_eq!(opened.pressable.len(), frame.pressable.len() + 2, "play from here and remove, at that row");
        assert_eq!(narrow::problem(&opened), None);
        // they are under the third track and above the fourth
        assert!(opened.pressable[3].top() > opened.pressable[2].bottom() && opened.pressable[5].top() > opened.pressable[4].bottom());
        // a second tap on the row closes it again, and nothing was sent
        window.tap(opened.pressable[2].center(), &mut |ui| q.phone_ui(ui));
        assert!(!q.row_open());
        assert_eq!(sp.queue_log().len(), before);
        // open it again and play from here
        let frame = show(&mut q, &window);
        window.tap(frame.pressable[2].center(), &mut |ui| q.phone_ui(ui));
        let opened = show(&mut q, &window);
        window.tap(opened.pressable[3].center(), &mut |ui| q.phone_ui(ui));
        settle(&mut q);
        assert!(sp.queue_log().iter().any(|l| l.contains('3')), "{:?}", sp.queue_log());
        assert!(!q.row_open(), "a change closes the row");
    }

    /// Tap row `row` (0-based), then the button at `button` of the open row's, and return the frame after.
    fn open_and_tap(q: &mut QueuePanel, window: &narrow::Window, row: usize, button: usize) -> narrow::Frame {
        let frame = show(q, window);
        window.tap(frame.pressable[row].center(), &mut |ui| q.phone_ui(ui));
        let opened = show(q, window);
        window.tap(opened.pressable[button].center(), &mut |ui| q.phone_ui(ui));
        show(q, window)
    }

    fn answer(q: &mut QueuePanel, window: &narrow::Window, word: &str) {
        let frame = show(q, window);
        let at = frame.words.iter().rev().find(|(_, t)| t.eq_ignore_ascii_case(word)).map(|(r, _)| r.center()).unwrap_or_else(|| panic!("no {word} in {}", frame.text));
        window.tap(at, &mut |ui| q.phone_ui(ui));
        show(q, window);
    }

    #[test]
    fn the_question_names_the_song_by_its_title_and_a_screen_reader_hears_the_artist_too() {
        let sp = Arc::new(FakeSpeaker::new());
        sp.fill_queue_by(3, "The Band");
        sp.refuse_modes(true);
        let mut q = QueuePanel::start(&egui::Context::default(), sp.clone());
        settle(&mut q);
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let frame = open_and_tap(&mut q, &window, 1, 3);
        assert!(q.question_up());
        let seen = msg!("window-queue-remove-question", track = "Old 1");
        let heard = msg!("window-queue-remove-question", track = "The Band - Old 1");
        assert!(frame.words.iter().any(|(_, t)| *t == seen), "the question shows the title only: {:?}", frame.words);
        assert!(!frame.text.contains("The Band - Old 1?") && !frame.words.iter().any(|(_, t)| *t == heard));
        // title and artist are what a screen reader is told (here the sentence is whole, so the same label says both)
        assert!(frame.nodes.iter().any(|n| n.label().is_some_and(|l| l == heard) || n.value().is_some_and(|l| l == heard)), "{:?}", frame.nodes.iter().map(|n| (n.label().map(String::from), n.value().map(String::from))).collect::<Vec<_>>());
    }

    #[test]
    fn remove_in_the_open_row_asks_first_and_keep_takes_out_nothing() {
        let (sp, mut q) = read(3);
        let window = narrow::Window::new();
        let before = sp.queue_log().len();
        let frame = open_and_tap(&mut q, &window, 1, 3);
        assert!(q.question_up(), "Remove only asks");
        assert!(frame.text.contains(&msg!("window-queue-remove-title")), "{}", frame.text);
        assert_eq!(sp.queue_log().len(), before);
        // Keep is first of the two answers
        let keep = frame.words.iter().find(|(_, t)| t.eq_ignore_ascii_case(&msg!("window-profile-keep-it"))).map(|(r, _)| r.top()).unwrap();
        let remove = frame.words.iter().filter(|(_, t)| t.eq_ignore_ascii_case(&msg!("window-profile-remove-it"))).map(|(r, _)| r.top()).fold(0.0, f32::max);
        assert!(keep < remove);
        answer(&mut q, &window, &msg!("window-profile-keep-it"));
        settle(&mut q);
        assert!(!q.question_up());
        assert_eq!(sp.queue().len(), 3, "Keep keeps the track");
        assert_eq!(sp.queue_log().len(), before);
    }

    #[test]
    fn remove_in_the_open_row_takes_out_that_track_once_it_is_answered_remove() {
        let (sp, mut q) = read(3);
        let window = narrow::Window::new();
        open_and_tap(&mut q, &window, 1, 3);
        answer(&mut q, &window, &msg!("window-profile-remove-it"));
        settle(&mut q);
        let left: Vec<_> = sp.queue().into_iter().map(|e| e.info.title).collect();
        assert_eq!(left, ["Old 0", "Old 2"]);
        assert_eq!(show(&mut q, &window).pressable.len(), 2 + 1);
    }

    #[test]
    fn back_closes_the_question_first_and_the_row_after() {
        let (_sp, mut q) = read(3);
        let window = narrow::Window::new();
        open_and_tap(&mut q, &window, 1, 3);
        assert!(q.question_up() && q.row_open());
        q.close_row();
        assert!(!q.question_up() && q.row_open(), "the first Back closes the question and leaves the row");
        q.close_row();
        assert!(!q.row_open());
    }

    #[test]
    fn a_new_reading_while_the_question_is_up_closes_it_and_removes_nothing() {
        let (sp, mut q) = read(3);
        let window = narrow::Window::new();
        open_and_tap(&mut q, &window, 1, 3);
        assert!(q.question_up());
        // the queue changed in the Sonos app, and the list was read again
        sp.fill_queue(5);
        q.busy = true;
        q.job_tx.send(Job::Reload).unwrap();
        settle(&mut q);
        assert!(!q.question_up() && !q.row_open());
        let frame = show(&mut q, &window);
        assert!(!frame.text.contains(&msg!("window-queue-remove-title")), "the question is gone: {}", frame.text);
        assert_eq!(sp.queue().len(), 5, "no track was taken out");
        assert_eq!(frame.pressable.len(), 5 + 1);
    }

    /// The queue in a page that scrolls: `height` tall, the way the phone's page does. Returns the frame and how far the page is scrolled.
    fn page(q: &mut QueuePanel, window: &narrow::Window, height: f32, offset: &mut f32, events: Vec<egui::Event>) -> narrow::Frame {
        window.frame_in(narrow::WIDTH, height, events, &mut |ui| {
            let out = egui::ScrollArea::vertical().vertical_scroll_offset(*offset).auto_shrink([false, false]).show(ui, |ui| q.phone_ui(ui));
            *offset = out.state.clamped_offset().y;
        })
    }

    #[test]
    fn a_row_that_opens_near_the_bottom_is_scrolled_into_view_once_with_its_buttons() {
        let (_sp, mut q) = read(12);
        let window = narrow::Window::new();
        window.context().global_style_mut(|s| s.scroll_animation = egui::style::ScrollAnimation::none());
        let height = 420.0;
        let mut offset = 0.0;
        for _ in 0..3 {
            page(&mut q, &window, height, &mut offset, vec![]);
        }
        // scroll so that a row near the foot of the page is the one in reach, and tap it
        offset = 64.0 * 6.0;
        let frame = page(&mut q, &window, height, &mut offset, vec![]);
        let near_foot = frame.pressable.iter().rfind(|r| r.top() >= 0.0 && r.bottom() <= height - 8.0).copied().unwrap();
        let at = near_foot.center();
        let b = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        for events in [vec![egui::Event::PointerMoved(at)], vec![b(true)], vec![b(false)]] {
            page(&mut q, &window, height, &mut offset, events);
        }
        assert!(q.row_open());
        let before = offset;
        let mut opened = page(&mut q, &window, height, &mut offset, vec![]);
        for _ in 0..4 {
            opened = page(&mut q, &window, height, &mut offset, vec![]);
        }
        assert!(offset > before, "the page was scrolled to the opened row: {before} then {offset}");
        // the row and its two buttons are all in view
        let in_view: Vec<_> = opened.pressable.iter().filter(|r| r.top() >= 0.0 && r.bottom() <= height).collect();
        assert!(in_view.iter().any(|r| (r.center().y - near_foot.center().y).abs() < 1.0 + before - offset + 400.0) && in_view.len() >= 3, "{:?}", opened.pressable);
        let play = opened.words.iter().find(|(_, t)| t.eq_ignore_ascii_case(&msg!("window-phone-queue-play-here"))).map(|(r, _)| *r).expect("play from here");
        let remove = opened.words.iter().find(|(_, t)| t.eq_ignore_ascii_case(&msg!("window-queue-remove"))).map(|(r, _)| *r).expect("remove");
        assert!(play.top() >= 0.0 && remove.bottom() <= height, "{play:?} {remove:?}");
        // once: a person who scrolls away is not pulled back
        let settled = offset;
        offset = settled - 400.0;
        for _ in 0..4 {
            page(&mut q, &window, height, &mut offset, vec![]);
        }
        assert!((offset - (settled - 400.0)).abs() < 1.0, "the page was pulled back: {offset} after {}", settled - 400.0);
    }

    #[test]
    fn the_song_that_plays_only_has_remove() {
        let (sp, mut q) = read(3);
        sp.play_from_queue_at(1);
        q.busy = true;
        q.job_tx.send(Job::Reload).unwrap();
        settle(&mut q);
        let window = narrow::Window::new();
        let frame = show(&mut q, &window);
        window.tap(frame.pressable[0].center(), &mut |ui| q.phone_ui(ui));
        let opened = show(&mut q, &window);
        assert_eq!(opened.pressable.len(), frame.pressable.len() + 1, "only Remove under the song that plays: {}", opened.text);
        assert!(!opened.text.to_lowercase().contains(&msg!("window-phone-queue-play-here").to_lowercase()));
        // another row has both
        window.tap(opened.pressable[0].center(), &mut |ui| q.phone_ui(ui));
        let frame = show(&mut q, &window);
        window.tap(frame.pressable[1].center(), &mut |ui| q.phone_ui(ui));
        assert_eq!(show(&mut q, &window).pressable.len(), frame.pressable.len() + 2);
    }

    #[test]
    fn a_new_reading_of_the_list_closes_the_open_row_so_remove_never_sits_under_another_song() {
        let (sp, mut q) = read(3);
        let window = narrow::Window::new();
        let frame = show(&mut q, &window);
        window.tap(frame.pressable[1].center(), &mut |ui| q.phone_ui(ui));
        assert!(q.row_open());
        // the queue changed in the Sonos app: the next reading puts other songs at these places
        sp.fill_queue(5);
        q.busy = true;
        q.job_tx.send(Job::Reload).unwrap();
        settle(&mut q);
        assert!(!q.row_open());
        assert_eq!(show(&mut q, &window).pressable.len(), 5 + 1);
    }

    #[test]
    fn an_empty_queue_has_a_screen_of_its_own_with_reload() {
        let (_sp, mut q) = read(0);
        let window = narrow::Window::new();
        let frame = show(&mut q, &window);
        assert_eq!(frame.pressable.len(), 1);
        assert_eq!(narrow::problem(&frame), None);
        assert!(frame.text.contains(&msg!("window-phone-queue-empty")) && frame.text.contains(&msg!("window-phone-queue-empty-hint")), "{}", frame.text);
        // the hint does not send a phone to "queue a folder", which it has not got
        assert!(!msg!("window-phone-queue-empty-hint").contains("folder"));
    }

    /// The computer's tab: the phone's rows with what stays on the computer. Draw it, tap the word `word` if given, and say what was seen.
    fn desk_frame(q: &mut QueuePanel, window: &narrow::Window, tap: Option<&str>) -> narrow::Frame {
        let draw = |q: &mut QueuePanel, ui: &mut egui::Ui| crate::ui::gui::phone_widgets::Size::DESK.draw_with(ui, |ui| q.desk_list(ui));
        let mut frame = window.frame(vec![], &mut |ui| draw(q, ui));
        if let Some(word) = tap {
            let at = frame.words.iter().rev().find(|(_, t)| t.eq_ignore_ascii_case(word)).map(|(r, _)| r.center()).unwrap_or_else(|| panic!("no {word} in {}", frame.text));
            window.tap(at, &mut |ui| draw(q, ui));
            settle(q);
            frame = window.frame(vec![], &mut |ui| draw(q, ui));
        }
        frame
    }

    /// On the computer Save as playlist is grey while the name box is empty (it does nothing then, and said nothing), and saves under the name
    /// once there is one (the phone's queue has no Save).
    #[test]
    fn on_the_computer_save_as_playlist_is_grey_until_the_playlist_has_a_name() {
        let (sp, mut q) = read(3);
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let save = msg!("window-queue-save");
        let grey = |frame: &narrow::Frame| frame.nodes.iter().find(|n| n.label().is_some_and(|l| l.eq_ignore_ascii_case(&save))).map(|n| n.is_disabled());
        let frame = desk_frame(&mut q, &window, None);
        assert_eq!(grey(&frame), Some(true), "no name: {}", frame.text);
        desk_frame(&mut q, &window, Some(&save));
        assert!(!sp.queue_log().iter().any(|l| l.starts_with("save")), "a press on the grey action saves nothing: {:?}", sp.queue_log());
        // spaces are no name
        q.name = "   ".into();
        assert_eq!(grey(&desk_frame(&mut q, &window, None)), Some(true));
        q.name = "Mine".into();
        let frame = desk_frame(&mut q, &window, None);
        assert_eq!(grey(&frame), Some(false), "a name: {}", frame.text);
        desk_frame(&mut q, &window, Some(&save));
        assert!(sp.queue_log().contains(&"save Mine".to_string()), "{:?}", sp.queue_log());
    }

    #[test]
    fn the_computer_has_up_down_empty_and_save_and_asks_before_it_removes_or_empties() {
        let (sp, mut q) = read(4);
        let window = narrow::Window::new();
        let first = desk_frame(&mut q, &window, None);
        for word in [msg!("window-queue-empty-it-ask"), msg!("window-queue-save"), msg!("window-reload")] {
            assert!(first.words.iter().any(|(_, t)| t.eq_ignore_ascii_case(&word)), "{word} on the computer's queue: {}", first.text);
        }
        // a row that is open has Up and Down besides Play from here and Remove
        let row = first.words.iter().find(|(_, t)| t.contains("Old 3") || t.contains('3')).map(|(r, _)| r.center()).expect("the third row");
        window.tap(row, &mut |ui| crate::ui::gui::phone_widgets::Size::DESK.draw_with(ui, |ui| q.desk_list(ui)));
        let opened = desk_frame(&mut q, &window, None);
        for word in [msg!("window-phone-queue-play-here"), msg!("window-queue-up"), msg!("window-queue-down"), msg!("window-queue-remove")] {
            assert!(opened.words.iter().any(|(_, t)| t.eq_ignore_ascii_case(&word)), "{word} in the open row: {}", opened.text);
        }
        // Up moves the track
        let before = sp.queue_log().len();
        desk_frame(&mut q, &window, Some(&msg!("window-queue-up")));
        assert!(sp.queue_log().len() > before, "Up changed the queue: {:?}", sp.queue_log());
        // emptying asks first and sends nothing until it is answered Empty
        let before = sp.queue_log().len();
        let asked = desk_frame(&mut q, &window, Some(&msg!("window-queue-empty-it-ask")));
        assert_eq!(sp.queue_log().len(), before, "asking changes nothing");
        assert!(asked.words.iter().any(|(_, t)| t.eq_ignore_ascii_case(&msg!("window-queue-keep-it"))), "the question has Keep: {}", asked.text);
        desk_frame(&mut q, &window, Some(&msg!("window-queue-keep-it")));
        assert_eq!(sp.queue_log().len(), before, "Keep changes nothing");
        desk_frame(&mut q, &window, Some(&msg!("window-queue-empty-it-ask")));
        desk_frame(&mut q, &window, Some(&msg!("window-queue-empty-it")));
        assert!(sp.queue_log().len() > before, "Empty emptied it: {:?}", sp.queue_log());
    }

    /// The computer's queue with row 3 open, drawn `width` points wide at a control height of `touch`: the rects of the rows and of what is under
    /// the open one (its buttons).
    fn open_row_at(width: f32, touch: f32) -> (Vec<egui::Rect>, Vec<egui::Rect>) {
        let (_sp, mut q) = read(5);
        q.open_row = Some(3);
        let window = narrow::Window::new();
        let size = crate::ui::gui::phone_widgets::Size { touch, ..crate::ui::gui::phone_widgets::Size::DESK };
        let frame = window.frame_in(width, 8000.0, vec![], &mut |ui| size.draw_with(ui, |ui| q.desk_list(ui)));
        let rows: Vec<_> = frame.pressable.iter().copied().filter(|r| r.height() >= 63.0).collect();
        assert_eq!(rows.len(), 5, "a row for each track");
        let buttons = frame.pressable.iter().copied().filter(|r| r.height() < 63.0 && r.top() >= rows[2].bottom() - 0.5 && r.bottom() <= rows[3].top() + 0.5).collect();
        (rows, buttons)
    }

    #[test]
    fn on_the_computer_the_actions_of_an_open_song_are_on_one_line_under_its_row() {
        for touch in [36.0, 48.0] {
            let (rows, buttons) = open_row_at(900.0, touch);
            assert_eq!(buttons.len(), 4, "play from here, up, down and remove at {touch}");
            assert!(buttons.iter().all(|b| (b.top() - buttons[0].top()).abs() < 0.5), "one line at {touch}: {buttons:?}");
            assert!(buttons.iter().all(|b| (b.height() - touch).abs() < 0.5), "{touch} high: {buttons:?}");
            assert!(buttons[0].top() >= rows[2].bottom(), "under the row");
            // the page does not jump: the next row is one line of buttons lower, not four lines (the line and 44 points of space)
            assert!(rows[3].top() - rows[2].bottom() < touch + 48.0, "room under the row: {} to {}", rows[2].bottom(), rows[3].top());
        }
    }

    #[test]
    fn the_words_in_the_actions_of_an_open_song_are_the_same_distance_apart_and_each_has_room_to_press() {
        for language in ["en", "nl"] {
            in_language(language, || {
                for touch in [36.0, 48.0] {
                    let (_sp, mut q) = read(5);
                    q.open_row = Some(3);
                    let window = narrow::Window::new();
                    let size = crate::ui::gui::phone_widgets::Size { touch, ..crate::ui::gui::phone_widgets::Size::DESK };
                    let frame = window.frame_in(900.0, 8000.0, vec![], &mut |ui| size.draw_with(ui, |ui| q.desk_list(ui)));
                    let rows: Vec<_> = frame.pressable.iter().copied().filter(|r| r.height() >= 63.0).collect();
                    let mut hits: Vec<egui::Rect> = frame.pressable.iter().copied().filter(|r| r.height() < 63.0 && r.top() >= rows[2].bottom() - 0.5 && r.bottom() <= rows[3].top() + 0.5).collect();
                    hits.sort_by(|a, b| a.left().total_cmp(&b.left()));
                    assert_eq!(hits.len(), 4, "{language} {touch}");
                    // the word inside each hit area (the gaps are equal to within a point: the words' own widths are not whole points)
                    let words: Vec<egui::Rect> = hits.iter().map(|h| frame.words.iter().filter(|(r, _)| h.contains_rect(*r)).map(|(r, _)| *r).reduce(|a, b| a.union(b)).expect("a word")).collect();
                    let gaps: Vec<f32> = words.windows(2).map(|w| w[1].left() - w[0].right()).collect();
                    assert!(gaps.iter().all(|g| (g - gaps[0]).abs() < 1.0), "{language} {touch}: the gaps between the words are not equal: {gaps:?}");
                    assert!(hits.windows(2).all(|w| w[0].right() <= w[1].left() + 0.01), "{language} {touch}: hit areas overlap: {hits:?}");
                    assert!(hits.iter().all(|h| h.width() >= touch - 0.01 && (h.height() - touch).abs() < 0.5), "{language} {touch}: a hit area is smaller than {touch}: {hits:?}");
                }
            });
        }
    }

    #[test]
    fn the_actions_of_an_open_song_wrap_only_when_there_is_no_room_and_stay_in_the_window() {
        let (_rows, buttons) = open_row_at(240.0, 36.0);
        assert_eq!(buttons.len(), 4);
        assert!(buttons.iter().any(|b| b.top() > buttons[0].top() + 1.0), "no room for one line at 240: {buttons:?}");
        assert!(buttons.iter().all(|b| b.right() <= 240.0 + 0.5), "{buttons:?}");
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
