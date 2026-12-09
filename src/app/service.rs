//! The background service: one process that starts when a person signs in and keeps the rules, the volume ceilings,
//! the soft alarms and the history going while no window or terminal is open.
//!
//! It is the same loops the window and the commands run (the rules and the ceilings of `auto`, the climb of
//! `alarm soft`, the recorder of `history record`), put together for every room and kept alive. It opens no port and
//! serves no page: it is reached through the room locks and the files in the settings folder, which exist already.
//!
//! One owner per room. The service takes a room's lock for as long as it has something to do there, the way the
//! window's loops do, so a second loop in the window or a terminal is turned away with a message that names the
//! service. A job that needs the room for a while (a fade, an announcement, the climb of a soft alarm) asks for it,
//! and the loop lets go and takes it back. A job that cannot be asked (a measurement, a blind test, a restore,
//! a move) is turned away with the same message, and `service pause` gives the rooms back for a while.
//!
//! Rules and ceilings run for the room the person picked last (`remembered`: a rule has no room of its own), the
//! ceilings of the other rooms run on their own, and a soft climb and the history run for every room of the house.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use super::auto::{Handle, Wake, Wall};
use super::fade::Pace;
use super::history::Recorder;
use super::ports::{Device, LockOutcome, Store};
use super::recover::{unix_now, Told};
use super::{ceiling, soft};
use crate::domain::now::clean_text;
use crate::domain::Player;
use crate::i18n::msg;
use crate::R;

/// The name of the service's lock, next to the rooms' locks. It can't be a room's unit id.
pub const LOCK: &str = "service";

/// The command the login item starts.
pub const RUN: &str = "sonostune service run";

/// The command that pauses it, named in the messages that turn a job away from a room it holds.
pub const PAUSE: &str = "sonostune service pause";

/// How long a pause lasts when no length is given, in minutes.
pub const PAUSE_MINUTES: u64 = 30;

/// How long a pause may last at most, in minutes (a day: longer is a forgotten pause).
pub const PAUSE_MOST: u64 = 24 * 60;

/// How long the service looks again at what there is to do.
pub const EVERY: Duration = Duration::from_secs(5);

/// How long a loop that was turned away (a window or a terminal has the room) waits before the service asks again.
pub const RETRY: Duration = Duration::from_secs(60);

/// How long the service waits, when it ends, for the loops to put the sound back.
const END_WAIT: Duration = Duration::from_secs(20);

/// Is the login item there, and is it this program that it starts?
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Installed {
    /// There is none.
    No,
    /// There is one, and it starts this copy of sonostune.
    Yes,
    /// There is one, and it starts a copy that is somewhere else (the app was moved) or that is gone.
    Stale,
}

/// What each system keeps to start the service at sign-in. The real ones are in `adapters::login_item`.
pub trait LoginItem: Send + Sync {
    /// Is it there, and does it start `exe`?
    fn check(&self, exe: &Path) -> R<Installed>;
    /// Make it, or replace what is there, so it starts `exe`, and start the service now. Needs no admin rights.
    fn install(&self, exe: &Path) -> R<()>;
    /// Stop the service and take it away. Not being there is not an error.
    fn remove(&self) -> R<()>;
}

/// Install the login item. Twice gives the same: a login item that starts another copy is pointed at this one.
pub fn install(item: &dyn LoginItem, exe: &Path) -> R<String> {
    let command = "sonostune service remove";
    match item.check(exe)? {
        Installed::Yes => Ok(msg!("service-install-already", command = command)),
        Installed::Stale => {
            item.install(exe)?;
            Ok(msg!("service-install-moved", command = command))
        }
        Installed::No => {
            item.install(exe)?;
            Ok(msg!("service-install-done", command = command))
        }
    }
}

/// Take the login item away, and a pause with it. Taking away what is not there says so and is not an error.
pub fn remove(item: &dyn LoginItem, store: &dyn Store, exe: &Path) -> R<String> {
    if item.check(exe)? == Installed::No {
        return Ok(msg!("service-remove-none"));
    }
    item.remove()?;
    // a pause belongs to the service: nothing of it is left. A store with nowhere to keep it has none to take away.
    let _ = store.set_service_pause(None);
    Ok(msg!("service-remove-done", command = "sonostune service install"))
}

/// Does a service run on this computer now (a login item, or one started by hand)? A look at its lock.
pub fn running(store: &dyn Store) -> bool {
    match store.lock_raw(LOCK) {
        Ok(LockOutcome::Got(lock)) => {
            drop(lock);
            false
        }
        Ok(_) => true,
        // a lock that can't be looked at says nothing about a service: it is not claimed to run
        Err(_) => false,
    }
}

/// How many whole minutes of a pause are left (rounded up), if one is on.
pub fn paused_minutes(store: &dyn Store, now: u64) -> Option<u64> {
    store.service_pause_until().filter(|&until| until > now).map(|until| (until - now).div_ceil(60))
}

/// What `service status` knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    pub installed: Installed,
    pub running: bool,
    /// Minutes of a pause that are left.
    pub paused: Option<u64>,
}

pub fn status(item: &dyn LoginItem, store: &dyn Store, exe: &Path, now: u64) -> R<Status> {
    Ok(Status { installed: item.check(exe)?, running: running(store), paused: paused_minutes(store, now) })
}

impl Status {
    /// What it is doing, in whole sentences.
    pub fn text(&self) -> String {
        let install = "sonostune service install";
        let mut said = match (self.running, self.installed) {
            (true, Installed::No) => msg!("service-status-by-hand", command = install),
            (true, Installed::Stale) => msg!("service-status-running-moved", command = install),
            (true, Installed::Yes) => msg!("service-status-running"),
            (false, Installed::Yes) => msg!("service-status-off"),
            (false, Installed::Stale) => msg!("service-status-moved", command = install),
            (false, Installed::No) => msg!("service-status-none", command = install),
        };
        if let Some(minutes) = self.paused {
            said = format!("{said} {}", msg!("service-status-paused", minutes = (minutes as i64), command = "sonostune service resume"));
        }
        said
    }
}

/// One line for the window: does it run, and if not, what that means.
pub fn window_line(running: bool) -> String {
    if running {
        msg!("service-window-running")
    } else {
        msg!("service-window-off", command = "sonostune service install")
    }
}

/// Pause the service for `minutes`: its loops put the sound back and give the rooms up, then it takes them again.
pub fn pause(store: &dyn Store, minutes: u64, now: u64) -> R<String> {
    if minutes == 0 || minutes > PAUSE_MOST {
        return Err(msg!("service-pause-length", most = (PAUSE_MOST as i64)).into());
    }
    store.set_service_pause(Some(now + minutes * 60))?;
    Ok(msg!("service-pause-done", minutes = (minutes as i64), command = "sonostune service resume"))
}

/// End a pause now.
pub fn resume(store: &dyn Store, now: u64) -> R<String> {
    let was = paused_minutes(store, now).is_some();
    store.set_service_pause(None)?;
    Ok(if was { msg!("service-resume-done") } else { msg!("service-resume-none") })
}

/// What a loop or a command is told when the service already looks after a room: no second loop is started.
pub fn keeps_room(room: &str) -> String {
    msg!("service-keeps-room", room = room, command = PAUSE)
}

/// Take the service's lock: one service at a time. The lock goes when the process ends, however it ends.
pub fn take_lock(store: &dyn Store) -> R<Box<dyn Send>> {
    match store.lock_raw(LOCK)? {
        LockOutcome::Got(lock) => Ok(lock),
        _ => Err(msg!("service-already-running").into()),
    }
}

/// What the service needs from the outside, for each room.
pub trait Make: Send + Sync {
    /// The speaker of a room (one is made for a room and shared by its loops).
    fn speaker(&self, room: &Player) -> Arc<dyn Device>;
    /// Something that wakes the rules' loop when the room says something changed (or just waits).
    fn wake(&self, room: &Player) -> Box<dyn Wake + Send>;
    /// How a climb waits between two steps. It gives up (false) when `stop` is set.
    fn pace(&self, stop: Arc<AtomicBool>) -> Box<dyn Pace + Send + Sync>;
    /// The start of the addresses of our own file server for this room, so the history leaves those songs out.
    fn ours(&self, _room: &Player) -> Option<String> {
        None
    }
}

/// A thread that ends when `stop` is set, and that is not started again after it fell over.
struct Worker {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
    /// It ended because it panicked.
    fell: Arc<AtomicBool>,
}

impl Worker {
    /// `fell` is called when the work panicked.
    fn start(work: impl FnOnce(&Arc<AtomicBool>) + Send + 'static, on_fall: impl FnOnce() + Send + 'static) -> Worker {
        let stop = Arc::new(AtomicBool::new(false));
        let fell = Arc::new(AtomicBool::new(false));
        let (flag, fall) = (stop.clone(), fell.clone());
        let join = thread::spawn(move || {
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&flag))).is_err() {
                fall.store(true, Ordering::SeqCst);
                on_fall();
            }
        });
        Worker { stop, join: Some(join), fell }
    }

    fn alive(&self) -> bool {
        self.join.as_ref().is_some_and(|j| !j.is_finished())
    }

    fn fell(&self) -> bool {
        self.fell.load(Ordering::SeqCst)
    }

    fn end(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.end();
    }
}

/// Wait up to `d`, and less when `stop` is set. True while not stopped.
fn nap(stop: &AtomicBool, d: Duration) -> bool {
    let end = Instant::now() + d;
    while !stop.load(Ordering::SeqCst) {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return true;
        }
        thread::sleep(left.min(Duration::from_millis(25)));
    }
    false
}

type Say = Arc<dyn Fn(&str) + Send + Sync>;

/// A wake-up that is made the first time it is used, on the thread of the loop that uses it: subscribing to a speaker
/// can wait a while, and the supervisor must not.
pub struct Late {
    make: Option<Box<dyn FnOnce() -> Box<dyn Wake + Send> + Send>>,
    made: Option<Box<dyn Wake + Send>>,
}

impl Late {
    pub fn new(make: impl FnOnce() -> Box<dyn Wake + Send> + Send + 'static) -> Late {
        Late { make: Some(Box::new(make)), made: None }
    }

    fn get(&mut self) -> &mut Box<dyn Wake + Send> {
        if self.made.is_none() {
            let make = self.make.take();
            self.made = make.map(|m| m());
        }
        self.made.as_mut().expect("made on first use")
    }
}

impl Wake for Late {
    fn wait(&mut self, max: Duration) -> bool {
        self.get().wait(max)
    }
    fn every(&self, fast: Duration) -> Duration {
        self.made.as_ref().map_or(fast, |w| w.every(fast))
    }
    fn note(&mut self) -> Option<String> {
        self.get().note()
    }
}

/// A pace that sleeps in short slices and gives up when its flag is set (the real wait of a climb).
pub struct OwnedWaiting(pub Arc<AtomicBool>);

impl Pace for OwnedWaiting {
    fn wait(&self, d: Duration) -> bool {
        super::fade::Waiting(&self.0).wait(d)
    }
    fn settle(&self) {
        super::fade::Waiting(&self.0).settle()
    }
}

/// What runs for one room.
struct Room {
    player: Player,
    sp: Arc<dyn Device>,
    /// The rules and the ceilings of the room.
    rules: Option<Handle>,
    /// When the rules' loop may be started again after it was turned away or ended.
    retry_at: Option<Instant>,
    soft: Option<Worker>,
    history: Option<Worker>,
}

/// The supervisor: looks at what there is to do for each room, starts what is missing and stops what is not wanted.
pub struct Service {
    store: Arc<dyn Store>,
    wall: Arc<dyn Wall>,
    make: Arc<dyn Make>,
    say: Say,
    rooms: BTreeMap<String, Room>,
    /// How long between two looks, and how long a loop that was turned away waits.
    every: Duration,
    retry: Duration,
    /// What was said about the rooms that are not known, so it is said once.
    told_empty: bool,
    paused: bool,
}

impl Service {
    pub fn new(store: Arc<dyn Store>, wall: Arc<dyn Wall>, make: Arc<dyn Make>, say: Say) -> Service {
        Service { store, wall, make, say, rooms: BTreeMap::new(), every: EVERY, retry: RETRY, told_empty: false, paused: false }
    }

    /// The same, with its own pace (for a test).
    pub fn with_pace(mut self, every: Duration, retry: Duration) -> Service {
        self.every = every;
        self.retry = retry;
        self
    }

    /// Look and act until `stop` is set, then give every room back with the sound put back.
    pub fn run(&mut self, stop: &AtomicBool) {
        while !stop.load(Ordering::SeqCst) {
            self.pass();
            if !nap(stop, self.every) {
                break;
            }
        }
        self.end();
    }

    /// Stop everything at once and wait (not for ever) until the sound is back in every room.
    pub fn end(&mut self) {
        let mut ending: Vec<Receiver<()>> = Vec::new();
        for room in self.rooms.values_mut() {
            if let Some(h) = room.rules.take() {
                ending.push(h.release());
            }
            for w in [&room.soft, &room.history].into_iter().flatten() {
                w.stop.store(true, Ordering::SeqCst);
            }
        }
        let until = Instant::now() + END_WAIT;
        for rx in ending {
            let _ = rx.recv_timeout(until.saturating_duration_since(Instant::now()));
        }
        self.rooms.clear();
    }

    /// Is a pause on? Said by the last pass.
    pub fn paused(&self) -> bool {
        self.paused
    }

    /// The rooms that have something running now (for a test and for the status).
    pub fn rooms(&self) -> usize {
        self.rooms.len()
    }

    /// One look.
    pub fn pass(&mut self) {
        let store = self.store.clone();
        self.paused = paused_minutes(&*store, unix_now()).is_some();
        let house = store.remembered_house();
        if house.is_empty() {
            if !std::mem::replace(&mut self.told_empty, true) {
                (self.say)(&msg!("service-no-rooms"));
            }
        } else {
            self.told_empty = false;
        }
        // a room that left the house, or answers at another address now, is forgotten: its loops end, and the sound is put back
        let keep: Vec<(&str, &str)> = house.iter().map(|p| (p.uuid.as_str(), p.address.as_str())).collect();
        self.rooms.retain(|uuid, r| keep.contains(&(uuid.as_str(), r.player.address.as_str())));
        let picked = store.remembered().map(|p| p.uuid);
        let ceilings = ceiling::all(&*store);
        let rules_wanted = store.load_auto().map(|f| f.on && !f.rules.is_empty());
        for p in &house {
            let make = self.make.clone();
            let room = self.rooms.entry(p.uuid.clone()).or_insert_with(|| Room { player: p.clone(), sp: make.speaker(p), rules: None, retry_at: None, soft: None, history: None });
            let name = clean_text(&p.room);
            // the rules and the ceilings
            let mine = picked.as_deref() == Some(p.uuid.as_str());
            let want = !self.paused
                && match (&ceilings, &rules_wanted) {
                    (Ok(list), rules) => list.iter().any(|c| c.uuid == p.uuid) || (mine && *rules.as_ref().unwrap_or(&false)),
                    // the files can't be read now: what runs keeps running, and nothing new is started
                    (Err(_), _) => room.rules.is_some(),
                };
            if room.rules.as_ref().is_some_and(|h| h.refused() || h.is_done()) {
                room.rules = None;
                room.retry_at = Some(Instant::now() + self.retry);
            }
            if want {
                if room.rules.is_none() && room.retry_at.is_none_or(|t| Instant::now() >= t) {
                    let (say, room_name) = (self.say.clone(), name.clone());
                    let said: Box<dyn FnMut(Told) + Send> = Box::new(move |t| say(&msg!("service-room-said", room = room_name.as_str(), said = t.text())));
                    room.rules = Some(Handle::start(room.sp.clone(), store.clone(), make.wake(p), self.wall.clone(), said, None));
                }
            } else if let Some(h) = room.rules.take() {
                // the sound is put back before the room is let go
                drop(h);
            }
            // the climb of the soft alarms, and the history: for every room
            if room.soft.as_ref().is_none_or(|w| !w.alive() && !w.fell()) {
                let (sp, st, say, room_name) = (room.sp.clone(), store.clone(), self.say.clone(), name.clone());
                let (pace, every) = (make.clone(), self.every);
                let (fall, fall_room) = (say.clone(), room_name.clone());
                room.soft = Some(Worker::start(
                    move |stop| {
                        let pace = pace.pace(stop.clone());
                        climb(&*sp, &*st, stop, &*pace, every, &|s| say(&msg!("service-room-said", room = room_name.as_str(), said = s)));
                    },
                    move || fall(&msg!("service-worker-fell", room = fall_room.as_str())),
                ));
            }
            if room.history.as_ref().is_none_or(|w| !w.alive() && !w.fell()) {
                let (sp, st, say, room_name) = (room.sp.clone(), store.clone(), self.say.clone(), name.clone());
                let (ours, every) = (make.ours(p), self.every);
                let (fall, fall_room) = (say.clone(), room_name.clone());
                room.history = Some(Worker::start(
                    move |stop| record(&*sp, &*st, stop, every, ours.as_deref(), &|s| say(&msg!("service-room-said", room = room_name.as_str(), said = s))),
                    move || fall(&msg!("service-worker-fell", room = fall_room.as_str())),
                ));
            }
        }
    }
}

/// Bring a room's soft alarms up when they ring, until `stop`. A room with no soft alarm is not asked anything.
fn climb(sp: &dyn Device, store: &dyn Store, stop: &AtomicBool, pace: &dyn Pace, every: Duration, say: &dyn Fn(&str)) {
    let mut watch = soft::Watch::default();
    let room = sp.player().uuid.clone();
    let mut unreadable = false;
    while !stop.load(Ordering::SeqCst) {
        match store.load_soft() {
            // a list that can't be read is said once, not at every look, and again if it comes back and breaks again
            Err(e) => {
                if !std::mem::replace(&mut unreadable, true) {
                    say(&msg!("soft-log-cant-read", why = e.to_string()));
                }
            }
            Ok(list) => {
                unreadable = false;
                if list.iter().any(|s| s.room == room) {
                    soft::step(sp, sp, store, &mut watch, pace, &mut |l| say(l));
                }
            }
        }
        if !pace.wait(every) {
            return;
        }
    }
}

/// Keep what a room plays in the history while it is switched on, until `stop`. Only the words of the track: never the
/// address of what plays, and never the text of a notice.
fn record(sp: &dyn Device, store: &dyn Store, stop: &AtomicBool, every: Duration, ours: Option<&str>, say: &dyn Fn(&str)) {
    let (mut recorder, mut failed) = (Recorder::new(), false);
    loop {
        if store.history_enabled() {
            match recorder.observe_speaker(store, sp, ours, unix_now()) {
                Ok(_) => failed = false,
                // said once, until a song is kept again
                Err(e) if !std::mem::replace(&mut failed, true) => say(&e.to_string()),
                Err(_) => {}
            }
        }
        if !nap(stop, every) {
            return;
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::auto::Wake;
    use crate::app::fakes::{FakeSpeaker, FakeWake, FixedWall, MemStore};
    use crate::domain::alarm::{Recurrence, SpeakerTime, TimeOfDay};
    use crate::domain::auto::{AutoFile, Rule};
    use crate::domain::ceiling::Ceiling;
    use crate::domain::{AudioFormat, NowPlaying, Play, Source};
    use std::sync::atomic::AtomicUsize;
    use std::sync::Mutex;

    /// The speakers of the test, by unit id, and how many times a climb waited.
    struct Fakes {
        speakers: BTreeMap<String, Arc<FakeSpeaker>>,
        waits: Arc<AtomicUsize>,
    }

    /// Waits for nothing but a moment, and counts.
    struct Counting(Arc<AtomicUsize>, Arc<AtomicBool>);

    impl Pace for Counting {
        fn wait(&self, _: Duration) -> bool {
            self.0.fetch_add(1, Ordering::SeqCst);
            thread::sleep(Duration::from_millis(1));
            !self.1.load(Ordering::SeqCst)
        }
    }

    impl Make for Fakes {
        fn speaker(&self, room: &Player) -> Arc<dyn Device> {
            self.speakers[&room.uuid].clone()
        }
        fn wake(&self, _: &Player) -> Box<dyn Wake + Send> {
            Box::new(FakeWake::default())
        }
        fn pace(&self, stop: Arc<AtomicBool>) -> Box<dyn Pace + Send + Sync> {
            Box::new(Counting(self.waits.clone(), stop))
        }
    }

    struct Rig {
        store: Arc<MemStore>,
        waits: Arc<AtomicUsize>,
        said: Arc<Mutex<Vec<String>>>,
        service: Service,
    }

    fn den() -> Player {
        Player::new("192.0.2.60", "RINCON_DEN", "Den")
    }

    /// A house of these rooms, the first one picked, nothing running yet.
    fn rig(rooms: &[(Player, Arc<FakeSpeaker>)]) -> Rig {
        let store = Arc::new(MemStore::default());
        store.remember(&rooms[0].0);
        let players: Vec<Player> = rooms.iter().map(|(p, _)| p.clone()).collect();
        store.remember_house(&players);
        let waits = Arc::new(AtomicUsize::new(0));
        let make = Fakes { speakers: rooms.iter().map(|(p, sp)| (p.uuid.clone(), sp.clone())).collect(), waits: waits.clone() };
        let said = Arc::new(Mutex::new(Vec::new()));
        let lines = said.clone();
        let say: Say = Arc::new(move |s: &str| lines.lock().unwrap().push(s.to_string()));
        let service = Service::new(store.clone(), Arc::new(FixedWall::at(12 * 60)), Arc::new(make), say).with_pace(Duration::from_millis(5), Duration::from_millis(20));
        Rig { store, waits, said, service }
    }

    fn one() -> (Rig, Arc<FakeSpeaker>) {
        let sp = Arc::new(FakeSpeaker::with_player(den()));
        (rig(&[(den(), sp.clone())]), sp)
    }

    /// Wait (not for ever) until the test's condition holds.
    fn eventually(what: &str, mut f: impl FnMut() -> bool) {
        let until = Instant::now() + Duration::from_secs(10);
        while !f() {
            assert!(Instant::now() < until, "gave up waiting until {what}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn tv_rule(store: &MemStore) {
        store.save_auto(&AutoFile { on: true, rules: vec![Rule::parse_line("tv late").unwrap()], unread: vec![] }).unwrap();
    }

    fn ceiling_of(store: &MemStore, room: &Player, level: i64) {
        let mut list = store.load_ceilings().unwrap();
        list.push(Ceiling { uuid: room.uuid.clone(), room: room.room.clone(), level });
        store.save_ceilings(&list).unwrap();
    }

    #[test]
    fn a_rule_switches_a_profile_with_no_window_and_the_sound_comes_back_when_it_ends() {
        let (mut r, sp) = one();
        sp.edit(|s| s.format = AudioFormat(59)); // the TV sends Atmos
        tv_rule(&r.store);
        r.service.pass();
        eventually("the rule switched the profile", || sp.state().night);
        assert!(sp.state().speech != crate::domain::Speech::Off);
        r.service.end();
        assert!(!sp.state().night, "the sound is put back on the way out");
        assert_eq!(r.store.note_count(), 0, "and no note is left");
    }

    #[test]
    fn the_rules_stay_off_while_the_switch_is_off_and_come_when_it_is_turned_on() {
        let (mut r, sp) = one();
        sp.edit(|s| s.format = AudioFormat(59));
        r.store.save_auto(&AutoFile { on: false, rules: vec![Rule::parse_line("tv late").unwrap()], unread: vec![] }).unwrap();
        r.service.pass();
        thread::sleep(Duration::from_millis(100));
        assert!(!sp.state().night, "off is off");
        tv_rule(&r.store);
        r.service.pass();
        eventually("the rule switched the profile", || sp.state().night);
        r.service.end();
    }

    #[test]
    fn a_ceiling_pulls_a_volume_back_in_every_room_that_has_one_not_only_the_picked_room() {
        let den_sp = Arc::new(FakeSpeaker::with_player(den()));
        let kitchen = Player::new("192.0.2.61", "RINCON_KITCHEN", "Kitchen");
        let kitchen_sp = Arc::new(FakeSpeaker::with_player(kitchen.clone()));
        den_sp.edit(|s| s.volume = 50);
        kitchen_sp.edit(|s| s.volume = 50);
        let mut r = rig(&[(den(), den_sp.clone()), (kitchen.clone(), kitchen_sp.clone())]);
        ceiling_of(&r.store, &kitchen, 20);
        r.service.pass();
        eventually("the kitchen came down", || kitchen_sp.state().volume <= 20);
        assert_eq!(den_sp.state().volume, 50, "a room with no ceiling is left alone");
        assert!(den_sp.writes().is_empty(), "and is not even written to");
        r.service.end();
    }

    #[test]
    fn a_soft_alarm_climbs_while_a_ceiling_loop_holds_the_room_and_makes_room_for_it() {
        let (mut r, sp) = one();
        // the alarm is kept at its start volume; the clock says it rang a minute ago
        sp.edit(|s| s.volume = 10);
        sp.set_now(NowPlaying { state: Play::Stopped, ..Default::default() });
        sp.set_clock(Some(SpeakerTime::weekday_at(2, TimeOfDay { hour: 7, minute: 1 })));
        soft::add(&*sp, &*r.store, &den(), TimeOfDay { hour: 7, minute: 0 }, &Recurrence::Daily, 30, None, Duration::from_secs(600)).unwrap();
        ceiling_of(&r.store, &den(), 40);
        r.service.pass();
        // the climb has looked at the quiet room before the music starts: music that already plays is never taken for an alarm
        eventually("the climb looked", || r.waits.load(Ordering::SeqCst) >= 3);
        sp.set_now(NowPlaying { state: Play::Playing, ..Default::default() });
        eventually("the alarm climbed to its volume", || sp.state().volume == 30);
        assert!(sp.volumes_written().iter().all(|v| *v <= 30), "never past the target: {:?}", sp.volumes_written());
        r.service.end();
        assert_eq!(r.store.note_count(), 0);
    }

    #[test]
    fn the_history_keeps_what_plays_only_while_it_is_on() {
        let (mut r, sp) = one();
        sp.set_now(NowPlaying { title: "Song".into(), artist: "Band".into(), state: Play::Playing, ..Default::default() }.with_source(Source::Queue));
        r.service.pass();
        thread::sleep(Duration::from_millis(80));
        assert!(r.store.load_history().unwrap().is_empty(), "off until it is turned on");
        r.store.set_history_enabled(true).unwrap();
        eventually("the song was kept", || r.store.load_history().unwrap().len() == 1);
        thread::sleep(Duration::from_millis(60));
        assert_eq!(r.store.load_history().unwrap().len(), 1, "the same song is kept once");
        r.service.end();
    }

    #[test]
    fn a_pause_gives_the_room_back_with_the_sound_and_the_end_of_it_takes_the_room_again() {
        let (mut r, sp) = one();
        sp.edit(|s| s.format = AudioFormat(59));
        tv_rule(&r.store);
        r.service.pass();
        eventually("the rule switched", || sp.state().night);
        pause(&*r.store, 5, unix_now()).unwrap();
        r.service.pass();
        assert!(r.service.paused());
        assert!(!sp.state().night, "the sound is back before the room is let go");
        let held = r.store.lock_auto(&den().uuid).unwrap().got();
        assert!(held.is_some(), "a measurement can take the room now");
        drop(held);
        resume(&*r.store, unix_now()).unwrap();
        r.service.pass();
        eventually("the rule switched again", || sp.state().night);
        r.service.end();
    }

    #[test]
    fn a_room_that_something_else_holds_is_not_taken_and_not_nagged_about_every_look() {
        let (mut r, sp) = one();
        sp.edit(|s| s.format = AudioFormat(59));
        tv_rule(&r.store);
        r.store.foreign.lock().unwrap().push(den().uuid);
        for _ in 0..4 {
            r.service.pass();
            thread::sleep(Duration::from_millis(30));
        }
        assert!(!sp.state().night && sp.writes().is_empty(), "nothing is written to a room another sonostune looks after");
        let told = r.said.lock().unwrap().iter().filter(|l| l.contains("already looking after")).count();
        assert!(told <= 4, "{told}");
        r.store.foreign.lock().unwrap().clear();
        eventually("the service took the room once it was free", || {
            r.service.pass();
            sp.state().night
        });
        r.service.end();
    }

    #[test]
    fn a_room_that_leaves_the_house_is_let_go_with_the_sound_put_back() {
        let den_sp = Arc::new(FakeSpeaker::with_player(den()));
        let kitchen = Player::new("192.0.2.61", "RINCON_KITCHEN", "Kitchen");
        let kitchen_sp = Arc::new(FakeSpeaker::with_player(kitchen.clone()));
        den_sp.edit(|s| s.format = AudioFormat(59));
        let mut r = rig(&[(den(), den_sp.clone()), (kitchen.clone(), kitchen_sp)]);
        tv_rule(&r.store);
        r.service.pass();
        eventually("the rule switched", || den_sp.state().night);
        assert_eq!(r.service.rooms(), 2);
        r.store.remember_house(&[kitchen]);
        r.service.pass();
        assert_eq!(r.service.rooms(), 1);
        assert!(!den_sp.state().night, "dropping the room put the sound back");
        r.service.end();
    }

    #[test]
    fn a_service_that_knows_no_rooms_says_so_once_and_does_nothing() {
        let said = Arc::new(Mutex::new(Vec::new()));
        let lines = said.clone();
        let say: Say = Arc::new(move |s: &str| lines.lock().unwrap().push(s.to_string()));
        let make = Fakes { speakers: BTreeMap::new(), waits: Arc::new(AtomicUsize::new(0)) };
        let mut service = Service::new(Arc::new(MemStore::default()), Arc::new(FixedWall::at(0)), Arc::new(make), say);
        service.pass();
        service.pass();
        assert_eq!(service.rooms(), 0);
        let said = said.lock().unwrap();
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("does not know your speakers yet"), "{said:?}");
    }

    #[test]
    fn a_worker_that_panics_is_said_once_and_not_started_again_and_the_rest_goes_on() {
        let told = Arc::new(AtomicUsize::new(0));
        let t = told.clone();
        let w = Worker::start(|_| panic!("boom"), move || {
            t.fetch_add(1, Ordering::SeqCst);
        });
        eventually("it fell", || w.fell());
        assert_eq!((told.load(Ordering::SeqCst), w.alive()), (1, false));
    }

    #[test]
    fn a_late_wake_is_made_on_first_use_and_not_before() {
        let made = Arc::new(AtomicUsize::new(0));
        let m = made.clone();
        let mut late = Late::new(move || {
            m.fetch_add(1, Ordering::SeqCst);
            Box::new(FakeWake::default())
        });
        assert_eq!(made.load(Ordering::SeqCst), 0);
        assert_eq!(late.every(Duration::from_secs(2)), Duration::from_secs(2));
        assert!(late.wait(Duration::from_millis(1)));
        assert!(late.wait(Duration::from_millis(1)));
        assert_eq!(made.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn only_one_service_runs_and_the_lock_goes_with_it() {
        let store = MemStore::default();
        assert!(!running(&store));
        let lock = take_lock(&store).unwrap();
        assert!(running(&store));
        let e = take_lock(&store).err().unwrap().to_string();
        assert!(e.contains("already running"), "{e}");
        drop(lock);
        assert!(!running(&store));
    }

    #[test]
    fn the_window_line_says_whether_it_runs() {
        let store = MemStore::default();
        let off = window_line(running(&store));
        assert!(off.contains("is off") && off.contains("sonostune service install"), "{off}");
        let _lock = take_lock(&store).unwrap();
        let on = window_line(running(&store));
        assert!(on.contains("The background service runs"), "{on}");
    }

    /// A login item in memory.
    struct Item(Mutex<Option<String>>);

    impl LoginItem for Item {
        fn check(&self, exe: &Path) -> R<Installed> {
            Ok(match &*self.0.lock().unwrap() {
                None => Installed::No,
                Some(p) if *p == exe.to_string_lossy() => Installed::Yes,
                Some(_) => Installed::Stale,
            })
        }
        fn install(&self, exe: &Path) -> R<()> {
            *self.0.lock().unwrap() = Some(exe.to_string_lossy().into_owned());
            Ok(())
        }
        fn remove(&self) -> R<()> {
            *self.0.lock().unwrap() = None;
            Ok(())
        }
    }

    #[test]
    fn install_and_remove_can_be_done_twice_and_say_what_happened() {
        let item = Item(Mutex::new(None));
        let store = MemStore::default();
        let exe = Path::new("/a/sonostune");
        assert!(install(&item, exe).unwrap().contains("installed and running"));
        assert!(install(&item, exe).unwrap().contains("already installed"));
        assert!(install(&item, Path::new("/b/sonostune")).unwrap().contains("another copy"));
        assert_eq!(item.check(Path::new("/b/sonostune")).unwrap(), Installed::Yes);
        pause(&store, 10, 1000).unwrap();
        let removed = remove(&item, &store, Path::new("/b/sonostune")).unwrap();
        assert!(removed.contains("stopped and removed") && removed.contains("sonostune service install"), "{removed}");
        assert_eq!(store.service_pause_until(), None, "the pause goes with it");
        assert!(remove(&item, &store, exe).unwrap().contains("not installed"));
    }

    #[test]
    fn the_status_says_what_it_does_in_every_state() {
        let say = |installed, running, paused| Status { installed, running, paused }.text();
        assert!(say(Installed::No, false, None).contains("not installed") && say(Installed::No, false, None).contains("sonostune service install"));
        assert!(say(Installed::Yes, false, None).contains("not running right now"));
        assert!(say(Installed::Yes, true, None).starts_with("The background service is running."));
        assert!(say(Installed::No, true, None).contains("started by hand"));
        assert!(say(Installed::Stale, false, None).contains("another copy"));
        assert!(say(Installed::Yes, true, Some(1)).contains("paused for one more minute"));
        assert!(say(Installed::Yes, true, Some(7)).contains("paused for 7 more minutes") && say(Installed::Yes, true, Some(7)).contains("sonostune service resume"));
    }

    #[test]
    fn a_pause_has_a_length_and_ends_when_asked() {
        let store = MemStore::default();
        for bad in [0, PAUSE_MOST + 1] {
            assert!(pause(&store, bad, 100).unwrap_err().to_string().contains("1 to 1440"), "{bad}");
        }
        assert_eq!(store.service_pause_until(), None);
        pause(&store, 30, 1000).unwrap();
        assert_eq!(paused_minutes(&store, 1000), Some(30));
        assert_eq!(paused_minutes(&store, 1000 + 1790), Some(1), "rounded up");
        assert_eq!(paused_minutes(&store, 1000 + 1800), None, "over");
        assert!(resume(&store, 1000).unwrap().contains("pause is over"));
        assert!(resume(&store, 1000).unwrap().contains("was not paused"));
    }

    #[test]
    fn the_message_for_a_busy_room_names_the_service_and_the_way_to_pause_it() {
        let said = keeps_room("Den");
        assert!(said.contains("already looks after Den") && said.contains("sonostune service pause"), "{said}");
    }
}
