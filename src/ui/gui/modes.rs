//! Shuffle and repeat in the player: what the window shows of them, and how a late answer never undoes a tap.
//!
//! A tap shows its result at once and goes to the speaker on the strip's act thread. The reader keeps reading meanwhile, and a read that
//! started before the write finished may still hold the old value. So every read carries the number of writes that were done when it
//! began, and is taken only when no write has finished since and none is out (the same idea as the volume's `busy_for`).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use crate::app::playmode::Look;
use crate::domain::playmode::{Change, Modes};

pub struct View {
    shown: Option<Modes>,
    /// How many changes were sent.
    asked: u64,
    /// How many of them are done (the act thread counts, after each one, whether it worked or not).
    done: Arc<AtomicU64>,
}

impl View {
    pub fn new(done: Arc<AtomicU64>) -> View {
        View { shown: None, asked: 0, done }
    }

    /// What to show; None while the room has none (radio, TV, line-in, no queue) or nothing was read yet.
    pub fn modes(&self) -> Option<&Modes> {
        self.shown.as_ref()
    }

    /// A tap. The result shows at once; the change to send is given back. None: nothing is shown, or the speaker's play mode is
    /// one sonostune leaves alone (the buttons are off then), so nothing is sent.
    pub fn tap(&mut self, change: Change) -> Option<Change> {
        let next = self.shown.as_ref()?.after(change)?;
        self.shown = Some(next);
        self.asked += 1;
        Some(change)
    }

    /// A reading. `stamp` is the number of finished changes when the reader began.
    pub fn read(&mut self, stamp: u64, look: Look) {
        if stamp != self.done.load(Ordering::SeqCst) || self.asked != stamp {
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
    fn a_play_mode_we_do_not_know_takes_no_tap() {
        let done = Arc::new(AtomicU64::new(0));
        let mut v = View::new(done);
        v.read(0, Look::Modes(modes("TOMORROW", true)));
        assert_eq!(v.tap(Change::Shuffle(true)), None);
        assert_eq!(v.tap(Change::Repeat(Repeat::All)), None);
        assert_eq!(v.modes().unwrap().mode, Mode::Other("TOMORROW".into()));
    }
}
