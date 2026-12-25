//! The background service: one process that starts when a person signs in and keeps the rules, the volume ceilings,
//! the soft alarms and the history going while no window or terminal is open.
//!
//! It is the same loops the window and the commands run (the rules and the ceilings of `auto`, the climb of
//! `alarm soft`, the recorder of `history record`), put together for every room and kept alive. It opens no port and
//! serves no page: it is reached through the room locks and the files in the settings folder, which exist already.
//!
//! One owner per room. The service takes a room's lock for as long as it has something to do there, the way the
//! window's loops do. A job that can borrow the room (a fade, an announcement, the climb of a soft alarm) asks the loop,
//! which lets go and takes it back. A job that needs the room as it was (a measurement, a blind test, a restore, a move)
//! asks the service to stand down in that room (`lock_for_job`): the service puts its sound back, lets go, and takes
//! the room again when the job is done. A person never has to type a command for that.
//!
//! Rules and ceilings run for the room the person picked last (`remembered`: a rule has no room of its own), the
//! ceilings of the other rooms run on their own, and a soft climb and the history run for every room of the house.
//! When the service starts it first puts back what a killed run left in every room, whether or not a rule wants it.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use super::auto::{Handle, Wake, Wall};
use super::fade::Pace;
use super::history::Recorder;
use super::guard::{Guarded, CONFIRM_FOR};
use super::ports::{AlarmClock, Device, Identity, LockOutcome, Speaker, Store};
use super::recover::{self, unix_now, Recovery, Told};
use super::{ceiling, soft};
use crate::domain::left::{Left, Why};
use crate::domain::now::clean_text;
use crate::domain::Player;
use crate::i18n::msg;
use crate::R;

/// The name of the service's lock, next to the rooms' locks. It can't be a room's unit id.
pub const LOCK: &str = "service";

/// The command that puts the service in.
pub const INSTALL: &str = "sonostune service install";

/// The command the login item starts.
pub const RUN: &str = "sonostune service run";

/// The command that pauses it, named in the messages that turn a command-line loop away from a room it holds.
pub const PAUSE: &str = "sonostune service pause";

/// How long a pause lasts when no length is given, in minutes.
pub const PAUSE_MINUTES: u64 = 30;

/// How long a pause may last at most, in minutes (a day: longer is a forgotten pause).
pub const PAUSE_MOST: u64 = 24 * 60;

/// How long the service waits between two looks at the speakers of a room (the climb, the history).
pub const EVERY: Duration = Duration::from_secs(5);

/// How often it looks at what there is to do (files only), so a job that asks for a room is answered quickly.
pub const LOOK: Duration = Duration::from_millis(250);

/// How often it reads the settings (the rooms, the rules, the ceilings, a pause) again. Between two readings a look only
/// asks whether a job wants a room, which is a look at a few marker files.
pub const CONFIG_EVERY: Duration = Duration::from_secs(2);

/// How often the service asks a room's address who answers there, while nothing is being changed: a swap is seen within this
/// much, even in a room that is quiet.
pub const CHECK_EVERY: Duration = Duration::from_secs(30);

/// How long the history waits between two looks at a room that plays nothing (or does not answer). A song that starts in
/// the meantime is kept up to this much later.
pub const IDLE: Duration = Duration::from_secs(20);

/// How long a loop that was turned away (a window, a terminal or a job has the room) waits before the service asks again.
/// A refusal is not said, so asking often costs a look at a lock file.
pub const RETRY: Duration = Duration::from_secs(5);

/// How long the service waits, when it ends, for the loops to put the sound back. The login items allow more
/// (`ExitTimeOut` and `TimeoutStopSec`: see `domain::service::STOP_SECONDS`).
/// More than the 40 s a loop waits to get its room back from a job (`lease::PATIENCE`), so a stop that comes while a job
/// has the room lent usually still ends after the sound is put back. The worst case (that wait plus up to
/// `PUT_BACK_WAIT` for the calls that put the sound back) can still be longer: the loop's note stays then, and the next
/// start of the service (or `service remove`, or `sonostune recover`) puts the sound back.
const END_WAIT: Duration = Duration::from_secs(50);

/// How long a job waits for the service to stand down.
/// How long a job waits for the service's marker on a room before it takes the room to be busy with something else.
const SERVING_GRACE: Duration = if cfg!(test) { Duration::from_millis(500) } else { Duration::from_secs(3) };
pub const JOB_WAIT: Duration = if cfg!(test) { Duration::from_secs(5) } else { Duration::from_secs(25) };

/// How long `service remove` waits for the service to end by itself before it stops it the hard way: more than `END_WAIT`.
pub const REMOVE_WAIT: Duration = Duration::from_secs(55);

/// Is the login item there, and is it this program that it starts?
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Installed {
    /// There is none.
    No,
    /// There is one, it starts this copy of sonostune, and the system has it loaded.
    Yes,
    /// There is one for this copy, but the system does not have it loaded (it was unloaded, or never was).
    Unloaded,
    /// There is one, and it starts a copy that is somewhere else (the app was moved) or that is gone.
    Stale,
}

/// What each system keeps to start the service at sign-in. The real ones are in `adapters::login_item`.
pub trait LoginItem: Send + Sync {
    /// Is it there, does it start `exe`, and is it loaded?
    fn check(&self, exe: &Path) -> R<Installed>;
    /// Make it, or replace what is there, so it starts `exe`, and start the service now. Needs no admin rights.
    fn install(&self, exe: &Path) -> R<()>;
    /// Stop the service and take it away. Not being there is not an error.
    fn remove(&self) -> R<()>;
}

/// Install the login item. Twice gives the same: a login item that starts another copy is pointed at this one, and
/// one that is there but not loaded is loaded.
pub fn install(item: &dyn LoginItem, exe: &Path) -> R<String> {
    let command = "sonostune service remove";
    safe_path(exe)?;
    let said = install_item(item, exe, command)?;
    let command = "sonostune service install";
    Ok(match unsteady_place(exe) {
        Some(Unsteady::Volume) => format!("{} {}", crate::i18n::sentence(&said), msg!("service-install-unsteady-volume", command = command)),
        Some(Unsteady::Downloads) => format!("{} {}", crate::i18n::sentence(&said), msg!("service-install-unsteady-downloads", command = command)),
        Some(Unsteady::Build) => format!("{} {}", crate::i18n::sentence(&said), msg!("service-install-unsteady-build", command = command)),
        None => said,
    })
}

/// A path with a line break or another control character can't be written into a login item safely.
pub fn safe_path(exe: &Path) -> R<()> {
    if exe.to_string_lossy().chars().any(char::is_control) {
        return Err(msg!("service-bad-path").into());
    }
    Ok(())
}

/// Where a program sits that can go away.
#[derive(Debug, PartialEq, Eq)]
pub enum Unsteady {
    Volume,
    Downloads,
    Build,
}

/// Is the program somewhere that goes away: a mounted disk image, the Downloads folder or a build folder?
pub fn unsteady_place(exe: &Path) -> Option<Unsteady> {
    // split by hand: a Windows path read on another system is still a path
    let text = exe.to_string_lossy().to_lowercase();
    let parts: Vec<&str> = text.split(['/', '\\']).collect();
    let in_volumes = parts.first().is_some_and(|p| p.is_empty()) && parts.get(1) == Some(&"volumes");
    let in_downloads = parts.contains(&"downloads");
    let in_build = parts.windows(2).any(|w| w[0] == "target" && (w[1] == "debug" || w[1] == "release"));
    if in_volumes {
        Some(Unsteady::Volume)
    } else if in_downloads {
        Some(Unsteady::Downloads)
    } else if in_build {
        Some(Unsteady::Build)
    } else {
        None
    }
}

fn install_item(item: &dyn LoginItem, exe: &Path, command: &str) -> R<String> {
    match item.check(exe)? {
        Installed::Yes => Ok(msg!("service-install-already", command = command)),
        Installed::Unloaded => {
            item.install(exe)?;
            Ok(msg!("service-install-repaired", command = command))
        }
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

/// Take the login item away, and a pause with it. A running service is asked to end first, so every rule's sound is
/// put back by the service itself; one that does not let go within `patience` is stopped the hard way, and then
/// `after_kill` puts back what it left (it gives the lines to say). Taking away what is not there says so and is
/// not an error.
pub fn remove(item: &dyn LoginItem, store: &dyn Store, exe: &Path, patience: Duration, after_kill: &mut dyn FnMut() -> Vec<String>) -> R<String> {
    if item.check(exe)? == Installed::No {
        return Ok(msg!("service-remove-none"));
    }
    let was_running = running(store);
    let mut clean = true;
    if was_running {
        let _ = store.set_service_stop_request(Some(unix_now()));
        let until = Instant::now() + patience;
        while running(store) {
            if Instant::now() >= until {
                clean = false;
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        let _ = store.set_service_stop_request(None);
    }
    let removed = item.remove();
    // a pause belongs to the service: nothing of it is left. A store with nowhere to keep it has none to take away.
    let _ = store.set_service_pause(None);
    // a service that was stopped the hard way left what it left, whether or not the item could be taken away. One that
    // ended by itself is looked after too: a note still there means a loop did not get to put its sound back.
    let mut left = String::new();
    if was_running {
        let lines = after_kill();
        if !clean {
            left = msg!("service-remove-killed");
            if lines.is_empty() {
                left = format!("{left} {}", msg!("service-remove-killed-clean"));
            }
        } else if !lines.is_empty() {
            left = msg!("service-remove-left");
        }
        for line in lines {
            left = format!("{left} {line}");
        }
    }
    match removed {
        Ok(()) => {
            let said = msg!("service-remove-done", command = INSTALL);
            Ok(if left.is_empty() { said } else { format!("{said} {left}") })
        }
        Err(e) if left.is_empty() => Err(e),
        Err(e) => Err(format!("{e} {left}").into()),
    }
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub installed: Installed,
    pub running: bool,
    /// Minutes of a pause that are left.
    pub paused: Option<u64>,
    /// The room the rules follow (the one picked last).
    pub room: Option<String>,
}

pub fn status(item: &dyn LoginItem, store: &dyn Store, exe: &Path, now: u64) -> R<Status> {
    Ok(Status { installed: item.check(exe)?, running: running(store), paused: paused_minutes(store, now), room: rules_room(store) })
}

/// What `service status` says: how it is, then what the service could not put back, and which entries those were.
/// The caller prints it, and only when that worked and a person reads it does it call `seen` with the entries returned here.
pub fn status_text(item: &dyn LoginItem, store: &dyn Store, exe: &Path, now: u64) -> R<(String, Vec<Left>)> {
    let mut said = status(item, store, exe, now)?.text();
    let left = store.load_left();
    if let Some(report) = left_report(&left) {
        said = format!("{said}\n\n{report}");
    }
    Ok((said, left))
}

/// The person has seen these: take them away. An entry the service added since stays.
/// True when they are gone.
pub fn seen(store: &dyn Store, left: &[Left]) -> bool {
    store.clear_left(left)
}

/// The person pressed the button that takes one entry away, in the window. None when it is gone; otherwise what to tell them,
/// and the entry stays (it is shown again).
pub fn got_it(store: &dyn Store, left: &Left) -> Option<String> {
    if seen(store, std::slice::from_ref(left)) { None } else { Some(msg!("service-left-not-cleared")) }
}

/// What the window remembers of a failed Got it: the entry it was about, and what to tell the person.
pub type Failed = Option<(Left, String)>;

/// Keep the failure text only while the entry it was about is still shown. When the entry is gone (the service cleared it, a
/// reload, another window), the text goes too, so it never ends up under an entry nobody pressed. Ask after each reload.
pub fn keep_failure(failed: &mut Failed, shown: &[Left]) {
    if failed.as_ref().is_some_and(|(entry, _)| !shown.contains(entry)) {
        *failed = None;
    }
}

/// Said after the list, once it was really taken away.
pub fn left_once() -> String {
    msg!("service-left-once")
}

/// One thing the service could not put back, in whole sentences that name the room, what stayed changed and what to do.
pub fn left_text(l: &Left) -> String {
    let room = l.room.as_str();
    match l.why {
        Why::TooOld => msg!("service-left-old", room = room, age = recover::ago(l.age), held = l.held.as_str()),
        Why::Unusable => msg!("service-left-unusable", room = room),
        Why::Moved => msg!("service-left-moved", room = room, command = FIND),
    }
}

/// The title and the entries, for the status. None when there is nothing.
pub fn left_report(list: &[Left]) -> Option<String> {
    if list.is_empty() {
        return None;
    }
    let lines: Vec<String> = list.iter().map(left_text).collect();
    Some(format!("{}\n{}", msg!("service-left-title"), lines.join("\n")))
}

/// Look in each of these rooms for a note that is left and put the sound back. A speaker that is not the room answers nothing:
/// the note stays. What was said, one text per room that had something to say.
pub fn put_back_rooms(store: &dyn Store, speaker_for: &dyn Fn(&Player) -> Box<dyn Speaker>, rooms: &[Player]) -> Vec<String> {
    use recover::{recover, Looked};
    let mut lines = Vec::new();
    for p in rooms {
        if let Looked::Said(said) | Looked::Stuck(said) | Looked::LockFailed(said) = recover(&*speaker_for(p), store) {
            lines.push(said);
        }
    }
    lines
}

/// The name of the room the rules follow.
pub fn rules_room(store: &dyn Store) -> Option<String> {
    store.remembered().map(|p| clean_text(&p.room)).filter(|r| !r.is_empty())
}

impl Status {
    /// What it is doing, in whole sentences.
    pub fn text(&self) -> String {
        let install = "sonostune service install";
        let mut said = match (self.running, self.installed) {
            (true, Installed::No) => msg!("service-status-by-hand", command = install),
            (true, Installed::Stale) => msg!("service-status-running-moved", command = install),
            (true, Installed::Yes | Installed::Unloaded) => msg!("service-status-running"),
            (false, Installed::Yes) => msg!("service-status-off"),
            (false, Installed::Unloaded) => msg!("service-status-unloaded", command = install),
            (false, Installed::Stale) => msg!("service-status-moved", command = install),
            (false, Installed::No) => msg!("service-status-none", command = install),
        };
        if let Some(room) = self.room.as_deref().filter(|_| self.running || self.installed != Installed::No) {
            said = format!("{said} {}", msg!("service-status-room", room = room));
        }
        if let Some(minutes) = self.paused {
            said = format!("{said} {}", msg!("service-status-paused", minutes = (minutes as i64), command = "sonostune service resume"));
        }
        said
    }
}

/// One line for the window: does it run, which room do the rules follow, and if it does not run, what that means.
pub fn window_line(running: bool, room: Option<&str>) -> String {
    match (running, room) {
        (true, Some(room)) => msg!("service-window-running-room", room = room),
        (true, None) => msg!("service-window-running"),
        (false, _) => msg!("service-window-off", command = "sonostune service install"),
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

/// What a command-line loop is told when the service already looks after a room: no second loop is started.
pub fn keeps_room(room: &str) -> String {
    msg!("service-keeps-room", room = room, command = PAUSE)
}

/// What the window says when the service has the room: the window starts no second loop, and names no command.
pub fn keeps_room_for_window(room: &str) -> String {
    msg!("service-keeps-room-window", room = room)
}

/// How long a service that is starting waits for the lock. A look at whether the service runs (`running`) takes the lock for
/// a moment, and a service that started in that moment must not take it for another service.
const LOCK_WAIT: Duration = Duration::from_secs(1);

/// Take the service's lock: one service at a time. The lock goes when the process ends, however it ends. None when
/// another service runs already (the caller ends quietly: a login item must not start it again and again).
pub fn take_lock(store: &dyn Store) -> R<Option<Box<dyn Send>>> {
    take_lock_within(store, LOCK_WAIT)
}

/// [take_lock], trying again for `wait`: a lock that is held for a moment only is the look of `running`, not a service.
pub fn take_lock_within(store: &dyn Store, wait: Duration) -> R<Option<Box<dyn Send>>> {
    let until = Instant::now() + wait;
    loop {
        match store.lock_raw(LOCK)? {
            LockOutcome::Got(lock) => return Ok(Some(lock)),
            _ if Instant::now() >= until => return Ok(None),
            _ => thread::sleep(Duration::from_millis(20)),
        }
    }
}

/// The room's lock and the ask that got it: both go at the end of the job, and then the service takes the room again.
struct Held(#[allow(dead_code)] Box<dyn Send>, #[allow(dead_code)] Option<Box<dyn Send>>);

/// The room's lock for a job that needs it as it was (a measurement, a blind test, a restore, a move, a profile held
/// for a while). When the background service has the room, the service is asked to put its sound back and let go,
/// and it takes the room again when the lock is dropped. A room nobody has is taken at once.
pub fn lock_for_job(store: &dyn Store, uuid: &str) -> R<LockOutcome> {
    lock_for_job_within(store, uuid, JOB_WAIT)
}

pub fn lock_for_job_within(store: &dyn Store, uuid: &str, wait: Duration) -> R<LockOutcome> {
    let mut last = store.lock_auto(uuid)?;
    if matches!(last, LockOutcome::Got(_)) || !running(store) {
        return Ok(last);
    }
    // something in this very program has the room, and it is not the service: nothing to ask, and nothing to wait for
    if matches!(last, LockOutcome::HeldHere) && !store.service_holds(uuid) {
        return Ok(last);
    }
    // the service runs but does not hold this room: after a short grace (the serving marker may be on its way) the room is simply busy
    let grace = Instant::now() + wait.min(SERVING_GRACE);
    let mut confirmed = store.service_holds(uuid);
    say_asking();
    let until = Instant::now() + wait;
    let mut ask: Option<Box<dyn Send>> = None;
    loop {
        if ask.is_none() {
            ask = store.ask_service_for_room(uuid)?;
        }
        thread::sleep(Duration::from_millis(25));
        match store.lock_auto(uuid)? {
            LockOutcome::Got(lock) => return Ok(LockOutcome::Got(Box::new(Held(lock, ask)))),
            busy => last = busy,
        }
        confirmed = confirmed || store.service_holds(uuid);
        if !confirmed && Instant::now() >= grace {
            return Ok(last);
        }
        if Instant::now() >= until {
            // the ask is withdrawn as `ask` goes out of scope
            return Ok(last);
        }
    }
}

/// What a person sees while a job waits for the service to make room.
static ASKING: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
static PRINT_ASKING: AtomicBool = AtomicBool::new(false);

/// The command line prints the line when a job waits; the window shows it (see `take_asking`).
pub fn print_when_asking() {
    PRINT_ASKING.store(true, Ordering::SeqCst);
}

/// The line a job said when it began to wait for the service, once: the window shows it.
pub fn take_asking() -> Option<String> {
    ASKING.lock().unwrap_or_else(|e| e.into_inner()).take()
}

fn say_asking() {
    let line = msg!("service-asking");
    if PRINT_ASKING.load(Ordering::SeqCst) {
        eprintln!("{line}");
    }
    *ASKING.lock().unwrap_or_else(|e| e.into_inner()) = Some(line);
}

/// What the service needs from the outside, for each room.
pub trait Make: Send + Sync {
    /// The speaker of a room (one is made for a room and shared by its loops).
    fn speaker(&self, room: &Player) -> Arc<dyn Device>;
    /// Something that wakes the rules' loop when the room says something changed (or just waits).
    fn wake(&self, room: &Player) -> Box<dyn Wake + Send>;
    /// How a climb waits between two steps. It gives up (false) when `stop` is set.
    fn pace(&self, stop: Arc<Gate>) -> Box<dyn Pace + Send + Sync>;
    /// The start of the addresses of our own file server for this room, so the history leaves those songs out.
    fn ours(&self, _room: &Player) -> Option<String> {
        None
    }
}

/// A thread that ends when `stop` is set, and that is not started again after it fell over. Dropping it only tells it
/// to stop: nothing waits for a thread that is busy with a speaker that does not answer.
struct Worker {
    stop: Arc<Gate>,
    done: Option<Receiver<()>>,
    /// It ended because it panicked.
    fell: Arc<AtomicBool>,
}

impl Worker {
    /// `on_fall` is called when the work panicked.
    fn start(work: impl FnOnce(&Arc<Gate>) + Send + 'static, on_fall: impl FnOnce() + Send + 'static) -> Worker {
        let stop = Arc::new(Gate::default());
        let fell = Arc::new(AtomicBool::new(false));
        let (flag, fall) = (stop.clone(), fell.clone());
        let (tx, done) = channel();
        thread::spawn(move || {
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&flag))).is_err() {
                fall.store(true, Ordering::SeqCst);
                on_fall();
            }
            let _ = tx.send(());
        });
        Worker { stop, done: Some(done), fell }
    }

    fn alive(&self) -> bool {
        self.done.as_ref().is_some_and(|d| matches!(d.try_recv(), Err(TryRecvError::Empty)))
    }

    fn fell(&self) -> bool {
        self.fell.load(Ordering::SeqCst)
    }

    /// Tell it to stop, and hand over what says it has.
    fn into_done(mut self) -> Option<Receiver<()>> {
        self.stop.stop();
        self.done.take()
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.stop();
    }
}

/// A stop sign that a sleeping thread is woken by at once: no thread wakes up every few milliseconds to look at a flag.
#[derive(Default)]
pub struct Gate {
    set: AtomicBool,
    bell: Mutex<()>,
    rings: Condvar,
}

impl Gate {
    /// Tell everything that waits on this gate to stop.
    pub fn stop(&self) {
        self.set.store(true, Ordering::SeqCst);
        // the flag is set before the lock is taken, and a sleeper looks at it with the lock held: it can't miss the bell
        let _held = self.bell.lock().unwrap_or_else(|e| e.into_inner());
        self.rings.notify_all();
    }

    pub fn is_set(&self) -> bool {
        self.set.load(Ordering::SeqCst)
    }

    /// Wait up to `d`, and less when the gate is stopped. True while not stopped.
    pub fn nap(&self, d: Duration) -> bool {
        let end = Instant::now() + d;
        let mut held = self.bell.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if self.is_set() {
                return false;
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return true;
            }
            held = self.rings.wait_timeout(held, left).unwrap_or_else(|e| e.into_inner()).0;
        }
    }
}

/// The longest the main loop sleeps without looking at its stop flag (the flag is set by a signal handler).
const STOP_LOOK: Duration = Duration::from_millis(100);

/// Wait up to `d`, and less when `stop` is set. True while not stopped.
fn nap(stop: &AtomicBool, d: Duration) -> bool {
    let end = Instant::now() + d;
    while !stop.load(Ordering::SeqCst) {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return true;
        }
        thread::sleep(left.min(STOP_LOOK));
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

/// A pace that sleeps until its time is up or its gate is stopped (the real wait of a climb).
pub struct OwnedWaiting(pub Arc<Gate>);

impl Pace for OwnedWaiting {
    fn wait(&self, d: Duration) -> bool {
        self.0.nap(d)
    }
    fn settle(&self) {
        thread::sleep(Duration::from_millis(500));
    }
}

/// What runs for one room.
struct Room {
    player: Player,
    sp: Arc<dyn Device>,
    /// The same speaker, changing nothing while the address belongs to another speaker. Every loop of the room uses this.
    guard: Arc<Guarded>,
    /// A look at who answers at the address is on its way (it never runs in `pass`: a speaker may take seconds to answer).
    checking: Arc<AtomicBool>,
    check_at: Option<Instant>,
    /// The other speaker was said once, so it is not said at every look.
    told_other: Arc<AtomicBool>,
    /// The rules and the ceilings of the room.
    rules: Option<Handle>,
    /// `rules` runs the whole rule list (the picked room), not only the ceilings.
    full: bool,
    /// The loop that was let go of is still putting the sound back: the next one waits for it.
    ending: Option<Receiver<()>>,
    /// When the rules' loop may be started again after it was turned away or ended.
    retry_at: Option<Instant>,
    soft: Option<Worker>,
    /// The climb that was stopped is still ending: the next one waits for it.
    soft_ending: Option<Receiver<()>>,
    /// Says the service holds this room, for a job that has to know whom to wait for.
    serving: Option<Box<dyn Send>>,
    history: Option<Worker>,
    /// Puts back what a killed run left here. No loop starts in the room before it is done.
    recovery: Option<Worker>,
    recovered: Arc<AtomicBool>,
    /// When the room was last looked at for a note that nobody is looking after.
    noted_at: Instant,
}

/// The supervisor: looks at what there is to do for each room, starts what is missing and stops what is not wanted.
/// What the settings said, read every `CONFIG_EVERY`.
#[derive(Clone)]
struct Config {
    paused: bool,
    house: Vec<Player>,
    picked: Option<String>,
    /// The rooms that have a ceiling. None: the file can't be read now.
    ceilings: Option<Vec<String>>,
    /// Do the rules run (the switch is on and there are rules)? None: the file can't be read now.
    rules_wanted: Option<bool>,
}

fn read_config(store: &dyn Store) -> Config {
    Config {
        paused: paused_minutes(store, unix_now()).is_some(),
        house: store.remembered_house(),
        picked: store.remembered().map(|p| p.uuid),
        ceilings: ceiling::all(store).ok().map(|l| l.into_iter().map(|c| c.uuid).collect()),
        rules_wanted: store.load_auto().ok().map(|f| f.on && !f.rules.is_empty()),
    }
}

pub struct Service {
    store: Arc<dyn Store>,
    wall: Arc<dyn Wall>,
    make: Arc<dyn Make>,
    say: Say,
    rooms: BTreeMap<String, Room>,
    /// Loops that were let go of (their room left the house) and are still putting the sound back.
    leaving: Vec<Receiver<()>>,
    /// How long between two looks at a speaker, how long between two looks at the files, and how long a loop that was
    /// turned away waits.
    every: Duration,
    look: Duration,
    retry: Duration,
    /// How long between two readings of the settings, how long the history waits for a room that plays nothing, and how long
    /// the climb waits when no soft alarm is about to ring.
    config_every: Duration,
    idle: Duration,
    slow: Duration,
    /// How long an answer to "who is there" counts for a change, and how often it is asked while nothing changes.
    confirm_for: Duration,
    check_every: Duration,
    /// What the settings said at the last reading, and when.
    config: Option<Config>,
    config_at: Option<Instant>,
    /// When this service started (seconds since 1970): a request to end that is older is not for it.
    started: u64,
    /// What was said about the rooms that are not known, so it is said once.
    told_empty: bool,
    paused: bool,
}

impl Service {
    pub fn new(store: Arc<dyn Store>, wall: Arc<dyn Wall>, make: Arc<dyn Make>, say: Say) -> Service {
        Service { store, wall, make, say, rooms: BTreeMap::new(), leaving: Vec::new(), every: EVERY, look: LOOK, retry: RETRY, config_every: CONFIG_EVERY, idle: IDLE, slow: soft::SLOW, confirm_for: CONFIRM_FOR, check_every: CHECK_EVERY, config: None, config_at: None, started: unix_now(), told_empty: false, paused: false }
    }

    /// The same, with its own pace (for a test).
    pub fn with_pace(mut self, every: Duration, retry: Duration) -> Service {
        self.every = every;
        self.look = every;
        self.retry = retry;
        // a test looks at everything every time
        (self.config_every, self.idle, self.slow) = (Duration::ZERO, every, every);
        (self.confirm_for, self.check_every) = (Duration::ZERO, every);
        self
    }

    /// Look and act until `stop` is set or someone asks the service to end, then give every room back with the sound
    /// put back.
    pub fn run(&mut self, stop: &AtomicBool) {
        self.started = unix_now();
        while !stop.load(Ordering::SeqCst) {
            if self.store.service_stop_request().is_some_and(|at| at.saturating_add(1) >= self.started) {
                break;
            }
            self.pass();
            if !nap(stop, self.look) {
                break;
            }
        }
        self.end();
    }

    /// Stop everything at once and wait (not for ever) until the sound is back in every room.
    pub fn end(&mut self) {
        let mut ending: Vec<Receiver<()>> = std::mem::take(&mut self.leaving);
        for room in std::mem::take(&mut self.rooms).into_values() {
            if let Some(h) = room.rules {
                ending.push(h.release());
            }
            ending.extend(room.ending);
            for w in [room.soft, room.history, room.recovery].into_iter().flatten() {
                ending.extend(w.into_done());
            }
        }
        let until = Instant::now() + END_WAIT;
        for rx in ending {
            let _ = rx.recv_timeout(until.saturating_duration_since(Instant::now()));
        }
    }

    /// Is a pause on? Said by the last pass.
    pub fn paused(&self) -> bool {
        self.paused
    }

    /// The rooms that have something running now (for a test and for the status).
    pub fn rooms(&self) -> usize {
        self.rooms.len()
    }

    /// One look. It never waits for a speaker: what has to wait is handed to a thread.
    pub fn pass(&mut self) {
        let store = self.store.clone();
        if self.config_at.is_none_or(|t| t.elapsed() >= self.config_every) {
            self.config = Some(read_config(&*store));
            self.config_at = Some(Instant::now());
        }
        let Config { paused, house, picked, ceilings, rules_wanted } = self.config.clone().expect("read above");
        self.paused = paused;
        if house.is_empty() {
            if !std::mem::replace(&mut self.told_empty, true) {
                (self.say)(&msg!("service-no-rooms"));
            }
        } else {
            self.told_empty = false;
        }
        self.leaving.retain(|rx| matches!(rx.try_recv(), Err(TryRecvError::Empty)));
        // a room that left the house, or answers at another address now, is forgotten: its loop is let go of (it puts the
        // sound back on its own thread) and the others carry on
        let keep: Vec<(&str, &str)> = house.iter().map(|p| (p.uuid.as_str(), p.address.as_str())).collect();
        let gone: Vec<String> = self.rooms.iter().filter(|(u, r)| !keep.contains(&(u.as_str(), r.player.address.as_str()))).map(|(u, _)| u.clone()).collect();
        for uuid in gone {
            if let Some(room) = self.rooms.remove(&uuid) {
                if let Some(h) = room.rules {
                    self.leaving.push(h.release());
                }
                self.leaving.extend(room.ending);
            }
        }
        for p in &house {
            let make = self.make.clone();
            let (say, every, confirm_for) = (self.say.clone(), self.every, self.confirm_for);
            let room = self.rooms.entry(p.uuid.clone()).or_insert_with(|| {
                let sp = make.speaker(p);
                let guard = Arc::new(Guarded::new(sp.clone(), confirm_for));
                let recovered = Arc::new(AtomicBool::new(false));
                let (r_sp, r_store, r_say, r_name, r_done) = (guard.clone(), store.clone(), say.clone(), clean_text(&p.room), recovered.clone());
                let recovery = Worker::start(move |stop| recover_room(&*r_sp, &*r_store, stop, every, &r_done, &|s| r_say(&msg!("service-room-said", room = r_name.as_str(), said = s)), None), || {});
                Room { player: p.clone(), sp, guard, checking: Arc::new(AtomicBool::new(false)), check_at: None, told_other: Arc::new(AtomicBool::new(false)), rules: None, full: false, ending: None, retry_at: None, soft: None, soft_ending: None, serving: None, history: None, recovery: Some(recovery), recovered, noted_at: Instant::now() }
            });
            let name = clean_text(&p.room);
            // a pause, or a job that asked this room to stand down, stops the loops that write to it
            // who answers at the address is asked now and then, on a thread of its own
            if room.check_at.is_none_or(|t| t.elapsed() >= self.check_every) && !room.checking.swap(true, Ordering::SeqCst) {
                room.check_at = Some(Instant::now());
                let (guard, checking, told, player) = (room.guard.clone(), room.checking.clone(), room.told_other.clone(), p.clone());
                let (make, store, say, house) = (make.clone(), store.clone(), self.say.clone(), house.clone());
                thread::spawn(move || {
                    check_room(&guard, &player, &house, &*make, &*store, &*say, &told);
                    checking.store(false, Ordering::SeqCst);
                });
            }
            // nothing is changed until the address has answered as this room, and not while another speaker answers there
            let blocked = matches!(room.guard.last(), None | Some(Identity::Other));
            let hold = self.paused || store.service_asked(&p.uuid) || blocked;
            let mine = picked.as_deref() == Some(p.uuid.as_str());
            let want = !hold
                && match &ceilings {
                    Some(list) => list.contains(&p.uuid) || (mine && rules_wanted.unwrap_or(room.rules.is_some() && room.full)),
                    // the files can't be read now: what runs keeps running, and nothing new is started
                    // (the same when only the rules file can't be read: the picked room's rules loop stays as it is)
                    None => room.rules.is_some(),
                };
            if room.rules.as_ref().is_some_and(|h| h.refused() || h.is_done()) {
                room.rules = None;
                room.serving = None;
                room.retry_at = Some(Instant::now() + self.retry);
            }
            // a note in a room that no loop of ours holds and no live run holds is a killed run's (a job killed in a room with
            // no rule or ceiling, say): it is put back now, not at the next start
            if room.rules.is_none() && room.recovered.load(Ordering::SeqCst) && room.noted_at.elapsed() >= self.every {
                room.noted_at = Instant::now();
                let kept = |slot: &str| matches!(store.load_note(slot), Ok(Some(_)) | Err(_));
                // another process may hold the room legitimately (a live run with its own note): wait until its lock is free. The
                // lock that shows it is free is the one the recovery works under: it goes to the worker, with no gap between
                if kept(&p.uuid) || kept(&super::ports::job_slot(&p.uuid)) {
                    if let Ok(LockOutcome::Got(lock)) = store.lock_auto(&p.uuid) {
                        room.recovered.store(false, Ordering::SeqCst);
                        let (r_sp, r_store, r_say, r_name, r_done) = (room.guard.clone(), store.clone(), self.say.clone(), name.clone(), room.recovered.clone());
                        let every = self.every;
                        room.recovery = Some(Worker::start(move |stop| recover_room(&*r_sp, &*r_store, stop, every, &r_done, &|s| r_say(&msg!("service-room-said", room = r_name.as_str(), said = s)), Some(lock)), || {}));
                    }
                }
            }
            // the rules follow the picked room: when the pick moves, the loop of the old kind lets go and the new kind starts
            if want && room.rules.is_some() && room.full != mine {
                if let Some(h) = room.rules.take() {
                    room.ending = Some(h.release());
                    room.serving = None;
                }
            }
            if want {
                let ready = room.recovered.load(Ordering::SeqCst) && room.retry_at.is_none_or(|t| Instant::now() >= t);
                if room.rules.is_none() && ready {
                    let (say, room_name) = (self.say.clone(), name.clone());
                    let said: Box<dyn FnMut(Told) + Send> = Box::new(move |t| say(&msg!("service-room-said", room = room_name.as_str(), said = t.text())));
                    room.full = mine;
                    // only the picked room runs the rule list; the others keep their ceilings and nothing else
                    room.rules = Some(if mine {
                        Handle::start_silent(room.guard.clone(), store.clone(), make.wake(p), self.wall.clone(), said, room.ending.take())
                    } else {
                        Handle::start_ceilings(room.guard.clone(), store.clone(), make.wake(p), said, room.ending.take())
                    });
                    room.serving = store.mark_service_room(&p.uuid).ok().flatten();
                }
            } else if let Some(h) = room.rules.take() {
                // the loop puts the sound back on its own thread; the next one waits for it
                room.ending = Some(h.release());
                room.serving = None;
            }
            // the climb of the soft alarms stops while the room is held back, and the history goes on: it only reads
            if hold {
                if let Some(w) = room.soft.take() {
                    room.soft_ending = w.into_done();
                }
            } else if room.soft.as_ref().is_none_or(|w| !w.alive() && !w.fell()) && room.soft_ending.as_ref().is_none_or(|rx| !matches!(rx.try_recv(), Err(TryRecvError::Empty))) {
                room.soft_ending = None;
                let (guard, st, say, room_name) = (room.guard.clone(), store.clone(), self.say.clone(), name.clone());
                let (pace, every, slow) = (make.clone(), self.every, self.slow);
                let (fall, fall_room) = (say.clone(), room_name.clone());
                room.soft = Some(Worker::start(
                    move |stop| {
                        let pace = pace.pace(stop.clone());
                        climb(&*guard, &*guard, &*st, stop, &*pace, (every, slow), &|s| say(&msg!("service-room-said", room = room_name.as_str(), said = s)));
                    },
                    move || fall(&msg!("service-worker-fell", room = fall_room.as_str(), remove = "sonostune service remove", install = "sonostune service install")),
                ));
            }
            if blocked {
                // it reads what plays: not from a speaker that may be another room
                room.history = None;
            } else if room.history.as_ref().is_none_or(|w| !w.alive() && !w.fell()) {
                let (sp, st, say, room_name) = (room.sp.clone(), store.clone(), self.say.clone(), name.clone());
                let (ours, every, idle) = (make.ours(p), self.every, self.idle);
                let (fall, fall_room) = (say.clone(), room_name.clone());
                room.history = Some(Worker::start(
                    move |stop| record(&*sp, &*st, stop, every, idle, ours.as_deref(), &|s| say(&msg!("service-room-said", room = room_name.as_str(), said = s))),
                    move || fall(&msg!("service-worker-fell", room = fall_room.as_str(), remove = "sonostune service remove", install = "sonostune service install")),
                ));
            }
        }
    }
}

/// Ask who answers at a room's address. When it is another speaker, say so once, look for where the room is now (any other
/// room's speaker reports the layout of the whole house) and keep the new address; when it can't be found, keep a note for a
/// person. Runs on its own thread.
fn check_room(guard: &Guarded, room: &Player, house: &[Player], make: &dyn Make, store: &dyn Store, say: &dyn Fn(&str), told: &AtomicBool) {
    // what was kept about this room is no longer true once it answers as itself, or is found again
    // (also when this service started after the entry was kept)
    let found = || {
        told.store(false, Ordering::SeqCst);
        let stale: Vec<Left> = store.load_left().into_iter().filter(|l| l.uuid == room.uuid && l.why == Why::Moved).collect();
        if !stale.is_empty() {
            store.clear_left(&stale);
        }
    };
    // a message that could not be entered when it was found is tried again here, whatever the speaker does
    recover::deliver_aside(store, &room.uuid, &room.room);
    if guard.check() != Identity::Other {
        found();
        return;
    }
    let name = clean_text(&room.room);
    match relocate(room, house, make, store) {
        Relocated::Found(_) => {
            found();
            return;
        }
        // not known yet: no message, the next look asks again
        Relocated::Busy => return,
        Relocated::NotFound => {}
    }
    // said and kept once, when it starts: not again at every look, and not again after the person has seen it. It counts as told
    // only once the entry is kept; when the list can't be written now, the next look tries again.
    if !told.load(Ordering::SeqCst) && store.add_left(&Left::new(&room.uuid, &name, Why::Moved, unix_now(), 0, "")).is_ok() {
        told.store(true, Ordering::SeqCst);
        say(&msg!("service-room-said", room = name.as_str(), said = msg!("service-moved", room = name.as_str(), command = FIND)));
    }
}

/// The command that looks for the rooms again.
pub const FIND: &str = "sonostune rooms";

/// Where is this room now? Another room's speaker lists every room with its address, and the new address must answer as the
/// room. The kept list of rooms gets the new address, and the service picks it up at its next reading.
pub fn relocate(room: &Player, house: &[Player], make: &dyn Make, store: &dyn Store) -> Relocated {
    for other in house.iter().filter(|o| o.uuid != room.uuid) {
        let asked = make.speaker(other);
        let Ok(layout) = asked.layout_rooms() else { continue };
        let Some(found) = layout.into_iter().find(|p| p.uuid == room.uuid) else { continue };
        if found.address == room.address || asked.identify(&found.address).ok().as_deref() != Some(room.uuid.as_str()) {
            continue;
        }
        // read again just before writing, and change only this room's address: a pick the window makes at the same
        // moment stays
        // under a lock: two rooms that swapped addresses are found at the same moment, and each must keep the other's change
        let keep = |found: &Player| {
            let mut kept = store.remembered_house();
            if let Some(p) = kept.iter_mut().find(|p| p.uuid == room.uuid) {
                p.address = found.address.clone();
            }
            store.remember_house(&kept);
            if let Some(mut picked) = store.remembered().filter(|p| p.uuid == room.uuid) {
                picked.address = found.address.clone();
                store.remember(&picked);
            }
        };
        // the list is busy for too long: nothing is known yet, and the next look tries again (not "not found")
        if super::ports::locked(store, "service-house", || keep(&found)).is_none() {
            return Relocated::Busy;
        }
        return Relocated::Found(found);
    }
    Relocated::NotFound
}

/// What looking for a room's new address found.
#[derive(Debug, PartialEq, Eq)]
pub enum Relocated {
    /// The room answers at this address, and it is kept.
    Found(Player),
    /// No other room knows where it is.
    NotFound,
    /// It was found, but the list of rooms could not be changed now (another program holds it): try again at the next look.
    Busy,
}

/// How long the recovery of a room waits before it asks again: the first retry soon, then less and less often (a speaker
/// that is off for the night is not asked every few seconds until morning).
fn recover_wait(tries: u32, every: Duration) -> Duration {
    every * match tries {
        0 => 1,
        1 => 3,
        _ => 12,
    }
}

/// Put back what a killed run left in this room, when the room is free. A speaker that does not answer is tried again
/// until it does. Another sonostune that holds the room has its own note to look after. `first` is the room's lock when
/// the caller took it already (the first try works under it: nothing can take the room in between).
fn recover_room(sp: &dyn Speaker, store: &dyn Store, stop: &Gate, every: Duration, done: &AtomicBool, say: &dyn Fn(&str), first: Option<Box<dyn Send>>) {
    let mut told: Option<String> = None;
    let mut first = first;
    let mut tries = 0u32;
    loop {
        let got = match first.take() {
            Some(lock) => Ok(LockOutcome::Got(lock)),
            None => store.lock_auto(&sp.player().uuid),
        };
        match got {
            Ok(LockOutcome::Got(lock)) => {
                let outcome = recover::recover_noting(sp, store);
                drop(lock);
                match outcome {
                    Recovery::Nothing | Recovery::Done(None) => break,
                    Recovery::Done(Some(m)) => {
                        say(&m);
                        break;
                    }
                    Recovery::Pending(m) => {
                        if told.as_deref() != Some(m.as_str()) {
                            say(&m);
                            told = Some(m);
                        }
                    }
                }
            }
            Ok(_) => break,
            Err(e) => {
                let m = e.to_string();
                if told.as_deref() != Some(m.as_str()) {
                    say(&m);
                    told = Some(m);
                }
            }
        }
        if !stop.nap(recover_wait(tries, every)) {
            return;
        }
        tries = tries.saturating_add(1);
    }
    done.store(true, Ordering::SeqCst);
}

/// Bring a room's soft alarms up when they ring, until `stop`. A room with no soft alarm is not asked anything. The looks
/// are `every` apart while an alarm is about to ring or rings, and `slow` apart otherwise (see `soft::look_after`).
fn climb(sp: &dyn Speaker, clock: &dyn AlarmClock, store: &dyn Store, stop: &Gate, pace: &dyn Pace, (every, slow): (Duration, Duration), say: &dyn Fn(&str)) {
    let mut watch = soft::Watch::default();
    let room = sp.player().uuid.clone();
    let mut unreadable = false;
    while !stop.is_set() {
        let mut wait = slow;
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
                    soft::step(sp, clock, store, &mut watch, pace, &mut |l| say(l));
                    wait = watch.next_look(every, slow);
                }
            }
        }
        if !pace.wait(wait) {
            return;
        }
    }
}

/// How long the history waits before it looks at a room again: `every` while it plays, `idle` when it plays nothing or
/// does not answer.
fn record_wait(playing: bool, every: Duration, idle: Duration) -> Duration {
    if playing {
        every
    } else {
        idle.max(every)
    }
}

/// Keep what a room plays in the history while it is switched on, until `stop`. Only the words of the track: never the
/// address of what plays, and never the text of a notice.
fn record(sp: &dyn Device, store: &dyn Store, stop: &Gate, every: Duration, idle: Duration, ours: Option<&str>, say: &dyn Fn(&str)) {
    let (mut recorder, mut failed) = (Recorder::new(), false);
    loop {
        let mut playing = false;
        if store.history_enabled() {
            match recorder.observe_speaker(store, sp, ours, unix_now()) {
                Ok(_) => {
                    failed = false;
                    playing = recorder.playing();
                }
                // said once, until a song is kept again
                Err(e) if !std::mem::replace(&mut failed, true) => say(&e.to_string()),
                Err(_) => {}
            }
        }
        if !stop.nap(record_wait(playing, every, idle)) {
            return;
        }
    }
}

/// What a stand-in for the service saw, for the tests of the jobs that ask it for a room.
#[cfg(test)]
pub(crate) struct Seen {
    pub asked: bool,
    pub took_back: bool,
}

/// Run `job` while a stand-in for the service holds these rooms: it lets go of a room when a job asks it to stand down, and
/// takes the room again when the ask is withdrawn.
#[cfg(test)]
pub(crate) fn with_service_standing_in<T>(store: &crate::app::fakes::MemStore, rooms: &[&str], job: impl FnOnce() -> T) -> (T, Seen) {
    let service = take_lock(store).unwrap().unwrap();
    let (stop, asked, back, ready) = (AtomicBool::new(false), AtomicBool::new(false), AtomicBool::new(false), AtomicBool::new(false));
    let out = thread::scope(|sc| {
        sc.spawn(|| {
            let _serving: Vec<_> = rooms.iter().map(|r| store.mark_service_room(r).unwrap()).collect();
            let mut locks: Vec<(String, Option<Box<dyn Send>>)> = rooms.iter().map(|r| (r.to_string(), store.lock_auto(r).unwrap().got())).collect();
            ready.store(true, Ordering::SeqCst);
            while !stop.load(Ordering::SeqCst) {
                for (room, lock) in locks.iter_mut() {
                    let wanted = store.service_asked(room);
                    if wanted && lock.is_some() {
                        *lock = None;
                        asked.store(true, Ordering::SeqCst);
                    } else if !wanted && lock.is_none() && asked.load(Ordering::SeqCst) {
                        *lock = store.lock_auto(room).unwrap().got();
                        back.store(lock.is_some(), Ordering::SeqCst);
                    }
                }
                thread::sleep(Duration::from_millis(5));
            }
        });
        while !ready.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(1));
        }
        let out = job();
        let until = Instant::now() + Duration::from_secs(2);
        while !back.load(Ordering::SeqCst) && Instant::now() < until {
            thread::sleep(Duration::from_millis(5));
        }
        stop.store(true, Ordering::SeqCst);
        out
    });
    drop(service);
    (out, Seen { asked: asked.load(Ordering::SeqCst), took_back: back.load(Ordering::SeqCst) })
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
        /// Rooms whose loop blocks for seconds on every wait.
        stuck: Arc<Mutex<Vec<String>>>,
        /// The next loop that is made panics.
        panics: Arc<AtomicBool>,
    }

    /// Waits for nothing but a moment, and counts.
    struct Counting(Arc<AtomicUsize>, Arc<Gate>);

    impl Pace for Counting {
        fn wait(&self, _: Duration) -> bool {
            self.0.fetch_add(1, Ordering::SeqCst);
            thread::sleep(Duration::from_millis(1));
            !self.1.is_set()
        }
    }

    impl Make for Fakes {
        fn speaker(&self, room: &Player) -> Arc<dyn Device> {
            self.speakers[&room.uuid].clone()
        }
        fn wake(&self, room: &Player) -> Box<dyn Wake + Send> {
            if self.panics.swap(false, Ordering::SeqCst) {
                return Box::new(Panics);
            }
            if self.stuck.lock().unwrap().contains(&room.uuid) {
                return Box::new(Stuck);
            }
            Box::new(FakeWake::default())
        }
        fn pace(&self, stop: Arc<Gate>) -> Box<dyn Pace + Send + Sync> {
            Box::new(Counting(self.waits.clone(), stop))
        }
    }

    struct Rig {
        store: Arc<MemStore>,
        waits: Arc<AtomicUsize>,
        said: Arc<Mutex<Vec<String>>>,
        stuck: Arc<Mutex<Vec<String>>>,
        panics: Arc<AtomicBool>,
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
        let (stuck, panics) = (Arc::new(Mutex::new(Vec::new())), Arc::new(AtomicBool::new(false)));
        let make = Fakes { speakers: rooms.iter().map(|(p, sp)| (p.uuid.clone(), sp.clone())).collect(), waits: waits.clone(), stuck: stuck.clone(), panics: panics.clone() };
        let said = Arc::new(Mutex::new(Vec::new()));
        let lines = said.clone();
        let say: Say = Arc::new(move |s: &str| lines.lock().unwrap().push(s.to_string()));
        let service = Service::new(store.clone(), Arc::new(FixedWall::at(12 * 60)), Arc::new(make), say).with_pace(Duration::from_millis(5), Duration::from_millis(20));
        Rig { store, waits, said, stuck, panics, service }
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

    /// One look after every room has looked for a note that a killed run left (a loop only starts after that).
    fn ready(service: &mut Service) {
        eventually("every room was looked at for a note", || {
            service.pass();
            service.rooms.values().all(|r| r.recovered.load(Ordering::SeqCst) && r.guard.last().is_some())
        });
        service.pass();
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
        ready(&mut r.service);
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
        ready(&mut r.service);
        thread::sleep(Duration::from_millis(100));
        assert!(!sp.state().night, "off is off");
        tv_rule(&r.store);
        ready(&mut r.service);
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
        ready(&mut r.service);
        eventually("the kitchen came down", || kitchen_sp.state().volume <= 20);
        assert_eq!(den_sp.state().volume, 50, "a room with no ceiling is left alone");
        assert!(den_sp.writes().is_empty(), "and is not even written to");
        r.service.end();
    }

    /// The den (picked) and the kitchen (a ceiling, not picked), and an office the rules can talk about.
    fn den_and_kitchen() -> (Rig, Arc<FakeSpeaker>, Arc<FakeSpeaker>, Player) {
        use crate::domain::library::{Entry, Kind};
        let den_sp = Arc::new(FakeSpeaker::with_player(den()));
        let kitchen = Player::new("192.0.2.61", "RINCON_KITCHEN", "Kitchen");
        let kitchen_sp = Arc::new(FakeSpeaker::with_player(kitchen.clone()));
        let office = Player::new("192.0.2.62", "RINCON_OFFICE", "Office");
        let radio = Entry { id: "FV:2/1".into(), title: "Morning radio".into(), uri: "x-sonosapi-stream:s12345?sid=254&flags=8224&sn=3".into(), meta: "<DIDL-Lite><item id=\"R:1\"/></DIDL-Lite>".into(), kind: Kind::Radio, ..Default::default() };
        for sp in [&den_sp, &kitchen_sp] {
            sp.edit(|s| s.volume = 50);
            sp.set_now(NowPlaying::default());
            sp.put_library(crate::app::favourites::FAVOURITES, vec![radio.clone()]);
            for p in [den(), kitchen.clone(), office.clone()] {
                sp.knows(&p.address, &p.uuid);
            }
            sp.set_layout_rooms(vec![den(), kitchen.clone(), office.clone()]);
        }
        let r = rig(&[(den(), den_sp.clone()), (kitchen.clone(), kitchen_sp.clone())]);
        ceiling_of(&r.store, &kitchen, 20);
        (r, den_sp, kitchen_sp, kitchen)
    }

    fn one_rule(store: &MemStore, line: &str) {
        store.save_auto(&AutoFile { on: true, rules: vec![Rule::parse_line(line).unwrap()], unread: vec![] }).unwrap();
    }

    /// What a rule did to a room: the sound, the music, the group.
    fn touched(sp: &FakeSpeaker) -> bool {
        sp.state().night || sp.changes().iter().any(|c| c.starts_with("join")) || sp.actions().contains(&"play".to_string())
    }

    #[test]
    fn a_rule_runs_only_in_the_picked_room_and_the_ceiling_of_another_room_still_holds() {
        for line in ["any 12:00-13:00 late", "any 12:00-13:00 +play \"Morning radio\" +volume 15", "any 12:00-13:00 +join Office"] {
            let (mut r, den_sp, kitchen_sp, _) = den_and_kitchen();
            one_rule(&r.store, line);
            ready(&mut r.service);
            eventually(&format!("the rule ran in the picked room: {line}"), || touched(&den_sp));
            eventually("the ceiling pulled the kitchen down", || kitchen_sp.state().volume <= 20);
            thread::sleep(Duration::from_millis(150));
            assert!(!touched(&kitchen_sp), "{line}: the kitchen has a ceiling and was not picked: {:?} {:?}", kitchen_sp.changes(), kitchen_sp.actions());
            assert!(!kitchen_sp.state().night, "{line}");
            r.service.end();
        }
    }

    #[test]
    fn a_service_that_starts_while_another_program_only_looks_at_the_lock_still_gets_it() {
        let store = Arc::new(MemStore::default());
        // the look of `running` holds the lock for a moment
        store.foreign.lock().unwrap().push(LOCK.to_string());
        let release = {
            let store = store.clone();
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(100));
                store.foreign.lock().unwrap().clear();
            })
        };
        assert!(take_lock(&*store).unwrap().is_some(), "a held lock that goes within a moment is not another service");
        release.join().unwrap();
    }

    #[test]
    fn a_service_that_runs_keeps_its_lock_and_the_one_that_starts_gives_up_after_a_short_wait() {
        let store = MemStore::default();
        let first = take_lock(&store).unwrap().unwrap();
        let started = Instant::now();
        assert!(take_lock_within(&store, Duration::from_millis(150)).unwrap().is_none());
        assert!(started.elapsed() >= Duration::from_millis(150), "it waited: {:?}", started.elapsed());
        assert!(running(&store));
        drop(first);
        assert!(take_lock_within(&store, Duration::ZERO).unwrap().is_some());
    }

    #[test]
    fn a_rules_file_that_can_not_be_read_for_a_moment_does_not_end_the_rules_loop_and_the_radio_goes_on() {
        let (mut r, den_sp, _kitchen_sp, _) = den_and_kitchen();
        one_rule(&r.store, "any 12:00-13:00 +play \"Morning radio\" +volume 15");
        ready(&mut r.service);
        eventually("the rule started the radio", || den_sp.actions().contains(&"play".to_string()));
        // the file is unreadable for a few looks: nothing new starts, and what runs keeps running
        r.store.fail_auto_loads.store(true, Ordering::SeqCst);
        for _ in 0..5 {
            r.service.pass();
            thread::sleep(Duration::from_millis(10));
        }
        r.store.fail_auto_loads.store(false, Ordering::SeqCst);
        for _ in 0..5 {
            r.service.pass();
            thread::sleep(Duration::from_millis(10));
        }
        assert!(!den_sp.actions().contains(&"pause".to_string()), "the radio was paused by a failed read: {:?}", den_sp.actions());
        assert!(r.service.rooms.values().any(|room| room.rules.is_some() && room.full), "the picked room's rules loop is still ours");
        // the same loop still holds the radio (it was not started again) and its note, so the rule can still end it
        assert_eq!(den_sp.actions().iter().filter(|a| *a == "play").count(), 1, "{:?}", den_sp.actions());
        assert_eq!(r.store.note_count(), 1);
        // and when the loop ends, the radio it started is paused
        r.service.end();
        assert!(den_sp.actions().contains(&"pause".to_string()), "{:?}", den_sp.actions());
        assert_eq!(r.store.note_count(), 0);
    }

    #[test]
    fn a_rules_file_that_can_not_be_read_starts_nothing_new() {
        let (mut r, den_sp, _kitchen_sp, _) = den_and_kitchen();
        one_rule(&r.store, "any 12:00-13:00 late");
        r.store.fail_auto_loads.store(true, Ordering::SeqCst);
        ready(&mut r.service);
        for _ in 0..10 {
            r.service.pass();
            thread::sleep(Duration::from_millis(10));
        }
        assert!(!touched(&den_sp));
        assert!(r.service.rooms.values().all(|room| room.rules.as_ref().is_none_or(|_| !room.full)), "no rules loop starts while the file can't be read");
        r.service.end();
    }

    #[test]
    fn picking_another_room_moves_the_rules_and_puts_the_first_rooms_sound_back() {
        let (mut r, den_sp, kitchen_sp, kitchen) = den_and_kitchen();
        one_rule(&r.store, "any 12:00-13:00 late");
        ready(&mut r.service);
        eventually("the rule ran in the den", || den_sp.state().night);
        thread::sleep(Duration::from_millis(100));
        assert!(!kitchen_sp.state().night, "not in the kitchen while the den is picked");
        r.store.remember(&kitchen);
        ready(&mut r.service);
        eventually("the rule moved to the kitchen and the den is back", || kitchen_sp.state().night && !den_sp.state().night);
        assert_eq!(den_sp.state().volume, 50);
        eventually("the notes are gone but the kitchen's", || r.store.note_count() == 1);
        r.service.end();
        assert!(!kitchen_sp.state().night, "and the kitchen is put back at the end");
    }

    /// The device at the den's address answers as the kitchen now (the two swapped addresses).
    fn swap_den(sp: &FakeSpeaker) {
        sp.knows(&den().address, "RINCON_KITCHEN");
    }

    #[test]
    fn a_room_whose_address_answers_as_another_speaker_at_the_start_is_not_changed_and_a_person_is_told() {
        let (mut r, den_sp, kitchen_sp, _) = den_and_kitchen();
        swap_den(&den_sp);
        one_rule(&r.store, "any 12:00-13:00 late");
        den_sp.edit(|s| s.volume = 50);
        ready(&mut r.service);
        // the control: the other room is looked after as usual
        eventually("the kitchen came down", || kitchen_sp.state().volume <= 20);
        eventually("the person is told", || {
            r.service.pass();
            !r.store.load_left().is_empty()
        });
        thread::sleep(Duration::from_millis(100));
        assert!(den_sp.writes().is_empty() && den_sp.actions().is_empty() && den_sp.changes().is_empty(), "nothing is written to the speaker that is not the den: {:?}", den_sp.writes());
        assert_eq!(r.store.note_count(), 0);
        let left = r.store.load_left();
        assert_eq!((left.len(), left[0].why, left[0].room.as_str()), (1, Why::Moved, "Den"));
        assert!(r.said.lock().unwrap().iter().any(|l| l.contains("Another speaker answers")), "{:?}", r.said.lock().unwrap());
        r.service.end();
        assert!(den_sp.writes().is_empty());
    }

    #[test]
    fn a_swap_while_the_service_runs_stops_the_changes_and_the_put_back_waits_with_the_note_kept() {
        let (mut r, den_sp, _kitchen_sp, _) = den_and_kitchen();
        one_rule(&r.store, "any 12:00-13:00 late");
        ready(&mut r.service);
        eventually("the rule ran in the den", || den_sp.state().night);
        swap_den(&den_sp);
        let before = den_sp.writes().len();
        eventually("the swap was seen", || {
            r.service.pass();
            !r.store.load_left().is_empty()
        });
        r.service.end();
        assert!(den_sp.state().night, "the put-back did not write to another speaker");
        assert_eq!(den_sp.writes().len(), before, "not one more write");
        assert_eq!(r.store.note_count(), 1, "the note stays, to put the sound back when the den is found");
    }

    #[test]
    fn the_loops_let_go_of_a_room_while_another_speaker_answers_at_its_address_and_start_again_when_it_is_back() {
        let (mut r, den_sp, _kitchen_sp, _) = den_and_kitchen();
        one_rule(&r.store, "any 12:00-13:00 late");
        ready(&mut r.service);
        eventually("the rule ran in the den", || den_sp.state().night);
        let den_loop = |s: &Service| s.rooms.get(&den().uuid).is_some_and(|room| room.rules.is_some());
        assert!(den_loop(&r.service));
        swap_den(&den_sp);
        // the loop is let go of (not only refused at each write): the room holds none while another speaker answers
        eventually("the loop of the den was let go of", || {
            r.service.pass();
            !den_loop(&r.service)
        });
        for _ in 0..5 {
            r.service.pass();
            thread::sleep(Duration::from_millis(10));
        }
        assert!(!den_loop(&r.service), "and none is started while the other speaker answers");
        den_sp.knows(&den().address, "RINCON_DEN");
        eventually("the loop is back when the den answers as itself", || {
            r.service.pass();
            den_loop(&r.service)
        });
        r.service.end();
    }

    #[test]
    fn when_the_den_answers_as_itself_again_what_was_kept_goes_and_the_sound_is_put_back() {
        let (mut r, den_sp, _k, _) = den_and_kitchen();
        one_rule(&r.store, "any 12:00-13:00 late");
        ready(&mut r.service);
        eventually("the rule ran", || den_sp.state().night);
        swap_den(&den_sp);
        eventually("the swap was seen", || {
            r.service.pass();
            !r.store.load_left().is_empty()
        });
        // the rule is over and the speaker is back: the loop has gone and the note is put back by the recovery
        r.store.save_auto(&AutoFile::default()).unwrap();
        den_sp.knows(&den().address, "RINCON_DEN");
        eventually("the den is put back and nothing is kept any more", || {
            r.service.pass();
            !den_sp.state().night && r.store.note_count() == 0 && r.store.load_left().is_empty()
        });
        r.service.end();
    }

    #[test]
    fn a_rule_that_moves_another_room_changes_nothing_while_that_rooms_address_answers_as_another_speaker() {
        for line in ["any 12:00-13:00 +join Office", "any 12:00-13:00 +lead Office"] {
            let (mut r, den_sp, kitchen_sp, _) = den_and_kitchen();
            // the office and the kitchen swapped addresses: .62 answers as the kitchen, and nobody says where the office is
            den_sp.knows("192.0.2.62", "RINCON_KITCHEN");
            one_rule(&r.store, line);
            ready(&mut r.service);
            eventually("the ceiling of the kitchen still works", || kitchen_sp.state().volume <= 20);
            thread::sleep(Duration::from_millis(150));
            if line.contains("+join") {
                // the den joins the office by its unit id, sent to the den's own address: the office's address is not used
                eventually("the den joined by id", || den_sp.changes() == ["join RINCON_OFFICE"]);
                assert!(den_sp.reached().is_empty());
            } else {
                // the office is moved to the den: that goes to the office's address, which answers as the kitchen now
                assert!(den_sp.reached().is_empty() && den_sp.changes().is_empty(), "{line}: {:?} {:?}", den_sp.reached(), den_sp.changes());
            }
            r.service.end();
        }
    }

    #[test]
    fn a_swap_during_a_ceiling_pull_back_leaves_the_volume_alone_and_the_person_is_told() {
        let (mut r, _den_sp, kitchen_sp, _) = den_and_kitchen();
        ready(&mut r.service);
        eventually("the kitchen came down", || kitchen_sp.state().volume <= 20);
        // someone turns it up, and at the same moment the kitchen's address goes to another speaker
        kitchen_sp.knows("192.0.2.61", "RINCON_DEN");
        kitchen_sp.edit(|s| s.volume = 60);
        let before = kitchen_sp.writes().len();
        eventually("the swap was seen", || {
            r.service.pass();
            !r.store.load_left().is_empty()
        });
        thread::sleep(Duration::from_millis(100));
        assert_eq!((kitchen_sp.state().volume, kitchen_sp.writes().len()), (60, before), "no write went to the other speaker");
        r.service.end();
    }

    #[test]
    fn a_soft_alarm_does_not_climb_in_a_room_whose_address_answers_as_another_speaker() {
        let (mut r, sp) = one();
        sp.edit(|s| s.volume = 10);
        sp.set_now(NowPlaying { state: Play::Stopped, ..Default::default() });
        sp.set_clock(Some(SpeakerTime::weekday_at(2, TimeOfDay { hour: 7, minute: 1 })));
        soft::add(&*sp, &*r.store, &den(), TimeOfDay { hour: 7, minute: 0 }, &Recurrence::Daily, 30, None, Duration::from_secs(600)).unwrap();
        sp.knows(&den().address, "RINCON_KITCHEN");
        ready(&mut r.service);
        sp.set_now(NowPlaying { state: Play::Playing, ..Default::default() });
        thread::sleep(Duration::from_millis(200));
        assert!(sp.volumes_written().is_empty() && sp.state().volume == 10, "{:?}", sp.volumes_written());
        r.service.end();
    }

    #[test]
    fn two_rooms_that_swapped_addresses_are_both_found_and_neither_change_is_lost() {
        for _ in 0..30 {
            let (r, den_sp, kitchen_sp, kitchen) = den_and_kitchen();
            // the den is at .63 now and the kitchen at .64: every speaker says so, and answers as itself there
            let (den_new, kitchen_new) = (Player::new("192.0.2.63", "RINCON_DEN", "Den"), Player::new("192.0.2.64", "RINCON_KITCHEN", "Kitchen"));
            let layout = vec![den_new.clone(), kitchen_new.clone()];
            for sp in [&den_sp, &kitchen_sp] {
                sp.set_layout_rooms(layout.clone());
                sp.knows("192.0.2.63", "RINCON_DEN");
                sp.knows("192.0.2.64", "RINCON_KITCHEN");
            }
            let make = Arc::new(Fakes { speakers: BTreeMap::from([(den().uuid, den_sp.clone()), (kitchen.uuid.clone(), kitchen_sp.clone())]), waits: Arc::default(), stuck: Arc::default(), panics: Arc::default() });
            let house = vec![den(), kitchen.clone()];
            let (a, b) = (thread::spawn({ let (m, s, h) = (make.clone(), r.store.clone(), house.clone()); move || relocate(&den(), &h, &*m, &*s) }), thread::spawn({ let (m, s, h) = (make.clone(), r.store.clone(), house.clone()); let k = kitchen.clone(); move || relocate(&k, &h, &*m, &*s) }));
            assert!(matches!(a.join().unwrap(), Relocated::Found(_)) && matches!(b.join().unwrap(), Relocated::Found(_)));
            let kept: Vec<String> = r.store.remembered_house().into_iter().map(|p| p.address).collect();
            assert_eq!(kept, ["192.0.2.63", "192.0.2.64"], "one of the two changes was lost");
        }
    }

    #[test]
    fn a_moved_entry_that_could_not_be_written_is_kept_at_the_next_check() {
        let (mut r, den_sp, _k, _) = den_and_kitchen();
        swap_den(&den_sp);
        r.store.fail_left.store(true, Ordering::SeqCst);
        ready(&mut r.service);
        for _ in 0..5 {
            r.service.pass();
            thread::sleep(Duration::from_millis(10));
        }
        assert!(r.store.load_left().is_empty() && !r.said.lock().unwrap().iter().any(|l| l.contains("Another speaker")), "not told, so not counted as told");
        r.store.fail_left.store(false, Ordering::SeqCst);
        eventually("kept at the next check", || {
            r.service.pass();
            !r.store.load_left().is_empty()
        });
        eventually("and said", || r.said.lock().unwrap().iter().any(|l| l.contains("Another speaker")));
        r.service.end();
    }

    #[test]
    fn a_list_that_cannot_be_written_does_not_stop_a_healthy_room_and_the_message_comes_when_it_can() {
        use crate::app::auto::Auto;
        let (mut r, _den_sp, kitchen_sp, kitchen) = den_and_kitchen();
        // an old note of the kitchen
        let mut run = Auto::default();
        run.tick(&*kitchen_sp, &*r.store, &[Rule::parse_line("any 12:00-13:00 late").unwrap()], 12 * 60, Duration::ZERO).unwrap();
        run.keep_note(&*kitchen_sp, &*r.store);
        std::mem::forget(run);
        let mut note = r.store.load_note(&kitchen.uuid).unwrap().unwrap();
        note.since = unix_now() - crate::domain::note::STALE_AFTER - 3600;
        r.store.save_note(&note).unwrap();
        r.store.fail_left.store(true, Ordering::SeqCst);
        kitchen_sp.edit(|s| s.volume = 50);
        ready(&mut r.service);
        // the ceiling of the kitchen works at once, and the loop's own note does not replace the old one
        eventually("the ceiling pulled the kitchen down", || kitchen_sp.state().volume <= 20);
        assert!(r.store.load_note(&crate::app::ports::stale_slot(&kitchen.uuid)).unwrap().is_some(), "the old note waits aside");
        assert!(r.store.load_left().is_empty());
        r.store.fail_left.store(false, Ordering::SeqCst);
        eventually("the message was entered", || {
            r.service.pass();
            r.store.load_left().len() == 1 && r.store.load_note(&crate::app::ports::stale_slot(&kitchen.uuid)).unwrap().is_none()
        });
        assert_eq!(r.store.load_left()[0].why, Why::TooOld);
        r.service.end();
    }

    #[test]
    fn a_house_list_that_is_busy_is_not_a_room_that_was_not_found() {
        let (r, den_sp, kitchen_sp, kitchen) = den_and_kitchen();
        let moved = Player::new("192.0.2.63", "RINCON_DEN", "Den");
        kitchen_sp.set_layout_rooms(vec![moved.clone(), kitchen.clone()]);
        kitchen_sp.knows("192.0.2.63", "RINCON_DEN");
        let make = Fakes { speakers: BTreeMap::from([(den().uuid, den_sp), (kitchen.uuid.clone(), kitchen_sp)]), waits: Arc::default(), stuck: Arc::default(), panics: Arc::default() };
        let held = r.store.lock_raw("service-house").unwrap().got().unwrap();
        assert_eq!(relocate(&den(), &[den(), kitchen.clone()], &make, &*r.store), Relocated::Busy);
        assert_eq!(r.store.remembered_house()[0].address, "192.0.2.60", "nothing changed");
        drop(held);
        assert_eq!(relocate(&den(), &[den(), kitchen], &make, &*r.store), Relocated::Found(moved));
    }

    #[test]
    fn a_moved_entry_goes_when_the_room_answers_again_also_after_the_service_started_over() {
        let (mut r, den_sp, _k, _) = den_and_kitchen();
        // an earlier service kept this, and this one has never seen the room as lost
        r.store.add_left(&Left::new(&den().uuid, "Den", Why::Moved, unix_now(), 0, "")).unwrap();
        r.store.add_left(&Left::new("RINCON_OTHER", "Other", Why::Moved, unix_now(), 0, "")).unwrap();
        ready(&mut r.service);
        eventually("the den's entry is gone", || {
            r.service.pass();
            r.store.load_left().iter().all(|l| l.uuid != den().uuid)
        });
        assert_eq!(r.store.load_left().len(), 1, "another room's entry stays");
        assert!(den_sp.writes().is_empty());
        r.service.end();
    }

    #[test]
    fn a_room_found_at_its_new_address_is_kept_there_and_a_wrong_answer_is_not_believed() {
        let (r, den_sp, kitchen_sp, kitchen) = den_and_kitchen();
        let office = Player::new("192.0.2.62", "RINCON_OFFICE", "Office");
        let moved = Player::new("192.0.2.63", "RINCON_DEN", "Den");
        let make = Fakes { speakers: BTreeMap::from([(den().uuid, den_sp.clone()), (kitchen.uuid.clone(), kitchen_sp.clone())]), waits: Arc::default(), stuck: Arc::default(), panics: Arc::default() };
        // the kitchen says the den is at .63, but nothing there answers as the den yet
        kitchen_sp.set_layout_rooms(vec![moved.clone(), kitchen.clone(), office]);
        assert_eq!(relocate(&den(), &[den(), kitchen.clone()], &make, &*r.store), Relocated::NotFound);
        assert_eq!(r.store.remembered_house()[0].address, "192.0.2.60");
        kitchen_sp.knows("192.0.2.63", "RINCON_DEN");
        assert_eq!(relocate(&den(), &[den(), kitchen.clone()], &make, &*r.store), Relocated::Found(moved));
        assert_eq!(r.store.remembered_house()[0].address, "192.0.2.63");
        assert_eq!(r.store.remembered().unwrap().address, "192.0.2.63", "the picked room too");
    }

    #[test]
    fn what_a_killed_service_left_is_not_put_back_into_a_swapped_speaker_by_remove_and_the_note_stays() {
        use crate::app::auto::Auto;
        let (r, den_sp, _k, _) = den_and_kitchen();
        let mut run = Auto::default();
        run.tick(&*den_sp, &*r.store, &[Rule::parse_line("any 12:00-13:00 late").unwrap()], 12 * 60, Duration::ZERO).unwrap();
        run.keep_note(&*den_sp, &*r.store);
        std::mem::forget(run);
        assert!(den_sp.state().night);
        swap_den(&den_sp);
        let writes = den_sp.writes().len();
        let speaker_for = |_: &Player| -> Box<dyn Speaker> { Box::new(den_sp.clone()) };
        let said = put_back_rooms(&*r.store, &speaker_for, &[den()]);
        assert_eq!(den_sp.writes().len(), writes, "nothing was written");
        assert!(den_sp.state().night && r.store.note_count() == 1, "the note stays");
        assert!(said.iter().any(|l| l.contains("Another speaker answers")), "{said:?}");
        // the den answers as itself again: now it is put back
        den_sp.knows(&den().address, "RINCON_DEN");
        let said = put_back_rooms(&*r.store, &speaker_for, &[den()]);
        assert!(!den_sp.state().night && r.store.note_count() == 0, "{said:?}");
    }

    #[test]
    fn a_note_older_than_a_day_is_kept_for_a_person_who_is_shown_it_once_in_the_status() {
        use crate::app::auto::Auto;
        let (mut r, sp) = one();
        sp.edit(|s| s.format = AudioFormat(59));
        let mut run = Auto::default();
        run.tick(&*sp, &*r.store, &[Rule::parse_line("tv late").unwrap()], 12 * 60, Duration::ZERO).unwrap();
        run.keep_note(&*sp, &*r.store);
        std::mem::forget(run);
        let mut note = r.store.load_note(&den().uuid).unwrap().unwrap();
        note.since = unix_now() - crate::domain::note::STALE_AFTER - 3600;
        r.store.save_note(&note).unwrap();
        ready(&mut r.service);
        eventually("the person has it", || {
            r.service.pass();
            !r.store.load_left().is_empty()
        });
        r.service.end();
        assert!(sp.state().night, "nothing is written from a note that old");
        assert_eq!(r.store.note_count(), 0);
        let (text, shown) = status_text(&Item(Mutex::new(None)), &*r.store, Path::new("/x/sonostune"), unix_now()).unwrap();
        assert!(text.contains("needs you to look at this") && text.contains("Den") && text.contains("25 hours") && text.contains("Sonos app"), "{text}");
        assert!(!text.contains("note") && !text.contains(" run "), "{text}");
        assert_eq!(r.store.load_left().len(), 1, "looking does not take it away: the output may not have reached anyone");
        assert!(!text.contains("shown once"), "that is said only once they are taken away: {text}");
        assert!(seen(&*r.store, &shown));
        assert!(r.store.load_left().is_empty());
        let (text, _) = status_text(&Item(Mutex::new(None)), &*r.store, Path::new("/x/sonostune"), unix_now()).unwrap();
        assert!(!text.contains("needs you to look at this"), "{text}");
    }

    #[test]
    fn got_it_in_the_window_says_when_the_entry_could_not_be_taken_away_and_keeps_it() {
        use std::sync::atomic::Ordering::SeqCst;
        let store = MemStore::default();
        let entry = Left::new("RINCON_A", "Den", Why::Moved, unix_now(), 0, "");
        store.add_left(&entry).unwrap();
        store.fail_clear_left.store(true, SeqCst);
        let said = got_it(&store, &entry).expect("it failed, so the person is told");
        assert!(said.contains("could not take that message away") && said.contains("Try again"), "{said}");
        assert_eq!(store.load_left().len(), 1, "the entry stays, so it is shown again");
        store.fail_clear_left.store(false, SeqCst);
        assert_eq!(got_it(&store, &entry), None);
        assert!(store.load_left().is_empty());
    }

    #[test]
    fn the_got_it_failure_goes_when_its_entry_goes_and_does_not_land_on_a_new_one() {
        use std::sync::atomic::Ordering::SeqCst;
        let store = MemStore::default();
        let old = Left::new("RINCON_A", "Den", Why::Moved, unix_now(), 0, "");
        let new = Left::new("RINCON_B", "Kitchen", Why::Moved, unix_now(), 0, "");
        store.add_left(&old).unwrap();
        store.fail_clear_left.store(true, SeqCst);
        let mut failed: Failed = got_it(&store, &old).map(|why| (old.clone(), why));
        keep_failure(&mut failed, &store.load_left());
        assert!(failed.is_some(), "still the same entry: the text stays");
        // the list empties another way, and a new entry arrives
        store.fail_clear_left.store(false, SeqCst);
        assert!(seen(&store, std::slice::from_ref(&old)));
        keep_failure(&mut failed, &store.load_left());
        assert!(failed.is_none(), "the entry is gone, so is the text");
        store.add_left(&new).unwrap();
        keep_failure(&mut failed, &store.load_left());
        assert!(failed.is_none(), "no old text under a new entry");
        // a failure of one entry does not hang on another that is shown with it
        store.add_left(&old).unwrap();
        let mut failed: Failed = Some((old.clone(), "x".into()));
        keep_failure(&mut failed, std::slice::from_ref(&new));
        assert!(failed.is_none());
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
        ready(&mut r.service);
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
        ready(&mut r.service);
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
        ready(&mut r.service);
        eventually("the rule switched", || sp.state().night);
        pause(&*r.store, 5, unix_now()).unwrap();
        ready(&mut r.service);
        assert!(r.service.paused());
        eventually("the sound is back and the room is let go", || {
            let free = r.store.lock_auto(&den().uuid).unwrap().got().is_some();
            free && !sp.state().night
        });
        resume(&*r.store, unix_now()).unwrap();
        ready(&mut r.service);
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
            ready(&mut r.service);
            thread::sleep(Duration::from_millis(30));
        }
        assert!(!sp.state().night && sp.writes().is_empty(), "nothing is written to a room another sonostune looks after");
        let told = r.said.lock().unwrap().iter().filter(|l| l.contains("already looking after")).count();
        assert!(told <= 4, "{told}");
        r.store.foreign.lock().unwrap().clear();
        eventually("the service took the room once it was free", || {
            ready(&mut r.service);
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
        ready(&mut r.service);
        eventually("the rule switched", || den_sp.state().night);
        assert_eq!(r.service.rooms(), 2);
        r.store.remember_house(&[kitchen]);
        ready(&mut r.service);
        assert_eq!(r.service.rooms(), 1);
        eventually("dropping the room put the sound back", || !den_sp.state().night);
        r.service.end();
    }

    #[test]
    fn a_service_that_knows_no_rooms_says_so_once_and_does_nothing() {
        let said = Arc::new(Mutex::new(Vec::new()));
        let lines = said.clone();
        let say: Say = Arc::new(move |s: &str| lines.lock().unwrap().push(s.to_string()));
        let make = Fakes { speakers: BTreeMap::new(), waits: Arc::new(AtomicUsize::new(0)), stuck: Arc::default(), panics: Arc::default() };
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

    /// A fake wake that blocks for a long time on every wait, like a speaker that does not answer.
    struct Stuck;

    impl Wake for Stuck {
        fn wait(&mut self, _: Duration) -> bool {
            thread::sleep(Duration::from_millis(1500));
            true
        }
    }

    /// A wake that panics the first time it is used.
    struct Panics;

    impl Wake for Panics {
        fn wait(&mut self, _: Duration) -> bool {
            panic!("a bug in the loop");
        }
    }

    #[test]
    fn a_kill_in_a_room_no_rule_wants_is_put_back_when_the_service_starts() {
        use crate::app::auto::Auto;
        let (mut r, sp) = one();
        sp.edit(|s| s.format = AudioFormat(59));
        // a run that was killed: it switched the profile and left its note. The rules were removed since (and so were switched off).
        let mut run = Auto::default();
        run.tick(&*sp, &*r.store, &[Rule::parse_line("tv late").unwrap()], 12 * 60, Duration::ZERO).unwrap();
        run.keep_note(&*sp, &*r.store);
        assert!(sp.state().night && r.store.note_count() == 1);
        std::mem::forget(run);
        r.store.save_auto(&AutoFile::default()).unwrap();
        ready(&mut r.service);
        eventually("the sound was put back", || !sp.state().night && r.store.note_count() == 0);
        assert!(r.said.lock().unwrap().iter().any(|l| l.starts_with("Den: ")), "{:?}", r.said.lock().unwrap());
        r.service.end();
    }

    #[test]
    fn a_speaker_that_is_not_back_keeps_its_note_and_nothing_new_starts_there() {
        use crate::app::auto::Auto;
        let (mut r, sp) = one();
        sp.edit(|s| s.format = AudioFormat(59));
        let mut run = Auto::default();
        run.tick(&*sp, &*r.store, &[Rule::parse_line("tv late").unwrap()], 12 * 60, Duration::ZERO).unwrap();
        run.keep_note(&*sp, &*r.store);
        std::mem::forget(run);
        tv_rule(&r.store);
        sp.fail_writes_of(crate::domain::Setting::Night);
        r.service.pass();
        thread::sleep(Duration::from_millis(150));
        r.service.pass();
        assert_eq!(r.store.note_count(), 1, "the note stays while it can't be put back");
        assert!(r.service.rooms.values().all(|room| room.rules.is_none()), "no loop starts on top of it");
        r.service.end();
    }

    #[test]
    fn a_room_that_leaves_or_stops_does_not_hold_up_the_other_rooms() {
        let den_sp = Arc::new(FakeSpeaker::with_player(den()));
        let kitchen = Player::new("192.0.2.61", "RINCON_KITCHEN", "Kitchen");
        let kitchen_sp = Arc::new(FakeSpeaker::with_player(kitchen.clone()));
        den_sp.edit(|s| s.volume = 50);
        let mut r = rig(&[(den(), den_sp.clone()), (kitchen.clone(), kitchen_sp)]);
        // the kitchen's loop is stuck on a speaker that does not answer: ending it would take seconds
        r.stuck.lock().unwrap().push(kitchen.uuid.clone());
        ceiling_of(&r.store, &kitchen, 20);
        ceiling_of(&r.store, &den(), 20);
        ready(&mut r.service);
        eventually("the den came down", || den_sp.state().volume <= 20);
        thread::sleep(Duration::from_millis(100));
        // the kitchen leaves the house, and a pause is on for the others: neither waits for the stuck loop
        r.store.remember_house(&[den()]);
        let at = Instant::now();
        ready(&mut r.service);
        pause(&*r.store, 5, unix_now()).unwrap();
        ready(&mut r.service);
        assert!(at.elapsed() < Duration::from_millis(900), "{:?}", at.elapsed());
        assert_eq!(r.service.rooms(), 1);
        r.service.end();
    }

    #[test]
    fn a_panic_in_a_rules_loop_puts_the_sound_back_says_so_and_the_loop_starts_again() {
        let (mut r, sp) = one();
        sp.edit(|s| s.format = AudioFormat(59));
        tv_rule(&r.store);
        r.panics.store(true, Ordering::SeqCst);
        ready(&mut r.service);
        eventually("the loop fell and put the sound back", || r.said.lock().unwrap().iter().any(|l| l.contains("internal error")) && !sp.state().night);
        assert_eq!(r.store.note_count(), 0);
        // the next loop works: the service did not go down with it
        eventually("the loop was started again", || {
            ready(&mut r.service);
            sp.state().night
        });
        r.service.end();
        assert!(!sp.state().night);
    }

    #[test]
    fn a_room_that_is_asked_to_stand_down_puts_its_sound_back_lends_the_lock_and_takes_the_room_again() {
        let (r, sp) = one();
        sp.edit(|s| s.format = AudioFormat(59));
        tv_rule(&r.store);
        let Rig { store, mut service, .. } = r;
        let _service_lock = take_lock(&*store).unwrap().unwrap();
        let stop = AtomicBool::new(false);
        let uuid = den().uuid;
        thread::scope(|sc| {
            let run = sc.spawn(|| service.run(&stop));
            eventually("the rule switched", || sp.state().night);
            // a measurement asks
            let guard = crate::app::auto::measure_guard(&*store, &uuid, "Den").expect("the service made room");
            assert!(!sp.state().night, "its sound was put back before it let go");
            assert_eq!(store.note_count(), 0);
            thread::sleep(Duration::from_millis(150));
            assert!(!sp.state().night, "and it keeps its hands off while the job has the room");
            drop(guard);
            eventually("the service has the room again", || sp.state().night);
            stop.store(true, Ordering::SeqCst);
            run.join().unwrap();
        });
        assert!(!sp.state().night, "ended: the sound is back");
    }

    #[test]
    fn a_pause_and_a_job_stop_the_soft_climb_of_the_room_while_it_is_held() {
        let (mut r, sp) = one();
        sp.edit(|s| s.volume = 10);
        sp.set_now(NowPlaying { state: Play::Stopped, ..Default::default() });
        soft::add(&*sp, &*r.store, &den(), TimeOfDay { hour: 7, minute: 0 }, &Recurrence::Daily, 30, None, Duration::from_secs(600)).unwrap();
        ready(&mut r.service);
        assert!(r.service.rooms.values().all(|room| room.soft.is_some()));
        let ask = r.store.ask_service_for_room(&den().uuid).unwrap().unwrap();
        ready(&mut r.service);
        assert!(r.service.rooms.values().all(|room| room.soft.is_none()), "no climb while a job has the room");
        drop(ask);
        eventually("the climb comes back", || {
            r.service.pass();
            r.service.rooms.values().all(|room| room.soft.is_some())
        });
        pause(&*r.store, 5, unix_now()).unwrap();
        ready(&mut r.service);
        assert!(r.service.rooms.values().all(|room| room.soft.is_none()));
        r.service.end();
    }

    #[test]
    fn a_job_with_no_service_takes_the_room_at_once_and_a_service_that_never_answers_is_not_waited_for_ever() {
        let store = MemStore::default();
        assert!(matches!(lock_for_job_within(&store, "RINCON_A", Duration::from_millis(50)).unwrap(), LockOutcome::Got(_)));
        // a service that holds the room and never lets go
        let _service = take_lock(&store).unwrap().unwrap();
        let _room = store.lock_auto("RINCON_A").unwrap().got().unwrap();
        let at = Instant::now();
        assert!(!matches!(lock_for_job_within(&store, "RINCON_A", Duration::from_millis(200)).unwrap(), LockOutcome::Got(_)));
        assert!(at.elapsed() < Duration::from_secs(2));
        assert!(!store.service_asked("RINCON_A"), "the ask is withdrawn");
        // another sonostune's loop with no service running is a plain refusal at once
        drop(_service);
        let at = Instant::now();
        assert!(!matches!(lock_for_job_within(&store, "RINCON_A", Duration::from_secs(5)).unwrap(), LockOutcome::Got(_)));
        assert!(at.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn remove_asks_a_running_service_to_end_and_only_then_takes_the_item_away() {
        let store = Arc::new(MemStore::default());
        let item = Item(Mutex::new(Some("/a/sonostune".into())));
        let lock = take_lock(&*store).unwrap().unwrap();
        let st = store.clone();
        // a service that ends when asked
        let ends = thread::spawn(move || {
            while st.service_stop_request().is_none() {
                thread::sleep(Duration::from_millis(5));
            }
            drop(lock);
        });
        let mut looked = 0;
        let said = remove(&item, &*store, Path::new("/a/sonostune"), Duration::from_secs(5), &mut || {
            looked += 1;
            Vec::new()
        })
        .unwrap();
        ends.join().unwrap();
        assert_eq!(looked, 1, "the rooms are looked at even when it ended by itself: a note may be left");
        assert!(!said.contains("by force") && !said.contains("had not put everything back"), "nothing was left: {said}");
        assert_eq!(item.check(Path::new("/a/sonostune")).unwrap(), Installed::No);
        assert_eq!(store.service_stop_request(), None, "the request is taken back");
    }

    #[test]
    fn a_service_that_ended_by_itself_but_left_a_note_has_it_put_back_by_remove() {
        let store = Arc::new(MemStore::default());
        let item = Item(Mutex::new(Some("/a/sonostune".into())));
        let lock = take_lock(&*store).unwrap().unwrap();
        let st = store.clone();
        let ends = thread::spawn(move || {
            while st.service_stop_request().is_none() {
                thread::sleep(Duration::from_millis(5));
            }
            drop(lock);
        });
        let said = remove(&item, &*store, Path::new("/a/sonostune"), Duration::from_secs(5), &mut || vec!["Den: put back.".to_string()]).unwrap();
        ends.join().unwrap();
        assert!(said.contains("had not put everything back by itself") && said.ends_with("Den: put back."), "{said}");
        assert!(!said.contains("by force"), "it did end by itself: {said}");
        assert_eq!(item.check(Path::new("/a/sonostune")).unwrap(), Installed::No);
    }

    #[test]
    fn the_waits_of_a_stop_are_each_longer_than_the_one_inside_it() {
        // a loop waits up to PATIENCE for a job to give the room back, then puts the sound back: the service waits longer than that
        assert!(END_WAIT > super::super::lease::PATIENCE, "the service ends before a lent room is back");
        // the login items let it end by itself for longer than its own wait, and remove waits as long as that too
        assert!(Duration::from_secs(u64::from(crate::domain::service::STOP_SECONDS)) > END_WAIT);
        assert!(REMOVE_WAIT > END_WAIT);
        assert!(Duration::from_secs(u64::from(crate::domain::service::STOP_SECONDS)) > REMOVE_WAIT);
    }

    #[test]
    fn remove_looks_in_every_room_for_what_a_service_that_would_not_end_left() {
        let store = MemStore::default();
        let item = Item(Mutex::new(Some("/a/sonostune".into())));
        let _stubborn = take_lock(&store).unwrap().unwrap();
        let mut looked = 0;
        let said = remove(&item, &store, Path::new("/a/sonostune"), Duration::from_millis(100), &mut || {
            looked += 1;
            vec!["Den: put back.".to_string()]
        })
        .unwrap();
        assert_eq!(looked, 1);
        assert!(said.contains("by force") && said.ends_with("Den: put back."), "{said}");
        assert_eq!(item.check(Path::new("/a/sonostune")).unwrap(), Installed::No);
    }

    #[test]
    fn a_recovery_works_under_the_lock_it_was_given_and_takes_no_second_one() {
        use crate::app::auto::Auto;
        let sp = Arc::new(FakeSpeaker::with_player(den()));
        sp.edit(|s| s.format = AudioFormat(59));
        let store = MemStore::default();
        // a run that was killed left its note
        let mut run = Auto::default();
        run.tick(&*sp, &store, &[Rule::parse_line("tv late").unwrap()], 12 * 60, Duration::ZERO).unwrap();
        run.keep_note(&*sp, &store);
        std::mem::forget(run);
        assert!(sp.state().night && store.note_count() == 1);
        let lock = store.lock_auto(&den().uuid).unwrap().got().unwrap();
        // a lock that can't be taken again: only the one that was handed over works
        store.fail_locks.store(true, Ordering::SeqCst);
        let done = AtomicBool::new(false);
        recover_room(&*sp, &store, &Gate::default(), Duration::from_millis(5), &done, &|_| {}, Some(lock));
        assert!(done.load(Ordering::SeqCst));
        assert!(!sp.state().night, "the sound is back");
        assert_eq!(store.note_count(), 0);
        store.fail_locks.store(false, Ordering::SeqCst);
        assert!(store.lock_auto(&den().uuid).unwrap().got().is_some(), "and the lock went with it");
    }

    #[test]
    fn a_recovery_that_cannot_reach_the_speaker_asks_less_and_less_often() {
        let every = Duration::from_secs(5);
        assert_eq!([0, 1, 2, 3, 100].map(|t| recover_wait(t, every).as_secs()), [5, 15, 60, 60, 60]);
        assert_eq!(recover_wait(u32::MAX, every), Duration::from_secs(60));
    }

    #[test]
    fn the_history_looks_at_a_room_that_plays_nothing_less_often_but_never_more_often_than_asked() {
        let (every, idle) = (Duration::from_secs(5), Duration::from_secs(20));
        assert_eq!(record_wait(true, every, idle), every);
        assert_eq!(record_wait(false, every, idle), idle);
        assert_eq!(record_wait(false, Duration::from_secs(30), idle), Duration::from_secs(30));
    }

    #[test]
    fn a_gate_wakes_a_sleeper_at_once_and_a_stopped_gate_does_not_sleep() {
        let gate = Arc::new(Gate::default());
        let g = gate.clone();
        let sleeper = thread::spawn(move || {
            let at = Instant::now();
            let kept_sleeping = g.nap(Duration::from_secs(30));
            (kept_sleeping, at.elapsed())
        });
        thread::sleep(Duration::from_millis(50));
        gate.stop();
        let (kept_sleeping, took) = sleeper.join().unwrap();
        assert!(!kept_sleeping && took < Duration::from_secs(5), "{took:?}");
        let at = Instant::now();
        assert!(!gate.nap(Duration::from_secs(30)) && at.elapsed() < Duration::from_secs(1));
        // an ordinary wait runs its time out and says it was not stopped
        assert!(Gate::default().nap(Duration::from_millis(20)));
    }

    #[test]
    fn the_settings_are_read_again_only_after_their_time_and_a_pause_is_still_seen() {
        let kitchen = Player::new("192.0.2.61", "RINCON_KITCHEN", "Kitchen");
        let (den_sp, kitchen_sp) = (Arc::new(FakeSpeaker::with_player(den())), Arc::new(FakeSpeaker::with_player(kitchen.clone())));
        let mut r = rig(&[(den(), den_sp), (kitchen.clone(), kitchen_sp)]);
        r.store.remember_house(&[den()]);
        r.service.config_every = Duration::from_secs(3600);
        r.service.pass();
        assert_eq!(r.service.rooms(), 1);
        // a room that joined the house is not seen until the settings are read again
        r.store.remember_house(&[den(), kitchen]);
        r.service.pass();
        assert_eq!(r.service.rooms(), 1, "the settings were read a moment ago");
        r.service.config_at = None;
        r.service.pass();
        assert_eq!(r.service.rooms(), 2);
    }

    #[test]
    fn a_request_to_end_from_before_the_service_started_is_not_for_it() {
        let (mut r, _sp) = one();
        r.store.set_service_stop_request(Some(unix_now().saturating_sub(100))).unwrap();
        let stop = AtomicBool::new(false);
        let store = r.store.clone();
        thread::scope(|sc| {
            let run = sc.spawn(|| r.service.run(&stop));
            thread::sleep(Duration::from_millis(100));
            assert!(!run.is_finished(), "an old request is ignored");
            store.set_service_stop_request(Some(unix_now())).unwrap();
            let until = Instant::now() + Duration::from_secs(5);
            while !run.is_finished() && Instant::now() < until {
                thread::sleep(Duration::from_millis(10));
            }
            assert!(run.is_finished(), "a new one ends it");
            stop.store(true, Ordering::SeqCst);
        });
    }

    /// A login item that can't be taken away.
    struct Stuck2(Item);

    impl LoginItem for Stuck2 {
        fn check(&self, exe: &Path) -> R<Installed> {
            self.0.check(exe)
        }
        fn install(&self, exe: &Path) -> R<()> {
            self.0.install(exe)
        }
        fn remove(&self) -> R<()> {
            Err("Access is denied.".into())
        }
    }

    #[test]
    fn a_login_item_that_cannot_be_taken_away_still_gets_the_rooms_looked_at_and_the_pause_ended() {
        let store = MemStore::default();
        let item = Stuck2(Item(Mutex::new(Some("/a/sonostune".into()))));
        let _stubborn = take_lock(&store).unwrap().unwrap();
        pause(&store, 10, unix_now()).unwrap();
        let mut looked = 0;
        let e = remove(&item, &store, Path::new("/a/sonostune"), Duration::from_millis(100), &mut || {
            looked += 1;
            vec!["Den: put back.".to_string()]
        })
        .unwrap_err()
        .to_string();
        assert_eq!(looked, 1);
        assert!(e.starts_with("Access is denied.") && e.contains("by force") && e.ends_with("Den: put back."), "{e}");
        assert_eq!(store.service_pause_until(), None);
        // a service that ended by itself and an item that can't go: the plain error
        drop(_stubborn);
        let e = remove(&item, &store, Path::new("/a/sonostune"), Duration::from_millis(100), &mut || panic!("nothing ran")).unwrap_err().to_string();
        assert_eq!(e, "Access is denied.");
    }

    #[test]
    fn when_every_room_was_fine_the_hard_stop_says_nothing_needed_putting_back() {
        let store = MemStore::default();
        let item = Item(Mutex::new(Some("/a/sonostune".into())));
        let _stubborn = take_lock(&store).unwrap().unwrap();
        let said = remove(&item, &store, Path::new("/a/sonostune"), Duration::from_millis(50), &mut Vec::new).unwrap();
        assert!(said.contains("by force. Nothing needed putting back."), "{said}");
    }

    #[test]
    fn a_room_another_program_holds_while_the_service_runs_is_busy_after_a_short_grace() {
        let store = MemStore::default();
        let _service = take_lock(&store).unwrap().unwrap();
        let _other = store.lock_auto("RINCON_A").unwrap().got().unwrap();
        // the service has no marker on this room: it is not the service's to give back
        let at = Instant::now();
        assert!(!matches!(lock_for_job_within(&store, "RINCON_A", Duration::from_secs(5)).unwrap(), LockOutcome::Got(_)));
        assert!(at.elapsed() < Duration::from_secs(2), "{:?}", at.elapsed());
        assert!(!store.service_asked("RINCON_A"));
    }

    #[test]
    fn a_note_left_by_a_job_killed_in_a_room_with_no_rule_is_put_back_while_the_service_runs() {
        use crate::app::auto::Auto;
        let (mut r, sp) = one();
        sp.edit(|s| s.format = AudioFormat(59));
        ready(&mut r.service);
        // no rule and no ceiling: nothing of ours holds the room. A run that was killed leaves its note now.
        let mut run = Auto::default();
        run.tick(&*sp, &*r.store, &[Rule::parse_line("tv late").unwrap()], 12 * 60, Duration::ZERO).unwrap();
        run.keep_note(&*sp, &*r.store);
        std::mem::forget(run);
        assert!(sp.state().night && r.store.note_count() == 1);
        eventually("the note was put back without a restart", || {
            r.service.pass();
            !sp.state().night && r.store.note_count() == 0
        });
        r.service.end();
    }

    #[test]
    fn a_room_that_a_live_run_holds_keeps_its_note() {
        use crate::app::auto::Auto;
        let (mut r, sp) = one();
        sp.edit(|s| s.format = AudioFormat(59));
        ready(&mut r.service);
        let mut run = Auto::default();
        run.tick(&*sp, &*r.store, &[Rule::parse_line("tv late").unwrap()], 12 * 60, Duration::ZERO).unwrap();
        run.keep_note(&*sp, &*r.store);
        let _alive = r.store.lock_auto(&den().uuid).unwrap().got().unwrap();
        for _ in 0..5 {
            r.service.pass();
            thread::sleep(Duration::from_millis(20));
        }
        assert!(sp.state().night && r.store.note_count() == 1, "a live holder's note is its own");
        r.service.end();
    }

    #[test]
    fn a_job_in_this_program_is_not_waited_for_unless_the_service_holds_the_room() {
        let store = MemStore::default();
        let _service = take_lock(&store).unwrap().unwrap();
        let _job = store.lock_auto("RINCON_A").unwrap().got().unwrap();
        let at = Instant::now();
        let e = lock_for_job_within(&store, "RINCON_A", Duration::from_secs(5)).unwrap();
        assert!(matches!(e, LockOutcome::HeldHere));
        assert!(at.elapsed() < Duration::from_millis(500), "{:?}", at.elapsed());
        assert!(!store.service_asked("RINCON_A"), "nothing was asked");
    }

    #[test]
    fn two_jobs_back_to_back_and_the_service_resumes_soon_after_without_talking_to_itself() {
        let (r, sp) = one();
        sp.edit(|s| s.format = AudioFormat(59));
        tv_rule(&r.store);
        let Rig { store, mut service, said, .. } = r;
        let _service_lock = take_lock(&*store).unwrap().unwrap();
        let stop = AtomicBool::new(false);
        let uuid = den().uuid;
        thread::scope(|sc| {
            let run = sc.spawn(|| service.run(&stop));
            eventually("the rule switched", || sp.state().night);
            let a = crate::app::auto::measure_guard(&*store, &uuid, "Den").unwrap();
            drop(a);
            // the second job takes the lock before the service has seen that the first one is done
            let b = lock_for_job(&*store, &uuid).unwrap();
            assert!(matches!(b, LockOutcome::Got(_)));
            thread::sleep(Duration::from_millis(300));
            assert!(!sp.state().night);
            drop(b);
            let at = Instant::now();
            eventually("the service has the room again", || sp.state().night);
            assert!(at.elapsed() < Duration::from_secs(3), "{:?}", at.elapsed());
            stop.store(true, Ordering::SeqCst);
            run.join().unwrap();
        });
        assert!(said.lock().unwrap().iter().all(|l| !l.contains("looks after")), "{:?}", said.lock().unwrap());
    }

    #[test]
    fn a_climb_that_was_stopped_is_waited_for_before_the_next_one_starts() {
        let (mut r, _sp) = one();
        ready(&mut r.service);
        // a climb that ends only when the test says so
        let (let_go, held) = channel::<()>();
        let slow = Worker::start(move |_| { let _ = held.recv(); }, || {});
        r.service.rooms.values_mut().next().unwrap().soft = Some(slow);
        let ask = r.store.ask_service_for_room(&den().uuid).unwrap().unwrap();
        r.service.pass();
        assert!(r.service.rooms.values().all(|room| room.soft.is_none() && room.soft_ending.is_some()));
        drop(ask);
        r.service.pass();
        assert!(r.service.rooms.values().all(|room| room.soft.is_none()), "the old climb is still ending");
        let_go.send(()).unwrap();
        eventually("the next climb started", || {
            r.service.pass();
            r.service.rooms.values().all(|room| room.soft.is_some())
        });
        r.service.end();
    }

    #[test]
    fn a_program_in_a_place_that_goes_away_is_warned_about_and_a_path_with_a_line_break_is_refused() {
        for place in ["/Volumes/sonostune/sonostune.app/Contents/MacOS/sonostune", "/Users/me/Downloads/sonostune", "/home/me/code/sonostune/target/debug/sonostune", "C:\\Users\\me\\Downloads\\sonostune.exe"] {
            assert!(unsteady_place(Path::new(place)).is_some(), "{place}");
        }
        for place in ["/Applications/sonostune.app/Contents/MacOS/sonostune", "/usr/local/bin/sonostune", "/home/me/target/sonostune", "/opt/volumes/sonostune"] {
            assert!(unsteady_place(Path::new(place)).is_none(), "{place}");
        }
        let item = Item(Mutex::new(None));
        let said = install(&item, Path::new("/Volumes/x/sonostune")).unwrap();
        assert!(said.contains("installed and running") && said.contains("disk image or an outside drive") && said.contains("sonostune service install"), "{said}");
        assert!(!install(&Item(Mutex::new(None)), Path::new("/Applications/sonostune")).unwrap().contains("Careful"));
        // the first sentence ends before the warning starts, in a build folder as everywhere else
        for place in ["/Volumes/x/sonostune", "/Users/me/Downloads/sonostune", "/h/target/debug/sonostune"] {
            let said = install(&Item(Mutex::new(None)), Path::new(place)).unwrap();
            assert!(said.contains("sonostune service remove. Careful:"), "{place}: {said}");
        }
        assert_eq!(unsteady_place(Path::new("/Users/me/Downloads/x")), Some(Unsteady::Downloads));
        assert_eq!(unsteady_place(Path::new("/h/target/debug/x")), Some(Unsteady::Build));
        let bad = Item(Mutex::new(None));
        assert!(install(&bad, Path::new("/a/b\nc")).unwrap_err().to_string().contains("control character"));
        assert_eq!(bad.check(Path::new("/a/b\nc")).unwrap(), Installed::No, "nothing was written");
    }

    #[test]
    fn a_job_that_waits_for_the_service_says_so_once_for_the_window() {
        let store = MemStore::default();
        let _service = take_lock(&store).unwrap().unwrap();
        let _room = store.lock_auto("RINCON_Z").unwrap().got().unwrap();
        // not held here by the service: the ask is made and given up
        store.foreign.lock().unwrap().push("RINCON_Z".to_string());
        let _ = lock_for_job_within(&store, "RINCON_Z", Duration::from_millis(60)).unwrap();
        assert_eq!(take_asking().as_deref(), Some("Asking the background service to make room. One moment."));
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
        let lock = take_lock(&store).unwrap().unwrap();
        assert!(running(&store));
        assert!(take_lock(&store).unwrap().is_none(), "a second one ends quietly");
        drop(lock);
        assert!(!running(&store));
    }

    #[test]
    fn the_window_line_says_whether_it_runs() {
        let store = MemStore::default();
        let off = window_line(running(&store), Some("Den"));
        assert!(off.contains("is off") && off.contains("sonostune service install"), "{off}");
        let _lock = take_lock(&store).unwrap().unwrap();
        let on = window_line(running(&store), Some("Den"));
        assert!(on.contains("The background service runs") && on.contains("The rules follow Den."), "{on}");
        assert!(window_line(true, None).ends_with("closed."));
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
        let removed = remove(&item, &store, Path::new("/b/sonostune"), Duration::from_millis(100), &mut || panic!("nothing ran")).unwrap();
        assert!(removed.contains("stopped and removed") && removed.contains("sonostune service install"), "{removed}");
        assert_eq!(store.service_pause_until(), None, "the pause goes with it");
        assert!(remove(&item, &store, exe, Duration::from_millis(100), &mut || panic!("nothing ran")).unwrap().contains("not installed"));
    }

    #[test]
    fn the_status_says_what_it_does_in_every_state() {
        let say = |installed, running, paused| Status { installed, running, paused, room: None }.text();
        assert!(say(Installed::Unloaded, false, None).contains("not loaded"));
        assert!(Status { installed: Installed::Yes, running: true, paused: None, room: Some("Den".into()) }.text().ends_with("The rules follow Den."));
        assert!(!Status { installed: Installed::No, running: false, paused: None, room: Some("Den".into()) }.text().contains("Den"));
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
