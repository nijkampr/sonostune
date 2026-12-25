//! Volume that keeps up with a hand. A slider drag, a tap on plus or minus and a press of the phone's keys
//! can come far faster than a speaker answers. This takes them in at once and sends the speaker no more than
//! one request at a time: while one is on its way, the ones that follow are folded into one, and the last
//! level always wins. When the speaker is done, it is asked how loud it really is, and that is handed back,
//! so a window that showed a level the speaker did not take can put it right.
//!
//! The work itself is `volume::set`, `volume::set_room` and `volume::step`, so a group, the balance
//! between rooms and the undo step behave as everywhere else.

use std::collections::{HashMap, HashSet, VecDeque};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use super::control;
use super::mute;
use super::ports::{Speaker, Store};
use super::volume::{self, Levels, Way};
use crate::domain::{Player, Setting, Value};
use crate::i18n::msg;
use crate::R;

/// How far one tap on plus or minus, or one press of a phone key, moves the volume (on the speaker's 0 to 100).
pub const STEP: i64 = 1;

/// What a volume change is for.
#[derive(Clone, Debug, PartialEq)]
pub enum Aim {
    /// This room's own volume, whatever group it is in.
    Own,
    /// The whole group this room plays in, with the balance between the rooms kept. A room that plays on its
    /// own is the same as `Own`.
    Group,
    /// One room of the group.
    Room(Player),
}

impl Aim {
    /// Changes with the same key are folded into one; changes with different keys never are.
    fn key(&self) -> String {
        match self {
            Aim::Own => "own".into(),
            Aim::Group => "group".into(),
            Aim::Room(p) => format!("room:{}", p.uuid),
        }
    }
}

/// Where the volume should go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    /// To this level.
    Level(i64),
    /// Up or down by this much, from wherever the speaker is when the request gets there.
    Shift(i64),
}

/// One request, or several folded into one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    pub want: Want,
    /// Does this start a new undo step? When requests are folded, one that starts a step keeps the whole to
    /// one step: the first request of a drag must not lose its undo step because a later one replaced it.
    pub undoable: bool,
    /// The most a step up may take the volume to (the limit for the phone's keys, None: no limit). Only a step
    /// that goes up looks at it, and the speaker is asked how loud it is first, so what the window showed does not matter.
    pub limit: Option<i64>,
    /// Turn the sound back on once the volume is set (the room was muted). Folded requests keep it, so a drag
    /// that starts on a muted room sends one unmute and not one for every step.
    pub unmute: bool,
    /// How many requests this stands for.
    count: usize,
}

impl Request {
    pub fn new(want: Want, undoable: bool) -> Request {
        Request { want, undoable, limit: None, unmute: false, count: 1 }
    }

    /// The same request, held to a limit when it goes up.
    pub fn up_to(mut self, limit: Option<i64>) -> Request {
        self.limit = limit;
        self
    }

    /// The same request, and the sound is turned back on after the volume is set.
    pub fn and_unmute(mut self) -> Request {
        self.unmute = true;
        self
    }

    /// This request, then `later`, as one. A level wins over what came before it; a shift adds to it.
    pub fn then(self, later: Request) -> Request {
        let tightest = |a: Option<i64>, b: Option<i64>| match (a, b) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        let (want, limit) = match (self.want, later.want) {
            (_, Want::Level(v)) => (Want::Level(v.clamp(0, 100)), later.limit),
            // a step up from a level the person chose still stops at the limit, but never pulls that level down
            (Want::Level(v), Want::Shift(d)) => {
                let to = v + d;
                (Want::Level(later.limit.filter(|_| d > 0).map_or(to, |max| to.min(max.max(v))).clamp(0, 100)), None)
            }
            (Want::Shift(a), Want::Shift(b)) => (Want::Shift((a + b).clamp(-100, 100)), tightest(self.limit, later.limit)),
        };
        Request { want, undoable: self.undoable || later.undoable, limit, unmute: self.unmute || later.unmute, count: self.count + later.count }
    }
}

/// Requests that wait their turn: at most one per key, in the order the keys first came in.
#[derive(Default)]
pub struct Waiting {
    queue: VecDeque<(String, Aim, Request)>,
}

impl Waiting {
    pub fn put(&mut self, aim: Aim, request: Request) {
        let key = aim.key();
        match self.queue.iter_mut().find(|(k, _, _)| *k == key) {
            Some((_, _, old)) => *old = old.then(request),
            None => self.queue.push_back((key, aim, request)),
        }
    }

    /// The next request to send.
    pub fn take(&mut self) -> Option<(Aim, Request)> {
        self.queue.pop_front().map(|(_, aim, request)| (aim, request))
    }

    /// Is something already waiting for this aim?
    pub fn has(&self, aim: &Aim) -> bool {
        let key = aim.key();
        self.queue.iter().any(|(k, _, _)| *k == key)
    }
}

/// What the keys or a tap should ask for. `level` is how loud it is on screen now, `delta` is how far to go
/// (up is positive), and `limit` is the most the person allowed the keys to reach (None: no limit). Going up
/// never passes the limit and never lowers the volume: at or above the limit nothing happens.
/// Going down always works. This is for what the window shows; the speaker's own level is checked again when the step is sent.
pub fn key_request(level: i64, delta: i64, limit: Option<i64>) -> Option<Want> {
    match limit {
        Some(max) if delta > 0 => {
            if level >= max {
                None
            } else if level + delta > max {
                Some(Want::Level(max))
            } else {
                Some(Want::Shift(delta))
            }
        }
        _ => (delta != 0).then_some(Want::Shift(delta)),
    }
}

/// The most presses of the phone's volume keys one burst acts on. A held key or a pile of presses (the window
/// was busy, a stuck key) is folded anyway; this keeps it from becoming a big jump.
pub const MOST_PRESSES_PER_BURST: i64 = 3;

/// `presses` (up minus down) held to a few.
pub fn presses_per_burst(presses: i64) -> i64 {
    presses.clamp(-MOST_PRESSES_PER_BURST, MOST_PRESSES_PER_BURST)
}

/// A burst of presses of the phone's volume keys that did not come through the window (the lock screen, the
/// notification, the screen off): `presses` is up minus down, held to a few, and the volume moves that many
/// steps from where the speaker is now (the group's, with the balance kept, when the room plays in one). One request,
/// and the caller waits for it, so there is never more than one in flight. The `limit` is the same as for the
/// window's keys: a step up stops there, and a press up never makes the speaker quieter. No undo step is
/// kept, because this can run in a process that is not the window's, and the undo file is the window's.
/// Nothing to do (no net presses) says so with an empty message.
pub fn keys(sp: &dyn Speaker, store: &dyn Store, presses: i64, limit: Option<i64>) -> R<String> {
    let delta = presses_per_burst(presses) * STEP;
    if delta == 0 {
        return Ok(String::new());
    }
    let request = Request::new(Want::Shift(delta), false).up_to(limit);
    send(sp, store, &Aim::Group, &request).said.map_err(|e| e.into())
}

/// Go to a level that was picked from a list (the small remote's menu): one request, and the caller waits for it. It goes by where
/// the speaker is now, not by what the list showed, and it never goes above `limit` (the same limit and the same group rule as a
/// step up of the keys: no room of a group ends above it). A level at or below where the speaker is now always works, so a speaker
/// that someone set above the limit can still be brought down. The level the speaker is at says nothing to do, with an empty message.
/// A group keeps the balance between its rooms. No undo step is kept, as for the keys.
pub fn level(sp: &dyn Speaker, store: &dyn Store, to: i64, limit: Option<i64>) -> R<String> {
    let to = to.clamp(0, 100);
    let (now, loudest) = real_levels(sp, &Aim::Group)?;
    if to == now {
        return Ok(String::new());
    }
    let mut target = to;
    if let (true, Some(max)) = (to > now, limit) {
        let room = if loudest > 0 { now * max / loudest } else { max };
        target = to.min(max).min(room);
        if loudest >= max || target <= now {
            return Err(msg!("volume-at-key-limit", limit = max).into());
        }
    }
    send(sp, store, &Aim::Group, &Request::new(Want::Level(target), false)).said.map_err(|e| e.into())
}

/// The keys outside the window act only on a speaker that is playing. When the phone's last read of the speaker is old
/// (someone may have paused it from another app), read it again before the first key of a burst: a speaker that is not
/// playing refuses the keys, so a press never moves the volume of a speaker that was stopped elsewhere.
pub fn require_playing(sp: &dyn Speaker) -> R<()> {
    match sp.now_playing() {
        // starting (buffering a play) counts: the speaker is about to play, and a key then must not be refused
        Ok(n) if matches!(n.state, crate::domain::Play::Playing | crate::domain::Play::Busy) => Ok(()),
        Ok(_) => Err(msg!("keys-not-playing").into()),
        Err(e) => Err(e),
    }
}

/// How loud the speaker says it is, asked after the last change of a run.
#[derive(Clone, Debug)]
pub enum Reading {
    Own(i64),
    Group(Levels),
    Room(String, i64),
}

/// A run of changes is over: what the speaker says now, and what to tell the person.
#[derive(Clone, Debug)]
pub struct Done {
    pub aim: Aim,
    /// None when the speaker could not be asked.
    pub now: Option<Reading>,
    pub said: Result<String, String>,
    /// The sound of this aim was to come back and did not: the room is still muted, whatever the window showed.
    pub still_muted: bool,
}

/// Counts the requests that are not done yet, for each aim, so others can wait for the speaker to be quiet.
#[derive(Default)]
pub struct Gauge {
    open: Mutex<HashMap<String, usize>>,
    quiet: Condvar,
}

impl Gauge {
    fn add(&self, aim: &Aim, n: usize) {
        *self.open.lock().unwrap().entry(aim.key()).or_default() += n;
    }

    fn sub(&self, aim: &Aim, n: usize) {
        let mut open = self.open.lock().unwrap();
        if let Some(left) = open.get_mut(&aim.key()) {
            *left = left.saturating_sub(n);
            if *left == 0 {
                open.remove(&aim.key());
            }
        }
        if open.is_empty() {
            self.quiet.notify_all();
        }
    }

    /// Nothing is waiting or on its way any more, whatever was: the thread that did the work is gone.
    fn clear(&self) {
        self.open.lock().unwrap().clear();
        self.quiet.notify_all();
    }

    /// Is a request waiting or on its way, for any aim?
    pub fn busy(&self) -> bool {
        !self.open.lock().unwrap().is_empty()
    }

    /// Is a request waiting or on its way for this aim?
    pub fn busy_for(&self, aim: &Aim) -> bool {
        self.open.lock().unwrap().contains_key(&aim.key())
    }

    /// Wait until every request is done, for at most `limit`. False when it was not quiet by then.
    pub fn settle(&self, limit: Duration) -> bool {
        let end = Instant::now() + limit;
        let mut open = self.open.lock().unwrap();
        while !open.is_empty() {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            open = self.quiet.wait_timeout(open, left).unwrap().0;
        }
        true
    }

    /// Run `run` once no volume change is on its way. When the speaker is still busy after `limit`, it is not run:
    /// undo, a profile or "same level for every room" landing under a write that is still in flight would be
    /// overwritten by it. The person is asked to try again.
    pub fn once_settled(&self, limit: Duration, run: impl FnOnce() -> R<String>) -> R<String> {
        if self.settle(limit) {
            run()
        } else {
            Err(msg!("volume-still-moving").into())
        }
    }
}

/// The handle to the thread that talks to the speaker for volume. Dropping it ends the thread, once the
/// request it is busy with is over.
pub struct VolumeActor {
    tx: Sender<(Aim, Request)>,
    gauge: Arc<Gauge>,
    /// False once the thread has died.
    alive: Arc<AtomicBool>,
}

impl VolumeActor {
    /// Start the thread. `tell` is called, from that thread, when a run of changes for one aim is over. If the
    /// thread dies (a bug), nothing is left waiting, and `tell` says so with no level, so the window reads the speaker again.
    pub fn start(sp: Arc<dyn Speaker>, store: Arc<dyn Store>, tell: impl Fn(Done) + Send + 'static) -> VolumeActor {
        VolumeActor::start_with(Arc::new(Gauge::default()), sp, store, tell)
    }

    /// The same, counting in a gauge that others already wait on (a thread that is started again keeps it).
    pub fn start_with(gauge: Arc<Gauge>, sp: Arc<dyn Speaker>, store: Arc<dyn Store>, tell: impl Fn(Done) + Send + 'static) -> VolumeActor {
        let (tx, rx) = channel();
        let alive = Arc::new(AtomicBool::new(true));
        let (g, a) = (gauge.clone(), alive.clone());
        thread::spawn(move || {
            if catch_unwind(AssertUnwindSafe(|| work(&*sp, &*store, &rx, &g, &tell))).is_err() {
                a.store(false, Ordering::SeqCst);
                drop(rx);
                g.clear();
                tell(Done { aim: Aim::Own, now: None, said: Err(msg!("volume-stopped")), still_muted: false });
            }
        });
        VolumeActor { tx, gauge, alive }
    }

    /// Has the thread died?
    pub fn is_stopped(&self) -> bool {
        !self.alive.load(Ordering::SeqCst)
    }

    /// Go to this level. `undoable`: this starts a new undo step.
    pub fn set(&self, aim: Aim, level: i64, undoable: bool) {
        self.send(aim, Request::new(Want::Level(level), undoable));
    }

    /// Go up or down by `delta` (`Aim::Own` or `Aim::Group`). A step up stops at `limit`, checked against how loud
    /// the speaker really is.
    pub fn step(&self, aim: Aim, delta: i64, limit: Option<i64>, undoable: bool) {
        self.send(aim, Request::new(Want::Shift(delta), undoable).up_to(limit));
    }

    /// Go to this level on a muted room: the volume is set first, while it is still silent, and the sound comes back
    /// after it, so it is never louder than `level`. Send this only for the first change of a run: the rest of a
    /// drag is `set`, and the window shows the room as unmuted from then on.
    pub fn set_and_unmute(&self, aim: Aim, level: i64, undoable: bool) {
        self.send(aim, Request::new(Want::Level(level), undoable).and_unmute());
    }

    /// The same for a step up or down, as `step`.
    pub fn step_and_unmute(&self, aim: Aim, delta: i64, limit: Option<i64>, undoable: bool) {
        self.send(aim, Request::new(Want::Shift(delta), undoable).up_to(limit).and_unmute());
    }

    fn send(&self, aim: Aim, request: Request) {
        self.gauge.add(&aim, 1);
        if let Err(gone) = self.tx.send((aim, request)) {
            // the thread is gone: nothing will ever finish this
            self.gauge.sub(&gone.0 .0, 1);
        }
    }

    pub fn gauge(&self) -> Arc<Gauge> {
        self.gauge.clone()
    }

    /// Is a change waiting or on its way?
    pub fn busy(&self) -> bool {
        self.gauge.busy()
    }

    /// Is a change for this aim waiting or on its way?
    pub fn busy_for(&self, aim: &Aim) -> bool {
        self.gauge.busy_for(aim)
    }
}

/// Whether a volume change can be sent now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ready {
    /// Yes.
    Go,
    /// The thread had died and was started again just now. This change is not sent: what the window shows may be
    /// wrong, so it should read the speaker again and the person tries once more.
    Restarted,
    /// The thread died again. Nothing is sent, now or later, and the window must not move its sliders.
    Dead,
}

/// A `VolumeActor` that is started again once if its thread dies, and then gives up for good.
pub struct Keeper {
    actor: VolumeActor,
    start: Box<dyn Fn(Arc<Gauge>) -> VolumeActor + Send>,
    gauge: Arc<Gauge>,
    restarted: bool,
    dead: bool,
}

impl Keeper {
    pub fn new(start: impl Fn(Arc<Gauge>) -> VolumeActor + Send + 'static) -> Keeper {
        let gauge = Arc::new(Gauge::default());
        Keeper { actor: start(gauge.clone()), start: Box::new(start), gauge, restarted: false, dead: false }
    }

    /// Ask before every change.
    pub fn ready(&mut self) -> Ready {
        if self.dead {
            return Ready::Dead;
        }
        if !self.actor.is_stopped() {
            return Ready::Go;
        }
        if self.restarted {
            self.dead = true;
            return Ready::Dead;
        }
        self.restarted = true;
        self.actor = (self.start)(self.gauge.clone());
        Ready::Restarted
    }

    pub fn actor(&self) -> &VolumeActor {
        &self.actor
    }

    pub fn gauge(&self) -> Arc<Gauge> {
        self.gauge.clone()
    }
}

fn work(sp: &dyn Speaker, store: &dyn Store, rx: &Receiver<(Aim, Request)>, gauge: &Gauge, tell: &dyn Fn(Done)) {
    let mut waiting = Waiting::default();
    // aims whose last request started an undo step but wrote nothing: the next one for that aim starts it instead
    let mut owed: HashSet<String> = HashSet::new();
    // aims whose unmute did not happen in the run that is going on, only to tell the window the room is still muted. It never
    // makes a later change unmute: only what the window shows when the person asks decides that.
    let mut refused: HashSet<String> = HashSet::new();
    loop {
        // sleep until there is something to do; a handle that is dropped ends the thread
        match rx.recv() {
            Ok((aim, request)) => waiting.put(aim, request),
            Err(_) => return,
        }
        while let Some((aim, mut request)) = {
            gather(rx, &mut waiting);
            waiting.take()
        } {
            if owed.remove(&aim.key()) {
                request.undoable = true;
            }
            let sent = send(sp, store, &aim, &request);
            // also when the volume itself failed or was at the limit: the unmute was never sent then
            if request.unmute {
                if sent.said.is_err() {
                    refused.insert(aim.key());
                } else {
                    refused.remove(&aim.key());
                }
            }
            if request.undoable && !sent.wrote {
                owed.insert(aim.key());
            }
            // whatever came in while the speaker was busy is folded now; only the last one of a run is told about
            gather(rx, &mut waiting);
            gauge.sub(&aim, request.count);
            if !waiting.has(&aim) {
                let now = read_back(sp, &aim);
                let still_muted = refused.remove(&aim.key());
                tell(Done { aim, now, said: sent.said, still_muted });
            }
        }
    }
}

fn gather(rx: &Receiver<(Aim, Request)>, waiting: &mut Waiting) {
    loop {
        match rx.try_recv() {
            Ok((aim, request)) => waiting.put(aim, request),
            Err(TryRecvError::Empty | TryRecvError::Disconnected) => return,
        }
    }
}

/// What came of one request: what to tell the person, and whether anything was sent to the speaker.
struct Sent {
    said: Result<String, String>,
    wrote: bool,
}

/// How loud the speaker says the aim is right now, and how loud its loudest room is (the same for one room).
fn real_levels(sp: &dyn Speaker, aim: &Aim) -> R<(i64, i64)> {
    match aim {
        Aim::Group => match volume::levels(sp) {
            Some(l) => Ok((l.group, l.rooms.iter().map(|(_, v)| *v).max().unwrap_or(l.group))),
            None => sp.room_volume(sp.player()).map(|v| (v, v)),
        },
        Aim::Own => sp.room_volume(sp.player()).map(|v| (v, v)),
        Aim::Room(p) => sp.room_volume(p).map(|v| (v, v)),
    }
}

/// The one request on its way to the speaker.
fn send(sp: &dyn Speaker, store: &dyn Store, aim: &Aim, request: &Request) -> Sent {
    // A step up under a limit goes by the speaker's own level, not the one the window showed: it asks first and
    // goes to the limit at most. At or above the limit it does nothing: a press up never makes the speaker quieter.
    // In a group no room may end above the limit, so the group stops where its loudest room reaches it.
    if let (Want::Shift(d), Some(max), Aim::Own | Aim::Group) = (request.want, request.limit, aim) {
        if d > 0 {
            let (now, loudest) = match real_levels(sp, aim) {
                Ok(l) => l,
                Err(e) => return Sent { said: Err(e.to_string()), wrote: false },
            };
            let room = if loudest > 0 { now * max / loudest } else { max };
            let target = (now + d).min(max).min(room);
            if loudest >= max || target <= now {
                // a note, not a success: nothing was changed
                return Sent { said: Err(msg!("volume-at-key-limit", limit = max)), wrote: false };
            }
            return send(sp, store, aim, &Request { want: Want::Level(target), limit: None, ..*request });
        }
    }
    let undoable = request.undoable;
    let said = match (aim, request.want) {
        (Aim::Own, Want::Level(v)) => control::change(sp, store, Setting::Volume, Value::Level(v), undoable),
        (Aim::Own, Want::Shift(d)) => volume::step(sp, store, d, Way::RoomOnly, undoable),
        (Aim::Group, Want::Level(v)) => volume::set(sp, store, v, Way::Group, undoable),
        (Aim::Group, Want::Shift(d)) => volume::step(sp, store, d, Way::Group, undoable),
        (Aim::Room(p), Want::Level(v)) => volume::set_room(sp, store, p, v, undoable),
        // nothing asks one room of a group to step: it is the group's and the main slider's job
        (Aim::Room(p), Want::Shift(d)) => sp.room_volume(p).and_then(|now| volume::set_room(sp, store, p, (now + d).clamp(0, 100), undoable)),
    };
    // The sound comes back after the volume is in: the room is silent while the level changes, so there is never a burst
    // louder than the level asked for. A volume that was refused leaves the room muted.
    let said = said.and_then(|text| if request.unmute { unmute(sp, store, aim).map(|_| text) } else { Ok(text) });
    Sent { said: said.map_err(|e| e.to_string()), wrote: true }
}

/// Turn the sound of what the aim is about back on.
fn unmute(sp: &dyn Speaker, store: &dyn Store, aim: &Aim) -> R<String> {
    match aim {
        Aim::Own => mute::set(sp, store, false, Way::RoomOnly),
        Aim::Group => mute::set(sp, store, false, Way::Group),
        Aim::Room(p) => mute::set_room(sp, store, p, false),
    }
}

fn read_back(sp: &dyn Speaker, aim: &Aim) -> Option<Reading> {
    match aim {
        Aim::Group => volume::levels(sp).map(Reading::Group).or_else(|| sp.room_volume(sp.player()).ok().map(Reading::Own)),
        Aim::Own => sp.room_volume(sp.player()).ok().map(Reading::Own),
        Aim::Room(p) => sp.room_volume(p).ok().map(|v| Reading::Room(p.uuid.clone(), v)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeSpeaker, MemStore};
    use std::sync::mpsc::RecvTimeoutError;

    fn ask(want: Want, undoable: bool) -> Request {
        Request::new(want, undoable)
    }

    #[test]
    fn a_later_level_replaces_an_earlier_one() {
        let r = ask(Want::Level(30), false).then(ask(Want::Level(45), false));
        assert_eq!(r.want, Want::Level(45));
    }

    #[test]
    fn shifts_add_up() {
        let r = ask(Want::Shift(2), false).then(ask(Want::Shift(2), false)).then(ask(Want::Shift(-1), false));
        assert_eq!(r.want, Want::Shift(3));
        assert_eq!(r.count, 3);
    }

    #[test]
    fn a_shift_after_a_level_moves_the_level() {
        assert_eq!(ask(Want::Level(30), false).then(ask(Want::Shift(2), false)).want, Want::Level(32));
        assert_eq!(ask(Want::Level(1), false).then(ask(Want::Shift(-5), false)).want, Want::Level(0), "never below 0");
        assert_eq!(ask(Want::Level(99), false).then(ask(Want::Shift(5), false)).want, Want::Level(100), "never above 100");
    }

    #[test]
    fn a_level_after_a_shift_wins() {
        assert_eq!(ask(Want::Shift(4), false).then(ask(Want::Level(20), false)).want, Want::Level(20));
    }

    #[test]
    fn the_request_that_starts_an_undo_step_keeps_it_when_a_later_one_replaces_it() {
        let first_of_a_drag = ask(Want::Level(31), true);
        let rest = ask(Want::Level(32), false).then(ask(Want::Level(40), false));
        assert!(first_of_a_drag.then(rest).undoable, "the drag is one undo step");
        assert!(!ask(Want::Level(1), false).then(ask(Want::Level(2), false)).undoable, "and no step is invented");
    }

    #[test]
    fn waiting_keeps_one_request_per_aim_in_order() {
        let (den, hall) = (Player { address: "a".into(), uuid: "D".into(), room: "Den".into() }, Player { address: "b".into(), uuid: "H".into(), room: "Hall".into() });
        let mut w = Waiting::default();
        w.put(Aim::Room(den.clone()), ask(Want::Level(10), false));
        w.put(Aim::Room(hall.clone()), ask(Want::Level(20), false));
        w.put(Aim::Room(den.clone()), ask(Want::Level(15), false));
        assert!(w.has(&Aim::Room(den.clone())) && !w.has(&Aim::Own));
        let (a, r) = w.take().unwrap();
        assert_eq!((a, r.want), (Aim::Room(den), Want::Level(15)), "the room that came first goes first, with its last level");
        let (a, r) = w.take().unwrap();
        assert_eq!((a, r.want), (Aim::Room(hall), Want::Level(20)));
        assert!(w.take().is_none());
    }

    #[test]
    fn the_keys_stop_at_the_limit() {
        assert_eq!(key_request(30, 2, None), Some(Want::Shift(2)), "no limit");
        assert_eq!(key_request(30, 2, Some(40)), Some(Want::Shift(2)));
        assert_eq!(key_request(39, 2, Some(40)), Some(Want::Level(40)), "up to the limit, not past it");
        assert_eq!(key_request(40, 2, Some(40)), None, "at the limit up does nothing");
        assert_eq!(key_request(30, 1, Some(40)), Some(Want::Shift(1)));
        assert_eq!(key_request(55, 2, Some(40)), None, "above the limit, up does nothing and does not pull it down");
        assert_eq!(key_request(55, -2, Some(40)), Some(Want::Shift(-2)), "down always works");
        assert_eq!(key_request(0, 0, None), None);
    }

    fn room(n: &str) -> Player {
        Player { address: "192.0.2.7".into(), uuid: format!("RINCON_{n}"), room: n.into() }
    }

    /// An actor over a speaker that takes `ms` per change, and the channel its answers arrive on.
    fn started(sp: &Arc<FakeSpeaker>, ms: u64) -> (VolumeActor, Receiver<Done>, Arc<MemStore>) {
        sp.slow_volume(Duration::from_millis(ms));
        let store = Arc::new(MemStore::default());
        let (tx, rx) = channel();
        let actor = VolumeActor::start(sp.clone(), store.clone(), move |d| {
            let _ = tx.send(d);
        });
        (actor, rx, store)
    }

    fn done(rx: &Receiver<Done>) -> Done {
        rx.recv_timeout(Duration::from_secs(5)).expect("the actor should have told us")
    }

    #[test]
    fn a_fast_drag_sends_the_speaker_one_request_at_a_time_and_the_last_level_wins() {
        let sp = Arc::new(FakeSpeaker::new());
        let (actor, rx, _) = started(&sp, 60);
        for level in 31..=60 {
            actor.set(Aim::Own, level, level == 31);
        }
        let d = done(&rx);
        assert!(d.said.is_ok(), "{d:?}");
        assert_eq!(sp.most_volume_changes_at_once(), 1, "never two in flight");
        let wrote = sp.volumes_written();
        assert_eq!(wrote.last(), Some(&60), "the last level always wins");
        assert!(wrote.len() <= 3, "thirty moves were folded, not sent one by one: {wrote:?}");
        assert!(rx.recv_timeout(Duration::from_millis(200)).is_err(), "one answer for the whole run");
        assert!(!actor.busy());
    }

    #[test]
    fn the_window_is_told_what_the_speaker_really_has_when_it_disagrees() {
        let sp = Arc::new(FakeSpeaker::new());
        sp.volume_ceiling(40);
        let (actor, rx, _) = started(&sp, 10);
        actor.set(Aim::Own, 70, true);
        let d = done(&rx);
        assert!(matches!(d.now, Some(Reading::Own(40))), "the speaker kept 40: {d:?}");
    }

    #[test]
    fn a_failed_change_says_so_and_still_reports_the_real_level() {
        let sp = Arc::new(FakeSpeaker::new());
        sp.fail_all_writes(true);
        let (actor, rx, _) = started(&sp, 0);
        let before = sp.volume_of(&sp.player().uuid);
        actor.set(Aim::Own, before + 20, false);
        let d = done(&rx);
        assert!(d.said.is_err());
        assert!(matches!(d.now, Some(Reading::Own(v)) if v == before));
    }

    #[test]
    fn taps_on_plus_add_up_and_use_the_relative_call() {
        let sp = Arc::new(FakeSpeaker::new());
        let me = sp.player().uuid.clone();
        let (actor, rx, _) = started(&sp, 50);
        let start = sp.volume_of(&me);
        for _ in 0..5 {
            actor.step(Aim::Own, STEP, None, false);
        }
        done(&rx);
        assert_eq!(sp.volume_of(&me), start + 5 * STEP, "every tap counted");
        let log = sp.step_log();
        assert!(log.len() < 5, "the taps that came while one was on its way were folded: {log:?}");
        assert!(log.iter().all(|l| l.starts_with(&format!("room {me}"))), "{log:?}");
        assert_eq!(sp.most_volume_changes_at_once(), 1);
    }

    #[test]
    fn minus_does_not_go_below_nothing() {
        let sp = Arc::new(FakeSpeaker::new());
        let me = sp.player().uuid.clone();
        sp.edit(|s| s.volume = 1);
        let (actor, rx, _) = started(&sp, 0);
        actor.step(Aim::Own, -STEP, None, false);
        let d = done(&rx);
        assert_eq!(sp.volume_of(&me), 0);
        assert!(matches!(d.now, Some(Reading::Own(0))));
    }

    fn a_group(sp: &FakeSpeaker) -> (Player, Player) {
        let (me, den) = (sp.player().clone(), room("DEN"));
        sp.group_at(&me, &[(&me, 20), (&den, 40)]);
        (me, den)
    }

    #[test]
    fn in_a_group_the_main_slider_moves_the_group_and_keeps_the_balance() {
        let sp = Arc::new(FakeSpeaker::new());
        let (me, den) = a_group(&sp);
        let (actor, rx, _) = started(&sp, 20);
        actor.set(Aim::Group, 60, true);
        actor.set(Aim::Group, 45, false);
        let d = done(&rx);
        let Some(Reading::Group(l)) = d.now else { panic!("{d:?}") };
        assert_eq!(l.group, sp.group_volume(&me).unwrap());
        assert_eq!((sp.volume_of(&me.uuid), sp.volume_of(&den.uuid)), (30, 60), "20:40 became 30:60, the balance is kept");
        assert_eq!(sp.most_volume_changes_at_once(), 1);
    }

    #[test]
    fn plus_in_a_group_is_one_snapshot_and_one_relative_group_call_on_the_lead() {
        let sp = Arc::new(FakeSpeaker::new());
        let (me, den) = a_group(&sp);
        let (actor, rx, _) = started(&sp, 0);
        actor.step(Aim::Group, STEP, None, false);
        done(&rx);
        assert_eq!(sp.group_log(), [format!("snapshot {}", me.uuid), format!("step {} +{STEP}", me.uuid)], "the snapshot comes first, on the lead");
        assert!(sp.volume_of(&me.uuid) > 20 && sp.volume_of(&den.uuid) > 40);
    }

    #[test]
    fn a_drag_is_one_undo_step_even_when_the_first_move_is_folded_away() {
        let sp = Arc::new(FakeSpeaker::new());
        let me = sp.player().uuid.clone();
        let (actor, rx, store) = started(&sp, 80);
        let start = sp.volume_of(&me);
        // another room keeps the speaker busy, so the first move of the drag waits and is folded into the rest
        actor.set(Aim::Room(room("DEN")), 10, false);
        actor.set(Aim::Own, start + 1, true);
        for level in start + 2..=start + 20 {
            actor.set(Aim::Own, level, false);
        }
        done(&rx);
        done(&rx);
        assert_eq!(sp.volume_of(&me), start + 20);
        control::undo(&*sp, &*store).unwrap();
        assert_eq!(sp.volume_of(&me), start, "one undo puts back the volume from before the drag");
        assert!(store.load_undo(&me).unwrap().is_some_and(|s| !s.is_empty()), "the step holds the sound from before the drag");
    }

    #[test]
    fn settle_waits_for_the_speaker_and_says_when_it_ran_out_of_time() {
        let sp = Arc::new(FakeSpeaker::new());
        let (actor, rx, _) = started(&sp, 150);
        let gauge = actor.gauge();
        assert!(gauge.settle(Duration::from_millis(10)), "nothing is going on");
        actor.set(Aim::Own, 50, false);
        assert!(actor.busy());
        assert!(!gauge.settle(Duration::from_millis(10)), "not done yet, so it says so");
        assert!(gauge.settle(Duration::from_secs(5)));
        assert!(!actor.busy());
        done(&rx);
    }


    #[test]
    fn folded_steps_keep_the_tightest_limit_and_a_level_the_person_chose_is_not_pulled_down() {
        let up = |d, l| Request::new(Want::Shift(d), false).up_to(l);
        let two = up(1, Some(60)).then(up(1, Some(40)));
        assert_eq!((two.want, two.limit), (Want::Shift(2), Some(40)));
        assert_eq!(up(1, None).then(up(1, Some(50))).limit, Some(50));
        let from_level = ask(Want::Level(45), false).then(up(3, Some(40)));
        assert_eq!(from_level.want, Want::Level(45), "up from a level above the limit goes nowhere");
        assert_eq!(ask(Want::Level(30), false).then(up(20, Some(40))).want, Want::Level(40), "and stops at the limit");
        assert_eq!(ask(Want::Level(30), false).then(up(20, None)).want, Want::Level(50));
    }

    #[test]
    fn a_key_goes_by_the_speakers_real_level_not_the_one_the_window_showed() {
        // the window shows 30, the speaker is at 50 (someone used the Sonos app), the limit is 40
        let sp = Arc::new(FakeSpeaker::new());
        let me = sp.player().uuid.clone();
        sp.edit(|s| s.volume = 50);
        let (actor, rx, _) = started(&sp, 0);
        actor.step(Aim::Own, STEP, Some(40), false);
        let d = done(&rx);
        assert_eq!(sp.volume_of(&me), 50, "already above the limit: a press up never makes it quieter");
        assert!(d.said.as_ref().is_err_and(|m| m.contains("40")), "a plain note says why nothing happened: {d:?}");
        assert!(matches!(d.now, Some(Reading::Own(50))), "{d:?}");
        assert!(sp.writes().is_empty() && sp.step_log().is_empty(), "nothing was sent");
        // a press up from just under the limit goes to the limit at most, as an absolute level
        sp.edit(|s| s.volume = 39);
        actor.step(Aim::Own, 5, Some(40), false);
        done(&rx);
        assert_eq!(sp.volume_of(&me), 40);
        assert!(sp.step_log().is_empty(), "an absolute level, not a relative step");
        // going down works as normal, whatever the limit
        sp.edit(|s| s.volume = 50);
        actor.step(Aim::Own, -STEP, Some(40), false);
        done(&rx);
        assert_eq!(sp.volume_of(&me), 50 - STEP, "down is never held back");
        // below the limit it is a normal step, from the real level
        sp.edit(|s| s.volume = 20);
        actor.step(Aim::Own, STEP, Some(40), false);
        done(&rx);
        assert_eq!(sp.volume_of(&me), 20 + STEP);
        // at the limit nothing is written
        sp.edit(|s| s.volume = 40);
        let writes = sp.writes().len();
        actor.step(Aim::Own, STEP, Some(40), false);
        let d = done(&rx);
        assert!(d.said.is_err(), "a note, not a success");
        assert_eq!((sp.volume_of(&me), sp.writes().len()), (40, writes));
        // going down is never held back
        actor.step(Aim::Own, -STEP, Some(40), false);
        done(&rx);
        assert_eq!(sp.volume_of(&me), 40 - STEP);
    }

    #[test]
    fn a_group_above_the_limit_is_left_alone_by_a_press_up_and_comes_down_on_a_press_down() {
        let sp = Arc::new(FakeSpeaker::new());
        let (me, den) = a_group(&sp); // 20 and 40: the group is at 30
        let (actor, rx, _) = started(&sp, 0);
        actor.step(Aim::Group, 1, Some(25), false);
        let d = done(&rx);
        assert!(d.said.is_err(), "a note, not a success");
        assert_eq!((sp.volume_of(&me.uuid), sp.volume_of(&den.uuid)), (20, 40), "nothing moved");
        assert!(sp.group_log().is_empty());
        actor.step(Aim::Group, -3, Some(25), false);
        done(&rx);
        assert_eq!(sp.group_volume(&me).unwrap(), 27);
    }

    #[test]
    fn a_group_key_goes_by_the_groups_real_level_too() {
        let sp = Arc::new(FakeSpeaker::new());
        let (me, den) = a_group(&sp); // 20 and 40: the group is at 30
        let (actor, rx, _) = started(&sp, 0);
        actor.step(Aim::Group, 50, Some(45), false);
        done(&rx);
        // the loudest room (40) would pass 45 long before the group does: the group stops where that room reaches it
        assert_eq!(sp.group_volume(&me).unwrap(), 33);
        assert_eq!((sp.volume_of(&me.uuid), sp.volume_of(&den.uuid)), (22, 44), "balance kept, and no room above the limit");
        assert!(sp.volume_of(&me.uuid) <= 45 && sp.volume_of(&den.uuid) <= 45);
        // the loudest room is at 44: one more step could not keep every room under 45
        actor.step(Aim::Group, 5, Some(45), false);
        done(&rx);
        assert!(sp.volume_of(&den.uuid) <= 45 && sp.volume_of(&me.uuid) <= 45, "never a room above the limit");
    }

    #[test]
    fn a_change_for_one_aim_is_not_busy_because_of_another() {
        let sp = Arc::new(FakeSpeaker::new());
        let (actor, rx, _) = started(&sp, 120);
        actor.set(Aim::Room(room("DEN")), 10, false);
        assert!(actor.busy_for(&Aim::Room(room("DEN"))) && !actor.busy_for(&Aim::Own) && actor.busy());
        done(&rx);
        assert!(!actor.busy());
    }

    #[test]
    fn undo_and_profiles_do_not_run_on_top_of_a_write_that_is_still_on_its_way() {
        let sp = Arc::new(FakeSpeaker::new());
        let (actor, rx, _) = started(&sp, 200);
        let gauge = actor.gauge();
        actor.set(Aim::Own, 50, false);
        let mut ran = false;
        let said = gauge.once_settled(Duration::from_millis(10), || {
            ran = true;
            Ok("undone".into())
        });
        assert!(!ran, "still in flight: nothing runs on top of it");
        assert!(said.unwrap_err().to_string().contains("try again"));
        done(&rx);
        let said = gauge.once_settled(Duration::from_secs(5), || Ok("undone".into()));
        assert_eq!(said.unwrap(), "undone");
    }

    #[test]
    fn a_thread_that_dies_leaves_nothing_waiting_and_says_so() {
        let sp = Arc::new(FakeSpeaker::new());
        sp.panic_on_volume(true);
        let (actor, rx, _) = started(&sp, 0);
        actor.set(Aim::Own, 50, false);
        let d = done(&rx);
        assert!(d.now.is_none() && d.said.is_err(), "{d:?}");
        assert!(!actor.busy(), "the window must not wait for a thread that is gone");
        actor.set(Aim::Own, 60, false);
        assert!(!actor.busy(), "and a request after that does not wait either");
    }

    #[test]
    fn a_press_up_that_writes_nothing_leaves_its_undo_step_to_the_next_change() {
        let sp = Arc::new(FakeSpeaker::new());
        let me = sp.player().uuid.clone();
        sp.edit(|s| s.volume = 50);
        let (actor, rx, store) = started(&sp, 0);
        // the first request of the burst is a press up over the limit: nothing is written
        actor.step(Aim::Own, STEP, Some(40), true);
        assert!(done(&rx).said.is_err());
        assert!(store.load_undo(&me).unwrap().is_none(), "nothing was changed, so no step yet");
        // the next one of the burst is not marked, but it is the first that changes anything
        actor.step(Aim::Own, -STEP, Some(40), false);
        done(&rx);
        assert_eq!(sp.volume_of(&me), 50 - STEP);
        control::undo(&*sp, &*store).unwrap();
        assert_eq!(sp.volume_of(&me), 50, "undo puts back the volume from before the burst");
    }

    fn keeper_over(sp: &Arc<FakeSpeaker>) -> (Keeper, Receiver<Done>) {
        let (tx, rx) = channel();
        let (sp, store) = (sp.clone(), Arc::new(MemStore::default()));
        let keeper = Keeper::new(move |gauge| {
            let tx = tx.clone();
            VolumeActor::start_with(gauge, sp.clone(), store.clone(), move |d| {
                let _ = tx.send(d);
            })
        });
        (keeper, rx)
    }

    #[test]
    fn after_the_thread_dies_it_is_started_again_once_and_then_it_stays_stopped() {
        let sp = Arc::new(FakeSpeaker::new());
        sp.panic_on_volume(true);
        let (mut keeper, rx) = keeper_over(&sp);
        assert_eq!(keeper.ready(), Ready::Go);
        keeper.actor().set(Aim::Own, 50, false);
        let d = done(&rx);
        assert!(d.now.is_none() && d.said.is_err());
        assert!(!keeper.gauge().busy());
        // the first attempt after that starts the thread again, and is not sent
        assert_eq!(keeper.ready(), Ready::Restarted);
        // the speaker is fine again: the new thread works
        sp.panic_on_volume(false);
        assert_eq!(keeper.ready(), Ready::Go);
        keeper.actor().set(Aim::Own, 60, false);
        assert!(done(&rx).said.is_ok());
        assert_eq!(sp.volume_of(&sp.player().uuid), 60);
        // it dies again: the window gives up for good
        sp.panic_on_volume(true);
        keeper.actor().set(Aim::Own, 70, false);
        done(&rx);
        sp.panic_on_volume(false);
        for press in 0..5 {
            assert_eq!(keeper.ready(), Ready::Dead, "press {press}: nothing is sent, even though the speaker is fine");
        }
        assert_eq!(sp.volume_of(&sp.player().uuid), 60, "and the speaker was not touched");
    }

    #[test]
    fn dropping_the_handle_ends_the_thread() {
        let sp = Arc::new(FakeSpeaker::new());
        let (tx, rx) = channel::<Done>();
        let actor = VolumeActor::start(sp.clone(), Arc::new(MemStore::default()), move |d| {
            let _ = tx.send(d);
        });
        actor.set(Aim::Own, 50, false);
        drop(actor);
        // the thread finishes the request it has, tells, and ends; its sender goes with it
        let mut told = 0;
        loop {
            match rx.recv_timeout(Duration::from_secs(5)) {
                Ok(_) => told += 1,
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => panic!("the thread is still running"),
            }
        }
        assert!(told <= 1);
    }

    #[test]
    fn a_burst_from_outside_the_window_is_held_to_a_few_steps_in_one_request() {
        assert_eq!((presses_per_burst(50), presses_per_burst(-50), presses_per_burst(2), presses_per_burst(0)), (3, -3, 2, 0));
        let sp = FakeSpeaker::new();
        let me = sp.player().uuid.clone();
        sp.edit(|s| s.volume = 30);
        let store = MemStore::default();
        keys(&sp, &store, 50, None).unwrap();
        assert_eq!(sp.volume_of(&me), 30 + 3 * STEP, "a pile of presses is three steps, not fifty");
        assert_eq!(sp.step_log().len(), 1, "one request");
        keys(&sp, &store, -2, None).unwrap();
        assert_eq!(sp.volume_of(&me), 30 + 3 * STEP - 2 * STEP);
    }

    #[test]
    fn no_net_presses_send_nothing() {
        let sp = FakeSpeaker::new();
        let store = MemStore::default();
        assert_eq!(keys(&sp, &store, 0, Some(40)).unwrap(), "");
        assert!(sp.writes().is_empty() && sp.step_log().is_empty());
    }

    #[test]
    fn a_burst_up_stops_at_the_limit_and_never_lowers() {
        let sp = FakeSpeaker::new();
        let me = sp.player().uuid.clone();
        let store = MemStore::default();
        sp.edit(|s| s.volume = 39);
        keys(&sp, &store, 3, Some(40)).unwrap();
        assert_eq!(sp.volume_of(&me), 40, "up to the limit, not past it");
        // at the limit: a note, and nothing is written
        let writes = sp.writes().len();
        let note = keys(&sp, &store, 1, Some(40)).unwrap_err().to_string();
        assert!(note.contains("40"), "{note}");
        assert_eq!((sp.volume_of(&me), sp.writes().len()), (40, writes));
        // above the limit (someone used the Sonos app): up leaves it, it is not pulled down
        sp.edit(|s| s.volume = 55);
        assert!(keys(&sp, &store, 2, Some(40)).is_err());
        assert_eq!(sp.volume_of(&me), 55);
        // down always works
        keys(&sp, &store, -1, Some(40)).unwrap();
        assert_eq!(sp.volume_of(&me), 55 - STEP);
    }

    #[test]
    fn a_level_from_a_list_goes_to_that_level_whatever_the_list_showed() {
        let sp = FakeSpeaker::new();
        let me = sp.player().uuid.clone();
        let store = MemStore::default();
        sp.edit(|s| s.volume = 33);
        level(&sp, &store, 48, None).unwrap();
        assert_eq!(sp.volume_of(&me), 48);
        level(&sp, &store, 13, None).unwrap();
        assert_eq!(sp.volume_of(&me), 13);
        assert_eq!(store.load_undo(&me).unwrap(), None, "no undo step from here");
        // the bounds of the speaker
        level(&sp, &store, -5, None).unwrap();
        assert_eq!(sp.volume_of(&me), 0);
        level(&sp, &store, 400, None).unwrap();
        assert_eq!(sp.volume_of(&me), 100);
    }

    #[test]
    fn the_level_the_speaker_is_at_sends_nothing() {
        let sp = FakeSpeaker::new();
        let store = MemStore::default();
        sp.edit(|s| s.volume = 33);
        assert_eq!(level(&sp, &store, 33, Some(40)).unwrap(), "");
        assert!(sp.writes().is_empty() && sp.step_log().is_empty());
    }

    #[test]
    fn a_level_up_stops_at_the_limit_that_holds_when_it_is_asked_and_never_lowers() {
        let sp = FakeSpeaker::new();
        let me = sp.player().uuid.clone();
        let store = MemStore::default();
        sp.edit(|s| s.volume = 33);
        // an old list offered 48; the limit is 40 now
        level(&sp, &store, 48, Some(40)).unwrap();
        assert_eq!(sp.volume_of(&me), 40, "up to the limit, not past it");
        let writes = sp.writes().len();
        let note = level(&sp, &store, 45, Some(40)).unwrap_err().to_string();
        assert!(note.contains("40"), "{note}");
        assert_eq!((sp.volume_of(&me), sp.writes().len()), (40, writes), "at the limit nothing is written");
        // someone set it above the limit: up leaves it, down brings it down
        sp.edit(|s| s.volume = 55);
        assert!(level(&sp, &store, 60, Some(40)).is_err());
        assert_eq!(sp.volume_of(&me), 55);
        level(&sp, &store, 50, Some(40)).unwrap();
        assert_eq!(sp.volume_of(&me), 50);
    }

    #[test]
    fn a_level_in_a_group_keeps_the_balance_and_no_room_above_the_limit() {
        let sp = FakeSpeaker::new();
        let (me, den) = a_group(&sp); // 20 and 40: the group is at 30
        let store = MemStore::default();
        level(&sp, &store, 45, None).unwrap();
        assert_eq!((sp.volume_of(&me.uuid), sp.volume_of(&den.uuid)), (30, 60), "20:40 became 30:60");
        sp.group_at(&me, &[(&me, 20), (&den, 40)]);
        level(&sp, &store, 45, Some(50)).unwrap();
        assert!(sp.volume_of(&me.uuid) <= 50 && sp.volume_of(&den.uuid) <= 50, "{} {}", sp.volume_of(&me.uuid), sp.volume_of(&den.uuid));
        assert_eq!(sp.group_volume(&me).unwrap(), 37, "the group stops where its loudest room reaches the limit");
    }

    #[test]
    fn a_level_in_a_group_whose_share_under_the_limit_rounds_to_the_present_level_changes_nothing_and_says_the_limit() {
        let sp = FakeSpeaker::new();
        let (me, den) = a_group(&sp);
        sp.group_at(&me, &[(&me, 1), (&den, 49)]); // the group is at 25, the loudest room at 49, the limit at 50: 25 * 50 / 49 is 25
        let store = MemStore::default();
        let before = (sp.volume_of(&me.uuid), sp.volume_of(&den.uuid), sp.group_volume(&me).unwrap());
        assert_eq!(before.2, 25);
        let said = level(&sp, &store, 40, Some(50)).unwrap_err().to_string();
        assert_eq!(said, msg!("volume-at-key-limit", limit = 50).to_string());
        assert_eq!((sp.volume_of(&me.uuid), sp.volume_of(&den.uuid), sp.group_volume(&me).unwrap()), before, "nothing moved");
    }

    #[test]
    fn a_burst_in_a_group_moves_the_group_and_keeps_the_balance_and_no_undo_step() {
        let sp = FakeSpeaker::new();
        let (me, den) = a_group(&sp);
        let store = MemStore::default();
        keys(&sp, &store, 1, None).unwrap();
        assert_eq!(sp.group_log(), [format!("snapshot {}", me.uuid), format!("step {} +{STEP}", me.uuid)]);
        assert!(sp.volume_of(&me.uuid) > 20 && sp.volume_of(&den.uuid) > 40);
        assert_eq!(store.load_undo(&me.uuid).unwrap(), None, "the window's undo step is not touched from here");
    }

    #[test]
    fn a_level_on_a_muted_room_sets_the_volume_first_and_then_turns_the_sound_on() {
        let sp = Arc::new(FakeSpeaker::new());
        let me = sp.player().clone();
        sp.set_room_mute(&me, true).unwrap();
        sp.forget_order();
        let (actor, rx, _) = started(&sp, 0);
        actor.set_and_unmute(Aim::Own, 25, true);
        let d = done(&rx);
        assert!(d.said.is_ok(), "{d:?}");
        assert_eq!(sp.volume_of(&me.uuid), 25);
        assert!(!sp.muted(&me.uuid));
        assert_eq!(&sp.order()[..], ["volume", "mute"], "silent while the level moves, then the sound");
    }

    #[test]
    fn a_plain_level_or_a_step_down_leaves_the_room_muted() {
        let sp = Arc::new(FakeSpeaker::new());
        let me = sp.player().clone();
        sp.set_room_mute(&me, true).unwrap();
        sp.forget_order();
        let (actor, rx, _) = started(&sp, 0);
        actor.step(Aim::Own, -3, None, false);
        done(&rx);
        actor.set(Aim::Own, 5, false);
        done(&rx);
        assert!(sp.muted(&me.uuid), "minus and a plain level never unmute");
        assert!(!sp.order().contains(&"mute"), "no unmute was sent");
    }

    #[test]
    fn a_step_up_on_a_muted_room_moves_the_volume_then_unmutes() {
        let sp = Arc::new(FakeSpeaker::new());
        let me = sp.player().clone();
        let before = sp.volume_of(&me.uuid);
        sp.set_room_mute(&me, true).unwrap();
        sp.forget_order();
        let (actor, rx, _) = started(&sp, 0);
        actor.step_and_unmute(Aim::Own, STEP, None, true);
        assert!(done(&rx).said.is_ok());
        assert_eq!(sp.volume_of(&me.uuid), before + STEP);
        assert!(!sp.muted(&me.uuid));
        assert_eq!(&sp.order()[..], ["volume", "mute"]);
    }

    #[test]
    fn a_step_up_under_the_limit_never_unmutes_to_a_level_above_it() {
        let sp = Arc::new(FakeSpeaker::new());
        let me = sp.player().clone();
        sp.write(Setting::Volume, Value::Level(38)).unwrap();
        sp.set_room_mute(&me, true).unwrap();
        sp.forget_order();
        let (actor, rx, _) = started(&sp, 0);
        actor.step_and_unmute(Aim::Own, 5, Some(40), false);
        done(&rx);
        assert_eq!(sp.volume_of(&me.uuid), 40, "held to the limit");
        assert!(!sp.muted(&me.uuid));
        // at the limit the press does nothing at all: still muted, and the message says why
        sp.set_room_mute(&me, true).unwrap();
        actor.step_and_unmute(Aim::Own, 1, Some(40), false);
        let d = done(&rx);
        assert!(d.said.is_err() && d.still_muted, "the window must show the room muted: {d:?}");
        assert!(sp.muted(&me.uuid), "nothing was written, so nothing was unmuted");
        assert_eq!(sp.volume_of(&me.uuid), 40);
    }

    #[test]
    fn a_drag_that_starts_on_a_muted_room_unmutes_once() {
        let sp = Arc::new(FakeSpeaker::new());
        let me = sp.player().clone();
        sp.set_room_mute(&me, true).unwrap();
        sp.forget_order();
        let (actor, rx, _) = started(&sp, 40);
        actor.set_and_unmute(Aim::Own, 31, true);
        for level in 32..=60 {
            actor.set(Aim::Own, level, false);
        }
        done(&rx);
        assert_eq!(sp.volume_of(&me.uuid), 60);
        assert!(!sp.muted(&me.uuid));
        let unmutes = sp.order().iter().filter(|c| **c == "mute").count();
        assert_eq!(unmutes, 1, "one unmute for the whole drag, not one for each step");
    }

    #[test]
    fn folded_requests_keep_the_unmute() {
        let r = Request::new(Want::Level(30), true).and_unmute().then(Request::new(Want::Level(40), false));
        assert!(r.unmute && r.want == Want::Level(40));
        let r = Request::new(Want::Shift(1), false).then(Request::new(Want::Shift(1), false).and_unmute());
        assert!(r.unmute);
        assert!(!Request::new(Want::Shift(1), false).then(Request::new(Want::Shift(1), false)).unmute);
    }

    #[test]
    fn a_group_is_unmuted_through_its_lead_after_the_group_volume() {
        let sp = Arc::new(FakeSpeaker::new());
        let (me, den) = a_group(&sp);
        sp.set_group_mute(&me, true).unwrap();
        sp.forget_order();
        let (actor, rx, _) = started(&sp, 0);
        actor.set_and_unmute(Aim::Group, 36, true);
        assert!(done(&rx).said.is_ok());
        assert!(!sp.muted(&me.uuid) && !sp.muted(&den.uuid));
        let order = sp.order();
        let first_mute = order.iter().position(|c| *c == "mute").unwrap();
        assert!(first_mute > 0 && order[..first_mute].iter().all(|c| *c == "volume") && order[first_mute..].iter().all(|c| *c == "mute"), "the group's volume, then the sound in every room: {order:?}");
    }

    #[test]
    fn one_room_of_a_group_is_unmuted_by_itself() {
        let sp = Arc::new(FakeSpeaker::new());
        let (me, den) = a_group(&sp);
        sp.set_room_mute(&den, true).unwrap();
        sp.set_room_mute(&me, true).unwrap();
        sp.forget_order();
        let (actor, rx, _) = started(&sp, 0);
        actor.set_and_unmute(Aim::Room(den.clone()), 33, false);
        assert!(done(&rx).said.is_ok());
        assert!(!sp.muted(&den.uuid));
        assert!(sp.muted(&me.uuid), "the other room is left as it was");
        assert_eq!(sp.order(), ["volume", "mute"], "the room's volume, then its sound");
    }

    #[test]
    fn a_refused_unmute_says_what_to_do_and_the_volume_stays_set() {
        let sp = Arc::new(FakeSpeaker::new());
        let me = sp.player().clone();
        sp.set_room_mute(&me, true).unwrap();
        sp.fail_mute_writes(true);
        sp.forget_order();
        let (actor, rx, _) = started(&sp, 0);
        actor.set_and_unmute(Aim::Own, 22, false);
        let d = done(&rx);
        let said = d.said.unwrap_err();
        assert!(said.contains("Couldn't turn the sound back on") && said.contains("try again"), "{said}");
        assert_eq!(sp.volume_of(&me.uuid), 22);
        assert!(sp.muted(&me.uuid));
    }

    #[test]
    fn a_refused_unmute_is_told_as_still_muted_and_nothing_later_unmutes_by_itself() {
        let sp = Arc::new(FakeSpeaker::new());
        let me = sp.player().clone();
        sp.set_room_mute(&me, true).unwrap();
        sp.fail_mute_writes(true);
        let (actor, rx, _) = started(&sp, 0);
        actor.set_and_unmute(Aim::Own, 22, true);
        let d = done(&rx);
        assert!(d.said.is_err() && d.still_muted, "{d:?}");
        // the person unmutes in the Sonos app and mutes again on purpose: a later volume change leaves it muted
        sp.fail_mute_writes(false);
        sp.forget_order();
        actor.set(Aim::Own, 24, false);
        let d = done(&rx);
        assert!(d.said.is_ok() && !d.still_muted, "{d:?}");
        assert!(sp.muted(&me.uuid), "only a request that asks for it unmutes");
        assert_eq!(sp.order(), ["volume"]);
        // asked for again (the window shows muted), it does
        actor.set_and_unmute(Aim::Own, 26, false);
        assert!(!done(&rx).still_muted);
        assert!(!sp.muted(&me.uuid));
    }

    #[test]
    fn a_refusal_in_a_run_is_still_told_when_a_later_change_of_the_run_went_through() {
        let sp = Arc::new(FakeSpeaker::new());
        let me = sp.player().clone();
        sp.set_room_mute(&me, true).unwrap();
        sp.fail_mute_writes(true);
        let (actor, rx, _) = started(&sp, 0);
        actor.set_and_unmute(Aim::Own, 22, true);
        actor.set(Aim::Own, 23, false);
        let d = done(&rx);
        assert!(d.still_muted, "the window must show the room muted: {d:?}");
        assert!(sp.muted(&me.uuid));
    }

    #[test]
    fn a_refused_volume_leaves_the_room_muted_and_sends_no_unmute() {
        let sp = Arc::new(FakeSpeaker::new());
        let me = sp.player().clone();
        sp.set_room_mute(&me, true).unwrap();
        sp.fail_writes_of(Setting::Volume);
        sp.forget_order();
        let (actor, rx, _) = started(&sp, 0);
        actor.set_and_unmute(Aim::Own, 22, false);
        let d = done(&rx);
        assert!(d.said.is_err() && d.still_muted, "the window must show the room muted: {d:?}");
        assert!(sp.muted(&me.uuid));
        assert!(!sp.order().contains(&"mute"), "{:?}", sp.order());
    }

    #[test]
    fn keys_outside_the_window_need_a_speaker_that_plays_right_now() {
        use crate::domain::{NowPlaying, Play};
        let sp = FakeSpeaker::new();
        for (state, ok) in [(Play::Playing, true), (Play::Busy, true), (Play::Paused, false), (Play::Stopped, false)] {
            sp.set_now(NowPlaying { state, ..NowPlaying::default() });
            let said = require_playing(&sp);
            assert_eq!(said.is_ok(), ok, "{state:?}");
            if !ok {
                assert!(said.unwrap_err().to_string().contains("not playing"));
            }
        }
    }
}
