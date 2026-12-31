//! The small remote in the menu bar (Mac) and the tray (Windows, Linux). This is its logic: what is read from
//! the room, the menu that follows from it as plain data (`Entry`), and what a click does (`perform`).
//! The icon itself is drawn by `ui::tray`, which only shows the menu and hands the clicks back.
//!
//! Nothing here changes a speaker unless `perform` is called for a click. Titles are only held in a `View`,
//! in memory, and never written anywhere.

use std::time::{Duration, Instant};

use super::connect::{self, Connected};
use super::control;
use super::fast_volume;
use super::media_keys;
use super::pause_all::{self, Report};
use super::playback::{self, Open, Ours};
use super::ports::{LockOutcome, Network, Speaker, Store};
use super::rooms;
use super::volume;
use crate::domain::now::clean_text;
use crate::domain::{NowPlaying, Play, Player, Source};
use crate::i18n::msg;
use crate::R;

/// The name of the icon's lock, next to the rooms' locks and the service's. It can't be a room's unit id.
pub const LOCK: &str = "tray";

/// The command that starts the icon.
pub const RUN: &str = "sonostune tray";

/// How many presses of a volume key one click on Louder or Softer is worth (each press is one step of the speaker's 0 to 100).
/// The same steps and the same limit as the phone's volume keys.
pub const PRESSES: i64 = 2;

/// How far apart the levels in the volume list are, and how far from the present level the list goes, each way.
const LEVEL_STEP: i64 = 5;
const LEVEL_REACH: i64 = 20;

/// How long a title may be in the menu before it is cut short.
const MOST_CHARS: usize = 48;

/// What the icon can be asked to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Play,
    Pause,
    /// The next or the previous track. Only the keyboard's media keys ask for these (see `media_keys`), not the menu.
    Next,
    Previous,
    Louder,
    Softer,
    /// Go to this level (0 to 100), picked from the list on the volume line.
    Level(i64),
    /// A profile, by name.
    Profile(String),
    /// Control another room, by unit id.
    Room(String),
    OpenWindow,
    /// Switch the keyboard's media keys on or off: kept in the settings folder, where the running icon reads it.
    Keys(bool),
    /// Pause every room that plays. Needs no controlled room: the rooms are searched for at the click.
    PauseAll,
    /// Start again the rooms that "pause everywhere" paused.
    ResumeAll,
    Quit,
}

impl Action {
    /// A text that says what this does, for the id of a menu line: any menu, however old, still means what it said when it is
    /// clicked. The kind comes first, then (for a profile or a room) its name or id as it is.
    pub fn key(&self) -> String {
        match self {
            Action::Play => "play".into(),
            Action::Pause => "pause".into(),
            Action::Next => "next".into(),
            Action::Previous => "previous".into(),
            Action::Louder => "louder".into(),
            Action::Softer => "softer".into(),
            Action::Level(v) => format!("level:{v}"),
            Action::Profile(name) => format!("profile:{name}"),
            Action::Room(uuid) => format!("room:{uuid}"),
            Action::OpenWindow => "window".into(),
            Action::Keys(on) => format!("keys:{}", if *on { "on" } else { "off" }),
            Action::PauseAll => "pause-all".into(),
            Action::ResumeAll => "resume-all".into(),
            Action::Quit => "quit".into(),
        }
    }

    /// The action a menu line's id says, None for an id that says none (a dimmed line).
    pub fn from_key(key: &str) -> Option<Action> {
        let (kind, rest) = key.split_once(':').map_or((key, None), |(k, r)| (k, Some(r)));
        Some(match (kind, rest) {
            ("play", None) => Action::Play,
            ("pause", None) => Action::Pause,
            ("next", None) => Action::Next,
            ("previous", None) => Action::Previous,
            ("louder", None) => Action::Louder,
            ("softer", None) => Action::Softer,
            ("window", None) => Action::OpenWindow,
            ("quit", None) => Action::Quit,
            ("pause-all", None) => Action::PauseAll,
            ("resume-all", None) => Action::ResumeAll,
            ("keys", Some("on")) => Action::Keys(true),
            ("keys", Some("off")) => Action::Keys(false),
            ("level", Some(v)) => Action::Level(v.parse().ok()?),
            ("profile", Some(name)) => Action::Profile(name.to_string()),
            ("room", Some(uuid)) => Action::Room(uuid.to_string()),
            _ => return None,
        })
    }

    /// Does this go to the controlled speaker? The window and quitting are the icon's own, and the two for every room look for
    /// their rooms themselves.
    pub fn on_speaker(&self) -> bool {
        !matches!(self, Action::OpenWindow | Action::Quit | Action::Room(_) | Action::Keys(_) | Action::PauseAll | Action::ResumeAll)
    }
}

/// What plays, as the menu shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Playing {
    Nothing,
    Tv,
    Track { title: String, artist: String, paused: bool },
    /// A source with no title (radio, a line-in): named by its kind.
    Source(Source),
}

/// Everything the menu shows about a room that answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facts {
    pub room: Player,
    pub playing: Playing,
    /// Does the source have a pause button?
    pub can_pause: bool,
    /// Do the next and previous buttons make sense for what plays?
    pub can_next: bool,
    pub can_previous: bool,
    pub album: String,
    pub is_playing: bool,
    pub volume: Option<i64>,
    pub volume_fixed: bool,
    /// The most the keys' Louder goes up to (None: no limit). The list of levels stops there too.
    pub key_limit: Option<i64>,
    pub profiles: Vec<String>,
    /// Every room we know, this one included.
    pub rooms: Vec<Player>,
}

/// What the icon knows now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum View {
    /// Nothing read yet.
    Looking,
    /// Several rooms and none chosen yet.
    Pick(Vec<Player>),
    /// The room does not answer (`room` is None when no speaker was found at all).
    Out { room: Option<Player>, rooms: Vec<Player> },
    Ready(Facts),
}

/// One line of the menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    /// A line of text. With no action it is shown dimmed and does nothing.
    Item { text: String, action: Option<Action> },
    Sub { text: String, items: Vec<Entry> },
    /// A line with a tick. `action` is what a click asks for: the opposite of what the tick shows now.
    Check { text: String, on: bool, action: Action },
    Rule,
}

fn say(text: String) -> Entry {
    Entry::Item { text, action: None }
}

fn button(text: String, action: Action) -> Entry {
    Entry::Item { text, action: Some(action) }
}

/// The longest line of a note in a menu, in characters. A longer text goes over more lines, cut at spaces.
const LINE: usize = 50;

/// `text` over lines of at most `width` characters, cut at spaces. A word longer than a line stays whole on a line of its own.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    lines
}

/// A title cut to fit a menu, with "..." in place of the rest.
fn short(text: &str) -> String {
    if text.chars().count() <= MOST_CHARS {
        return text.to_string();
    }
    let cut: String = text.chars().take(MOST_CHARS - 3).collect();
    format!("{}...", cut.trim_end())
}

/// The levels the volume list offers, loudest first: the present level and the ones `LEVEL_STEP` apart up to `LEVEL_REACH` away on
/// each side. Never below 0, and never above 100 or the limit of the keys (the present level stays in the list, shown, even when
/// it is above the limit).
fn levels_near(present: i64, limit: Option<i64>) -> Vec<i64> {
    let top = limit.map_or(100, |l| l.min(100));
    (-LEVEL_REACH / LEVEL_STEP..=LEVEL_REACH / LEVEL_STEP)
        .rev()
        .map(|k| present + k * LEVEL_STEP)
        .filter(|&v| v == present || (0..=top).contains(&v))
        .collect()
}

/// What plays, as lines of their own: a title and an artist together can be twice as long as a menu line should be.
fn playing_lines(p: &Playing) -> Vec<String> {
    match p {
        Playing::Nothing => vec![msg!("tray-nothing")],
        Playing::Tv => vec![msg!("tray-tv")],
        Playing::Source(s) => vec![msg!("tray-source", source = s.word())],
        Playing::Track { title, artist, paused } => {
            let mut lines = vec![if *paused { msg!("tray-track-paused", title = short(title)) } else { short(title) }];
            if !artist.is_empty() {
                lines.push(msg!("tray-track-artist", artist = short(artist)));
            }
            lines
        }
    }
}

/// What the top of the menu says besides the room, for a while.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
    /// A click that did not work, with what went wrong.
    Failed(String),
    /// Something to know that is not a failure: the window is open already.
    WindowOpen,
    /// What "pause everywhere" or "resume" said, as the use case's own sentences, one to a line. Some rooms may have been
    /// paused, so it is not put after "That didn't work".
    Report(String),
}

/// The menu for what is known. `note` is what the last click said: it stays on top until the next read.
pub fn menu(view: &View, note: Option<&Note>) -> Vec<Entry> {
    menu_with(view, note, &KeysLine::default(), &EverywhereLines::default())
}

/// What the menu says about the keyboard's media keys.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeysLine {
    /// Are they switched on (in the settings folder)?
    pub on: bool,
    /// Why the system did not give them to us, when it did not.
    pub refused: Option<String>,
}

/// What the menu offers for all rooms at once.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EverywhereLines {
    /// May the icon do it at all? Not in the demo, which has one made-up room.
    pub allowed: bool,
    /// Does the kept list have a room that "pause everywhere" paused and nothing has started again?
    pub resume: bool,
}

/// `menu`, with the line for the media keys and the lines for all rooms.
pub fn menu_with(view: &View, note: Option<&Note>, keys: &KeysLine, every: &EverywhereLines) -> Vec<Entry> {
    let mut m = Vec::new();
    let tail = |m: &mut Vec<Entry>| {
        m.push(Entry::Rule);
        m.push(Entry::Check { text: msg!("tray-keys"), on: keys.on, action: Action::Keys(!keys.on) });
        if let (true, Some(why)) = (keys.on, &keys.refused) {
            m.extend(wrap(&msg!("media-keys-refused", why = clean_text(why)), LINE).into_iter().map(say));
        }
        m.push(button(msg!("tray-open"), Action::OpenWindow));
        m.push(button(msg!("tray-quit"), Action::Quit));
    };
    if let Some(n) = note {
        let lines = match n {
            Note::Failed(why) => wrap(&msg!("tray-failed", why = why.as_str()), LINE),
            Note::WindowOpen => wrap(&msg!("tray-window-open"), LINE),
            // each sentence is cut on its own: `wrap` reads a line break as a space and would run them together
            Note::Report(text) => text.lines().flat_map(|line| wrap(line, LINE)).collect(),
        };
        m.extend(lines.into_iter().map(say));
        m.push(Entry::Rule);
    }
    match view {
        View::Looking => m.push(say(msg!("tray-looking"))),
        View::Pick(list) => {
            m.push(say(msg!("tray-pick")));
            m.extend(list.iter().map(|p| button(clean_text(&p.room), Action::Room(p.uuid.clone()))));
        }
        View::Out { room, rooms: all } => {
            match room {
                Some(r) => {
                    m.push(say(msg!("tray-silent", room = clean_text(&r.room))));
                    m.push(say(msg!("tray-check")));
                    m.push(say(msg!("tray-tries-again")));
                }
                None => {
                    m.push(say(msg!("tray-no-room")));
                    m.push(say(msg!("tray-check")));
                    m.push(say(msg!("tray-looks-again")));
                }
            }
            m.extend(room_choice(all, room.as_ref()));
        }
        View::Ready(f) => {
            m.push(say(clean_text(&f.room.room)));
            m.extend(playing_lines(&f.playing).into_iter().map(say));
            if f.can_pause {
                m.push(Entry::Rule);
                m.push(if f.is_playing { button(msg!("tray-pause"), Action::Pause) } else { button(msg!("tray-play"), Action::Play) });
            }
            m.push(Entry::Rule);
            // the volume line opens a list of levels near this one: one click, and the menu does not have to be opened nine times
            match (f.volume, f.volume_fixed) {
                (Some(v), false) => {
                    let items = levels_near(v, f.key_limit)
                        .into_iter()
                        .map(|l| if l == v { say(msg!("tray-level-current", level = l)) } else { button(l.to_string(), Action::Level(l)) })
                        .collect();
                    m.push(Entry::Sub { text: msg!("tray-volume", volume = v), items });
                }
                (Some(v), true) => m.push(say(msg!("tray-volume", volume = v))),
                (None, _) => {}
            }
            if f.volume_fixed {
                m.push(say(msg!("tray-volume-fixed")));
                m.push(say(msg!("tray-volume-fixed-why")));
            } else {
                m.push(button(msg!("tray-louder"), Action::Louder));
                m.push(button(msg!("tray-softer"), Action::Softer));
            }
            if !f.profiles.is_empty() {
                m.push(Entry::Rule);
                let items = f.profiles.iter().map(|n| button(n.clone(), Action::Profile(n.clone()))).collect();
                m.push(Entry::Sub { text: msg!("tray-profiles"), items });
            }
            m.extend(room_choice(&f.rooms, Some(&f.room)));
        }
    }
    // all rooms at once: they need no controlled room, so they stay when it does not answer or none is picked yet
    let known = match view {
        View::Looking => 0,
        View::Pick(list) => list.len(),
        View::Out { rooms, .. } => rooms.len(),
        View::Ready(f) => f.rooms.len(),
    };
    let mut together = Vec::new();
    if every.allowed && known > 1 {
        together.push(button(msg!("tray-pause-everywhere"), Action::PauseAll));
    }
    if every.allowed && every.resume && !matches!(view, View::Looking) {
        together.push(button(msg!("tray-resume-everywhere"), Action::ResumeAll));
    }
    if !together.is_empty() {
        m.push(Entry::Rule);
        m.extend(together);
    }
    tail(&mut m);
    m
}

/// The choice of room: only when there is more than one, and the one in use is shown but can't be picked.
fn room_choice(all: &[Player], current: Option<&Player>) -> Option<Entry> {
    if all.len() < 2 {
        return None;
    }
    let items = all
        .iter()
        .map(|p| match current {
            Some(c) if c.uuid == p.uuid => say(msg!("tray-room-current", room = clean_text(&p.room))),
            _ => button(clean_text(&p.room), Action::Room(p.uuid.clone())),
        })
        .collect();
    Some(Entry::Sub { text: msg!("tray-rooms"), items })
}

/// What the icon needs besides the speaker to follow a room that plays together with another.
pub struct Around<'a> {
    pub ours: Ours<'a>,
    pub rooms: &'a dyn Fn() -> Vec<Player>,
    pub open: Open<'a>,
    /// The time now, in seconds since 1970 (what the list of paused rooms is kept by).
    pub now: &'a dyn Fn() -> u64,
}

fn playing_of(n: &NowPlaying) -> Playing {
    if n.state == Play::Stopped && !matches!(n.source, Source::Tv) {
        return Playing::Nothing;
    }
    if !n.title.is_empty() {
        return Playing::Track { title: n.title.clone(), artist: n.artist.clone(), paused: n.state == Play::Paused };
    }
    match &n.source {
        Source::Nothing => Playing::Nothing,
        Source::Tv => Playing::Tv,
        other => Playing::Source(other.clone()),
    }
}

/// Read the room. A room that does not answer is a view of its own, never an error: the icon says so and reads again later.
pub fn look(sp: &dyn Speaker, store: &dyn Store, around: &Around) -> View {
    let all = || rooms::ordered(store, store.remembered_house());
    let Ok(n) = playback::now_following(sp, around.ours, around.rooms, around.open) else {
        return View::Out { room: Some(sp.player().clone()), rooms: all() };
    };
    let state = sp.read().ok();
    let levels = volume::levels(sp);
    let volume = levels.as_ref().map(|l| l.group).or(state.as_ref().map(|s| s.volume));
    let volume_fixed = match (&levels, &state) {
        (Some(l), _) => !l.group_can_change(),
        (None, Some(s)) => s.caps.fixed_volume,
        (None, None) => false,
    };
    View::Ready(Facts {
        room: sp.player().clone(),
        playing: playing_of(&n),
        can_pause: n.controls.pause,
        can_next: n.controls.next,
        can_previous: n.controls.previous,
        album: n.album.clone(),
        is_playing: matches!(n.state, Play::Playing | Play::Busy),
        volume,
        volume_fixed,
        key_limit: store.load_key_limit(),
        profiles: control::profiles(store).into_iter().map(|(name, _)| name).collect(),
        rooms: all(),
    })
}

/// What the icon starts with.
pub enum Found {
    Room(Player),
    Pick(Vec<Player>),
    /// No speaker answered: the icon says so and looks again.
    Nobody,
}

/// The room to control: the one the program remembers, else the only one, else a list to pick from.
pub fn find(net: &dyn Network, store: &dyn Store) -> Found {
    match connect::connect(net, store, None) {
        Ok(Connected::Ready(p)) => Found::Room(p),
        Ok(Connected::Pick(list)) => Found::Pick(list),
        Err(_) => Found::Nobody,
    }
}

/// Control another room from now on; it is remembered like a pick in the window.
pub fn choose(store: &dyn Store, uuid: &str) -> R<Player> {
    let known = rooms::ordered(store, store.remembered_house());
    match known.into_iter().find(|p| p.uuid == uuid) {
        Some(p) => Ok(connect::pick(store, p)),
        None => Err(msg!("tray-room-gone").into()),
    }
}

/// Carry out a click that goes to the speaker, and say what happened. Playing and pausing press nothing when the room already is
/// in that state; a room that plays together with another is pressed on its leader.
pub fn perform(sp: &dyn Speaker, store: &dyn Store, around: &Around, action: &Action) -> R<String> {
    match action {
        Action::Play | Action::Pause => {
            let play = *action == Action::Play;
            Ok(playback::act_to_state(sp, around.ours, around.rooms, around.open, play)?.unwrap_or_default())
        }
        Action::Louder => fast_volume::keys(sp, store, PRESSES, store.load_key_limit()),
        Action::Softer => fast_volume::keys(sp, store, -PRESSES, store.load_key_limit()),
        // the limit is read now, at the click: a menu that was open when the limit changed never goes above the new one
        Action::Level(to) => fast_volume::level(sp, store, *to, store.load_key_limit()),
        Action::Profile(name) => control::apply_profile(sp, store, name),
        Action::Next => playback::act_following(sp, around.ours, around.rooms, around.open, playback::Action::Next),
        Action::Previous => playback::act_following(sp, around.ours, around.rooms, around.open, playback::Action::Previous),
        // not the speaker's: the icon's own, or for every room (`Worker::everywhere`)
        Action::Room(_) | Action::OpenWindow | Action::Keys(_) | Action::PauseAll | Action::ResumeAll | Action::Quit => Ok(String::new()),
    }
}

/// How often the room is read while nothing tells us it changed (a notice from the speaker wakes it at once).
pub const EVERY: Duration = Duration::from_secs(4);
/// How often a room that does not answer is tried again.
pub const EVERY_WHEN_OUT: Duration = Duration::from_secs(10);

/// How long to wait before the next read. A room that does not answer is tried less often; one that does is read every `EVERY`,
/// or sooner when `paced` (the notices' own pace, asked only then) says so.
pub fn next_read(answering: bool, paced: impl FnOnce() -> Duration) -> Duration {
    if answering {
        paced()
    } else {
        EVERY_WHEN_OUT
    }
}

/// How long what a click said when it did not work stays at the top of the menu.
const NOTE_FOR: Duration = Duration::from_secs(20);

/// How long a room that does not answer is read again at its own address before the rooms are looked for again (the speaker may have a new address).
const FIND_AGAIN: Duration = Duration::from_secs(30);

/// The icon's own state between reads: which speaker it controls, and what the last failed click said. One thread owns it, so
/// it never runs on the icon's event loop.
pub struct Worker<'a> {
    net: &'a dyn Network,
    store: &'a dyn Store,
    around: Around<'a>,
    open: &'a dyn Fn(Player) -> std::sync::Arc<dyn Speaker>,
    sp: Option<std::sync::Arc<dyn Speaker>>,
    /// What the last look for a room said when it found none to control (a list to pick from, or nobody).
    waiting: Option<View>,
    note: Option<(Note, Instant)>,
    answering: bool,
    found_at: Option<Instant>,
    /// Why the system did not give us the media keys, while it did not.
    keys_refused: Option<String>,
    /// What the system's "now playing" place should show, as of the last read.
    shown: Option<media_keys::Display>,
    /// Does the menu offer pause and resume for every room? Not in the demo.
    everywhere: bool,
    /// When "pause everywhere" last paused every room with nothing to add, until a resume.
    all_paused: Option<Instant>,
}

impl<'a> Worker<'a> {
    pub fn new(net: &'a dyn Network, store: &'a dyn Store, around: Around<'a>, open: &'a dyn Fn(Player) -> std::sync::Arc<dyn Speaker>) -> Worker<'a> {
        Worker { net, store, around, open, sp: None, waiting: None, note: None, answering: false, found_at: None, keys_refused: None, shown: None, everywhere: true, all_paused: None }
    }

    /// No pause or resume for every room: the demo has one made-up room and must never look for others.
    pub fn without_everywhere(mut self) -> Worker<'a> {
        self.everywhere = false;
        self
    }

    /// The room being controlled now, None while there is none (looking, or a list to pick from).
    pub fn room(&self) -> Option<Player> {
        self.sp.as_ref().map(|s| s.player().clone())
    }

    fn known(&self) -> Vec<Player> {
        rooms::ordered(self.store, self.store.remembered_house())
    }

    /// Look for the room to control, at most once in `FIND_AGAIN`; in between it says what the last look said.
    /// None when there is a room to read.
    fn find_room(&mut self, now: Instant) -> Option<View> {
        if self.found_at.is_some_and(|at| now.saturating_duration_since(at) < FIND_AGAIN) {
            return self.waiting.clone();
        }
        self.found_at = Some(now);
        self.waiting = match find(self.net, self.store) {
            Found::Room(p) => {
                if self.room().is_none_or(|r| r != p) {
                    self.sp = Some((self.open)(p));
                }
                None
            }
            Found::Pick(list) => {
                self.sp = None;
                Some(View::Pick(list))
            }
            Found::Nobody => Some(View::Out { room: self.room(), rooms: self.known() }),
        };
        self.waiting.clone()
    }

    /// Read the room and make the menu for it. A room that does not answer gives the menu that says so; the next call tries it again.
    pub fn refresh(&mut self, now: Instant) -> Vec<Entry> {
        let view = self.view(now);
        self.answering = matches!(view, View::Ready(_));
        if self.note.as_ref().is_some_and(|(_, at)| now.saturating_duration_since(*at) >= NOTE_FOR) {
            self.note = None;
        }
        self.shown = Some(media_keys::display(&view));
        let keys = KeysLine { on: self.store.load_media_keys(), refused: self.keys_refused.clone() };
        // read at each look, like the window does: a `pause --all` or `resume --all` from the command line shows up too
        let at = (self.around.now)();
        let resume = pause_all::waiting(self.store, at);
        menu_with(&view, self.note.as_ref().map(|(n, _)| n), &keys, &EverywhereLines { allowed: self.everywhere, resume })
    }

    /// What the system's "now playing" place should show, as of the last read. None before the first one.
    pub fn display(&self) -> Option<media_keys::Display> {
        self.shown.clone()
    }

    /// The system said whether it gave us the media keys: the menu says why not.
    pub fn set_keys_refused(&mut self, why: Option<String>) {
        self.keys_refused = why;
    }

    /// A media key was pressed. The room is read again first, so a key never goes by what the menu showed seconds ago. Nothing is
    /// pressed when the room can't be read or the key makes no sense for what plays; a refusal from the speaker is a note in the menu.
    pub fn key(&mut self, press: media_keys::Press, now: Instant) {
        let Some(sp) = self.sp.clone() else { return };
        let View::Ready(facts) = look(&*sp, self.store, &self.around) else { return };
        if let Some(action) = media_keys::decide(press, &facts) {
            self.click(&action, now);
        }
    }

    fn view(&mut self, now: Instant) -> View {
        if self.sp.is_none() {
            if let Some(v) = self.find_room(now) {
                return v;
            }
        }
        let Some(sp) = self.sp.clone() else { return View::Looking };
        let seen = look(&*sp, self.store, &self.around);
        if matches!(seen, View::Ready(_)) {
            return seen;
        }
        // the same address is read each time (it is cheap); the rooms are looked for again only now and then, as the speaker may have a new address
        match self.find_room(now) {
            Some(View::Pick(list)) => View::Pick(list),
            _ => match &self.sp {
                Some(found) if !std::sync::Arc::ptr_eq(found, &sp) => look(&**found, self.store, &self.around),
                _ => seen,
            },
        }
    }

    /// The first menus, before the speaker has been read: "looking" at once, so the icon is there and its menu opens while a
    /// search takes its seconds, then what the read says. `show` gets each in turn.
    pub fn start(&mut self, now: Instant, mut show: impl FnMut(Vec<Entry>)) {
        show(menu(&View::Looking, None));
        show(self.refresh(now));
    }

    /// Show a failure that is not the speaker's (the window did not start) at the top of the menu for a while.
    pub fn say_failed(&mut self, why: &str, now: Instant) {
        self.note = Some((Note::Failed(clean_text(why)), now));
    }

    /// Say that the window is open already (a click on "Open the window" while one is).
    pub fn say_window_open(&mut self, now: Instant) {
        self.note = Some((Note::WindowOpen, now));
    }

    /// Does the last look say the room answered? The icon reads less often when it did not.
    pub fn answering(&self) -> bool {
        self.answering
    }

    /// Carry out a click on the speaker or the choice of a room. What went wrong is kept as a note for the menu.
    /// `now` is when the click came. The work can take long, so a note counts its time from the end of the work.
    pub fn click(&mut self, action: &Action, now: Instant) {
        let began = Instant::now();
        let done = match (action, self.sp.clone()) {
            (Action::Keys(on), _) => self.store.save_media_keys(*on).map(|()| String::new()),
            (Action::Room(uuid), _) => choose(self.store, uuid).map(|p| {
                self.sp = Some((self.open)(p));
                self.waiting = None;
                self.found_at = Some(now);
                String::new()
            }),
            (Action::PauseAll, _) => return self.everywhere_for(pause_all::Which::Pause, now),
            (Action::ResumeAll, _) => return self.everywhere_for(pause_all::Which::Resume, now),
            (a, Some(sp)) if a.on_speaker() => perform(&*sp, self.store, &self.around, a),
            _ => return,
        };
        let now = now + began.elapsed();
        match done {
            Ok(_) => self.note = None,
            Err(e) => self.note = Some((Note::Failed(clean_text(&control::window_text(&*e))), now)),
        }
    }
}

impl Worker<'_> {
    /// The rooms to work on, looked for now and not taken from the cache: the layout the controlled room gives (what the window asks),
    /// else a search, for when that room is off or none is picked. None when no room was found.
    fn rooms_now(&self) -> Option<Vec<Player>> {
        if let Some(sp) = &self.sp {
            if let Ok(list) = self.net.house(&sp.player().address) {
                if !list.is_empty() {
                    return Some(list);
                }
            }
        }
        self.net.find().ok().filter(|list| !list.is_empty())
    }

    /// Pause or resume every room, and say in the menu what the use case said (a note, unless every room was simply done).
    fn everywhere_for(&mut self, which: pause_all::Which, now: Instant) {
        let began = Instant::now();
        if !self.everywhere {
            self.note = Some((Note::Failed(msg!("demo-no-everywhere")), now));
            return;
        }
        let just_paused = self.all_paused.take();
        let Some(found) = self.rooms_now() else {
            let now = now + began.elapsed();
            let why = match which {
                pause_all::Which::Pause => msg!("window-cant-see-rooms-pause"),
                pause_all::Which::Resume => msg!("window-cant-see-rooms-resume"),
            };
            self.note = Some((Note::Failed(why), now));
            return;
        };
        let speakers: Vec<Box<dyn Speaker>> = found.into_iter().map(|p| (self.around.open)(p)).collect();
        let rooms: Vec<&dyn Speaker> = speakers.iter().map(|s| &**s).collect();
        let report = pause_all::run(self.store, &rooms, self.around.ours, which, (self.around.now)());
        let now = now + began.elapsed();
        match everywhere_note(&report) {
            Say::Note(text) => self.note = Some((Note::Report(text), now)),
            Say::Clear => {
                self.note = None;
                self.all_paused = (which == pause_all::Which::Pause).then_some(now);
            }
            // a second click on the same line, queued while the first one ran, finds nothing left to do: it must not push away
            // what the first one said, nor say that nothing plays when the first one has just paused it all
            Say::IfQuiet(text) => {
                self.all_paused = just_paused.filter(|at| now.saturating_duration_since(*at) < NOTE_FOR);
                if self.note.is_none() && self.all_paused.is_none() {
                    self.note = Some((Note::Report(text), now));
                }
            }
            Say::Nothing => {}
        }
    }
}

/// What a click on pause or resume for every room leaves in the menu.
#[derive(Debug, PartialEq, Eq)]
enum Say {
    /// These lines, whatever the note was.
    Note(String),
    /// Everything was done and there is nothing to add: the old note goes.
    Clear,
    /// Nothing was done: this is said only when there is no note, so it never pushes away a note that says more.
    IfQuiet(String),
    /// Nothing was done and there is nothing worth saying: the old note stays.
    Nothing,
}

/// The report as a menu says it. Rooms that failed, that were left alone (the TV) or forgotten (somebody started them) are said
/// whatever else was done, in the use case's own sentences. A pause that found nothing playing says so when the menu has nothing
/// else to say; a resume that found nothing says nothing, as its sentence tells a person to type a command and the line goes
/// from the menu by itself.
fn everywhere_note(report: &Report) -> Say {
    let news = !report.left.is_empty() || !report.forgotten.is_empty() || report.any_failed();
    let lines = || report.text().lines().map(clean_text).collect::<Vec<_>>().join("\n");
    if news {
        Say::Note(lines())
    } else if !report.done.is_empty() {
        Say::Clear
    } else if report.resuming {
        Say::Nothing
    } else {
        Say::IfQuiet(lines())
    }
}

/// The lock a window holds while it is open, in the settings folder like the icon's and the service's. It is not a room's id.
pub const WINDOW_LOCK: &str = "window";

/// Is the lock called `name` held, by this or another program? A lock that can't be looked at is not claimed to be held.
fn held(store: &dyn Store, name: &str) -> bool {
    match store.lock_raw(name) {
        Ok(LockOutcome::Got(lock)) => {
            drop(lock);
            false
        }
        Ok(_) => true,
        Err(_) => false,
    }
}

/// The lock the icon takes once it really shows, in the settings folder. The window that started the icon looks at it: a program
/// that runs but shows nothing (no tray on this desktop, no display) never takes it.
pub const SHOWN_LOCK: &str = "tray-shown";

/// Does an icon show on this computer now?
pub fn shown(store: &dyn Store) -> bool {
    held(store, SHOWN_LOCK)
}

/// How long the icon tries for its shown lock when another program has it for a moment. The window that started the icon looks
/// at the lock by taking it and letting go at once, which can fall at the same moment.
const SHOWN_WAIT: Duration = if cfg!(test) { Duration::from_millis(500) } else { Duration::from_secs(1) };

/// Take the lock that says the icon shows, for as long as it is kept. It tries again for a moment when the lock is held (the
/// window's own look at it). None when it can't be taken: the icon shows all the same.
pub fn hold_shown(store: &dyn Store) -> Option<Box<dyn Send>> {
    let until = Instant::now() + SHOWN_WAIT;
    loop {
        match store.lock_raw(SHOWN_LOCK) {
            Ok(LockOutcome::Got(lock)) => return Some(lock),
            Ok(_) if Instant::now() < until => std::thread::sleep(Duration::from_millis(5)),
            _ => return None,
        }
    }
}

/// How long the icon that a sign-in started waits for the desktop's tray to appear, and how often it looks. A desktop starts its
/// tray service some seconds after the sign-in item runs.
pub const SIGN_IN_WAIT: Duration = Duration::from_secs(120);
const SIGN_IN_LOOK: Duration = Duration::from_secs(2);

/// Is there a tray to show the icon in? `there` looks. Started by hand, it looks once and says so: the person is at the computer.
/// Started at sign-in, it looks again every `SIGN_IN_LOOK` for up to `SIGN_IN_WAIT` before it gives up (`sleep` waits).
pub fn tray_ready(at_sign_in: bool, mut there: impl FnMut() -> bool, mut sleep: impl FnMut(Duration)) -> bool {
    if there() {
        return true;
    }
    let mut waited = Duration::ZERO;
    while at_sign_in && waited < SIGN_IN_WAIT {
        sleep(SIGN_IN_LOOK);
        waited += SIGN_IN_LOOK;
        if there() {
            return true;
        }
    }
    false
}

/// Run `f` (the window) while holding the window's lock. The window opens whether or not the lock could be taken.
pub fn while_open<T>(store: &dyn Store, f: impl FnOnce() -> T) -> T {
    let _lock = hold_window(store);
    f()
}

/// The icon is gone: let go of its lock first, so a new icon can start at once, and only then wait for the rest to be given up
/// (the notices from a speaker that does not answer can take up to 10 seconds).
pub fn end(lock: Box<dyn Send>, give_up: impl FnOnce()) {
    drop(lock);
    give_up();
}

/// Is a window open on this computer now? A look at its lock, which goes with the process, so a window that crashed is not
/// counted. A lock that can't be looked at says nothing: no window is claimed, and a new one opens.
pub fn window_open(store: &dyn Store) -> bool {
    held(store, WINDOW_LOCK)
}

/// Take the window's lock for as long as it is kept. None when another window holds it or it can't be taken: the window opens
/// all the same, it only can't be seen from outside.
pub fn hold_window(store: &dyn Store) -> Option<Box<dyn Send>> {
    store.lock_raw(WINDOW_LOCK).ok().and_then(LockOutcome::got)
}

/// How long the icon waits for the lock of another icon that is just starting or looking.
const LOCK_WAIT: Duration = Duration::from_secs(1);

/// Does an icon run on this computer now? A look at its lock.
pub fn running(store: &dyn Store) -> bool {
    held(store, LOCK)
}

/// Take the icon's lock: one icon at a time. It goes when the process ends, however it ends. None when another icon runs.
pub fn take_lock(store: &dyn Store) -> R<Option<Box<dyn Send>>> {
    let until = std::time::Instant::now() + LOCK_WAIT;
    loop {
        match store.lock_raw(LOCK)? {
            LockOutcome::Got(lock) => return Ok(Some(lock)),
            _ if std::time::Instant::now() >= until => return Ok(None),
            _ => std::thread::sleep(Duration::from_millis(20)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeSpeaker, MemStore};
    use crate::domain::{paused, Controls};
    use std::sync::Arc;

    fn room(name: &str, uuid: &str) -> Player {
        Player { address: "192.0.2.49".into(), uuid: uuid.into(), room: name.into() }
    }

    fn texts(m: &[Entry]) -> Vec<String> {
        m.iter()
            .map(|e| match e {
                Entry::Item { text, .. } | Entry::Sub { text, .. } | Entry::Check { text, .. } => text.clone(),
                Entry::Rule => "-".into(),
            })
            .collect()
    }

    fn find_item<'a>(m: &'a [Entry], text: &str) -> Option<&'a Entry> {
        m.iter().find(|e| matches!(e, Entry::Item { text: t, .. } | Entry::Sub { text: t, .. } if t == text))
    }

    fn action_of(m: &[Entry], text: &str) -> Option<Action> {
        match find_item(m, text) {
            Some(Entry::Item { action, .. }) => action.clone(),
            _ => None,
        }
    }

    fn facts() -> Facts {
        Facts {
            room: room("Living room", "RINCON_A"),
            playing: Playing::Track { title: "Song".into(), artist: "Band".into(), paused: false },
            can_pause: true,
            can_next: true,
            can_previous: true,
            album: "Record".into(),
            is_playing: true,
            volume: Some(33),
            volume_fixed: false,
            key_limit: None,
            profiles: vec!["film".into(), "music".into()],
            rooms: vec![room("Living room", "RINCON_A")],
        }
    }

    fn with_around<T>(f: impl FnOnce(&Around) -> T) -> T {
        let ours = |_: &dyn Speaker| None;
        let none = Vec::new;
        let open = |p: Player| -> Box<dyn Speaker> { Box::new(FakeSpeaker::with_player(p)) };
        f(&Around { ours: &ours, rooms: &none, open: &open, now: &|| AT })
    }

    #[test]
    fn a_playing_room_shows_what_plays_and_a_pause_button() {
        let m = menu(&View::Ready(facts()), None);
        assert_eq!(texts(&m)[..3], ["Living room".to_string(), "Song".to_string(), msg!("tray-track-artist", artist = "Band")]);
        assert_eq!(action_of(&m, &msg!("tray-pause")), Some(Action::Pause));
        assert!(find_item(&m, &msg!("tray-play")).is_none());
    }

    #[test]
    fn a_paused_room_offers_play_and_says_it_is_paused() {
        let mut f = facts();
        f.is_playing = false;
        f.playing = Playing::Track { title: "Song".into(), artist: String::new(), paused: true };
        let m = menu(&View::Ready(f), None);
        assert_eq!(action_of(&m, &msg!("tray-play")), Some(Action::Play));
        assert!(texts(&m).contains(&msg!("tray-track-paused", title = "Song")));
        assert!(!texts(&m).iter().any(|t| t.contains("by ")), "no artist, no artist line");
    }

    #[test]
    fn a_source_that_cannot_pause_has_no_play_or_pause() {
        let mut f = facts();
        f.can_pause = false;
        f.playing = Playing::Tv;
        let m = menu(&View::Ready(f), None);
        assert!(find_item(&m, &msg!("tray-pause")).is_none() && find_item(&m, &msg!("tray-play")).is_none());
        assert!(texts(&m).contains(&msg!("tray-tv")));
        // the rest is still there
        assert_eq!(action_of(&m, &msg!("tray-louder")), Some(Action::Louder));
    }

    #[test]
    fn volume_is_shown_with_louder_and_softer() {
        let m = menu(&View::Ready(facts()), None);
        assert!(texts(&m).contains(&msg!("tray-volume", volume = 33)));
        assert_eq!(action_of(&m, &msg!("tray-louder")), Some(Action::Louder));
        assert_eq!(action_of(&m, &msg!("tray-softer")), Some(Action::Softer));
    }

    fn level_items(m: &[Entry]) -> Vec<(String, Option<Action>)> {
        match find_item(m, &msg!("tray-volume", volume = facts().volume.unwrap())) {
            Some(Entry::Sub { items, .. }) => items.iter().map(|e| match e { Entry::Item { text, action } => (text.clone(), action.clone()), other => panic!("{other:?}") }).collect(),
            other => panic!("no volume list: {other:?}"),
        }
    }

    fn picks(m: &[Entry]) -> Vec<i64> {
        level_items(m).into_iter().filter_map(|(_, a)| match a { Some(Action::Level(v)) => Some(v), _ => None }).collect()
    }

    #[test]
    fn the_volume_line_opens_levels_near_the_present_one_loudest_first_and_the_present_one_cannot_be_picked() {
        let m = menu(&View::Ready(facts()), None);
        let items = level_items(&m);
        let shown: Vec<&str> = items.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(shown[..4], ["53", "48", "43", "38"]);
        assert_eq!(shown[4], msg!("tray-level-current", level = 33));
        assert_eq!(shown[5..], ["28", "23", "18", "13"]);
        assert_eq!(items[4].1, None, "the level it is at is shown and does nothing");
        assert_eq!(picks(&m), [53, 48, 43, 38, 28, 23, 18, 13]);
        // Louder and Softer are still there, after the list
        assert_eq!(action_of(&m, &msg!("tray-louder")), Some(Action::Louder));
        assert_eq!(action_of(&m, &msg!("tray-softer")), Some(Action::Softer));
    }

    #[test]
    fn the_levels_never_go_below_0_or_above_100_and_a_level_off_the_grid_still_shows() {
        let list = |v, limit| {
            let mut f = facts();
            f.volume = Some(v);
            f.key_limit = limit;
            let m = menu(&View::Ready(f), None);
            match m.iter().find(|e| matches!(e, Entry::Sub { text, .. } if *text == msg!("tray-volume", volume = v))) {
                Some(Entry::Sub { items, .. }) => items.iter().filter_map(|e| match e { Entry::Item { action: Some(Action::Level(l)), .. } => Some(*l), _ => None }).collect::<Vec<i64>>(),
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(list(3, None), [23, 18, 13, 8], "no level below 0");
        assert_eq!(list(0, None), [20, 15, 10, 5]);
        assert_eq!(list(98, None), [93, 88, 83, 78], "no level above 100");
        assert_eq!(list(100, None), [95, 90, 85, 80]);
        assert!(list(33, None).iter().all(|l| l % 5 == 3), "steps of 5 from where it is");
    }

    #[test]
    fn the_levels_stop_at_the_limit_the_keys_keep_and_a_present_level_above_it_is_only_shown() {
        let with = |limit: Option<i64>, v: i64| {
            let mut f = facts();
            f.volume = Some(v);
            f.key_limit = limit;
            let m = menu(&View::Ready(f), None);
            match m.iter().find(|e| matches!(e, Entry::Sub { text, .. } if *text == msg!("tray-volume", volume = v))) {
                Some(Entry::Sub { items, .. }) => items.clone(),
                other => panic!("{other:?}"),
            }
        };
        let picks_of = |items: &[Entry]| items.iter().filter_map(|e| match e { Entry::Item { action: Some(Action::Level(l)), .. } => Some(*l), _ => None }).collect::<Vec<i64>>();
        assert_eq!(picks_of(&with(Some(40), 33)), [38, 28, 23, 18, 13], "43 and up are above the limit of 40");
        assert_eq!(picks_of(&with(Some(38), 33)), [38, 28, 23, 18, 13], "the limit itself may be picked");
        // someone set it above the limit from another app: the list only brings it down
        let above = with(Some(30), 33);
        assert_eq!(picks_of(&above), [28, 23, 18, 13]);
        assert!(above.iter().any(|e| matches!(e, Entry::Item { action: None, text } if *text == msg!("tray-level-current", level = 33))));
    }

    #[test]
    fn a_fixed_volume_or_an_unread_one_has_no_list() {
        let mut f = facts();
        f.volume_fixed = true;
        let m = menu(&View::Ready(f), None);
        assert!(matches!(find_item(&m, &msg!("tray-volume", volume = 33)), Some(Entry::Item { action: None, .. })), "the text stays, with no levels");
        assert!(!m.iter().any(|e| matches!(e, Entry::Sub { text, .. } if text.starts_with("Volume"))));
        let mut f = facts();
        f.volume = None;
        let m = menu(&View::Ready(f), None);
        assert!(!texts(&m).iter().any(|t| t.starts_with("Volume")));
        assert_eq!(action_of(&m, &msg!("tray-louder")), Some(Action::Louder), "the buttons stay");
    }

    #[test]
    fn a_level_carries_itself_in_its_id() {
        for v in [0, 5, 33, 100] {
            assert_eq!(Action::from_key(&Action::Level(v).key()), Some(Action::Level(v)));
        }
        assert_eq!(Action::from_key("level:x"), None);
        assert_eq!(Action::from_key("level"), None);
        assert!(Action::Level(40).on_speaker());
    }

    #[test]
    fn a_level_goes_through_the_volume_use_case_and_holds_to_the_limit_of_the_click() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let me = sp.player().uuid.clone();
        sp.edit(|s| s.volume = 33);
        with_around(|a| {
            perform(&sp, &store, a, &Action::Level(48)).unwrap();
            assert_eq!(sp.volume_of(&me), 48);
            perform(&sp, &store, a, &Action::Level(13)).unwrap();
            assert_eq!(sp.volume_of(&me), 13);
        });
        // the list was made when there was no limit; the limit is 20 when the click comes
        store.save_key_limit(Some(20)).unwrap();
        with_around(|a| perform(&sp, &store, a, &Action::Level(48)).unwrap());
        assert_eq!(sp.volume_of(&me), 20, "not above the limit that holds now");
        assert!(with_around(|a| perform(&sp, &store, a, &Action::Level(25))).is_err());
        assert_eq!(sp.volume_of(&me), 20);
    }

    #[test]
    fn a_fixed_volume_has_no_buttons_and_says_why() {
        let mut f = facts();
        f.volume_fixed = true;
        let m = menu(&View::Ready(f), None);
        assert!(find_item(&m, &msg!("tray-louder")).is_none() && find_item(&m, &msg!("tray-softer")).is_none());
        assert!(texts(&m).contains(&msg!("tray-volume-fixed")));
    }

    #[test]
    fn profiles_are_a_submenu_that_applies_them_and_is_left_out_when_there_are_none() {
        let m = menu(&View::Ready(facts()), None);
        let Some(Entry::Sub { items, .. }) = find_item(&m, &msg!("tray-profiles")) else { panic!("no profiles part") };
        assert_eq!(items[0], Entry::Item { text: "film".into(), action: Some(Action::Profile("film".into())) });
        let mut f = facts();
        f.profiles.clear();
        assert!(find_item(&menu(&View::Ready(f), None), &msg!("tray-profiles")).is_none());
    }

    #[test]
    fn rooms_to_control_show_only_with_more_than_one_and_the_one_in_use_cannot_be_picked() {
        assert!(find_item(&menu(&View::Ready(facts()), None), &msg!("tray-rooms")).is_none());
        let mut f = facts();
        f.rooms.push(room("Kitchen", "RINCON_B"));
        let m = menu(&View::Ready(f), None);
        let Some(Entry::Sub { items, .. }) = find_item(&m, &msg!("tray-rooms")) else { panic!("no rooms part") };
        assert_eq!(items[0], Entry::Item { text: msg!("tray-room-current", room = "Living room"), action: None });
        assert_eq!(items[1], Entry::Item { text: "Kitchen".into(), action: Some(Action::Room("RINCON_B".into())) });
    }

    #[test]
    fn open_and_quit_are_always_last() {
        for view in [View::Looking, View::Ready(facts()), View::Out { room: None, rooms: vec![] }, View::Pick(vec![room("A", "a"), room("B", "b")])] {
            let m = menu(&view, None);
            assert_eq!(m[m.len() - 2], button(msg!("tray-open"), Action::OpenWindow));
            assert_eq!(m[m.len() - 1], button(msg!("tray-quit"), Action::Quit));
        }
    }

    #[test]
    fn a_room_that_does_not_answer_says_so_and_still_lets_you_pick_another() {
        let out = View::Out { room: Some(room("Living room", "RINCON_A")), rooms: vec![room("Living room", "RINCON_A"), room("Kitchen", "RINCON_B")] };
        let m = menu(&out, None);
        assert!(texts(&m).contains(&msg!("tray-silent", room = "Living room")));
        assert_eq!(m.iter().filter(|e| matches!(e, Entry::Item { text, .. } if text.contains("Living room"))).count(), 1, "the room's name once");
        assert!(find_item(&m, &msg!("tray-pause")).is_none() && find_item(&m, &msg!("tray-louder")).is_none());
        assert!(find_item(&m, &msg!("tray-rooms")).is_some());
        assert!(texts(&menu(&View::Out { room: None, rooms: vec![] }, None)).contains(&msg!("tray-no-room")));
    }

    #[test]
    fn a_note_about_a_failed_click_comes_first_and_goes_with_the_next_read() {
        let m = menu(&View::Ready(facts()), Some(&Note::Failed("it broke".into())));
        assert_eq!(texts(&m)[0], msg!("tray-failed", why = "it broke"));
        assert_ne!(texts(&menu(&View::Ready(facts()), None))[0], texts(&m)[0]);
    }

    #[test]
    fn the_long_messages_are_several_short_lines_each_a_sentence() {
        let out = View::Out { room: Some(room("Living room", "RINCON_A")), rooms: vec![] };
        let m = texts(&menu(&out, None));
        for line in [msg!("tray-silent", room = "Living room"), msg!("tray-check"), msg!("tray-tries-again")] {
            assert!(m.contains(&line), "{line}");
        }
        let nobody = texts(&menu(&View::Out { room: None, rooms: vec![] }, None));
        for line in [msg!("tray-no-room"), msg!("tray-check"), msg!("tray-looks-again")] {
            assert!(nobody.contains(&line), "{line}");
        }
        let mut f = facts();
        f.volume_fixed = true;
        let fixed = texts(&menu(&View::Ready(f), None));
        assert!(fixed.contains(&msg!("tray-volume-fixed")) && fixed.contains(&msg!("tray-volume-fixed-why")));
        for line in m.iter().chain(&nobody).chain(&fixed) {
            assert!(line.chars().count() <= LINE, "too long for a menu: {line}");
        }
    }

    /// Every line of a menu, the lines inside the lists too.
    fn all_lines(m: &[Entry], out: &mut Vec<String>) {
        for e in m {
            match e {
                Entry::Item { text, .. } | Entry::Check { text, .. } => out.push(text.clone()),
                Entry::Sub { text, items } => {
                    out.push(text.clone());
                    all_lines(items, out);
                }
                Entry::Rule => {}
            }
        }
    }

    #[test]
    fn no_line_the_program_writes_is_too_long_for_a_menu_in_any_language() {
        for language in ["en", "nl", "xx"] {
            crate::i18n::tests::in_language(language, || {
                // the made-up language puts four characters in front of every message
                let room_for = if language == "xx" { LINE + 4 } else { LINE };
                let mut f = facts();
                f.rooms.push(room("Kitchen", "RINCON_B"));
                let mut fixed = facts();
                fixed.volume_fixed = true;
                fixed.playing = Playing::Source(Source::Tv);
                let mut paused = facts();
                paused.is_playing = false;
                paused.playing = Playing::Track { title: "Song".into(), artist: String::new(), paused: true };
                let views = [
                    View::Looking,
                    View::Pick(vec![room("Den", "A")]),
                    View::Out { room: None, rooms: vec![room("Den", "A"), room("Kitchen", "B")] },
                    View::Out { room: Some(room("Den", "A")), rooms: vec![room("Den", "A"), room("Kitchen", "B")] },
                    View::Ready(f),
                    View::Ready(fixed),
                    View::Ready(paused),
                ];
                for view in views {
                    let said = Note::Report([msg!("everywhere-paused", rooms = "Den"), msg!("everywhere-tv-left", rooms = "Hall"), msg!("everywhere-changed", rooms = "Kitchen")].join("\n"));
                    for note in [None, Some(Note::WindowOpen), Some(Note::Failed("it broke".into())), Some(said)] {
                        let mut lines = Vec::new();
                        all_lines(&menu_with(&view, note.as_ref(), &KeysLine::default(), &every()), &mut lines);
                        for line in lines {
                            assert!(line.chars().count() <= room_for, "{language}: {} characters, too long for a menu: {line}", line.chars().count());
                        }
                    }
                }
            });
        }
    }

    #[test]
    fn a_failure_text_from_elsewhere_is_cut_over_lines_at_spaces() {
        let why = "the speaker said no because the thing you asked for is not something that this room can do right now";
        let m = texts(&menu(&View::Looking, Some(&Note::Failed(why.into()))));
        let rule = m.iter().position(|t| t == "-").unwrap();
        assert!(rule >= 3, "{m:?}");
        assert!(m[..rule].iter().all(|l| l.chars().count() <= LINE), "{m:?}");
        assert_eq!(m[..rule].join(" "), msg!("tray-failed", why = why));
    }

    #[test]
    fn wrap_keeps_a_word_longer_than_a_line_whole_and_never_makes_an_empty_line() {
        assert_eq!(wrap("aa bb cc", 5), ["aa bb", "cc"]);
        assert_eq!(wrap("abcdefghij kl", 5), ["abcdefghij", "kl"]);
        assert!(wrap("   ", 5).is_empty());
        assert_eq!(wrap("", 5), Vec::<String>::new());
    }

    #[test]
    fn what_a_line_does_is_in_its_id_and_comes_back_for_odd_names_too() {
        let odd = ["film", "Late & quiet", "a:b:c", " spaces  here ", "ünï", "", "room:x", "&&"];
        let mut all = vec![Action::Play, Action::Pause, Action::Louder, Action::Softer, Action::OpenWindow, Action::Quit, Action::PauseAll, Action::ResumeAll];
        all.extend(odd.iter().flat_map(|n| [Action::Profile(n.to_string()), Action::Room(n.to_string())]));
        for a in &all {
            assert_eq!(Action::from_key(&a.key()).as_ref(), Some(a), "{}", a.key());
        }
        let mut keys: Vec<String> = all.iter().map(Action::key).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), all.len(), "two actions with one id");
    }

    #[test]
    fn an_id_that_says_no_action_gives_none() {
        for k in ["", "-3", "unknown", "louder:1", "profile", "room", "play:x", "Quit"] {
            assert_eq!(Action::from_key(k), None, "{k}");
        }
    }

    #[test]
    fn the_window_lock_says_open_closed_and_crashed() {
        let store = MemStore::default();
        assert!(!window_open(&store), "no window: nothing held");
        let held = hold_window(&store).expect("the window takes its lock");
        assert!(window_open(&store), "open: the lock is held");
        assert!(hold_window(&store).is_none(), "a second window gets no lock, and still opens");
        // closed or crashed: the lock goes with the process, which the fake does by dropping it
        drop(held);
        assert!(!window_open(&store));
        assert!(hold_window(&store).is_some());
    }

    #[test]
    fn a_window_held_by_another_program_counts_and_a_lock_that_cannot_be_read_does_not() {
        let store = MemStore::default();
        store.foreign.lock().unwrap().push(WINDOW_LOCK.to_string());
        assert!(window_open(&store));
        assert!(hold_window(&store).is_none());
        let broken = MemStore::default();
        broken.fail_locks.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(!window_open(&broken), "no window is claimed when the lock can't be looked at");
        assert!(hold_window(&broken).is_none());
    }

    #[test]
    fn a_click_on_a_window_that_is_open_says_so_for_a_while() {
        let (sp, store) = worker_parts();
        let net = Flaky(std::sync::Mutex::new(vec![sp.player().clone()]));
        let t0 = Instant::now();
        run(&net, &store, &sp, |w| {
            w.refresh(t0);
            w.say_window_open(t0);
            let m = texts(&w.refresh(t0 + secs(1)));
            assert_eq!(m[0], wrap(&msg!("tray-window-open"), LINE)[0]);
            assert!(!m[0].starts_with(NOTE_START));
            assert!(!texts(&w.refresh(t0 + NOTE_FOR + secs(1))).contains(&m[0]));
        });
    }

    #[test]
    fn the_first_menu_is_looking_and_comes_before_the_read() {
        let (sp, store) = worker_parts();
        let net = Flaky(std::sync::Mutex::new(vec![sp.player().clone()]));
        run(&net, &store, &sp, |w| {
            let mut seen: Vec<Vec<Entry>> = Vec::new();
            w.start(Instant::now(), |m| seen.push(m));
            assert_eq!(seen.len(), 2);
            assert!(texts(&seen[0]).contains(&msg!("tray-looking")));
            assert!(find_item(&seen[0], &msg!("tray-quit")).is_some());
            assert!(find_item(&seen[1], &msg!("tray-louder")).is_some());
        });
    }

    #[test]
    fn a_long_title_is_cut_for_the_menu() {
        let long = "x".repeat(200);
        let mut f = facts();
        f.playing = Playing::Track { title: long, artist: "Band".into(), paused: false };
        let m = texts(&menu(&View::Ready(f), None));
        assert!(m[1].contains("...") && m[1].chars().count() <= MOST_CHARS, "{}", m[1]);
        // a title and an artist both at their longest are two lines, not one of about 100
        let mut f = facts();
        f.playing = Playing::Track { title: "t".repeat(200), artist: "a".repeat(200), paused: true };
        for line in texts(&menu(&View::Ready(f), None)) {
            assert!(line.chars().count() <= MOST_CHARS + 12, "{line}");
        }
        assert_eq!(short("short"), "short");
    }

    #[test]
    fn looking_at_a_playing_room_reads_title_volume_profiles_and_rooms() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.set_now(NowPlaying {
            title: "Song".into(),
            artist: "Band".into(),
            source: Source::Queue,
            state: Play::Playing,
            controls: Source::Queue.controls(),
            ..NowPlaying::default()
        });
        store.remember_house(&[sp.player().clone(), room("Kitchen", "RINCON_B")]);
        let View::Ready(f) = with_around(|a| look(&sp, &store, a)) else { panic!("not ready") };
        assert_eq!(f.playing, Playing::Track { title: "Song".into(), artist: "Band".into(), paused: false });
        assert!(f.can_pause && f.is_playing);
        assert_eq!(f.volume, Some(12));
        assert!(f.profiles.contains(&"film".to_string()));
        assert_eq!(f.rooms.len(), 2);
    }

    #[test]
    fn a_stopped_room_shows_nothing_playing_and_the_tv_shows_the_tv() {
        let sp = FakeSpeaker::new();
        sp.set_now(NowPlaying { title: "Old".into(), source: Source::Queue, state: Play::Stopped, ..NowPlaying::default() });
        let View::Ready(f) = with_around(|a| look(&sp, &MemStore::default(), a)) else { panic!() };
        assert_eq!(f.playing, Playing::Nothing);
        assert!(!f.can_pause);
        sp.set_now(NowPlaying { source: Source::Tv, state: Play::Playing, controls: Controls::default(), ..NowPlaying::default() });
        let View::Ready(f) = with_around(|a| look(&sp, &MemStore::default(), a)) else { panic!() };
        assert_eq!(f.playing, Playing::Tv);
    }

    #[test]
    fn a_speaker_that_goes_quiet_is_out_and_comes_back_by_itself() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.fail_reads(true);
        let gone = with_around(|a| look(&sp, &store, a));
        assert!(matches!(&gone, View::Out { room: Some(r), .. } if r.room == sp.player().room), "{gone:?}");
        assert!(texts(&menu(&gone, None)).contains(&msg!("tray-silent", room = sp.player().room.as_str())));
        sp.fail_reads(false);
        assert!(matches!(with_around(|a| look(&sp, &store, a)), View::Ready(_)));
    }

    #[test]
    fn pause_and_play_press_only_when_the_room_is_not_in_that_state() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.set_now(NowPlaying { title: "Song".into(), source: Source::Queue, state: Play::Playing, controls: Source::Queue.controls(), ..NowPlaying::default() });
        with_around(|a| {
            perform(&sp, &store, a, &Action::Play).unwrap();
            assert!(sp.actions().is_empty(), "already playing");
            perform(&sp, &store, a, &Action::Pause).unwrap();
        });
        assert_eq!(sp.actions(), ["pause"]);
    }

    #[test]
    fn pausing_a_source_that_cannot_pause_is_refused_and_presses_nothing() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.set_now(NowPlaying { source: Source::Tv, state: Play::Playing, ..NowPlaying::default() });
        assert!(with_around(|a| perform(&sp, &store, a, &Action::Pause)).is_err());
        assert!(sp.actions().is_empty());
    }

    #[test]
    fn louder_and_softer_move_the_volume_a_little_and_never_past_the_key_limit() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let me = sp.player().uuid.clone();
        with_around(|a| {
            perform(&sp, &store, a, &Action::Louder).unwrap();
            assert_eq!(sp.volume_of(&me), 12 + PRESSES);
            perform(&sp, &store, a, &Action::Softer).unwrap();
            perform(&sp, &store, a, &Action::Softer).unwrap();
            assert_eq!(sp.volume_of(&me), 12 - PRESSES);
        });
        store.save_key_limit(Some(sp.volume_of(&me))).unwrap();
        let before = sp.volume_of(&me);
        assert!(with_around(|a| perform(&sp, &store, a, &Action::Louder)).is_err());
        assert_eq!(sp.volume_of(&me), before);
    }

    #[test]
    fn a_profile_from_the_tray_never_writes_the_volume() {
        use crate::domain::{Setting, Value};
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        store.save_profile("old", &vec![(Setting::Volume, Value::Level(90)), (Setting::Sub, Value::Level(2))]).unwrap();
        let before = sp.volume_of(&sp.player().uuid);
        with_around(|a| perform(&sp, &store, a, &Action::Profile("old".into()))).unwrap();
        assert_eq!(sp.writes(), [Setting::Sub]);
        assert_eq!(sp.volume_of(&sp.player().uuid), before);
    }

    #[test]
    fn a_profile_is_applied_through_the_profile_use_case_and_a_missing_one_is_said() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let said = with_around(|a| perform(&sp, &store, a, &Action::Profile("late".into()))).unwrap();
        assert_eq!(said, control::apply_profile(&FakeSpeaker::new(), &MemStore::default(), "late").unwrap());
        assert!(with_around(|a| perform(&sp, &store, a, &Action::Profile("nope".into()))).is_err());
    }

    #[test]
    fn nothing_reaches_the_speaker_for_the_icons_own_actions() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        for a in [Action::OpenWindow, Action::Quit, Action::Room("x".into())] {
            assert!(!a.on_speaker());
            with_around(|ar| perform(&sp, &store, ar, &a)).unwrap();
        }
        assert!(sp.reached().is_empty() && sp.actions().is_empty() && sp.volumes_written().is_empty());
    }

    #[test]
    fn choosing_a_room_remembers_it_and_a_room_that_is_gone_is_refused() {
        let store = MemStore::default();
        store.remember_house(&[room("Living room", "RINCON_A"), room("Kitchen", "RINCON_B")]);
        let p = choose(&store, "RINCON_B").unwrap();
        assert_eq!(p.room, "Kitchen");
        assert_eq!(store.remembered().unwrap().uuid, "RINCON_B");
        assert!(choose(&store, "RINCON_Z").is_err());
        assert_eq!(store.remembered().unwrap().uuid, "RINCON_B");
    }

    #[test]
    fn one_icon_at_a_time() {
        let store = MemStore::default();
        assert!(!running(&store));
        let first = take_lock(&store).unwrap();
        assert!(first.is_some());
        assert!(running(&store));
        drop(first);
        assert!(!running(&store));
    }

    /// A network whose speakers can come and go.
    struct Flaky(std::sync::Mutex<Vec<Player>>);

    impl Network for Flaky {
        fn find(&self) -> R<Vec<Player>> {
            Ok(self.0.lock().unwrap().clone())
        }
        fn resolve(&self, address: &str) -> R<Player> {
            self.0.lock().unwrap().iter().find(|p| p.address == address).cloned().ok_or_else(|| "connection refused".into())
        }
        fn house(&self, address: &str) -> R<Vec<Player>> {
            self.resolve(address).map(|_| self.0.lock().unwrap().clone())
        }
    }

    fn worker_parts() -> (Arc<FakeSpeaker>, MemStore) {
        (Arc::new(FakeSpeaker::new()), MemStore::default())
    }

    fn run<T>(net: &dyn Network, store: &MemStore, sp: &Arc<FakeSpeaker>, f: impl FnOnce(&mut Worker) -> T) -> T {
        let (ours, none) = (|_: &dyn Speaker| None, Vec::new);
        let open_other = |p: Player| -> Box<dyn Speaker> { Box::new(FakeSpeaker::with_player(p)) };
        let around = Around { ours: &ours, rooms: &none, open: &open_other, now: &|| AT };
        let mine = sp.clone();
        let open = move |p: Player| -> Arc<dyn Speaker> {
            if p.uuid == mine.player().uuid {
                mine.clone()
            } else {
                Arc::new(FakeSpeaker::with_player(p))
            }
        };
        f(&mut Worker::new(net, store, around, &open))
    }

    const NOTE_START: &str = "That didn't work";

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn with_no_speaker_found_it_says_so_and_looks_again_later_and_finds_it() {
        let (sp, store) = worker_parts();
        let net = Flaky(Default::default());
        let t0 = Instant::now();
        run(&net, &store, &sp, |w| {
            assert!(texts(&w.refresh(t0)).contains(&msg!("tray-no-room")));
            *net.0.lock().unwrap() = vec![sp.player().clone()];
            // not looked for again at once: a search is not made every few seconds
            assert!(texts(&w.refresh(t0 + secs(5))).contains(&msg!("tray-no-room")));
            let m = w.refresh(t0 + FIND_AGAIN + secs(1));
            assert!(find_item(&m, &msg!("tray-louder")).is_some(), "{:?}", texts(&m));
            assert_eq!(w.room().unwrap().uuid, sp.player().uuid);
        });
    }

    #[test]
    fn several_rooms_and_none_chosen_ask_which_and_a_click_picks_one() {
        let (sp, store) = worker_parts();
        let other = room("Kitchen", "RINCON_B");
        let net = Flaky(std::sync::Mutex::new(vec![sp.player().clone(), other.clone()]));
        let t0 = Instant::now();
        run(&net, &store, &sp, |w| {
            let m = w.refresh(t0);
            assert!(texts(&m).contains(&msg!("tray-pick")));
            assert!(w.room().is_none());
            w.click(&Action::Room(sp.player().uuid.clone()), t0);
            assert!(find_item(&w.refresh(t0 + secs(1)), &msg!("tray-louder")).is_some());
        });
        assert_eq!(store.remembered().unwrap().uuid, sp.player().uuid);
    }

    #[test]
    fn a_speaker_that_disappears_is_said_and_the_icon_recovers_by_itself() {
        let (sp, store) = worker_parts();
        let net = Flaky(std::sync::Mutex::new(vec![sp.player().clone()]));
        let t0 = Instant::now();
        run(&net, &store, &sp, |w| {
            assert!(find_item(&w.refresh(t0), &msg!("tray-louder")).is_some());
            sp.fail_reads(true);
            let m = w.refresh(t0 + secs(5));
            assert!(texts(&m).contains(&msg!("tray-silent", room = sp.player().room.as_str())), "{:?}", texts(&m));
            assert!(find_item(&m, &msg!("tray-louder")).is_none());
            sp.fail_reads(false);
            assert!(find_item(&w.refresh(t0 + secs(10)), &msg!("tray-louder")).is_some());
        });
    }

    #[test]
    fn a_click_that_fails_leaves_a_note_that_goes_after_a_while_and_a_good_click_clears_it() {
        let (sp, store) = worker_parts();
        let net = Flaky(std::sync::Mutex::new(vec![sp.player().clone()]));
        let t0 = Instant::now();
        run(&net, &store, &sp, |w| {
            w.refresh(t0);
            w.click(&Action::Profile("nope".into()), t0);
            assert!(texts(&w.refresh(t0 + secs(1)))[0].starts_with(NOTE_START));
            assert!(!texts(&w.refresh(t0 + NOTE_FOR + secs(1)))[0].starts_with(NOTE_START));
            w.click(&Action::Profile("nope".into()), t0);
            w.click(&Action::Softer, t0);
            assert!(!texts(&w.refresh(t0 + secs(1)))[0].starts_with(NOTE_START));
        });
    }

    #[test]
    fn a_damaged_own_sound_is_said_in_the_menu_with_the_windows_button_and_no_command_or_file() {
        let (sp, store) = worker_parts();
        store.damage_own_profile("film");
        let net = Flaky(std::sync::Mutex::new(vec![sp.player().clone()]));
        let t0 = Instant::now();
        run(&net, &store, &sp, |w| {
            w.refresh(t0);
            w.click(&Action::Profile("film".into()), t0);
            let first = texts(&w.refresh(t0 + secs(1))).join(" ");
            assert!(first.contains(&msg!("window-builtin-original-back")), "{first}");
            assert!(!first.contains("sonostune") && !first.contains("own-profiles"), "{first}");
        });
    }

    #[test]
    fn a_room_that_does_not_answer_is_read_less_often_than_one_that_does() {
        let (sp, store) = worker_parts();
        let net = Flaky(std::sync::Mutex::new(vec![sp.player().clone()]));
        let t0 = Instant::now();
        run(&net, &store, &sp, |w| {
            w.refresh(t0);
            assert!(w.answering());
            assert_eq!(next_read(w.answering(), || EVERY), EVERY);
            sp.fail_reads(true);
            w.refresh(t0 + secs(5));
            assert!(!w.answering(), "a room that does not answer is not answering");
            assert_eq!(next_read(w.answering(), || panic!("the notices' pace is for a room that answers")), EVERY_WHEN_OUT);
            sp.fail_reads(false);
            w.refresh(t0 + secs(20));
            assert!(w.answering());
        });
        assert!(EVERY_WHEN_OUT > EVERY);
    }

    #[test]
    fn the_icon_lets_go_of_its_lock_before_it_waits_for_the_rest() {
        let store = MemStore::default();
        let lock = take_lock(&store).unwrap().expect("the first icon");
        assert!(take_lock(&store).unwrap().is_none(), "one icon at a time");
        let mut other_could_start = false;
        end(lock, || other_could_start = take_lock(&store).unwrap().is_some());
        assert!(other_could_start, "a new icon started while the old one gives up its notices is fine");
    }

    #[test]
    fn the_window_lock_is_held_while_the_window_runs_and_gone_after() {
        let store = MemStore::default();
        let seen = while_open(&store, || window_open(&store));
        assert!(seen);
        assert!(!window_open(&store));
        // a lock that is taken or can't be read does not stop the window
        store.foreign.lock().unwrap().push(WINDOW_LOCK.to_string());
        assert_eq!(while_open(&store, || 7), 7);
    }

    #[test]
    fn the_shown_lock_says_the_icon_shows_and_goes_with_it() {
        let store = MemStore::default();
        assert!(!shown(&store));
        let lock = hold_shown(&store).unwrap();
        assert!(shown(&store));
        assert!(!running(&store), "shown is not the icon's start lock");
        drop(lock);
        assert!(!shown(&store));
    }

    #[test]
    fn the_shown_lock_is_tried_again_when_the_windows_own_look_has_it_for_a_moment() {
        let store = Arc::new(MemStore::default());
        // the window's look at the lock: it has it, and lets go a moment later
        store.foreign.lock().unwrap().push(SHOWN_LOCK.to_string());
        let letting_go = {
            let store = store.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(60));
                store.foreign.lock().unwrap().clear();
            })
        };
        let lock = hold_shown(&*store);
        letting_go.join().unwrap();
        assert!(lock.is_some(), "it tried again until the lock was free");
        assert!(shown(&*store));
    }

    #[test]
    fn a_shown_lock_that_stays_taken_or_cannot_be_read_gives_up_without_a_fuss() {
        let store = MemStore::default();
        store.foreign.lock().unwrap().push(SHOWN_LOCK.to_string());
        let t = Instant::now();
        assert!(hold_shown(&store).is_none());
        assert!(t.elapsed() >= Duration::from_millis(400), "it did try for a while: {:?}", t.elapsed());
        let broken = MemStore::default();
        broken.fail_locks.store(true, std::sync::atomic::Ordering::SeqCst);
        let t = Instant::now();
        assert!(hold_shown(&broken).is_none());
        assert!(t.elapsed() < Duration::from_millis(300), "a lock that can't be read is not waited for");
    }

    #[test]
    fn by_hand_the_tray_is_looked_for_once_and_at_sign_in_for_a_while() {
        let (mut looks, mut slept) = (0, Duration::ZERO);
        assert!(!tray_ready(false, || { looks += 1; false }, |d| slept += d));
        assert_eq!((looks, slept), (1, Duration::ZERO), "by hand: one look, no waiting");
        // the desktop's tray comes up after a few seconds
        let (mut looks, mut slept) = (0, Duration::ZERO);
        assert!(tray_ready(true, || { looks += 1; looks > 3 }, |d| slept += d));
        assert_eq!((looks, slept), (4, SIGN_IN_LOOK * 3));
        // there at once: no waiting at all
        assert!(tray_ready(true, || true, |_| panic!("no need to wait")));
        // it never comes: given up after the wait, and not before
        let (mut looks, mut slept) = (0, Duration::ZERO);
        assert!(!tray_ready(true, || { looks += 1; false }, |d| slept += d));
        assert_eq!(slept, SIGN_IN_WAIT);
        assert_eq!(looks, 1 + (SIGN_IN_WAIT.as_secs() / SIGN_IN_LOOK.as_secs()) as usize);
    }

    #[test]
    fn a_click_with_no_room_does_nothing() {
        let (sp, store) = worker_parts();
        let net = Flaky(Default::default());
        run(&net, &store, &sp, |w| {
            w.refresh(Instant::now());
            w.click(&Action::Louder, Instant::now());
        });
        assert!(sp.volumes_written().is_empty() && sp.reached().is_empty());
    }

    fn keyed(sp: &FakeSpeaker, state: Play, source: Source) {
        sp.set_now(NowPlaying { title: "Song".into(), artist: "Band".into(), album: "Record".into(), controls: source.controls(), source, state, ..NowPlaying::default() });
    }

    /// A worker that has read the room once, as the icon has by the time a key is pressed.
    fn keyed_worker<T>(sp: &Arc<FakeSpeaker>, store: &MemStore, f: impl FnOnce(&mut Worker) -> T) -> T {
        let net = Flaky(std::sync::Mutex::new(vec![sp.player().clone()]));
        run(&net, store, sp, |w| {
            w.refresh(Instant::now());
            f(w)
        })
    }

    #[test]
    fn the_toggle_key_pauses_what_plays_and_plays_what_is_paused_by_the_state_read_at_the_key() {
        let (sp, store) = worker_parts();
        keyed(&sp, Play::Playing, Source::Queue);
        keyed_worker(&sp, &store, |w| {
            w.key(media_keys::Press::Toggle, Instant::now());
            assert_eq!(sp.actions(), ["pause"]);
            // paused from the phone since the last read: the key reads again, so it plays and does not pause twice
            keyed(&sp, Play::Paused, Source::Queue);
            w.key(media_keys::Press::Toggle, Instant::now());
            assert_eq!(sp.actions(), ["pause", "play"]);
        });
    }

    #[test]
    fn stop_is_a_pause_and_next_and_previous_press_those_buttons() {
        let (sp, store) = worker_parts();
        keyed(&sp, Play::Playing, Source::Queue);
        keyed_worker(&sp, &store, |w| {
            w.key(media_keys::Press::Stop, Instant::now());
            w.key(media_keys::Press::Next, Instant::now());
            w.key(media_keys::Press::Previous, Instant::now());
        });
        assert_eq!(sp.actions(), ["pause", "next", "previous"]);
    }

    #[test]
    fn on_the_tv_no_key_presses_anything_and_nothing_is_said() {
        let (sp, store) = worker_parts();
        sp.set_now(NowPlaying { source: Source::Tv, state: Play::Playing, controls: Controls::default(), ..NowPlaying::default() });
        keyed_worker(&sp, &store, |w| {
            for k in [media_keys::Press::Toggle, media_keys::Press::Play, media_keys::Press::Pause, media_keys::Press::Next, media_keys::Press::Previous, media_keys::Press::Stop] {
                w.key(k, Instant::now());
            }
            assert!(!texts(&w.refresh(Instant::now())).iter().any(|t| t.starts_with(NOTE_START)), "a key that means nothing is not an error");
        });
        assert!(sp.actions().is_empty());
    }

    #[test]
    fn a_key_with_no_room_or_a_room_that_does_not_answer_does_nothing() {
        let (sp, store) = worker_parts();
        keyed(&sp, Play::Playing, Source::Queue);
        // no room found yet
        run(&Flaky(Default::default()), &store, &sp, |w| w.key(media_keys::Press::Toggle, Instant::now()));
        assert!(sp.actions().is_empty());
        // a room that was found and then went silent
        keyed_worker(&sp, &store, |w| {
            sp.fail_reads(true);
            w.key(media_keys::Press::Toggle, Instant::now());
        });
        assert!(sp.actions().is_empty());
    }

    #[test]
    fn a_key_the_speaker_refuses_is_a_note_in_the_menu_like_a_click() {
        let (sp, store) = worker_parts();
        keyed(&sp, Play::Playing, Source::Queue);
        keyed_worker(&sp, &store, |w| {
            sp.fail_buttons(true);
            w.key(media_keys::Press::Next, Instant::now());
            assert!(texts(&w.refresh(Instant::now())).iter().any(|t| t.starts_with(NOTE_START)));
        });
    }

    #[test]
    fn the_menu_has_the_media_keys_line_with_a_tick_that_follows_the_switch_and_a_click_flips_it() {
        let (sp, store) = worker_parts();
        keyed_worker(&sp, &store, |w| {
            let line = |w: &mut Worker| w.refresh(Instant::now()).into_iter().find_map(|e| match e { Entry::Check { text, on, action } if text == msg!("tray-keys") => Some((on, action)), _ => None }).unwrap();
            assert_eq!(line(w), (false, Action::Keys(true)), "off until it is switched on, and a click asks for on");
            w.click(&Action::Keys(true), Instant::now());
            assert!(store.load_media_keys());
            assert_eq!(line(w), (true, Action::Keys(false)));
            w.click(&Action::Keys(false), Instant::now());
            assert!(!store.load_media_keys());
        });
        assert!(sp.actions().is_empty() && sp.volumes_written().is_empty(), "the switch changes nothing on the speaker");
    }

    #[test]
    fn the_media_keys_line_is_there_while_looking_and_when_the_room_is_silent() {
        for view in [View::Looking, View::Pick(vec![]), View::Out { room: None, rooms: vec![] }] {
            assert!(menu(&view, None).iter().any(|e| matches!(e, Entry::Check { action: Action::Keys(true), .. })), "{view:?}");
        }
    }

    #[test]
    fn a_refusal_is_said_under_the_line_only_while_the_keys_are_on() {
        let view = View::Ready(facts());
        let refused = KeysLine { on: true, refused: Some("no session bus".into()) };
        let said = texts(&menu_with(&view, None, &refused, &EverywhereLines::default())).join(" ");
        assert!(said.contains("no session bus") && said.contains("works as before"), "{said}");
        for line in texts(&menu_with(&view, None, &refused, &EverywhereLines::default())) {
            assert!(line.chars().count() <= LINE, "too long for a menu: {line}");
        }
        let off = KeysLine { on: false, refused: Some("no session bus".into()) };
        assert!(!texts(&menu_with(&view, None, &off, &EverywhereLines::default())).join(" ").contains("no session bus"), "switched off: nothing to say");
        assert!(!texts(&menu_with(&view, None, &KeysLine { on: true, refused: None }, &EverywhereLines::default())).join(" ").contains("can't be used"));
    }

    #[test]
    fn the_worker_keeps_what_the_system_place_should_show_and_the_reason_a_refusal_is_given() {
        let (sp, store) = worker_parts();
        keyed(&sp, Play::Playing, Source::Queue);
        keyed_worker(&sp, &store, |w| {
            let d = w.display().unwrap();
            assert_eq!((d.title.as_str(), d.artist.as_str(), d.shown), ("Song", "Band", media_keys::Shown::Playing));
            store.save_media_keys(true).unwrap();
            w.set_keys_refused(Some("no session bus".into()));
            assert!(texts(&w.refresh(Instant::now())).join(" ").contains("no session bus"));
            w.set_keys_refused(None);
            assert!(!texts(&w.refresh(Instant::now())).join(" ").contains("no session bus"));
        });
    }

    #[test]
    fn the_new_clicks_have_ids_of_their_own_that_read_back() {
        for a in [Action::Next, Action::Previous, Action::Keys(true), Action::Keys(false)] {
            assert_eq!(Action::from_key(&a.key()), Some(a.clone()), "{a:?}");
        }
        assert!(!Action::Keys(true).on_speaker() && Action::Next.on_speaker());
    }

    const AT: u64 = 1_000_000;

    fn song(name: &str, uuid: &str) -> Arc<FakeSpeaker> {
        let sp = Arc::new(FakeSpeaker::with_player(room(name, uuid)));
        keyed(&sp, Play::Playing, Source::Queue);
        sp
    }

    /// A worker over a house of fakes: any room it opens is the fake of that unit id, so a test can see what was pressed.
    fn run_house<T>(net: &dyn Network, store: &MemStore, all: &[Arc<FakeSpeaker>], f: impl FnOnce(&mut Worker) -> T) -> T {
        let (ours, none) = (|_: &dyn Speaker| None, Vec::new);
        let find = |p: &Player| all.iter().find(|s| s.player().uuid == p.uuid).cloned().unwrap_or_else(|| Arc::new(FakeSpeaker::with_player(p.clone())));
        let open_other = |p: Player| -> Box<dyn Speaker> { Box::new(find(&p)) };
        let open = |p: Player| -> Arc<dyn Speaker> { find(&p) };
        let around = Around { ours: &ours, rooms: &none, open: &open_other, now: &|| AT };
        f(&mut Worker::new(net, store, around, &open))
    }

    fn house_of(all: &[Arc<FakeSpeaker>]) -> Flaky {
        Flaky(std::sync::Mutex::new(all.iter().map(|s| s.player().clone()).collect()))
    }

    fn every() -> EverywhereLines {
        EverywhereLines { allowed: true, resume: true }
    }

    fn two_rooms() -> Vec<Player> {
        vec![room("Living room", "RINCON_A"), room("Kitchen", "RINCON_B")]
    }

    #[test]
    fn pause_everywhere_and_resume_have_ids_that_read_back_and_are_not_the_controlled_rooms() {
        assert_eq!(Action::PauseAll.key(), "pause-all");
        assert_eq!(Action::ResumeAll.key(), "resume-all");
        for a in [Action::PauseAll, Action::ResumeAll] {
            assert_eq!(Action::from_key(&a.key()), Some(a.clone()));
            assert!(!a.on_speaker(), "{a:?} looks for its rooms itself");
        }
        for k in ["pause-all:x", "resume-all:1", "pause_all"] {
            assert_eq!(Action::from_key(k), None, "{k}");
        }
    }

    #[test]
    fn pause_everywhere_shows_with_more_than_one_room_known_in_every_view_but_looking() {
        let pause = msg!("tray-pause-everywhere");
        let two = two_rooms();
        let mut f = facts();
        f.rooms = two.clone();
        let mut alone = facts();
        alone.rooms = vec![room("Living room", "RINCON_A")];
        for (name, view, shown) in [
            ("ready, two rooms", View::Ready(f), true),
            ("ready, one room", View::Ready(alone), false),
            ("out, two rooms", View::Out { room: Some(two[0].clone()), rooms: two.clone() }, true),
            ("out, nobody found, none known", View::Out { room: None, rooms: vec![] }, false),
            ("out, one room known", View::Out { room: Some(two[0].clone()), rooms: vec![two[0].clone()] }, false),
            ("pick", View::Pick(two.clone()), true),
            ("looking", View::Looking, false),
        ] {
            let m = menu_with(&view, None, &KeysLine::default(), &every());
            assert_eq!(action_of(&m, &pause) == Some(Action::PauseAll), shown, "{name}: {:?}", texts(&m));
            assert!(find_item(&menu_with(&view, None, &KeysLine::default(), &EverywhereLines { allowed: false, resume: true }), &pause).is_none(), "{name}: not allowed");
        }
    }

    #[test]
    fn resume_shows_only_while_rooms_wait_and_in_every_view_but_looking() {
        let resume = msg!("tray-resume-everywhere");
        let two = two_rooms();
        let views = [
            View::Ready(facts()),
            View::Out { room: None, rooms: vec![] },
            View::Out { room: Some(two[0].clone()), rooms: two.clone() },
            View::Pick(two.clone()),
        ];
        for view in &views {
            let waiting = menu_with(view, None, &KeysLine::default(), &every());
            assert_eq!(action_of(&waiting, &resume), Some(Action::ResumeAll), "{view:?}");
            let none = menu_with(view, None, &KeysLine::default(), &EverywhereLines { allowed: true, resume: false });
            assert!(find_item(&none, &resume).is_none(), "{view:?}: nothing kept, no line");
            let off = menu_with(view, None, &KeysLine::default(), &EverywhereLines { allowed: false, resume: true });
            assert!(find_item(&off, &resume).is_none(), "{view:?}: not allowed");
        }
        assert!(find_item(&menu_with(&View::Looking, None, &KeysLine::default(), &every()), &resume).is_none());
    }

    #[test]
    fn the_lines_for_every_room_sit_between_rules_and_open_and_quit_stay_last() {
        let mut f = facts();
        f.rooms = two_rooms();
        let m = menu_with(&View::Ready(f), None, &KeysLine::default(), &every());
        let t = texts(&m);
        let at = t.iter().position(|l| *l == msg!("tray-pause-everywhere")).unwrap();
        assert_eq!(t[at + 1], msg!("tray-resume-everywhere"));
        assert_eq!((t[at - 1].as_str(), t[at + 2].as_str()), ("-", "-"));
        assert_eq!(m[m.len() - 2], button(msg!("tray-open"), Action::OpenWindow));
        assert_eq!(m[m.len() - 1], button(msg!("tray-quit"), Action::Quit));
    }

    #[test]
    fn a_report_note_is_each_sentence_on_its_own_lines_with_no_that_did_not_work_in_front() {
        let long = format!("Kitchen: {}", "the speaker said no because it is not something this room can do right now ".repeat(2).trim());
        let text = format!("Paused Den.\n{long}\nLeft alone, because a TV can't be paused: Hall.");
        let m = texts(&menu(&View::Looking, Some(&Note::Report(text))));
        let rule = m.iter().position(|t| t == "-").unwrap();
        let said = &m[..rule];
        assert_eq!(said[0], "Paused Den.");
        assert_eq!(said.last().unwrap(), "Left alone, because a TV can't be paused: Hall.");
        assert!(said.len() >= 4, "the long sentence went over lines: {said:?}");
        assert!(said.iter().all(|l| l.chars().count() <= LINE), "{said:?}");
        assert!(!said.join(" ").contains("That didn't work"), "{said:?}");
        assert_eq!(said[1..said.len() - 1].join(" "), long);
    }

    #[test]
    fn without_a_controlled_room_pause_everywhere_pauses_the_rooms_found_now_and_says_nothing() {
        let (a, b) = (song("Living room", "RINCON_A"), song("Kitchen", "RINCON_B"));
        let all = [a.clone(), b.clone()];
        let (store, net) = (MemStore::default(), house_of(&all));
        run_house(&net, &store, &all, |w| {
            let m = w.refresh(Instant::now());
            assert!(texts(&m).contains(&msg!("tray-pick")) && w.room().is_none());
            assert_eq!(action_of(&m, &msg!("tray-pause-everywhere")), Some(Action::PauseAll));
            assert!(find_item(&m, &msg!("tray-resume-everywhere")).is_none(), "nothing paused yet");
            w.click(&Action::PauseAll, Instant::now());
            assert_eq!((a.actions(), b.actions()), (vec!["pause".to_string()], vec!["pause".to_string()]));
            let after = w.refresh(Instant::now());
            assert!(!texts(&after).iter().any(|t| t.starts_with("Paused") || t.starts_with(NOTE_START)), "everything paused: no note, {:?}", texts(&after));
            assert_eq!(action_of(&after, &msg!("tray-resume-everywhere")), Some(Action::ResumeAll), "the kept list has them now");
            // and it starts them again, with no controlled room either
            w.click(&Action::ResumeAll, Instant::now());
            assert_eq!((a.actions(), b.actions()), (vec!["pause".to_string(), "play".to_string()], vec!["pause".to_string(), "play".to_string()]));
            assert!(find_item(&w.refresh(Instant::now()), &msg!("tray-resume-everywhere")).is_none(), "the list is empty again");
        });
    }

    #[test]
    fn the_rooms_are_searched_for_at_the_click_and_not_taken_from_a_list_kept_before() {
        let (a, b) = (song("Living room", "RINCON_A"), song("Kitchen", "RINCON_B"));
        let net = Flaky(std::sync::Mutex::new(vec![a.player().clone()]));
        let store = MemStore::default();
        // the house the icon knew was only the living room (it is what the store remembers)
        store.remember_house(&[a.player().clone()]);
        let all = [a.clone(), b.clone()];
        run_house(&net, &store, &all, |w| {
            w.refresh(Instant::now());
            *net.0.lock().unwrap() = all.iter().map(|s| s.player().clone()).collect();
            w.click(&Action::PauseAll, Instant::now());
        });
        assert_eq!(b.actions(), ["pause"], "a room that came after the last look is paused too");
    }

    #[test]
    fn a_room_that_does_not_answer_and_a_tv_are_said_in_the_menu_while_the_others_are_paused() {
        let (a, b, tv) = (song("Living room", "RINCON_A"), song("Kitchen", "RINCON_B"), Arc::new(FakeSpeaker::with_player(room("Den", "RINCON_C"))));
        tv.set_now(NowPlaying { source: Source::Tv, state: Play::Playing, controls: Controls::default(), ..NowPlaying::default() });
        let all = [a.clone(), b.clone(), tv.clone()];
        let (store, net) = (MemStore::default(), house_of(&all));
        store.remember(a.player());
        store.remember_house(&all.iter().map(|s| s.player().clone()).collect::<Vec<_>>());
        run_house(&net, &store, &all, |w| {
            w.refresh(Instant::now());
            a.fail_reads(true);
            let out = w.refresh(Instant::now());
            assert!(texts(&out).contains(&msg!("tray-silent", room = "Living room")), "{:?}", texts(&out));
            assert_eq!(action_of(&out, &msg!("tray-pause-everywhere")), Some(Action::PauseAll), "the room that does not answer does not take the line away");
            w.click(&Action::PauseAll, Instant::now());
            assert_eq!(b.actions(), ["pause"]);
            assert!(tv.actions().is_empty());
            let said = texts(&w.refresh(Instant::now())).join(" ");
            assert!(said.contains("Paused Kitchen."), "{said}");
            assert!(said.contains(&msg!("everywhere-tv-left", rooms = "Den")), "{said}");
            assert!(said.contains(&msg!("everywhere-cant-reach", room = "Living room")), "a room that is off is named: {said}");
            assert!(!said.contains(NOTE_START), "some rooms were paused, so it did not simply fail: {said}");
        });
    }

    #[test]
    fn when_the_controlled_room_gives_no_layout_the_rooms_are_searched_for() {
        /// A network where asking one room for the house fails (it is off) and a search still finds the others.
        struct OffRoom(Vec<Player>);
        impl Network for OffRoom {
            fn find(&self) -> R<Vec<Player>> {
                Ok(self.0.clone())
            }
            fn resolve(&self, _: &str) -> R<Player> {
                Err("connection refused".into())
            }
            fn house(&self, _: &str) -> R<Vec<Player>> {
                Err("connection refused".into())
            }
        }
        let (a, b) = (song("Living room", "RINCON_A"), song("Kitchen", "RINCON_B"));
        let all = [a.clone(), b.clone()];
        let (store, net) = (MemStore::default(), OffRoom(all.iter().map(|s| s.player().clone()).collect()));
        let t0 = Instant::now();
        store.remember_house(&[a.player().clone(), b.player().clone()]);
        run_house(&net, &store, &all, |w| {
            w.click(&Action::Room("RINCON_A".into()), t0);
            assert!(w.room().is_some(), "a room is controlled, and it is off");
            a.fail_reads(true);
            w.click(&Action::PauseAll, t0);
        });
        assert_eq!(b.actions(), ["pause"]);
    }

    #[test]
    fn a_tv_alone_is_a_note_and_not_a_failure() {
        let tv = Arc::new(FakeSpeaker::with_player(room("Den", "RINCON_A")));
        tv.set_now(NowPlaying { source: Source::Tv, state: Play::Playing, controls: Controls::default(), ..NowPlaying::default() });
        let other = song("Hall", "RINCON_B");
        keyed(&other, Play::Paused, Source::Queue);
        let all = [tv.clone(), other];
        let (store, net) = (MemStore::default(), house_of(&all));
        run_house(&net, &store, &all, |w| {
            w.click(&Action::PauseAll, Instant::now());
            let said = texts(&w.refresh(Instant::now())).join(" ");
            assert!(said.contains(&msg!("everywhere-tv-left", rooms = "Den")) && !said.contains(NOTE_START), "{said}");
        });
    }

    #[test]
    fn no_room_found_is_the_windows_failed_message_for_each() {
        let (a, store) = (song("Living room", "RINCON_A"), MemStore::default());
        let net = Flaky(Default::default());
        run_house(&net, &store, std::slice::from_ref(&a), |w| {
            for (action, said) in [(Action::PauseAll, msg!("window-cant-see-rooms-pause")), (Action::ResumeAll, msg!("window-cant-see-rooms-resume"))] {
                w.click(&action, Instant::now());
                let m = texts(&w.refresh(Instant::now()));
                let rule = m.iter().position(|t| t == "-").unwrap();
                assert_eq!(m[..rule].join(" "), msg!("tray-failed", why = said.as_str()), "{m:?}");
                assert!(m[0].starts_with(NOTE_START), "a failed note: {m:?}");
            }
        });
        assert!(a.actions().is_empty() && a.reached().is_empty());
    }

    #[test]
    fn nothing_playing_says_so_once_and_a_second_click_does_not_push_away_what_the_first_said() {
        let (a, b) = (song("Living room", "RINCON_A"), song("Kitchen", "RINCON_B"));
        keyed(&a, Play::Paused, Source::Queue);
        keyed(&b, Play::Paused, Source::Queue);
        let all = [a.clone(), b.clone()];
        let (store, net) = (MemStore::default(), house_of(&all));
        run_house(&net, &store, &all, |w| {
            w.click(&Action::PauseAll, Instant::now());
            assert_eq!(texts(&w.refresh(Instant::now()))[0], msg!("everywhere-nothing"));
            // a note that says more is not pushed away by a click that found nothing to do
            w.say_failed("it broke", Instant::now());
            w.click(&Action::PauseAll, Instant::now());
            assert!(texts(&w.refresh(Instant::now()))[0].starts_with(NOTE_START));
        });
        // a first click that said more, and a second one queued behind it
        let (c, d) = (song("Den", "RINCON_C"), song("Hall", "RINCON_D"));
        c.fail_reads(true);
        let all = [c.clone(), d.clone()];
        let (store, net) = (MemStore::default(), house_of(&all));
        run_house(&net, &store, &all, |w| {
            w.click(&Action::PauseAll, Instant::now());
            w.click(&Action::PauseAll, Instant::now());
            let said = texts(&w.refresh(Instant::now())).join(" ");
            assert!(said.contains("Couldn't reach Den"), "{said}");
            assert!(!said.contains(&msg!("everywhere-nothing")), "{said}");
        });
        assert_eq!(d.actions(), ["pause"], "the second click pressed nothing again");
    }

    #[test]
    fn a_second_click_after_a_clean_pause_does_not_say_that_nothing_plays() {
        let all = [song("Living room", "RINCON_A"), song("Kitchen", "RINCON_B")];
        let (store, net) = (MemStore::default(), house_of(&all));
        run_house(&net, &store, &all, |w| {
            let nothing = msg!("everywhere-nothing");
            let t = Instant::now();
            for _ in 0..3 {
                w.click(&Action::PauseAll, t);
                assert!(!texts(&w.refresh(t)).contains(&nothing), "the first click has just paused both rooms");
            }
            // long after, it is news again
            let later = t + NOTE_FOR * 2;
            w.click(&Action::PauseAll, later);
            assert!(texts(&w.refresh(later)).contains(&nothing));
        });
        // a resume in between ends it too
        let all = [song("Living room", "RINCON_A"), song("Kitchen", "RINCON_B")];
        let (store, net) = (MemStore::default(), house_of(&all));
        run_house(&net, &store, &all, |w| {
            w.click(&Action::PauseAll, Instant::now());
            w.click(&Action::ResumeAll, Instant::now());
            for sp in &all {
                keyed(sp, Play::Paused, Source::Queue);
            }
            w.click(&Action::PauseAll, Instant::now());
            assert!(texts(&w.refresh(Instant::now())).contains(&msg!("everywhere-nothing")));
        });
    }

    /// How long the slow parts of the next test take.
    const SLOW: Duration = Duration::from_millis(80);

    struct SlowNet(Flaky);
    impl Network for SlowNet {
        fn find(&self) -> R<Vec<Player>> {
            std::thread::sleep(SLOW);
            self.0.find()
        }
        fn resolve(&self, address: &str) -> R<Player> {
            self.0.resolve(address)
        }
    }

    #[test]
    fn a_note_counts_its_time_from_the_end_of_the_work_and_not_from_the_click() {
        let silent = song("Kitchen", "RINCON_B");
        silent.fail_reads(true);
        let all = [song("Living room", "RINCON_A"), silent];
        // no room found, and a report: both after a slow search
        for (found, says) in [(vec![], "every room"), (all.iter().map(|s| s.player().clone()).collect(), "Couldn't reach Kitchen")] {
            let none_found = found.is_empty();
            let (store, net) = (MemStore::default(), SlowNet(Flaky(std::sync::Mutex::new(found))));
            run_house(&net, &store, &all, |w| {
                let clicked = Instant::now();
                w.click(&Action::PauseAll, clicked);
                let (_, at) = w.note.clone().expect(says);
                assert!(at >= clicked + SLOW, "nothing found: {none_found}");
            });
        }
        // any other click that fails
        let sp = song("Living room", "RINCON_A");
        sp.fail_buttons(true);
        let (store, net) = (MemStore::default(), house_of(std::slice::from_ref(&sp)));
        let slow_ours = |_: &dyn Speaker| {
            std::thread::sleep(SLOW);
            None
        };
        let none = Vec::new;
        let open_other = |p: Player| -> Box<dyn Speaker> { Box::new(FakeSpeaker::with_player(p)) };
        let mine = sp.clone();
        let open = move |_: Player| -> Arc<dyn Speaker> { mine.clone() };
        let mut w = Worker::new(&net, &store, Around { ours: &slow_ours, rooms: &none, open: &open_other, now: &|| AT }, &open);
        w.refresh(Instant::now());
        let clicked = Instant::now();
        w.click(&Action::Pause, clicked);
        let (_, at) = w.note.clone().expect("the button was refused");
        assert!(at >= clicked + SLOW);
    }

    #[test]
    fn a_clean_pause_clears_an_old_note() {
        let a = song("Living room", "RINCON_A");
        let all = [a.clone(), song("Kitchen", "RINCON_B")];
        let (store, net) = (MemStore::default(), house_of(&all));
        run_house(&net, &store, &all, |w| {
            w.say_failed("it broke", Instant::now());
            assert!(texts(&w.refresh(Instant::now()))[0].starts_with(NOTE_START));
            w.click(&Action::PauseAll, Instant::now());
            assert!(!texts(&w.refresh(Instant::now()))[0].starts_with(NOTE_START));
        });
    }

    #[test]
    fn resume_names_a_room_someone_started_since_and_says_nothing_when_nothing_was_kept() {
        let (a, b) = (song("Living room", "RINCON_A"), song("Kitchen", "RINCON_B"));
        let all = [a.clone(), b.clone()];
        let (store, net) = (MemStore::default(), house_of(&all));
        run_house(&net, &store, &all, |w| {
            // nothing kept: no note (the use case's sentence would tell a person to type a command)
            w.click(&Action::ResumeAll, Instant::now());
            let m = texts(&w.refresh(Instant::now()));
            assert!(!m.join(" ").contains("sonostune pause") && !m[0].starts_with(NOTE_START) && !m[0].starts_with("I haven't"), "{m:?}");
            w.click(&Action::PauseAll, Instant::now());
            // somebody played the kitchen from the phone
            keyed(&b, Play::Playing, Source::Queue);
            w.click(&Action::ResumeAll, Instant::now());
            let said = texts(&w.refresh(Instant::now())).join(" ");
            assert!(said.contains("Playing again on Living room."), "{said}");
            assert!(said.contains(&msg!("everywhere-changed", rooms = "Kitchen")) && !said.contains(NOTE_START), "{said}");
            assert_eq!(b.actions(), ["pause"], "the kitchen was left alone");
        });
    }

    #[test]
    fn a_room_that_cannot_be_started_again_stays_kept_and_the_line_stays() {
        let (a, b) = (song("Living room", "RINCON_A"), song("Kitchen", "RINCON_B"));
        let all = [a.clone(), b.clone()];
        let (store, net) = (MemStore::default(), house_of(&all));
        run_house(&net, &store, &all, |w| {
            w.click(&Action::PauseAll, Instant::now());
            b.fail_reads(true);
            w.click(&Action::ResumeAll, Instant::now());
            let m = w.refresh(Instant::now());
            assert!(texts(&m).join(" ").contains(&msg!("everywhere-cant-reach-resume", room = "Kitchen")));
            assert!(find_item(&m, &msg!("tray-resume-everywhere")).is_some(), "it can be tried again");
        });
    }

    #[test]
    fn old_kept_rooms_do_not_make_a_resume_line() {
        let a = song("Living room", "RINCON_A");
        let all = [a.clone(), song("Kitchen", "RINCON_B")];
        let (store, net) = (MemStore::default(), house_of(&all));
        store.save_paused(&[paused::Paused { uuid: "RINCON_A".into(), room: "Living room".into(), at: AT - paused::MAX_AGE_SECS - 1, seen: 1 }]).unwrap();
        run_house(&net, &store, &all, |w| {
            assert!(find_item(&w.refresh(Instant::now()), &msg!("tray-resume-everywhere")).is_none());
            store.save_paused(&[paused::Paused { uuid: "RINCON_A".into(), room: "Living room".into(), at: AT - 5, seen: 1 }]).unwrap();
            assert!(find_item(&w.refresh(Instant::now()), &msg!("tray-resume-everywhere")).is_some());
        });
    }

    #[test]
    fn the_demo_has_neither_line_and_a_click_reaches_no_speaker() {
        let (a, b) = (song("Living room", "RINCON_A"), song("Kitchen", "RINCON_B"));
        let all = [a.clone(), b.clone()];
        let (store, net) = (MemStore::default(), house_of(&all));
        store.save_paused(&[paused::Paused { uuid: "RINCON_A".into(), room: "Living room".into(), at: AT, seen: 1 }]).unwrap();
        let (ours, none) = (|_: &dyn Speaker| None, Vec::new);
        let opened = std::sync::atomic::AtomicUsize::new(0);
        let open_other = |p: Player| -> Box<dyn Speaker> {
            opened.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Box::new(FakeSpeaker::with_player(p))
        };
        let open = |p: Player| -> Arc<dyn Speaker> { Arc::new(FakeSpeaker::with_player(p)) };
        let around = Around { ours: &ours, rooms: &none, open: &open_other, now: &|| AT };
        let mut w = Worker::new(&net, &store, around, &open).without_everywhere();
        let m = w.refresh(Instant::now());
        assert!(find_item(&m, &msg!("tray-pause-everywhere")).is_none() && find_item(&m, &msg!("tray-resume-everywhere")).is_none(), "{:?}", texts(&m));
        for action in [Action::PauseAll, Action::ResumeAll] {
            w.click(&action, Instant::now());
            assert!(texts(&w.refresh(Instant::now())).join(" ").contains(&msg!("demo-no-everywhere")));
        }
        assert_eq!(opened.load(std::sync::atomic::Ordering::SeqCst), 0, "no speaker was opened");
        assert!(a.actions().is_empty() && b.actions().is_empty());
    }

    #[test]
    fn the_everywhere_note_is_a_report_for_news_and_clear_for_a_clean_pause() {
        use pause_all::Why;
        let clean = Report { done: vec!["A".into()], ..Report::default() };
        assert_eq!(everywhere_note(&clean), Say::Clear);
        assert!(matches!(everywhere_note(&Report { left: vec![("A".into(), Why::NoPause)], ..Report::default() }), Say::Note(_)));
        assert!(matches!(everywhere_note(&Report { done: vec!["B".into()], forgotten: vec!["A".into()], resuming: true, ..Report::default() }), Say::Note(_)));
        assert!(matches!(everywhere_note(&Report { warning: Some("x".into()), ..Report::default() }), Say::Note(_)));
        assert!(matches!(everywhere_note(&Report::default()), Say::IfQuiet(_)));
        assert_eq!(everywhere_note(&Report { resuming: true, ..Report::default() }), Say::Nothing);
        // a line break is kept between sentences and each line is cleaned
        let Say::Note(text) = everywhere_note(&Report { done: vec!["A".into()], failed: vec!["B\u{202e}x".into()], ..Report::default() }) else { panic!() };
        assert_eq!(text.lines().count(), 2, "{text:?}");
        assert!(!text.contains('\u{202e}'));
    }
}
