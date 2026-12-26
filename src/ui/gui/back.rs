//! The phone's Back. On Android the activity hands each press to `press`, from its own thread: when the window has a page to go
//! back to (any page but Playing, see `phone::can_go_back`) or a question or menu open, it takes the press and acts on it on its next turn
//! (`take`): it closes the question, or goes one page back. On Playing with nothing open, and while a measurement has the window,
//! `press` says no and the activity puts the app in the background, as Home does (it keeps running; see `MainActivity`).
//!
//! This file also keeps the window to wake from other threads: Back, and the phone's insets (`shell::set_insets`) have no input
//! of their own that would make the window draw.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use eframe::egui;

/// Is there something for Back to do right now (a page to go back to, a question to close)?
static CAN_GO_BACK: AtomicBool = AtomicBool::new(false);
/// Back was pressed with something for it to do, and the window has not looked yet.
static ASKED: AtomicBool = AtomicBool::new(false);
/// To wake the window when Back comes in, so it does not wait for the next read of the speaker.
static WINDOW: Mutex<Option<egui::Context>> = Mutex::new(None);

/// Back was pressed. True when the window took it, false when there is nothing to go back to or close.
pub fn press() -> bool {
    if !CAN_GO_BACK.load(Ordering::SeqCst) {
        return false;
    }
    ASKED.store(true, Ordering::SeqCst);
    if let Some(ctx) = WINDOW.lock().ok().and_then(|w| w.clone()) {
        ctx.request_repaint();
    }
    true
}

/// The window to wake from now on, from its first frame: on every screen, also before a room is chosen (where nothing else says which
/// window it is). The newest window wins: an activity that was recreated has a new context, and the old one is dead.
pub fn register(ctx: &egui::Context) {
    if let Ok(mut w) = WINDOW.lock() {
        *w = Some(ctx.clone());
    }
}

/// Wake the window, so it draws again (the insets changed, and no input came to do it).
pub fn wake() {
    if let Some(ctx) = WINDOW.lock().ok().and_then(|w| w.clone()) {
        ctx.request_repaint();
    }
}

/// Did Back come in since the last call? Asking starts the wait again.
pub fn take() -> bool {
    ASKED.swap(false, Ordering::SeqCst)
}

/// The window says whether Back has something to do, and which window to wake.
pub fn set_can_go_back(can_go_back: bool, ctx: Option<&egui::Context>) {
    CAN_GO_BACK.store(can_go_back, Ordering::SeqCst);
    if !can_go_back {
        ASKED.store(false, Ordering::SeqCst);
    }
    // the newest window wins: an activity that was recreated has a new context, and the old one is dead
    if let (Some(ctx), Ok(mut w)) = (ctx, WINDOW.lock()) {
        *w = Some(ctx.clone());
    }
}

/// The flags are shared by the whole process: the tests that use them take turns.
#[cfg(test)]
pub(super) static TEST_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_on_the_room_screen_is_left_to_the_phone() {
        let _one_at_a_time = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_can_go_back(false, None);
        assert!(!press(), "nothing to go back to, so the app leaves as it always did");
        assert!(!take(), "and the window is told nothing");
    }

    #[test]
    fn back_on_a_screen_with_a_back_button_is_taken_once() {
        let _one_at_a_time = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_can_go_back(true, None);
        assert!(press(), "the window takes it");
        assert!(take(), "and is told");
        assert!(!take(), "once");
        set_can_go_back(false, None);
    }

    #[test]
    fn a_back_that_came_before_the_screen_changed_is_dropped() {
        let _one_at_a_time = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_can_go_back(true, None);
        assert!(press());
        set_can_go_back(false, None);
        assert!(!take(), "the screen is gone, so a late Back must not act on the next one");
    }

    #[test]
    fn a_registered_window_is_woken_and_the_newest_one_wins() {
        let _one_at_a_time = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let woken = |ctx: &egui::Context| {
            let n = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let seen = n.clone();
            ctx.set_repaint_observer(move |_| {
                seen.fetch_add(1, Ordering::SeqCst);
            });
            n
        };
        let (old, new) = (egui::Context::default(), egui::Context::default());
        let (old_wakes, new_wakes) = (woken(&old), woken(&new));
        register(&old);
        wake();
        assert_eq!((old_wakes.load(Ordering::SeqCst), new_wakes.load(Ordering::SeqCst)), (1, 0));
        register(&new);
        wake();
        assert_eq!((old_wakes.load(Ordering::SeqCst), new_wakes.load(Ordering::SeqCst)), (1, 1), "the window that was recreated gets them");
    }

    #[test]
    fn a_recreated_window_gets_the_repaints() {
        let _one_at_a_time = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (old, new) = (egui::Context::default(), egui::Context::default());
        let mark = egui::Id::unique("which window");
        old.data_mut(|d| d.insert_temp(mark, 1u8));
        new.data_mut(|d| d.insert_temp(mark, 2u8));
        set_can_go_back(true, Some(&old));
        set_can_go_back(true, Some(&new));
        let kept = WINDOW.lock().unwrap().clone().unwrap();
        assert_eq!(kept.data(|d| d.get_temp::<u8>(mark)), Some(2), "the context of the newest window is the one kept");
        set_can_go_back(false, None);
    }
}
