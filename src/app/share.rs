//! Share a profile as a text and take one in (#146). Nothing here changes the speaker: an imported profile is
//! saved like any other, and applying it later skips what the room doesn't have.

use std::time::Duration;

use super::connect::confirm_kept;
use super::ports::{Network, Speaker, Store};
use crate::domain::share::{self, is_shared};
use crate::domain::{Player, Setting, Sound};
use crate::i18n::msg;
use crate::R;

/// The text for a built-in or saved profile. It needs no speaker.
pub fn export(store: &dyn Store, name: &str) -> R<String> {
    let sound = super::control::profile_sound(store, name)?;
    if !sound.iter().any(|(s, _)| is_shared(*s)) {
        return Err(msg!("share-nothing-to-share", name = name).into());
    }
    Ok(share::encode(name, &sound))
}

/// How long an import waits for the room it compares with.
pub const ROOM_WAIT: Duration = Duration::from_secs(2);

/// The room to say "what is left out" for: the one asked for, or last time's, if it still answers at its old
/// address within `within`. It never searches the network. None when there is no such room or it doesn't answer.
pub fn room_to_compare(net: &dyn Network, store: &dyn Store, wanted: Option<&str>, within: Duration) -> Option<Player> {
    let wanted = wanted.map(str::trim).filter(|w| !w.is_empty());
    let kept = match wanted {
        Some(w) => store.remembered_house().into_iter().chain(store.remembered()).find(|p| p.room.eq_ignore_ascii_case(w) || p.uuid == w || p.address == w),
        None => store.remembered(),
    }?;
    confirm_kept(net, &kept, within)
}

/// Read a shared text and save it as a profile, under `name` or the name it came with. Never replaces a profile
/// you already have. The answer says what it sets and, when the room can be read, what this room doesn't have;
/// without a room it says the room couldn't be checked.
pub fn import(sp: Option<&dyn Speaker>, store: &dyn Store, text: &str, name: Option<&str>) -> R<String> {
    let shared = share::decode(text)?;
    let name = match name.map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) => {
            crate::domain::profile::check_name(n)?;
            n.to_string()
        }
        None => shared.name.clone().ok_or_else(|| msg!("share-needs-name"))?,
    };
    if store.load_profile(&name)?.is_some() {
        return Err(msg!("share-name-taken", name = name.as_str()).into());
    }
    let split = split_by_room(sp, &shared.sound);
    store.save_profile(&name, &shared.sound)?;
    let Some((fits, skipped)) = split else {
        let sets = shared.sound.iter().map(|(s, v)| format!("{} {}", s.name(), v.shown())).collect::<Vec<_>>().join(", ");
        return Ok(msg!("share-imported-unchecked", name = name.as_str(), sets = sets));
    };
    let list = |sound: Vec<Setting>| sound.iter().map(|s| s.name()).collect::<Vec<_>>().join(", ");
    let sets = fits.iter().map(|(s, v)| format!("{} {}", s.name(), v.shown())).collect::<Vec<_>>().join(", ");
    Ok(if fits.is_empty() && !skipped.is_empty() {
        msg!("share-imported-nothing", name = name.as_str())
    } else if skipped.is_empty() {
        msg!("share-imported", name = name.as_str(), sets = sets)
    } else {
        msg!("share-imported-skipped", name = name.as_str(), sets = sets, skipped = list(skipped))
    })
}

/// What this room takes from the profile and what it doesn't have. None when there is no room, or it can't be read.
fn split_by_room(sp: Option<&dyn Speaker>, sound: &Sound) -> Option<(Sound, Vec<Setting>)> {
    let st = sp?.read().ok()?;
    let (fits, left): (Sound, Sound) = sound.iter().partition(|(s, _)| st.supports(*s));
    Some((fits, left.into_iter().map(|(s, _)| s).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeSpeaker, MemStore};
    use crate::domain::{profile, Value};

    fn mine(store: &MemStore) {
        store.save_profile("evening", &vec![(Setting::Sub, Value::Level(4)), (Setting::Bass, Value::Level(2)), (Setting::Volume, Value::Level(60)), (Setting::Lock, Value::On(true))]).unwrap();
    }

    struct Hangs;
    impl Network for Hangs {
        fn find(&self) -> crate::R<Vec<Player>> {
            panic!("an import must not search the network")
        }
        fn resolve(&self, _: &str) -> crate::R<Player> {
            Err("no answer".into())
        }
        fn house_within(&self, _: &str, within: Duration) -> crate::R<Vec<Player>> {
            std::thread::sleep(within);
            Err("no answer".into())
        }
    }

    #[test]
    fn no_remembered_room_means_no_waiting_and_no_search() {
        let t = std::time::Instant::now();
        assert!(room_to_compare(&Hangs, &MemStore::default(), None, ROOM_WAIT).is_none());
        assert!(room_to_compare(&Hangs, &MemStore::default(), Some("Den"), ROOM_WAIT).is_none());
        assert!(t.elapsed() < Duration::from_millis(200), "{:?}", t.elapsed());
    }

    #[test]
    fn a_remembered_room_that_does_not_answer_is_given_up_on_within_the_wait() {
        let store = MemStore::default();
        store.remember(&Player::new("192.0.2.10", "A", "Den"));
        let t = std::time::Instant::now();
        assert!(room_to_compare(&Hangs, &store, None, Duration::from_millis(200)).is_none());
        assert!(t.elapsed() < Duration::from_millis(800), "{:?}", t.elapsed());
    }

    #[test]
    fn the_room_asked_for_or_last_time_s_is_used_when_it_answers() {
        let (den, garage) = (Player::new("192.0.2.10", "A", "Den"), Player::new("192.0.2.11", "B", "Garage"));
        let net = crate::app::fakes::FakeNet::new(vec![den.clone(), garage.clone()]);
        let store = MemStore::default();
        store.remember(&den);
        store.remember_house(&[den.clone(), garage.clone()]);
        assert_eq!(room_to_compare(&net, &store, None, ROOM_WAIT), Some(den));
        assert_eq!(room_to_compare(&net, &store, Some("garage"), ROOM_WAIT), Some(garage));
        assert_eq!(room_to_compare(&net, &store, Some("Attic"), ROOM_WAIT), None);
    }

    #[test]
    fn without_a_room_the_profile_is_saved_and_the_answer_says_it_was_not_checked() {
        let (a, b) = (MemStore::default(), MemStore::default());
        mine(&a);
        let said = import(None, &b, &export(&a, "evening").unwrap(), None).unwrap();
        assert!(said.contains("couldn't be checked") && said.contains("sub 4") && !said.contains("Left out"), "{said}");
        assert_eq!(b.load_profile("evening").unwrap().unwrap().len(), 2);
    }

    #[test]
    fn a_profile_goes_from_one_computer_to_another() {
        let (a, b) = (MemStore::default(), MemStore::default());
        mine(&a);
        let text = export(&a, "evening").unwrap();
        let said = import(Some(&FakeSpeaker::new()), &b, &text, None).unwrap();
        assert!(said.contains("Saved 'evening'") && said.contains("sub 4") && said.contains("bass 2"), "{said}");
        // what is saved is the sound only: no volume, no lock
        assert_eq!(b.load_profile("evening").unwrap(), Some(vec![(Setting::Sub, Value::Level(4)), (Setting::Bass, Value::Level(2))]));
    }

    #[test]
    fn a_built_in_profile_can_be_shared_under_another_name() {
        let store = MemStore::default();
        let text = export(&store, "film").unwrap();
        assert!(import(None, &store, &text, None).unwrap_err().to_string().contains("--name"));
        import(None, &store, &text, Some("my film")).unwrap();
        assert_eq!(store.load_profile("my film").unwrap().unwrap(), profile::built_in("film").unwrap());
    }

    #[test]
    fn what_the_room_does_not_have_is_skipped_and_said() {
        let (a, b) = (MemStore::default(), MemStore::default());
        mine(&a);
        let text = export(&a, "evening").unwrap();
        let said = import(Some(&FakeSpeaker::new().without_surrounds_or_sub()), &b, &text, None).unwrap();
        assert!(said.contains("bass 2") && !said.contains("sub 4") && said.contains("Left out") && said.contains("sub."), "{said}");
        // the profile keeps every setting: another room can use the rest
        assert_eq!(b.load_profile("evening").unwrap().unwrap().len(), 2);
    }

    #[test]
    fn a_room_with_none_of_them_says_so() {
        let (a, b) = (MemStore::default(), MemStore::default());
        a.save_profile("sub only", &vec![(Setting::Sub, Value::Level(4))]).unwrap();
        let text = export(&a, "sub only").unwrap();
        let said = import(Some(&FakeSpeaker::new().without_surrounds_or_sub()), &b, &text, None).unwrap();
        assert!(said.contains("none of its settings"), "{said}");
    }

    #[test]
    fn a_damaged_text_saves_nothing_and_says_what_to_do() {
        let (a, b) = (MemStore::default(), MemStore::default());
        mine(&a);
        let text = export(&a, "evening").unwrap();
        for bad in [&text[..text.len() - 3], "sonostune1:", "just some words"] {
            let e = import(None, &b, bad, None).unwrap_err().to_string();
            assert!(e.contains("copy") || e.contains("again"), "{e}");
        }
        assert!(b.saved_profiles().is_empty());
    }

    #[test]
    fn it_never_replaces_a_profile_you_have_and_refuses_a_bad_name() {
        let a = MemStore::default();
        mine(&a);
        let text = export(&a, "evening").unwrap();
        let e = import(None, &a, &text, None).unwrap_err().to_string();
        assert!(e.contains("already have"), "{e}");
        assert_eq!(a.load_profile("evening").unwrap().unwrap().len(), 4, "untouched");
        assert!(import(None, &a, &text, Some("../x")).is_err());
        assert!(import(None, &a, &text, Some("film")).is_err());
        assert_eq!(a.saved_profiles(), vec!["evening".to_string()]);
    }

    #[test]
    fn an_unknown_profile_has_nothing_to_export() {
        assert!(export(&MemStore::default(), "nope").is_err());
        let store = MemStore::default();
        store.save_profile("quiet", &vec![(Setting::Volume, Value::Level(10))]).unwrap();
        assert!(export(&store, "quiet").unwrap_err().to_string().contains("nothing"));
    }

    #[test]
    fn importing_never_touches_the_speaker() {
        let (a, b) = (MemStore::default(), MemStore::default());
        mine(&a);
        let sp = FakeSpeaker::new();
        let before = sp.state().clone();
        import(Some(&sp), &b, &export(&a, "evening").unwrap(), None).unwrap();
        assert_eq!(format!("{:?}", sp.state()), format!("{before:?}"));
        assert!(b.load_undo(&sp.player().uuid).unwrap().is_none());
    }
}
