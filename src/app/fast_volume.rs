//! Volume that keeps up with a hand. A slider drag, a tap on plus or minus and a press of the phone's keys
//! can come far faster than a speaker answers. This takes them in at once and sends the speaker no more than
//! one request at a time: while one is on its way, the ones that follow are folded into one, and the last
//! level always wins. When the speaker is done, it is asked how loud it really is, and that is handed back,
//! so a window that showed a level the speaker did not take can put it right.
//!
//! The work itself is `volume::set`, `volume::set_room` and `volume::step`, so a group, the balance
//! between rooms and the undo step behave as everywhere else.

use std::collections::VecDeque;
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use super::control;
use super::ports::{Speaker, Store};
use super::volume::{self, Levels, Way};
use crate::domain::{Player, Setting, Value};
use crate::R;

/// How far one tap on plus or minus, or one press of a phone key, moves the volume (on the speaker's 0 to 100).
pub const STEP: i64 = 2;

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
    /// How many requests this stands for.
    count: usize,
}

impl Request {
    pub fn new(want: Want, undoable: bool) -> Request {
        Request { want, undoable, count: 1 }
    }

    /// This request, then `later`, as one. A level wins over what came before it; a shift adds to it.
    pub fn then(self, later: Request) -> Request {
        let want = match (self.want, later.want) {
            (_, Want::Level(v)) => Want::Level(v.clamp(0, 100)),
            (Want::Level(v), Want::Shift(d)) => Want::Level((v + d).clamp(0, 100)),
            (Want::Shift(a), Want::Shift(b)) => Want::Shift((a + b).clamp(-100, 100)),
        };
        Request { want, undoable: self.undoable || later.undoable, count: self.count + later.count }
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
/// never passes the limit, and does nothing when the volume is already at or above it. Going down always works.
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
}

/// Counts the requests that are not done yet, so others can wait for the speaker to be quiet.
#[derive(Default)]
pub struct Gauge {
    open: Mutex<usize>,
    quiet: Condvar,
}

impl Gauge {
    fn add(&self, n: usize) {
        *self.open.lock().unwrap() += n;
    }

    fn sub(&self, n: usize) {
        let mut open = self.open.lock().unwrap();
        *open = open.saturating_sub(n);
        if *open == 0 {
            self.quiet.notify_all();
        }
    }

    /// Is a request waiting or on its way?
    pub fn busy(&self) -> bool {
        *self.open.lock().unwrap() > 0
    }

    /// Wait until every request is done, for at most `limit`. False when it was not quiet by then.
    /// Undo and profiles wait here first, so a volume write cannot land on top of them.
    pub fn settle(&self, limit: Duration) -> bool {
        let end = Instant::now() + limit;
        let mut open = self.open.lock().unwrap();
        while *open > 0 {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            open = self.quiet.wait_timeout(open, left).unwrap().0;
        }
        true
    }
}

/// The handle to the thread that talks to the speaker for volume. Dropping it ends the thread, once the
/// request it is busy with is over.
pub struct VolumeActor {
    tx: Sender<(Aim, Request)>,
    gauge: Arc<Gauge>,
}

impl VolumeActor {
    /// Start the thread. `tell` is called, from that thread, when a run of changes for one aim is over.
    pub fn start(sp: Arc<dyn Speaker>, store: Arc<dyn Store>, tell: impl Fn(Done) + Send + 'static) -> VolumeActor {
        let (tx, rx) = channel();
        let gauge = Arc::new(Gauge::default());
        let g = gauge.clone();
        thread::spawn(move || work(&*sp, &*store, &rx, &g, &tell));
        VolumeActor { tx, gauge }
    }

    /// Go to this level. `undoable`: this starts a new undo step.
    pub fn set(&self, aim: Aim, level: i64, undoable: bool) {
        self.send(aim, Request::new(Want::Level(level), undoable));
    }

    /// Go up or down by `delta` (`Aim::Own` or `Aim::Group`).
    pub fn step(&self, aim: Aim, delta: i64, undoable: bool) {
        self.send(aim, Request::new(Want::Shift(delta), undoable));
    }

    fn send(&self, aim: Aim, request: Request) {
        self.gauge.add(1);
        if self.tx.send((aim, request)).is_err() {
            // the thread is gone: nothing will ever finish this
            self.gauge.sub(1);
        }
    }

    pub fn gauge(&self) -> Arc<Gauge> {
        self.gauge.clone()
    }

    /// Is a change waiting or on its way?
    pub fn busy(&self) -> bool {
        self.gauge.busy()
    }
}

fn work(sp: &dyn Speaker, store: &dyn Store, rx: &Receiver<(Aim, Request)>, gauge: &Gauge, tell: &dyn Fn(Done)) {
    let mut waiting = Waiting::default();
    loop {
        // sleep until there is something to do; a handle that is dropped ends the thread
        match rx.recv() {
            Ok((aim, request)) => waiting.put(aim, request),
            Err(_) => return,
        }
        while let Some((aim, request)) = {
            gather(rx, &mut waiting);
            waiting.take()
        } {
            let said = send(sp, store, &aim, &request);
            // whatever came in while the speaker was busy is folded now; only the last one of a run is told about
            gather(rx, &mut waiting);
            gauge.sub(request.count);
            if !waiting.has(&aim) {
                let now = read_back(sp, &aim);
                tell(Done { aim, now, said: said.map_err(|e| e.to_string()) });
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

/// The one request on its way to the speaker.
fn send(sp: &dyn Speaker, store: &dyn Store, aim: &Aim, request: &Request) -> R<String> {
    let undoable = request.undoable;
    match (aim, request.want) {
        (Aim::Own, Want::Level(v)) => control::change(sp, store, Setting::Volume, Value::Level(v), undoable),
        (Aim::Own, Want::Shift(d)) => volume::step(sp, store, d, Way::RoomOnly, undoable),
        (Aim::Group, Want::Level(v)) => volume::set(sp, store, v, Way::Group, undoable),
        (Aim::Group, Want::Shift(d)) => volume::step(sp, store, d, Way::Group, undoable),
        (Aim::Room(p), Want::Level(v)) => volume::set_room(sp, store, p, v, undoable),
        // nothing asks one room of a group to step: it is the group's and the main slider's job
        (Aim::Room(p), Want::Shift(d)) => {
            let now = sp.room_volume(p)?;
            volume::set_room(sp, store, p, (now + d).clamp(0, 100), undoable)
        }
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
        assert_eq!(key_request(55, 2, Some(40)), None, "above the limit up does nothing, and does not pull it down");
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
            actor.step(Aim::Own, STEP, false);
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
        actor.step(Aim::Own, -STEP, false);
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
        actor.step(Aim::Group, STEP, false);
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
}
