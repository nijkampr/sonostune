//! The Sonos favourites, and under them the Sonos playlists: a short list with a play button each. The speaker
//! keeps both lists, so no account is needed here.
//!
//! The speaker is read once on a worker thread (when the window opens, and
//! again on "reload"), so the window never waits on the network. A playlist
//! or album goes into the queue and replaces it, so when the queue holds songs
//! it asks first. What a favourite is comes from `domain::library`; this file only draws.

use crate::app::ports::Device;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread;

use eframe::egui;

use super::panel::direct;
use super::theme::{prose, prose_sized, mono, PAPER};
use crate::app::favourites::{self, Place, Started};
use crate::app::queue::Replacing;
use crate::domain::library::{Entry, Kind};
use crate::domain::now::clean_text;
use crate::i18n::msg;

enum Job {
    Reload,
    /// The favourite, and whether the person already agreed to replace the queue.
    Play(Box<Entry>, bool),
    /// Put it in the queue, at the end or after the track that plays now. What plays carries on, so nobody is asked.
    Add(Box<Entry>, Place),
}

enum Said {
    Note(Result<String, String>),
    /// What an add said, whichever way it went: the page can add again.
    Added(Result<String, String>),
    /// Playing this replaces the songs in the queue: ask first.
    Ask(Box<Entry>, Replacing),
}

/// What a read of the speaker found: each list comes on its own, so one that is slow or can't be read doesn't hold back the other.
enum Found {
    Favourites(Result<Vec<Entry>, String>),
    Playlists(Result<Vec<Entry>, String>),
    /// The thread that reads the playlists crashed.
    Died,
}

/// Tells the page when the thread that holds it is cut short by a crash, since the worker keeps the other end of the channel open.
struct Ended(Sender<Found>);

impl Drop for Ended {
    fn drop(&mut self) {
        if thread::panicking() {
            let _ = self.0.send(Found::Died);
        }
    }
}

/// The playlists, read on a thread of their own so a slow answer holds back no tap. A request is a message; requests that pile up behind a
/// slow read are one, and a read that is asked for again while it runs is not shown (its answer is old), so a reload never ends with the older
/// answer. The thread ends when the requests stop coming or when the page is gone.
fn read_playlists_apart(requests: Receiver<()>, found: Sender<Found>, ctx: egui::Context, read: impl Fn() -> Result<Vec<Entry>, String>) {
    let _ended = Ended(found.clone());
    while requests.recv().is_ok() {
        let answer = loop {
            while requests.try_recv().is_ok() {}
            let answer = read();
            if requests.try_recv().is_err() {
                break answer;
            }
        };
        if found.send(Found::Playlists(answer)).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

/// What a draw of the rows picked: a play, an add, or the Queue word of a row.
#[derive(Default)]
struct Picked {
    play: Option<Entry>,
    add: Option<(Entry, Place)>,
    toggled: Option<(String, String)>,
}

type LeadOf = Arc<dyn Fn(&Arc<dyn Device>) -> crate::R<(Arc<dyn Device>, crate::app::leader::Lead)> + Send + Sync>;

pub struct Favourites {
    list: Option<Vec<Entry>>,
    /// Why the last read failed, until a read works.
    problem: Option<String>,
    /// The Sonos playlists (`sonostune playlists`), read with the favourites; shown under their own heading when there are any.
    playlists: Option<Vec<Entry>>,
    /// Why the last read of the playlists failed, until a read works.
    playlists_problem: Option<String>,
    list_rx: Receiver<Found>,
    job_tx: Sender<Job>,
    said_rx: Receiver<Said>,
    /// The favourite waiting for a yes, and what it would replace.
    ask: Option<(Box<Entry>, Replacing)>,
    /// The question about it on the phone.
    asking: super::profile_remove::Remove,
    /// The worker crashed and this was said.
    ended: bool,
    /// The favourite whose Queue actions are open (its id and address), one at a time. Kept by id, so it stays on the same favourite when the list is read again.
    open: Option<(String, String)>,
    /// The name of what is being added now. While it is, the two actions are dimmed and a tap on them does nothing, so a double tap adds once.
    adding: Option<String>,
}

impl Favourites {
    /// Only for a picture (SONOSTUNE_LOOK with SONOSTUNE_SHOT): `favs` gives the page three favourites (the demo has none), with `queue` the Queue word of the second one open, with `reading` the playlists still on their way and with `unread` the playlists that can't be read, and with `replace`
    /// the question about replacing the queue before the second one plays.
    pub fn for_a_picture(&mut self, looks: &[String]) {
        if !looks.iter().any(|l| l == "favs") {
            return;
        }
        let entry = |n: usize, title: &str, kind: Kind| Entry { id: format!("FV:2/{n}"), title: title.into(), uri: if kind == Kind::Radio { format!("x-sonosapi-stream:s{n}") } else { format!("x-rincon-cpcontainer:{n}") }, kind, ..Default::default() };
        self.list = Some(vec![entry(1, "Radio 2", Kind::Radio), entry(2, "Sunday morning, the long mix of slow songs for a rainy day", Kind::Playlist), entry(3, "Night Shift", Kind::Album)]);
        // `many`: twenty, most with long names (for the computer's tab)
        if looks.iter().any(|l| l == "many") {
            let kinds = [Kind::Radio, Kind::Playlist, Kind::Album];
            let list = (1..=20).map(|n| entry(n, &if n % 3 == 0 { format!("Favourite number {n}, a long mix of slow songs for a rainy Sunday morning in the autumn with the window open") } else { format!("Favourite {n}") }, kinds[n % 3])).collect();
            self.list = Some(list);
        }
        self.problem = None;
        self.playlists = Some(vec![Entry { id: "SQ:1".into(), title: "Friday night".into(), uri: "x-rincon-playlist:RINCON_1#SQ:1".into(), kind: Kind::Playlist, ..Default::default() }, Entry { id: "SQ:2".into(), title: "Cooking".into(), uri: "x-rincon-playlist:RINCON_1#SQ:2".into(), kind: Kind::Playlist, ..Default::default() }]);
        self.playlists_problem = None;
        // `reading`: the playlists are still being read; `unread`: they can't be read
        if looks.iter().any(|l| l == "reading") {
            self.playlists = None;
        }
        if looks.iter().any(|l| l == "unread") {
            self.playlists = None;
            self.playlists_problem = Some("picture".into());
        }
        // `queue`: the Queue word of the second favourite is open
        if looks.iter().any(|l| l == "queue") {
            self.open = Some(("FV:2/2".into(), "x-rincon-cpcontainer:2".into()));
        }
        if looks.iter().any(|l| l == "replace") && self.ask.is_none() && !self.asking.is_open() {
            let entry = entry(2, "Sunday morning, the long mix of slow songs for a rainy day", Kind::Playlist);
            self.ask = Some((Box::new(entry), Replacing { room: "Demo room".into(), tracks: 12 }));
        }
    }

    /// The list is there (the demo has none, except in a picture).
    pub fn has_list(&self) -> bool {
        self.list.is_some()
    }

    pub fn start(ctx: &egui::Context, sp: Arc<dyn Device>) -> Favourites {
        Self::start_with(ctx, sp, Arc::new(direct))
    }

    /// `lead_of` finds the room that holds the queue: the room itself, or the room that leads its group.
    fn start_with(ctx: &egui::Context, sp: Arc<dyn Device>, lead_of: LeadOf) -> Favourites {
        let (list_tx, list_rx) = channel();
        let (job_tx, job_rx) = channel::<Job>();
        let (said_tx, said_rx) = channel();
        let (read_tx, read_rx) = channel::<()>();
        let ctx = ctx.clone();
        {
            let (sp, found, ctx) = (sp.clone(), list_tx.clone(), ctx.clone());
            thread::spawn(move || read_playlists_apart(read_rx, found, ctx, || favourites::playlists(&*sp).map_err(|e| e.to_string())));
        }
        thread::spawn(move || {
            // the playlists are asked for first and read on their own thread: the favourites show, and a tap is taken, while they are still coming
            let read = |sp: &Arc<dyn Device>| read_tx.send(()).is_ok() && list_tx.send(Found::Favourites(favourites::favourites(&**sp).map_err(|e| e.to_string()))).is_ok();
            if !read(&sp) {
                return;
            }
            ctx.request_repaint();
            while let Ok(job) = job_rx.recv() {
                match job {
                    Job::Reload => {
                        if !read(&sp) {
                            break;
                        }
                    }
                    Job::Add(entry, place) => {
                        let said = match lead_of(&sp).and_then(|(lead, _)| favourites::add(&*lead, &entry, place)) {
                            Ok(added) => Ok(added.words()),
                            Err(e) => Err(e.to_string()),
                        };
                        let _ = said_tx.send(Said::Added(said));
                    }
                    Job::Play(entry, agreed) => {
                        let entry = *entry;
                        let name = clean_text(&entry.title);
                        let said = match lead_of(&sp).and_then(|(lead, who)| Ok((favourites::start(&*lead, &entry, agreed)?, who))) {
                            // the question names the leader's room; say whose queue that is
                            Ok((Started::Replaces(r), who)) => {
                                if let Some(note) = who.queue() {
                                    let _ = said_tx.send(Said::Note(Ok(note)));
                                }
                                Said::Ask(Box::new(entry), r)
                            }
                            Ok((Started::Playing, who)) => Said::Note(Ok(who.playing(&name).unwrap_or_else(|| msg!("window-playing-name", name = name.as_str())))),
                            Err(e) => Said::Note(Err(e.to_string())),
                        };
                        let _ = said_tx.send(said);
                    }
                }
                ctx.request_repaint();
            }
        });
        Self::from_parts(list_rx, job_tx, said_rx)
    }

    fn from_parts(list_rx: Receiver<Found>, job_tx: Sender<Job>, said_rx: Receiver<Said>) -> Favourites {
        Favourites { list: None, problem: None, playlists: None, playlists_problem: None, list_rx, job_tx, said_rx, ask: None, asking: Default::default(), ended: false, open: None, adding: None }
    }

    /// Take what the worker found. Returns what playing said, for the status line.
    pub fn drain(&mut self) -> Vec<Result<String, String>> {
        let (lists, mut gone) = super::take_all(&self.list_rx);
        for found in lists {
            // what is shown stays as it was when a list can't be read
            match found {
                Found::Favourites(Ok(l)) => {
                    self.list = Some(l);
                    self.problem = None;
                }
                Found::Favourites(Err(e)) => self.problem = Some(e),
                Found::Playlists(Ok(l)) => {
                    self.playlists = Some(l);
                    self.playlists_problem = None;
                }
                Found::Playlists(Err(e)) => self.playlists_problem = Some(e),
                Found::Died => gone = true,
            }
        }
        let mut notes = Vec::new();
        if gone && !std::mem::replace(&mut self.ended, true) {
            self.adding = None;
            notes.push(Err(super::worker_gone()));
        }
        let said: Vec<Said> = self.said_rx.try_iter().collect();
        for s in said {
            match s {
                Said::Note(n) => notes.push(n),
                Said::Added(n) => {
                    // the actions work again whichever way it went; the row closes only when it worked, so a retry is one tap
                    self.adding = None;
                    if n.is_ok() {
                        self.open = None;
                    }
                    notes.push(n);
                }
                Said::Ask(e, n) => self.take_ask(e, n),
            }
        }
        notes
    }

    /// A question from the worker. One is asked at a time: while one waits, another is dropped, so the answer is always about the favourite
    /// that was asked about and never about a later tap.
    fn take_ask(&mut self, e: Box<Entry>, n: Replacing) {
        if self.ask.is_none() {
            self.ask = Some((e, n));
        }
    }

    /// The phone's page under its heading: each favourite is a name with its kind under it and Play at the right, so a stray thumb on the name
    /// plays nothing. The reading, the replace question and the job are the same as in `ui`.
    pub fn phone_ui(&mut self, ui: &mut egui::Ui, room: &str) {
        use super::phone_widgets as w;
        ui.add(egui::Label::new(prose_sized(msg!("window-phone-favourites-intro", room = room), 12.0).color(super::theme::MUTED)).wrap());
        ui.add_space(8.0);
        if let Some(p) = &self.problem {
            ui.label(prose_sized(msg!("window-favourites-cant-read"), 12.0).color(PAPER)).on_hover_text(p);
            if w::page_action(ui, &msg!("window-try-again")).clicked() {
                let _ = self.job_tx.send(Job::Reload);
            }
        }
        // a list that can't be read leaves the other one on the page
        let list: &[Entry] = match &self.list {
            Some(list) => list,
            None if self.problem.is_none() => {
                // a worker that crashed before its first answer reads nothing any more: the page says that, not that it is still reading
                if self.ended {
                    ui.add(egui::Label::new(prose_sized(super::worker_gone(), 12.0).color(PAPER)).wrap());
                } else {
                    ui.label(mono(msg!("window-favourites-reading")));
                }
                return;
            }
            // nothing at all to show but the problem and its try again
            None if self.playlists.as_ref().is_none_or(|p| p.is_empty()) => return,
            None => &[],
        };
        if self.list.as_ref().is_some_and(|l| l.is_empty()) {
            ui.label(prose(msg!("window-phone-favourites-none")));
            ui.add_space(8.0);
        }
        let mut picked = Picked::default();
        rows(ui, list, &self.open, &self.adding, &mut picked);
        // the playlists come after the favourites: a quiet line says so the first time (a reload keeps what is shown, and says nothing)
        if self.playlists.is_none() && self.playlists_problem.is_none() && !self.ended {
            ui.add_space(6.0);
            ui.label(prose_sized(msg!("window-playlists-reading"), 12.0).color(super::theme::MUTED));
        }
        // the Sonos playlists, under their own heading: nothing when there are none, and a line when only they can't be read
        if let Some(playlists) = self.playlists.as_ref().filter(|p| !p.is_empty()) {
            // the row above ends in a line of its own, so the heading brings none
            ui.add_space(16.0);
            super::theme::first_section(ui);
            super::theme::section_with_gap(ui, &msg!("window-section-playlists"), None, 0.0);
            rows(ui, playlists, &self.open, &self.adding, &mut picked);
        }
        if let (Some(p), None) = (&self.playlists_problem, &self.problem) {
            ui.add_space(6.0);
            // the page's own button below reads both lists again, and the line names it
            ui.label(prose_sized(msg!("window-playlists-cant-read", button = msg!("window-phone-favourites-reload")), 12.0).color(PAPER)).on_hover_text(p);
        }
        let Picked { play, add, toggled } = picked;
        if let Some(key) = toggled {
            self.open = if self.open.as_ref() == Some(&key) { None } else { Some(key) };
        }
        // the question over the page, opened once when the speaker says a favourite would replace the queue
        let mut agreed = None;
        if let Some((e, r)) = &self.ask {
            if !self.asking.is_open() {
                let notice = r.notice();
                let title = clean_text(&e.title);
                self.asking.ask_about_with("replace", msg!("window-replace-title"), &title, move |t| msg!("window-phone-replace-question", notice = notice.as_str(), title = t), egui::Id::NULL.with("favourites-replace"), (msg!("window-replace-and-play"), msg!("window-keep-queue")));
            }
        }
        let was_open = self.asking.is_open();
        match self.asking.dialog(ui.ctx()) {
            Some(_) => agreed = Some(true),
            None if was_open && !self.asking.is_open() => agreed = Some(false),
            None => {}
        }
        ui.add_space(6.0);
        if w::page_action(ui, &msg!("window-phone-favourites-reload")).on_hover_text(msg!("window-favourites-reload-tip")).clicked() {
            let _ = self.job_tx.send(Job::Reload);
        }
        self.answer(agreed, play);
        if let (Some((e, place)), true) = (add, self.adding.is_none()) {
            // adding replaces nothing, so it neither asks nor clears a question that is waiting. One at a time: until it answers, a second tap does nothing
            self.adding = Some(clean_text(&e.title));
            let _ = self.job_tx.send(Job::Add(Box::new(e), place));
        }
    }

    /// Is the question about replacing the queue up? Back closes it (the answer is keep the queue).
    pub fn question_open(&self) -> bool {
        self.asking.is_open()
    }

    pub fn close_question(&mut self) {
        self.asking.close();
        self.ask = None;
    }

    /// What a press of the replace question, or of a favourite, starts.
    fn answer(&mut self, agreed: Option<bool>, play: Option<Entry>) {
        match agreed {
            Some(yes) => {
                if let (true, Some((e, _))) = (yes, self.ask.take()) {
                    let _ = self.job_tx.send(Job::Play(e, true));
                } else {
                    self.ask = None;
                }
            }
            None => {
                if let Some(e) = play {
                    self.ask = None;
                    let _ = self.job_tx.send(Job::Play(Box::new(e), false));
                }
            }
        }
    }
}

/// The rows of one list: a name with its kind under it, Play at the right, and for what can wait in the queue the quiet Queue word with its two actions.
fn rows(ui: &mut egui::Ui, list: &[Entry], open: &Option<(String, String)>, adding: &Option<String>, out: &mut Picked) {
    use super::phone_widgets as w;
    let idle = adding.is_none();
    for e in list {
        let title = clean_text(&e.title);
        let about = msg!("window-phone-favourite-play-about", title = title.as_str());
        // a tap on Play does what it always did. What can wait in the queue has a quiet Queue word beside it that opens two actions under the
        // name; a radio station or a line-in has none, because it can't wait
        if !e.can_queue() {
            if w::name_detail_action(ui, &title, e.kind.label(), &msg!("window-play"), &about).on_hover_text(msg!("window-play-tip", title = title.as_str())).clicked() {
                out.play = Some(e.clone());
            }
            continue;
        }
        let key = (e.id.clone(), e.uri.clone());
        let open = open.as_ref() == Some(&key);
        let queue_about = msg!("window-phone-favourite-queue-about", title = title.as_str());
        let (r1, r2, _) = w::name_detail_two_actions(ui, &title, e.kind.label(), (&msg!("window-play"), &about), (&msg!("window-favourite-queue"), &queue_about), open, idle);
        if r1.on_hover_text(msg!("window-play-tip", title = title.as_str())).clicked() {
            out.play = Some(e.clone());
        }
        if r2.on_hover_text(msg!("window-favourite-queue-tip", title = title.as_str())).clicked() && idle {
            out.toggled = Some(key.clone());
        }
        if open {
            ui.add_space(4.0);
            ui.add_enabled_ui(idle, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    let about = msg!("window-phone-favourite-next-about", title = title.as_str());
                    if w::text_action_about(ui, &msg!("window-play-next"), &about).on_hover_text(msg!("window-play-next-tip", title = title.as_str())).clicked() {
                        out.add = Some((e.clone(), Place::Next));
                    }
                    let about = msg!("window-phone-favourite-add-about", title = title.as_str());
                    if w::text_action_about(ui, &msg!("window-add-to-queue"), &about).on_hover_text(msg!("window-add-to-queue-tip", title = title.as_str())).clicked() {
                        out.add = Some((e.clone(), Place::End));
                    }
                });
            });
            // work in progress shows in the open row itself, so nothing above it moves
            if let Some(title) = &adding {
                ui.add(egui::Label::new(prose_sized(msg!("window-favourite-adding", title = title.as_str()), 12.0).color(super::theme::MUTED)).wrap());
                ui.add_space(4.0);
            }
            w::end_row(ui);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::FakeSpeaker;
    use crate::app::favourites::FAVOURITES;
    use crate::app::ports::{QueueSpeaker, Speaker};
    use crate::domain::library::Kind;
    use crate::ui::gui::phone::narrow;
    use std::time::{Duration, Instant};

    fn radio(n: usize) -> Entry {
        Entry { id: format!("FV:2/{n}"), title: format!("Station {n}"), uri: format!("x-sonosapi-stream:s{n}?sid=254&flags=8224&sn=0"), meta: format!("<DIDL-Lite><item id=\"R:{n}\"/></DIDL-Lite>"), kind: Kind::Radio, ..Default::default() }
    }

    /// A panel that has read these favourites from a fake speaker.
    fn read(entries: Vec<Entry>) -> (Arc<FakeSpeaker>, Favourites) {
        let sp = Arc::new(FakeSpeaker::new());
        sp.put_library(FAVOURITES, entries);
        let mut f = Favourites::start(&egui::Context::default(), sp.clone());
        let until = Instant::now() + Duration::from_secs(5);
        while f.list.is_none() && Instant::now() < until {
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(f.list.is_some(), "the favourites were read");
        (sp, f)
    }

    #[test]
    fn favourites_with_long_titles_stay_inside_the_window_and_start_at_the_left() {
        let long = "A favourite with a title that goes on and on, much longer than any phone screen is wide";
        let (_sp, mut f) = read(vec![Entry { title: long.into(), ..radio(1) }, radio(2), Entry { title: "Mid length title".into(), ..radio(3) }]);
        let problems = narrow::everywhere("favourites", &mut |ui| f.phone_ui(ui, "Den"));
        assert!(problems.is_empty(), "{}", problems.join("\n"));
        // the text of every button starts at the same place, whatever its length
        let frame = narrow::Window::new().frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        let starts: Vec<f32> = frame.words.iter().filter(|(_, t)| t.starts_with("Station") || t.starts_with("Mid") || t.starts_with("A fav")).map(|(r, _)| r.left()).collect();
        assert_eq!(starts.len(), 3, "{:?}", frame.words);
        assert!(starts.iter().all(|x| (x - starts[0]).abs() < 1.5), "{starts:?}");
    }

    #[test]
    fn the_phone_screen_is_one_button_for_each_favourite_in_a_narrow_window() {
        let (_sp, mut f) = read((0..8).map(radio).collect());
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        // all of them, not the first six, and the reload button
        assert_eq!(frame.pressable.len(), 8 + 1);
        assert_eq!(narrow::problem(&frame), None);
    }

    /// Reading the list again is a text action on the computer (as Reload and Remove are) and the phone's wide button on the phone.
    #[test]
    fn reading_the_list_again_is_a_text_action_on_the_computer_and_a_button_on_the_phone() {
        let (_sp, mut f) = read(vec![radio(0)]);
        let window = narrow::Window::new();
        let word = msg!("window-phone-favourites-reload");
        let desk = window.frame(vec![], &mut |ui| crate::ui::gui::phone_widgets::Size::DESK.draw_with(ui, |ui| f.phone_ui(ui, "Den")));
        assert!(desk.words.iter().any(|(_, t)| *t == word), "{:?}", desk.words);
        let phone = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        assert!(phone.words.iter().any(|(_, t)| *t == word.to_uppercase()), "{:?}", phone.words);
    }

    #[test]
    fn one_tap_on_a_favourite_plays_it() {
        let (sp, mut f) = read(vec![radio(0), radio(1)]);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        // the second favourite is the second button
        window.tap(frame.pressable[1].center(), &mut |ui| f.phone_ui(ui, "Den"));
        let until = Instant::now() + Duration::from_secs(5);
        let mut said = Vec::new();
        while said.is_empty() && Instant::now() < until {
            said = f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(matches!(said.as_slice(), [Ok(note)] if note.contains("Station 1")), "{said:?}");
        assert!(sp.transport().unwrap().contains("PLAYING"));
    }

    #[test]
    fn a_speaker_with_no_favourites_says_so_and_how_to_add_one() {
        let (_sp, mut f) = read(Vec::new());
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        assert_eq!(frame.pressable.len(), 1, "only reload");
        assert_eq!(narrow::problem(&frame), None);
    }

    #[test]
    fn a_favourite_that_would_replace_the_queue_asks_first_with_two_big_buttons() {
        let (sp, mut f) = read(vec![Entry { kind: Kind::Playlist, uri: "x-rincon-cpcontainer:1006206cspotify%3aplaylist%3a1?sid=9".into(), ..radio(0) }]);
        sp.fill_queue(3);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        window.tap(frame.pressable[0].center(), &mut |ui| f.phone_ui(ui, "Den"));
        let until = Instant::now() + Duration::from_secs(5);
        while f.ask.is_none() && Instant::now() < until {
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(f.ask.is_some(), "it asks before it replaces three songs");
        assert_eq!(sp.queue().len(), 3, "nothing changed yet");
        let asked = narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        // the question is over the page: its title, both answers, Keep first and the safe one
        assert!(asked.text.to_lowercase().contains("replace the queue?"), "{}", asked.text);
        let keep = asked.words.iter().position(|(_, t)| t.eq_ignore_ascii_case("keep the queue")).expect("keep the queue");
        let yes = asked.words.iter().position(|(_, t)| t.eq_ignore_ascii_case("replace and play")).expect("replace and play");
        assert!(keep < yes, "the safe answer comes first");
        assert_eq!(narrow::problem(&asked), None);
        assert_eq!(sp.queue().len(), 3, "nothing changed while it is asked");
        // keeping closes it, changes nothing and does not ask again by itself
        window.tap(asked.words[keep].0.center(), &mut |ui| f.phone_ui(ui, "Den"));
        assert!(!f.question_open() && f.ask.is_none(), "keeping closes the question");
        let after = narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        assert!(!after.text.to_lowercase().contains("replace the queue?"), "it is not asked again");
        assert_eq!(sp.queue().len(), 3);
    }

    #[test]
    fn back_closes_the_question_about_the_queue_and_replacing_it_plays_the_favourite() {
        let (sp, mut f) = read(vec![Entry { kind: Kind::Playlist, uri: "x-rincon-cpcontainer:1006206cspotify%3aplaylist%3a1?sid=9".into(), ..radio(0) }]);
        sp.fill_queue(3);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        window.tap(frame.pressable[0].center(), &mut |ui| f.phone_ui(ui, "Den"));
        let until = Instant::now() + Duration::from_secs(5);
        while f.ask.is_none() && Instant::now() < until {
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        assert!(f.question_open());
        f.close_question();
        assert!(!f.question_open() && f.ask.is_none());
        assert_eq!(sp.queue().len(), 3);
        // asked again, and answered with the replace button
        window.tap(frame.pressable[0].center(), &mut |ui| f.phone_ui(ui, "Den"));
        let until = Instant::now() + Duration::from_secs(5);
        while f.ask.is_none() && Instant::now() < until {
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        let asked = narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        let yes = asked.words.iter().find(|(_, t)| t.eq_ignore_ascii_case("replace and play")).expect("replace and play").0.center();
        window.tap(yes, &mut |ui| f.phone_ui(ui, "Den"));
        let until = Instant::now() + Duration::from_secs(5);
        while sp.queue().len() == 3 && Instant::now() < until {
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_ne!(sp.queue().len(), 3, "the queue was replaced");
    }

    #[test]
    fn a_second_question_while_one_is_open_is_dropped_so_the_answer_plays_the_first() {
        let (_sp, mut f) = read(vec![radio(0)]);
        let named = |n: usize, title: &str| Box::new(Entry { title: title.into(), ..radio(n) });
        let r = || Replacing { room: "Den".into(), tracks: 3 };
        f.take_ask(named(1, "Aaa"), r());
        f.take_ask(named(2, "Bbb"), r());
        assert_eq!(f.ask.as_ref().map(|(e, _)| e.title.as_str()), Some("Aaa"), "the question stays about the first");
        // keeping plays nothing and clears it; a later question is taken again
        f.answer(Some(false), None);
        assert!(f.ask.is_none());
        f.take_ask(named(2, "Bbb"), r());
        assert_eq!(f.ask.as_ref().map(|(e, _)| e.title.as_str()), Some("Bbb"));
    }

    #[test]
    fn two_playlists_tapped_before_the_answer_play_the_first_and_clear_and_fill_once() {
        let playlist = |n: usize| Entry { kind: Kind::Playlist, uri: format!("x-rincon-cpcontainer:1006206cspotify%3aplaylist%3a{n}?sid=9"), title: format!("List {n}"), ..radio(n) };
        let (sp, mut f) = read(vec![playlist(1), playlist(2)]);
        sp.fill_queue(3);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        // both are tapped before anyone answers
        window.tap(frame.pressable[0].center(), &mut |ui| f.phone_ui(ui, "Den"));
        // each playlist is two words: play and queue
        window.tap(frame.pressable[2].center(), &mut |ui| f.phone_ui(ui, "Den"));
        let until = Instant::now() + Duration::from_secs(5);
        while f.ask.is_none() && Instant::now() < until {
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        // let the second question reach the panel too
        for _ in 0..20 {
            f.drain();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(f.ask.as_ref().map(|(e, _)| e.title.as_str()), Some("List 1"), "the question is about the first");
        assert!(sp.queue_log().is_empty(), "nothing changed yet: {:?}", sp.queue_log());
        let asked = narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        let yes = asked.words.iter().find(|(_, t)| t.eq_ignore_ascii_case("replace and play")).expect("replace and play").0.center();
        window.tap(yes, &mut |ui| f.phone_ui(ui, "Den"));
        let until = Instant::now() + Duration::from_secs(5);
        while !sp.queue_log().iter().any(|l| l.starts_with("play")) && Instant::now() < until {
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        let log = sp.queue_log();
        assert_eq!(log.iter().map(|l| l.split_whitespace().next().unwrap_or("")).collect::<Vec<_>>(), ["clear", "add", "play"], "{log:?}");
        assert!(log.iter().all(|l| !l.contains("playlist%3a2")), "the second playlist was never played: {log:?}");
        assert!(f.ask.is_none() && !f.question_open(), "no second question is left");
    }

    #[test]
    fn a_list_that_cannot_be_read_offers_to_try_again() {
        let sp = Arc::new(FakeSpeaker::new());
        sp.refuse_library(true);
        let mut f = Favourites::start(&egui::Context::default(), sp);
        let until = Instant::now() + Duration::from_secs(5);
        while f.problem.is_none() && Instant::now() < until {
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        assert_eq!(frame.pressable.len(), 1, "try again");
        assert_eq!(narrow::problem(&frame), None);
    }

    fn playlist(n: usize) -> Entry {
        Entry { kind: Kind::Playlist, uri: format!("x-rincon-cpcontainer:1006206cspotify%3aplaylist%3a{n}?sid=9"), title: format!("List {n}"), ..radio(n) }
    }

    fn wait_for_note(f: &mut Favourites) -> Vec<Result<String, String>> {
        let until = Instant::now() + Duration::from_secs(5);
        let mut said = Vec::new();
        while said.is_empty() && Instant::now() < until {
            said = f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        said
    }

    /// The centre of the word with these letters on a settled phone page.
    fn word_at(window: &narrow::Window, f: &mut Favourites, text: &str) -> egui::Pos2 {
        let frame = narrow::settled(window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        frame.words.iter().find(|(_, t)| t.eq_ignore_ascii_case(text)).unwrap_or_else(|| panic!("{text}: {:?}", frame.words)).0.center()
    }

    fn tap(window: &narrow::Window, f: &mut Favourites, at: egui::Pos2) {
        window.tap(at, &mut |ui| f.phone_ui(ui, "Den"));
        // a second frame, as a real screen draws
        window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
    }

    fn tap_word(window: &narrow::Window, f: &mut Favourites, text: &str) {
        let at = word_at(window, f, text);
        tap(window, f, at);
    }

    #[test]
    fn a_row_stays_as_short_as_it_was_and_a_playlist_has_a_quiet_queue_word_that_a_radio_station_lacks() {
        let (_sp, mut f) = read(vec![radio(0), playlist(1)]);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        // the station: play. the playlist: play and queue. and reload
        assert_eq!(frame.pressable.len(), 1 + 2 + 1, "{:?}", frame.words);
        let words: Vec<String> = frame.words.iter().map(|(_, t)| t.to_lowercase()).collect();
        assert_eq!(words.iter().filter(|t| *t == "queue").count(), 1, "{words:?}");
        assert!(!words.iter().any(|t| t == "play next" || t == "add to the queue"), "closed until Queue is tapped: {words:?}");
        assert_eq!(narrow::problem(&frame), None);
        // the playlist's row is no taller than the station's
        let heights: Vec<f32> = frame.pressable.iter().map(|r| r.height()).collect();
        assert!((heights[0] - heights[1]).abs() < 8.0, "{heights:?}");
    }

    #[test]
    fn queue_opens_the_two_actions_a_second_tap_closes_them_and_only_one_row_is_open() {
        let (_sp, mut f) = read(vec![playlist(1), playlist(2)]);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        // the first row's Queue is the second pressable thing
        tap(&window, &mut f, frame.pressable[1].center());
        let open = narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        let words: Vec<String> = open.words.iter().map(|(_, t)| t.to_lowercase()).collect();
        assert_eq!((words.iter().filter(|t| *t == "play next").count(), words.iter().filter(|t| *t == "add to the queue").count()), (1, 1), "{words:?}");
        assert_eq!(narrow::problem(&open), None);
        // the two actions line up with the name's left edge
        let name = open.words.iter().find(|(_, t)| t == "List 1").unwrap().0.left();
        let next = open.words.iter().find(|(_, t)| t.eq_ignore_ascii_case("play next")).unwrap().0.left();
        assert!((name - next).abs() < 1.5, "name at {name}, action at {next}");
        // another row's Queue closes the first and opens the second
        let second = open.words.iter().filter(|(_, t)| t.eq_ignore_ascii_case("queue")).nth(1).unwrap().0.center();
        tap(&window, &mut f, second);
        let now = narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        assert_eq!(now.words.iter().filter(|(_, t)| t.eq_ignore_ascii_case("play next")).count(), 1, "one row is open at a time");
        assert_eq!(f.open.as_ref().map(|k| k.0.as_str()), Some("FV:2/2"));
        // and its own Queue closes it
        let again = now.words.iter().filter(|(_, t)| t.eq_ignore_ascii_case("queue")).nth(1).unwrap().0.center();
        tap(&window, &mut f, again);
        assert!(f.open.is_none());
    }

    #[test]
    fn the_open_row_stays_on_the_same_favourite_when_the_list_is_read_again() {
        let (sp, mut f) = read(vec![playlist(1), playlist(2)]);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        tap(&window, &mut f, frame.pressable[3].center());
        assert_eq!(f.open.as_ref().map(|k| k.0.as_str()), Some("FV:2/2"));
        // the list comes back with a new one in front
        sp.put_library(FAVOURITES, vec![playlist(9), playlist(1), playlist(2)]);
        f.job_tx.send(Job::Reload).unwrap();
        let until = Instant::now() + Duration::from_secs(5);
        while f.list.as_ref().map(|l| l.len()) != Some(3) && Instant::now() < until {
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        let frame = narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        let open_at = frame.words.iter().find(|(_, t)| t.eq_ignore_ascii_case("play next")).expect("still open").0;
        let list2 = frame.words.iter().find(|(_, t)| t == "List 2").unwrap().0;
        assert!(open_at.top() > list2.bottom(), "the actions are under List 2");
    }

    #[test]
    fn the_queue_word_and_the_two_actions_fit_at_every_width_and_the_largest_text() {
        let long = "A playlist with a title that goes on and on, much longer than any phone screen is wide";
        let (_sp, mut f) = read(vec![Entry { title: long.into(), ..playlist(1) }, playlist(2)]);
        f.open = Some((playlist(1).id, playlist(1).uri));
        let problems = narrow::everywhere("favourites with an open row", &mut |ui| f.phone_ui(ui, "Den"));
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    #[test]
    fn play_next_and_add_put_it_in_the_queue_without_asking_clearing_or_playing() {
        let (sp, mut f) = read(vec![playlist(1)]);
        sp.fill_queue(5);
        sp.queue_to_track(2).unwrap();
        sp.play().unwrap();
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        tap(&window, &mut f, frame.pressable[1].center());
        tap_word(&window, &mut f, "play next");
        let said = wait_for_note(&mut f);
        assert!(matches!(said.as_slice(), [Ok(note)] if note.contains("List 1") && note.contains("right after the track that plays now")), "{said:?}");
        assert!(f.open.is_none(), "the row closes once it was chosen and answered");
        assert!(f.ask.is_none() && !f.question_open(), "nothing is replaced, so nothing is asked");
        assert_eq!(sp.queue_log().last().unwrap(), &format!("insert {} at 3", playlist(1).uri));
        tap(&window, &mut f, frame.pressable[1].center());
        tap_word(&window, &mut f, "add to the queue");
        let said = wait_for_note(&mut f);
        assert!(matches!(said.as_slice(), [Ok(note)] if note.contains("end of the queue")), "{said:?}");
        assert!(sp.queue_log().last().unwrap().ends_with(" at 0"));
        assert!(!sp.queue_log().iter().any(|l| l == "clear" || l == "play queue"));
        assert_eq!(sp.current_track().unwrap(), Some(2));
        assert_eq!(sp.queue().len(), 7);
    }

    #[test]
    fn a_plain_tap_on_a_playlist_still_plays_it() {
        let (sp, mut f) = read(vec![playlist(1)]);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        window.tap(frame.pressable[0].center(), &mut |ui| f.phone_ui(ui, "Den"));
        let said = wait_for_note(&mut f);
        assert!(matches!(said.as_slice(), [Ok(note)] if note.contains("List 1")), "{said:?}");
        assert_eq!(sp.queue_log(), ["clear".to_string(), format!("add item {}", playlist(1).uri), "play queue".to_string()]);
    }

    #[test]
    fn a_room_that_follows_another_says_so_when_a_playlist_is_added() {
        let (sp, mut f) = read(vec![playlist(1)]);
        sp.set_coordinator("RINCON_FAKE01400", "RINCON_OTHER");
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        tap(&window, &mut f, frame.pressable[1].center());
        tap_word(&window, &mut f, "add to the queue");
        let said = wait_for_note(&mut f);
        assert!(matches!(said.as_slice(), [Err(e)] if !e.is_empty()), "{said:?}");
        assert!(sp.queue().is_empty());
    }

    #[test]
    fn two_quick_taps_add_once_and_a_failed_or_finished_add_frees_the_actions() {
        let (sp, mut f) = read(vec![playlist(1)]);
        sp.fill_queue(2);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        tap(&window, &mut f, frame.pressable[1].center());
        let add = word_at(&window, &mut f, "add to the queue");
        // two taps before the speaker has answered (nothing is drained in between)
        window.tap(add, &mut |ui| f.phone_ui(ui, "Den"));
        assert!(f.adding.is_some(), "busy from the first tap");
        window.tap(add, &mut |ui| f.phone_ui(ui, "Den"));
        let busy = narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        assert!(busy.text.contains("Adding List 1"), "the row says it is busy: {}", busy.text);
        window.tap(word_at(&window, &mut f, "queue"), &mut |ui| f.phone_ui(ui, "Den"));
        assert!(f.open.is_some(), "the Queue word does nothing while it works");
        let said = wait_for_note(&mut f);
        assert_eq!(said.len(), 1, "{said:?}");
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(sp.queue_log().iter().filter(|l| l.starts_with("insert")).count(), 1, "{:?}", sp.queue_log());
        assert!(f.adding.is_none() && f.open.is_none(), "answered: free and closed");
        // free again: a new add goes through
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        tap(&window, &mut f, frame.pressable[1].center());
        tap_word(&window, &mut f, "play next");
        wait_for_note(&mut f);
        assert_eq!(sp.queue_log().iter().filter(|l| l.starts_with("insert")).count(), 2);
        // a failed add frees it too
        sp.refuse_queue(true);
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        tap(&window, &mut f, frame.pressable[1].center());
        tap_word(&window, &mut f, "add to the queue");
        let said = wait_for_note(&mut f);
        assert!(matches!(said.as_slice(), [Err(_)]), "{said:?}");
        assert!(f.adding.is_none(), "free again");
        assert_eq!(f.open.as_ref().map(|k| k.0.as_str()), Some("FV:2/1"), "a failed add keeps the row open, so a retry is one tap");
        sp.refuse_queue(false);
        tap_word(&window, &mut f, "add to the queue");
        let said = wait_for_note(&mut f);
        assert!(matches!(said.as_slice(), [Ok(_)]), "{said:?}");
        assert_eq!(sp.queue_log().iter().filter(|l| l.starts_with("insert")).count(), 3);
        assert!(f.open.is_none(), "an add that worked closes the row");
    }

    #[test]
    fn play_and_queue_are_at_least_16_points_apart_where_they_share_a_line() {
        let (_sp, mut f) = read(vec![playlist(1)]);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        let (play, queue) = (frame.pressable[0], frame.pressable[1]);
        assert!((play.center().y - queue.center().y).abs() < 4.0, "on one line at 360 wide: {play:?} {queue:?}");
        assert!(queue.left() - play.right() >= 16.0 - 0.5, "{play:?} {queue:?}");
    }

    /// A window for a room that follows another: the queue is the leader's. Returns the follower, the leader and the page.
    fn follower_and_leader() -> (Arc<FakeSpeaker>, Arc<FakeSpeaker>, Favourites) {
        use crate::app::ports::Speaker;
        let follower = Arc::new(FakeSpeaker::new());
        follower.put_library(FAVOURITES, vec![playlist(1)]);
        let leader = Arc::new(FakeSpeaker::new());
        let leader_player = crate::domain::player::Player { address: "192.0.2.77".into(), uuid: "RINCON_LEADER".into(), room: "Kitchen".into() };
        follower.set_coordinator("RINCON_FAKE01400", "RINCON_LEADER");
        follower.set_layout_rooms(vec![leader_player]);
        follower.fill_queue(2);
        leader.fill_queue(5);
        let (leader_dev, follower_dev): (Arc<dyn Device>, Arc<dyn Device>) = (leader.clone(), follower.clone());
        struct Nothing;
        impl crate::app::ports::Network for Nothing {
            fn find(&self) -> crate::R<Vec<crate::domain::player::Player>> {
                Err("not searched".into())
            }
            fn resolve(&self, _: &str) -> crate::R<crate::domain::player::Player> {
                Err("not used".into())
            }
        }
        let lead_of: LeadOf = Arc::new(move |sp| Ok((leader_dev.clone(), crate::app::leader::lead(&Nothing, &**sp)?)));
        let mut f = Favourites::start_with(&egui::Context::default(), follower_dev, lead_of);
        let until = Instant::now() + Duration::from_secs(5);
        while f.list.is_none() && Instant::now() < until {
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(f.list.is_some());
        let _ = follower.player();
        (follower, leader, f)
    }

    #[test]
    fn an_add_from_a_room_that_follows_another_goes_to_the_leaders_queue_and_leaves_its_own_alone() {
        let (follower, leader, mut f) = follower_and_leader();
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        tap(&window, &mut f, frame.pressable[1].center());
        tap_word(&window, &mut f, "add to the queue");
        let said = wait_for_note(&mut f);
        assert!(matches!(said.as_slice(), [Ok(_)]), "{said:?}");
        assert!(leader.queue_log().iter().any(|l| l.starts_with("insert")), "{:?}", leader.queue_log());
        assert!(follower.queue_log().iter().all(|l| !l.starts_with("insert")), "{:?}", follower.queue_log());
        assert_eq!(follower.queue().len(), 2, "the follower's own queue is untouched");
    }

    /// A panel that has read these two lists from a fake speaker; a list that is `None` is refused.
    fn read_both(favs: Option<Vec<Entry>>, lists: Option<Vec<Entry>>) -> (Arc<FakeSpeaker>, Favourites) {
        use crate::app::favourites::PLAYLISTS;
        let sp = Arc::new(FakeSpeaker::new());
        match favs {
            Some(l) => sp.put_library(FAVOURITES, l),
            None => sp.refuse_list(FAVOURITES),
        }
        match lists {
            Some(l) => sp.put_library(PLAYLISTS, l),
            None => sp.refuse_list(PLAYLISTS),
        }
        let mut f = Favourites::start(&egui::Context::default(), sp.clone());
        let until = Instant::now() + Duration::from_secs(5);
        while ((f.list.is_none() && f.problem.is_none()) || (f.playlists.is_none() && f.playlists_problem.is_none())) && Instant::now() < until {
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        (sp, f)
    }

    fn sonos_playlist(n: usize) -> Entry {
        Entry { id: format!("SQ:{n}"), uri: format!("x-rincon-playlist:RINCON_FAKE01400#SQ:{n}"), title: format!("Mix {n}"), ..playlist(n) }
    }

    #[test]
    fn the_sonos_playlists_are_under_their_own_heading_with_play_and_queue() {
        let (_sp, mut f) = read_both(Some(vec![radio(0)]), Some(vec![sonos_playlist(1), sonos_playlist(2)]));
        let window = narrow::Window::new();
        let frame = narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        let words: Vec<String> = frame.words.iter().map(|(_, t)| t.to_lowercase()).collect();
        let at = |w: &str| words.iter().position(|t| t == w).unwrap_or_else(|| panic!("{w}: {words:?}"));
        assert!(at("station 0") < at("sonos playlists") && at("sonos playlists") < at("mix 1") && at("mix 1") < at("mix 2"), "{words:?}");
        // station: play. two playlists: play and queue each. reload
        assert_eq!(frame.pressable.len(), 1 + 4 + 1, "{words:?}");
        assert_eq!(narrow::problem(&frame), None);
        let problems = narrow::everywhere("favourites", &mut |ui| f.phone_ui(ui, "Den"));
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    #[test]
    fn the_favourites_show_while_the_playlists_are_still_being_read() {
        use crate::app::favourites::PLAYLISTS;
        let sp = Arc::new(FakeSpeaker::new());
        sp.put_library(FAVOURITES, vec![radio(0)]);
        sp.put_library(PLAYLISTS, vec![sonos_playlist(1)]);
        let answer = sp.hold_list(PLAYLISTS);
        let mut f = Favourites::start(&egui::Context::default(), sp.clone());
        let wait = |f: &mut Favourites, done: &dyn Fn(&Favourites) -> bool| {
            let until = Instant::now() + Duration::from_secs(5);
            while !done(f) && Instant::now() < until {
                f.drain();
                std::thread::sleep(Duration::from_millis(5));
            }
            done(f)
        };
        assert!(wait(&mut f, &|f| f.list.is_some()), "the favourites wait for nothing");
        assert!(f.playlists.is_none() && f.playlists_problem.is_none());
        drop(answer);
        assert!(wait(&mut f, &|f| f.playlists.is_some()), "and the playlists come after them");
    }

    #[test]
    fn no_sonos_playlists_show_no_heading() {
        let (_sp, mut f) = read_both(Some(vec![radio(0)]), Some(Vec::new()));
        let frame = narrow::settled(&narrow::Window::new(), narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        assert!(!frame.words.iter().any(|(_, t)| t.eq_ignore_ascii_case("sonos playlists")), "{:?}", frame.words);
    }

    #[test]
    fn a_tap_on_a_sonos_playlist_asks_before_it_replaces_the_queue_and_queue_adds_it_at_the_end() {
        let (sp, mut f) = read_both(Some(Vec::new()), Some(vec![sonos_playlist(1)]));
        sp.fill_queue(3);
        sp.containers_hold(2);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        // the playlist's Play is the first button: with songs in the queue it asks and changes nothing
        window.tap(frame.pressable[0].center(), &mut |ui| f.phone_ui(ui, "Den"));
        let until = Instant::now() + Duration::from_secs(5);
        while f.ask.is_none() && Instant::now() < until {
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(f.ask.is_some());
        assert_eq!(sp.queue().len(), 3);
        // Queue, then add to the queue
        f.close_question();
        tap_word(&window, &mut f, "queue");
        tap_word(&window, &mut f, "add to the queue");
        let said = wait_for_note(&mut f);
        assert!(matches!(said.as_slice(), [Ok(note)] if note.contains("Mix 1") && note.contains("end of the queue")), "{said:?}");
        assert_eq!(sp.queue().len(), 5);
    }

    #[test]
    fn a_favourites_list_that_cannot_be_read_leaves_the_playlists_and_the_other_way_round() {
        let (_sp, mut f) = read_both(None, Some(vec![sonos_playlist(1)]));
        let frame = narrow::settled(&narrow::Window::new(), narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        let words: Vec<String> = frame.words.iter().map(|(_, t)| t.to_lowercase()).collect();
        assert!(words.iter().any(|t| t == "mix 1") && words.iter().any(|t| t.contains("can't read the favourites")), "{words:?}");
        assert!(!words.iter().any(|t| t.contains("can't read the sonos playlists")), "{words:?}");
        let (_sp, mut f) = read_both(Some(vec![radio(0)]), None);
        let frame = narrow::settled(&narrow::Window::new(), narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        let words: Vec<String> = frame.words.iter().map(|(_, t)| t.to_lowercase()).collect();
        assert!(words.iter().any(|t| t == "station 0") && words.iter().any(|t| t.contains("can't read the sonos playlists")), "{words:?}");
        assert!(!words.iter().any(|t| t.contains("can't read the favourites")), "{words:?}");
        assert_eq!(narrow::problem(&frame), None);
        // both refused: one problem line and one try again, as before
        let (_sp, mut f) = read_both(None, None);
        let frame = narrow::settled(&narrow::Window::new(), narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        assert_eq!(frame.pressable.len(), 1, "{:?}", frame.words);
    }
    /// Drain until `done`, for at most five seconds.
    fn wait_until(f: &mut Favourites, done: &dyn Fn(&Favourites) -> bool) -> bool {
        let until = Instant::now() + Duration::from_secs(5);
        while !done(f) && Instant::now() < until {
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        done(f)
    }

    /// The words on the page, lower case.
    fn words_of(f: &mut Favourites) -> Vec<String> {
        let frame = narrow::settled(&narrow::Window::new(), narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        frame.words.iter().map(|(_, t)| t.to_lowercase()).collect()
    }

    /// A speaker that holds the playlists back, with these favourites.
    fn slow_playlists(favs: Vec<Entry>) -> (Arc<FakeSpeaker>, std::sync::mpsc::Sender<()>, Favourites) {
        use crate::app::favourites::PLAYLISTS;
        let sp = Arc::new(FakeSpeaker::new());
        sp.put_library(FAVOURITES, favs);
        sp.put_library(PLAYLISTS, vec![sonos_playlist(1)]);
        let answer = sp.hold_list(PLAYLISTS);
        let mut f = Favourites::start(&egui::Context::default(), sp.clone());
        assert!(wait_until(&mut f, &|f| f.list.is_some()), "the favourites wait for nothing");
        (sp, answer, f)
    }

    #[test]
    fn a_tap_on_play_is_taken_while_the_playlists_are_still_being_read() {
        let (sp, answer, mut f) = slow_playlists(vec![radio(0)]);
        assert!(f.playlists.is_none(), "the playlists are still held back");
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        window.tap(frame.pressable[0].center(), &mut |ui| f.phone_ui(ui, "Den"));
        let said = wait_for_note(&mut f);
        assert!(matches!(said.as_slice(), [Ok(note)] if note.contains("Station 0")), "{said:?}");
        assert!(sp.transport().unwrap().contains("PLAYING"));
        assert!(f.playlists.is_none(), "and they were still not there when it played");
        drop(answer);
        assert!(wait_until(&mut f, &|f| f.playlists.is_some()));
    }

    #[test]
    fn a_reload_while_an_older_read_of_the_playlists_runs_never_ends_with_the_older_answer() {
        use crate::app::favourites::PLAYLISTS;
        let (sp, answer, f) = slow_playlists(vec![radio(0)]);
        // the list changes on the speaker and the page is asked to read it again, while the first read of the playlists is still out
        sp.put_library(PLAYLISTS, vec![sonos_playlist(2)]);
        f.job_tx.send(Job::Reload).unwrap();
        let favourite_reads = |sp: &FakeSpeaker| sp.browses().iter().filter(|(id, _, _)| id == FAVOURITES).count();
        let until = Instant::now() + Duration::from_secs(5);
        while favourite_reads(&sp) < 2 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(favourite_reads(&sp), 2, "the reload read the favourites again");
        drop(answer);
        // every answer the page is sent, one by one: a look at the page alone would miss an older one that comes just before the newer
        let mut sent = Vec::new();
        while let Ok(found) = f.list_rx.recv_timeout(if sent.is_empty() { Duration::from_secs(5) } else { Duration::from_millis(200) }) {
            if let Found::Playlists(Ok(l)) = found {
                sent.push(l.into_iter().map(|e| e.title).collect::<Vec<_>>());
            }
        }
        assert_eq!(sent, vec![vec!["Mix 2".to_string()]], "only the newer answer is sent");
    }

    #[test]
    fn a_quiet_line_says_the_playlists_are_coming_the_first_time_and_nothing_after() {
        let (_sp, answer, mut f) = slow_playlists(Vec::new());
        let line = "reading the sonos playlists";
        let words = words_of(&mut f);
        assert!(words.iter().any(|t| t == line), "{words:?}");
        // with no favourites the page still says so, and the line is under it
        assert!(words.iter().any(|t| t.starts_with("no favourites yet")), "{words:?}");
        drop(answer);
        assert!(wait_until(&mut f, &|f| f.playlists.is_some()));
        assert!(!words_of(&mut f).iter().any(|t| t == line), "gone once they are in");
        // a reload keeps what is shown and says nothing
        f.job_tx.send(Job::Reload).unwrap();
        f.drain();
        assert!(!words_of(&mut f).iter().any(|t| t == line));
        // playlists that could not be read are not "being read" either
        let (_sp, mut f) = read_both(Some(vec![radio(0)]), None);
        assert!(!words_of(&mut f).iter().any(|t| t == line));
    }

    #[test]
    fn the_quiet_line_has_a_message_in_the_made_up_language() {
        use crate::i18n::tests::in_language;
        let (_sp, answer, mut f) = slow_playlists(vec![radio(0)]);
        in_language("xx", || {
            let words = words_of(&mut f);
            assert!(words.iter().any(|t| t == "xx: reading the sonos playlists"), "{words:?}");
        });
        drop(answer);
        let (_sp, mut f) = read_both(Some(vec![radio(0)]), None);
        in_language("xx", || {
            let words = words_of(&mut f);
            assert!(words.iter().any(|t| t.starts_with("xx: can't read the sonos playlists") && t.contains("xx: read the list again")), "{words:?}");
        });
    }

    #[test]
    fn the_line_about_unread_playlists_says_what_to_do_in_the_words_of_the_button() {
        use crate::i18n::tests::in_language;
        let (_sp, mut f) = read_both(Some(vec![radio(0)]), None);
        for language in ["en", "nl"] {
            in_language(language, || {
                let words = words_of(&mut f);
                let button = msg!("window-phone-favourites-reload").to_lowercase();
                let line = words.iter().find(|t| t.starts_with("can't read the sonos") || t.starts_with("kan de sonos")).unwrap_or_else(|| panic!("{words:?}"));
                assert!(line.contains(&button), "{language}: the line names the button {button:?}: {line}");
                assert!(words.contains(&button), "{language}: and the button is there: {words:?}");
            });
        }
    }

    #[test]
    fn stale_favourites_after_a_failed_reload_with_the_playlists_failing_too_show_only_the_favourites_line() {
        use crate::app::favourites::PLAYLISTS;
        let (sp, mut f) = read_both(Some(vec![radio(0)]), Some(vec![sonos_playlist(1)]));
        sp.refuse_list(FAVOURITES);
        sp.refuse_list(PLAYLISTS);
        f.job_tx.send(Job::Reload).unwrap();
        assert!(wait_until(&mut f, &|f| f.problem.is_some() && f.playlists_problem.is_some()));
        let words = words_of(&mut f);
        // what was read stays on the page, with one line about the favourites and none about the playlists
        assert!(words.iter().any(|t| t == "station 0") && words.iter().any(|t| t == "mix 1"), "{words:?}");
        assert!(words.iter().any(|t| t.contains("can't read the favourites")), "{words:?}");
        assert!(!words.iter().any(|t| t.contains("can't read the sonos playlists")), "{words:?}");
    }

    #[test]
    fn a_crash_of_the_thread_that_reads_the_playlists_is_noticed_and_the_window_closing_ends_it() {
        let (list_tx, list_rx) = channel();
        let (job_tx, _job_rx) = channel::<Job>();
        let (_said_tx, said_rx) = channel();
        let mut f = Favourites::from_parts(list_rx, job_tx, said_rx);
        let (read_tx, read_rx) = channel();
        // the worker keeps its end of the channel open, so the crash is only known by what the guard sends
        let _worker = list_tx.clone();
        let handle = thread::spawn(move || read_playlists_apart(read_rx, list_tx, egui::Context::default(), || panic!("a bug")));
        read_tx.send(()).unwrap();
        assert!(handle.join().is_err());
        let mut notes = Vec::new();
        let until = Instant::now() + Duration::from_secs(5);
        while notes.is_empty() && Instant::now() < until {
            notes = f.drain();
        }
        assert!(matches!(notes.as_slice(), [Err(e)] if *e == msg!("window-worker-gone")), "{notes:?}");
        // said once
        assert!(f.drain().is_empty());
        // before there is a list the page says what happened, not that it is still reading
        let words = words_of(&mut f);
        assert!(!words.iter().any(|t| t == &msg!("window-favourites-reading").to_lowercase()), "{words:?}");
        assert!(words.iter().any(|t| t == &msg!("window-worker-gone").to_lowercase()), "{words:?}");
        // and the page doesn't go on saying the playlists are being read
        f.list = Some(vec![radio(0)]);
        assert!(!words_of(&mut f).iter().any(|t| t == "reading the sonos playlists"));
        // and the thread ends when the requests stop coming (the page is gone), without a crash
        let (list_tx, list_rx) = channel();
        let (read_tx, read_rx) = channel();
        let handle = thread::spawn(move || read_playlists_apart(read_rx, list_tx, egui::Context::default(), || Ok(Vec::new())));
        drop(read_tx);
        assert!(handle.join().is_ok() && list_rx.try_recv().is_err());
        // and when the page stops listening while a read was out
        let (list_tx, list_rx) = channel();
        let (read_tx, read_rx) = channel();
        drop(list_rx);
        let handle = thread::spawn(move || read_playlists_apart(read_rx, list_tx, egui::Context::default(), || Ok(Vec::new())));
        read_tx.send(()).unwrap();
        assert!(handle.join().is_ok());
    }

    #[test]
    fn a_read_of_the_playlists_that_is_asked_for_again_while_it_runs_is_never_sent() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let (found_tx, found_rx) = channel();
        let (read_tx, read_rx) = channel();
        let (reads, again) = (AtomicUsize::new(0), std::sync::Mutex::new(Some(read_tx.clone())));
        let handle = thread::spawn(move || {
            read_playlists_apart(read_rx, found_tx, egui::Context::default(), || {
                // the first read is out when the page asks again, and so is a third request behind it
                let n = reads.fetch_add(1, Ordering::SeqCst);
                if let Some(again) = again.lock().unwrap().take() {
                    again.send(()).unwrap();
                    again.send(()).unwrap();
                }
                Ok(vec![Entry { title: format!("read {n}"), ..Default::default() }])
            })
        });
        read_tx.send(()).unwrap();
        drop(read_tx);
        handle.join().unwrap();
        let sent: Vec<String> = found_rx.try_iter().filter_map(|f| match f { Found::Playlists(Ok(l)) => Some(l[0].title.clone()), _ => None }).collect();
        assert_eq!(sent, ["read 1"], "one answer, the newest (two requests behind a slow read are one)");
    }
}
