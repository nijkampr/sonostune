//! The Sonos favourites: a short list with a play button each. The speaker
//! keeps the list, so no account is needed here.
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
use super::theme::{prose, prose_sized, mono, mono_sized, primary, section, toggle, ACCENT, MUTED, PAPER};
use crate::app::favourites::{self, Started};
use crate::app::queue::Replacing;
use crate::domain::library::{Entry, Kind};
use crate::domain::now::clean_text;
use crate::i18n::msg;

/// How many show before "show all".
const SHORT: usize = 6;

enum Job {
    Reload,
    /// The favourite, and whether the person already agreed to replace the queue.
    Play(Box<Entry>, bool),
}

enum Said {
    Note(Result<String, String>),
    /// Playing this replaces the songs in the queue: ask first.
    Ask(Box<Entry>, Replacing),
}

pub struct Favourites {
    list: Option<Vec<Entry>>,
    /// Why the last read failed, until a read works.
    problem: Option<String>,
    list_rx: Receiver<Result<Vec<Entry>, String>>,
    job_tx: Sender<Job>,
    said_rx: Receiver<Said>,
    /// The favourite waiting for a yes, and what it would replace.
    ask: Option<(Box<Entry>, Replacing)>,
    /// The question about it on the phone.
    asking: super::profile_remove::Remove,
    all: bool,
    /// The worker crashed and this was said.
    ended: bool,
}

impl Favourites {
    /// Only for a picture (SONOSTUNE_LOOK with SONOSTUNE_SHOT): `favs` gives the page three favourites (the demo has none), and with `replace`
    /// the question about replacing the queue before the second one plays.
    pub fn for_a_picture(&mut self, looks: &[String]) {
        if !looks.iter().any(|l| l == "favs") {
            return;
        }
        let entry = |n: usize, title: &str, kind: Kind| Entry { id: format!("FV:2/{n}"), title: title.into(), uri: format!("x-rincon-cpcontainer:{n}"), kind, ..Default::default() };
        self.list = Some(vec![entry(1, "Radio 2", Kind::Radio), entry(2, "Sunday morning, the long mix of slow songs for a rainy day", Kind::Playlist), entry(3, "Night Shift", Kind::Album)]);
        self.problem = None;
        if looks.iter().any(|l| l == "replace") && self.ask.is_none() && !self.asking.is_open() {
            let entry = entry(2, "Sunday morning, the long mix of slow songs for a rainy day", Kind::Playlist);
            self.ask = Some((Box::new(entry), Replacing { room: "Demo room".into(), tracks: 12 }));
        }
    }

    pub fn start(ctx: &egui::Context, sp: Arc<dyn Device>) -> Favourites {
        let (list_tx, list_rx) = channel();
        let (job_tx, job_rx) = channel::<Job>();
        let (said_tx, said_rx) = channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let read = |sp: &Arc<dyn Device>| list_tx.send(favourites::favourites(&**sp).map_err(|e| e.to_string())).is_ok();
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
                    Job::Play(entry, agreed) => {
                        let entry = *entry;
                        let name = clean_text(&entry.title);
                        let said = match direct(&sp).and_then(|(lead, who)| Ok((favourites::start(&*lead, &entry, agreed)?, who))) {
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
        Favourites { list: None, problem: None, list_rx, job_tx, said_rx, ask: None, asking: Default::default(), all: false, ended: false }
    }

    /// Take what the worker found. Returns what playing said, for the status line.
    pub fn drain(&mut self) -> Vec<Result<String, String>> {
        let (lists, gone) = super::take_all(&self.list_rx);
        for r in lists {
            match r {
                Ok(l) => {
                    self.list = Some(l);
                    self.problem = None;
                }
                // what is shown stays as it was
                Err(e) => self.problem = Some(e),
            }
        }
        let mut notes = Vec::new();
        if gone && !std::mem::replace(&mut self.ended, true) {
            notes.push(Err(super::worker_gone()));
        }
        let said: Vec<Said> = self.said_rx.try_iter().collect();
        for s in said {
            match s {
                Said::Note(n) => notes.push(n),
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
            if w::button(ui, &msg!("window-try-again")).clicked() {
                let _ = self.job_tx.send(Job::Reload);
            }
        }
        let Some(list) = &self.list else {
            if self.problem.is_none() {
                ui.label(mono(msg!("window-favourites-reading")));
            }
            return;
        };
        if list.is_empty() {
            ui.label(prose(msg!("window-phone-favourites-none")));
            ui.add_space(8.0);
        }
        let mut play = None;
        for e in list {
            let title = clean_text(&e.title);
            let about = msg!("window-phone-favourite-play-about", title = title.as_str());
            if w::name_detail_action(ui, &title, e.kind.label(), &msg!("window-play"), &about).on_hover_text(msg!("window-play-tip", title = title.as_str())).clicked() {
                play = Some(e.clone());
            }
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
        if w::button(ui, &msg!("window-phone-favourites-reload")).on_hover_text(msg!("window-favourites-reload-tip")).clicked() {
            let _ = self.job_tx.send(Job::Reload);
        }
        self.answer(agreed, play);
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

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        section(ui, &msg!("window-section-favourites"), Some(mono(msg!("window-favourites-source"))));
        if let Some(p) = &self.problem {
            ui.label(prose_sized(msg!("window-favourites-cant-read"), 12.0).color(PAPER)).on_hover_text(p);
            if toggle(ui, &msg!("window-try-again"), false).clicked() {
                let _ = self.job_tx.send(Job::Reload);
            }
        }
        let Some(list) = &self.list else {
            if self.problem.is_none() {
                ui.label(mono(msg!("window-favourites-reading")));
            }
            return;
        };
        if list.is_empty() {
            ui.label(mono(msg!("window-favourites-none")));
            ui.label(prose_sized(msg!("window-favourites-none-hint"), 12.0).color(MUTED));
        }
        let shown = if self.all { list.len() } else { SHORT.min(list.len()) };
        let mut play = None;
        for e in &list[..shown] {
            ui.horizontal(|ui| {
                if toggle(ui, &msg!("window-play"), false).on_hover_text(msg!("window-play-tip", title = clean_text(&e.title))).clicked() {
                    play = Some(e.clone());
                }
                ui.add(egui::Label::new(mono(clean_text(&e.title)).color(PAPER)).truncate());
                ui.label(mono_sized(e.kind.label(), 10.0).color(MUTED));
            });
        }
        let mut agreed = None;
        if let Some((e, r)) = &self.ask {
            ui.add_space(4.0);
            ui.label(prose(msg!("window-replace-and-play-question", notice = r.notice(), title = clean_text(&e.title))).color(ACCENT));
            ui.horizontal(|ui| {
                if primary(ui, &msg!("window-replace-and-play"), false).clicked() {
                    agreed = Some(true);
                }
                if toggle(ui, &msg!("window-keep-queue"), false).clicked() {
                    agreed = Some(false);
                }
            });
        }
        ui.horizontal(|ui| {
            let count = list.len() as i64;
            let more = if self.all { msg!("window-show-fewer") } else { msg!("window-show-all", count = count) };
            if list.len() > SHORT && toggle(ui, &more, false).clicked() {
                self.all = !self.all;
            }
            if toggle(ui, &msg!("window-reload"), false).on_hover_text(msg!("window-favourites-reload-tip")).clicked() {
                let _ = self.job_tx.send(Job::Reload);
            }
        });
        self.answer(agreed, play);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::FakeSpeaker;
    use crate::app::favourites::FAVOURITES;
    use crate::app::ports::Speaker;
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
        window.tap(frame.pressable[1].center(), &mut |ui| f.phone_ui(ui, "Den"));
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
}
