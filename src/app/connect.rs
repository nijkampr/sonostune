//! Finding the speaker to control.

use super::coded::{Code, Coded, Searched};
use super::ports::{Network, NotASpeaker, Store};
use super::rooms;
use super::upnp_off::is_off;
use crate::domain::player::{choose, looks_like_address, Choice};
use crate::domain::Player;
use crate::i18n::{list_comma, msg};
use crate::R;

/// What to tell someone when nothing answers.
pub fn not_found_text() -> String {
    // on a phone the reason is told by what the phone is connected to; a computer gets the checklist
    super::find::nothing_found_text().unwrap_or_else(|| msg!("connect-none-found"))
}

/// Nothing answered on the network: the `no_speaker` error, with `not_found_text` as its text.
pub fn not_found() -> Box<dyn std::error::Error + Send + Sync> {
    Box::new(Searched(not_found_text()))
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
        // one address gives the whole house: keep every room, so the next start can ask them before any search
        if let Ok(house) = net.house(w) {
            store.remember_house(&house);
        }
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
    // the rooms we kept are asked before any search: no multicast, so it works where a search does not
    let found = match from_remembered(net, store) {
        Some(house) => house,
        None => net.find()?,
    };
    if !found.is_empty() {
        store.remember_house(&found);
    }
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
            Err(Coded::boxed(Code::NoSuchRoom, msg!("rooms-no-room", wanted = w.as_str(), rooms = list_comma(&names))))
        }
        Choice::Duplicate(w, list) => Err(several_called(&w, &list.iter().collect::<Vec<_>>())),
    }
}

/// The whole house, from the first of the rooms we kept that still answers. At most a few are asked.
fn from_remembered(net: &dyn Network, store: &dyn Store) -> Option<Vec<Player>> {
    store.remembered_house().iter().take(3).find_map(|p| net.house(&p.address).ok().filter(|h| !h.is_empty()))
}

/// What to say when the address someone gave doesn't answer.
fn no_answer(address: &str, why: &(dyn std::error::Error + 'static)) -> String {
    if why.downcast_ref::<NotASpeaker>().is_some() {
        msg!("connect-not-a-speaker", address = address)
    } else {
        msg!("connect-no-answer", address = address)
    }
}

/// The room we used last time, when it is the one asked for by name and still answers at its old address.
fn remembered_room(net: &dyn Network, last: Option<&Player>, wanted: &str) -> Option<Player> {
    let l = last.filter(|l| l.room.eq_ignore_ascii_case(wanted) || l.uuid == wanted)?;
    net.resolve(&l.address).ok().filter(|p| p.uuid == l.uuid)
}

/// Two rooms share a name: list each by address and id, so one can be named exactly.
pub fn several_called(name: &str, rooms: &[&Player]) -> Box<dyn std::error::Error + Send + Sync> {
    let mut s = msg!("connect-several", count = (rooms.len() as i64), name = name, address = rooms.first().map(|p| p.address.clone()).unwrap_or_default());
    for p in rooms {
        s += &format!("\n  {}", msg!("connect-several-line", room = p.room.as_str(), address = p.address.as_str(), id = p.uuid.as_str()));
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

    /// A network that counts how often it is searched, and has speakers that answer at their addresses.
    struct Counting {
        house: Vec<Player>,
        searches: std::sync::atomic::AtomicUsize,
    }
    impl Network for Counting {
        fn find(&self) -> R<Vec<Player>> {
            self.searches.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(vec![])
        }
        fn resolve(&self, a: &str) -> R<Player> {
            self.house.iter().find(|p| p.address == a).cloned().ok_or_else(|| "connection refused".into())
        }
        fn house(&self, a: &str) -> R<Vec<Player>> {
            self.resolve(a).map(|_| self.house.clone())
        }
    }

    #[test]
    fn every_room_is_kept_when_an_address_is_typed_and_asked_before_any_search() {
        let house = vec![p("Den", "A", "192.0.2.10"), p("Kitchen", "B", "192.0.2.11")];
        let net = Counting { house: house.clone(), searches: 0.into() };
        let store = MemStore::default();
        // one address, the whole house kept (the chosen room, and the other one too)
        assert_eq!(connect(&net, &store, Some("192.0.2.10")).unwrap(), Connected::Ready(house[0].clone()));
        assert_eq!(store.remembered_house(), house);
        // a later start where the last room is gone but another kept room answers: the house, with no search
        let later = Counting { house: vec![house[1].clone()], searches: 0.into() };
        assert_eq!(connect(&later, &store, None).unwrap(), Connected::Ready(house[1].clone()));
        assert_eq!(later.searches.load(std::sync::atomic::Ordering::SeqCst), 0, "no search was needed");
    }

    #[test]
    fn a_search_that_finds_the_house_keeps_every_room() {
        let net = FakeNet::new(vec![p("Kitchen", "B", "192.0.2.11"), p("Den", "A", "192.0.2.10")]);
        let store = MemStore::default();
        let Connected::Pick(_) = connect(&net, &store, None).unwrap() else { panic!("should ask") };
        assert_eq!(store.remembered_house().len(), 2);
        // nothing found keeps what was there
        let _ = connect(&FakeNet::new(vec![]), &store, None);
        assert_eq!(store.remembered_house().len(), 2, "an empty search does not wipe the list");
    }

    #[test]
    fn kept_rooms_that_no_longer_answer_fall_back_to_a_search() {
        let store = MemStore::default();
        store.remember_house(&[p("Gone", "Z", "192.0.2.99")]);
        let net = FakeNet::new(vec![p("Den", "A", "192.0.2.10")]);
        assert_eq!(connect(&net, &store, None).unwrap(), Connected::Ready(p("Den", "A", "192.0.2.10")));
        assert_eq!(store.remembered_house()[0].room, "Den", "the list is replaced by the house we found");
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
        // the kept address answers with its house, which has no Kitchen: the message names the rooms there are
        assert!(connect(&net, &store, Some("Kitchen")).unwrap_err().to_string().contains("no room called 'Kitchen'"));
        let swapped = Hidden(vec![p("Den", "B", "192.0.2.10")]);
        // another speaker now answers there, and its house has a room called Den: that one is used, and kept
        assert_eq!(connect(&swapped, &store, Some("Den")).unwrap(), Connected::Ready(p("Den", "B", "192.0.2.10")));
        assert_eq!(store.remembered().unwrap().uuid, "B");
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
