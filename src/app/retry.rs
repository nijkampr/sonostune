//! Trying a step again, for the restore steps that must not give up on one dropped packet.

use std::thread::sleep;
use std::time::Duration;

use crate::R;

/// Try a restore step up to three times: one dropped packet shouldn't leave
/// someone's speaker at measurement volume.
pub fn retry<T>(mut f: impl FnMut() -> R<T>) -> R<T> {
    let mut last = f();
    for wait in [300, 1000] {
        if last.is_ok() {
            break;
        }
        sleep(Duration::from_millis(wait));
        last = f();
    }
    last
}
