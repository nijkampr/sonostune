//! Live updates: the speaker tells us when something changed, and the window
//! reads it again at once. A notice is only a wake-up; what changed is read
//! with the same calls as always. While notices arrive the regular reading
//! slows to a safety net. If the speaker can't be subscribed to, or says
//! nothing at all, we go back to reading every couple of seconds.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use super::ports::{EventService, Events, Subscription};

/// How often to read while notices come in: only a safety net.
pub const SAFETY: Duration = Duration::from_secs(10);
/// The speaker sends a first notice at once. Without one by now, it can't reach us.
pub const FIRST_NOTICE: Duration = Duration::from_secs(5);
/// What we ask for.
const SERVICES: [EventService; 2] = [EventService::Transport, EventService::Rendering];

/// Said once in the window when live updates don't work. Not a problem, so it says what to do only if you want them.
pub const NO_LIVE: &str = "No live updates from the speaker, so we check every couple of seconds. If your computer asked about incoming connections, allow them to get live updates.";

/// Time, as the use case sees it. A test moves it by hand.
pub trait Clock: Send {
    /// Time since some fixed start; only ever grows.
    fn now(&self) -> Duration;
}

pub struct SystemClock(Instant);

impl SystemClock {
    pub fn new() -> Self {
        SystemClock(Instant::now())
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn now(&self) -> Duration {
        self.0.elapsed()
    }
}

/// Keeps one subscription alive and says when a notice came in.
pub struct Watcher<C: Clock> {
    events: Arc<dyn Events>,
    clock: C,
    sub: Option<Box<dyn Subscription>>,
    /// When we subscribed (the first notice is due within `FIRST_NOTICE` of it).
    since: Duration,
    heard: bool,
    renew_at: Duration,
    note: Option<String>,
}

impl<C: Clock> Watcher<C> {
    /// Subscribe. A failure is not an error: the watcher just stays in the
    /// fallback and `take_note` says so.
    pub fn start(events: Arc<dyn Events>, clock: C) -> Self {
        let mut w = Watcher { events, clock, sub: None, since: Duration::ZERO, heard: false, renew_at: Duration::ZERO, note: None };
        w.subscribe();
        w
    }

    fn subscribe(&mut self) {
        match self.events.subscribe(&SERVICES) {
            Ok(sub) => {
                let now = self.clock.now();
                self.since = now;
                self.heard = false;
                self.renew_at = now + sub.timeout() / 2;
                self.sub = Some(sub);
            }
            Err(_) => self.give_up(),
        }
    }

    fn give_up(&mut self) {
        if let Some(mut sub) = self.sub.take() {
            sub.shutdown();
        }
        self.note = Some(NO_LIVE.to_string());
    }

    /// Notices are coming in, so reading is only a safety net.
    pub fn slow(&self) -> bool {
        self.sub.is_some() && self.heard
    }

    /// How long to wait before reading again: `fast` unless notices are coming in.
    pub fn interval(&self, fast: Duration) -> Duration {
        if self.slow() {
            SAFETY
        } else {
            fast
        }
    }

    /// The line for the window when we gave up, once.
    pub fn take_note(&mut self) -> Option<String> {
        self.note.take()
    }

    /// Wait up to `max` for a notice, and keep the subscription in order
    /// (renew it, or give up). True when a notice came in. Without a
    /// subscription it just waits.
    pub fn wait(&mut self, max: Duration) -> bool {
        let Some(sub) = self.sub.as_mut() else {
            thread::sleep(max);
            return false;
        };
        let got = match sub.changes().recv_timeout(max) {
            Ok(()) => {
                // a burst of notices is one wake-up
                while sub.changes().try_recv().is_ok() {}
                true
            }
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => {
                self.give_up();
                return false;
            }
        };
        self.heard |= got;
        self.upkeep();
        got
    }

    fn upkeep(&mut self) {
        let now = self.clock.now();
        if !self.heard && now.saturating_sub(self.since) >= FIRST_NOTICE {
            self.give_up();
        } else if now >= self.renew_at {
            let Some(sub) = self.sub.as_mut() else { return };
            if sub.renew().is_ok() {
                self.renew_at = now + sub.timeout() / 2;
            } else {
                // it forgot us: start over once, then give up
                if let Some(mut old) = self.sub.take() {
                    old.shutdown();
                }
                self.subscribe();
            }
        }
    }

    /// Tell the speaker we're done.
    pub fn finish(&mut self) {
        if let Some(mut sub) = self.sub.take() {
            sub.shutdown();
        }
    }
}

/// How fast the readers should go now, shared with them.
#[derive(Clone, Default)]
pub struct Pace(Arc<AtomicBool>);

impl Pace {
    /// `fast` while we have to ask, a slow safety net while notices come in.
    pub fn every(&self, fast: Duration) -> Duration {
        if self.0.load(Ordering::SeqCst) {
            SAFETY
        } else {
            fast
        }
    }
}

/// The watcher on its own thread, for a window. Dropping it unsubscribes
/// (and waits for that, a second or two at most).
pub struct Live {
    stop: Arc<AtomicBool>,
    pace: Pace,
    wakers: Arc<Mutex<Vec<Sender<()>>>>,
    notes: Receiver<String>,
    thread: Option<JoinHandle<()>>,
}

impl Live {
    /// Subscribes in the background, so the window never waits on it.
    pub fn start(events: Arc<dyn Events>) -> Live {
        let stop = Arc::new(AtomicBool::new(false));
        let pace = Pace::default();
        let wakers: Arc<Mutex<Vec<Sender<()>>>> = Arc::default();
        let (note_tx, notes) = channel();
        let thread = {
            let (stop, pace, wakers) = (stop.clone(), pace.clone(), wakers.clone());
            thread::spawn(move || {
                let mut w = Watcher::start(events, SystemClock::new());
                while !stop.load(Ordering::SeqCst) {
                    let got = w.wait(Duration::from_millis(250));
                    pace.0.store(w.slow(), Ordering::SeqCst);
                    if let Some(note) = w.take_note() {
                        let _ = note_tx.send(note);
                    }
                    if got {
                        if let Ok(mut list) = wakers.lock() {
                            list.retain(|tx| tx.send(()).is_ok());
                        }
                    }
                }
                w.finish();
            })
        };
        Live { stop, pace, wakers, notes, thread: Some(thread) }
    }

    /// How the readers learn how fast to go.
    pub fn pace(&self) -> Pace {
        self.pace.clone()
    }

    /// Send `()` to `tx` whenever something changed.
    pub fn wake_on(&self, tx: Sender<()>) {
        if let Ok(mut list) = self.wakers.lock() {
            list.push(tx);
        }
    }

    /// The line for the window, if live updates didn't work out.
    pub fn note(&self) -> Option<String> {
        self.notes.try_iter().last()
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeClock, FakeEvents};

    const FAST: Duration = Duration::from_secs(2);
    const NOW: Duration = Duration::ZERO;

    fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    fn watcher(timeout: u64) -> (Watcher<FakeClock>, FakeEvents, FakeClock) {
        let (events, clock) = (FakeEvents::new(secs(timeout)), FakeClock::default());
        (Watcher::start(Arc::new(events.clone()), clock.clone()), events, clock)
    }

    #[test]
    fn it_asks_for_both_services_and_reads_fast_until_the_first_notice() {
        let (mut w, events, _) = watcher(600);
        assert_eq!(events.subscribes(), vec![vec![EventService::Transport, EventService::Rendering]]);
        assert_eq!(w.interval(FAST), FAST);
        assert!(!w.wait(NOW), "nothing yet");
        assert_eq!(w.interval(FAST), FAST);
        assert_eq!(w.take_note(), None);
    }

    #[test]
    fn notices_slow_the_reading_to_a_safety_net() {
        let (mut w, events, _) = watcher(600);
        events.notify();
        assert!(w.wait(NOW));
        assert_eq!(w.interval(FAST), SAFETY);
        assert_eq!(w.interval(Duration::from_millis(1500)), SAFETY);
        assert_eq!(w.take_note(), None);
    }

    #[test]
    fn a_burst_of_notices_is_one_wake_up() {
        let (mut w, events, _) = watcher(600);
        (0..5).for_each(|_| events.notify());
        assert!(w.wait(NOW));
        assert!(!w.wait(NOW), "the rest were taken with it");
    }

    #[test]
    fn no_first_notice_in_five_seconds_falls_back_quietly() {
        let (mut w, events, clock) = watcher(600);
        clock.advance(secs(4));
        assert!(!w.wait(NOW));
        assert_eq!(w.take_note(), None, "still waiting");
        clock.advance(secs(1));
        assert!(!w.wait(NOW));
        assert_eq!(w.interval(FAST), FAST);
        assert_eq!(w.take_note().as_deref(), Some(NO_LIVE));
        assert_eq!(w.take_note(), None, "said once");
        assert_eq!(events.shutdowns(), 1, "it hangs up on a speaker that says nothing");
        // and it stays that way, however late a notice would come
        events.notify();
        assert!(!w.wait(NOW));
        assert_eq!(w.interval(FAST), FAST);
    }

    #[test]
    fn a_notice_just_in_time_keeps_it_alive() {
        let (mut w, events, clock) = watcher(600);
        clock.advance(Duration::from_millis(4999));
        events.notify();
        assert!(w.wait(NOW));
        clock.advance(secs(60));
        assert!(!w.wait(NOW));
        assert_eq!(w.interval(FAST), SAFETY, "no news for a minute is not a reason to give up");
        assert_eq!(events.shutdowns(), 0);
    }

    #[test]
    fn a_refused_subscription_means_fast_reading_and_one_quiet_line() {
        let events = FakeEvents::new(secs(600));
        events.refuse_subscribes(1);
        let mut w = Watcher::start(Arc::new(events.clone()), FakeClock::default());
        assert_eq!(w.take_note().as_deref(), Some(NO_LIVE));
        assert_eq!(w.interval(FAST), FAST);
        assert!(!w.wait(NOW));
        assert_eq!(events.renews(), 0);
    }

    #[test]
    fn it_renews_at_half_the_time_the_speaker_gave() {
        let (mut w, events, clock) = watcher(600);
        events.notify();
        w.wait(NOW);
        clock.advance(secs(299));
        w.wait(NOW);
        assert_eq!(events.renews(), 0);
        clock.advance(secs(1));
        w.wait(NOW);
        assert_eq!(events.renews(), 1);
        // the next one is another half away
        clock.advance(secs(299));
        w.wait(NOW);
        assert_eq!(events.renews(), 1);
        clock.advance(secs(1));
        w.wait(NOW);
        assert_eq!(events.renews(), 2);
        assert_eq!(events.subscribes().len(), 1, "renewing is not subscribing again");
        assert_eq!(w.interval(FAST), SAFETY);
    }

    #[test]
    fn a_failed_renewal_subscribes_fresh_once_and_waits_for_its_first_notice() {
        let (mut w, events, clock) = watcher(600);
        events.notify();
        w.wait(NOW);
        events.refuse_renewals(true);
        clock.advance(secs(300));
        w.wait(NOW);
        assert_eq!(events.subscribes().len(), 2);
        assert_eq!(events.shutdowns(), 1, "the old one is let go");
        assert_eq!(w.take_note(), None);
        assert_eq!(w.interval(FAST), FAST, "back to fast until the new subscription speaks");
        events.notify();
        assert!(w.wait(NOW));
        assert_eq!(w.interval(FAST), SAFETY);
    }

    #[test]
    fn a_fresh_subscription_that_stays_silent_falls_back_too() {
        let (mut w, events, clock) = watcher(600);
        events.notify();
        w.wait(NOW);
        events.refuse_renewals(true);
        clock.advance(secs(300));
        w.wait(NOW);
        clock.advance(secs(5));
        w.wait(NOW);
        assert_eq!(w.take_note().as_deref(), Some(NO_LIVE));
        assert_eq!(events.shutdowns(), 2);
    }

    #[test]
    fn a_failed_renewal_and_a_failed_fresh_subscribe_fall_back() {
        let (mut w, events, clock) = watcher(600);
        events.notify();
        w.wait(NOW);
        events.refuse_renewals(true);
        events.refuse_subscribes(1);
        clock.advance(secs(300));
        w.wait(NOW);
        assert_eq!(events.subscribes().len(), 2, "one fresh try, not more");
        assert_eq!(w.take_note().as_deref(), Some(NO_LIVE));
        assert_eq!(w.interval(FAST), FAST);
        clock.advance(secs(3000));
        w.wait(NOW);
        assert_eq!(events.subscribes().len(), 2, "and it doesn't keep trying");
    }

    #[test]
    fn a_dead_listener_falls_back() {
        let (mut w, events, _) = watcher(600);
        events.notify();
        w.wait(NOW);
        events.hang_up();
        assert!(!w.wait(NOW));
        assert_eq!(w.interval(FAST), FAST);
        assert_eq!(w.take_note().as_deref(), Some(NO_LIVE));
    }

    #[test]
    fn finishing_unsubscribes_once_and_dropping_does_too() {
        let (mut w, events, _) = watcher(600);
        w.finish();
        w.finish();
        assert_eq!(events.shutdowns(), 1);
        assert_eq!(w.interval(FAST), FAST);

        let (w, events, _) = watcher(600);
        drop(w);
        assert_eq!(events.shutdowns(), 1, "a panic or a closed window unwinds through drop");
    }

    #[test]
    fn the_window_side_wakes_its_readers_and_unsubscribes_on_drop() {
        let events = FakeEvents::new(secs(600));
        let live = Live::start(Arc::new(events.clone()));
        let (tx, rx) = channel();
        live.wake_on(tx);
        let pace = live.pace();
        assert_eq!(pace.every(FAST), FAST);
        // wait until it has subscribed, then send a notice
        while events.subscribes().is_empty() {
            thread::sleep(Duration::from_millis(5));
        }
        events.notify();
        assert!(rx.recv_timeout(secs(5)).is_ok(), "a notice wakes the reader");
        thread::sleep(Duration::from_millis(300));
        assert_eq!(pace.every(FAST), SAFETY);
        assert_eq!(live.note(), None);
        drop(live);
        assert_eq!(events.shutdowns(), 1);
        assert!(rx.recv_timeout(secs(1)).is_err(), "disconnected: the reader stops too");
    }

    #[test]
    fn the_window_side_passes_on_the_quiet_line() {
        let events = FakeEvents::new(secs(600));
        events.refuse_subscribes(1);
        let live = Live::start(Arc::new(events));
        let started = Instant::now();
        let note = loop {
            if let Some(n) = live.note() {
                break n;
            }
            assert!(started.elapsed() < secs(5), "no line came");
            thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(note, NO_LIVE);
        assert_eq!(live.pace().every(FAST), FAST);
    }
}
