//! A switch that makes every outgoing connection of the program refuse at once: `SONOSTUNE_NO_NETWORK=1`. The tests
//! that run the real program set it, so a test can never find or talk to a real speaker on the network it runs on.
//! Every place that opens a connection to another device (the speaker's SOAP calls, the notice subscriptions, the
//! search for speakers, web links and album art) asks `check` first.

use std::ffi::OsStr;

use crate::i18n::msg;
use crate::R;

/// The name of the switch.
pub const VAR: &str = "SONOSTUNE_NO_NETWORK";

/// Is the switch on for this value? Anything but nothing, an empty text or "0".
pub fn is_on(value: Option<&OsStr>) -> bool {
    value.is_some_and(|v| !v.is_empty() && v != "0")
}

/// Fails at once, with what to do, when the switch is on.
pub fn check() -> R<()> {
    if is_on(std::env::var_os(VAR).as_deref()) {
        return Err(msg!("net-guard", var = VAR).into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_real_value_switches_the_network_off() {
        assert!(!is_on(None));
        assert!(!is_on(Some(OsStr::new(""))));
        assert!(!is_on(Some(OsStr::new("0"))));
        assert!(is_on(Some(OsStr::new("1"))));
        assert!(is_on(Some(OsStr::new("yes"))));
    }
}
