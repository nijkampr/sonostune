//! Is the setup still what it was? (#209) The rooms, the stereo pairs, the surround speakers and the subs, kept between
//! two checks so the next one can say what changed and when it was last as before.
//!
//! Rooms are told apart by their unit id, so two rooms with one name are two rooms. The unit id holds the speaker's
//! hardware address, so it is never kept as it is: only `unit_key`, a fingerprint of it, goes in the note, with the
//! room's name and its masked address (the same ones the report shows). Nothing else the speaker says goes in: no
//! network name, no account detail.
//!
//! The room of a stereo pair is the unit the check lists, the main one, so its id is the room's. A speaker that is
//! renamed keeps its id and is the same room. A speaker that is replaced has a new id: the old room is gone after
//! `MISSING_AFTER` checks and the new one is new at once.
//!
//! The note is written in the format of 0.5.0 (one line for each room, pair, surrounds and sub, by name) with a
//! `unit` line for each room added after it. An older version skips the `unit` lines and reads what it always read.
//! A note without `unit` lines (from an older version) is read by name, and its rooms get their ids at the next
//! check, without saying anything is gone or new.

use std::collections::{BTreeMap, BTreeSet};

use super::check::SpeakerLine;
use super::dropoff::stamp;
use crate::i18n::{list_and, msg};

/// The most lines read back from the note: a note this long was not written by us.
const MOST_LINES: usize = 2000;

/// A fingerprint of a unit id, for the note: the same unit always gives the same one, and the id (with its hardware
/// address) cannot be read from it by eye. Empty when there is no id.
pub fn unit_key(unit: &str) -> String {
    let unit = unit.trim();
    if unit.is_empty() {
        return String::new();
    }
    // FNV-1a, written out so it never changes with the Rust version
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in "sonostune-setup".bytes().chain(unit.bytes()) {
        hash = (hash ^ u64::from(b)).wrapping_mul(0x100000001b3);
    }
    format!("u{hash:016x}")
}

/// A `unit_key` as held in a speaker line. It is left out of the debug print, so a print that is pasted into a question for help
/// does not carry it.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct UnitKey(pub String);

impl std::fmt::Debug for UnitKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("UnitKey(..)")
    }
}

/// The key of a room whose unit id is not known: its name. Notes from before 0.5.1 only have these.
fn name_key(name: &str) -> String {
    format!("n:{name}")
}

/// A room as the person sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Room {
    pub name: String,
    /// Masked, as in the report. Empty when not known (a note from before 0.5.1).
    pub address: String,
    /// The last number of the address, to tell apart two rooms on one network that share a name. Empty when not known.
    pub end: String,
}

/// What the person made: which rooms there are and which of them have a pair, surrounds or a sub. Everything is by
/// the room's key (`unit_key`, or the name when the id is not known).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Setup {
    pub rooms: BTreeMap<String, Room>,
    pub pairs: BTreeSet<String>,
    pub surrounds: BTreeSet<String>,
    pub subs: BTreeSet<String>,
}

impl Setup {
    /// The setup the speaker lines show.
    pub fn of(speakers: &[SpeakerLine]) -> Setup {
        let mut setup = Setup::default();
        for s in speakers.iter().filter(|s| !s.room.is_empty()) {
            let key = if s.unit_key.0.is_empty() { name_key(&s.room) } else { s.unit_key.0.clone() };
            setup.rooms.insert(key.clone(), Room { name: s.room.clone(), address: s.address.clone(), end: s.address_end.clone() });
            if s.pairing.stereo_pair {
                setup.pairs.insert(key.clone());
            }
            if s.pairing.surrounds {
                setup.surrounds.insert(key.clone());
            }
            if s.pairing.sub {
                setup.subs.insert(key);
            }
        }
        setup
    }

    fn flags(&self, key: &str) -> String {
        let flags: String = [(&self.pairs, 'p'), (&self.surrounds, 's'), (&self.subs, 'u')].iter().filter(|(set, _)| set.contains(key)).map(|(_, c)| *c).collect();
        if flags.is_empty() { "-".to_string() } else { flags }
    }
}

/// A room that is missing from this many checks in a row is gone. One search can miss a speaker (the search is a
/// broadcast and some answers are lost) and a speaker can be switched off for a while, so once is not enough.
pub const MISSING_AFTER: u32 = 2;

/// The setup as it was, and the last time a check saw it so. Times are seconds since 1970.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    pub setup: Setup,
    pub seen: u64,
    /// Keys of rooms of `setup` that the last checks did not find, and in how many checks in a row.
    pub missing: BTreeMap<String, u32>,
}

fn one_line(name: &str) -> String {
    name.chars().filter(|c| !c.is_control()).collect()
}

impl Saved {
    /// The note as text for a file: one line for the time, the lines an older version reads (by name), and one `unit`
    /// line for each room.
    pub fn to_text(&self) -> String {
        let mut out = format!("seen\t{}\n", self.seen);
        let mut by_name: BTreeMap<String, u32> = BTreeMap::new();
        for (key, n) in &self.missing {
            if let Some(room) = self.setup.rooms.get(key) {
                let held = by_name.entry(one_line(&room.name)).or_insert(0);
                *held = (*held).max(*n);
            }
        }
        for (name, n) in &by_name {
            out.push_str(&format!("missing\t{n}\t{name}\n"));
        }
        let named = |keys: &BTreeSet<String>| -> BTreeSet<String> { keys.iter().filter_map(|k| self.setup.rooms.get(k)).map(|r| one_line(&r.name)).collect() };
        let all: BTreeSet<String> = self.setup.rooms.values().map(|r| one_line(&r.name)).collect();
        for (word, names) in [("room", all), ("pair", named(&self.setup.pairs)), ("surrounds", named(&self.setup.surrounds)), ("sub", named(&self.setup.subs))] {
            for name in names {
                out.push_str(&format!("{word}\t{name}\n"));
            }
        }
        for (key, room) in &self.setup.rooms {
            let n = self.missing.get(key).copied().unwrap_or(0);
            out.push_str(&format!("unit\t{}\t{n}\t{}\t{}\t{}\t{}\n", one_line(key), self.setup.flags(key), one_line(&room.address), one_line(&room.end), one_line(&room.name)));
        }
        out
    }

    /// Read a note back. A note that has no time, or that is not ours, is None, and the next check starts a new one.
    pub fn from_text(text: &str) -> Option<Saved> {
        let mut named = Setup::default();
        let mut seen = None;
        let mut named_missing: BTreeMap<String, u32> = BTreeMap::new();
        let mut by_id = Setup::default();
        let mut id_missing = BTreeMap::new();
        let (mut names, mut pairs, mut surrounds, mut subs) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
        for line in text.lines().take(MOST_LINES) {
            let (word, rest) = line.split_once('\t')?;
            let set = match word {
                "seen" => {
                    seen = Some(rest.trim().parse().ok()?);
                    continue;
                }
                "missing" => {
                    let (n, room) = rest.split_once('\t')?;
                    named_missing.insert(name_key(room), n.parse().ok()?);
                    continue;
                }
                "unit" => {
                    let mut f = rest.splitn(6, '\t');
                    let (key, n, flags, address, end, name) = (f.next()?, f.next()?, f.next()?, f.next()?, f.next()?, f.next()?);
                    by_id.rooms.insert(key.to_string(), Room { name: name.to_string(), address: address.to_string(), end: end.to_string() });
                    for (c, set) in [('p', &mut by_id.pairs), ('s', &mut by_id.surrounds), ('u', &mut by_id.subs)] {
                        if flags.contains(c) {
                            set.insert(key.to_string());
                        }
                    }
                    let n: u32 = n.parse().ok()?;
                    if n > 0 {
                        id_missing.insert(key.to_string(), n);
                    }
                    continue;
                }
                "room" => &mut names,
                "pair" => &mut pairs,
                "surrounds" => &mut surrounds,
                "sub" => &mut subs,
                _ => continue,
            };
            set.insert(rest.to_string());
        }
        // a note with `unit` lines has everything in them; one without is from before 0.5.1 and is read by name
        if by_id.rooms.is_empty() {
            for name in names {
                named.rooms.insert(name_key(&name), Room { name, address: String::new(), end: String::new() });
            }
            named.pairs = pairs.iter().map(|n| name_key(n)).collect();
            named.surrounds = surrounds.iter().map(|n| name_key(n)).collect();
            named.subs = subs.iter().map(|n| name_key(n)).collect();
            named_missing.retain(|k, _| named.rooms.contains_key(k));
            return Some(Saved { setup: named, seen: seen?, missing: named_missing });
        }
        Some(Saved { setup: by_id, seen: seen?, missing: id_missing })
    }

    /// The same note with the rooms that were only known by name given the key of the room of this name now: a note
    /// from before 0.5.1 must not say a room is gone or new because its key changed. A name that is now more than
    /// one room gives its room, and what it had (a pair, surrounds, a sub), to each of them, and keeps a thing no
    /// one of them has now with the first, so a loss is still said once.
    fn upgraded(&self, now: &Setup) -> Saved {
        let mut out = self.clone();
        for (old, room) in &self.setup.rooms {
            if !old.starts_with("n:") || now.rooms.contains_key(old) {
                continue;
            }
            let found: Vec<&String> = now.rooms.iter().filter(|(k, r)| r.name == room.name && !self.setup.rooms.contains_key(*k)).map(|(k, _)| k).collect();
            if found.is_empty() {
                continue;
            }
            out.setup.rooms.remove(old);
            out.missing.remove(old);
            for k in &found {
                out.setup.rooms.insert((*k).clone(), now.rooms[*k].clone());
            }
            for (from, to, have) in [(&self.setup.pairs, &mut out.setup.pairs, &now.pairs), (&self.setup.surrounds, &mut out.setup.surrounds, &now.surrounds), (&self.setup.subs, &mut out.setup.subs, &now.subs)] {
                if !to.remove(old) || !from.contains(old) {
                    continue;
                }
                let holders: Vec<&&String> = found.iter().filter(|k| have.contains(**k)).collect();
                if holders.is_empty() {
                    to.insert(found[0].clone());
                } else {
                    to.extend(holders.into_iter().map(|k| (**k).clone()));
                }
            }
        }
        out
    }
}

/// What a change is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Room,
    Pair,
    Surrounds,
    Sub,
}

impl Part {
    /// The word in the JSON. Fixed, never translated.
    pub fn key(self) -> &'static str {
        match self {
            Part::Room => "room",
            Part::Pair => "pair",
            Part::Surrounds => "surrounds",
            Part::Sub => "sub",
        }
    }
}

/// One thing that is not as it was: gone, or new.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub part: Part,
    pub room: String,
    pub gone: bool,
}

impl Change {
    fn text(&self) -> String {
        let room = self.room.as_str();
        match (self.part, self.gone) {
            (Part::Room, true) => msg!("check-setup-room-gone", room = room),
            (Part::Room, false) => msg!("check-setup-room-new", room = room),
            (Part::Pair, true) => msg!("check-setup-pair-gone", room = room),
            (Part::Pair, false) => msg!("check-setup-pair-new", room = room),
            (Part::Surrounds, true) => msg!("check-setup-surrounds-gone", room = room),
            (Part::Surrounds, false) => msg!("check-setup-surrounds-new", room = room),
            (Part::Sub, true) => msg!("check-setup-sub-gone", room = room),
            (Part::Sub, false) => msg!("check-setup-sub-new", room = room),
        }
    }
}

/// What is different between the setup before and the one now. A room that is gone (or new) is one change: its
/// pair, surrounds and sub are not listed again. A room that has a new name is the same room.
pub fn compare(before: &Setup, now: &Setup) -> Vec<Change> {
    let mut names: BTreeMap<&str, &str> = BTreeMap::new();
    for (key, room) in before.rooms.iter().chain(now.rooms.iter()) {
        names.insert(key, &room.name);
    }
    // two rooms with one name are told apart by the smallest thing that differs: the address with its last part hidden, as in the
    // lists of rooms, or, when they are on one network and so read the same, the last number of it
    let rooms: BTreeMap<&str, &Room> = before.rooms.iter().chain(now.rooms.iter()).map(|(k, r)| (k.as_str(), r)).collect();
    let label = |room: &Room| {
        let twins: Vec<&Room> = rooms.values().filter(|r| r.name == room.name).copied().collect();
        let differ = |of: fn(&Room) -> &str| !of(room).is_empty() && twins.iter().filter(|t| of(t) == of(room)).count() == 1;
        if twins.len() < 2 {
            room.name.clone()
        } else if differ(|r| &r.address) {
            msg!("rooms-listed-with-address", room = room.name.as_str(), address = room.address.as_str())
        } else if differ(|r| &r.end) {
            msg!("check-setup-room-ending", room = room.name.as_str(), last = room.end.as_str())
        } else {
            room.name.clone()
        }
    };
    let mut out = Vec::new();
    for (gone, from, to) in [(true, before, now), (false, now, before)] {
        for (key, room) in &from.rooms {
            if !to.rooms.contains_key(key) {
                out.push(Change { part: Part::Room, room: label(room), gone });
            }
        }
        for (part, a, b) in [(Part::Pair, &from.pairs, &to.pairs), (Part::Surrounds, &from.surrounds, &to.surrounds), (Part::Sub, &from.subs, &to.subs)] {
            for key in a.difference(b).filter(|k| to.rooms.contains_key(*k) && from.rooms.contains_key(*k)) {
                out.push(Change { part, room: label(&from.rooms[key]), gone });
            }
        }
    }
    out
}

/// Where the setup stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SetupState {
    /// No note from before: this check starts one.
    First,
    /// The same as at the last check.
    Same,
    /// Not the same. `when` is the last time it was as before, as a date and time in this computer's time zone.
    Changed { when: String, changes: Vec<Change> },
    /// Not compared, because a speaker did not take our question and its part of the setup is not known. `upnp_off`
    /// names the rooms whose UPnP setting is off (that is not fixed by running the check again); `silent` is true
    /// when some other speaker did not answer.
    NotCompared { upnp_off: Vec<String>, silent: bool },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetupReport {
    pub state: SetupState,
    /// The note could not be kept: why, in words for a person.
    pub not_kept: Option<String>,
}

impl SetupState {
    /// The word in the JSON. Fixed, never translated.
    pub fn key(&self) -> &'static str {
        match self {
            SetupState::First => "first",
            SetupState::Same => "same",
            SetupState::Changed { .. } => "changed",
            SetupState::NotCompared { .. } => "not_compared",
        }
    }
}

/// The state from the note of before and the setup now, and the note to keep for the next check. `offset` is the
/// offset of local time from UTC, in seconds.
///
/// A room that the note has and this check did not find is held in the note, with its pair, surrounds and sub, until
/// it has been missing from `MISSING_AFTER` checks in a row. Only then is it gone, said once and dropped from the
/// note. While a room is held, the time the note was last whole does not move.
pub fn track(before: Option<&Saved>, now: &Setup, at: u64, offset: i64) -> (SetupState, Saved) {
    let Some(saved) = before else { return (SetupState::First, Saved { setup: now.clone(), seen: at, missing: BTreeMap::new() }) };
    let saved = saved.upgraded(now);
    let mut kept = now.clone();
    let mut missing = BTreeMap::new();
    for (key, room) in &saved.setup.rooms {
        if now.rooms.contains_key(key) {
            continue;
        }
        let n = saved.missing.get(key).copied().unwrap_or(0) + 1;
        if n < MISSING_AFTER {
            missing.insert(key.clone(), n);
            kept.rooms.insert(key.clone(), room.clone());
            for (from, to) in [(&saved.setup.pairs, &mut kept.pairs), (&saved.setup.surrounds, &mut kept.surrounds), (&saved.setup.subs, &mut kept.subs)] {
                if from.contains(key) {
                    to.insert(key.clone());
                }
            }
        }
    }
    let changes = compare(&saved.setup, &kept);
    let state = if changes.is_empty() { SetupState::Same } else { SetupState::Changed { when: stamp(saved.seen, offset), changes } };
    let seen = if missing.is_empty() { at } else { saved.seen };
    (state, Saved { setup: kept, seen, missing })
}

impl SetupReport {
    /// The lines for the report. Nothing to say when the setup is the same.
    pub fn lines(&self) -> Vec<String> {
        let mut out = match &self.state {
            SetupState::First => vec![msg!("check-setup-first")],
            SetupState::Same => Vec::new(),
            SetupState::Changed { when, changes } => {
                let mut lines = vec![msg!("check-setup-changed", when = when.as_str())];
                lines.extend(changes.iter().map(|c| format!("  * {}", c.text())));
                lines
            }
            SetupState::NotCompared { upnp_off, silent } => {
                let mut lines = Vec::new();
                if !upnp_off.is_empty() {
                    lines.push(msg!("check-setup-upnp-off", rooms = list_and(upnp_off)));
                }
                if *silent || upnp_off.is_empty() {
                    lines.push(msg!("check-setup-not-compared"));
                }
                lines
            }
        };
        if let Some(why) = &self.not_kept {
            out.push(msg!("check-setup-not-kept", why = why.as_str()));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A room with its key, name and address.
    fn room(key: &str, name: &str) -> (String, Room) {
        (key.to_string(), Room { name: name.to_string(), address: "192.168.1.x".to_string(), end: key.to_string() })
    }

    fn keys(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    /// Den (a1) with surrounds and a sub, Kitchen (b2) as a pair.
    fn den() -> Setup {
        Setup { rooms: [room("a1", "Den"), room("b2", "Kitchen")].into(), pairs: keys(&["b2"]), surrounds: keys(&["a1"]), subs: keys(&["a1"]) }
    }

    fn without(setup: &Setup, key: &str) -> Setup {
        let mut s = setup.clone();
        s.rooms.remove(key);
        for set in [&mut s.pairs, &mut s.surrounds, &mut s.subs] {
            set.remove(key);
        }
        s
    }

    fn saved(setup: Setup) -> Saved {
        Saved { setup, seen: 100, missing: BTreeMap::new() }
    }

    /// Two rooms called Kitchen, one with a sub.
    fn twins() -> Setup {
        Setup { rooms: [room("k1", "Kitchen"), room("k2", "Kitchen"), room("d1", "Den")].into(), subs: keys(&["k2"]), ..Setup::default() }
    }

    #[test]
    fn the_note_is_read_back_as_it_was_written() {
        let s = Saved { setup: den(), seen: 1_700_000_000, missing: [("b2".to_string(), 1)].into() };
        assert_eq!(Saved::from_text(&s.to_text()), Some(s));
        let twin = saved(twins());
        assert_eq!(Saved::from_text(&twin.to_text()), Some(twin));
    }

    #[test]
    fn a_note_that_is_not_ours_is_not_read() {
        assert_eq!(Saved::from_text(""), None, "no time");
        assert_eq!(Saved::from_text("room\tDen\n"), None, "no time");
        assert_eq!(Saved::from_text("seen\tsoon\n"), None);
        assert_eq!(Saved::from_text("seen\t5\nthis is not a note"), None);
        assert_eq!(Saved::from_text("seen\t5\nunit\tonly\ttwo\n"), None, "a unit line that is cut short");
        // a word we do not know is skipped, so a later version can add one
        assert_eq!(Saved::from_text("seen\t5\nspeaker\tx\nroom\tDen\n").unwrap().setup.rooms.values().map(|r| r.name.as_str()).collect::<Vec<_>>(), vec!["Den"]);
    }

    #[test]
    fn a_name_cannot_break_the_note_into_more_lines() {
        let setup = Setup { rooms: [room("a1", "Den\nsub\tFake\tx")].into(), ..Setup::default() };
        let back = Saved::from_text(&saved(setup).to_text()).unwrap();
        assert!(back.setup.subs.is_empty() && back.setup.rooms.len() == 1);
    }

    #[test]
    fn the_unit_id_is_never_in_the_note_only_its_fingerprint() {
        let key = unit_key("RINCON_5CAAFD1A2B3C01400");
        assert_eq!(key, unit_key(" RINCON_5CAAFD1A2B3C01400 "), "the same unit, the same key");
        assert_ne!(key, unit_key("RINCON_5CAAFD1A2B3D01400"));
        assert!(key.starts_with('u') && key.len() == 17 && !key.contains("5CAAFD") && !key.contains("5caafd"), "{key}");
        assert_eq!(unit_key(" "), "", "no id, no key");
        assert_eq!(key, "u8e0d5f78c3b738f6", "the same on every version, or every note would say its rooms are new");
    }

    #[test]
    fn a_note_from_an_older_version_reads_by_name_and_says_nothing_is_gone_or_new_after_the_update() {
        let old = "seen\t100\nmissing\t1\tAttic\nroom\tAttic\nroom\tDen\nroom\tKitchen\npair\tKitchen\nsurrounds\tDen\nsub\tDen\n";
        let note = Saved::from_text(old).unwrap();
        assert_eq!(note.setup.rooms.keys().collect::<Vec<_>>(), vec!["n:Attic", "n:Den", "n:Kitchen"]);
        assert_eq!(note.missing, [("n:Attic".to_string(), 1)].into(), "the count of a room that was held is kept");
        // the check now sees the same rooms, with their ids
        let (state, kept) = track(Some(&note), &den(), 200, 0);
        let SetupState::Changed { changes, .. } = state else { panic!("Attic is still missing, so it is gone now") };
        assert_eq!(changes, vec![Change { part: Part::Room, room: "Attic".into(), gone: true }], "only the room that was already missing");
        assert_eq!(kept.setup.rooms.keys().collect::<Vec<_>>(), vec!["a1", "b2"], "the rooms have their ids now");
        assert_eq!((kept.setup.pairs, kept.setup.surrounds, kept.setup.subs), (keys(&["b2"]), keys(&["a1"]), keys(&["a1"])), "and what they had");
        // without that room it is plainly the same
        let plain = Saved::from_text("seen\t100\nroom\tDen\nroom\tKitchen\npair\tKitchen\nsurrounds\tDen\nsub\tDen\n").unwrap();
        let (state, kept) = track(Some(&plain), &den(), 200, 0);
        assert_eq!((state, kept.seen), (SetupState::Same, 200));
        assert_eq!(track(Some(&kept), &den(), 300, 0).0, SetupState::Same, "and the note in the new format is read the same");
        // a thing that was lost before the update is still found
        let (state, _) = track(Some(&plain), &Setup { subs: BTreeSet::new(), ..den() }, 200, 0);
        let SetupState::Changed { changes, .. } = state else { panic!("changed") };
        assert_eq!(changes, vec![Change { part: Part::Sub, room: "Den".into(), gone: true }]);
    }

    #[test]
    fn an_older_note_with_two_rooms_of_one_name_does_not_cry_wolf() {
        let old = "seen\t100\nroom\tDen\nroom\tKitchen\nsub\tKitchen\n";
        let note = Saved::from_text(old).unwrap();
        let (state, kept) = track(Some(&note), &twins(), 200, 0);
        assert_eq!(state, SetupState::Same, "the sub is in the room that has it now");
        assert_eq!(kept.setup, twins());
        // and when neither of them has the sub, its loss is said once
        let (state, _) = track(Some(&note), &Setup { subs: BTreeSet::new(), ..twins() }, 200, 0);
        let SetupState::Changed { changes, .. } = state else { panic!("changed") };
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].part, Part::Sub);
    }

    #[test]
    fn a_version_before_this_one_reads_the_new_note_without_trouble() {
        let text = Saved { setup: twins(), seen: 7, missing: [("k1".to_string(), 1)].into() }.to_text();
        // what 0.5.0 keeps of it: the lines it knows, by name; the `unit` lines it skips
        let old_lines: String = text.lines().filter(|l| !l.starts_with("unit\t")).map(|l| format!("{l}\n")).collect();
        assert_eq!(old_lines, "seen\t7\nmissing\t1\tKitchen\nroom\tDen\nroom\tKitchen\nsub\tKitchen\n");
        // and the unknown word is one that every version since the note began skips
        assert!(text.lines().any(|l| l.starts_with("unit\t")));
        assert_eq!(Saved::from_text(&old_lines).unwrap().setup.rooms.len(), 2);
    }

    #[test]
    fn new_surround_speakers_say_to_run_trueplay_again_as_advice_and_a_new_sub_does_not() {
        let mut now = den();
        now.surrounds.insert("b2".into());
        now.subs.insert("b2".into());
        let lines = SetupReport { state: SetupState::Changed { when: "today".into(), changes: compare(&den(), &now) }, not_kept: None }.lines().join("\n");
        let surrounds: Vec<&str> = lines.lines().filter(|l| l.contains("surround")).collect();
        assert_eq!(surrounds.len(), 1, "{lines}");
        assert!(surrounds[0].contains("run Trueplay again in the Sonos app") && surrounds[0].contains("may not fit"), "advice, not a claim of a reset: {lines}");
        assert!(!lines.lines().filter(|l| l.contains("has a sub now")).any(|l| l.contains("Trueplay")), "{lines}");
    }

    #[test]
    fn a_pair_that_came_apart_and_a_sub_that_is_gone_are_found() {
        let mut now = den();
        now.pairs.clear();
        now.subs.clear();
        let changes = compare(&den(), &now);
        assert_eq!(changes, vec![Change { part: Part::Pair, room: "Kitchen".into(), gone: true }, Change { part: Part::Sub, room: "Den".into(), gone: true }]);
        // and the other way round
        let back = compare(&now, &den());
        assert!(back.iter().all(|c| !c.gone) && back.len() == 2);
    }

    #[test]
    fn a_room_that_is_gone_is_one_change_and_not_one_for_each_thing_in_it() {
        assert_eq!(compare(&den(), &without(&den(), "a1")), vec![Change { part: Part::Room, room: "Den".into(), gone: true }]);
        assert!(compare(&den(), &den()).is_empty());
    }

    #[test]
    fn two_rooms_with_one_name_are_two_rooms() {
        let one = twins();
        // both are at home, on one network: the masked address reads the same, so the last number tells them apart
        let before = saved(one.clone());
        // one Kitchen is lost: it was one room by name before, and went unnoticed
        let lost = without(&one, "k1");
        let (_, held) = track(Some(&before), &lost, 200, 0);
        assert_eq!(held.missing.get("k1"), Some(&1), "held, as any room that is missing once");
        let (state, kept) = track(Some(&held), &lost, 300, 0);
        let SetupState::Changed { changes, .. } = state else { panic!("changed") };
        assert_eq!(changes, vec![Change { part: Part::Room, room: "Kitchen (address ending in k1)".into(), gone: true }], "named by the end of its address, because two had the name and the masked address is the same");
        assert_eq!(kept.setup, lost);
        // the sub of one of them is lost
        let (state, _) = track(Some(&before), &Setup { subs: BTreeSet::new(), ..one.clone() }, 200, 0);
        let SetupState::Changed { changes, .. } = state else { panic!("changed") };
        assert_eq!(changes, vec![Change { part: Part::Sub, room: "Kitchen (address ending in k2)".into(), gone: true }]);
        // a pair or surrounds of one of them is new
        let mut more = one.clone();
        more.pairs.insert("k1".into());
        assert_eq!(compare(&one, &more), vec![Change { part: Part::Pair, room: "Kitchen (address ending in k1)".into(), gone: false }]);
        // on two networks the masked address is enough
        let mut apart = one.clone();
        apart.rooms.get_mut("k2").unwrap().address = "192.168.2.x".into();
        assert_eq!(compare(&apart, &without(&apart, "k2"))[0].room, "Kitchen (192.168.2.x)");
        // and when nothing tells them apart the name is all there is
        let mut same = one.clone();
        same.rooms.get_mut("k1").unwrap().end = String::new();
        same.rooms.get_mut("k2").unwrap().end = String::new();
        assert_eq!(compare(&same, &without(&same, "k2"))[0].room, "Kitchen");
        // a room alone with its name is named plainly
        assert_eq!(compare(&twins(), &without(&twins(), "d1")), vec![Change { part: Part::Room, room: "Den".into(), gone: true }]);
    }

    #[test]
    fn a_room_that_is_renamed_is_the_same_room_and_a_replaced_speaker_is_a_room_gone_and_a_new_one() {
        let note = saved(den());
        let mut renamed = den();
        renamed.rooms.get_mut("a1").unwrap().name = "Study".into();
        let (state, kept) = track(Some(&note), &renamed, 200, 0);
        assert_eq!(state, SetupState::Same);
        assert_eq!(kept.setup.rooms["a1"].name, "Study", "the new name is kept");
        // a new speaker (a new id) in the same room: the old one is held, the new one is new
        let mut replaced = den();
        replaced.rooms.remove("a1");
        replaced.rooms.insert("a9".into(), Room { name: "Den".into(), address: "192.168.1.x".into(), end: "a9".into() });
        let (state, held) = track(Some(&note), &replaced, 200, 0);
        let SetupState::Changed { changes, .. } = state else { panic!("changed") };
        assert_eq!(changes, vec![Change { part: Part::Room, room: "Den (address ending in a9)".into(), gone: false }], "the new one is said at once");
        let (state, _) = track(Some(&held), &replaced, 300, 0);
        let SetupState::Changed { changes, .. } = state else { panic!("changed") };
        assert_eq!(changes, vec![Change { part: Part::Room, room: "Den (address ending in a1)".into(), gone: true }], "the old one after two checks");
    }

    #[test]
    fn the_state_names_the_last_time_it_was_whole() {
        assert_eq!(track(None, &den(), 5, 0).0, SetupState::First);
        let saved = Saved { setup: den(), seen: 86_400 + 3_600, missing: BTreeMap::new() };
        let (same, kept) = track(Some(&saved), &den(), 9, 0);
        assert_eq!((same, kept.seen), (SetupState::Same, 9));
        let mut now = den();
        now.subs.clear();
        let (state, kept) = track(Some(&saved), &now, 9, 3_600);
        let SetupState::Changed { when, changes } = state else { panic!("changed") };
        assert_eq!(when, "1970-01-02 02:00:00");
        assert_eq!(changes.len(), 1);
        assert_eq!(kept.setup, now, "the new setup is the one kept");
    }

    #[test]
    fn a_room_missing_once_changes_nothing_and_twice_in_a_row_is_gone() {
        let saved = saved(den());
        let without_den = without(&den(), "a1");
        // once: no message, the note keeps the room with what it had, and the time does not move
        let (state, once) = track(Some(&saved), &without_den, 200, 0);
        assert_eq!(state, SetupState::Same);
        assert_eq!((once.setup.clone(), once.seen, once.missing.get("a1")), (den(), 100, Some(&1)));
        // it is back: the count starts over and the time moves
        let (state, back) = track(Some(&once), &den(), 300, 0);
        assert_eq!((state, back.seen, back.missing.is_empty()), (SetupState::Same, 300, true));
        // twice in a row: gone, said once, and the time is the last time it was whole
        let (state, twice) = track(Some(&once), &without_den, 300, 0);
        let SetupState::Changed { when, changes } = state else { panic!("changed") };
        assert_eq!(when, "1970-01-01 00:01:40");
        assert_eq!(changes, vec![Change { part: Part::Room, room: "Den".into(), gone: true }]);
        assert!(!twice.setup.rooms.contains_key("a1") && twice.missing.is_empty() && twice.seen == 300);
        assert_eq!(track(Some(&twice), &without_den, 400, 0).0, SetupState::Same);
        // a held room still shows another change that is real
        let mut other = without_den.clone();
        other.pairs.clear();
        let (state, _) = track(Some(&saved), &other, 300, 0);
        let SetupState::Changed { changes, .. } = state else { panic!("changed") };
        assert_eq!(changes, vec![Change { part: Part::Pair, room: "Kitchen".into(), gone: true }]);
    }
}
