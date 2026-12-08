//! Looking for speakers on a phone. A phone needs three things a computer does not: a multicast lock (without it
//! Android drops the answers to a search to save battery), a second way to look (the speakers also announce
//! themselves as a "_sonos._tcp" service, which Android can browse), and a reason when nothing is found
//! (not on Wi-Fi, a VPN, a guest network). The phone's side is the [Phone] port; the Android build registers one
//! with [install]. On a computer none is registered and none of this does anything.

use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use super::upnp_off::{is_off, UpnpOff};
use crate::domain::Player;
use crate::i18n::msg;
use crate::R;

/// How long the phone gets to browse for the speakers' own announcements.
const SERVICE_WAIT: Duration = Duration::from_secs(3);
/// The most addresses from that browse we ask about the rooms: a real home has a handful.
const MAX_SERVICE_ADDRESSES: usize = 4;

/// What the phone is connected to, as far as it can tell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// The phone could not say.
    Unknown,
    /// On Wi-Fi.
    Wifi,
    /// On Wi-Fi, with a VPN on.
    Vpn,
    /// Wi-Fi is on but the phone is not joined to a network (mobile data only, or nothing).
    NoWifi,
    /// Wi-Fi is switched off.
    WifiOff,
    /// On Wi-Fi, but Android (17 and newer) keeps the app off the home network until the person allows it.
    NoLocalNetwork,
}

impl Link {
    /// The number Java gives (Finder.link in the Android project, LinkKind.java): 1 Wi-Fi, 2 Wi-Fi with a VPN, 3 not
    /// joined to Wi-Fi, 4 Wi-Fi switched off, 5 not allowed on the home network. Anything else is not known.
    pub fn from_code(code: i32) -> Link {
        match code {
            1 => Link::Wifi,
            2 => Link::Vpn,
            3 => Link::NoWifi,
            4 => Link::WifiOff,
            5 => Link::NoLocalNetwork,
            _ => Link::Unknown,
        }
    }
}

/// The parts of the phone a search needs. The Android build implements this over Java; tests use a fake.
pub trait Phone: Send + Sync {
    /// Take Android's multicast lock. The caller keeps count: this is called on the first holder only.
    fn hold_multicast(&self);
    /// Let the lock go. Called when the last holder is done, and again when the window is closed.
    fn release_multicast(&self);
    /// The addresses of the speakers that announce themselves as "_sonos._tcp", after looking for at most
    /// `wait`. A sub or a surround speaker answers too. Fails when the phone can't browse.
    fn service_addresses(&self, wait: Duration) -> R<Vec<String>>;
    /// What the phone is connected to.
    fn link(&self) -> Link;
    /// The window has a speaker now (picked, or found again): the address, and the speaker's unit id. The phone may start
    /// its own help for it (the media notification). Nothing by default.
    fn speaker_chosen(&self, _address: &str, _unit: &str) {}
    /// Called at the start of every search, before anything is held, on the thread that runs the search. The phone may make it
    /// wait here for something the person must answer first (the question about the home network on Android 17 and newer).
    /// It may take minutes, so [Platform] never holds its own lock while it waits. Nothing by default.
    fn before_search(&self) {}
}

/// A [Phone] and the count of searches that hold its lock.
pub struct Platform {
    phone: Arc<dyn Phone>,
    held: Mutex<Held>,
}

#[derive(Default)]
struct Held {
    /// How many searches hold the lock now.
    searches: usize,
    /// Counts the times everything was let go at once (the window closed). A guard from before that does nothing.
    round: u64,
}

/// The lock, held for as long as this lives. Dropping it lets the lock go when it was the last one, also when
/// the thread that holds it panics.
pub struct Guard<'a> {
    held: Option<(&'a Platform, u64)>,
}

impl Platform {
    pub fn new(phone: Arc<dyn Phone>) -> Platform {
        Platform { phone, held: Mutex::new(Held::default()) }
    }

    /// Take the lock for one search. Searches that overlap share it: the first takes it, the last lets it go.
    pub fn hold(&self) -> Guard<'_> {
        // Waits here, outside the lock: another search, a guard dropping and `release_all` (the window closing) never queue behind it.
        // The thread that waits is the caller's: the window's searches run on a thread of their own (`search` in ui/gui), never the UI thread.
        self.phone.before_search();
        let mut h = self.held.lock().unwrap_or_else(|e| e.into_inner());
        h.searches += 1;
        if h.searches == 1 {
            self.phone.hold_multicast();
        }
        Guard { held: Some((self, h.round)) }
    }

    /// Let the lock go now, whoever still holds it: the window is closed (or the process is about to end, which
    /// does not run any drop). Searches still running carry on without it, and their guards do nothing later.
    pub fn release_all(&self) {
        let mut h = self.held.lock().unwrap_or_else(|e| e.into_inner());
        h.round += 1;
        h.searches = 0;
        self.phone.release_multicast();
    }

    pub fn link(&self) -> Link {
        self.phone.link()
    }
}

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        let Some((platform, round)) = self.held.take() else { return };
        let mut h = platform.held.lock().unwrap_or_else(|e| e.into_inner());
        // a window closed since this search began: everything was let go then
        if h.round != round || h.searches == 0 {
            return;
        }
        h.searches -= 1;
        if h.searches == 0 {
            platform.phone.release_multicast();
        }
    }
}

static PLATFORM: OnceLock<Platform> = OnceLock::new();

/// The Android build calls this once, as the window starts. Later calls change nothing.
pub fn install(phone: Arc<dyn Phone>) {
    let _ = PLATFORM.set(Platform::new(phone));
}

/// The phone this runs on, when there is one.
pub fn platform() -> Option<&'static Platform> {
    PLATFORM.get()
}

/// The window has a speaker: tell the phone, which may start its media notification for it. Does nothing on a computer.
pub fn speaker_chosen(p: &Player) {
    if let Some(platform) = platform() {
        platform.phone.speaker_chosen(&p.address, &p.uuid);
    }
}

/// The window is closed: let the multicast lock go. Does nothing on a computer.
pub fn release_all() {
    if let Some(p) = platform() {
        p.release_all();
    }
}

/// A search for speakers. `ssdp` is the usual search (it returns every room, or nothing). On a phone it runs with
/// the multicast lock held, and when it finds nothing the phone's own announcements are tried: `house` gives every
/// room of the house from one speaker's address, and may refuse an address (it must refuse one that is not on this
/// network). A speaker that is found but has UPnP switched off is an error whichever way it was found.
pub fn search(
    platform: Option<&Platform>,
    ssdp: impl FnOnce() -> R<Vec<Player>>,
    house: impl Fn(&str) -> R<Vec<Player>>,
) -> R<Vec<Player>> {
    let Some(platform) = platform else { return ssdp() };
    let _lock = platform.hold();
    let first = ssdp();
    match &first {
        Ok(rooms) if !rooms.is_empty() => return first,
        Err(e) if is_off(&**e) => return first,
        _ => {}
    }
    match from_services(platform, house) {
        Ok(rooms) if !rooms.is_empty() => Ok(rooms),
        Err(e) if is_off(&*e) => Err(e),
        // nothing either way: what the first search said stands (the rooms are empty, or it could not start)
        _ => first,
    }
}

/// The rooms of the house from the speakers the phone sees announcing themselves. Only rooms the house layout
/// lists count, so a sub or a surround speaker that answers is never a room of its own.
fn from_services(platform: &Platform, house: impl Fn(&str) -> R<Vec<Player>>) -> R<Vec<Player>> {
    let announced = platform.phone.service_addresses(SERVICE_WAIT)?;
    let mut off = false;
    for address in candidates(&announced) {
        match house(&address) {
            Ok(rooms) if !rooms.is_empty() => return Ok(rooms),
            Err(e) => off |= is_off(&*e),
            Ok(_) => {}
        }
    }
    if off {
        return Err(Box::new(UpnpOff));
    }
    Ok(Vec::new())
}

/// The addresses to ask about the rooms: no blanks, no repeats, at most a few.
pub fn candidates(announced: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for a in announced.iter().map(|a| a.trim()).filter(|a| !a.is_empty()) {
        if out.len() < MAX_SERVICE_ADDRESSES && !out.iter().any(|o| o == a) {
            out.push(a.to_string());
        }
    }
    out
}

/// What to tell someone when nothing was found on a phone: the likeliest cause first. None on a computer, where
/// the usual message applies.
pub fn nothing_found_text() -> Option<String> {
    platform().map(|p| why_nothing(p.link()))
}

/// The message for a search that found nothing, by what the phone is connected to. The Wi-Fi and the VPN are
/// known; a guest network or a router that keeps devices apart is a guess, so it is worded as one.
pub fn why_nothing(link: Link) -> String {
    match link {
        Link::WifiOff => msg!("find-phone-wifi-off"),
        Link::NoWifi => msg!("find-phone-no-wifi"),
        Link::NoLocalNetwork => msg!("find-phone-no-local-network"),
        Link::Vpn => msg!("find-phone-vpn"),
        Link::Wifi => msg!("find-phone-none"),
        Link::Unknown => msg!("find-phone-unknown"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::channel;

    /// A phone that counts what it is asked, and says what it was told to.
    struct FakePhone {
        held: AtomicUsize,
        released: AtomicUsize,
        announced: Mutex<R<Vec<String>>>,
        link: Link,
    }

    impl FakePhone {
        fn new(announced: Vec<&str>) -> Arc<FakePhone> {
            Arc::new(FakePhone { held: AtomicUsize::new(0), released: AtomicUsize::new(0), announced: Mutex::new(Ok(announced.into_iter().map(String::from).collect())), link: Link::Wifi })
        }
        fn counts(&self) -> (usize, usize) {
            (self.held.load(Ordering::SeqCst), self.released.load(Ordering::SeqCst))
        }
    }

    impl Phone for FakePhone {
        fn hold_multicast(&self) {
            self.held.fetch_add(1, Ordering::SeqCst);
        }
        fn release_multicast(&self) {
            self.released.fetch_add(1, Ordering::SeqCst);
        }
        fn service_addresses(&self, _wait: Duration) -> R<Vec<String>> {
            match &*self.announced.lock().unwrap() {
                Ok(v) => Ok(v.clone()),
                Err(e) => Err(e.to_string().into()),
            }
        }
        fn link(&self) -> Link {
            self.link
        }
    }

    fn room(name: &str, ip: &str) -> Player {
        Player { address: ip.into(), uuid: format!("RINCON_{name}"), room: name.into() }
    }

    fn no_house(_: &str) -> R<Vec<Player>> {
        Err("no layout".into())
    }

    /// A phone that makes a search wait in `before_search` until the test lets it go.
    struct WaitingPhone {
        inner: Arc<FakePhone>,
        waiting: std::sync::mpsc::Sender<()>,
        go: Mutex<std::sync::mpsc::Receiver<()>>,
    }

    impl Phone for WaitingPhone {
        fn hold_multicast(&self) {
            self.inner.hold_multicast();
        }
        fn release_multicast(&self) {
            self.inner.release_multicast();
        }
        fn service_addresses(&self, wait: Duration) -> R<Vec<String>> {
            self.inner.service_addresses(wait)
        }
        fn link(&self) -> Link {
            self.inner.link()
        }
        fn before_search(&self) {
            self.waiting.send(()).unwrap();
            let _ = self.go.lock().unwrap().recv();
        }
    }

    #[test]
    fn a_search_that_waits_for_the_phone_does_not_block_the_others_or_the_window_closing() {
        let (waiting_tx, waiting_rx) = channel();
        let (go_tx, go_rx) = channel();
        let inner = FakePhone::new(vec![]);
        let platform = Platform::new(Arc::new(WaitingPhone { inner: inner.clone(), waiting: waiting_tx, go: Mutex::new(go_rx) }));
        std::thread::scope(|s| {
            let waiter = s.spawn(|| drop(platform.hold()));
            waiting_rx.recv().unwrap();
            // the first search is waiting for the person: nothing else queues behind it
            platform.release_all();
            assert_eq!(inner.counts(), (0, 1), "the window closing let go at once, and the waiting search has taken nothing yet");
            go_tx.send(()).unwrap();
            waiter.join().unwrap();
        });
        // the search that waited then took the lock and let it go
        assert_eq!(inner.counts(), (1, 2));
    }

    #[test]
    fn the_lock_is_let_go_when_the_search_finds_rooms() {
        let phone = FakePhone::new(vec![]);
        let platform = Platform::new(phone.clone());
        let found = search(Some(&platform), || Ok(vec![room("Den", "192.168.1.5")]), no_house).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(phone.counts(), (1, 1), "taken once, let go once");
    }

    #[test]
    fn the_lock_is_let_go_when_the_search_finds_nothing() {
        let phone = FakePhone::new(vec![]);
        let platform = Platform::new(phone.clone());
        assert!(search(Some(&platform), || Ok(vec![]), no_house).unwrap().is_empty());
        assert_eq!(phone.counts(), (1, 1));
    }

    #[test]
    fn the_lock_is_let_go_when_the_search_fails() {
        let phone = FakePhone::new(vec![]);
        let platform = Platform::new(phone.clone());
        let e = search(Some(&platform), || Err("couldn't start".into()), no_house).unwrap_err();
        assert_eq!(e.to_string(), "couldn't start", "what the first search said stands when nothing else answers");
        assert_eq!(phone.counts(), (1, 1));
    }

    #[test]
    fn the_lock_is_let_go_when_the_search_panics() {
        let phone = FakePhone::new(vec![]);
        let platform = Arc::new(Platform::new(phone.clone()));
        let on = platform.clone();
        let done = std::thread::spawn(move || {
            let _ = search(Some(&on), || -> R<Vec<Player>> { panic!("the search broke") }, no_house);
        })
        .join();
        assert!(done.is_err(), "the thread did panic");
        assert_eq!(phone.counts(), (1, 1), "the guard let go while the stack unwound");
        // and the next search starts clean
        search(Some(&platform), || Ok(vec![]), no_house).unwrap();
        assert_eq!(phone.counts(), (2, 2));
    }

    #[test]
    fn the_lock_is_let_go_when_the_other_way_to_look_fails() {
        let phone = FakePhone::new(vec![]);
        *phone.announced.lock().unwrap() = Err("can't browse".into());
        let platform = Platform::new(phone.clone());
        assert!(search(Some(&platform), || Ok(vec![]), no_house).unwrap().is_empty());
        assert_eq!(phone.counts(), (1, 1));
    }

    #[test]
    fn closing_the_window_in_the_middle_of_a_search_lets_go_once() {
        let phone = FakePhone::new(vec![]);
        let platform = Arc::new(Platform::new(phone.clone()));
        let (started_tx, started) = channel::<()>();
        let (go_on, go_on_rx) = channel::<()>();
        let on = platform.clone();
        let searching = std::thread::spawn(move || {
            search(Some(&on), || {
                started_tx.send(()).unwrap();
                go_on_rx.recv().unwrap();
                Ok(vec![room("Den", "192.168.1.5")])
            }, no_house)
        });
        started.recv().unwrap();
        assert_eq!(phone.counts(), (1, 0), "held while it searches");
        platform.release_all();
        assert_eq!(phone.counts(), (1, 1), "the window closed: let go at once");
        go_on.send(()).unwrap();
        assert_eq!(searching.join().unwrap().unwrap().len(), 1, "the search itself still finishes");
        assert_eq!(phone.counts(), (1, 1), "the search's own guard does not let go a second time");
        // a window that opens again (a new process in practice) can take it again
        search(Some(&platform), || Ok(vec![]), no_house).unwrap();
        assert_eq!(phone.counts(), (2, 2));
    }

    #[test]
    fn overlapping_searches_share_one_lock_and_the_last_lets_go() {
        let phone = FakePhone::new(vec![]);
        let platform = Platform::new(phone.clone());
        let first = platform.hold();
        let second = platform.hold();
        assert_eq!(phone.counts(), (1, 0), "taken once");
        drop(first);
        assert_eq!(phone.counts(), (1, 0), "still held by the other search");
        drop(second);
        assert_eq!(phone.counts(), (1, 1));
    }

    #[test]
    fn releasing_all_with_nothing_held_is_harmless() {
        let phone = FakePhone::new(vec![]);
        let platform = Platform::new(phone.clone());
        platform.release_all();
        platform.release_all();
        let g = platform.hold();
        drop(g);
        assert_eq!(phone.counts().0, 1);
        assert_eq!(phone.counts().1, 3, "letting go of a lock that is not held is the phone's to ignore");
    }

    #[test]
    fn a_computer_without_a_phone_just_searches() {
        let found = search(None, || Ok(vec![room("Den", "192.168.1.5")]), |_| panic!("no second way on a computer")).unwrap();
        assert_eq!(found.len(), 1);
        assert!(search(None, || Ok(vec![]), |_| panic!("no second way on a computer")).unwrap().is_empty());
        assert!(nothing_found_text().is_none(), "no phone is registered in these tests");
    }

    #[test]
    fn rooms_found_by_the_search_do_not_ask_the_other_way() {
        let phone = FakePhone::new(vec!["192.168.1.9"]);
        let platform = Platform::new(phone);
        let found = search(Some(&platform), || Ok(vec![room("Den", "192.168.1.5")]), |_| panic!("not needed")).unwrap();
        assert_eq!(found[0].room, "Den");
    }

    #[test]
    fn the_announcements_find_the_house_when_the_search_finds_nothing() {
        let phone = FakePhone::new(vec!["192.168.1.9"]);
        let platform = Platform::new(phone.clone());
        let house = |a: &str| {
            assert_eq!(a, "192.168.1.9");
            Ok(vec![room("Den", "192.168.1.5"), room("Kitchen", "192.168.1.6")])
        };
        let found = search(Some(&platform), || Ok(vec![]), house).unwrap();
        assert_eq!(found.iter().map(|p| p.room.as_str()).collect::<Vec<_>>(), ["Den", "Kitchen"], "one address gives the whole house");
        assert_eq!(phone.counts(), (1, 1));
    }

    #[test]
    fn a_sub_that_announces_itself_is_never_a_room() {
        // the sub (192.168.1.50) and the bar (192.168.1.49) both announce; the layout lists the bar's room only
        let phone = FakePhone::new(vec!["192.168.1.50", "192.168.1.49"]);
        let platform = Platform::new(phone);
        let house = |a: &str| match a {
            "192.168.1.50" => Err("no layout from here".into()),
            _ => Ok(vec![room("Living Room", "192.168.1.49")]),
        };
        let found = search(Some(&platform), || Ok(vec![]), house).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].address, "192.168.1.49");
        // and when only the sub answers and no layout comes back, nothing is listed: a sub is not a room
        let only_sub = Platform::new(FakePhone::new(vec!["192.168.1.50"]));
        assert!(search(Some(&only_sub), || Ok(vec![]), house).unwrap().is_empty());
    }

    #[test]
    fn upnp_off_is_said_whichever_way_the_speaker_was_found() {
        let platform = Platform::new(FakePhone::new(vec!["192.168.1.9"]));
        let off = || -> R<Vec<Player>> { Err(Box::new(UpnpOff)) };
        // found by the search: no second way is tried
        assert!(is_off(&*search(Some(&platform), off, |_| panic!("not needed")).unwrap_err()));
        // found by the announcements
        assert!(is_off(&*search(Some(&platform), || Ok(vec![]), |_| Err(Box::new(UpnpOff))).unwrap_err()));
    }

    #[test]
    fn the_second_way_asks_a_few_addresses_without_repeats() {
        let many: Vec<String> = (1..=9).map(|i| format!("192.168.1.{i}")).chain(["192.168.1.1".to_string(), "  ".to_string()]).collect();
        let c = candidates(&many);
        assert_eq!(c.len(), MAX_SERVICE_ADDRESSES);
        assert_eq!(c[0], "192.168.1.1");
        assert_eq!(candidates(&["192.168.1.2".into(), " 192.168.1.2 ".into(), "".into()]), ["192.168.1.2"]);
        assert!(candidates(&[]).is_empty());
    }

    #[test]
    fn the_numbers_java_gives_mean_what_java_says() {
        // the same numbers as LinkKind.java
        assert_eq!([0, 1, 2, 3, 4, 5].map(Link::from_code), [Link::Unknown, Link::Wifi, Link::Vpn, Link::NoWifi, Link::WifiOff, Link::NoLocalNetwork]);
        assert_eq!((Link::from_code(-1), Link::from_code(6), Link::from_code(i32::MAX)), (Link::Unknown, Link::Unknown, Link::Unknown));
    }

    #[test]
    fn each_cause_has_its_own_words() {
        let all = [Link::WifiOff, Link::NoWifi, Link::Vpn, Link::Wifi, Link::NoLocalNetwork].map(why_nothing);
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert_ne!(a, b);
            }
        }
        assert!(all[0].contains("Wi-Fi is switched off"), "{}", all[0]);
        assert!(all[1].contains("not on Wi-Fi"), "{}", all[1]);
        assert!(all[2].contains("VPN"), "{}", all[2]);
        assert!(all[3].contains("might") && all[3].contains("guest network") && all[3].contains("address"), "a guess is worded as one: {}", all[3]);
        assert!(all[4].contains("local network") && all[4].contains("allow"), "{}", all[4]);
        assert!(!all[4].contains("VPN") && !all[4].contains("guest network"), "the permission is the cause, not a guess: {}", all[4]);
        let unknown = why_nothing(Link::Unknown);
        assert_ne!(unknown, all[3]);
        assert!(!unknown.contains("on this Wi-Fi"), "the phone could not say it is on Wi-Fi: {unknown}");
        assert!(unknown.contains("might") && unknown.contains("address") && unknown.contains("try again"), "{unknown}");
        for text in &all {
            assert!(text.contains("try again") || text.contains("Try again"), "an error says what to do next: {text}");
        }
    }
}
