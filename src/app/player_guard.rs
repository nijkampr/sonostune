//! The buttons that work without the window (the media notification, the phone's volume keys) act on a speaker named by
//! its address. An address can move to another speaker (the router hands it out again), and a press must never land on one
//! the person did not pick. The window says which speaker (its unit id) belongs to the address, and the phone keeps that with
//! the saved speaker, so a process that was ended and started again is told again. An address nobody named is not trusted:
//! nothing acts on it until the window has picked the speaker once. Any other unit at a named address is refused too,
//! with the way out: open sonostune and pick again.

use std::collections::HashMap;
use std::sync::Mutex;

use super::coded::{Code, Coded};
use crate::i18n::msg;
use crate::R;

/// Which unit belongs to which address.
pub struct Pins {
    units: Mutex<HashMap<String, String>>,
}

impl Pins {
    pub fn new() -> Pins {
        Pins { units: Mutex::new(HashMap::new()) }
    }

    /// The window picked this speaker: from now on this address means this unit. An empty unit changes nothing.
    pub fn expect(&self, address: &str, unit: &str) {
        let (address, unit) = (address.trim(), unit.trim());
        if address.is_empty() || unit.is_empty() {
            return;
        }
        self.units.lock().unwrap_or_else(|e| e.into_inner()).insert(address.to_string(), unit.to_string());
    }

    /// The speaker at `address` says it is `unit`. Fine when that is the unit the window named for this address; refused,
    /// with what to do, when another speaker answers now, or when nobody has named one yet.
    pub fn check(&self, address: &str, unit: &str) -> R<()> {
        let units = self.units.lock().unwrap_or_else(|e| e.into_inner());
        match units.get(address.trim()) {
            Some(known) if known == unit => Ok(()),
            Some(_) => Err(Coded::boxed(Code::NoSpeaker, msg!("player-unit-changed"))),
            None => Err(Coded::boxed(Code::NoSpeaker, msg!("player-unit-unknown"))),
        }
    }
}

impl Default for Pins {
    fn default() -> Pins {
        Pins::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_unit_the_window_named_is_the_one_that_counts() {
        let pins = Pins::new();
        pins.expect("192.168.1.20", "RINCON_A");
        assert!(pins.check("192.168.1.20", "RINCON_A").is_ok());
        let e = pins.check("192.168.1.20", "RINCON_B").unwrap_err().to_string();
        assert!(e.contains("Another speaker answers"), "{e}");
        assert!(e.contains("Open sonostune"), "the way out is said too: {e}");
        assert!(pins.check("192.168.1.20", "RINCON_A").is_ok(), "a refusal changes nothing");
    }

    #[test]
    fn an_address_nobody_named_is_not_trusted() {
        let pins = Pins::new();
        let e = pins.check("192.168.1.21", "RINCON_A").unwrap_err().to_string();
        assert!(e.contains("Open sonostune"), "the way out is said: {e}");
        pins.expect("192.168.1.21", "RINCON_A");
        assert!(pins.check("192.168.1.21", "RINCON_A").is_ok());
        assert!(pins.check("192.168.1.22", "RINCON_A").is_err(), "another address was never named");
    }

    #[test]
    fn naming_a_unit_again_replaces_it_and_an_empty_name_changes_nothing() {
        let pins = Pins::new();
        pins.expect("192.168.1.20", "RINCON_A");
        pins.expect("192.168.1.20", "RINCON_B");
        assert!(pins.check("192.168.1.20", "RINCON_B").is_ok());
        pins.expect("192.168.1.20", "  ");
        pins.expect("", "RINCON_C");
        assert!(pins.check("192.168.1.20", "RINCON_B").is_ok());
        assert!(pins.check("192.168.1.20", "RINCON_C").is_err());
    }

    #[test]
    fn an_address_with_spaces_is_the_same_address() {
        let pins = Pins::new();
        pins.expect(" 192.168.1.20 ", "RINCON_A");
        assert!(pins.check("192.168.1.20", "RINCON_A").is_ok());
        assert!(pins.check("192.168.1.20 ", "RINCON_B").is_err());
    }
}
