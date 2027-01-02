//! The demo: a made-up speaker for people who want to see sonostune before they have one (or want a
//! screenshot). Nothing here opens a socket, reads a settings folder or touches a real speaker: the speaker
//! and the store live in memory and are gone when the program ends.
//!
//! `enter` also closes the real doors. Once a run is in demo mode, every place that would open a network
//! connection (searching, talking to a speaker, the file server, live updates, web links, album art) calls
//! `refuse` first and gets a plain "no" instead. A command that was forgotten in the demo then fails
//! loudly, and never reaches a real speaker.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::app::ports::{AlarmClock, EventService, Events, GroupStep, LockOutcome, Network, QueuePage, NoSound, QueueSpeaker, Refused, SaidNo, Speaker, Store, Subscription};
use crate::domain::alarm::{Alarm, AlarmList};
use crate::domain::auto::AutoFile;
use crate::domain::clock::ClockFile;
use crate::domain::note::Note;
use crate::domain::now::Quality;
use crate::domain::tracklist::{QueueEntry, TrackInfo};
use crate::domain::{AudioFormat, Capabilities, Media, NowPlaying, Play, Player, Setting, Sound, Source, Speech, State, Trueplay, Value};
use crate::i18n::msg;
use crate::R;

static DEMO: AtomicBool = AtomicBool::new(false);

/// A test can make the demo room refuse to be muted or unmuted, the way a speaker that is busy does.
#[cfg(test)]
pub static REFUSE_MUTE: AtomicBool = AtomicBool::new(false);

/// Switch demo mode on for the rest of this run. It can't be switched off again.
pub fn enter() {
    DEMO.store(true, Ordering::SeqCst);
}

/// Is this run a demo?
pub fn active() -> bool {
    DEMO.load(Ordering::SeqCst)
}

/// The switch the tests set, so a test that runs the program can never find or talk to a real speaker.
pub const NO_NETWORK: &str = "SONOSTUNE_NO_NETWORK";

/// Is the switch on for this value? Anything but nothing, an empty text or "0".
pub fn switch_on(value: Option<&std::ffi::OsStr>) -> bool {
    value.is_some_and(|v| !v.is_empty() && v != "0")
}

/// Is `SONOSTUNE_NO_NETWORK` set?
pub fn network_off() -> bool {
    switch_on(std::env::var_os(NO_NETWORK).as_deref())
}

/// Called before anything opens a network connection: in a demo, or with `SONOSTUNE_NO_NETWORK` set, it says no,
/// and says what to do.
pub fn refuse() -> R<()> {
    if active() {
        return Err(Box::new(SaidNo(msg!("demo-no-network"))));
    }
    if network_off() {
        return Err(Box::new(SaidNo(msg!("net-guard", var = NO_NETWORK))));
    }
    Ok(())
}

/// A test talks to a fake device on this computer (127.0.0.1 or localhost) and to nothing else, with or without `SONOSTUNE_NO_NETWORK`: a
/// test that was started without it must not search, look a name up or connect to anything. Not part of the program, only of its tests.
#[cfg(test)]
pub fn refuse_off_computer(host: &str) -> R<()> {
    if host == "localhost" || host.parse::<std::net::IpAddr>().is_ok_and(|a| a.is_loopback()) {
        return Ok(());
    }
    Err(format!("a test never connects to {host}: use a fake device on 127.0.0.1").into())
}

#[cfg(not(test))]
#[inline]
pub fn refuse_off_computer(_host: &str) -> R<()> {
    Ok(())
}

/// The one room of the demo. The address is from the range set aside for examples, so it never reaches a real device.
pub fn player() -> Player {
    Player::new("192.0.2.10", "RINCON_DEMO000000001400", &msg!("demo-room-name"))
}

/// What the demo speaker reads as at the start: a soundbar with a sub, tuned, playing the made-up queue.
/// It has no surround speakers, so nothing for them is shown.
fn start_state() -> State {
    State {
        volume: 22,
        bass: 2,
        treble: 0,
        loudness: true,
        sub: 3,
        surround: 0,
        height: 2,
        night: false,
        speech: Speech::Off,
        light: Some(true),
        lock: Some(false),
        trueplay: Trueplay::On,
        surrounds_on: None,
        music_mode: None,
        music_surround: None,
        audio_delay: Some(0),
        crossover: None,
        format: AudioFormat::default(),
        caps: Capabilities { sub: true, surrounds: false, height: true, tv: true, line_in: false, fixed_volume: false },
        ..State::default()
    }
}

/// The made-up songs in the queue: a title, an artist and an album, each a little over three minutes.
const SONGS: [(&str, &str, &str, u64); 4] = [
    ("Evening Drive", "The Lantern Club", "Night Shift", 192),
    ("Paper Boats", "The Lantern Club", "Night Shift", 245),
    ("Slow Light", "Marit Okoye", "Small Hours", 168),
    ("Window Seat", "Marit Okoye", "Small Hours", 221),
];

fn made_up_queue() -> Vec<QueueEntry> {
    SONGS
        .iter()
        .enumerate()
        .map(|(i, (title, artist, album, secs))| QueueEntry {
            uri: format!("x-demo:track-{}", i + 1),
            info: TrackInfo { title: (*title).into(), artist: (*artist).into(), album: (*album).into(), duration: Some(Duration::from_secs(*secs)) },
        })
        .collect()
}

/// What plays: the TV, or a song of the made-up queue. The position moves while it plays.
struct Playing {
    tv: bool,
    play: Play,
    /// The song playing, counted from 1; 0 when there is none.
    current: usize,
    queue: Vec<QueueEntry>,
    /// Moves on with every change to the queue, like the speaker's own number.
    update_id: u64,
    /// How far in the song was when `since` was set.
    base: Duration,
    /// Set while playing.
    since: Option<Instant>,
}

impl Playing {
    fn new() -> Playing {
        Playing { tv: false, play: Play::Playing, current: 1, queue: made_up_queue(), update_id: 1, base: Duration::ZERO, since: Some(Instant::now()) }
    }

    fn position(&self) -> Duration {
        self.base + self.since.map_or(Duration::ZERO, |s| s.elapsed())
    }

    fn length(&self) -> Option<Duration> {
        self.current.checked_sub(1).and_then(|i| self.queue.get(i)).and_then(|e| e.info.duration).filter(|d| !d.is_zero())
    }

    /// A song that has played to its end hands over to the next one (and the last to the first).
    fn settle(&mut self) {
        if self.tv || self.play != Play::Playing {
            return;
        }
        while let Some(len) = self.length() {
            let pos = self.position();
            if pos < len {
                break;
            }
            self.current = if self.current >= self.queue.len() { 1 } else { self.current + 1 };
            self.base = pos - len;
            self.since = Some(Instant::now());
        }
    }

    fn set(&mut self, play: Play) {
        self.settle();
        match play {
            Play::Playing => {
                self.since.get_or_insert_with(Instant::now);
            }
            _ => {
                self.base = if play == Play::Stopped { Duration::ZERO } else { self.position() };
                self.since = None;
            }
        }
        self.play = play;
    }

    /// Start song `n` (counted from 1) from the beginning.
    fn start(&mut self, n: usize) {
        self.tv = false;
        self.current = n;
        self.base = Duration::ZERO;
        self.since = (self.play == Play::Playing).then(Instant::now);
    }

    fn moved_on(&mut self) {
        self.update_id += 1;
    }

    /// After the queue changed: the song that was playing is found again by its address. When it is gone, the
    /// one that took its place plays on; with nothing left, nothing plays.
    fn keep_place(&mut self, was_playing: Option<String>) {
        let found = was_playing.and_then(|uri| self.queue.iter().position(|e| e.uri == uri)).map(|i| i + 1);
        self.current = match (found, self.queue.len()) {
            (_, 0) => 0,
            (Some(n), _) => n,
            (None, len) => self.current.clamp(1, len),
        };
        if self.queue.is_empty() {
            self.set(Play::Stopped);
        }
    }

    fn playing_uri(&self) -> Option<String> {
        self.current.checked_sub(1).and_then(|i| self.queue.get(i)).map(|e| e.uri.clone())
    }
}

/// A state the made-up speaker can be in besides its own queue and the TV: what a real speaker says when the music comes from
/// somewhere else. Written by hand from the names of the fields, with nothing of an account. For the tests and the screenshots:
/// `DemoSpeaker::showing` starts the demo in one, and loading its queue or the TV (as the window does) ends it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    /// Spotify started from the Spotify app.
    SpotifyApp,
    /// AirPlay: the track's words, and no length.
    AirPlay,
    /// A radio station that says what plays.
    RadioWithTrack,
    /// A radio station that gives its name and nothing more.
    RadioAlone,
    /// Music from the demo's own queue while the TV input has nothing coming in. It has no words of its own: the queue
    /// answers, and `showing` only sets the format the TV input reports.
    MusicWhileTvIdle,
    /// The demo's own TV input is the source and sends Dolby Digital 5.1. Like `MusicWhileTvIdle`, it has no words of its own:
    /// `showing` loads the TV and sets the format.
    TvOn,
}

impl Scene {
    /// The address of what plays: only the first word is the real shape, the rest is made up.
    fn uri(self, room: &str) -> String {
        match self {
            Scene::SpotifyApp => format!("x-sonos-vli:{room}:2,spotify:demo"),
            Scene::AirPlay => format!("x-sonos-vli:{room}:2,airplay:demo"),
            Scene::RadioWithTrack | Scene::RadioAlone => "x-sonosapi-stream:s0?sid=254&flags=8224&sn=0".into(),
            Scene::MusicWhileTvIdle | Scene::TvOn => String::new(),
        }
    }

    /// What the speaker would say plays, or None for the two scenes that are the demo's own queue and TV (see `Scene`).
    fn now(self, room: &str, play: Play) -> Option<NowPlaying> {
        let (title, artist, album, source, length) = match self {
            Scene::SpotifyApp => ("Night Bus", "The Lantern Club", "Night Shift", Source::Spotify, Some(Duration::from_secs(201))),
            Scene::AirPlay => ("Small Hours", "Marit Okoye", "Small Hours", Source::Stream, None),
            Scene::RadioWithTrack => ("Demo Radio", "The Lantern Club - Paper Boats", "", Source::Radio, None),
            Scene::RadioAlone => ("Demo Radio", "", "", Source::Radio, None),
            Scene::MusicWhileTvIdle | Scene::TvOn => return None,
        };
        let position = length.map(|_| Duration::from_secs(42));
        Some(NowPlaying { title: title.into(), artist: artist.into(), album: album.into(), uri: self.uri(room), state: play, position, duration: length, ..Default::default() }.with_source(source))
    }
}

/// A made-up speaker. Every call is answered from memory.
/// A copy is the same speaker: the made-up room is shared (a scene opens the speaker of each room by itself).
#[derive(Clone)]
pub struct DemoSpeaker {
    player: Player,
    state: Arc<Mutex<State>>,
    playing: Arc<Mutex<Playing>>,
    /// What it is showing besides its queue and the TV, until one of those is loaded.
    scene: Arc<Mutex<Option<Scene>>>,
    sleep: Arc<Mutex<Option<Duration>>>,
    alarms: Arc<Mutex<Vec<Alarm>>>,
    /// Shuffle, repeat and crossfade of its queue.
    modes: Arc<Mutex<crate::domain::playmode::Modes>>,
}

impl Default for DemoSpeaker {
    fn default() -> Self {
        Self::new()
    }
}

impl DemoSpeaker {
    pub fn new() -> Self {
        DemoSpeaker { player: player(), state: Arc::new(Mutex::new(start_state())), playing: Arc::new(Mutex::new(Playing::new())), scene: Arc::new(Mutex::new(None)), sleep: Arc::new(Mutex::new(None)), alarms: Arc::new(Mutex::new(Vec::new())), modes: Arc::new(Mutex::new(start_modes())) }
    }

    /// The demo, already in `scene`.
    pub fn showing(scene: Scene) -> Self {
        let sp = Self::new();
        {
            let mut st = sp.state();
            // the TV input: nothing coming in, or Dolby Digital 5.1 while the TV is the source
            st.format = AudioFormat(if scene == Scene::TvOn { 18 } else { 22 });
        }
        if scene == Scene::TvOn {
            let mut p = sp.playing();
            (p.tv, p.play, p.base, p.since) = (true, Play::Playing, Duration::ZERO, Some(Instant::now()));
        }
        *sp.scene.lock().unwrap_or_else(|e| e.into_inner()) = Some(scene);
        sp
    }

    /// The scene that is showing, when it replaces what the queue and the TV would say.
    fn scene_now(&self, play: Play) -> Option<NowPlaying> {
        let scene = (*self.scene.lock().unwrap_or_else(|e| e.into_inner()))?;
        scene.now(&self.player.uuid, play)
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// What plays, brought up to date (a song that ended has handed over).
    fn playing(&self) -> std::sync::MutexGuard<'_, Playing> {
        let mut p = self.playing.lock().unwrap_or_else(|e| e.into_inner());
        p.settle();
        p
    }

    fn song(p: &Playing) -> Option<&TrackInfo> {
        p.current.checked_sub(1).and_then(|i| p.queue.get(i)).map(|e| &e.info)
    }

    /// Make the demo look as if `seconds` had passed, for a test.
    #[cfg(test)]
    fn pass(&self, seconds: u64) {
        let mut p = self.playing.lock().unwrap();
        if let Some(s) = p.since.as_mut() {
            *s -= Duration::from_secs(seconds);
        }
    }
}

/// The demo's queue goes round again and fades one song into the next, so the player has something to show.
fn start_modes() -> crate::domain::playmode::Modes {
    use crate::domain::playmode::{Mode, Modes, Repeat};
    Modes { mode: Mode::Known { shuffle: false, repeat: Repeat::All }, crossfade: true }
}

fn no(text: String) -> Box<dyn std::error::Error + Send + Sync> {
    Box::new(SaidNo(text))
}

impl Speaker for DemoSpeaker {
    fn player(&self) -> &Player {
        &self.player
    }
    fn read(&self) -> R<State> {
        let mut st = self.state().clone();
        let p = self.playing();
        (st.transport, st.now_is_tv) = (transport_word(p.play).into(), p.tv);
        if let Some(n) = self.scene_now(p.play) {
            // the words the real speaker's read puts together: the artist and the title
            st.now_is_tv = false;
            st.now = if n.artist.is_empty() { n.title } else { format!("{} · {}", n.artist, n.title) };
            return Ok(st);
        }
        st.now = match Self::song(&p) {
            Some(song) if !p.tv => format!("{} - {}", song.title, song.artist),
            _ => "TV".into(),
        };
        Ok(st)
    }
    fn write(&self, setting: Setting, value: Value) -> R<()> {
        let mut st = self.state();
        match (setting, value) {
            (Setting::Volume, Value::Level(v)) => st.volume = v,
            (Setting::Bass, Value::Level(v)) => st.bass = v,
            (Setting::Treble, Value::Level(v)) => st.treble = v,
            (Setting::Sub, Value::Level(v)) => st.sub = v,
            (Setting::Surround, Value::Level(v)) => st.surround = v,
            (Setting::Height, Value::Level(v)) => st.height = v,
            (Setting::AudioDelay, Value::Level(v)) if st.audio_delay.is_some() => st.audio_delay = Some(v),
            (Setting::Loudness, Value::On(b)) => st.loudness = b,
            (Setting::Night, Value::On(b)) => st.night = b,
            (Setting::Light, Value::On(b)) => st.light = Some(b),
            (Setting::Lock, Value::On(b)) => st.lock = Some(b),
            (Setting::Speech, Value::Speech(s)) => st.speech = st.speech.after_write(s),
            (Setting::Trueplay, Value::On(b)) => st.trueplay = if b { Trueplay::On } else { Trueplay::Off },
            (Setting::TvVolume, Value::TvVolume(_)) => {}
            // the demo has no surround speakers and no amp: like a real soundbar, it has nothing to write these to
            (s, _) => return Err(no(msg!("demo-not-on-this-speaker", name = s.name()))),
        }
        Ok(())
    }
    // the plus and the minus of the phone's Playing screen: the demo room moves by the step, as a speaker does
    fn step_room_volume(&self, room: &Player, delta: i64) -> R<i64> {
        if room.uuid != self.player.uuid {
            return Err(msg!("speaker-cant-change-rooms").into());
        }
        let mut st = self.state();
        st.volume = (st.volume + delta).clamp(0, 100);
        Ok(st.volume)
    }
    // a scene reads and sets the volume of its rooms one by one: the demo has the one room
    fn room_volume(&self, room: &Player) -> R<i64> {
        if room.uuid != self.player.uuid {
            return Err(msg!("speaker-cant-change-rooms").into());
        }
        Ok(self.state().volume)
    }
    fn set_room_volume(&self, room: &Player, volume: i64) -> R<()> {
        if room.uuid != self.player.uuid {
            return Err(msg!("speaker-cant-change-rooms").into());
        }
        self.state().volume = volume;
        Ok(())
    }
    // the demo room can be muted and unmuted, as the window's MUTED text asks
    fn set_room_mute(&self, room: &Player, muted: bool) -> R<()> {
        if room.uuid != self.player.uuid {
            return Err(msg!("speaker-cant-change-rooms").into());
        }
        #[cfg(test)]
        if REFUSE_MUTE.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("the speaker said no".into());
        }
        self.state().mute = muted;
        Ok(())
    }
    fn set_group_mute(&self, lead: &Player, muted: bool) -> R<()> {
        self.set_room_mute(lead, muted)
    }
    fn input_format(&self) -> R<AudioFormat> {
        Ok(self.state().format)
    }
    fn media(&self) -> R<Media> {
        if let Some(n) = self.scene_now(Play::Playing) {
            return Ok(Media { uri: n.uri, meta: String::new() });
        }
        let uri = if self.playing().tv { self.player.tv_uri() } else { self.player.queue_uri() };
        Ok(Media { uri, meta: String::new() })
    }
    /// The demo can switch between the TV and its own queue, and nothing else.
    fn set_media(&self, media: &Media) -> R<()> {
        let mut p = self.playing();
        // what is loaded now is what plays: the scene's source is gone, whether the load works or not
        if media.uri == self.player.tv_uri() || media.uri == self.player.queue_uri() {
            *self.scene.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
        if media.uri == self.player.tv_uri() {
            (p.tv, p.play, p.base, p.since) = (true, Play::Stopped, Duration::ZERO, None);
        } else if media.uri == self.player.queue_uri() {
            let first = usize::from(!p.queue.is_empty());
            p.play = Play::Stopped;
            let n = if p.current == 0 { first } else { p.current };
            p.start(n);
        } else {
            // not an answer of no from a speaker (the library would word it as the speaker refusing a song): the demo says what it is
            return Err(msg!("demo-no-sound").into());
        }
        Ok(())
    }
    fn play_url(&self, _url: &str, _title: &str) -> R<()> {
        Err(no(msg!("demo-no-sound")))
    }
    fn play(&self) -> R<()> {
        let mut p = self.playing();
        if !p.tv && p.current == 0 {
            return Err(no(msg!("demo-nothing-queued")));
        }
        p.set(Play::Playing);
        Ok(())
    }
    fn stop(&self) -> R<()> {
        self.playing().set(Play::Stopped);
        Ok(())
    }
    fn transport(&self) -> R<String> {
        Ok(transport_word(self.playing().play).into())
    }
    fn now_playing(&self) -> R<NowPlaying> {
        let p = self.playing();
        if let Some(n) = self.scene_now(p.play) {
            return Ok(n);
        }
        let Some(song) = Self::song(&p).filter(|_| !p.tv) else {
            return Ok(NowPlaying { uri: self.player.tv_uri(), state: p.play, ..Default::default() }.with_source(Source::Tv));
        };
        let uri = p.playing_uri().unwrap_or_default();
        Ok(NowPlaying { title: song.title.clone(), artist: song.artist.clone(), album: song.album.clone(), uri, state: p.play, position: Some(p.position()), duration: song.duration, quality: Quality::from_parts("audio/flac", Some(16), Some(44100), None), ..Default::default() }.with_source(Source::Queue))
    }
    fn pause(&self) -> R<()> {
        self.playing().set(Play::Paused);
        Ok(())
    }
    fn next(&self) -> R<()> {
        let mut p = self.playing();
        if p.tv || p.queue.is_empty() {
            return Err(no(msg!("demo-nothing-queued")));
        }
        let n = if p.current >= p.queue.len() { 1 } else { p.current + 1 };
        p.start(n);
        Ok(())
    }
    /// Like the Sonos app: a few seconds in, it starts the song again; at the start it goes to the one before.
    fn previous(&self) -> R<()> {
        let mut p = self.playing();
        if p.tv || p.queue.is_empty() {
            return Err(no(msg!("demo-nothing-queued")));
        }
        let n = if p.position() > Duration::from_secs(3) { p.current } else if p.current <= 1 { p.queue.len() } else { p.current - 1 };
        p.start(n);
        Ok(())
    }
    fn seek(&self, to: Duration) -> R<()> {
        let mut p = self.playing();
        let Some(len) = p.length().filter(|_| !p.tv) else { return Err(no(msg!("demo-nothing-queued"))) };
        p.base = to.min(len.saturating_sub(Duration::from_secs(1)));
        p.since = (p.play == Play::Playing).then(Instant::now);
        Ok(())
    }
    fn grouped_with(&self) -> R<Vec<String>> {
        Ok(Vec::new())
    }
    fn coordinator_of(&self, uuid: &str) -> R<String> {
        Ok(uuid.to_string())
    }
    fn layout_rooms(&self) -> R<Vec<Player>> {
        Ok(vec![self.player.clone()])
    }
    fn join(&self, _coordinator_uuid: &str) -> R<()> {
        Err(no(msg!("demo-one-room")))
    }
    fn leave(&self) -> R<()> {
        Ok(())
    }
    fn play_modes(&self) -> R<crate::domain::playmode::Modes> {
        if self.playing().tv || self.scene.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
            return Err(no(crate::i18n::msg!("playmode-refused")));
        }
        Ok(self.modes.lock().unwrap_or_else(|e| e.into_inner()).clone())
    }
    fn set_play_mode(&self, mode: &crate::domain::playmode::Mode) -> R<()> {
        self.play_modes()?;
        self.modes.lock().unwrap_or_else(|e| e.into_inner()).mode = mode.clone();
        Ok(())
    }
    fn set_crossfade(&self, on: bool) -> R<()> {
        self.play_modes()?;
        self.modes.lock().unwrap_or_else(|e| e.into_inner()).crossfade = on;
        Ok(())
    }
    fn set_sleep_timer(&self, after: Option<Duration>) -> R<()> {
        *self.sleep.lock().unwrap_or_else(|e| e.into_inner()) = after;
        Ok(())
    }
    fn sleep_timer(&self) -> R<Option<Duration>> {
        Ok(*self.sleep.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

/// Finding the demo room: the one room, with no search.
pub struct DemoNetwork;

impl Network for DemoNetwork {
    fn find(&self) -> R<Vec<Player>> {
        Ok(vec![player()])
    }
    fn resolve(&self, _address: &str) -> R<Player> {
        Ok(player())
    }
}

#[derive(Default)]
struct Kept {
    undo: BTreeMap<String, Sound>,
    undo_ids: BTreeMap<String, String>,
    group_undo: BTreeMap<String, GroupStep>,
    profiles: BTreeMap<String, Sound>,
    remembered: Option<Player>,
    house: Vec<Player>,
    auto: AutoFile,
    pins: Vec<String>,
    key_limit: Option<i64>,
    media_keys: bool,
    ceilings: Vec<crate::domain::ceiling::Ceiling>,
    scenes: Vec<crate::domain::scene::Scene>,
    scene_undo: Option<crate::domain::scene::Step>,
    notes: BTreeMap<String, Note>,
    clock: ClockFile,
    own: BTreeMap<String, crate::domain::own_tuning_record::Record>,
}

/// What the demo keeps between steps: the undo step, saved profiles and so on. In memory only, so nothing reaches
/// the person's real settings folder and a closed demo leaves nothing behind. Share one per run.
#[derive(Default)]
pub struct MemoryStore {
    kept: Mutex<Kept>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }

    fn kept(&self) -> std::sync::MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The name a profile is kept under: the four built-in ones in small letters, so capitals never make two.
fn profile_key(name: &str) -> String {
    crate::domain::profile::built_in_key(name).map_or_else(|| name.to_string(), str::to_string)
}

impl Store for MemoryStore {
    fn save_undo_marked(&self, room: &str, sound: &Sound) -> R<String> {
        let id = crate::app::control::new_step_id();
        let mut kept = self.kept();
        kept.undo.insert(room.into(), sound.clone());
        kept.undo_ids.insert(room.into(), id.clone());
        Ok(id)
    }
    fn undo_id(&self, room: &str) -> Option<String> {
        self.kept().undo_ids.get(room).cloned()
    }
    fn load_undo(&self, room: &str) -> R<Option<Sound>> {
        Ok(self.kept().undo.get(room).cloned())
    }
    fn clear_undo(&self, room: &str) {
        let mut kept = self.kept();
        kept.undo.remove(room);
        kept.undo_ids.remove(room);
    }
    fn save_group_undo(&self, room: &str, step: &GroupStep) -> R<()> {
        self.kept().group_undo.insert(room.into(), step.clone());
        Ok(())
    }
    fn load_group_undo(&self, room: &str) -> R<Option<GroupStep>> {
        Ok(self.kept().group_undo.get(room).cloned())
    }
    fn clear_group_undo(&self, room: &str) {
        self.kept().group_undo.remove(room);
    }
    fn save_profile(&self, name: &str, sound: &Sound) -> R<()> {
        self.kept().profiles.insert(profile_key(name), sound.clone());
        Ok(())
    }
    fn load_profile(&self, name: &str) -> R<Option<Sound>> {
        Ok(self.kept().profiles.get(&profile_key(name)).cloned())
    }
    fn saved_profiles(&self) -> Vec<String> {
        self.kept().profiles.keys().filter(|n| crate::domain::profile::built_in_key(n).is_none()).cloned().collect()
    }
    fn changed_built_ins(&self) -> Vec<String> {
        let k = self.kept();
        crate::domain::profile::BUILT_IN.iter().filter(|key| k.profiles.contains_key(**key)).map(|k| k.to_string()).collect()
    }
    fn remove_profile(&self, name: &str) -> R<bool> {
        if let Some(key) = crate::domain::profile::built_in_key(name) {
            return Ok(self.kept().profiles.remove(key).is_some());
        }
        crate::domain::profile::check_name(name)?;
        Ok(self.kept().profiles.remove(name).is_some())
    }
    fn remember(&self, player: &Player) {
        self.kept().remembered = Some(player.clone());
    }
    fn remembered(&self) -> Option<Player> {
        self.kept().remembered.clone()
    }
    fn remember_house(&self, rooms: &[Player]) {
        self.kept().house = rooms.to_vec();
    }
    fn remembered_house(&self) -> Vec<Player> {
        let k = self.kept();
        if k.house.is_empty() { k.remembered.iter().cloned().collect() } else { k.house.clone() }
    }
    fn load_auto(&self) -> R<AutoFile> {
        Ok(self.kept().auto.clone())
    }
    fn save_auto(&self, file: &AutoFile) -> R<()> {
        self.kept().auto = file.clone();
        Ok(())
    }
    /// Nothing else runs in a demo, so the lock is always ours.
    fn lock_raw(&self, _room: &str) -> R<LockOutcome> {
        Ok(LockOutcome::Got(Box::new(())))
    }
    fn load_pins(&self) -> R<Vec<String>> {
        Ok(self.kept().pins.clone())
    }
    fn save_pins(&self, pinned: &[String]) -> R<()> {
        self.kept().pins = pinned.to_vec();
        Ok(())
    }
    fn load_scenes(&self) -> R<Vec<crate::domain::scene::Scene>> {
        Ok(self.kept().scenes.clone())
    }
    fn save_scenes(&self, list: &[crate::domain::scene::Scene]) -> R<()> {
        self.kept().scenes = list.to_vec();
        Ok(())
    }
    fn load_scene_undo(&self) -> R<Option<crate::domain::scene::Step>> {
        Ok(self.kept().scene_undo.clone())
    }
    fn save_scene_undo(&self, step: &crate::domain::scene::Step) -> R<()> {
        self.kept().scene_undo = Some(step.clone());
        Ok(())
    }
    fn clear_scene_undo(&self) {
        self.kept().scene_undo = None;
    }
    fn load_ceilings(&self) -> R<Vec<crate::domain::ceiling::Ceiling>> {
        Ok(self.kept().ceilings.clone())
    }
    fn save_ceilings(&self, list: &[crate::domain::ceiling::Ceiling]) -> R<()> {
        self.kept().ceilings = list.to_vec();
        Ok(())
    }
    fn load_key_limit(&self) -> Option<i64> {
        self.kept().key_limit
    }
    fn load_media_keys(&self) -> bool {
        self.kept().media_keys
    }
    fn save_media_keys(&self, on: bool) -> R<()> {
        self.kept().media_keys = on;
        Ok(())
    }
    fn save_key_limit(&self, limit: Option<i64>) -> R<()> {
        self.kept().key_limit = limit;
        Ok(())
    }
    fn save_note(&self, note: &Note) -> R<()> {
        self.kept().notes.insert(note.room.clone(), note.clone());
        Ok(())
    }
    fn load_note(&self, room: &str) -> R<Option<Note>> {
        Ok(self.kept().notes.get(room).cloned())
    }
    fn clear_note(&self, room: &str) -> R<()> {
        self.kept().notes.remove(room);
        Ok(())
    }
    fn load_clock(&self) -> R<ClockFile> {
        Ok(self.kept().clock.clone())
    }
    fn save_clock(&self, file: &ClockFile) -> R<()> {
        self.kept().clock = file.clone();
        Ok(())
    }
}

fn transport_word(play: Play) -> &'static str {
    match play {
        Play::Playing => "PLAYING",
        Play::Paused => "PAUSED_PLAYBACK",
        Play::Busy => "TRANSITIONING",
        Play::Stopped => "STOPPED",
    }
}

/// The queue is the demo's four made-up songs. Songs can be played from, taken out and moved, in memory. Nothing
/// can be added: there are no files to add.
impl QueueSpeaker for DemoSpeaker {
    fn queue_size(&self) -> R<usize> {
        Ok(self.playing().queue.len())
    }
    fn clear_queue(&self) -> R<()> {
        let mut p = self.playing();
        p.queue.clear();
        p.moved_on();
        p.keep_place(None);
        Ok(())
    }
    fn add_to_queue(&self, _items: &[QueueEntry]) -> R<()> {
        Err(no(msg!("demo-no-sound")))
    }
    fn add_item_to_queue(&self, _item: &Media) -> R<()> {
        Err(Box::new(NoSound(msg!("demo-no-sound"))))
    }
    fn insert_item_in_queue(&self, _item: &Media, _at: usize) -> R<()> {
        Err(Box::new(NoSound(msg!("demo-no-sound"))))
    }
    fn play_queue(&self) -> R<()> {
        let mut p = self.playing();
        if p.queue.is_empty() {
            return Err(no(msg!("demo-nothing-queued")));
        }
        p.play = Play::Playing;
        p.start(1);
        Ok(())
    }
    fn read_queue(&self, start: usize, count: usize) -> R<QueuePage> {
        let p = self.playing();
        let tracks = p.queue.iter().skip(start.saturating_sub(1)).take(count).map(|e| e.info.clone()).collect();
        Ok(QueuePage { tracks, total: p.queue.len(), update_id: p.update_id })
    }
    fn current_track(&self) -> R<Option<usize>> {
        let p = self.playing();
        Ok(Some(p.current).filter(|n| !p.tv && *n > 0))
    }
    fn remove_tracks(&self, first: usize, count: usize, update_id: u64) -> R<()> {
        let mut p = self.playing();
        if update_id != p.update_id {
            return Err(no(msg!("demo-queue-changed")));
        }
        if first == 0 || count == 0 || first - 1 + count > p.queue.len() {
            return Err(no(msg!("demo-no-such-track")));
        }
        let was = p.playing_uri();
        p.queue.drain(first - 1..first - 1 + count);
        p.moved_on();
        p.keep_place(was);
        Ok(())
    }
    fn move_tracks(&self, first: usize, count: usize, before: usize, update_id: u64) -> R<()> {
        let mut p = self.playing();
        if update_id != p.update_id {
            return Err(no(msg!("demo-queue-changed")));
        }
        let len = p.queue.len();
        if first == 0 || count == 0 || first - 1 + count > len || before == 0 || before > len + 1 || (first < before && before < first + count) {
            return Err(no(msg!("demo-no-such-track")));
        }
        let was = p.playing_uri();
        let block: Vec<QueueEntry> = p.queue.drain(first - 1..first - 1 + count).collect();
        // `before` was counted before the block left
        let at = if before > first { before - count } else { before } - 1;
        for (i, e) in block.into_iter().enumerate() {
            p.queue.insert(at + i, e);
        }
        p.moved_on();
        p.keep_place(was);
        Ok(())
    }
    fn play_track(&self, number: usize) -> R<()> {
        let mut p = self.playing();
        if number == 0 || number > p.queue.len() {
            return Err(no(msg!("demo-no-such-track")));
        }
        p.play = Play::Playing;
        p.start(number);
        Ok(())
    }
    fn queue_to_track(&self, number: usize) -> R<()> {
        let mut p = self.playing();
        if number == 0 || number > p.queue.len() {
            return Err(no(msg!("demo-no-such-track")));
        }
        p.start(number);
        Ok(())
    }
    fn save_queue(&self, _name: &str) -> R<()> {
        Err(no(msg!("demo-no-sound")))
    }
    fn add_media_to_queue(&self, _items: &[Media]) -> R<()> {
        Err(Box::new(NoSound(msg!("demo-no-sound"))))
    }
}

/// The alarms of the demo live in this one speaker's memory.
impl AlarmClock for DemoSpeaker {
    fn alarms(&self) -> R<AlarmList> {
        Ok(AlarmList { alarms: self.alarms.lock().unwrap_or_else(|e| e.into_inner()).clone(), unreadable: 0 })
    }
    fn rooms(&self) -> R<Vec<Player>> {
        Ok(vec![self.player.clone()])
    }
    fn create(&self, alarm: &Alarm) -> R<String> {
        let mut all = self.alarms.lock().unwrap_or_else(|e| e.into_inner());
        let id = (all.iter().filter_map(|a| a.id.parse::<u64>().ok()).max().unwrap_or(0) + 1).to_string();
        all.push(Alarm { id: id.clone(), ..alarm.clone() });
        Ok(id)
    }
    fn update(&self, alarm: &Alarm) -> R<()> {
        let mut all = self.alarms.lock().unwrap_or_else(|e| e.into_inner());
        let slot = all.iter_mut().find(|a| a.id == alarm.id).ok_or_else(|| no(msg!("demo-no-alarm")))?;
        *slot = alarm.clone();
        Ok(())
    }
    fn destroy(&self, id: &str) -> R<()> {
        self.alarms.lock().unwrap_or_else(|e| e.into_inner()).retain(|a| a.id != id);
        Ok(())
    }
}

/// The speaker's notices, in the demo: none ever come, and the subscription says so (`never_notified`), so the window keeps reading on its fast
/// timer and never says that updates are slow: the demo has no speaker to wait for.
pub struct DemoEvents;

struct Quiet {
    changes: Receiver<()>,
    bodies: Receiver<String>,
    _keep: (Sender<()>, Sender<String>),
}

impl Subscription for Quiet {
    fn changes(&self) -> &Receiver<()> {
        &self.changes
    }
    fn bodies(&self) -> &Receiver<String> {
        &self.bodies
    }
    fn refused(&self) -> Option<Refused> {
        None
    }
    fn never_notified(&self) -> bool {
        true
    }
    fn timeout(&self) -> Duration {
        Duration::from_secs(3600)
    }
    fn renew(&mut self) -> R<()> {
        Ok(())
    }
    fn shutdown(&mut self) {}
}

impl Events for DemoEvents {
    fn subscribe(&self, _services: &[EventService], _cancel: &AtomicBool) -> R<Box<dyn Subscription>> {
        let ((c_tx, c_rx), (b_tx, b_rx)) = (channel(), channel());
        Ok(Box::new(Quiet { changes: c_rx, bodies: b_rx, _keep: (c_tx, b_tx) }))
    }
}

/// The demo speaker of this run, shared, so a change made in one part of the window is seen in the others
/// (and is still there after switching rooms and back).
pub fn shared_speaker() -> Arc<DemoSpeaker> {
    static SPEAKER: OnceLock<Arc<DemoSpeaker>> = OnceLock::new();
    SPEAKER.get_or_init(|| Arc::new(DemoSpeaker::new())).clone()
}

/// The one scene the demo has to try: the made-up room at a volume of 20 with the Music sound.
pub fn evening() -> crate::domain::scene::Scene {
    let me = player();
    crate::domain::scene::Scene { name: "Evening".into(), rooms: vec![crate::domain::scene::SceneRoom { uuid: me.uuid, room: me.room, volume: Some(20) }], profile: Some("Music".into()), favourite: None }
}

/// The demo's memory for undo steps and profiles, shared the same way.
pub fn shared_store() -> Arc<MemoryStore> {
    static STORE: OnceLock<Arc<MemoryStore>> = OnceLock::new();
    STORE.get_or_init(|| Arc::new(MemoryStore::new())).clone()
}

impl crate::app::ports::OwnTunings for MemoryStore {
    fn load_own(&self, room: &Player) -> R<crate::domain::own_tuning_record::Record> {
        Ok(self.kept().own.get(&room.uuid).cloned().unwrap_or_else(|| crate::domain::own_tuning_record::Record::new(&room.room)))
    }

    fn save_own(&self, room: &Player, record: &crate::domain::own_tuning_record::Record) -> R<()> {
        self.kept().own.insert(room.uuid.clone(), record.clone());
        Ok(())
    }

    fn all_own(&self) -> R<(Vec<crate::domain::own_tuning_record::Record>, Vec<String>)> {
        Ok((self.kept().own.values().cloned().collect(), Vec::new()))
    }

    fn lasts(&self) -> bool {
        false
    }
}

/// The made-up room's speaker as a tuning line: one speaker with a left, a right, a centre and a sub channel. It holds a tuning in memory
/// and nothing is sent anywhere.
#[derive(Default)]
pub struct DemoLine {
    held: AtomicBool,
    on: AtomicBool,
}

impl DemoLine {
    pub fn new() -> Self {
        Self::default()
    }

    fn unit() -> crate::app::ports::Unit {
        crate::app::ports::Unit { role: crate::domain::tuning::Role::Main, address: "192.0.2.10".into(), uuid: "RINCON_DEMO000000001400".into() }
    }
}

impl crate::app::ports::TuningLine for DemoLine {
    fn room(&self) -> &Player {
        static ROOM: OnceLock<Player> = OnceLock::new();
        ROOM.get_or_init(player)
    }

    fn layout(&self) -> R<crate::app::ports::Layout> {
        Ok(crate::app::ports::Layout { units: vec![Self::unit()], unfit: None })
    }

    fn device_config(&self, _: &crate::app::ports::Unit) -> R<crate::domain::tuning_wire::DeviceConfig> {
        use crate::domain::tuning_wire::{ChannelConfig, DeviceConfig};
        Ok(DeviceConfig { channels: [1, 2, 3, 4].iter().map(|c| ChannelConfig { channel: *c, rate: 44100 }).collect(), biquads: 16 })
    }

    fn apply(&self, _: &crate::app::ports::Unit, _: &[u8]) -> R<()> {
        self.held.store(true, Ordering::SeqCst);
        Ok(())
    }

    fn clear(&self, _: &crate::app::ports::Unit) -> R<()> {
        self.held.store(false, Ordering::SeqCst);
        Ok(())
    }

    fn status(&self, _: &crate::app::ports::Unit) -> Option<crate::domain::nerds::Tuned> {
        use crate::domain::nerds::Tuned;
        Some(match (self.held.load(Ordering::SeqCst), self.on.load(Ordering::SeqCst)) {
            (true, true) => Tuned::On,
            (true, false) => Tuned::Off,
            (false, _) => Tuned::Unavailable,
        })
    }

    fn switch(&self, on: bool) -> R<()> {
        self.on.store(on, Ordering::SeqCst);
        Ok(())
    }

    fn rears(&self) -> R<crate::app::ports::Rears> {
        Ok(crate::app::ports::Rears::default())
    }

    fn set_rear(&self, _: Setting, _: crate::domain::setting::Distance) -> R<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    /// Whether or not `SONOSTUNE_NO_NETWORK` is set, a test of this program does not search, look up or connect to anything but this computer.
    /// Every way out has the refusal: the search (UDP), the speaker's calls and notices, the web, the pictures, the version check and the lookups.
    #[test]
    fn a_test_is_refused_every_way_out_to_a_device_that_is_not_this_computer() {
        use crate::app::ports::Releases;
        let started = Instant::now();
        let said = |e: crate::R<()>, way: &str| {
            let e = e.expect_err(way).to_string();
            assert!(e.contains("never connects") || super::network_off(), "{way}: {e}");
        };
        said(super::refuse_off_computer("192.0.2.10"), "a device");
        said(super::refuse_off_computer("example.org"), "a name");
        assert!(super::refuse_off_computer("127.0.0.1").is_ok() && super::refuse_off_computer("localhost").is_ok() && super::refuse_off_computer("::1").is_ok());
        said(crate::adapters::upnp::discovery::msearch("ssdp:all", Duration::from_secs(5)).map(|_| ()), "the search");
        said(crate::adapters::upnp::discovery::msearch_to("ssdp:all", Duration::from_secs(5), &[], "192.0.2.1:1900".parse().unwrap()).map(|_| ()), "a search to one address");
        said(crate::adapters::art::fetch("http://192.0.2.10:1400/art.jpg", "192.0.2.10:1400".parse().unwrap(), Duration::from_secs(5), 1000).map(|_| ()), "the speaker's picture");
        said(crate::adapters::releases::GithubReleases.latest().map(|_| ()), "the check for a new version");
        said(crate::adapters::fileserver::speaker_ip("speaker.example.org").map(|_| ()), "a speaker's name looked up");
        // (the notices: our own address is made up, so the listener is on this computer, and the speaker is the one that is refused)
        let events = crate::adapters::upnp::events::UpnpEvents::new("192.0.2.10:1400").with_route(|_, _| Ok(std::net::IpAddr::from([127, 0, 0, 1])));
        let stop = std::sync::atomic::AtomicBool::new(false);
        said(crate::app::ports::Events::subscribe(&events, &[crate::app::ports::EventService::Transport], &stop).map(|_| ()), "the speaker's notices");
        let link = crate::domain::link::parse("http://192.0.2.5/stream.mp3").unwrap();
        said(crate::app::ports::Web::probe(&crate::adapters::web::WebLinks, &link, Duration::from_secs(5)).map(|_| ()), "a web link's probe");
        said(crate::app::ports::Web::read_playlist(&crate::adapters::web::WebLinks, &link, Duration::from_secs(5)).map(|_| ()), "a web playlist");
        assert!(started.elapsed() < Duration::from_secs(2), "every one was refused at once: {:?}", started.elapsed());
    }

    #[test]
    fn only_a_real_value_switches_the_network_off() {
        use std::ffi::OsStr;
        assert!(!super::switch_on(None));
        assert!(!super::switch_on(Some(OsStr::new(""))));
        assert!(!super::switch_on(Some(OsStr::new("0"))));
        assert!(super::switch_on(Some(OsStr::new("1"))));
        assert!(super::switch_on(Some(OsStr::new("yes"))));
    }

    #[test]
    fn the_dutch_demo_room_is_called_demokamer() {
        crate::i18n::tests::in_language("nl", || assert_eq!(player().room, "Demokamer"));
        crate::i18n::tests::in_language("en", || assert_eq!(player().room, "Demo room"));
    }

    #[test]
    fn the_demo_queue_has_modes_that_change_one_at_a_time_and_the_tv_has_none() {
        use crate::domain::playmode::{Mode, Repeat};
        let sp = DemoSpeaker::new();
        let was = sp.play_modes().unwrap();
        assert_eq!((was.mode.shuffle(), was.mode.repeat(), was.crossfade), (Some(false), Some(Repeat::All), true));
        sp.set_play_mode(&Mode::Known { shuffle: true, repeat: Repeat::All }).unwrap();
        sp.set_crossfade(false).unwrap();
        let now = sp.play_modes().unwrap();
        assert_eq!((now.mode.shuffle(), now.crossfade), (Some(true), false));
        assert!(DemoSpeaker::showing(Scene::TvOn).play_modes().is_err());
        assert!(DemoSpeaker::showing(Scene::RadioAlone).set_crossfade(true).is_err());
    }

    use super::*;
    use crate::app::{control, volume};
    use crate::domain::{Setting, Value};

    #[test]
    fn the_demo_keeps_no_history_and_cannot_be_made_to() {
        use crate::app::history::Recorder;
        use crate::app::ports::Store;
        use crate::domain::history::Heard;
        let store = shared_store();
        assert!(!store.history_enabled());
        assert!(store.set_history_enabled(true).is_err(), "there is no folder to turn it on in");
        let heard = Heard { source: crate::domain::Source::Queue, playing: true, title: "Made up".into(), ..Default::default() };
        assert!(!Recorder::new().observe(&*store, "Demo", &heard, 1).unwrap(), "nothing is written");
        assert!(store.load_history().unwrap().is_empty());
    }

    #[test]
    fn it_has_a_sub_and_no_surround_speakers() {
        let st = DemoSpeaker::new().read().unwrap();
        assert!(st.supports(Setting::Sub) && st.supports(Setting::Height) && st.supports(Setting::Trueplay));
        // what a soundbar with no rear speakers does not have is not offered
        assert!(!st.supports(Setting::SurroundsOn) && !st.supports(Setting::MusicMode) && !st.supports(Setting::Crossover));
        // it starts on music from its made-up queue; the TV is one command away
        assert!(!st.now_is_tv && st.now.contains("Evening Drive") && st.transport == "PLAYING" && st.grouped_with.is_empty());
    }

    #[test]
    fn a_change_can_be_undone_from_memory() {
        let (sp, store) = (DemoSpeaker::new(), MemoryStore::new());
        let before = sp.read().unwrap().sub;
        control::change(&sp, &store, Setting::Sub, Value::Level(before + 2), true).unwrap();
        assert_eq!(sp.read().unwrap().sub, before + 2);
        control::undo(&sp, &store).unwrap();
        assert_eq!(sp.read().unwrap().sub, before);
    }

    #[test]
    fn volume_and_profiles_work() {
        let (sp, store) = (DemoSpeaker::new(), MemoryStore::new());
        volume::set(&sp, &store, 40, volume::Way::Group, true).unwrap();
        assert_eq!(sp.read().unwrap().volume, 40);
        control::apply_profile(&sp, &store, "late").unwrap();
        control::save_profile(&sp, &store, "mine").unwrap();
        assert!(store.saved_profiles().contains(&"mine".to_string()));
    }

    #[test]
    fn a_profile_in_the_demo_leaves_the_volume_alone() {
        let (sp, store) = (DemoSpeaker::new(), MemoryStore::new());
        volume::set(&sp, &store, 40, volume::Way::Group, true).unwrap();
        control::save_profile(&sp, &store, "mine").unwrap();
        assert!(store.load_profile("mine").unwrap().unwrap().iter().all(|(s, _)| *s != Setting::Volume));
        store.save_profile("old", &vec![(Setting::Volume, Value::Level(90))]).unwrap();
        control::apply_profile(&sp, &store, "old").unwrap();
        assert_eq!(sp.read().unwrap().volume, 40);
    }

    #[test]
    fn something_the_demo_speaker_does_not_have_is_refused_and_changes_nothing() {
        let sp = DemoSpeaker::new();
        let before = format!("{:?}", sp.read().unwrap());
        assert!(sp.write(Setting::SurroundsOn, Value::On(true)).is_err());
        assert!(sp.write(Setting::Crossover, Value::Level(80)).is_err());
        assert_eq!(format!("{:?}", sp.read().unwrap()), before);
    }

    #[test]
    fn it_plays_no_sound() {
        let sp = DemoSpeaker::new();
        for result in [sp.play_url("http://example.invalid/a.mp3", "a"), sp.join("RINCON_OTHER"), sp.add_to_queue(&[]), sp.save_queue("x")] {
            assert!(result.unwrap_err().downcast_ref::<SaidNo>().is_some());
        }
    }

    #[test]
    fn a_favourite_that_goes_through_the_queue_says_the_demo_plays_nothing() {
        use crate::domain::library::{Entry, Kind};
        let sp = DemoSpeaker::new();
        let playlist = Entry { id: "SQ:1".into(), title: "Focus".into(), uri: "file:///jffs/settings/savedqueues.rsq#1".into(), kind: Kind::Playlist, ..Default::default() };
        let e = crate::app::favourites::start(&sp, &playlist, true).unwrap_err();
        assert!(e.downcast_ref::<NoSound>().is_some(), "{e}");
        assert!(!e.to_string().contains("was emptied"), "{e}");
    }

    #[test]
    fn it_starts_playing_a_song_with_a_position_that_moves() {
        let sp = DemoSpeaker::new();
        let n = sp.now_playing().unwrap();
        assert_eq!((n.title.as_str(), n.artist.as_str(), n.album.as_str(), n.source.clone(), n.state), ("Evening Drive", "The Lantern Club", "Night Shift", Source::Queue, Play::Playing));
        assert!(n.controls.pause && n.controls.next && n.controls.seek && n.duration.is_some());
        let before = n.position.unwrap();
        sp.pass(20);
        assert!(sp.now_playing().unwrap().position.unwrap() >= before + Duration::from_secs(20));
    }

    #[test]
    fn pause_holds_the_position_and_play_carries_on() {
        let sp = DemoSpeaker::new();
        sp.pass(30);
        sp.pause().unwrap();
        let held = sp.now_playing().unwrap();
        assert_eq!((sp.transport().unwrap().as_str(), held.state), ("PAUSED_PLAYBACK", Play::Paused));
        sp.pass(50);
        assert_eq!(sp.now_playing().unwrap().position, held.position, "a paused song stays where it is");
        sp.play().unwrap();
        assert_eq!(sp.now_playing().unwrap().state, Play::Playing);
        assert!(sp.now_playing().unwrap().position.unwrap() >= held.position.unwrap());
    }

    #[test]
    fn a_finished_song_hands_over_to_the_next_and_the_last_to_the_first() {
        let sp = DemoSpeaker::new();
        sp.pass(200);
        assert_eq!(sp.now_playing().unwrap().title, "Paper Boats");
        sp.play_track(4).unwrap();
        sp.pass(300);
        assert_eq!(sp.now_playing().unwrap().title, "Evening Drive");
    }

    #[test]
    fn next_previous_and_seek_work_on_the_queue() {
        let sp = DemoSpeaker::new();
        sp.next().unwrap();
        assert_eq!(sp.current_track().unwrap(), Some(2));
        sp.previous().unwrap();
        assert_eq!(sp.current_track().unwrap(), Some(1));
        sp.seek(Duration::from_secs(100)).unwrap();
        assert!(sp.now_playing().unwrap().position.unwrap() >= Duration::from_secs(100));
        // far in: previous starts the song again; at the start it goes back one (the last, from the first)
        sp.previous().unwrap();
        assert_eq!(sp.current_track().unwrap(), Some(1));
        sp.previous().unwrap();
        assert_eq!(sp.current_track().unwrap(), Some(4));
    }

    #[test]
    fn the_tv_is_one_switch_away_and_back() {
        let sp = DemoSpeaker::new();
        control::select_tv(&sp).unwrap();
        let st = sp.read().unwrap();
        assert!(st.now_is_tv && st.now == "TV" && sp.now_playing().unwrap().source == Source::Tv);
        assert!(sp.next().is_err() && sp.current_track().unwrap().is_none());
        sp.set_media(&Media { uri: sp.player.queue_uri(), meta: String::new() }).unwrap();
        sp.play().unwrap();
        assert_eq!(sp.now_playing().unwrap().source, Source::Queue);
        assert!(sp.set_media(&Media { uri: "http://example.invalid/x".into(), meta: String::new() }).is_err());
    }

    #[test]
    fn the_queue_can_be_read_edited_and_kept_in_place() {
        let sp = DemoSpeaker::new();
        let page = sp.read_queue(1, 10).unwrap();
        assert_eq!((page.total, page.tracks[2].title.as_str()), (4, "Slow Light"));
        sp.play_track(3).unwrap();
        // take out a song before the one playing: it plays on, now number 2
        sp.remove_tracks(1, 1, page.update_id).unwrap();
        assert_eq!((sp.current_track().unwrap(), sp.now_playing().unwrap().title), (Some(2), "Slow Light".to_string()));
        // the old update id is refused
        assert!(sp.remove_tracks(1, 1, page.update_id).unwrap_err().downcast_ref::<SaidNo>().is_some());
        // move the playing song to the front
        let id = sp.read_queue(1, 10).unwrap().update_id;
        sp.move_tracks(2, 1, 1, id).unwrap();
        assert_eq!((sp.current_track().unwrap(), sp.read_queue(1, 1).unwrap().tracks[0].title.clone()), (Some(1), "Slow Light".to_string()));
        // a place that is not there is refused, and nothing changes
        let id = sp.read_queue(1, 10).unwrap().update_id;
        assert!(sp.move_tracks(1, 1, 9, id).is_err() && sp.remove_tracks(4, 1, id).is_err() && sp.play_track(9).is_err());
        assert_eq!(sp.queue_size().unwrap(), 3);
        // nothing left: nothing plays
        sp.clear_queue().unwrap();
        assert_eq!((sp.queue_size().unwrap(), sp.current_track().unwrap(), sp.transport().unwrap().as_str()), (0, None, "STOPPED"));
        assert!(sp.play().is_err());
    }

    #[test]
    fn the_store_starts_empty_and_each_one_is_its_own() {
        let (a, b) = (MemoryStore::new(), MemoryStore::new());
        assert!(a.saved_profiles().is_empty() && a.remembered().is_none() && a.load_undo("x").unwrap().is_none());
        a.save_pins(&["Demo room".to_string()]).unwrap();
        assert_eq!(a.load_pins().unwrap(), vec!["Demo room".to_string()]);
        assert!(b.load_pins().unwrap().is_empty());
        assert!(a.lock_auto("x").unwrap().got().is_some());
    }

    #[test]
    fn alarms_live_in_memory() {
        let sp = DemoSpeaker::new();
        assert!(sp.alarms().unwrap().alarms.is_empty());
        let time = crate::domain::alarm::TimeOfDay::parse_typed("07:30").unwrap();
        let alarm = Alarm::new(time, &crate::domain::alarm::Recurrence::parse_typed("weekdays").unwrap(), &sp.player.uuid, 20);
        let id = sp.create(&alarm).unwrap();
        assert_eq!(sp.alarms().unwrap().alarms.len(), 1);
        sp.update(&Alarm { id: id.clone(), ..alarm.with_enabled(false) }).unwrap();
        assert!(!sp.alarms().unwrap().alarms[0].enabled);
        assert!(sp.update(&Alarm { id: "99".into(), ..alarm.clone() }).is_err());
        sp.destroy(&id).unwrap();
        assert!(sp.alarms().unwrap().alarms.is_empty());
    }

    #[test]
    fn alarm_music_is_refused_in_the_demo_without_any_network() {
        let sp = DemoSpeaker::new();
        // the demo has no favourites to list: the window shows no music menu, and a typed one is refused
        assert!(crate::app::favourites::favourites(&sp).is_err());
        let e = crate::app::alarms::resolve(&sp, "Morning radio").unwrap_err().to_string();
        assert_eq!(e, "this speaker can't list its music");
        assert!(sp.alarms().unwrap().alarms.is_empty());
    }

    #[test]
    fn no_notice_ever_comes_and_the_subscription_stays_open() {
        let sub = DemoEvents.subscribe(&[EventService::Transport], &AtomicBool::new(false)).unwrap();
        assert_eq!(sub.changes().try_recv(), Err(std::sync::mpsc::TryRecvError::Empty));
        assert!(sub.never_notified());
    }

    #[test]
    fn the_demo_never_says_that_updates_are_slow_and_keeps_reading_fast() {
        use crate::app::fakes::FakeClock;
        use crate::app::live::{Watcher, FIRST_NOTICE};
        let clock = FakeClock::default();
        let mut w = Watcher::start(Arc::new(DemoEvents), clock.clone());
        clock.advance(FIRST_NOTICE * 20);
        assert!(!w.wait(Duration::ZERO));
        assert_eq!(w.take_note(), None);
        assert_eq!(w.interval(Duration::from_secs(2)), Duration::from_secs(2), "the fast reading stays");
        assert!(!w.slow());
    }

    #[test]
    fn what_it_says_comes_from_the_language_file() {
        crate::i18n::tests::in_language("xx", || {
            let sp = DemoSpeaker::new();
            assert!(sp.player().room.starts_with("xx: "), "{}", sp.player().room);
            let e = sp.write(Setting::SurroundsOn, Value::On(true)).unwrap_err().to_string();
            assert!(e.starts_with("xx: "), "{e}");
            assert!(sp.add_to_queue(&[]).unwrap_err().to_string().starts_with("xx: "));
        });
    }

    /// What the window shows for a scene of the demo: the strip's lines and whether the box at the top is drawn.
    #[cfg(feature = "gui")]
    fn shown(sp: &DemoSpeaker) -> (NowPlaying, bool, String, String, bool, Option<String>) {
        use crate::domain::strip;
        use crate::ui::gui::decisions;
        let n = sp.now_playing().unwrap();
        let st = sp.read().unwrap();
        let shows = strip::visible(&n);
        let card = decisions::build_card(&st, shows && n.source == Source::Tv);
        let headline = strip::headline(&n);
        let byline = strip::byline(&n);
        (n, shows, headline, byline, decisions::hud_wanted(shows), card.tv.map(|t| t.line))
    }

    #[test]
    fn the_scenes_say_what_a_real_speaker_says_in_that_state() {
        let spotify = DemoSpeaker::showing(Scene::SpotifyApp);
        let n = spotify.now_playing().unwrap();
        assert_eq!((n.source.clone(), n.title.as_str(), n.duration.is_some()), (Source::Spotify, "Night Bus", true));
        assert!(n.controls.seek && n.controls.next);
        let st = spotify.read().unwrap();
        assert!(!st.now_is_tv && st.now == "The Lantern Club · Night Bus" && st.transport == "PLAYING", "{:?}", st.now);
        assert!(spotify.media().unwrap().uri.starts_with("x-sonos-vli:") && spotify.media().unwrap().uri.contains(",spotify:"));

        let airplay = DemoSpeaker::showing(Scene::AirPlay).now_playing().unwrap();
        assert_eq!((airplay.title.as_str(), airplay.duration, airplay.source != Source::Tv), ("Small Hours", None, true));

        let with = DemoSpeaker::showing(Scene::RadioWithTrack).now_playing().unwrap();
        assert_eq!((with.source.clone(), with.title.as_str(), with.artist.as_str()), (Source::Radio, "Demo Radio", "The Lantern Club - Paper Boats"));
        let alone = DemoSpeaker::showing(Scene::RadioAlone).now_playing().unwrap();
        assert_eq!((alone.source, alone.title.as_str(), alone.artist.as_str()), (Source::Radio, "Demo Radio", ""));
    }

    #[test]
    fn a_scene_ends_when_the_queue_or_the_tv_is_loaded_and_pause_works_in_it() {
        let sp = DemoSpeaker::showing(Scene::RadioAlone);
        sp.pause().unwrap();
        assert_eq!((sp.now_playing().unwrap().state, sp.read().unwrap().transport.as_str()), (Play::Paused, "PAUSED_PLAYBACK"));
        // an address the demo cannot play is turned away, and the scene stays
        assert!(sp.set_media(&Media { uri: "http://example.invalid/x".into(), meta: String::new() }).is_err());
        assert_eq!(sp.now_playing().unwrap().source, Source::Radio);
        sp.set_media(&Media { uri: sp.player.queue_uri(), meta: String::new() }).unwrap();
        assert_eq!(sp.now_playing().unwrap().source, Source::Queue);
    }

    #[cfg(feature = "gui")]
    #[test]
    fn music_while_the_tv_is_idle_shows_the_music_and_the_tv_shows_its_card() {
        use crate::domain::Family;
        let idle = DemoSpeaker::showing(Scene::MusicWhileTvIdle);
        let st = idle.read().unwrap();
        assert!(st.caps.tv && st.format.family() == Family::Silent && !st.now_is_tv);
        let (n, strip, headline, _, boxed, tv) = shown(&idle);
        assert_eq!((n.source, strip, headline.as_str(), boxed, tv), (Source::Queue, true, "Evening Drive", false, None));

        let on = DemoSpeaker::showing(Scene::TvOn);
        let (n, strip, _, _, boxed, tv) = shown(&on);
        assert_eq!((n.source, strip, boxed), (Source::Tv, true, false));
        assert_eq!(tv.as_deref(), Some("Dolby 5.1"), "the one card shows the TV's format");
    }

    #[cfg(feature = "gui")]
    #[test]
    fn each_scene_shows_one_card_and_no_box() {
        for (scene, headline, byline) in [
            (Scene::SpotifyApp, "Night Bus", "The Lantern Club - Night Shift"),
            (Scene::AirPlay, "Small Hours", "Marit Okoye - Small Hours"),
            (Scene::RadioWithTrack, "Demo Radio", "The Lantern Club - Paper Boats"),
            (Scene::RadioAlone, "Demo Radio", ""),
        ] {
            let (_, strip, h, b, boxed, tv) = shown(&DemoSpeaker::showing(scene));
            assert_eq!((strip, h.as_str(), b.as_str(), boxed, tv), (true, headline, byline, false, None), "{scene:?}");
        }
    }

    #[test]
    fn the_doors_are_open_until_a_run_enters_the_demo() {
        // this test process never enters the demo (tests/demo.rs does, in its own process)
        assert!(!active());
        assert!(refuse().is_ok());
    }
}
