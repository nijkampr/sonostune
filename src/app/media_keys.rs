//! The keyboard's media keys for the small remote (#144), off until the person turns them on. This is the logic: which click a key
//! means, what the system's "now playing" place shows, and when that place is taken and given back. The system itself (Now Playing on
//! the Mac, MPRIS on Linux, the media transport controls on Windows) sits behind `Place`; `adapters::now_playing` is the real one.
//!
//! Nothing here grabs keys or changes a speaker by itself. A key is a click on the small remote, decided from a fresh read of the room.

use super::ports::Store;
use super::tray::{Action, Facts, View};
use crate::domain::now::clean_text;
use crate::i18n::msg;
use crate::R;

/// The commands that switch this on and off, for the messages that tell a person what to type.
pub const ON: &str = "sonostune tray keys on";
pub const OFF: &str = "sonostune tray keys off";
pub const STATUS: &str = "sonostune tray keys";

/// A key as the system reports it. Volume, seeking and the rest are not here: they are not ours, and are ignored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    /// Stop is a pause: the speaker keeps its place in what plays.
    Stop,
}

/// The click a key means for what plays now, or None when it means nothing here. A source with no pause button (the TV, a line-in)
/// gets no play or pause, and next and previous only come through where the source has them.
pub fn decide(press: Press, f: &Facts) -> Option<Action> {
    match press {
        Press::Play => f.can_pause.then_some(Action::Play),
        Press::Pause | Press::Stop => f.can_pause.then_some(Action::Pause),
        Press::Toggle => f.can_pause.then_some(if f.is_playing { Action::Pause } else { Action::Play }),
        Press::Next => f.can_next.then_some(Action::Next),
        Press::Previous => f.can_previous.then_some(Action::Previous),
    }
}

/// What the system shows as the state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    Playing,
    Paused,
    Stopped,
}

/// What the system's "now playing" place shows. Texts only: no picture, because nothing here holds a safe local copy of the cover and
/// the system must never be handed a speaker's address to fetch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Display {
    pub title: String,
    pub artist: String,
    /// The album and the room it plays in, as one line (the system has no line for the room).
    pub album: String,
    pub shown: Shown,
}

/// What to show for what the icon knows. A room that does not answer shows as stopped, with what the menu says about it.
pub fn display(view: &View) -> Display {
    use super::tray::Playing;
    let stopped = |title: String| Display { title, artist: String::new(), album: String::new(), shown: Shown::Stopped };
    let f = match view {
        View::Ready(f) => f,
        View::Looking => return stopped(msg!("tray-looking")),
        View::Pick(_) => return stopped(msg!("tray-pick")),
        View::Out { room: Some(r), .. } => return stopped(msg!("tray-silent", room = clean_text(&r.room))),
        View::Out { room: None, .. } => return stopped(msg!("tray-no-room")),
    };
    let room = clean_text(&f.room.room);
    let line = if f.album.is_empty() { msg!("media-keys-room", room = room) } else { msg!("media-keys-album-room", album = clean_text(&f.album), room = room) };
    let (title, artist, shown) = match &f.playing {
        Playing::Nothing => return stopped(msg!("tray-nothing")),
        Playing::Tv => (msg!("tray-tv"), String::new(), if f.is_playing { Shown::Playing } else { Shown::Paused }),
        Playing::Source(s) => (msg!("tray-source", source = s.word()), String::new(), if f.is_playing { Shown::Playing } else { Shown::Paused }),
        Playing::Track { title, artist, paused } => (title.clone(), artist.clone(), if *paused { Shown::Paused } else { Shown::Playing }),
    };
    Display { title, artist, album: line, shown }
}

/// Why showing failed. Decided by type, never by the words of the system: only `Gone` means the place is lost.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShowFailed {
    /// The place is not there any more (on Linux: the thread that serves it ended, because there is no session bus or the name is
    /// taken). The text says so for a person.
    Gone(String),
    /// A failure of one write that may pass (a Mac or Windows error for one title). The keys stay on.
    Passing,
}

/// The system's "now playing" place. One program holds it at a time; whoever holds it gets the keys.
pub trait Place {
    /// Take the place: from now on a key calls `on_press` (from any thread). `window` is the handle of the icon's own window, which
    /// Windows needs and the others ignore. An error says why the system refused.
    fn take(&mut self, on_press: Box<dyn Fn(Press) + Send>, window: Option<isize>) -> Result<(), String>;
    /// Show this. Only called while the place is taken.
    fn show(&mut self, d: &Display) -> Result<(), ShowFailed>;
    /// Give the place back at once, so the keys go to the program that had them.
    fn give_back(&mut self);
}

/// Where the keys stand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Off,
    On,
    /// Switched on, but the system refused: the reason. The icon works as before.
    Refused(String),
}

/// The keys of one icon: whether the place is taken, and what it shows. It only gives the place back or takes it when asked to.
pub struct Keys {
    place: Box<dyn Place>,
    press: std::sync::Arc<dyn Fn(Press) + Send + Sync>,
    status: Status,
    /// The latest thing to show, kept so that switching on shows it at once.
    latest: Option<Display>,
    /// What the place shows now.
    shown: Option<Display>,
}

impl Keys {
    pub fn new(place: Box<dyn Place>, press: std::sync::Arc<dyn Fn(Press) + Send + Sync>) -> Keys {
        Keys { place, press, status: Status::Off, latest: None, shown: None }
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    /// Switch on or off. Asking for what is already so changes nothing (a refused attempt is not tried again until it was switched off
    /// and on). Switching off gives the place back at once.
    pub fn set(&mut self, want: bool, window: Option<isize>) -> &Status {
        match (want, &self.status) {
            (true, Status::Off) => {
                let press = self.press.clone();
                self.status = match self.place.take(Box::new(move |p| press(p)), window) {
                    Ok(()) => Status::On,
                    Err(why) => Status::Refused(why),
                };
                self.show_latest();
            }
            (false, Status::On) => {
                self.place.give_back();
                self.shown = None;
                self.status = Status::Off;
            }
            (false, Status::Refused(_)) => self.status = Status::Off,
            _ => {}
        }
        &self.status
    }

    /// What plays now. Shown when the place is ours and it is not what it shows already.
    pub fn show(&mut self, d: Display) {
        self.latest = Some(d);
        self.show_latest();
    }

    fn show_latest(&mut self) {
        if self.status != Status::On || self.latest == self.shown {
            return;
        }
        if let Some(d) = &self.latest {
            match self.place.show(d) {
                Ok(()) => self.shown = self.latest.clone(),
                // the place is lost: the menu says so, as it does for a refusal, and the place is let go
                Err(ShowFailed::Gone(why)) => {
                    self.place.give_back();
                    self.shown = None;
                    self.status = Status::Refused(why);
                }
                // one write that failed: the keys still work, and the next change tries again
                Err(ShowFailed::Passing) => {}
            }
        }
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        if self.status == Status::On {
            self.place.give_back();
        }
    }
}

/// `tray keys on`: keep it, and say what it does and what it costs. Whether an icon runs is for the caller to say.
pub fn keys_on(store: &dyn Store) -> R<String> {
    if store.load_media_keys() {
        return Ok(msg!("media-keys-on-already"));
    }
    store.save_media_keys(true)?;
    Ok(msg!("media-keys-on-done", command = OFF))
}

/// `tray keys on` on the command line: what `keys_on` says, and on its own line that the keys do nothing yet when no icon runs.
pub fn keys_on_told(store: &dyn Store, icon_runs: bool) -> R<String> {
    let said = keys_on(store)?;
    Ok(if icon_runs { said } else { format!("{said}\n{}", msg!("media-keys-icon-off", command = super::tray::RUN)) })
}

/// The switch in the window: what `keys_on_told` says, with the window's buttons in place of commands.
pub fn keys_on_window(store: &dyn Store, icon_runs: bool) -> R<String> {
    if store.load_media_keys() {
        return Ok(msg!("media-keys-on-already"));
    }
    store.save_media_keys(true)?;
    let said = msg!("media-keys-on-done-window", switch = msg!("window-more-keys"));
    Ok(if icon_runs { said } else { format!("{said} {}", msg!("media-keys-icon-off-window", button = msg!("window-more-remote-start"))) })
}

/// The switch in the window, off.
pub fn keys_off_window(store: &dyn Store) -> R<String> {
    if !store.load_media_keys() {
        return Ok(msg!("media-keys-off-none"));
    }
    store.save_media_keys(false)?;
    Ok(msg!("media-keys-off-done-window", switch = msg!("window-more-keys")))
}

/// `tray keys off`.
pub fn keys_off(store: &dyn Store) -> R<String> {
    if !store.load_media_keys() {
        return Ok(msg!("media-keys-off-none"));
    }
    store.save_media_keys(false)?;
    Ok(msg!("media-keys-off-done", command = ON))
}

/// `tray keys`: how it is set, and (when it is on) whether an icon runs to use it.
pub fn keys_status(store: &dyn Store, icon_runs: bool) -> String {
    if !store.load_media_keys() {
        return msg!("media-keys-status-off", command = ON);
    }
    let on = msg!("media-keys-status-on", command = OFF);
    if icon_runs {
        on
    } else {
        format!("{on}\n{}", msg!("media-keys-icon-off", command = super::tray::RUN))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::MemStore;
    use crate::app::tray::{Facts, Playing};
    use crate::domain::Player;
    use std::sync::{Arc, Mutex};

    fn room() -> Player {
        Player { address: "192.0.2.49".into(), uuid: "RINCON_A".into(), room: "Living room".into() }
    }

    fn facts() -> Facts {
        Facts {
            room: room(),
            playing: Playing::Track { title: "Song".into(), artist: "Band".into(), paused: false },
            can_pause: true,
            can_next: true,
            can_previous: true,
            album: "Record".into(),
            is_playing: true,
            volume: Some(30),
            volume_fixed: false,
            key_limit: None,
            profiles: vec![],
            rooms: vec![room()],
        }
    }

    #[test]
    fn each_key_means_one_click_and_stop_is_a_pause() {
        let f = facts();
        assert_eq!(decide(Press::Play, &f), Some(Action::Play));
        assert_eq!(decide(Press::Pause, &f), Some(Action::Pause));
        assert_eq!(decide(Press::Stop, &f), Some(Action::Pause));
        assert_eq!(decide(Press::Next, &f), Some(Action::Next));
        assert_eq!(decide(Press::Previous, &f), Some(Action::Previous));
    }

    #[test]
    fn the_toggle_key_goes_the_other_way_from_what_plays() {
        let mut f = facts();
        assert_eq!(decide(Press::Toggle, &f), Some(Action::Pause));
        f.is_playing = false;
        assert_eq!(decide(Press::Toggle, &f), Some(Action::Play));
    }

    #[test]
    fn a_source_with_no_buttons_gets_no_click_from_any_key() {
        let mut f = facts();
        f.playing = Playing::Tv;
        f.can_pause = false;
        f.can_next = false;
        f.can_previous = false;
        for p in [Press::Play, Press::Pause, Press::Toggle, Press::Next, Press::Previous, Press::Stop] {
            assert_eq!(decide(p, &f), None, "{p:?}");
        }
    }

    #[test]
    fn next_and_previous_follow_what_the_source_can_do_one_by_one() {
        let mut f = facts();
        f.can_previous = false;
        assert_eq!(decide(Press::Next, &f), Some(Action::Next));
        assert_eq!(decide(Press::Previous, &f), None);
        f.can_previous = true;
        f.can_next = false;
        assert_eq!(decide(Press::Next, &f), None);
        assert_eq!(decide(Press::Previous, &f), Some(Action::Previous));
    }

    #[test]
    fn the_display_has_the_title_the_artist_the_album_with_the_room_and_the_state() {
        let d = display(&View::Ready(facts()));
        assert_eq!((d.title.as_str(), d.artist.as_str(), d.shown), ("Song", "Band", Shown::Playing));
        assert_eq!(d.album, msg!("media-keys-album-room", album = "Record", room = "Living room"));
        let mut f = facts();
        f.album = String::new();
        f.playing = Playing::Track { title: "Song".into(), artist: String::new(), paused: true };
        let d = display(&View::Ready(f));
        assert_eq!((d.album, d.shown), (msg!("media-keys-room", room = "Living room"), Shown::Paused));
    }

    #[test]
    fn the_tv_a_source_nothing_and_a_room_that_is_silent_show_their_own_words() {
        let mut f = facts();
        f.playing = Playing::Tv;
        assert_eq!(display(&View::Ready(f.clone())).title, msg!("tray-tv"));
        f.playing = Playing::Nothing;
        let d = display(&View::Ready(f));
        assert_eq!((d.title, d.shown), (msg!("tray-nothing"), Shown::Stopped));
        let d = display(&View::Out { room: Some(room()), rooms: vec![] });
        assert_eq!((d.title, d.shown), (msg!("tray-silent", room = "Living room"), Shown::Stopped));
        assert_eq!(display(&View::Looking).shown, Shown::Stopped);
    }

    #[test]
    fn a_room_name_with_odd_characters_is_cleaned_like_the_menu_does() {
        let mut f = facts();
        f.room.room = "Living\u{7}room".into();
        assert!(!display(&View::Ready(f)).album.contains('\u{7}'));
    }

    #[derive(Default)]
    struct Log {
        calls: Vec<String>,
        handler: Option<Box<dyn Fn(Press) + Send>>,
        show_fails: Option<ShowFailed>,
    }

    struct Fake {
        log: Arc<Mutex<Log>>,
        refuse: Option<String>,
    }

    impl Place for Fake {
        fn take(&mut self, on_press: Box<dyn Fn(Press) + Send>, window: Option<isize>) -> Result<(), String> {
            let mut log = self.log.lock().unwrap();
            log.calls.push(format!("take {window:?}"));
            match &self.refuse {
                Some(why) => Err(why.clone()),
                None => {
                    log.handler = Some(on_press);
                    Ok(())
                }
            }
        }
        fn show(&mut self, d: &Display) -> Result<(), ShowFailed> {
            let mut log = self.log.lock().unwrap();
            log.calls.push(format!("show {}", d.title));
            match log.show_fails.clone() {
                Some(failed) => Err(failed),
                None => Ok(()),
            }
        }
        fn give_back(&mut self) {
            self.log.lock().unwrap().calls.push("give back".into());
        }
    }

    type Got = Arc<Mutex<Vec<Press>>>;

    fn keys(refuse: Option<&str>) -> (Keys, Arc<Mutex<Log>>, Got) {
        let log = Arc::new(Mutex::new(Log::default()));
        let got = Arc::new(Mutex::new(Vec::new()));
        let sink = got.clone();
        let k = Keys::new(Box::new(Fake { log: log.clone(), refuse: refuse.map(String::from) }), Arc::new(move |p| sink.lock().unwrap().push(p)));
        (k, log, got)
    }

    fn song(title: &str) -> Display {
        Display { title: title.into(), artist: String::new(), album: String::new(), shown: Shown::Playing }
    }

    fn calls(log: &Arc<Mutex<Log>>) -> Vec<String> {
        log.lock().unwrap().calls.clone()
    }

    #[test]
    fn nothing_is_taken_until_it_is_switched_on_and_what_plays_is_shown_at_once() {
        let (mut k, log, _) = keys(None);
        k.show(song("One"));
        assert!(calls(&log).is_empty(), "off: the system's place is left alone");
        assert_eq!(*k.set(true, Some(7)), Status::On);
        assert_eq!(calls(&log), ["take Some(7)", "show One"]);
    }

    #[test]
    fn the_place_shows_only_what_changed_and_only_while_it_is_ours() {
        let (mut k, log, _) = keys(None);
        k.set(true, None);
        k.show(song("One"));
        k.show(song("One"));
        k.show(song("Two"));
        assert_eq!(calls(&log), ["take None", "show One", "show Two"]);
        k.set(false, None);
        k.show(song("Three"));
        assert_eq!(calls(&log), ["take None", "show One", "show Two", "give back"], "nothing is shown after the place is given back");
    }

    #[test]
    fn switching_off_gives_the_place_back_and_switching_on_again_shows_the_latest() {
        let (mut k, log, _) = keys(None);
        k.set(true, None);
        k.set(true, None);
        assert_eq!(calls(&log), ["take None"], "on twice takes once");
        k.show(song("One"));
        assert_eq!(*k.set(false, None), Status::Off);
        assert_eq!(*k.set(false, None), Status::Off);
        assert_eq!(calls(&log).iter().filter(|c| *c == "give back").count(), 1, "off twice gives back once");
        k.show(song("Two"));
        k.set(true, None);
        assert_eq!(calls(&log).last().unwrap(), "show Two");
    }

    #[test]
    fn closing_the_icon_gives_the_place_back_and_an_off_one_gives_nothing() {
        let (mut k, log, _) = keys(None);
        k.set(true, None);
        drop(k);
        assert_eq!(calls(&log), ["take None", "give back"]);
        let (k, log, _) = keys(None);
        drop(k);
        assert!(calls(&log).is_empty());
    }

    #[test]
    fn a_refusal_is_kept_with_its_reason_and_is_not_tried_again_until_switched_off_and_on() {
        let (mut k, log, _) = keys(Some("no session bus"));
        assert_eq!(*k.set(true, None), Status::Refused("no session bus".into()));
        assert_eq!(*k.set(true, None), Status::Refused("no session bus".into()));
        k.show(song("One"));
        assert_eq!(calls(&log), ["take None"], "no second try, nothing shown");
        assert_eq!(*k.set(false, None), Status::Off);
        assert_eq!(calls(&log), ["take None"], "nothing was held, so nothing is given back");
        k.set(true, None);
        assert_eq!(calls(&log), ["take None", "take None"]);
    }

    #[test]
    fn a_place_that_is_gone_turns_into_a_refusal_with_its_reason_and_is_let_go() {
        let (mut k, log, _) = keys(None);
        k.set(true, None);
        k.show(song("One"));
        assert_eq!(*k.status(), Status::On);
        log.lock().unwrap().show_fails = Some(ShowFailed::Gone("the place closed".into()));
        k.show(song("Two"));
        assert_eq!(*k.status(), Status::Refused("the place closed".into()));
        assert_eq!(calls(&log), ["take None", "show One", "show Two", "give back"]);
        k.show(song("Three"));
        assert_eq!(calls(&log).len(), 4, "nothing more is written to a place that is gone");
        drop(k);
        assert_eq!(calls(&log).iter().filter(|c| *c == "give back").count(), 1, "and it is not given back twice");
    }

    #[test]
    fn a_place_that_is_gone_is_tried_again_after_switching_off_and_on() {
        let (mut k, log, _) = keys(None);
        k.set(true, None);
        log.lock().unwrap().show_fails = Some(ShowFailed::Gone("x".into()));
        k.show(song("One"));
        log.lock().unwrap().show_fails = None;
        assert_eq!(*k.set(false, None), Status::Off);
        assert_eq!(*k.set(true, None), Status::On);
        assert_eq!(calls(&log).last().unwrap(), "show One");
    }

    #[test]
    fn a_failed_write_that_may_pass_does_not_switch_the_keys_off() {
        let (mut k, log, _) = keys(None);
        k.set(true, None);
        log.lock().unwrap().show_fails = Some(ShowFailed::Passing);
        k.show(song("One"));
        assert_eq!(*k.status(), Status::On);
        log.lock().unwrap().show_fails = None;
        k.show(song("One"));
        assert_eq!(calls(&log), ["take None", "show One", "show One"], "the same title is written again, as it never arrived");
    }

    #[test]
    fn a_key_from_the_system_reaches_the_icon() {
        let (mut k, log, got) = keys(None);
        k.set(true, None);
        let log = log.lock().unwrap();
        (log.handler.as_ref().unwrap())(Press::Toggle);
        (log.handler.as_ref().unwrap())(Press::Next);
        assert_eq!(*got.lock().unwrap(), [Press::Toggle, Press::Next]);
    }

    #[test]
    fn on_and_off_are_kept_and_say_what_was_done_and_what_it_costs() {
        let store = MemStore::default();
        assert!(!store.load_media_keys(), "off until it is turned on");
        let said = keys_on(&store).unwrap();
        assert!(store.load_media_keys());
        assert_eq!(said, msg!("media-keys-on-done", command = OFF));
        assert!(said.contains("Spotify") && said.contains(OFF), "{said}");
        assert_eq!(keys_on(&store).unwrap(), msg!("media-keys-on-already"));
        assert_eq!(keys_off(&store).unwrap(), msg!("media-keys-off-done", command = ON));
        assert!(!store.load_media_keys());
        assert_eq!(keys_off(&store).unwrap(), msg!("media-keys-off-none"));
    }

    #[test]
    fn the_hint_of_keys_on_is_on_its_own_line_and_only_when_no_icon_runs() {
        let store = MemStore::default();
        let hint = msg!("media-keys-icon-off", command = super::super::tray::RUN);
        let said = keys_on_told(&store, false).unwrap();
        let lines: Vec<&str> = said.lines().collect();
        assert_eq!(lines, [msg!("media-keys-on-done", command = OFF).as_str(), hint.as_str()]);
        let said = keys_on_told(&store, false).unwrap();
        assert_eq!(said.lines().collect::<Vec<_>>(), [msg!("media-keys-on-already").as_str(), hint.as_str()], "also when it was on already");
        assert_eq!(keys_on_told(&store, true).unwrap(), msg!("media-keys-on-already"), "no hint while an icon runs");
        keys_off(&store).unwrap();
        assert_eq!(keys_on_told(&store, true).unwrap(), msg!("media-keys-on-done", command = OFF));
    }

    #[test]
    fn the_status_says_when_the_keys_are_on_but_no_icon_runs() {
        let store = MemStore::default();
        assert_eq!(keys_status(&store, true), msg!("media-keys-status-off", command = ON));
        store.save_media_keys(true).unwrap();
        assert_eq!(keys_status(&store, true), msg!("media-keys-status-on", command = OFF));
        let idle = keys_status(&store, false);
        assert!(idle.starts_with(&msg!("media-keys-status-on", command = OFF)) && idle.contains("sonostune tray"), "{idle}");
    }
}
