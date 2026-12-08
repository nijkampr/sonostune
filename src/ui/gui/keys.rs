//! The phone's volume keys. On Android the activity hands each press to `press`, from its own thread: this only
//! counts it and wakes the window, and never touches the network. The window takes the count on its next turn
//! (`take`) and sends the speaker one change for all of them.
//!
//! While the window has a speaker and nothing else is changing it (a measurement), the keys are ours: `press`
//! says so, and Android then leaves the phone's own volume alone. Otherwise it says no, and the phone's volume
//! moves as it always did.

use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::Mutex;

use eframe::egui;

/// Net presses since the window last looked: up counts one, down minus one.
static PRESSES: AtomicI64 = AtomicI64::new(0);
/// Does the window take the keys right now?
static OURS: AtomicBool = AtomicBool::new(false);
/// To wake the window when a key comes in, so a press doesn't wait for the next read of the speaker.
static WINDOW: Mutex<Option<egui::Context>> = Mutex::new(None);

/// The most presses kept between two looks: a stuck key must not pile up a huge change.
const MOST: i64 = 50;

/// A key was pressed: `direction` is positive for volume up, negative for volume down. True when the window
/// took it (so the phone must not change its own volume), false when it is not ours to take.
pub fn press(direction: i32) -> bool {
    if direction == 0 || !OURS.load(Ordering::SeqCst) {
        return false;
    }
    let _ = PRESSES.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| Some((n + i64::from(direction.signum())).clamp(-MOST, MOST)));
    if let Some(ctx) = WINDOW.lock().ok().and_then(|w| w.clone()) {
        ctx.request_repaint();
    }
    true
}

/// The presses since the last call (up positive), and start counting again.
pub fn take() -> i64 {
    PRESSES.swap(0, Ordering::SeqCst)
}

/// The window says whether the keys are its to take, and which window to wake.
pub fn set_ours(ours: bool, ctx: Option<&egui::Context>) {
    OURS.store(ours, Ordering::SeqCst);
    if !ours {
        PRESSES.store(0, Ordering::SeqCst);
    }
    // the newest window wins: an activity that was recreated has a new context, and the old one is dead
    if let (Some(ctx), Ok(mut w)) = (ctx, WINDOW.lock()) {
        *w = Some(ctx.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The counters are shared by the whole process: these tests take turns.
    static TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn keys_that_are_not_ours_are_left_to_the_phone() {
        let _one_at_a_time = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_ours(false, None);
        assert!(!press(1), "no speaker, so the phone's own volume moves");
        assert_eq!(take(), 0, "and nothing is counted");
    }

    #[test]
    fn a_recreated_window_gets_the_repaints() {
        let _one_at_a_time = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (old, new) = (egui::Context::default(), egui::Context::default());
        let mark = egui::Id::unique("which window");
        old.data_mut(|d| d.insert_temp(mark, 1u8));
        new.data_mut(|d| d.insert_temp(mark, 2u8));
        set_ours(true, Some(&old));
        set_ours(true, Some(&new));
        let kept = WINDOW.lock().unwrap().clone().unwrap();
        assert_eq!(kept.data(|d| d.get_temp::<u8>(mark)), Some(2), "the context of the newest window is the one kept");
        set_ours(false, None);
    }

    #[test]
    fn presses_are_counted_and_taken_once() {
        let _one_at_a_time = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_ours(true, None);
        assert!(press(1) && press(1) && press(-1) && press(1));
        assert_eq!(take(), 2);
        assert_eq!(take(), 0, "taken once");
        assert!(press(-1));
        assert_eq!(take(), -1);
        assert!(!press(0), "a key that is neither up nor down is not taken");
        set_ours(false, None);
    }

    #[test]
    fn a_stuck_key_cannot_pile_up_a_huge_change() {
        let _one_at_a_time = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_ours(true, None);
        for _ in 0..500 {
            press(1);
        }
        assert_eq!(take(), MOST);
        set_ours(false, None);
    }

    #[test]
    fn losing_the_keys_drops_what_was_counted() {
        let _one_at_a_time = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_ours(true, None);
        press(1);
        set_ours(false, None);
        assert_eq!(take(), 0, "a measurement that starts must not be followed by old presses");
    }
}
