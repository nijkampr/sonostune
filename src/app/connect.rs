//! Finding the speaker to control.

use super::ports::{Network, Store};
use super::rooms;
use crate::domain::player::{choose, looks_like_address, Choice};
use crate::domain::Player;
use crate::R;

/// What to tell someone when nothing answers.
pub const NOT_FOUND: &str = "We could not find a Sonos speaker on this network.
  * Is the speaker plugged in and on?
  * Is this computer on the same Wi-Fi as the speaker? A guest network or a VPN
    keeps them apart.
  * On a Mac, allow sonostune to look around your network: System Settings >
    Privacy & Security > Local Network (or allow the terminal app you started
    it from).
  * Or type the speaker's address, for example 192.168.1.20. The Sonos app shows
    it under Settings > System > About My System.";

#[derive(Debug, PartialEq, Eq)]
pub enum Connected {
    Ready(Player),
    /// Several rooms and nothing to choose by: show them.
    Pick(Vec<Player>),
}

/// Find the speaker to control. `wanted` is a room name or an address, from
/// the command line or the window; without it, last time's speaker, else the
/// only one on the network.
pub fn connect(net: &dyn Network, store: &dyn Store, wanted: Option<&str>) -> R<Connected> {
    let wanted = wanted.map(str::trim).filter(|w| !w.is_empty());
    if let Some(w) = wanted.filter(|w| looks_like_address(w)) {
        let p = net.resolve(w).map_err(|e| format!("no Sonos speaker answered at {w} ({e})"))?;
        store.remember(&p);
        return Ok(Connected::Ready(p));
    }
    let last = store.remembered();
    if wanted.is_none() {
        // the quick way: last time's speaker, still at the same address
        if let Some(l) = &last {
            if let Ok(p) = net.resolve(&l.address) {
                if p.uuid == l.uuid {
                    if p != *l {
                        store.remember(&p); // renamed room
                    }
                    return Ok(Connected::Ready(p));
                }
            }
        }
    }
    let found = net.find()?;
    match choose(found, wanted, last.as_ref().map(|p| p.uuid.as_str())) {
        Choice::Use(p) => {
            store.remember(&p);
            Ok(Connected::Ready(p))
        }
        Choice::Ask(list) => Ok(Connected::Pick(rooms::ordered(store, list))),
        Choice::NoneFound => Err(NOT_FOUND.into()),
        Choice::NoMatch(_, list) if list.is_empty() => Err(NOT_FOUND.into()),
        Choice::NoMatch(w, list) => {
            let names: Vec<String> = rooms::ordered(store, list).into_iter().map(|p| p.room).collect();
            Err(format!("there's no room called '{w}' here. Rooms: {}", names.join(", ")).into())
        }
    }
}

/// Someone picked a room from the list: use it from now on.
pub fn pick(store: &dyn Store, p: Player) -> Player {
    store.remember(&p);
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeNet, MemStore};

    fn p(room: &str, uuid: &str, ip: &str) -> Player {
        Player { address: ip.into(), uuid: uuid.into(), room: room.into() }
    }

    #[test]
    fn the_only_speaker_is_used_and_remembered() {
        let net = FakeNet::new(vec![p("Den", "A", "192.0.2.10")]);
        let store = MemStore::default();
        assert_eq!(connect(&net, &store, None).unwrap(), Connected::Ready(p("Den", "A", "192.0.2.10")));
        assert_eq!(store.remembered().unwrap().uuid, "A");
    }

    #[test]
    fn several_rooms_ask_until_one_is_picked() {
        let net = FakeNet::new(vec![p("Kitchen", "B", "192.0.2.11"), p("Den", "A", "192.0.2.10")]);
        let store = MemStore::default();
        let Connected::Pick(list) = connect(&net, &store, None).unwrap() else { panic!("should ask") };
        assert_eq!(list[0].room, "Den");
        pick(&store, list[1].clone());
        assert_eq!(connect(&net, &store, None).unwrap(), Connected::Ready(p("Kitchen", "B", "192.0.2.11")));
    }

    #[test]
    fn a_speaker_that_moved_address_is_found_again() {
        let net = FakeNet::new(vec![p("Den", "A", "192.0.2.77")]);
        let store = MemStore::default();
        store.remember(&p("Den", "A", "192.0.2.10")); // old address, now dead
        assert_eq!(connect(&net, &store, None).unwrap(), Connected::Ready(p("Den", "A", "192.0.2.77")));
        assert_eq!(store.remembered().unwrap().address, "192.0.2.77", "the new address is remembered");
    }

    #[test]
    fn a_different_speaker_at_the_old_address_is_not_mistaken_for_ours() {
        let net = FakeNet::new(vec![p("Kitchen", "B", "192.0.2.10"), p("Den", "A", "192.0.2.12")]);
        let store = MemStore::default();
        store.remember(&p("Den", "A", "192.0.2.10"));
        assert_eq!(connect(&net, &store, None).unwrap(), Connected::Ready(p("Den", "A", "192.0.2.12")));
    }

    #[test]
    fn nothing_found_explains_what_to_check() {
        let e = connect(&FakeNet::new(vec![]), &MemStore::default(), None).unwrap_err().to_string();
        assert!(e.contains("same Wi-Fi") && e.contains("Local Network") && e.contains("About My System"), "{e}");
    }

    #[test]
    fn pinned_rooms_come_first_when_asking_which_room() {
        let net = FakeNet::new(vec![p("Kitchen", "B", "192.0.2.11"), p("Den", "A", "192.0.2.10"), p("Attic", "C", "192.0.2.12")]);
        let store = MemStore::default();
        store.save_pins(&["Kitchen".to_string()]).unwrap();
        let Connected::Pick(list) = connect(&net, &store, None).unwrap() else { panic!("should ask") };
        assert_eq!(list.iter().map(|p| p.room.as_str()).collect::<Vec<_>>(), ["Kitchen", "Attic", "Den"]);
        let e = connect(&net, &store, Some("Garage")).unwrap_err().to_string();
        assert!(e.contains("Rooms: Kitchen, Attic, Den"), "{e}");
        store.fail_pin_loads.store(true, std::sync::atomic::Ordering::SeqCst);
        let Connected::Pick(list) = connect(&net, &store, None).unwrap() else { panic!("should ask") };
        assert_eq!(list[0].room, "Attic", "a broken pin file doesn't stop the app: A to Z");
    }

    #[test]
    fn rooms_by_name_and_speakers_by_address() {
        let net = FakeNet::new(vec![p("Kitchen", "B", "192.0.2.11"), p("Den", "A", "192.0.2.10")]);
        let store = MemStore::default();
        assert_eq!(connect(&net, &store, Some("kitchen")).unwrap(), Connected::Ready(p("Kitchen", "B", "192.0.2.11")));
        assert_eq!(connect(&net, &store, Some("192.0.2.10")).unwrap(), Connected::Ready(p("Den", "A", "192.0.2.10")));
        let e = connect(&net, &store, Some("Garage")).unwrap_err().to_string();
        assert!(e.contains("no room called 'Garage'") && e.contains("Den, Kitchen"), "{e}");
        assert!(connect(&net, &store, Some("192.0.2.99")).unwrap_err().to_string().contains("no Sonos speaker answered at 192.0.2.99"));
    }
}
