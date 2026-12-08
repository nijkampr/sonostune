//! Finding the speaker to control.

use super::coded::{Code, Coded};
use super::ports::{Network, NotASpeaker, Store};
use super::rooms;
use super::upnp_off::is_off;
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

/// Nothing answered on the network: the `no_speaker` error, with `NOT_FOUND` as its text.
pub fn not_found() -> Box<dyn std::error::Error + Send + Sync> {
    Coded::boxed(Code::NoSpeaker, NOT_FOUND)
}

#[derive(Debug, PartialEq, Eq)]
pub enum Connected {
    Ready(Player),
    /// Several rooms and nothing to choose by: show them.
    Pick(Vec<Player>),
}

/// Find the speaker to control, and use it from now on (`sonostune use`, the window).
/// `wanted` is a room name, an address or an id; without it, last time's speaker,
/// else the only one on the network.
pub fn connect(net: &dyn Network, store: &dyn Store, wanted: Option<&str>) -> R<Connected> {
    find_speaker(net, store, wanted, true)
}

/// The same for one command (`--room`): a room asked for by name only becomes the remembered one when
/// nothing is remembered yet, or when it is the remembered one (its address may have changed). So
/// `--room Kitchen status` in a script doesn't move the default for the next plain command.
pub fn connect_once(net: &dyn Network, store: &dyn Store, wanted: Option<&str>) -> R<Connected> {
    find_speaker(net, store, wanted, false)
}

fn find_speaker(net: &dyn Network, store: &dyn Store, wanted: Option<&str>, make_default: bool) -> R<Connected> {
    let wanted = wanted.map(str::trim).filter(|w| !w.is_empty());
    // only when someone said which room, and not to switch to it, is the saved one left alone
    let remember = |p: &Player| {
        let keep = wanted.is_some() && !make_default;
        if !keep || store.remembered().is_none_or(|r| r.uuid == p.uuid) {
            store.remember(p);
        }
    };
    if let Some(w) = wanted.filter(|w| looks_like_address(w)) {
        // found, but its UPnP switch is off: that is its own message, not "no speaker answered"
        let p = net.resolve(w).map_err(|e| if is_off(&*e) { e } else { Coded::boxed(Code::NoSpeaker, no_answer(w, &*e)) })?;
        remember(&p);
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
            remember(&p);
            Ok(Connected::Ready(p))
        }
        Choice::Ask(list) => Ok(Connected::Pick(rooms::ordered(store, list))),
        Choice::NoneFound => Err(not_found()),
        Choice::NoMatch(w, list) => {
            // the search missed it (a VPN, a firewall): the address from last time may still answer
            if let Some(p) = remembered_room(net, last.as_ref(), &w) {
                remember(&p);
                return Ok(Connected::Ready(p));
            }
            if list.is_empty() {
                return Err(not_found());
            }
            let names: Vec<String> = rooms::ordered(store, list).into_iter().map(|p| p.room).collect();
            Err(Coded::boxed(Code::NoSuchRoom, format!("there's no room called '{w}' here. Rooms: {}", names.join(", "))))
        }
        Choice::Duplicate(w, list) => Err(several_called(&w, &list.iter().collect::<Vec<_>>())),
    }
}

/// What to say when the address someone gave doesn't answer.
fn no_answer(address: &str, why: &(dyn std::error::Error + 'static)) -> String {
    if why.downcast_ref::<NotASpeaker>().is_some() {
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

/// Two rooms share a name: list each by address and id, so one can be named exactly.
pub fn several_called(name: &str, rooms: &[&Player]) -> Box<dyn std::error::Error + Send + Sync> {
    let mut s = format!("There are {} rooms called '{name}'.", rooms.len());
    s += " Say which one with --room <address or id>, for example --room ";
    s += &rooms.first().map(|p| p.address.clone()).unwrap_or_default();
    s += ".";
    for p in rooms {
        s += &format!("\n  {}  address {}  id {}", p.room, p.address, p.uuid);
    }
    Coded::boxed(Code::DuplicateRoom, s)
}

/// Someone picked a room from the list: use it from now on.
pub fn pick(store: &dyn Store, p: Player) -> Player {
    store.remember(&p);
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::coded::code_of;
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
    fn no_speaker_has_its_own_code_whatever_the_text_says() {
        let net = FakeNet::new(vec![]);
        assert_eq!(code_of(&*connect(&net, &MemStore::default(), None).unwrap_err()), Code::NoSpeaker);
        assert_eq!(code_of(&*connect(&net, &MemStore::default(), Some("Den")).unwrap_err()), Code::NoSpeaker);
        assert_eq!(code_of(&*connect(&net, &MemStore::default(), Some("192.0.2.99")).unwrap_err()), Code::NoSpeaker, "a typed address nobody answers at");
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
    fn two_rooms_with_one_name_ask_for_the_address_or_id_whichever_answers_first() {
        let (a, b) = (p("Kitchen", "A", "192.0.2.10"), p("Kitchen", "B", "192.0.2.11"));
        for found in [vec![a.clone(), b.clone()], vec![b.clone(), a.clone()]] {
            let net = FakeNet::new(found);
            let store = MemStore::default();
            let e = connect(&net, &store, Some("kitchen")).unwrap_err();
            assert_eq!(code_of(&*e), Code::DuplicateRoom);
            let e = e.to_string();
            assert!(e.contains("2 rooms called 'kitchen'") && e.contains("--room <address or id>"), "{e}");
            assert!(e.contains("192.0.2.10") && e.contains("192.0.2.11") && e.contains("id A") && e.contains("id B"), "{e}");
            assert!(store.remembered().is_none(), "nothing was picked");
            assert_eq!(connect(&net, &store, Some("192.0.2.11")).unwrap(), Connected::Ready(b.clone()));
            assert_eq!(connect(&net, &store, Some("A")).unwrap(), Connected::Ready(a.clone()), "an id works too");
        }
    }

    #[test]
    fn a_room_for_one_command_only_becomes_the_default_when_there_is_none() {
        let net = FakeNet::new(vec![p("Kitchen", "B", "192.0.2.11"), p("Den", "A", "192.0.2.10")]);
        let store = MemStore::default();
        // nothing remembered yet: the first room asked for is kept
        assert_eq!(connect_once(&net, &store, Some("Den")).unwrap(), Connected::Ready(p("Den", "A", "192.0.2.10")));
        assert_eq!(store.remembered().unwrap().uuid, "A");
        // after that, --room is for that command only, by name or by address
        assert_eq!(connect_once(&net, &store, Some("Kitchen")).unwrap(), Connected::Ready(p("Kitchen", "B", "192.0.2.11")));
        assert_eq!(connect_once(&net, &store, Some("192.0.2.11")).unwrap(), Connected::Ready(p("Kitchen", "B", "192.0.2.11")));
        assert_eq!(store.remembered().unwrap().uuid, "A", "the default did not move");
        // `use` does move it
        connect(&net, &store, Some("Kitchen")).unwrap();
        assert_eq!(store.remembered().unwrap().uuid, "B");
        // asking for the remembered room again still refreshes it (it may have moved)
        let moved = FakeNet::new(vec![p("Kitchen", "B", "192.0.2.77")]);
        connect_once(&moved, &store, Some("Kitchen")).unwrap();
        assert_eq!(store.remembered().unwrap().address, "192.0.2.77");
    }

    #[test]
    fn a_missing_room_has_its_own_code() {
        let net = FakeNet::new(vec![p("Den", "A", "192.0.2.10")]);
        assert_eq!(code_of(&*connect(&net, &MemStore::default(), Some("Garage")).unwrap_err()), Code::NoSuchRoom);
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
    fn the_kind_of_error_decides_not_its_words() {
        struct Words;
        impl Network for Words {
            fn find(&self) -> R<Vec<Player>> {
                Ok(vec![])
            }
            fn resolve(&self, a: &str) -> R<Player> {
                Err(format!("{a} doesn't look like a Sonos speaker").into())
            }
        }
        let e = connect(&Words, &MemStore::default(), Some("192.0.2.5")).unwrap_err().to_string();
        assert!(e.contains("no Sonos speaker answered at 192.0.2.5") && !e.contains("isn't a Sonos speaker"), "{e}");
    }

    #[test]
    fn an_address_that_is_not_a_speaker_says_so() {
        struct NotSonos;
        impl Network for NotSonos {
            fn find(&self) -> R<Vec<Player>> {
                Ok(vec![])
            }
            fn resolve(&self, a: &str) -> R<Player> {
                Err(NotASpeaker(a.to_string()).into())
            }
        }
        let e = connect(&NotSonos, &MemStore::default(), Some("192.0.2.5")).unwrap_err().to_string();
        assert!(e.contains("isn't a Sonos speaker") && e.contains("About My System"), "{e}");
    }
}
