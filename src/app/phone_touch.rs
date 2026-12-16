//! The phone's own touch feedback (a short tick of vibration), behind the `Touch` port. Java holds what Android owns: the view that
//! gives the tick. The phone's own setting for touch feedback decides whether it is felt, so nothing here asks for the vibrator.
//! On a computer nothing is installed and `tick` does nothing.

use std::sync::{Arc, OnceLock};

/// What the phone does for a tick.
pub trait Touch: Send + Sync {
    /// One short tick. Never blocks, and never fails the caller.
    fn tick(&self);
}

static PHONE: OnceLock<Arc<dyn Touch>> = OnceLock::new();

/// The Android build calls this once, as the window starts. Later calls change nothing.
pub fn install(phone: Arc<dyn Touch>) {
    let _ = PHONE.set(phone);
}

/// One tick on the phone; nothing on a computer.
pub fn tick() {
    if let Some(phone) = PHONE.get() {
        phone.tick();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_tick_without_a_phone_does_nothing() {
        super::tick();
    }
}
