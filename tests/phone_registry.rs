//! The phone's side, registered the way the Android build does it. The registry holds one phone for the whole
//! process, so this is its own test program, and one test, in order.
//! Nothing here searches a network.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sonostune::adapters::store::FileStore;
use sonostune::app::coded::{code_of, Code};
use sonostune::app::connect::{connect, not_found_text};
use sonostune::app::find::{install, platform, release_all, why_nothing, Link, Phone};
use sonostune::app::ports::Network;
use sonostune::domain::Player;
use sonostune::R;

struct Phone1 {
    link: Mutex<Link>,
    held: AtomicUsize,
    released: AtomicUsize,
    chosen: Mutex<Vec<(String, String)>>,
}

static PHONE: Mutex<Option<Arc<Phone1>>> = Mutex::new(None);

impl Phone for Phone1 {
    fn hold_multicast(&self) {
        self.held.fetch_add(1, Ordering::SeqCst);
    }
    fn release_multicast(&self) {
        self.released.fetch_add(1, Ordering::SeqCst);
    }
    fn service_addresses(&self, _: Duration) -> R<Vec<String>> {
        Ok(vec![])
    }
    fn link(&self) -> Link {
        *self.link.lock().unwrap()
    }
    fn speaker_chosen(&self, address: &str, unit: &str) {
        self.chosen.lock().unwrap().push((address.to_string(), unit.to_string()));
    }
}

/// A network where nothing answers.
struct Silence;
impl Network for Silence {
    fn find(&self) -> R<Vec<Player>> {
        Ok(vec![])
    }
    fn resolve(&self, _: &str) -> R<Player> {
        Err("connection refused".into())
    }
}

#[test]
fn a_search_on_a_phone_that_finds_nothing_says_why_and_the_window_closing_lets_the_lock_go() {
    let phone = Arc::new(Phone1 { link: Mutex::new(Link::Wifi), held: AtomicUsize::new(0), released: AtomicUsize::new(0), chosen: Mutex::default() });
    *PHONE.lock().unwrap() = Some(phone.clone());
    assert!(platform().is_none() && sonostune::app::find::nothing_found_text().is_none(), "a computer before the phone is registered");
    assert!(!not_found_text().contains("guest network, or your router"), "the computer's own checklist");
    install(phone.clone());
    // a second registration changes nothing
    install(Arc::new(Phone1 { link: Mutex::new(Link::Vpn), held: AtomicUsize::new(0), released: AtomicUsize::new(0), chosen: Mutex::default() }));

    let dir = std::env::temp_dir().join(format!("sonostune-phone-{}", std::process::id()));
    let store = FileStore::at(dir.clone());
    for link in [Link::WifiOff, Link::NoWifi, Link::Vpn, Link::Wifi, Link::NoLocalNetwork, Link::Unknown] {
        *phone.link.lock().unwrap() = link;
        let e = connect(&Silence, &store, None).unwrap_err();
        assert_eq!(code_of(&*e), Code::NoSpeaker, "{link:?}");
        assert_eq!(e.to_string(), why_nothing(link), "{link:?}");
        assert_eq!(not_found_text(), why_nothing(link));
        assert_eq!(link == Link::Wifi, why_nothing(link).contains("on this Wi-Fi"), "only a phone known to be on Wi-Fi says so");
    }
    assert!(not_found_text().contains("might"), "the guess says might");

    // the window closes while a search holds the lock: let go at once, and the search's own guard adds nothing
    let held_before = phone.held.load(Ordering::SeqCst);
    let released_before = phone.released.load(Ordering::SeqCst);
    let guard = platform().unwrap().hold();
    assert_eq!(phone.held.load(Ordering::SeqCst), held_before + 1);
    release_all();
    assert_eq!(phone.released.load(Ordering::SeqCst), released_before + 1);
    drop(guard);
    assert_eq!(phone.released.load(Ordering::SeqCst), released_before + 1);
    let _ = std::fs::remove_dir_all(dir);

    // the window has a speaker: the phone hears which one, so it can start its media notification for it
    let den = Player { address: "192.168.1.20".into(), uuid: "RINCON_DEN".into(), room: "Den".into() };
    sonostune::app::find::speaker_chosen(&den);
    assert_eq!(*phone.chosen.lock().unwrap(), [("192.168.1.20".to_string(), "RINCON_DEN".to_string())]);
}
