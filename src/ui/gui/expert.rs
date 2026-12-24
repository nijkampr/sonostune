//! The switch "Expert settings" under More (#269): what it hides, in one list.
//!
//! The switch only hides ways in. It sends nothing to a speaker and stops nothing: what runs (a measurement, a blind test, shared songs, a rule
//! with a status light or a button lock) stays in view and can be stopped or removed with the switch off. The command line never asks. What
//! comes from outside (a dropped file, a shared link, a profile link, a tap on an NFC tag) works in both states.
//!
//! To move a part in or out of the switch, change [BEHIND_THE_SWITCH]. Every place that draws such a part asks [shown] first.

use super::phone::Screen;

/// A part of the window that may be behind the switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extra {
    /// Measure the room, with the seats and the blind test.
    Measure,
    /// Play a file, a folder or a link from this computer (and the two folder buttons).
    PlayFromComputer,
    /// The music server on the network, to browse and play.
    MusicServer,
    /// Share a profile as text and as a code.
    ShareProfile,
    /// Write a profile to an NFC tag.
    NfcTag,
    /// The status light in the form for a new rule.
    RuleLight,
    /// The button lock in the form for a new rule.
    RuleLock,
    /// Say something. Not behind the switch: it is used every day.
    Say,
}

/// What the switch hides while it is off. One line each.
pub const BEHIND_THE_SWITCH: &[Extra] = &[Extra::Measure, Extra::PlayFromComputer, Extra::MusicServer, Extra::ShareProfile, Extra::NfcTag, Extra::RuleLight, Extra::RuleLock];

/// Is `part` in the window, with the switch `on` or off?
pub fn shown(part: Extra, on: bool) -> bool {
    on || !BEHIND_THE_SWITCH.contains(&part)
}

/// The part a page under More belongs to, for the pages that are one.
pub fn extra_of(screen: Screen) -> Option<Extra> {
    match screen {
        Screen::Measure | Screen::Seats | Screen::Blind => Some(Extra::Measure),
        Screen::Say => Some(Extra::Say),
        _ => None,
    }
}

/// The line under the switch: the parts it brings up on this device, each a message of its own, joined as a list ("a, b, and c").
pub fn help(items: &[String]) -> String {
    use crate::i18n::{list_and, list_comma, msg};
    if items.is_empty() {
        return String::new();
    }
    let parts = match items {
        [.., _, _, _] => {
            let (last, rest) = items.split_last().expect("three or more");
            msg!("window-expert-list-last", rest = list_comma(rest), last = last.as_str())
        }
        _ => list_and(items),
    };
    msg!("window-expert-help", parts = parts)
}

/// The switch as the window last drew it, for the parts that are drawn deep in the window and have no session to ask (the empty queue's hint).
pub fn set_in(ctx: &eframe::egui::Context, on: bool) {
    ctx.data_mut(|d| d.insert_temp(eframe::egui::Id::NULL.with("expert-switch"), on));
}

/// Is the switch on, as the window last drew it? Off when it was never drawn.
pub fn on_in(ctx: &eframe::egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(eframe::egui::Id::NULL.with("expert-switch"))).unwrap_or(false)
}

/// The key the messages that change with the switch choose by: `is-on` or `is-off`.
pub fn key(on: bool) -> &'static str {
    if on {
        "is-on"
    } else {
        "is-off"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_the_switch_off_only_what_is_in_the_list_is_hidden_and_with_it_on_everything_is_there() {
        for part in [Extra::Measure, Extra::PlayFromComputer, Extra::MusicServer, Extra::ShareProfile, Extra::NfcTag, Extra::RuleLight, Extra::RuleLock, Extra::Say] {
            assert!(shown(part, true), "{part:?} is there with the switch on");
            assert_eq!(shown(part, false), !BEHIND_THE_SWITCH.contains(&part), "{part:?}");
        }
        // Say something is used every day and stays; the room's measuring is behind it
        assert!(shown(Extra::Say, false));
        assert!(!shown(Extra::Measure, false));
    }

    #[test]
    fn the_pages_of_measuring_are_one_part_and_say_something_is_not_behind_the_switch() {
        for screen in [Screen::Measure, Screen::Seats, Screen::Blind] {
            assert_eq!(extra_of(screen), Some(Extra::Measure));
        }
        assert!(extra_of(Screen::Say).is_some_and(|p| shown(p, false)));
        for screen in [Screen::Rooms, Screen::Alarms, Screen::Automatic, Screen::Language, Screen::Backup, Screen::Check, Screen::More] {
            assert_eq!(extra_of(screen), None);
        }
    }
}
