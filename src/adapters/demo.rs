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
use std::time::Duration;

use crate::app::ports::{AlarmClock, EventService, Events, GroupStep, LockOutcome, Network, QueuePage, QueueSpeaker, Refused, SaidNo, Speaker, Store, Subscription};
use crate::domain::alarm::{Alarm, AlarmList};
use crate::domain::auto::AutoFile;
use crate::domain::clock::ClockFile;
use crate::domain::note::Note;
use crate::domain::tracklist::QueueEntry;
use crate::domain::{AudioFormat, Capabilities, Media, NowPlaying, Play, Player, Setting, Sound, Source, Speech, State, Trueplay, Value};
use crate::i18n::msg;
use crate::R;

static DEMO: AtomicBool = AtomicBool::new(false);

/// Switch demo mode on for the rest of this run. It can't be switched off again.
pub fn enter() {
    DEMO.store(true, Ordering::SeqCst);
}

/// Is this run a demo?
pub fn active() -> bool {
    DEMO.load(Ordering::SeqCst)
}

/// Called before anything opens a network connection: in a demo it says no, and says what to do.
pub fn refuse() -> R<()> {
    if active() {
        return Err(Box::new(SaidNo(msg!("demo-no-network"))));
    }
    Ok(())
}

/// The one room of the demo. The address is from the range set aside for examples, so it never reaches a real device.
pub fn player() -> Player {
    Player::new("192.0.2.10", "RINCON_DEMO000000001400", &msg!("demo-room-name"))
}

/// What the demo speaker reads as at the start: a soundbar with a sub, tuned, playing the TV.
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
        transport: "PLAYING".into(),
        now: "TV".into(),
        now_is_tv: true,
        caps: Capabilities { sub: true, surrounds: false, height: true, tv: true, line_in: false },
        ..State::default()
    }
}

/// A made-up speaker. Every call is answered from memory.
pub struct DemoSpeaker {
    player: Player,
    state: Mutex<State>,
    now: Mutex<NowPlaying>,
    sleep: Mutex<Option<Duration>>,
    alarms: Mutex<Vec<Alarm>>,
}

impl Default for DemoSpeaker {
    fn default() -> Self {
        Self::new()
    }
}

impl DemoSpeaker {
    pub fn new() -> Self {
        let player = player();
        let now = NowPlaying { uri: player.tv_uri(), state: Play::Playing, ..Default::default() }.with_source(Source::Tv);
        DemoSpeaker { player, state: Mutex::new(start_state()), now: Mutex::new(now), sleep: Mutex::new(None), alarms: Mutex::new(Vec::new()) }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn now(&self) -> std::sync::MutexGuard<'_, NowPlaying> {
        self.now.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// What a button does in the demo, so the transport and the playing state agree.
    fn set_play(&self, play: Play) {
        self.now().state = play;
        self.state().transport = match play {
            Play::Playing => "PLAYING",
            Play::Paused => "PAUSED_PLAYBACK",
            _ => "STOPPED",
        }
        .into();
    }
}

fn no(text: String) -> Box<dyn std::error::Error + Send + Sync> {
    Box::new(SaidNo(text))
}

impl Speaker for DemoSpeaker {
    fn player(&self) -> &Player {
        &self.player
    }
    fn read(&self) -> R<State> {
        Ok(self.state().clone())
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
            (Setting::Speech, Value::Speech(s)) => st.speech = s,
            (Setting::Trueplay, Value::On(b)) => st.trueplay = if b { Trueplay::On } else { Trueplay::Off },
            (Setting::TvVolume, Value::TvVolume(_)) => {}
            // the demo has no surround speakers and no amp: like a real soundbar, it has nothing to write these to
            (s, _) => return Err(no(msg!("demo-not-on-this-speaker", name = s.name()))),
        }
        Ok(())
    }
    fn input_format(&self) -> R<AudioFormat> {
        Ok(self.state().format)
    }
    fn media(&self) -> R<Media> {
        Ok(Media { uri: self.now().uri.clone(), meta: String::new() })
    }
    fn set_media(&self, _media: &Media) -> R<()> {
        Err(no(msg!("demo-no-sound")))
    }
    fn play_url(&self, _url: &str, _title: &str) -> R<()> {
        Err(no(msg!("demo-no-sound")))
    }
    fn play(&self) -> R<()> {
        self.set_play(Play::Playing);
        Ok(())
    }
    fn stop(&self) -> R<()> {
        self.set_play(Play::Stopped);
        Ok(())
    }
    fn transport(&self) -> R<String> {
        Ok(self.state().transport.clone())
    }
    fn now_playing(&self) -> R<NowPlaying> {
        Ok(self.now().clone())
    }
    fn pause(&self) -> R<()> {
        self.set_play(Play::Paused);
        Ok(())
    }
    fn next(&self) -> R<()> {
        Err(no(msg!("demo-no-sound")))
    }
    fn previous(&self) -> R<()> {
        Err(no(msg!("demo-no-sound")))
    }
    fn seek(&self, _to: Duration) -> R<()> {
        Err(no(msg!("demo-no-sound")))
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
    group_undo: BTreeMap<String, GroupStep>,
    profiles: BTreeMap<String, Sound>,
    remembered: Option<Player>,
    house: Vec<Player>,
    auto: AutoFile,
    pins: Vec<String>,
    key_limit: Option<i64>,
    notes: BTreeMap<String, Note>,
    clock: ClockFile,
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

impl Store for MemoryStore {
    fn save_undo(&self, room: &str, sound: &Sound) -> R<()> {
        self.kept().undo.insert(room.into(), sound.clone());
        Ok(())
    }
    fn load_undo(&self, room: &str) -> R<Option<Sound>> {
        Ok(self.kept().undo.get(room).cloned())
    }
    fn clear_undo(&self, room: &str) {
        self.kept().undo.remove(room);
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
        self.kept().profiles.insert(name.into(), sound.clone());
        Ok(())
    }
    fn load_profile(&self, name: &str) -> R<Option<Sound>> {
        Ok(self.kept().profiles.get(name).cloned())
    }
    fn saved_profiles(&self) -> Vec<String> {
        self.kept().profiles.keys().cloned().collect()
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
    fn lock_auto(&self, _room: &str) -> R<LockOutcome> {
        Ok(LockOutcome::Got(Box::new(())))
    }
    fn load_pins(&self) -> R<Vec<String>> {
        Ok(self.kept().pins.clone())
    }
    fn save_pins(&self, pinned: &[String]) -> R<()> {
        self.kept().pins = pinned.to_vec();
        Ok(())
    }
    fn load_key_limit(&self) -> Option<i64> {
        self.kept().key_limit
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

impl QueueSpeaker for DemoSpeaker {
    fn queue_size(&self) -> R<usize> {
        Ok(0)
    }
    fn clear_queue(&self) -> R<()> {
        Ok(())
    }
    fn add_to_queue(&self, _items: &[QueueEntry]) -> R<()> {
        Err(no(msg!("demo-no-sound")))
    }
    fn add_item_to_queue(&self, _item: &Media) -> R<()> {
        Err(no(msg!("demo-no-sound")))
    }
    fn play_queue(&self) -> R<()> {
        Err(no(msg!("demo-no-sound")))
    }
    fn read_queue(&self, _start: usize, _count: usize) -> R<QueuePage> {
        Ok(QueuePage::default())
    }
    fn current_track(&self) -> R<Option<usize>> {
        Ok(None)
    }
    fn remove_tracks(&self, _first: usize, _count: usize, _update_id: u64) -> R<()> {
        Err(no(msg!("demo-no-sound")))
    }
    fn move_tracks(&self, _first: usize, _count: usize, _before: usize, _update_id: u64) -> R<()> {
        Err(no(msg!("demo-no-sound")))
    }
    fn play_track(&self, _number: usize) -> R<()> {
        Err(no(msg!("demo-no-sound")))
    }
    fn save_queue(&self, _name: &str) -> R<()> {
        Err(no(msg!("demo-no-sound")))
    }
    fn add_media_to_queue(&self, _items: &[Media]) -> R<()> {
        Err(no(msg!("demo-no-sound")))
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

/// The speaker's notices, in the demo: none ever come, so a window reading on a timer is all that runs.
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

/// The demo's memory for undo steps and profiles, shared the same way.
pub fn shared_store() -> Arc<MemoryStore> {
    static STORE: OnceLock<Arc<MemoryStore>> = OnceLock::new();
    STORE.get_or_init(|| Arc::new(MemoryStore::new())).clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{control, volume};
    use crate::domain::{Setting, Value};

    #[test]
    fn it_has_a_sub_and_no_surround_speakers() {
        let st = DemoSpeaker::new().read().unwrap();
        assert!(st.supports(Setting::Sub) && st.supports(Setting::Height) && st.supports(Setting::Trueplay));
        // what a soundbar with no rear speakers does not have is not offered
        assert!(!st.supports(Setting::SurroundsOn) && !st.supports(Setting::MusicMode) && !st.supports(Setting::Crossover));
        assert!(st.now_is_tv && st.grouped_with.is_empty());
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
        for result in [sp.play_url("http://example.invalid/a.mp3", "a"), sp.next(), sp.seek(Duration::from_secs(3)), sp.join("RINCON_OTHER")] {
            assert!(result.unwrap_err().downcast_ref::<SaidNo>().is_some());
        }
        assert!(sp.add_to_queue(&[]).is_err() && sp.queue_size().unwrap() == 0);
    }

    #[test]
    fn pause_and_play_agree_with_what_is_playing() {
        let sp = DemoSpeaker::new();
        sp.pause().unwrap();
        assert_eq!((sp.transport().unwrap().as_str(), sp.now_playing().unwrap().state), ("PAUSED_PLAYBACK", Play::Paused));
        sp.play().unwrap();
        assert_eq!(sp.now_playing().unwrap().state, Play::Playing);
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
    fn no_notice_ever_comes_and_the_subscription_stays_open() {
        let sub = DemoEvents.subscribe(&[EventService::Transport], &AtomicBool::new(false)).unwrap();
        assert_eq!(sub.changes().try_recv(), Err(std::sync::mpsc::TryRecvError::Empty));
    }

    #[test]
    fn what_it_says_comes_from_the_language_file() {
        crate::i18n::tests::in_language("xx", || {
            let sp = DemoSpeaker::new();
            assert!(sp.player().room.starts_with("xx: "), "{}", sp.player().room);
            let e = sp.write(Setting::SurroundsOn, Value::On(true)).unwrap_err().to_string();
            assert!(e.starts_with("xx: "), "{e}");
            assert!(sp.next().unwrap_err().to_string().starts_with("xx: "));
        });
    }

    #[test]
    fn the_doors_are_open_until_a_run_enters_the_demo() {
        // this test process never enters the demo (tests/demo.rs does, in its own process)
        assert!(!active());
        assert!(refuse().is_ok());
    }
}
