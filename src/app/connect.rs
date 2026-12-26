//! Finding the speaker to control.

use super::coded::{Code, Coded, Searched};
use super::ports::{Network, NotASpeaker, Store};
use super::rooms;
use super::upnp_off::is_off;
use std::time::{Duration, Instant};
use crate::domain::now::clean_text;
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
    let text = not_found_text();
    // a phone is told one likely cause; a computer gets the sentence and the checklist, which a window shows apart
    Box::new(match super::find::nothing_found_text() {
        Some(why) => Searched { text, short: why, details: None },
        None => Searched { text, short: msg!("connect-none-found-short"), details: Some(msg!("connect-none-found-details")) },
    })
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
        // One address gives the whole house: keep it, so the next start can ask the rooms before any search.
        if let Ok(house) = net.house(w) {
            keep_house(store, &house, make_default);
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
    let found = match from_remembered(net, store, wanted, ASK_KEPT_BUDGET) {
        Some(house) => house,
        None => net.find()?,
    };
    keep_house(store, &found, make_default);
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

/// The most time asking the rooms we kept may take, in all, before the search starts.
const ASK_KEPT_BUDGET: Duration = Duration::from_secs(3);

/// The house, asked of the rooms we kept, before any search (a search needs multicast, which a phone may not get).
/// At most three rooms are asked, one after the other, and all of them together get `budget`.
/// An answer is used only when:
/// - it is the same household: it has a room whose id we kept (a neighbour's speaker at an old address does not), and
/// - when a room was asked for by name, an id or an address, the house has that room, else the search runs.
fn from_remembered(net: &dyn Network, store: &dyn Store, wanted: Option<&str>, budget: Duration) -> Option<Vec<Player>> {
    let kept = store.remembered_house();
    let end = Instant::now() + budget;
    for k in kept.iter().take(3) {
        let left = end.checked_duration_since(Instant::now()).filter(|d| !d.is_zero())?;
        let Ok(house) = net.house_within(&k.address, left) else { continue };
        let same_household = house.iter().any(|p| kept.iter().any(|k| k.uuid == p.uuid));
        let has_wanted = wanted.is_none_or(|w| house.iter().any(|p| p.room.eq_ignore_ascii_case(w) || p.uuid == w || p.address == w));
        if same_household && has_wanted {
            return Some(house);
        }
    }
    None
}

/// Is the room we kept still at its address? The room as it answers now, None when nothing answers there in
/// `within`, or another speaker does: one tap on a kept room must not start a session with the wrong speaker.
pub fn confirm_kept(net: &dyn Network, kept: &Player, within: Duration) -> Option<Player> {
    net.house_within(&kept.address, within).ok()?.into_iter().find(|p| p.uuid == kept.uuid)
}

/// Keep the rooms of a house we found, for the next start.
/// - Nothing found: nothing changes.
/// - Nothing kept yet: keep it.
/// - A house with none of the rooms we kept (a friend's place, another network) is kept only when this run makes it
///   the new default (`use`). A one-off `--room` there leaves our house alone.
/// - The same household: a full answer (as many rooms or more) replaces the list, so a new address, a new name or a new
///   room is picked up. A smaller answer (a layout read that came back short, or only the speakers that answered a
///   search) is merged by id instead: the rooms that answered are updated, the others stay.
fn keep_house(store: &dyn Store, house: &[Player], make_default: bool) {
    if house.is_empty() {
        return;
    }
    let kept = store.remembered_house();
    if kept.is_empty() {
        return store.remember_house(house);
    }
    let shares = house.iter().any(|p| kept.iter().any(|k| k.uuid == p.uuid));
    if !shares {
        if make_default {
            store.remember_house(house);
        }
        return;
    }
    if house.len() >= kept.len() {
        return store.remember_house(house);
    }
    let mut merged: Vec<Player> = kept.iter().map(|k| house.iter().find(|p| p.uuid == k.uuid).unwrap_or(k).clone()).collect();
    merged.extend(house.iter().filter(|p| !kept.iter().any(|k| k.uuid == p.uuid)).cloned());
    store.remember_house(&merged);
}

/// What to say when the address someone gave doesn't answer.
fn no_answer(address: &str, why: &(dyn std::error::Error + 'static)) -> String {
    no_answer_on(address, why, cfg!(target_os = "macos"))
}

/// The same for a Mac or not: only a Mac has the Local Network setting, so only a Mac is pointed to it.
fn no_answer_on(address: &str, why: &(dyn std::error::Error + 'static), mac: bool) -> String {
    if why.downcast_ref::<NotASpeaker>().is_some() {
        msg!("connect-not-a-speaker", address = address)
    } else if mac {
        format!("{} {}", msg!("connect-no-answer", address = address), msg!("connect-no-answer-mac"))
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
    let mut s = msg!("connect-several", count = (rooms.len() as i64), name = clean_text(name), address = rooms.first().map(|p| p.address.clone()).unwrap_or_default());
    for p in rooms {
        s += &format!("\n  {}", msg!("connect-several-line", room = clean_text(&p.room), address = p.address.as_str(), id = p.uuid.as_str()));
    }
    Coded::boxed(Code::DuplicateRoom, s)
}

/// The rooms to pick from, as a list for a message. This room is left out. A room whose name another room has, or this room has, shows its
/// address behind the name. The second value is true when one does: the message then says an address can be used (`noted`).
pub fn pick_list(rooms: &[Player], me: &Player) -> (String, bool) {
    let mut others: Vec<&Player> = Vec::new();
    for p in rooms.iter().filter(|p| p.uuid != me.uuid) {
        if !others.iter().any(|q| q.uuid == p.uuid) {
            others.push(p);
        }
    }
    let twin = |p: &Player| crate::domain::rooms::same(&p.room, &me.room) || others.iter().any(|q| q.uuid != p.uuid && crate::domain::rooms::same(&q.room, &p.room));
    let items: Vec<String> = others
        .iter()
        .map(|p| {
            let name = clean_text(&p.room);
            if twin(p) { msg!("rooms-listed-with-address", room = name.as_str(), address = p.address.as_str()) } else { name }
        })
        .collect();
    (list_comma(&items), others.iter().any(|p| twin(p)))
}

/// A message with, when `twins` says so, the sentence that two rooms are called the same and an address picks one.
pub fn noted(said: String, twins: bool) -> String {
    if twins { format!("{said} {}", msg!("rooms-same-name-note")) } else { said }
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
    fn a_search_that_found_nothing_keeps_its_sentence_apart_from_its_checklist() {
        use crate::app::coded::Searched;
        let e = not_found();
        let s = e.downcast_ref::<Searched>().expect("typed, so the window can tell it from any other failure");
        assert_eq!(s.short, "We could not find a Sonos speaker on this network.");
        let details = s.details.as_deref().expect("a computer gets the checklist");
        assert!(details.contains("ufw") && !s.short.contains("ufw"), "the technical part is only in the details");
        // the command line and --json still get all of it, in the same order
        assert_eq!(e.to_string(), format!("{}\n{}", s.short, details));
        assert_eq!(code_of(&*e), Code::NoSpeaker);
    }

    #[test]
    fn the_only_speaker_is_used_and_remembered() {
        let net = FakeNet::new(vec![p("Den", "A", "192.0.2.10")]);
        let store = MemStore::default();
        assert_eq!(connect(&net, &store, None).unwrap(), Connected::Ready(p("Den", "A", "192.0.2.10")));
        assert_eq!(store.remembered().unwrap().uuid, "A");
    }

    #[test]
    fn rooms_with_a_control_character_in_the_name_are_listed_without_it() {
        let (a, b) = (p("Den\u{1b}[2J\n", "A", "192.0.2.10"), p("Den\u{1b}[2J\n", "B", "192.0.2.11"));
        let said = several_called("Den\u{7}\r\n", &[&a, &b]).to_string();
        assert!(said.contains("Den") && !said.chars().any(|c| c.is_control() && c != '\n'), "{said:?}");
        assert_eq!(said.matches('\n').count(), 2, "only the lines of our own list: {said:?}");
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

    fn kept_house() -> (MemStore, Vec<Player>) {
        let house = vec![p("Den", "A", "192.0.2.10"), p("Kitchen", "B", "192.0.2.11")];
        let store = MemStore::default();
        store.remember_house(&house);
        (store, house)
    }

    #[test]
    fn the_same_household_at_new_addresses_is_used_without_a_search() {
        let (store, _) = kept_house();
        // Den moved; Kitchen did not: asking Kitchen's kept address gives the house (same ids)
        let net = Counting { house: vec![p("Den", "A", "192.0.2.77"), p("Kitchen", "B", "192.0.2.11")], searches: 0.into() };
        let Connected::Pick(list) = connect(&net, &store, None).unwrap() else { panic!("two rooms ask") };
        assert_eq!(list.iter().find(|r| r.room == "Den").unwrap().address, "192.0.2.77");
        assert_eq!(net.searches.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert_eq!(store.remembered_house()[0].address, "192.0.2.77", "the new address is kept");
    }

    #[test]
    fn another_household_at_an_old_address_is_ignored_and_the_search_runs() {
        let (store, house) = kept_house();
        // a neighbour's speaker has Den's old address: its house has none of our ids
        let net = Counting { house: vec![p("Garage", "X", "192.0.2.10")], searches: 0.into() };
        assert!(connect(&net, &store, None).is_err(), "the search found nothing, and the neighbour's house was not used");
        assert_eq!(net.searches.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(store.remembered_house(), house, "the list is untouched");
        assert!(from_remembered(&net, &store, None, Duration::from_secs(1)).is_none());
    }

    #[test]
    fn a_room_asked_for_by_name_that_the_kept_house_lacks_runs_the_search() {
        let (store, _) = kept_house();
        let net = Counting { house: vec![p("Den", "A", "192.0.2.10"), p("Kitchen", "B", "192.0.2.11")], searches: 0.into() };
        assert!(from_remembered(&net, &store, Some("kitchen"), Duration::from_secs(1)).is_some());
        assert!(from_remembered(&net, &store, Some("Garage"), Duration::from_secs(1)).is_none());
    }

    #[test]
    fn a_one_off_address_does_not_replace_the_kept_house() {
        let (store, house) = kept_house();
        let elsewhere = Counting { house: vec![p("Friend", "X", "192.0.2.50")], searches: 0.into() };
        // --room <address>: for this command only
        assert_eq!(connect_once(&elsewhere, &store, Some("192.0.2.50")).unwrap(), Connected::Ready(p("Friend", "X", "192.0.2.50")));
        assert_eq!(store.remembered_house(), house);
        // a room of the kept house may refresh it (an address moved)
        let moved = Counting { house: vec![p("Den", "A", "192.0.2.77"), p("Kitchen", "B", "192.0.2.11")], searches: 0.into() };
        connect_once(&moved, &store, Some("192.0.2.77")).unwrap();
        assert_eq!(store.remembered_house()[0].address, "192.0.2.77");
        // `use` is a new default: it replaces the house
        connect(&elsewhere, &store, Some("192.0.2.50")).unwrap();
        assert_eq!(store.remembered_house(), [p("Friend", "X", "192.0.2.50")]);
        // and with nothing kept yet, a one-off address is kept
        let empty = MemStore::default();
        connect_once(&elsewhere, &empty, Some("192.0.2.50")).unwrap();
        assert_eq!(empty.remembered_house().len(), 1);
    }

    #[test]
    fn a_short_answer_never_stands_for_a_bigger_kept_house() {
        let (store, house) = kept_house();
        // the speaker at Den's address can only say its own room (the layout read came back short)
        struct Short;
        impl Network for Short {
            fn find(&self) -> R<Vec<Player>> {
                Ok(vec![])
            }
            fn resolve(&self, _: &str) -> R<Player> {
                Ok(p("Den", "A", "192.0.2.10"))
            }
        }
        connect(&Short, &store, Some("192.0.2.10")).unwrap();
        assert_eq!(store.remembered_house(), house, "one room did not replace two");
        keep_house(&store, &[], true);
        assert_eq!(store.remembered_house(), house);
        // a bigger answer does replace
        keep_house(&store, &[house[0].clone(), house[1].clone(), p("Office", "C", "192.0.2.12")], false);
        assert_eq!(store.remembered_house().len(), 3);
    }

    #[test]
    fn a_one_off_room_by_name_somewhere_else_leaves_the_kept_house_alone() {
        let (store, house) = kept_house();
        // at a friend's: none of our rooms answer, and the search finds their house
        let theirs = FakeNet::new(vec![p("Kitchen", "Z", "198.51.100.5"), p("Hall", "Y", "198.51.100.6")]);
        assert_eq!(connect_once(&theirs, &store, Some("kitchen")).unwrap(), Connected::Ready(p("Kitchen", "Z", "198.51.100.5")));
        assert_eq!(store.remembered_house(), house, "the house at home is still the kept one");
        assert!(store.remembered().is_some());
        // `use` there is a new default and replaces it
        connect(&theirs, &store, Some("kitchen")).unwrap();
        assert_eq!(store.remembered_house().len(), 2);
        assert_eq!(store.remembered_house()[0].uuid, "Z");
    }

    #[test]
    fn a_partial_answer_from_the_same_household_is_merged_by_id() {
        let kept = vec![p("Den", "A", "192.0.2.10"), p("Kitchen", "B", "192.0.2.11"), p("Office", "C", "192.0.2.12")];
        let store = MemStore::default();
        store.remember_house(&kept);
        // only Den and Office answered, Den at a new address and a new name
        keep_house(&store, &[p("Den room", "A", "192.0.2.77"), kept[2].clone()], false);
        let now = store.remembered_house();
        assert_eq!(now.iter().map(|r| (r.uuid.as_str(), r.address.as_str(), r.room.as_str())).collect::<Vec<_>>(), [("A", "192.0.2.77", "Den room"), ("B", "192.0.2.11", "Kitchen"), ("C", "192.0.2.12", "Office")], "Kitchen did not answer and stays");
        // a full answer replaces: a room that is gone is gone, a new one is there
        keep_house(&store, &[kept[0].clone(), kept[1].clone(), p("Attic", "D", "192.0.2.13")], false);
        assert_eq!(store.remembered_house().iter().map(|r| r.uuid.as_str()).collect::<Vec<_>>(), ["A", "B", "D"]);
        // a partial answer with a room we did not know adds it
        keep_house(&store, &[p("Loft", "E", "192.0.2.14"), kept[0].clone()], false);
        assert_eq!(store.remembered_house().len(), 4);
    }

    /// A network whose speakers do not answer: each call takes the whole time it is given.
    struct Hangs;
    impl Network for Hangs {
        fn find(&self) -> R<Vec<Player>> {
            Ok(vec![])
        }
        fn resolve(&self, _: &str) -> R<Player> {
            Err("no answer".into())
        }
        fn house_within(&self, _: &str, within: Duration) -> R<Vec<Player>> {
            std::thread::sleep(within);
            Err("no answer".into())
        }
    }

    #[test]
    fn asking_the_kept_rooms_takes_no_more_than_the_budget_in_all() {
        let store = MemStore::default();
        store.remember_house(&[p("A", "A", "192.0.2.10"), p("B", "B", "192.0.2.11"), p("C", "C", "192.0.2.12")]);
        let t = Instant::now();
        assert!(from_remembered(&Hangs, &store, None, Duration::from_millis(300)).is_none());
        let took = t.elapsed();
        assert!(took >= Duration::from_millis(250) && took < Duration::from_millis(900), "three hanging rooms share one budget: {took:?}");
    }

    #[test]
    fn a_kept_room_is_trusted_only_when_the_same_speaker_still_answers_there() {
        let kept = p("Den", "A", "192.0.2.10");
        let same = FakeNet::new(vec![p("Den renamed", "A", "192.0.2.10")]);
        assert_eq!(confirm_kept(&same, &kept, Duration::from_secs(1)).unwrap().room, "Den renamed", "as it answers now");
        let other = FakeNet::new(vec![p("Garage", "X", "192.0.2.10")]);
        assert_eq!(confirm_kept(&other, &kept, Duration::from_secs(1)), None, "another speaker is there now");
        assert_eq!(confirm_kept(&FakeNet::new(vec![]), &kept, Duration::from_secs(1)), None, "nothing answers");
        let t = Instant::now();
        assert_eq!(confirm_kept(&Hangs, &kept, Duration::from_millis(200)), None);
        assert!(t.elapsed() < Duration::from_millis(800));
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
        assert!(e.contains("no Sonos speaker answered at 192.0.2.99") && e.contains("try again") && e.contains("firewall") && e.contains("Local Network") == cfg!(target_os = "macos"), "{e}");
        assert!(!e.contains("connection refused"), "no raw socket error: {e}");
    }

    #[test]
    fn the_local_network_setting_is_named_on_a_mac_only() {
        let why: Box<dyn std::error::Error> = "timed out".into();
        let (mac, other) = (no_answer_on("192.0.2.99", &*why, true), no_answer_on("192.0.2.99", &*why, false));
        assert!(mac.contains("no Sonos speaker answered at 192.0.2.99") && mac.contains("System Settings > Privacy & Security > Local Network") && mac.contains("firewall"), "{mac}");
        assert!(other.contains("no Sonos speaker answered at 192.0.2.99") && other.contains("firewall"), "{other}");
        assert!(!other.contains("Local Network") && !other.contains("Mac"), "{other}");
        let not: Box<dyn std::error::Error> = Box::new(NotASpeaker("x".into()));
        assert!(!no_answer_on("192.0.2.99", &*not, true).contains("Local Network"), "an address that answered needs no network setting");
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
