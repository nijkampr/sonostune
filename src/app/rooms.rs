//! Pinning rooms, and the order they are shown in (the list, the window's picker).

use super::coded::{Code, Coded};
use super::ports::{locked_change, Speaker, Store};
use super::connect::several_called;
use crate::domain::player::{find_room, Found};
use crate::domain::battery::Reading;
use crate::domain::{rooms, Player};
use crate::i18n::{list_comma, msg};
use crate::R;

/// The name of the lock that keeps two programs from changing the pinned rooms at the same moment (also taken by a restore).
pub(crate) const PINS: &str = "pins";

/// A room as it is listed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub player: Player,
    pub pinned: bool,
}

/// The rooms in the order to show them: pinned ones first, in the order they were pinned, then A to Z.
/// When the list of pins can't be read the rooms come back A to Z with a sentence saying what to do,
/// so a broken file never keeps anyone from their speakers.
pub fn list(store: &dyn Store, found: Vec<Player>) -> (Vec<Listed>, Option<String>) {
    let (pins, warning) = match store.load_pins() {
        Ok(p) => (p, None),
        Err(e) => (Vec::new(), Some(e.to_string())),
    };
    let rooms = rooms::order(found, &pins).into_iter().map(|p| Listed { pinned: rooms::is_pinned(&pins, &p.room), player: p }).collect();
    (rooms, warning)
}

/// How many rooms are asked for their battery at the same time.
const AT_ONCE: usize = 16;

/// The battery of each listed room, in the order of the list, for `rooms`. A read of every room at the same time, each on a thread of its
/// own (a room that is slow does not hold up the others). Only a Move or a Roam is asked for its status page; every other room costs one
/// read of its description, once, and shows nothing. A room that cannot be asked shows nothing either: a Move that sleeps is normal.
pub fn batteries(listed: &[Listed], open: &(dyn Fn(Player) -> Box<dyn Speaker> + Sync)) -> Vec<Reading> {
    let mut out = Vec::with_capacity(listed.len());
    for chunk in listed.chunks(AT_ONCE) {
        std::thread::scope(|s| {
            let tasks: Vec<_> = chunk.iter().map(|l| s.spawn(move || open(l.player.clone()).battery())).collect();
            out.extend(tasks.into_iter().map(|t| t.join().unwrap_or(Reading::Unreadable)));
        });
    }
    out
}

/// Only the order, for a list that doesn't show which are pinned.
pub fn ordered(store: &dyn Store, found: Vec<Player>) -> Vec<Player> {
    list(store, found).0.into_iter().map(|l| l.player).collect()
}

/// Pin the room called `wanted` (or at that address). It goes after the rooms already pinned.
pub fn pin(store: &dyn Store, found: &[Player], wanted: &str) -> R<String> {
    let w = wanted.trim();
    if w.is_empty() {
        return Err(msg!("rooms-pin-which").into());
    }
    let room = match find_room(found, w) {
        Found::One(room) => room,
        Found::Several(same) => return Err(several_called(w, &same)),
        Found::Nobody => {
            let shown: Vec<String> = ordered(store, found.to_vec()).into_iter().map(|p| p.room).collect();
            return Err(Coded::boxed(Code::NoSuchRoom, msg!("rooms-no-room", wanted = w, rooms = list_comma(&shown))));
        }
    };
    if !rooms::can_pin(&room.room) {
        return Err(msg!("rooms-cant-pin-address", address = room.address.as_str()).into());
    }
    locked_change(store, PINS, || {
        let pins = store.load_pins()?;
        match rooms::with_pin(&pins, &room.room) {
            None => Ok(msg!("rooms-already-pinned", room = room.room.as_str())),
            Some(list) => {
                store.save_pins(&list)?;
                Ok(msg!("rooms-pinned", room = room.room.as_str()))
            }
        }
    })
}

/// Take a room off the pinned list. It works for a room that is switched off too, so only the name is needed.
pub fn unpin(store: &dyn Store, wanted: &str) -> R<String> {
    let w = wanted.trim();
    if w.is_empty() {
        return Err(msg!("rooms-unpin-which").into());
    }
    locked_change(store, PINS, || {
        let pins = store.load_pins()?;
        let Some(list) = rooms::without_pin(&pins, w) else {
            return Err(if pins.is_empty() {
                msg!("rooms-not-pinned-none", wanted = w)
            } else {
                msg!("rooms-not-pinned", wanted = w, pins = list_comma(&pins))
            }
            .into());
        };
        let name = pins.iter().find(|p| rooms::is_pinned(std::slice::from_ref(*p), w)).cloned().unwrap_or_else(|| w.to_string());
        store.save_pins(&list)?;
        Ok(msg!("rooms-unpinned", room = name))
    })
}

/// The window's pin button: pin the room, or unpin it when it was pinned. Says whether it is pinned now.
pub fn toggle(store: &dyn Store, room: &Player) -> R<bool> {
    locked_change(store, PINS, || {
        let pins = store.load_pins()?;
        match rooms::without_pin(&pins, &room.room) {
            Some(list) => store.save_pins(&list).map(|_| false),
            None => {
                if !rooms::can_pin(&room.room) {
                    return Err(msg!("rooms-cant-pin").into());
                }
                store.save_pins(&rooms::with_pin(&pins, &room.room).unwrap_or(pins))?;
                Ok(true)
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::MemStore;
    use std::sync::atomic::Ordering;

    fn p(room: &str, uuid: &str) -> Player {
        Player { address: format!("192.0.2.{}", uuid.len() + room.len()), uuid: uuid.into(), room: room.into() }
    }

    fn house() -> Vec<Player> {
        vec![p("Kitchen", "RINCON_K"), p("Den", "RINCON_D"), p("Bedroom", "RINCON_B")]
    }

    fn names(v: &[Listed]) -> Vec<(&str, bool)> {
        v.iter().map(|l| (l.player.room.as_str(), l.pinned)).collect()
    }

    /// Runs `change` while another program holds the pins lock and makes its own change (saves `theirs`) under it:
    /// a change that does not wait for the lock reads the old list and writes over that change.
    fn changed_while_another_program_works(store: &MemStore, theirs: &[&str], change: impl FnOnce() + Send) {
        let held = match store.lock_raw(PINS).unwrap() {
            crate::app::ports::LockOutcome::Got(lock) => lock,
            _ => panic!("the lock should be free"),
        };
        std::thread::scope(|s| {
            let ours = s.spawn(change);
            std::thread::sleep(std::time::Duration::from_millis(150));
            store.save_pins(&theirs.iter().map(|t| t.to_string()).collect::<Vec<_>>()).unwrap();
            drop(held);
            ours.join().unwrap();
        });
    }

    #[test]
    fn a_pin_changed_by_another_program_between_the_read_and_the_write_is_not_lost() {
        let all = house();
        let (store, den) = (MemStore::default(), p("Den", "RINCON_D"));
        changed_while_another_program_works(&store, &["Kitchen"], || {
            assert!(pin(&store, &all, "Den").unwrap().contains("Den"));
        });
        assert_eq!(store.load_pins().unwrap(), ["Kitchen", "Den"]);
        changed_while_another_program_works(&store, &["Kitchen", "Den", "Bedroom"], || {
            unpin(&store, "Den").unwrap();
        });
        assert_eq!(store.load_pins().unwrap(), ["Kitchen", "Bedroom"]);
        changed_while_another_program_works(&store, &["Kitchen"], || {
            assert!(toggle(&store, &den).unwrap());
        });
        assert_eq!(store.load_pins().unwrap(), ["Kitchen", "Den"]);
    }

    #[test]
    fn a_pin_that_cannot_get_the_lock_changes_nothing_and_says_so() {
        let store = MemStore::default();
        store.fail_locks.store(true, Ordering::SeqCst);
        assert!(pin(&store, &house(), "Den").is_err());
        assert!(unpin(&store, "Den").is_err());
        assert!(toggle(&store, &p("Den", "RINCON_D")).is_err());
        assert!(store.load_pins().unwrap().is_empty());
    }

    #[test]
    fn each_room_is_asked_for_its_battery_and_the_answers_keep_the_order_of_the_list() {
        use crate::app::fakes::FakeSpeaker;
        use crate::domain::battery::{Battery, Power};
        let store = MemStore::default();
        let (all, _) = list(&store, house());
        // Bedroom, Den, Kitchen: a Move on the battery, a bar without one, a Roam that is charging
        let open = |pl: Player| -> Box<dyn Speaker> {
            let sp = FakeSpeaker::with_player(pl.clone());
            Box::new(match pl.uuid.as_str() {
                "RINCON_B" => sp.with_battery_level(40, false),
                "RINCON_K" => sp.with_battery_level(100, true),
                _ => sp,
            })
        };
        assert_eq!(
            batteries(&all, &open),
            [Reading::Level(Battery { percent: 40, power: Power::OnBattery }), Reading::Absent, Reading::Level(Battery { percent: 100, power: Power::Charging })]
        );
        assert!(batteries(&[], &open).is_empty());
    }

    #[test]
    fn more_rooms_than_fit_at_once_are_all_answered() {
        use crate::app::fakes::FakeSpeaker;
        let many: Vec<Listed> = (0..40).map(|i| Listed { player: p(&format!("Room {i}"), &format!("RINCON_{i}")), pinned: false }).collect();
        let open = |pl: Player| -> Box<dyn Speaker> { Box::new(FakeSpeaker::with_player(pl).with_battery_level(7, false)) };
        let got = batteries(&many, &open);
        assert_eq!(got.len(), 40);
        assert!(got.iter().all(|r| r.battery().is_some_and(|b| b.percent == 7)));
    }

    #[test]
    fn rooms_are_a_to_z_until_something_is_pinned_then_pinned_ones_lead_in_order() {
        let store = MemStore::default();
        let (all, warning) = list(&store, house());
        assert_eq!((names(&all), warning), (vec![("Bedroom", false), ("Den", false), ("Kitchen", false)], None));
        pin(&store, &house(), "kitchen").unwrap();
        pin(&store, &house(), "Den").unwrap();
        let (all, _) = list(&store, house());
        assert_eq!(names(&all), [("Kitchen", true), ("Den", true), ("Bedroom", false)]);
        unpin(&store, "KITCHEN").unwrap();
        assert_eq!(names(&list(&store, house()).0), [("Den", true), ("Bedroom", false), ("Kitchen", false)]);
    }

    #[test]
    fn pinning_says_what_happened_and_pinning_twice_changes_nothing() {
        let store = MemStore::default();
        assert_eq!(pin(&store, &house(), "  den ").unwrap(), "Pinned Den. Pinned rooms come first, in the order you pinned them.");
        assert_eq!(pin(&store, &house(), "Den").unwrap(), "Den is already pinned.");
        assert_eq!(store.load_pins().unwrap(), ["Den"]);
        assert!(pin(&store, &house(), "192.0.2.99").unwrap_err().to_string().contains("no room called"), "an address that isn't a room");
        assert_eq!(store.load_pins().unwrap(), ["Den"]);
    }

    #[test]
    fn pinning_a_name_two_rooms_share_asks_for_the_address() {
        let store = MemStore::default();
        let found = vec![p("Kitchen", "RINCON_K1"), p("kitchen", "RINCON_K2"), p("Den", "RINCON_D")];
        let e = pin(&store, &found, "KITCHEN").unwrap_err();
        assert_eq!(crate::app::coded::code_of(&*e), crate::app::coded::Code::DuplicateRoom);
        assert!(e.to_string().contains("--room <address or id>"), "{e}");
        assert!(store.load_pins().unwrap().is_empty());
        assert!(pin(&store, &found, "RINCON_K2").is_ok(), "an id says which");
    }

    #[test]
    fn pinning_matches_a_name_with_accents_in_either_case() {
        let store = MemStore::default();
        let school = vec![p("école", "RINCON_E")];
        assert_eq!(pin(&store, &school, "ÉCOLE").unwrap(), "Pinned école. Pinned rooms come first, in the order you pinned them.");
        assert_eq!(pin(&store, &school, "École").unwrap(), "école is already pinned.");
        assert_eq!(unpin(&store, "ÉCOLE").unwrap(), "Unpinned école. It is back among the rooms in A to Z order.");
    }

    #[test]
    fn pinning_by_address_pins_the_rooms_name() {
        let store = MemStore::default();
        let kitchen = house().remove(0);
        pin(&store, &house(), &kitchen.address).unwrap();
        assert_eq!(store.load_pins().unwrap(), ["Kitchen"]);
    }

    #[test]
    fn an_unknown_room_is_refused_with_the_rooms_in_order_and_nothing_is_saved() {
        let store = MemStore::default();
        pin(&store, &house(), "Kitchen").unwrap();
        let e = pin(&store, &house(), "Garage").unwrap_err().to_string();
        assert_eq!(e, "there's no room called 'Garage' here. Rooms: Kitchen, Bedroom, Den");
        assert_eq!(store.load_pins().unwrap(), ["Kitchen"]);
        assert!(pin(&store, &house(), "  ").unwrap_err().to_string().contains("Say which room to pin"));
    }

    #[test]
    fn a_name_with_hidden_characters_is_not_pinned() {
        let store = MemStore::default();
        let odd = vec![p("Kit\x1b[2Jchen", "RINCON_X")];
        assert!(pin(&store, &odd, "RINCON_X").unwrap_err().to_string().contains("Rename the room"));
        assert!(toggle(&store, &odd[0]).unwrap_err().to_string().contains("Rename the room"));
        assert!(store.load_pins().unwrap().is_empty());
    }

    #[test]
    fn a_room_that_is_switched_off_stays_pinned_and_can_still_be_unpinned() {
        let store = MemStore::default();
        pin(&store, &house(), "Den").unwrap();
        pin(&store, &house(), "Kitchen").unwrap();
        // Den is off: not shown, still remembered, and Kitchen still leads
        let without_den = vec![p("Kitchen", "RINCON_K"), p("Bedroom", "RINCON_B")];
        assert_eq!(names(&list(&store, without_den).0), [("Kitchen", true), ("Bedroom", false)]);
        assert_eq!(store.load_pins().unwrap(), ["Den", "Kitchen"]);
        // it comes back where it was
        assert_eq!(names(&list(&store, house()).0)[0], ("Den", true));
        // unpinning needs no network: the name is enough
        assert_eq!(unpin(&store, "den").unwrap(), "Unpinned Den. It is back among the rooms in A to Z order.");
        assert_eq!(store.load_pins().unwrap(), ["Kitchen"]);
    }

    #[test]
    fn unpinning_a_room_that_is_not_pinned_says_so() {
        let store = MemStore::default();
        let none = unpin(&store, "Den").unwrap_err().to_string();
        assert!(none.contains("'Den' isn't pinned, and no rooms are") && none.contains("sonostune pin"), "{none}");
        pin(&store, &house(), "Kitchen").unwrap();
        assert_eq!(unpin(&store, "Den").unwrap_err().to_string(), "'Den' isn't pinned. Pinned rooms: Kitchen");
        assert!(unpin(&store, " ").unwrap_err().to_string().contains("Say which room to unpin"));
        assert_eq!(store.load_pins().unwrap(), ["Kitchen"]);
    }

    #[test]
    fn the_window_button_pins_and_unpins() {
        let store = MemStore::default();
        let den = p("Den", "RINCON_D");
        assert!(toggle(&store, &den).unwrap());
        assert_eq!(store.load_pins().unwrap(), ["Den"]);
        assert!(!toggle(&store, &den).unwrap());
        assert!(store.load_pins().unwrap().is_empty());
    }

    #[test]
    fn a_broken_pin_file_never_stops_the_rooms_from_showing() {
        let store = MemStore::default();
        pin(&store, &house(), "Kitchen").unwrap();
        store.fail_pin_loads.store(true, Ordering::SeqCst);
        let (all, warning) = list(&store, house());
        assert_eq!(names(&all), [("Bedroom", false), ("Den", false), ("Kitchen", false)], "A to Z, nothing marked");
        assert!(warning.unwrap().contains("pinned.txt"));
        assert_eq!(ordered(&store, house()).len(), 3);
        // changing the pins stops with the message instead of writing over a file that couldn't be read
        assert!(pin(&store, &house(), "Den").is_err() && unpin(&store, "Kitchen").is_err() && toggle(&store, &house()[1]).is_err());
        store.fail_pin_loads.store(false, Ordering::SeqCst);
        assert_eq!(store.load_pins().unwrap(), ["Kitchen"], "what was saved is untouched");
    }

    #[test]
    fn a_pin_that_cannot_be_saved_says_so_and_changes_nothing() {
        let store = MemStore::default();
        store.fail_pin_saves.store(true, Ordering::SeqCst);
        assert!(pin(&store, &house(), "Den").unwrap_err().to_string().contains("can't save"));
        store.fail_pin_saves.store(false, Ordering::SeqCst);
        assert!(store.load_pins().unwrap().is_empty());
    }
}
