//! Live updates: the speaker tells us when something changed, and the window
//! reads it again at once. A notice is only a wake-up; what changed is read
//! with the same calls as always. While notices arrive the regular reading
//! slows to a safety net. If the speaker can't be subscribed to, or says
//! nothing at all, we go back to reading every couple of seconds, and try
//! again every minute.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::ports::{EventService, Events, Subscription};
use super::upnp_off::{self, is_off};

/// How often to read while notices come in: only a safety net.
pub const SAFETY: Duration = Duration::from_secs(10);
/// The speaker sends a first notice at once. Without one by now, it can't reach us.
pub const FIRST_NOTICE: Duration = Duration::from_secs(5);
/// After giving up, try again this often (a firewall question answered late,
/// a speaker that rebooted, another Wi-Fi).
pub const RETRY: Duration = Duration::from_secs(60);
/// How long closing the window waits for the unsubscribe before letting it finish by itself.
const CLOSE_WAIT: Duration = Duration::from_millis(300);
/// What we ask for.
const SERVICES: [EventService; 2] = [EventService::Transport, EventService::Rendering];

/// Said once in the window when live updates don't work. Not a problem: the
/// window works the same, only a little later.
#[cfg(target_os = "macos")]
pub fn no_live() -> String {
    crate::i18n::msg!("live-no-updates-mac")
}
#[cfg(not(target_os = "macos"))]
pub fn no_live() -> String {
    crate::i18n::msg!("live-no-updates")
}

/// Time, as the use case sees it. A test moves it by hand.
pub trait Clock: Send {
    /// The time of day as a length since some fixed moment. It keeps running
    /// while the computer sleeps, so a long sleep shows up as a jump.
    fn now(&self) -> Duration;
}

/// The wall clock.
#[derive(Default)]
pub struct SystemClock;

impl SystemClock {
    pub fn new() -> Self {
        SystemClock
    }
}

impl Clock for SystemClock {
    fn now(&self) -> Duration {
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default()
    }
}

/// Keeps one subscription alive and says when a notice came in.
pub struct Watcher<C: Clock> {
    events: Arc<dyn Events>,
    /// Set when the window closes: no more asking, and no word about it.
    cancel: Arc<AtomicBool>,
    clock: C,
    sub: Option<Box<dyn Subscription>>,
    /// When we subscribed (the first notice is due within `FIRST_NOTICE` of it).
    since: Duration,
    heard: bool,
    /// When the speaker last said yes to this subscription (or renewal).
    renewed: Duration,
    renew_at: Duration,
    /// Without a subscription: when to try again.
    retry_at: Option<Duration>,
    /// The window has been told updates are slow, and whether that was the UPnP switch; the same thing is not said
    /// again until live updates worked (a different cause is).
    told: Option<bool>,
    /// The last subscribe was turned away because the speaker's UPnP switch is off.
    off: bool,
    note: Option<String>,
}

impl<C: Clock> Watcher<C> {
    /// Subscribe. A failure is not an error: the watcher just stays in the
    /// fallback and `take_note` says so.
    pub fn start(events: Arc<dyn Events>, clock: C) -> Self {
        Self::start_with(events, clock, Arc::default())
    }

    /// Like `start`; setting `cancel` stops a subscribe in the middle.
    pub fn start_with(events: Arc<dyn Events>, clock: C, cancel: Arc<AtomicBool>) -> Self {
        let mut w = Watcher {
            events,
            cancel,
            clock,
            sub: None,
            since: Duration::ZERO,
            heard: false,
            renewed: Duration::ZERO,
            renew_at: Duration::ZERO,
            retry_at: None,
            told: None,
            off: false,
            note: None,
        };
        w.subscribe();
        w
    }

    fn subscribe(&mut self) {
        match self.events.subscribe(&SERVICES, &self.cancel) {
            Ok(sub) => {
                let now = self.clock.now();
                self.since = now;
                self.renewed = now;
                self.heard = false;
                self.renew_at = now + sub.timeout() / 2;
                self.retry_at = None;
                self.sub = Some(sub);
            }
            Err(e) => {
                // the same 403 will answer every try: say what it is (once), and keep to the slow retry
                self.off = is_off(&*e);
                self.give_up();
            }
        }
    }

    /// Let go of the old one and subscribe again.
    fn start_over(&mut self) {
        if let Some(mut old) = self.sub.take() {
            old.shutdown();
        }
        self.subscribe();
    }

    fn give_up(&mut self) {
        if let Some(mut sub) = self.sub.take() {
            sub.shutdown();
        }
        self.retry_at = Some(self.clock.now() + RETRY);
        let off = std::mem::take(&mut self.off);
        if !self.cancel.load(Ordering::SeqCst) && self.told.replace(off) != Some(off) {
            self.note = Some(if off { upnp_off::text() } else { no_live() });
        }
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
    /// (renew it, start over, or give up). True when a notice came in.
    /// Without a subscription it waits, and tries again once a minute.
    pub fn wait(&mut self, max: Duration) -> bool {
        let Some(sub) = self.sub.as_mut() else {
            thread::sleep(max);
            if self.retry_at.is_some_and(|t| self.clock.now() >= t) {
                self.subscribe();
            }
            return false;
        };
        let got = match sub.changes().recv_timeout(max) {
            Ok(()) => {
                // a burst of notices is one wake-up
                while sub.changes().try_recv().is_ok() {}
                true
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => false,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                self.give_up();
                return false;
            }
        };
        if got {
            self.heard = true;
            self.told = None;
        }
        self.upkeep();
        got
    }

    fn upkeep(&mut self) {
        let now = self.clock.now();
        let Some(timeout) = self.sub.as_ref().map(|s| s.timeout()) else { return };
        // The speaker has dropped us by now (the computer slept, or the clock
        // moved back): don't renew, subscribe fresh, which also picks our
        // address again in case the network changed.
        if now < self.renewed || now - self.renewed >= timeout {
            self.start_over();
        } else if !self.heard && now.saturating_sub(self.since) >= FIRST_NOTICE && !self.sub.as_ref().is_some_and(|s| s.never_notified()) {
            self.give_up();
        } else if now >= self.renew_at {
            let renewed = self.sub.as_mut().is_some_and(|s| s.renew().is_ok());
            if renewed {
                self.renewed = now;
                self.renew_at = now + timeout / 2;
            } else {
                // it forgot us: start over once, then give up
                self.start_over();
            }
        }
    }

    /// The time on the clock this watcher keeps its own time by.
    pub fn now(&self) -> Duration {
        self.clock.now()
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

/// The watcher on its own thread, for a window. Everything that talks to the
/// speaker happens on that thread, never on the window's.
pub struct Live {
    stop: Arc<AtomicBool>,
    pace: Pace,
    wakers: Arc<Mutex<Vec<Sender<()>>>>,
    notes: Receiver<String>,
    /// The thread says so when it has said goodbye to the speaker.
    done: Receiver<()>,
}

impl Live {
    /// Subscribes in the background, so the window never waits on it.
    pub fn start(events: Arc<dyn Events>) -> Live {
        let stop = Arc::new(AtomicBool::new(false));
        let pace = Pace::default();
        let wakers: Arc<Mutex<Vec<Sender<()>>>> = Arc::default();
        let (note_tx, notes) = channel();
        let (done_tx, done) = channel();
        {
            let (stop, pace, wakers) = (stop.clone(), pace.clone(), wakers.clone());
            thread::spawn(move || {
                let mut w = Watcher::start_with(events, SystemClock::new(), stop.clone());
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
                let _ = done_tx.send(());
            });
        }
        Live { stop, pace, wakers, notes, done }
    }

    /// How the readers learn how fast to go.
    pub fn pace(&self) -> Pace {
        self.pace.clone()
    }

    /// Send `()` to `tx` whenever something changed.
    pub fn wake_on(&self, tx: Sender<()>) {
        if let Ok(mut list) = self.wakers.lock() {
            // a window that went away leaves a sender nobody listens to: drop those now
            list.retain(|old| old.send(()).is_ok());
            list.push(tx);
        }
    }

    /// The line for the window, if live updates didn't work out.
    pub fn note(&self) -> Option<String> {
        self.notes.try_iter().last()
    }
}

impl Drop for Live {
    /// Says goodbye to the speaker on its own thread. Waits a moment for that,
    /// not longer: if the speaker is slow, the thread finishes by itself.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = self.done.recv_timeout(CLOSE_WAIT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeClock, FakeEvents};
    use std::time::Instant;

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
        assert_eq!(w.take_note(), Some(no_live()));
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
        assert_eq!(w.take_note(), Some(no_live()));
        assert_eq!(w.interval(FAST), FAST);
        assert!(!w.wait(NOW));
        assert_eq!(events.renews(), 0);
    }

    #[test]
    fn a_403_on_subscribe_says_what_it_is_once_and_does_not_spin() {
        let events = FakeEvents::new(secs(600));
        events.upnp_off();
        let clock = FakeClock::default();
        let mut watcher = Watcher::start(Arc::new(events.clone()), clock.clone());
        assert_eq!(watcher.take_note(), Some(crate::app::upnp_off::text()), "the real cause, not the firewall line");
        assert_eq!(watcher.take_note(), None, "said once");
        assert_eq!(watcher.interval(FAST), FAST, "back to asking every couple of seconds");
        assert_eq!(events.subscribes().len(), 1);
        // waiting again and again asks nothing new until the minute is up
        for _ in 0..5 {
            assert!(!watcher.wait(NOW));
        }
        assert_eq!(events.subscribes().len(), 1, "no hammering");
        clock.advance(RETRY);
        assert!(!watcher.wait(NOW));
        assert_eq!(events.subscribes().len(), 2, "one more try a minute later");
        assert_eq!(watcher.take_note(), None, "and still no repeat of the line");
    }

    #[test]
    fn a_403_after_another_failure_still_explains_itself() {
        let events = FakeEvents::new(secs(600));
        events.refuse_subscribes(1);
        let clock = FakeClock::default();
        let mut w = Watcher::start(Arc::new(events.clone()), clock.clone());
        assert_eq!(w.take_note(), Some(no_live()));
        events.upnp_off();
        clock.advance(RETRY);
        w.wait(NOW);
        assert_eq!(w.take_note(), Some(crate::app::upnp_off::text()), "a different cause is said");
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
        assert_eq!(w.take_note(), Some(no_live()));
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
        assert_eq!(w.take_note(), Some(no_live()));
        assert_eq!(w.interval(FAST), FAST);
        clock.advance(secs(3000));
        w.wait(NOW);
        assert_eq!(events.subscribes().len(), 3, "it tries again later, see the retry tests");
    }

    /// Gave up right at the start: the speaker refused the first subscribe.
    fn gave_up() -> (Watcher<FakeClock>, FakeEvents, FakeClock) {
        let (events, clock) = (FakeEvents::new(secs(600)), FakeClock::default());
        events.refuse_subscribes(1);
        let mut w = Watcher::start(Arc::new(events.clone()), clock.clone());
        assert_eq!(w.take_note(), Some(no_live()));
        (w, events, clock)
    }

    #[test]
    fn after_giving_up_it_tries_again_every_minute_without_a_word() {
        let (mut w, events, clock) = gave_up();
        events.refuse_subscribes(2);
        clock.advance(secs(59));
        w.wait(NOW);
        assert_eq!(events.subscribes().len(), 1, "not yet");
        clock.advance(secs(1));
        w.wait(NOW);
        assert_eq!(events.subscribes().len(), 2, "a minute after giving up");
        assert_eq!(w.take_note(), None, "quietly");
        assert_eq!(w.interval(FAST), FAST);
        clock.advance(secs(60));
        w.wait(NOW);
        assert_eq!(events.subscribes().len(), 3);
        assert_eq!(w.take_note(), None);
        // the third works (the firewall question was answered)
        clock.advance(secs(60));
        w.wait(NOW);
        assert_eq!(events.subscribes().len(), 4);
        events.notify();
        assert!(w.wait(NOW));
        assert_eq!(w.interval(FAST), SAFETY, "live again, by itself");
    }

    #[test]
    fn a_retry_that_stays_silent_gives_up_again_quietly_and_a_later_fall_is_told_again() {
        let (mut w, events, clock) = gave_up();
        clock.advance(secs(60));
        w.wait(NOW); // retry works
        clock.advance(secs(5));
        w.wait(NOW); // but no first notice
        assert_eq!(w.take_note(), None, "the window was told already");
        assert_eq!(events.shutdowns(), 1);
        clock.advance(secs(60));
        w.wait(NOW);
        events.notify();
        assert!(w.wait(NOW), "heard something: live updates worked");
        events.hang_up();
        w.wait(NOW);
        assert_eq!(w.take_note(), Some(no_live()), "told again after it had worked");
    }

    #[test]
    fn a_jump_past_the_granted_time_subscribes_fresh_at_once() {
        // the computer slept: the speaker dropped us long ago
        let (mut w, events, clock) = watcher(600);
        events.notify();
        w.wait(NOW);
        clock.advance(secs(600));
        w.wait(NOW);
        assert_eq!(events.renews(), 0, "no point renewing what is gone");
        assert_eq!(events.subscribes().len(), 2);
        assert_eq!(events.shutdowns(), 1);
        assert_eq!(w.interval(FAST), FAST, "until the new one speaks");
        assert_eq!(w.take_note(), None);
        events.notify();
        assert!(w.wait(NOW));
        assert_eq!(w.interval(FAST), SAFETY);
    }

    #[test]
    fn the_time_since_the_last_renewal_counts_not_the_time_since_the_start() {
        let (mut w, events, clock) = watcher(600);
        events.notify();
        w.wait(NOW);
        clock.advance(secs(300));
        w.wait(NOW); // renewed at 300
        clock.advance(secs(299));
        w.wait(NOW);
        assert_eq!(events.subscribes().len(), 1, "599 s in, only 299 since the renewal");
        assert_eq!(events.renews(), 1);
    }

    #[test]
    fn a_dead_listener_falls_back() {
        let (mut w, events, _) = watcher(600);
        events.notify();
        w.wait(NOW);
        events.hang_up();
        assert!(!w.wait(NOW));
        assert_eq!(w.interval(FAST), FAST);
        assert_eq!(w.take_note(), Some(no_live()));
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
        // the pace follows a moment after the wake, and a busy computer can take its time
        let started = Instant::now();
        while pace.every(FAST) != SAFETY {
            assert!(started.elapsed() < secs(5), "the pace never slowed down");
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(live.note(), None);
        let dropped = Instant::now();
        drop(live);
        assert!(dropped.elapsed() < Duration::from_millis(1000));
        // closing waits only a short time for the goodbye, which then finishes by itself
        let started = Instant::now();
        while events.shutdowns() == 0 {
            assert!(started.elapsed() < secs(5), "never said goodbye");
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(events.shutdowns(), 1);
        assert_eq!(rx.recv_timeout(secs(5)), Err(std::sync::mpsc::RecvTimeoutError::Disconnected), "the reader stops too");
    }

    #[test]
    fn closing_the_window_does_not_wait_for_a_slow_goodbye() {
        let events = FakeEvents::new(secs(600));
        let live = Live::start(Arc::new(events.clone()));
        while events.subscribes().is_empty() {
            thread::sleep(Duration::from_millis(5));
        }
        events.slow_goodbye(secs(2));
        let dropped = Instant::now();
        drop(live);
        assert!(dropped.elapsed() < Duration::from_millis(900), "{:?}", dropped.elapsed());
        // the thread still says goodbye by itself
        let started = Instant::now();
        while events.shutdowns() == 0 {
            assert!(started.elapsed() < secs(5), "never said goodbye");
            thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn a_subscribe_cut_short_by_closing_is_not_news() {
        let events = FakeEvents::new(secs(600));
        let cancel = Arc::new(AtomicBool::new(true));
        let mut w = Watcher::start_with(Arc::new(events.clone()), FakeClock::default(), cancel);
        assert_eq!(w.take_note(), None, "nobody is there to tell");
        assert!(events.subscribes().is_empty());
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
        assert_eq!(note, no_live());
        assert_eq!(live.pace().every(FAST), FAST);
    }
}
