//! Shuffle and repeat in the player: what the window shows of them, and how a late answer never undoes a tap.
//!
//! A tap shows its result at once and goes to the speaker on the strip's act thread. The reader keeps reading meanwhile, and a read that
//! started before the write finished may still hold the old value. So every read carries the number of writes that were done when it
//! began, and is taken only when no write has finished since and none is out (the same idea as the volume's `busy_for`).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::app::playmode::Look;
use crate::domain::history::Heard;
use crate::domain::playmode::{Change, Modes};

/// How long a tap may wait for its answer before reads are believed again: when the thread that sends the taps ended, or an answer never
/// came, the buttons would stay as they are for good.
const ANSWER_WAIT: Duration = Duration::from_secs(5);

/// Shuffle and repeat are read less often than what plays: they change when somebody taps (or in another app), not every few seconds, and each
/// read is two more calls to the speaker. A read is due every few cycles, and at once after a tap was done or what plays changed.
#[derive(Default)]
pub struct Cadence {
    cycles: u32,
    stamp: u64,
    heard: Option<Heard>,
}

/// One read in this many cycles when nothing happened.
const EVERY_CYCLES: u32 = 3;

impl Cadence {
    /// Is a read of the modes due this cycle? `stamp` is the number of finished taps, `heard` what plays.
    pub fn due(&mut self, stamp: u64, heard: &Heard) -> bool {
        let first = self.heard.is_none();
        let changed = self.heard.as_ref() != Some(heard) || self.stamp != stamp;
        self.heard = Some(heard.clone());
        self.stamp = stamp;
        self.cycles += 1;
        let read = first || changed || self.cycles >= EVERY_CYCLES;
        if read {
            self.cycles = 0;
        }
        read
    }
}

pub struct View {
    shown: Option<Modes>,
    /// How many changes were sent.
    asked: u64,
    /// How many of them are done (the act thread counts, after each one, whether it worked or not).
    done: Arc<AtomicU64>,
    /// When the last tap was made.
    tapped: Option<Instant>,
}

impl View {
    pub fn new(done: Arc<AtomicU64>) -> View {
        View { shown: None, asked: 0, done, tapped: None }
    }

    /// What to show; None while the room has none (radio, TV, line-in, no queue) or nothing was read yet.
    pub fn modes(&self) -> Option<&Modes> {
        self.shown.as_ref()
    }

    /// A tap. The result shows at once; the change to send is given back. None: nothing is shown, or the speaker's play mode is
    /// one sonostune leaves alone (the buttons are off then), so nothing is sent.
    pub fn tap(&mut self, change: Change) -> Option<Change> {
        self.tap_at(change, Instant::now())
    }

    fn tap_at(&mut self, change: Change, now: Instant) -> Option<Change> {
        let next = self.shown.as_ref()?.after(change)?;
        self.shown = Some(next);
        self.asked += 1;
        self.tapped = Some(now);
        Some(change)
    }

    /// A reading. `stamp` is the number of finished changes when the reader began.
    pub fn read(&mut self, stamp: u64, look: Look) {
        self.read_at(stamp, look, Instant::now());
    }

    fn read_at(&mut self, stamp: u64, look: Look, now: Instant) {
        let done = self.done.load(Ordering::SeqCst);
        // an answer that has not come after a few seconds is not coming: go on from what has been done, and believe the next read that follows
        if self.asked != done && self.tapped.is_some_and(|t| now.saturating_duration_since(t) >= ANSWER_WAIT) {
            self.asked = done;
        }
        if stamp != done || self.asked != stamp {
            return;
        }
        self.shown = match look {
            Look::Modes(m) => Some(m),
            Look::Not(_) => None,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::playmode::{Mode, Repeat};

    fn modes(word: &str, crossfade: bool) -> Modes {
        Modes { mode: Mode::from_speaker(word), crossfade }
    }

    fn view() -> (View, Arc<AtomicU64>) {
        let done = Arc::new(AtomicU64::new(0));
        let mut v = View::new(done.clone());
        v.read(0, Look::Modes(modes("NORMAL", false)));
        (v, done)
    }

    #[test]
    fn nothing_is_shown_until_a_read_and_a_room_without_a_queue_shows_nothing() {
        let done = Arc::new(AtomicU64::new(0));
        let mut v = View::new(done);
        assert!(v.modes().is_none());
        assert_eq!(v.tap(Change::Shuffle(true)), None, "nothing to tap");
        v.read(0, Look::Modes(modes("NORMAL", false)));
        assert!(v.modes().is_some());
        v.read(0, Look::Not("radio".into()));
        assert!(v.modes().is_none());
    }

    #[test]
    fn a_tap_shows_its_result_at_once_and_a_late_old_read_cannot_flip_it_back() {
        let (mut v, done) = view();
        assert_eq!(v.tap(Change::Shuffle(true)), Some(Change::Shuffle(true)));
        assert_eq!(v.modes().unwrap().mode.shuffle(), Some(true));
        // a read that began before the change was sent, and one that began before it finished: both are old
        v.read(0, Look::Modes(modes("NORMAL", false)));
        assert_eq!(v.modes().unwrap().mode.shuffle(), Some(true), "the change is still out");
        done.fetch_add(1, Ordering::SeqCst);
        v.read(0, Look::Modes(modes("NORMAL", false)));
        assert_eq!(v.modes().unwrap().mode.shuffle(), Some(true), "the read began before the change was done");
        // a read that began after it was done is the truth
        v.read(1, Look::Modes(modes("SHUFFLE_NOREPEAT", false)));
        assert_eq!(v.modes().unwrap().mode.shuffle(), Some(true));
    }

    #[test]
    fn two_quick_taps_go_on_from_the_first_and_nothing_flips_in_between() {
        let (mut v, done) = view();
        v.tap(Change::Repeat(Repeat::All));
        let next = v.modes().unwrap().mode.repeat().unwrap().next();
        assert_eq!(next, Repeat::One);
        v.tap(Change::Repeat(next));
        done.fetch_add(1, Ordering::SeqCst);
        // the first is done and the second is not: this read is dropped
        v.read(1, Look::Modes(modes("REPEAT_ALL", false)));
        assert_eq!(v.modes().unwrap().mode.repeat(), Some(Repeat::One));
        done.fetch_add(1, Ordering::SeqCst);
        v.read(2, Look::Modes(modes("REPEAT_ONE", false)));
        assert_eq!(v.modes().unwrap().mode.repeat(), Some(Repeat::One));
    }

    #[test]
    fn a_change_that_failed_is_corrected_by_the_next_read_after_it() {
        let (mut v, done) = view();
        v.tap(Change::Shuffle(true));
        done.fetch_add(1, Ordering::SeqCst);
        v.read(1, Look::Modes(modes("NORMAL", false)));
        assert_eq!(v.modes().unwrap().mode.shuffle(), Some(false), "the speaker did not take it, so the button goes back");
    }

    #[test]
    fn a_tap_that_is_never_answered_does_not_freeze_the_buttons() {
        let (mut v, done) = view();
        let t0 = Instant::now();
        v.tap_at(Change::Shuffle(true), t0);
        // the thread that sends the taps is gone: nothing ever finishes
        v.read_at(0, Look::Modes(modes("NORMAL", false)), t0 + Duration::from_secs(1));
        assert_eq!(v.modes().unwrap().mode.shuffle(), Some(true), "still waiting for the answer");
        let late = t0 + ANSWER_WAIT + Duration::from_secs(1);
        v.read_at(0, Look::Modes(modes("NORMAL", false)), late);
        assert_eq!(v.modes().unwrap().mode.shuffle(), Some(false), "after the wait the speaker's word is shown again");
        // and a tap after that works as usual
        assert!(v.tap_at(Change::Shuffle(true), late).is_some());
        assert_eq!(v.modes().unwrap().mode.shuffle(), Some(true));
        // a slow answer that comes in the end is counted: no reading is taken from before it
        done.fetch_add(1, Ordering::SeqCst);
        v.read_at(0, Look::Modes(modes("NORMAL", false)), late + Duration::from_secs(1));
        assert_eq!(v.modes().unwrap().mode.shuffle(), Some(true));
    }

    #[test]
    fn the_modes_are_read_every_third_cycle_and_at_once_after_a_tap_or_a_new_track() {
        let song = |t: &str| Heard { title: t.into(), ..Heard::default() };
        let mut c = Cadence::default();
        assert!(c.due(0, &song("a")), "the first cycle reads");
        assert!(!c.due(0, &song("a")));
        assert!(!c.due(0, &song("a")));
        assert!(c.due(0, &song("a")), "the third one after it reads again");
        assert!(!c.due(0, &song("a")));
        assert!(c.due(0, &song("b")), "a new track reads at once");
        assert!(!c.due(0, &song("b")));
        assert!(c.due(1, &song("b")), "so does a tap that is done");
        assert!(!c.due(1, &song("b")));
        assert!(!c.due(1, &song("b")));
        assert!(c.due(1, &song("b")));
    }

    #[test]
    fn a_play_mode_we_do_not_know_takes_no_tap() {
        let done = Arc::new(AtomicU64::new(0));
        let mut v = View::new(done);
        v.read(0, Look::Modes(modes("TOMORROW", true)));
        assert_eq!(v.tap(Change::Shuffle(true)), None);
        assert_eq!(v.tap(Change::Repeat(Repeat::All)), None);
        assert_eq!(v.modes().unwrap().mode, Mode::Other("TOMORROW".into()));
    }
}
