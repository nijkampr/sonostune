//! Finding the speaker to control.

use super::ports::{Network, Store};
use super::rooms;
use crate::domain::player::{choose, looks_like_address, Choice};
use crate::domain::Player;
use crate::R;

/// What to tell someone when nothing answers.
pub const NOT_FOUND: &str = "We could not find a Sonos speaker on this network.
  * Is the speaker plugged in and on?
  * Is this computer on the same Wi-Fi or cable network as the speaker? A guest network or a VPN keeps them apart.
  * Does sonostune have permission to look around your network? On a Mac, this is a privacy setting: System Settings > Privacy & Security > Local Network (or allow the terminal app you started it from).
  * Is a firewall in the way? On Windows, choose Allow when Windows asks, or allow sonostune under Windows Security > Firewall & network protection > Allow an app through firewall. On Linux, allow traffic from your home network in your firewall (with ufw: sudo ufw allow from 192.168.1.0/24, using your own network).
  * Or give the speaker's address, for example 192.168.1.20. The Sonos app shows it under Settings > System > About My System.
Then try again.";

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
        let p = net.resolve(w).map_err(|e| no_answer(w, &e.to_string()))?;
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
        Choice::NoMatch(w, list) => {
            // the search missed it (a VPN, a firewall): the address from last time may still answer
            if let Some(p) = remembered_room(net, last.as_ref(), &w) {
                store.remember(&p);
                return Ok(Connected::Ready(p));
            }
            if list.is_empty() {
                return Err(NOT_FOUND.into());
            }
            let names: Vec<String> = rooms::ordered(store, list).into_iter().map(|p| p.room).collect();
            Err(format!("there's no room called '{w}' here. Rooms: {}", names.join(", ")).into())
        }
    }
}

/// What to say when the address someone gave doesn't answer.
fn no_answer(address: &str, why: &str) -> String {
    if why.contains("doesn't look like a Sonos speaker") {
        format!("{address} answered, but it isn't a Sonos speaker. Check the address in the Sonos app under Settings > System > About My System, then try again.")
    } else {
        format!("no Sonos speaker answered at {address}. Check the speaker is on and on the same network as this computer, and that the address is right (the Sonos app shows it under Settings > System > About My System), then try again. If it keeps failing, allow sonostune in your firewall.")
    }
}

/// The room we used last time, when it is the one asked for by name and still answers at its old address.
fn remembered_room(net: &dyn Network, last: Option<&Player>, wanted: &str) -> Option<Player> {
    let l = last.filter(|l| l.room.eq_ignore_ascii_case(wanted) || l.uuid == wanted)?;
    net.resolve(&l.address).ok().filter(|p| p.uuid == l.uuid)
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
        assert!(e.contains("Windows") && e.contains("Linux") && e.contains("firewall"), "{e}");
        assert!(e.contains("try again"), "{e}");
        assert!(!e.contains("\n    "), "no hard line breaks inside a bullet: {e}");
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
        let e = connect(&net, &store, Some("192.0.2.99")).unwrap_err().to_string();
        assert!(e.contains("no Sonos speaker answered at 192.0.2.99") && e.contains("try again") && e.contains("firewall"), "{e}");
        assert!(!e.contains("connection refused"), "no raw socket error: {e}");
    }

    /// A network that finds nothing by search but still has the speaker at its address.
    struct Hidden(Vec<Player>);
    impl Network for Hidden {
        fn find(&self) -> R<Vec<Player>> {
            Ok(vec![])
        }
        fn resolve(&self, address: &str) -> R<Player> {
            self.0.iter().find(|p| p.address == address).cloned().ok_or_else(|| "connection refused".into())
        }
    }

    #[test]
    fn a_room_the_search_misses_is_found_at_the_remembered_address() {
        let net = Hidden(vec![p("Den", "A", "192.0.2.10")]);
        let store = MemStore::default();
        store.remember(&p("Den", "A", "192.0.2.10"));
        assert_eq!(connect(&net, &store, Some("den")).unwrap(), Connected::Ready(p("Den", "A", "192.0.2.10")));
        // another room's name, or a different speaker now at that address: no guessing
        assert!(connect(&net, &store, Some("Kitchen")).unwrap_err().to_string().contains("could not find a Sonos speaker"));
        let swapped = Hidden(vec![p("Den", "B", "192.0.2.10")]);
        assert!(connect(&swapped, &store, Some("Den")).is_err());
        assert!(connect(&net, &MemStore::default(), Some("Den")).is_err(), "nothing remembered, nothing to try");
    }

    #[test]
    fn an_address_that_is_not_a_speaker_says_so() {
        struct NotSonos;
        impl Network for NotSonos {
            fn find(&self) -> R<Vec<Player>> {
                Ok(vec![])
            }
            fn resolve(&self, a: &str) -> R<Player> {
                Err(format!("{a} doesn't look like a Sonos speaker").into())
            }
        }
        let e = connect(&NotSonos, &MemStore::default(), Some("192.0.2.5")).unwrap_err().to_string();
        assert!(e.contains("isn't a Sonos speaker") && e.contains("About My System"), "{e}");
    }
}
