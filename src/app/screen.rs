//! Is the window on the screen? The Android stop callback says no and the start callback says yes. Readers that poll on a
//! timer pause while it is off (see `ui::gui::shown`). It lives here, not in the window's code, so the phone's bridge can
//! reach it in a build without the window.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

static ON_SCREEN: AtomicBool = AtomicBool::new(true);

/// How many times the window came back after being off the screen. No frame is drawn while it is off, so a frame can't
/// see the gap itself: it compares this count with the one it saw last.
static RETURNS: AtomicUsize = AtomicUsize::new(0);

/// The window went off the screen (false) or came back (true). Called from the activity's thread.
pub fn set_on_screen(on: bool) {
    if on {
        if !ON_SCREEN.swap(true, Ordering::SeqCst) {
            RETURNS.fetch_add(1, Ordering::SeqCst);
        }
    } else {
        ON_SCREEN.store(false, Ordering::SeqCst);
    }
}

pub fn on_screen() -> bool {
    ON_SCREEN.load(Ordering::SeqCst)
}

/// The count of returns, for a frame to compare.
pub fn returns() -> usize {
    RETURNS.load(Ordering::SeqCst)
}
