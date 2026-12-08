//! A loop that holds a room's lock for as long as it runs (the automatic profiles, `ceiling watch`, the window's
//! loops) makes room for a job (a fade, an announcement, a soft alarm). The job asks for the room: while the ask
//! stands, the loop lets go of the lock, waits until the job is done, takes the lock back and carries on. The loop's
//! sound is not put back first: it stays the job's starting point, and the loop keeps its note and its place.
//!
//! The ask is kept by the store (a file lock in the settings folder), so it works for a job in this sonostune and
//! for a job in another one on the same computer, a doorbell script for example.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread::sleep;
use std::time::{Duration, Instant};

use super::ports::{LockOutcome, Store};
use crate::R;

/// How long a job waits for a loop to let go of the room, before it says the room is busy. (The tests of this
/// crate shorten it: they hold a room with something that never answers.)
pub const ASK_WAIT: Duration = if cfg!(test) { Duration::from_millis(400) } else { Duration::from_secs(8) };

/// How long a loop that was stopped while a job had the room waits for it, to put its sound back.
pub const PATIENCE: Duration = Duration::from_secs(40);

/// How often both sides look at the lock.
const POLL: Duration = Duration::from_millis(25);

/// What happened when a loop looked for a job that wanted its room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lent {
    /// Nobody asked: the loop still holds the room.
    No,
    /// A job had the room, and the loop has it again.
    Back,
    /// The loop was stopped and the job did not give the room back in time: the loop does not hold it.
    Lost,
}

/// A loop's hold on its room, which it can let go of for a job.
pub struct Lease<'a> {
    store: &'a dyn Store,
    uuid: String,
    held: Mutex<Option<Box<dyn Send>>>,
    /// How long to wait for a job once the loop was stopped.
    patience: Duration,
    /// Called once when the loop was stopped while a job still has the room (the terminal says it waits).
    on_waiting: Option<Box<dyn Fn() + Send + Sync + 'a>>,
}

impl<'a> Lease<'a> {
    pub fn new(store: &'a dyn Store, uuid: &str, lock: Box<dyn Send>) -> Lease<'a> {
        Lease { store, uuid: uuid.to_string(), held: Mutex::new(Some(lock)), patience: PATIENCE, on_waiting: None }
    }

    /// The same, with its own patience (for a test).
    pub fn with_patience(mut self, patience: Duration) -> Lease<'a> {
        self.patience = patience;
        self
    }

    /// Say something when the loop is stopped while a job has the room and it has to wait for the job.
    pub fn with_waiting(mut self, say: impl Fn() + Send + Sync + 'a) -> Lease<'a> {
        self.on_waiting = Some(Box::new(say));
        self
    }

    fn held(&self) -> std::sync::MutexGuard<'_, Option<Box<dyn Send>>> {
        self.held.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Does the loop hold the room now?
    pub fn holding(&self) -> bool {
        self.held().is_some()
    }

    /// Look for a job that wants the room, and when there is one, let go until it is done. Called by the loop
    /// between two looks at the speaker: the loop writes nothing while it does not hold the room. Once `stop` is
    /// set the loop waits only as long as its patience.
    pub fn make_room(&self, stop: &AtomicBool) -> Lent {
        if !self.holding() || !self.store.room_asked(&self.uuid) {
            return Lent::No;
        }
        // the loop says it is alive and waiting before it lets go: a note in the room's main slot is its own
        // (a look at the marker by someone else holds it for a moment: asked again a few times)
        let mut lent_marker = None;
        for _ in 0..200 {
            match self.store.lend_room(&self.uuid) {
                Ok(Some(m)) => {
                    lent_marker = Some(m);
                    break;
                }
                Ok(None) => sleep(Duration::from_millis(1)),
                Err(_) => break,
            }
        }
        // without the marker a job could take the loop's note for a dead run's: the room is not let go of, and the job
        // waits and is told the room is busy
        let Some(lent_marker) = lent_marker else { return Lent::No };
        drop(self.held().take());
        let mut stopped: Option<Instant> = None;
        loop {
            if stop.load(Ordering::SeqCst) {
                if stopped.is_none() {
                    if let Some(say) = &self.on_waiting {
                        say();
                    }
                }
                let since = *stopped.get_or_insert_with(Instant::now);
                if since.elapsed() >= self.patience {
                    return Lent::Lost;
                }
            }
            // a second job that asked comes before us
            if !self.store.room_asked(&self.uuid) {
                if let Ok(LockOutcome::Got(lock)) = self.store.lock_raw(&self.uuid) {
                    *self.held() = Some(lock);
                    drop(lent_marker);
                    return Lent::Back;
                }
            }
            sleep(POLL);
        }
    }

    /// Take the room back if it was lent and is free, waiting up to `wait`. For the way out, when the sound is put
    /// back. True when the loop holds the room.
    pub fn reclaim(&self, wait: Duration) -> bool {
        let until = Instant::now() + wait;
        loop {
            if self.holding() {
                return true;
            }
            if let Ok(LockOutcome::Got(lock)) = self.store.lock_raw(&self.uuid) {
                *self.held() = Some(lock);
                return true;
            }
            if Instant::now() >= until {
                return false;
            }
            sleep(POLL);
        }
    }
}

/// How long a loop waits before it tries again to put back a job that died on its room, when the speaker did not answer.
pub const RETRY: Duration = Duration::from_secs(5);

/// A job that died while it had the room left a note: the loop puts back what it changed when it gets the room
/// back, and tries again every few seconds while the speaker does not answer.
#[derive(Default)]
pub struct DeadJob {
    retry_at: Option<Instant>,
    told: Option<String>,
}

impl DeadJob {
    /// `now`: the room was just given back, look at once. Otherwise only when an earlier try is due again.
    pub fn look(&mut self, sp: &dyn super::ports::Speaker, store: &dyn Store, now: bool, say: &mut dyn FnMut(super::recover::Told)) {
        use super::recover::{recover_jobs, Recovery, Told};
        if !now && self.retry_at.is_none_or(|t| Instant::now() < t) {
            return;
        }
        match recover_jobs(sp, store) {
            Recovery::Nothing | Recovery::Done(None) => {
                self.retry_at = None;
                self.told = None;
            }
            Recovery::Done(Some(m)) => {
                self.retry_at = None;
                self.told = None;
                say(Told::News(m));
            }
            Recovery::Pending(m) => {
                self.retry_at = Some(Instant::now() + RETRY);
                if self.told.as_ref() != Some(&m) {
                    self.told = Some(m.clone());
                    say(Told::Stuck(m));
                }
            }
        }
    }

    /// Is a try due again? (For a test.)
    pub fn waiting(&self) -> bool {
        self.retry_at.is_some()
    }
}

/// Take the room for a job: at once when it is free, otherwise ask the loop that holds it to let go, and wait up to
/// `wait` for it. The bool is true when the room was lent by a live loop that waits for it: the loop's note in the
/// room's main slot is then not a run that died, so the job leaves it alone and keeps its own note in a slot of its own.
pub fn take_room_within(store: &dyn Store, uuid: &str, wait: Duration) -> R<(LockOutcome, bool)> {
    if let LockOutcome::Got(lock) = store.lock_raw(uuid)? {
        // free at once, but a loop may be waiting for a job that was here a moment ago
        let lent = store.room_lent(uuid);
        return Ok((LockOutcome::Got(lock), lent));
    }
    let until = Instant::now() + wait;
    let mut ask: Option<Box<dyn Send>> = None;
    let mut last;
    loop {
        if ask.is_none() {
            ask = store.ask_for_room(uuid)?;
        }
        sleep(POLL);
        match store.lock_raw(uuid)? {
            LockOutcome::Got(lock) => {
                let lent = store.room_lent(uuid);
                return Ok((LockOutcome::Got(lock), lent));
            }
            busy => last = busy,
        }
        if Instant::now() >= until {
            // the ask is withdrawn as `ask` goes out of scope
            return Ok((last, false));
        }
    }
}

/// The room for a job: see `take_room_within`, with the usual wait.
pub fn take_room(store: &dyn Store, uuid: &str) -> R<(LockOutcome, bool)> {
    take_room_within(store, uuid, ASK_WAIT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::MemStore;
    use std::sync::Arc;

    const ROOM: &str = "RINCON_A";

    fn lock(store: &MemStore) -> Box<dyn Send> {
        store.lock_auto(ROOM).unwrap().got().unwrap()
    }

    /// Sets `stop` when it goes out of scope, also when the test panics: a scoped loop thread that is never told to
    /// stop would turn a failed assertion into a test that never ends.
    struct Stops<'a>(&'a AtomicBool);
    impl Drop for Stops<'_> {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }

    /// A loop that looks for a job every few milliseconds until `stop`, and what it saw.
    fn looping(store: &MemStore, stop: &AtomicBool, patience: Duration) -> Vec<Lent> {
        let lease = Lease::new(store, ROOM, lock(store)).with_patience(patience);
        let mut seen = Vec::new();
        while !stop.load(Ordering::SeqCst) {
            match lease.make_room(stop) {
                Lent::No => {}
                other => {
                    seen.push(other);
                    if other == Lent::Lost {
                        break;
                    }
                }
            }
            sleep(Duration::from_millis(2));
        }
        assert_eq!(lease.holding(), !seen.contains(&Lent::Lost));
        seen
    }

    #[test]
    fn a_look_at_the_lent_marker_at_the_same_moment_does_not_lose_it() {
        let store = MemStore::default();
        store.lend_collisions.store(5, Ordering::SeqCst);
        let lease = Lease::new(&store, ROOM, lock(&store));
        let stop = AtomicBool::new(false);
        std::thread::scope(|s| {
            let _stops = Stops(&stop);
            let looped = s.spawn(|| {
                let mut seen = Vec::new();
                while !stop.load(Ordering::SeqCst) {
                    match lease.make_room(&stop) {
                        Lent::No => sleep(Duration::from_millis(2)),
                        other => seen.push(other),
                    }
                }
                seen
            });
            let (got, lent) = take_room_within(&store, ROOM, Duration::from_secs(5)).unwrap();
            // the marker is there although the first tries collided with a look at it
            assert!(lent, "the marker was set in spite of the collisions");
            drop(got);
            let until = Instant::now() + Duration::from_secs(5);
            while !store.lock_held(ROOM) && Instant::now() < until {
                sleep(Duration::from_millis(1));
            }
            stop.store(true, Ordering::SeqCst);
            assert_eq!(looped.join().unwrap(), [Lent::Back]);
        });
        assert!(!store.room_lent(ROOM), "the marker goes when the loop has the room again");
    }

    #[test]
    fn a_job_that_died_and_could_not_be_put_back_is_tried_again_and_said_once() {
        use crate::app::fakes::FakeSpeaker;
        use crate::app::ports::Speaker;
        use crate::app::recover::Told;
        use crate::domain::note::{Fade, Job, Note};
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let uuid = sp.player().uuid.clone();
        sp.edit(|s| s.volume = 0);
        sp.set_now(crate::domain::NowPlaying { state: crate::domain::Play::Playing, ..Default::default() });
        store.save_note_for(true, &Note { room: uuid.clone(), name: "Fake Room".into(), since: crate::app::recover::unix_now(), job: Job::Fade(Fade { before: 30, low: 0, high: 30, started: false, restore: true }) }).unwrap();
        let (mut dead, mut said) = (DeadJob::default(), Vec::new());
        dead.look(&sp, &store, false, &mut |t: Told| said.push(t));
        assert!(said.is_empty() && !dead.waiting(), "nothing to look at until the room was given back");
        sp.fail_reads(true);
        dead.look(&sp, &store, true, &mut |t: Told| said.push(t));
        assert!(matches!(said.as_slice(), [Told::Stuck(_)]) && dead.waiting(), "said as a problem, and to be tried again");
        dead.look(&sp, &store, false, &mut |t: Told| said.push(t));
        assert_eq!(said.len(), 1, "not before it is due");
        dead.retry_at = Some(Instant::now());
        dead.look(&sp, &store, false, &mut |t: Told| said.push(t));
        assert_eq!(said.len(), 1, "the same trouble is not said twice");
        assert_eq!(sp.state().volume, 0);
        sp.fail_reads(false);
        dead.retry_at = Some(Instant::now());
        dead.look(&sp, &store, false, &mut |t: Told| said.push(t));
        assert_eq!(sp.state().volume, 30, "put back on the next pass once the speaker answers");
        assert!(matches!(said.last(), Some(Told::News(_))) && !dead.waiting());
        assert!(store.note_text(&crate::app::ports::job_slot(&uuid)).is_none());
    }

    #[test]
    fn a_loop_that_cannot_say_it_waits_keeps_the_room_and_the_job_is_told_it_is_busy() {
        let store = MemStore::default();
        store.lend_collisions.store(usize::MAX, Ordering::SeqCst); // the marker can never be taken
        let lease = Lease::new(&store, ROOM, lock(&store));
        let _ask = store.ask_for_room(ROOM).unwrap().unwrap();
        assert_eq!(lease.make_room(&AtomicBool::new(false)), Lent::No);
        assert!(lease.holding() && store.lock_held(ROOM), "the lock was not let go of");
        let (outcome, lent) = take_room_within(&store, ROOM, Duration::from_millis(100)).unwrap();
        assert!(matches!(outcome, LockOutcome::HeldHere) && !lent, "the job waits and is refused");
    }

    #[test]
    fn nobody_asking_leaves_the_room_with_the_loop() {
        let store = MemStore::default();
        let lease = Lease::new(&store, ROOM, lock(&store));
        assert_eq!(lease.make_room(&AtomicBool::new(false)), Lent::No);
        assert!(store.lock_held(ROOM));
        assert!(matches!(store.lock_auto(ROOM).unwrap(), LockOutcome::HeldHere));
    }

    #[test]
    fn a_job_gets_the_room_from_a_loop_that_holds_it_and_the_loop_takes_it_back() {
        let store = MemStore::default();
        let stop = AtomicBool::new(false);
        std::thread::scope(|s| {
            let looped = s.spawn(|| looping(&store, &stop, PATIENCE));
            let _stops = Stops(&stop);
            while !store.lock_held(ROOM) {
                sleep(Duration::from_millis(1));
            }
            let (got, lent) = take_room_within(&store, ROOM, Duration::from_secs(5)).unwrap();
            assert!(lent, "handed over by waiting");
            let job = got.got().expect("the job has the room");
            assert!(!store.room_asked(ROOM), "the ask is over once the job has the room");
            sleep(Duration::from_millis(60));
            assert!(store.lock_held(ROOM), "the job holds it, and the loop is waiting");
            drop(job);
            let until = Instant::now() + Duration::from_secs(5);
            while !store.lock_held(ROOM) && Instant::now() < until {
                sleep(Duration::from_millis(1));
            }
            assert!(store.lock_held(ROOM), "the loop has the room again");
            stop.store(true, Ordering::SeqCst);
            assert_eq!(looped.join().unwrap(), [Lent::Back]);
        });
        assert!(!store.lock_held(ROOM), "the loop's end lets go of it");
    }

    #[test]
    fn a_job_that_fails_or_panics_still_hands_the_room_back() {
        let store = Arc::new(MemStore::default());
        let stop = AtomicBool::new(false);
        std::thread::scope(|s| {
            let looped = s.spawn(|| looping(&store, &stop, PATIENCE));
            let _stops = Stops(&stop);
            while !store.lock_held(ROOM) {
                sleep(Duration::from_millis(1));
            }
            // fails: the job gets the room and returns an error at once
            let failed = take_room_within(&*store, ROOM, Duration::from_secs(5)).map(|(got, _)| got.got().map(drop).ok_or("busy"));
            assert!(failed.is_ok());
            let until = Instant::now() + Duration::from_secs(5);
            while !store.lock_held(ROOM) && Instant::now() < until {
                sleep(Duration::from_millis(1));
            }
            // panics while it holds the room
            let st = store.clone();
            let died = std::thread::spawn(move || {
                let (got, lent) = take_room_within(&*st, ROOM, Duration::from_secs(5)).unwrap();
                let _room = got.got().unwrap();
                assert!(lent);
                panic!("the job crashed");
            })
            .join();
            assert!(died.is_err());
            let until = Instant::now() + Duration::from_secs(5);
            while !store.lock_held(ROOM) && Instant::now() < until {
                sleep(Duration::from_millis(1));
            }
            assert!(store.lock_held(ROOM), "the loop got the room back after both");
            stop.store(true, Ordering::SeqCst);
            assert_eq!(looped.join().unwrap(), [Lent::Back, Lent::Back]);
        });
    }

    #[test]
    fn a_loop_stopped_while_a_job_has_the_room_gives_up_after_its_patience_and_writes_nothing() {
        let store = MemStore::default();
        let stop = AtomicBool::new(false);
        std::thread::scope(|s| {
            let looped = s.spawn(|| looping(&store, &stop, Duration::from_millis(120)));
            let _stops = Stops(&stop);
            while !store.lock_held(ROOM) {
                sleep(Duration::from_millis(1));
            }
            let (got, _) = take_room_within(&store, ROOM, Duration::from_secs(5)).unwrap();
            let job = got.got().unwrap();
            stop.store(true, Ordering::SeqCst);
            assert_eq!(looped.join().unwrap(), [Lent::Lost], "the loop ends without the room");
            assert!(store.lock_held(ROOM), "and the job still has it");
            drop(job);
        });
        assert!(!store.lock_held(ROOM));
    }

    #[test]
    fn a_loop_stopped_while_a_job_has_the_room_waits_for_it_when_the_job_is_quick() {
        let store = MemStore::default();
        let stop = AtomicBool::new(false);
        std::thread::scope(|s| {
            let looped = s.spawn(|| looping(&store, &stop, Duration::from_secs(5)));
            let _stops = Stops(&stop);
            while !store.lock_held(ROOM) {
                sleep(Duration::from_millis(1));
            }
            let (got, _) = take_room_within(&store, ROOM, Duration::from_secs(5)).unwrap();
            let job = got.got().unwrap();
            stop.store(true, Ordering::SeqCst);
            sleep(Duration::from_millis(50));
            drop(job);
            assert_eq!(looped.join().unwrap(), [Lent::Back], "it took the room back to put its sound back");
        });
    }

    #[test]
    fn a_holder_that_does_not_answer_gets_the_job_refused_and_the_ask_withdrawn() {
        let store = MemStore::default();
        let _measuring = lock(&store); // holds the room and never looks at an ask
        let started = Instant::now();
        let (outcome, lent) = take_room_within(&store, ROOM, Duration::from_millis(150)).unwrap();
        assert!(matches!(outcome, LockOutcome::HeldHere) && !lent);
        assert!(started.elapsed() >= Duration::from_millis(150));
        assert!(!store.room_asked(ROOM), "the ask is withdrawn");
        store.foreign.lock().unwrap().push("RINCON_B".into());
        let (other, _) = take_room_within(&store, "RINCON_B", Duration::from_millis(50)).unwrap();
        assert!(matches!(other, LockOutcome::HeldElsewhere), "another sonostune that does not answer");
    }

    #[test]
    fn a_free_room_is_taken_at_once_and_is_not_a_handover() {
        let store = MemStore::default();
        let (got, lent) = take_room_within(&store, ROOM, Duration::from_secs(5)).unwrap();
        assert!(got.got().is_some() && !lent);
        assert!(!store.room_asked(ROOM));
    }

    #[test]
    fn another_sonostune_that_takes_the_room_while_it_is_lent_keeps_it() {
        let store = MemStore::default();
        let stop = AtomicBool::new(false);
        std::thread::scope(|s| {
            let looped = s.spawn(|| looping(&store, &stop, Duration::from_millis(100)));
            let _stops = Stops(&stop);
            while !store.lock_held(ROOM) {
                sleep(Duration::from_millis(1));
            }
            let (got, _) = take_room_within(&store, ROOM, Duration::from_secs(5)).unwrap();
            let job = got.got().unwrap();
            // between the job and the loop, another process takes the room
            store.foreign.lock().unwrap().push(ROOM.into());
            drop(job);
            sleep(Duration::from_millis(80));
            assert!(!store.lock_held(ROOM), "the loop could not take it");
            stop.store(true, Ordering::SeqCst);
            let seen = looped.join().unwrap();
            assert!(seen.is_empty() || seen == [Lent::Lost], "{seen:?}");
        });
    }

    #[test]
    fn reclaiming_takes_a_free_room_and_gives_up_on_a_busy_one() {
        let store = MemStore::default();
        let lease = Lease::new(&store, ROOM, lock(&store));
        assert!(lease.reclaim(Duration::ZERO), "already ours");
        let job = {
            drop(lease.held().take());
            lock(&store)
        };
        assert!(!lease.reclaim(Duration::from_millis(30)));
        drop(job);
        assert!(lease.reclaim(Duration::from_millis(30)));
    }
}
