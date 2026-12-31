//! Profiles from the phone's app icon and from an NFC tag (#145). A long-press on the icon applies a profile to the favourite
//! room (the room last used, see [super::favourite]). A tag holds a link with a room name and a profile name, and nothing else:
//! tapping it applies that profile to that room, with the window closed. The phone's side (the shortcut list, reading and writing a
//! tag) is Java; the rules are here: what a link looks like, what is refused, which room it means, and what is said.
//!
//! A tag or a shortcut is something any app can imitate, so nothing is trusted: the link is checked piece by piece, the profile must
//! already exist on this phone, the room must be one the app already knows (its address comes from the settings folder, never from the
//! tag), and a speaker that answers as another unit is refused. The worst a forged tag can do is apply a profile the person made, to a
//! room of theirs. Nothing here searches the network: the service's process has no multicast lock.

use std::sync::{Arc, OnceLock};

use super::coded::{Code, Coded};
use super::control;
use super::favourite;
use super::ports::{Network, Speaker, Store};
use crate::domain::{profile, Player};
use crate::i18n::msg;
use crate::R;

/// What every link starts with. The scheme and the host are ours; Android hands the tag to the app by them.
const PREFIX: &str = "sonostune://profile?";
/// The most a link may hold, in characters. A tag is small: the longest link needs about 250 bytes on it (the record that opens the app comes with it), and a longer text is not one of ours.
const MAX_LINK: usize = 200;
/// The longest room name taken from a tag, in characters. Longer than any room name a speaker has.
const MAX_ROOM: usize = 64;
/// The longest profile name (see [profile::check_name]).
const MAX_PROFILE: usize = 40;

/// What a tag says: a room by its name, and a profile by its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub room: String,
    pub profile: String,
}

/// The link to put on a tag. The names are percent-encoded, so a room called "Kids & Co" or "A=B" stays one piece.
pub fn link(room: &str, profile: &str) -> String {
    format!("{PREFIX}room={}&name={}", encode(room), encode(profile))
}

fn encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Each name is decoded exactly once, after the link was cut at the "&" and "=" marks. A bad escape, a mark that should have been
/// escaped, text that is not UTF-8 and a control character are refused.
fn decode(text: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let mut raw = text.bytes();
    while let Some(b) = raw.next() {
        if b == b'%' {
            let (hi, lo) = (raw.next()?, raw.next()?);
            let digit = |d: u8| (d as char).to_digit(16);
            bytes.push((digit(hi)? * 16 + digit(lo)?) as u8);
        } else if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            bytes.push(b);
        } else {
            // the encoder escapes everything else, so a raw mark (a "#", a space) is not a link of ours
            return None;
        }
    }
    let text = String::from_utf8(bytes).ok()?;
    (!text.chars().any(char::is_control)).then_some(text)
}

fn not_ours() -> Box<dyn std::error::Error + Send + Sync> {
    Coded::boxed(Code::Failed, msg!("tag-not-ours"))
}

/// Read a link from a tag. Anything that is not exactly the link [link] makes is refused: another scheme or host, a missing or
/// repeated or unknown part, an empty name, a name too long, a bad escape, a control character, a fragment.
pub fn parse(text: &str) -> R<Link> {
    if text.chars().count() > MAX_LINK || !text.is_char_boundary(PREFIX.len().min(text.len())) || text.len() < PREFIX.len() || !text[..PREFIX.len()].eq_ignore_ascii_case(PREFIX) {
        return Err(not_ours());
    }
    let (mut room, mut name) = (None, None);
    for part in text[PREFIX.len()..].split('&') {
        let (key, value) = part.split_once('=').ok_or_else(not_ours)?;
        let slot = match key {
            "room" => &mut room,
            "name" => &mut name,
            _ => return Err(not_ours()),
        };
        if slot.is_some() || value.is_empty() {
            return Err(not_ours());
        }
        *slot = Some(decode(value).filter(|v| !v.trim().is_empty()).ok_or_else(not_ours)?);
    }
    match (room, name) {
        (Some(room), Some(profile)) if room.chars().count() <= MAX_ROOM && profile.chars().count() <= MAX_PROFILE => Ok(Link { room, profile }),
        _ => Err(not_ours()),
    }
}

/// The profile must exist on this phone: a built-in one, or one saved. Nothing else is looked up, and the speaker is not asked.
fn known_profile(store: &dyn Store, name: &str) -> R<()> {
    let found = control::profile_exists(store, name);
    if found { Ok(()) } else { Err(Coded::boxed(Code::Failed, msg!("tag-no-profile", profile = name))) }
}

/// The link for a tag, for the room open in the window and a profile the person picked. A profile that does not exist is refused,
/// so a tag is never written that would only say no.
pub fn link_for_tag(store: &dyn Store, room: &str, profile: &str) -> R<String> {
    known_profile(store, profile)?;
    let text = link(room, profile);
    // a link that [parse] would turn down (a name too long, a control character) would only be a tag that says no
    if parse(&text).is_err() {
        return Err(Coded::boxed(Code::Failed, msg!("window-tag-name-too-long")));
    }
    Ok(text)
}

/// The room a tag names, by the name the app kept for it (the house the window last saw, or the one room used last). The address is
/// the app's own, never the tag's. It must still answer as the same unit.
fn room_named(store: &dyn Store, net: &dyn Network, room: &str) -> R<Player> {
    let wanted = room.trim().to_lowercase();
    let kept = store.remembered_house().into_iter().find(|p| p.room.trim().to_lowercase() == wanted);
    let Some(kept) = kept else { return Err(Coded::boxed(Code::NoSuchRoom, msg!("tag-room-unknown", room = room))) };
    let found = net.resolve(kept.address.trim()).map_err(|_| Coded::boxed(Code::NoSpeaker, msg!("tag-room-unreachable", room = kept.room.as_str())))?;
    if found.uuid != kept.uuid {
        return Err(Coded::boxed(Code::NoSpeaker, msg!("widget-room-changed", room = kept.room.as_str())));
    }
    Ok(found)
}

/// Opens the speaker for a room. The real one is a UPnP speaker; the tests use the fake.
pub type Open<'a> = &'a dyn Fn(Player) -> Box<dyn Speaker>;

/// A tag was tapped: apply the profile it names to the room it names. Undoable, like the same profile in the window.
pub fn apply_tag(store: &dyn Store, net: &dyn Network, open: Open, text: &str) -> R<String> {
    let link = parse(text)?;
    known_profile(store, &link.profile)?;
    let player = room_named(store, net, &link.room)?;
    control::apply_profile(&*open(player), store, &link.profile)
}

/// A shortcut was chosen: apply the profile to the favourite room. A name that is not a profile here is refused before the speaker is asked.
pub fn apply_shortcut(store: &dyn Store, net: &dyn Network, open: Open, name: &str) -> R<String> {
    if name.chars().count() > MAX_PROFILE {
        return Err(Coded::boxed(Code::Failed, msg!("tag-no-profile", profile = name)));
    }
    known_profile(store, name)?;
    let player = favourite::kept(store, net)?;
    control::apply_profile(&*open(player), store, name)
}

/// The profile names a shortcut can carry: the built-in ones, then the saved ones. A saved name the shortcut check would refuse is left out.
pub fn shortcut_names(store: &dyn Store) -> Vec<String> {
    let mut names: Vec<String> = profile::BUILT_IN.iter().map(|n| n.to_string()).collect();
    names.extend(store.saved_profiles().into_iter().filter(|n| profile::check_name(n).is_ok()));
    names
}

/// How writing a tag is going, from the phone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Writing {
    Idle,
    /// Waiting for the person to hold the phone against a tag.
    Waiting,
    Done,
    /// The tag has too little room for the link.
    TooSmall,
    /// The tag is locked, or is not one that holds text.
    Locked,
    /// The tag was lost halfway, or the phone could not write.
    Failed,
    /// NFC is switched off in the phone's settings.
    Off,
    /// This phone has no NFC. The window shows nothing about tags.
    Missing,
    /// The tag already holds something that is not ours. Nothing was written.
    Occupied,
}

impl Writing {
    /// The number the phone's side gives (see TagWriter.java).
    pub fn from_code(code: i32) -> Writing {
        match code {
            1 => Writing::Waiting,
            2 => Writing::Done,
            3 => Writing::TooSmall,
            4 => Writing::Locked,
            5 => Writing::Failed,
            6 => Writing::Off,
            7 => Writing::Missing,
            8 => Writing::Occupied,
            _ => Writing::Idle,
        }
    }

    /// What the window says, for a room and a profile. Nothing while idle.
    pub fn text(self, room: &str, profile: &str) -> Option<String> {
        Some(match self {
            Writing::Idle | Writing::Missing => return None,
            Writing::Waiting => msg!("window-tag-waiting", room = room, profile = profile),
            Writing::Done => msg!("window-tag-done", room = room, profile = profile),
            Writing::TooSmall => msg!("window-tag-too-small"),
            Writing::Locked => msg!("window-tag-locked"),
            Writing::Failed => msg!("window-tag-failed"),
            Writing::Off => msg!("window-tag-off"),
            Writing::Occupied => msg!("window-tag-occupied"),
        })
    }
}

/// The phone's tag writer state, kept for a short while: the window asks on every repaint, and each ask is a call into Java.
/// A write or a cancel clears it, so the window never draws the answer of the one before.
pub struct StateCache {
    last: std::sync::Mutex<Option<(std::time::Instant, i32)>>,
}

impl StateCache {
    /// How long an answer is kept.
    pub const KEEP: std::time::Duration = std::time::Duration::from_secs(1);

    pub fn new() -> StateCache {
        StateCache { last: std::sync::Mutex::new(None) }
    }

    /// The kept answer when it is younger than [`Self::KEEP`], else the answer of `read`.
    pub fn get(&self, read: impl FnOnce() -> i32) -> i32 {
        self.get_at(std::time::Instant::now(), read)
    }

    fn get_at(&self, now: std::time::Instant, read: impl FnOnce() -> i32) -> i32 {
        let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, code)) = *last {
            if now.checked_duration_since(at).is_some_and(|age| age < Self::KEEP) {
                return code;
            }
        }
        let code = read();
        *last = Some((now, code));
        code
    }

    /// Forget the kept answer: the next ask reads again.
    pub fn clear(&self) {
        *self.last.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

impl Default for StateCache {
    fn default() -> StateCache {
        StateCache::new()
    }
}

/// What the phone is, behind the tag writer.
pub trait Phone: Send + Sync {
    /// Start waiting for a tag to write this link to (and the app's own record, so the phone opens sonostune for it).
    fn write(&self, link: &str);
    /// How it is going: the number [Writing::from_code] reads. Missing when the phone has no NFC.
    fn state(&self) -> i32;
    /// Stop waiting.
    fn cancel(&self);
}

static PHONE: OnceLock<Arc<dyn Phone>> = OnceLock::new();

/// The Android build installs one. On a computer none is, and the window shows nothing about tags.
pub fn install(phone: Arc<dyn Phone>) {
    let _ = PHONE.set(phone);
}

pub fn phone() -> Option<&'static Arc<dyn Phone>> {
    PHONE.get()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::coded::code_of;
    use crate::app::fakes::{FakeNet, FakeSpeaker, MemStore};
    use crate::domain::{Setting, Value};

    fn room(name: &str, n: u8) -> Player {
        Player { address: format!("192.0.2.{n}"), uuid: format!("RINCON_FAKE{n}"), room: name.into() }
    }

    fn open(p: Player) -> Box<dyn Speaker> {
        Box::new(FakeSpeaker::with_player(p))
    }

    /// A house of two rooms, Den last used, a saved profile called "my tv".
    fn house() -> (MemStore, FakeNet) {
        let (den, living) = (room("Den", 7), room("Living Room", 8));
        let store = MemStore::default();
        store.remember_house(&[den.clone(), living.clone()]);
        store.remember(&den);
        store.save_profile("my tv", &vec![(Setting::Sub, Value::Level(-2))]).unwrap();
        (store, FakeNet::new(vec![den, living]))
    }

    #[test]
    fn a_tag_and_a_shortcut_apply_an_old_profile_without_its_volume() {
        let (store, net) = house();
        store.save_profile("loud", &vec![(Setting::Volume, Value::Level(90)), (Setting::Light, Value::On(true)), (Setting::Sub, Value::Level(2))]).unwrap();
        let sp = std::sync::Arc::new(FakeSpeaker::with_player(room("Den", 7)));
        let open_it = |_: Player| -> Box<dyn Speaker> { Box::new(sp.clone()) };
        apply_shortcut(&store, &net, &open_it, "loud").unwrap();
        assert_eq!(sp.writes(), [Setting::Sub], "{:?}", sp.writes());
        apply_tag(&store, &net, &open_it, &link("Den", "loud")).unwrap();
        assert!(!sp.writes().contains(&Setting::Volume) && !sp.writes().contains(&Setting::Light), "{:?}", sp.writes());
    }

    #[test]
    fn the_phone_is_asked_once_a_second_and_a_clear_asks_again() {
        use std::time::{Duration, Instant};
        let cache = StateCache::new();
        let t0 = Instant::now();
        let asked = std::cell::Cell::new(0);
        let ask = |code: i32| {
            asked.set(asked.get() + 1);
            code
        };
        assert_eq!(cache.get_at(t0, || ask(1)), 1);
        assert_eq!(cache.get_at(t0 + Duration::from_millis(999), || ask(2)), 1, "a repaint inside the second reuses the answer");
        assert_eq!(cache.get_at(t0 + StateCache::KEEP, || ask(2)), 2, "after the second it asks again");
        assert_eq!(cache.get_at(t0 + StateCache::KEEP + Duration::from_millis(10), || ask(3)), 2);
        cache.clear();
        assert_eq!(cache.get_at(t0 + StateCache::KEEP + Duration::from_millis(20), || ask(3)), 3, "a clear asks at once");
        assert_eq!(asked.get(), 3);
        // a clock that went back is never trusted
        assert_eq!(cache.get_at(t0, || ask(9)), 9);
    }

    #[test]
    fn a_link_round_trips_with_spaces_accents_and_the_marks_of_a_link() {
        for (r, p) in [("Living Room", "film"), ("Kids & Co", "my tv"), ("A=B", "x"), ("Slaapkamer ë", "late"), ("100% sound", "party"), ("a/b?c#d", "music")] {
            let text = link(r, p);
            assert!(text.is_ascii() && text.starts_with(PREFIX), "{text}");
            assert_eq!(parse(&text).unwrap(), Link { room: r.into(), profile: p.into() }, "{text}");
        }
        assert_eq!(link("Living Room", "film"), "sonostune://profile?room=Living%20Room&name=film");
        // the order of the two parts does not matter, and the scheme may be in capitals (a phone may change it)
        assert_eq!(parse("SONOSTUNE://Profile?name=film&room=Den").unwrap().room, "Den");
    }

    #[test]
    fn a_link_that_is_not_exactly_ours_is_refused() {
        let long = "a".repeat(MAX_ROOM + 1);
        let bad = [
            "".to_string(),
            "https://profile?room=Den&name=film".into(),
            "sonostune://other?room=Den&name=film".into(),
            "sonostune://profile".into(),
            "sonostune://profile?".into(),
            "sonostune://profile?room=Den".into(),
            "sonostune://profile?name=film".into(),
            "sonostune://profile?room=Den&name=film&extra=1".into(),
            "sonostune://profile?room=Den&room=Den&name=film".into(),
            "sonostune://profile?room=&name=film".into(),
            "sonostune://profile?room=%20&name=film".into(),
            "sonostune://profile?room=Den&name=film#x".into(),
            "sonostune://profile?room=Den&name".into(),
            "sonostune://profile?room=Den&name=fi%2".into(),
            "sonostune://profile?room=Den&name=fi%zz".into(),
            "sonostune://profile?room=Den&name=%FF%FE".into(),
            "sonostune://profile?room=Den&name=a%0Ab".into(),
            "sonostune://profile?room=Den&name=a%00".into(),
            "sonostune://profile?room=Den&name=sonostune://x".into(),
            "sonostune://profile?room=Den\u{e9}&name=film&".into(),
            format!("sonostune://profile?room={long}&name=film"),
            format!("sonostune://profile?room=Den&name={}", "n".repeat(MAX_PROFILE + 1)),
            format!("sonostune://profile?room=Den&name={}", "n".repeat(MAX_LINK)),
            "sonostune://pro\u{e9}file?room=Den&name=film".into(),
        ];
        for text in bad {
            let e = parse(&text).err().unwrap_or_else(|| panic!("accepted {text:?}"));
            assert_eq!(code_of(&*e), Code::Failed, "{text:?}");
            assert!(e.to_string().contains("sonostune tag") || e.to_string().contains("tag"), "{e}");
        }
    }

    #[test]
    fn a_tag_applies_its_profile_to_the_room_it_names_and_not_to_the_favourite() {
        let (store, net) = house();
        let living = room("Living Room", 8);
        // the tag names the Living Room, not Den (the room last used)
        let said = apply_tag(&store, &net, &|p| { assert_eq!(p.uuid, living.uuid, "the tag's room, not the favourite"); Box::new(FakeSpeaker::with_player(p)) }, &link("living room", "film")).unwrap();
        assert!(said.contains("film"), "{said}");
        // and a saved profile works too
        apply_tag(&store, &net, &open, &link("Living Room", "my tv")).unwrap();
    }

    #[test]
    fn a_tag_changes_the_settings_of_the_named_speaker() {
        let (store, net) = house();
        let sp = std::sync::Arc::new(FakeSpeaker::with_player(room("Living Room", 8)));
        let shared = sp.clone();
        apply_tag(&store, &net, &move |_| Box::new(shared.clone()), &link("Living Room", "film")).unwrap();
        assert_eq!(sp.state().sub, 5, "film puts the sub at 5");
        assert!(!sp.writes().is_empty());
    }

    #[test]
    fn a_tag_with_a_missing_profile_or_a_bad_link_changes_nothing_and_asks_no_speaker() {
        let (store, net) = house();
        let sp = std::sync::Arc::new(FakeSpeaker::with_player(room("Living Room", 8)));
        let shared = sp.clone();
        let open_it = move |_: Player| -> Box<dyn Speaker> { Box::new(shared.clone()) };
        let e = apply_tag(&store, &net, &open_it, &link("Living Room", "nope")).unwrap_err();
        assert!(e.to_string().contains("nope") && e.to_string().contains("write the tag again"), "{e}");
        for text in ["", "https://example.com", "sonostune://profile?room=Living%20Room"] {
            assert!(apply_tag(&store, &net, &open_it, text).is_err(), "{text:?}");
        }
        assert!(sp.writes().is_empty(), "nothing was written");
    }

    #[test]
    fn a_tag_for_a_room_the_app_does_not_know_or_cannot_reach_gives_a_plain_message() {
        let (store, net) = house();
        let panic_open = |_: Player| -> Box<dyn Speaker> { panic!("no speaker is opened") };
        // not one of the rooms this phone knows: the tag's own words are never an address
        let e = apply_tag(&store, &net, &panic_open, &link("Garage", "film")).unwrap_err();
        assert_eq!(code_of(&*e), Code::NoSuchRoom);
        assert!(e.to_string().contains("Garage") && e.to_string().contains("Open sonostune"), "{e}");
        // known, but it does not answer
        let silent = FakeNet::new(vec![]);
        let e = apply_tag(&store, &silent, &panic_open, &link("Living Room", "film")).unwrap_err();
        assert_eq!(code_of(&*e), Code::NoSpeaker);
        assert!(e.to_string().contains("Living Room") && e.to_string().contains("Wi-Fi") && e.to_string().contains("tap the tag again"), "{e}");
        // the address now belongs to another speaker
        let other = FakeNet::new(vec![Player { uuid: "RINCON_SOMEONE_ELSE".into(), ..room("Living Room", 8) }]);
        let e = apply_tag(&store, &other, &panic_open, &link("Living Room", "film")).unwrap_err();
        assert!(e.to_string().contains("another room"), "{e}");
    }

    #[test]
    fn a_shortcut_applies_the_profile_to_the_favourite_room_only_when_it_exists_and_the_room_is_kept() {
        let (store, net) = house();
        let den = std::sync::Arc::new(FakeSpeaker::with_player(room("Den", 7)));
        let shared = den.clone();
        let said = apply_shortcut(&store, &net, &move |_| Box::new(shared.clone()), "film").unwrap();
        assert!(said.contains("film"), "{said}");
        assert_eq!(den.state().sub, 5);
        let writes = den.writes().len();
        let none = |_: Player| -> Box<dyn Speaker> { panic!("no speaker is opened") };
        assert!(apply_shortcut(&store, &net, &none, "nope").is_err());
        assert!(apply_shortcut(&store, &net, &none, &"x".repeat(80)).is_err());
        assert_eq!(den.writes().len(), writes);
        // no room kept yet: the message says to open sonostune
        let e = apply_shortcut(&MemStore::default(), &net, &none, "film").unwrap_err();
        assert_eq!(code_of(&*e), Code::NoSpeaker);
        assert!(e.to_string().contains("Open sonostune"), "{e}");
    }

    #[test]
    fn a_tag_is_written_only_for_a_profile_that_exists() {
        let (store, _) = house();
        assert_eq!(link_for_tag(&store, "Den", "film").unwrap(), "sonostune://profile?room=Den&name=film");
        assert!(link_for_tag(&store, "Den", "my tv").is_ok());
        assert!(link_for_tag(&store, "Den", "gone").is_err());
        // a name a tag can't hold is refused with what to do
        for (r, p) in [("r".repeat(MAX_ROOM + 1), "film".to_string()), ("a\nb".to_string(), "film".to_string()), ("r".repeat(300), "film".to_string())] {
            let e = link_for_tag(&store, &r, &p).unwrap_err();
            assert!(e.to_string().contains("shorter"), "{e}");
        }
        let long_profile = "p".repeat(MAX_PROFILE + 1);
        store.save_profile(&long_profile, &vec![]).unwrap();
        assert!(link_for_tag(&store, "Den", &long_profile).is_err());
        // nothing but the two names is on it: no address, no unit id
        let text = link_for_tag(&store, "Den", "film").unwrap();
        assert!(!text.contains("192.0.2") && !text.contains("RINCON"), "{text}");
    }

    #[test]
    fn the_shortcuts_are_the_built_in_profiles_then_the_saved_ones() {
        let (store, _) = house();
        assert_eq!(shortcut_names(&store), ["film", "music", "late", "party", "my tv"]);
        store.save_profile("bad/name", &vec![]).unwrap();
        assert_eq!(shortcut_names(&store).len(), 5, "a name no shortcut may carry is left out");
    }

    #[test]
    fn the_phones_numbers_for_writing_are_read_and_an_unknown_one_is_idle() {
        let all = [(0, Writing::Idle), (1, Writing::Waiting), (2, Writing::Done), (3, Writing::TooSmall), (4, Writing::Locked), (5, Writing::Failed), (6, Writing::Off), (7, Writing::Missing), (8, Writing::Occupied), (99, Writing::Idle), (-1, Writing::Idle)];
        for (n, w) in all {
            assert_eq!(Writing::from_code(n), w);
        }
        assert!(Writing::Idle.text("Den", "film").is_none() && Writing::Missing.text("Den", "film").is_none());
        let said = Writing::Done.text("Den", "film").unwrap();
        assert!(said.contains("Den") && said.contains("film"), "{said}");
    }
}
