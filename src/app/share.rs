//! Share a profile as a text and take one in (#146). Nothing here changes the speaker: an imported profile is
//! saved like any other, and applying it later skips what the room doesn't have.

use std::time::Duration;

use super::connect::confirm_kept;
use super::ports::{Network, Speaker, Store};
use crate::domain::qr::Code;
use crate::domain::share::{self, is_shared};
use crate::domain::shell;
use crate::domain::{Player, Sound, State};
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

/// What the link in a code starts with. The scheme and the host are ours: the phone hands such a link to sonostune, which asks before it saves.
pub const LINK_PREFIX: &str = "sonostune://import?p=";

/// The link a code holds: the shared text after [LINK_PREFIX]. The text only has letters, digits and `:`, `.`, `-`, `_`, so it needs no escaping.
pub fn link(text: &str) -> String {
    format!("{LINK_PREFIX}{text}")
}

/// The shared text inside a link made by [link], or None when it is not one. Strict: the one part, nothing but the characters
/// a shared text is made of (so no second part, no fragment, no escapes), and not longer than a shared text may be. Whether the text
/// itself is a good profile is [share::decode]'s to say.
pub fn text_of_link(link: &str) -> Option<&str> {
    let text = link.trim().strip_prefix(LINK_PREFIX)?;
    let ok = !text.is_empty() && text.len() <= share::MAX_LEN && text.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b':' | b'.' | b'-' | b'_'));
    ok.then_some(text)
}

/// A profile as text and as a code a phone can scan (#213). The code holds a link that opens sonostune on the phone. It needs no speaker.
pub struct Shared {
    pub text: String,
    pub code: Code,
}

pub fn export_code(store: &dyn Store, name: &str) -> R<Shared> {
    let text = export(store, name)?;
    let code = Code::of(&link(&text))?;
    Ok(Shared { text, code })
}

/// How long an import waits for the room it compares with, the read included.
pub const ROOM_WAIT: Duration = Duration::from_secs(2);

/// Which room an import compares with, before it is read.
#[derive(Debug, PartialEq)]
pub enum Lookup {
    /// Still answering at its old address.
    Found(Player),
    /// `--room` named a room that was never kept.
    NoRoomCalled(String),
    /// No room kept, or the kept one doesn't answer.
    Unchecked,
}

/// The room to say "what is left out" for: the one asked for, or last time's, if it still answers at its old
/// address within `within`. It never searches the network.
pub fn room_to_compare(net: &dyn Network, store: &dyn Store, wanted: Option<&str>, within: Duration) -> Lookup {
    let wanted = wanted.map(str::trim).filter(|w| !w.is_empty());
    let kept = match wanted {
        Some(w) => match store.remembered_house().into_iter().chain(store.remembered()).find(|p| p.room.eq_ignore_ascii_case(w) || p.uuid == w || p.address == w) {
            Some(p) => p,
            None => return Lookup::NoRoomCalled(w.to_string()),
        },
        None => match store.remembered() {
            Some(p) => p,
            None => return Lookup::Unchecked,
        },
    };
    confirm_kept(net, &kept, within).map_or(Lookup::Unchecked, Lookup::Found)
}

impl Lookup {
    /// Read the room that was found; a room that can't be read counts as not checked.
    pub fn room(self, read: impl FnOnce(Player) -> Option<State>) -> Room {
        match self {
            Lookup::Found(p) => read(p).map_or(Room::Unchecked, |st| Room::Seen(Box::new(st))),
            Lookup::NoRoomCalled(w) => Room::NoRoomCalled(w),
            Lookup::Unchecked => Room::Unchecked,
        }
    }
}

/// What an import knows about the room.
pub enum Room {
    Seen(Box<State>),
    Unchecked,
    NoRoomCalled(String),
}

/// Run `f` and give up on it after `limit`: None. The work is left to end by itself, so only use it for a short
/// command that is about to finish anyway.
pub fn within<T: Send + 'static>(limit: Duration, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(limit).ok()
}

/// A shared text that was read and passed every check, not yet saved.
pub struct Ready {
    name: String,
    sound: Sound,
}

/// Read a shared text and settle its name, before anything asks the network about a room. A damaged text, a bad
/// name or a name you already have stops here. Never replaces a profile you already have.
pub fn prepare(store: &dyn Store, text: &str, name: Option<&str>) -> R<Ready> {
    prepare_with(store, text, name, false)
}

/// [prepare], and `over` lets the name be one of the four built-in profiles: the text then becomes the person's own version of it. Only for a
/// caller that has asked first, because it replaces the sound that profile has now. Any other name that is taken is still refused.
fn prepare_with(store: &dyn Store, text: &str, name: Option<&str>, over: bool) -> R<Ready> {
    // a link from a code works as well as the text in it
    let shared = share::decode(text_of_link(text).unwrap_or(text))?;
    let name = match name.map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) if over && crate::domain::profile::built_in_key(n).is_some() => crate::domain::profile::built_in_key(n).unwrap_or_default().to_string(),
        Some(n) => {
            crate::domain::profile::check_new_name(n)?;
            n.to_string()
        }
        // a text named after one of the four needs the person's say-so, which only [import_over] has: here it needs another name
        None => shared.name.clone().filter(|n| over || crate::domain::profile::built_in_key(n).is_none()).ok_or_else(|| msg!("share-needs-name"))?,
    };
    if !(over && crate::domain::profile::built_in_key(&name).is_some()) && store.load_profile(&name)?.is_some() {
        return Err(msg!("share-name-taken", name = name.as_str()).into());
    }
    Ok(Ready { name, sound: shared.sound })
}

/// The one of the four built-in profiles a shared text would become, so the window asks before it goes on: the name typed with it, or
/// when none was typed the name the text came with. None for any other name and for a text that can't be read (the import says why).
pub fn built_in_named(text: &str, typed: &str) -> Option<&'static str> {
    match typed.trim() {
        "" => share::decode(text_of_link(text).unwrap_or(text)).ok()?.name.and_then(|n| crate::domain::profile::built_in_key(&n)),
        n => crate::domain::profile::built_in_key(n),
    }
}

/// Save a prepared profile. The answer says what it sets and, when the room was read, what this room doesn't have.
pub fn finish(store: &dyn Store, ready: Ready, room: Room) -> R<String> {
    let Ready { name, sound } = ready;
    store.save_profile(&name, &sound)?;
    let command = shell::line("sonostune profile", &name, "", shell::quoted);
    let words = |s: &Sound| s.iter().map(|(s, v)| format!("{} {}", s.name(), v.shown())).collect::<Vec<_>>().join(", ");
    let st = match room {
        Room::Seen(st) => st,
        Room::Unchecked => return Ok(msg!("share-imported-unchecked", name = name.as_str(), sets = words(&sound), command = command)),
        Room::NoRoomCalled(w) => return Ok(msg!("share-imported-no-room", name = name.as_str(), room = w, sets = words(&sound), command = command)),
    };
    let (fits, skipped): (Sound, Sound) = sound.iter().partition(|(s, _)| st.supports(*s));
    let skipped = skipped.iter().map(|(s, _)| s.name()).collect::<Vec<_>>().join(", ");
    Ok(if fits.is_empty() && !skipped.is_empty() {
        msg!("share-imported-nothing", name = name.as_str())
    } else if skipped.is_empty() {
        msg!("share-imported", name = name.as_str(), sets = words(&fits), command = command)
    } else {
        msg!("share-imported-skipped", name = name.as_str(), sets = words(&fits), skipped = skipped, command = command)
    })
}

/// Read a shared text and save it. `look` finds out about the room and only runs once the text has passed.
pub fn import_with(store: &dyn Store, text: &str, name: Option<&str>, look: impl FnOnce() -> Room) -> R<String> {
    let ready = prepare(store, text, name)?;
    finish(store, ready, look())
}

/// Take a shared text in as the person's own version of one of the four built-in profiles (`name` is that profile). The window asks
/// first; this is what runs on a yes. A name that is not one of the four is [import]'s.
pub fn import_over(sp: Option<&dyn Speaker>, store: &dyn Store, text: &str, name: &str) -> R<String> {
    let ready = prepare_with(store, text, Some(name), true)?;
    finish(store, ready, sp.and_then(|sp| sp.read().ok()).map_or(Room::Unchecked, |st| Room::Seen(Box::new(st))))
}

/// The same with a room that is already connected (the window).
pub fn import(sp: Option<&dyn Speaker>, store: &dyn Store, text: &str, name: Option<&str>) -> R<String> {
    import_with(store, text, name, || sp.and_then(|sp| sp.read().ok()).map_or(Room::Unchecked, |st| Room::Seen(Box::new(st))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeSpeaker, MemStore};
    use crate::domain::{profile, Setting, Value};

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
    fn the_command_that_applies_an_imported_profile_can_be_pasted() {
        for (name, command) in [("evening", "sonostune profile evening".to_string()), ("late night", format!("sonostune profile {}", shell::shell_word("late night"))), ("-x", "sonostune profile -- -x".into())] {
            let ready = |store: &MemStore| prepare(store, &crate::domain::share::encode(name, &vec![(Setting::Bass, Value::Level(2)), (Setting::Sub, Value::Level(4))]), None).unwrap();
            let seen = |has_sub: bool| {
                let mut st = FakeSpeaker::new().read().unwrap();
                st.caps.sub = has_sub;
                Room::Seen(Box::new(st))
            };
            for room in [Room::Unchecked, Room::NoRoomCalled("Den".into()), seen(true), seen(false)] {
                let store = MemStore::default();
                let said = finish(&store, ready(&store), room).unwrap();
                assert!(said.contains(&command), "{command} in: {said}");
            }
        }
    }

    #[test]
    fn an_import_cannot_make_a_profile_named_like_a_windows_device() {
        let store = MemStore::default();
        let text = crate::domain::share::encode("aux", &vec![(Setting::Bass, Value::Level(2))]);
        assert!(prepare(&store, &text, None).is_err(), "the shared name is refused");
        let e = prepare(&store, &text, Some("nul")).err().unwrap().to_string();
        assert!(e.contains("Windows keeps"), "{e}");
        assert!(prepare(&store, &text, Some("auxiliary")).is_ok());
    }

    #[test]
    fn no_remembered_room_means_no_waiting_and_no_search() {
        let t = std::time::Instant::now();
        assert_eq!(room_to_compare(&Hangs, &MemStore::default(), None, ROOM_WAIT), Lookup::Unchecked);
        assert_eq!(room_to_compare(&Hangs, &MemStore::default(), Some("Den"), ROOM_WAIT), Lookup::NoRoomCalled("Den".into()));
        assert!(t.elapsed() < Duration::from_millis(200), "{:?}", t.elapsed());
    }

    #[test]
    fn a_remembered_room_that_does_not_answer_is_given_up_on_within_the_wait() {
        let store = MemStore::default();
        store.remember(&Player::new("192.0.2.10", "A", "Den"));
        let t = std::time::Instant::now();
        assert_eq!(room_to_compare(&Hangs, &store, None, Duration::from_millis(200)), Lookup::Unchecked);
        assert!(t.elapsed() < Duration::from_millis(800), "{:?}", t.elapsed());
    }

    #[test]
    fn the_room_asked_for_or_last_time_s_is_used_when_it_answers() {
        let (den, garage) = (Player::new("192.0.2.10", "A", "Den"), Player::new("192.0.2.11", "B", "Garage"));
        let net = crate::app::fakes::FakeNet::new(vec![den.clone(), garage.clone()]);
        let store = MemStore::default();
        store.remember(&den);
        store.remember_house(&[den.clone(), garage.clone()]);
        assert_eq!(room_to_compare(&net, &store, None, ROOM_WAIT), Lookup::Found(den));
        assert_eq!(room_to_compare(&net, &store, Some("garage"), ROOM_WAIT), Lookup::Found(garage));
        assert_eq!(room_to_compare(&net, &store, Some("Attic"), ROOM_WAIT), Lookup::NoRoomCalled("Attic".into()));
    }

    #[test]
    fn a_bad_text_or_name_fails_before_anyone_looks_for_a_room() {
        let (a, b) = (MemStore::default(), MemStore::default());
        mine(&a);
        let text = export(&a, "evening").unwrap();
        let boom = || -> Room { panic!("the room must not be looked up") };
        assert!(import_with(&b, "sonostune1:garbage", None, boom).is_err());
        assert!(import_with(&b, &text[..text.len() - 2], None, boom).is_err());
        assert!(import_with(&b, &text, Some("../x"), boom).is_err());
        assert!(import_with(&a, &text, None, boom).is_err(), "name taken");
        assert!(b.saved_profiles().is_empty());
        // a good one does look
        let mut looked = false;
        import_with(&b, &text, None, || { looked = true; Room::Unchecked }).unwrap();
        assert!(looked);
    }

    #[test]
    fn a_room_that_was_never_kept_is_named_and_nothing_is_checked() {
        let (a, b) = (MemStore::default(), MemStore::default());
        mine(&a);
        let said = import_with(&b, &export(&a, "evening").unwrap(), None, || Room::NoRoomCalled("Attic".into())).unwrap();
        assert!(said.contains("No room called Attic was found, so nothing was checked. Check the name with: sonostune rooms") && said.contains("sub 4"), "{said}");
        assert!(b.load_profile("evening").unwrap().is_some());
    }

    #[test]
    fn looking_at_the_room_and_reading_it_is_given_up_on_after_the_limit() {
        let t = std::time::Instant::now();
        let got = within(Duration::from_millis(100), || { std::thread::sleep(Duration::from_secs(3)); 1 });
        assert_eq!(got, None);
        assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
        assert_eq!(within(Duration::from_secs(1), || 7), Some(7));
        // a room that was found but can't be read is not checked
        assert!(matches!(Lookup::Found(Player::new("192.0.2.10", "A", "Den")).room(|_| None), Room::Unchecked));
    }

    #[test]
    fn without_a_room_the_profile_is_saved_and_the_answer_says_it_was_not_checked() {
        let (a, b) = (MemStore::default(), MemStore::default());
        mine(&a);
        let said = import(None, &b, &export(&a, "evening").unwrap(), None).unwrap();
        assert!(said.contains("couldn't be checked, so it's not known what it leaves out") && said.contains("sub 4") && !said.contains("Left out"), "{said}");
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

    /// The most a shared profile can hold: a name of the longest allowed size and every shared setting with its longest value.
    fn longest() -> (String, Sound) {
        let name = "n".repeat(40);
        let sound = Setting::ALL.into_iter().filter(|s| is_shared(*s)).map(|s| {
            let value = ["-10", "-12", "100", "on", "high", "full", "25"].iter().filter_map(|raw| s.parse(raw).ok()).max_by_key(|v| v.text().len());
            (s, value.expect("every setting takes one of the tries"))
        }).collect();
        (name, sound)
    }

    #[test]
    fn a_profile_goes_from_text_to_a_code_and_back() {
        let (a, b) = (MemStore::default(), MemStore::default());
        mine(&a);
        let shared = export_code(&a, "evening").unwrap();
        assert_eq!(shared.text, export(&a, "evening").unwrap());
        // the code is made of the link, and the link is read back to the text
        assert_eq!(Code::of(&link(&shared.text)).unwrap(), shared.code);
        assert_eq!(text_of_link(&link(&shared.text)), Some(shared.text.as_str()));
        // what the phone opens saves the same profile as the text does
        import(None, &b, &link(&shared.text), None).unwrap();
        assert_eq!(b.load_profile("evening").unwrap(), Some(vec![(Setting::Sub, Value::Level(4)), (Setting::Bass, Value::Level(2))]));
    }

    #[test]
    fn the_longest_profile_still_fits_a_code_a_phone_can_read() {
        let (name, sound) = longest();
        let store = MemStore::default();
        store.save_profile(&name, &sound).unwrap();
        let shared = export_code(&store, &name).unwrap();
        let link = link(&shared.text);
        // a share from another app is cut at this length (incoming::MAX_TEXT): the link must come through whole
        assert!(link.len() < crate::app::incoming::MAX_TEXT, "{}", link.len());
        // version 15 is 77 modules across: a phone reads it from a screen. A bigger one asks for a steadier hand.
        assert!(shared.code.version() <= 15, "version {}", shared.code.version());
        // and the whole of it survives the way back
        let back = share::decode(text_of_link(&link).unwrap()).unwrap();
        assert_eq!(back.name.as_deref(), Some(name.as_str()));
        assert_eq!(back.sound.len(), sound.len());
    }

    #[test]
    fn only_a_link_made_by_link_is_taken_for_one() {
        let text = "sonostune1:AbC-_9.0123abcd";
        assert_eq!(text_of_link(&format!("  {LINK_PREFIX}{text}\n")), Some(text));
        for bad in [
            "", "sonostune1:AbC.01234567", LINK_PREFIX, "sonostune://profile?p=sonostune1:AbC.01234567", "https://example.com/?p=sonostune1:AbC.01234567",
            "sonostune://import?p=sonostune1:AbC.01234567&p=x", "sonostune://import?p=sonostune1:AbC.01234567#x", "sonostune://import?p=sonostune1%3AAbC", "sonostune://import?p=a b",
            "SONOSTUNE://import?p=sonostune1:AbC.01234567", "sonostune://import?q=sonostune1:AbC.01234567",
        ] {
            assert_eq!(text_of_link(bad), None, "{bad}");
        }
        let long = format!("{LINK_PREFIX}{}", "a".repeat(share::MAX_LEN + 1));
        assert_eq!(text_of_link(&long), None);
    }

    #[test]
    fn a_damaged_link_saves_nothing_and_says_what_to_do() {
        let (a, b) = (MemStore::default(), MemStore::default());
        mine(&a);
        let link = link(&export(&a, "evening").unwrap());
        for bad in [&link[..link.len() - 3], &format!("{LINK_PREFIX}sonostune1:garbage.00000000")[..]] {
            let e = import(None, &b, bad, None).unwrap_err().to_string();
            assert!(e.contains("again"), "{e}");
        }
        assert!(b.saved_profiles().is_empty());
    }

    #[test]
    fn a_code_for_nothing_to_share_is_an_error_and_makes_no_code() {
        let store = MemStore::default();
        store.save_profile("quiet", &vec![(Setting::Volume, Value::Level(10))]).unwrap();
        assert!(export_code(&store, "quiet").is_err());
        assert!(export_code(&store, "nope").is_err());
    }

    #[test]
    fn making_a_code_never_touches_the_speaker() {
        let a = MemStore::default();
        mine(&a);
        let sp = FakeSpeaker::new();
        let before = format!("{:?}", sp.state());
        export_code(&a, "evening").unwrap();
        assert_eq!(format!("{:?}", sp.state()), before);
        assert!(sp.actions().is_empty());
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
