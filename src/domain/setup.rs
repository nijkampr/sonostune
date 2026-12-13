//! Is the setup still what it was? (#209) The rooms, the stereo pairs, the surround speakers and the subs, kept between
//! two checks so the next one can say what changed and when it was last as before.
//!
//! Only names of rooms are kept, already cleaned by `scrub` when the speaker line was made. Nothing the speaker says
//! beyond that goes in: no address, no unit id, no network name.

use std::collections::{BTreeMap, BTreeSet};

use super::check::SpeakerLine;
use super::dropoff::stamp;
use crate::i18n::{list_and, msg};

/// The most lines read back from the note: a note this long was not written by us.
const MOST_LINES: usize = 2000;

/// What the person made: which rooms there are and which of them have a pair, surrounds or a sub.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Setup {
    pub rooms: BTreeSet<String>,
    pub pairs: BTreeSet<String>,
    pub surrounds: BTreeSet<String>,
    pub subs: BTreeSet<String>,
}

impl Setup {
    /// The setup the speaker lines show.
    pub fn of(speakers: &[SpeakerLine]) -> Setup {
        let mut setup = Setup::default();
        for s in speakers.iter().filter(|s| !s.room.is_empty()) {
            setup.rooms.insert(s.room.clone());
            if s.pairing.stereo_pair {
                setup.pairs.insert(s.room.clone());
            }
            if s.pairing.surrounds {
                setup.surrounds.insert(s.room.clone());
            }
            if s.pairing.sub {
                setup.subs.insert(s.room.clone());
            }
        }
        setup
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
    /// Rooms of `setup` that the last checks did not find, and in how many checks in a row.
    pub missing: BTreeMap<String, u32>,
}

fn one_line(name: &str) -> String {
    name.chars().filter(|c| !c.is_control()).collect()
}

impl Saved {
    /// The note as text for a file: one line for the time, then one line for each room, pair, surround and sub.
    pub fn to_text(&self) -> String {
        let mut out = format!("seen\t{}\n", self.seen);
        for (room, n) in &self.missing {
            out.push_str(&format!("missing\t{n}\t{}\n", one_line(room)));
        }
        for (word, names) in [("room", &self.setup.rooms), ("pair", &self.setup.pairs), ("surrounds", &self.setup.surrounds), ("sub", &self.setup.subs)] {
            for name in names {
                out.push_str(&format!("{word}\t{}\n", one_line(name)));
            }
        }
        out
    }

    /// Read a note back. A note that has no time, or that is not ours, is None, and the next check starts a new one.
    pub fn from_text(text: &str) -> Option<Saved> {
        let mut setup = Setup::default();
        let mut seen = None;
        let mut missing = BTreeMap::new();
        for line in text.lines().take(MOST_LINES) {
            let (word, name) = line.split_once('\t')?;
            let set = match word {
                "seen" => {
                    seen = Some(name.trim().parse().ok()?);
                    continue;
                }
                "missing" => {
                    let (n, room) = name.split_once('\t')?;
                    missing.insert(room.to_string(), n.parse().ok()?);
                    continue;
                }
                "room" => &mut setup.rooms,
                "pair" => &mut setup.pairs,
                "surrounds" => &mut setup.surrounds,
                "sub" => &mut setup.subs,
                _ => continue,
            };
            set.insert(name.to_string());
        }
        Some(Saved { setup, seen: seen?, missing })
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
/// pair, surrounds and sub are not listed again.
pub fn compare(before: &Setup, now: &Setup) -> Vec<Change> {
    let mut out = Vec::new();
    for (gone, from, to) in [(true, before, now), (false, now, before)] {
        for room in from.rooms.difference(&to.rooms) {
            out.push(Change { part: Part::Room, room: room.clone(), gone });
        }
        for (part, a, b) in [(Part::Pair, &from.pairs, &to.pairs), (Part::Surrounds, &from.surrounds, &to.surrounds), (Part::Sub, &from.subs, &to.subs)] {
            for room in a.difference(b).filter(|r| to.rooms.contains(*r) && from.rooms.contains(*r)) {
                out.push(Change { part, room: room.clone(), gone });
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
    let mut kept = now.clone();
    let mut missing = BTreeMap::new();
    for room in saved.setup.rooms.difference(&now.rooms) {
        let n = saved.missing.get(room).copied().unwrap_or(0) + 1;
        if n < MISSING_AFTER {
            missing.insert(room.clone(), n);
            kept.rooms.insert(room.clone());
            for (from, to) in [(&saved.setup.pairs, &mut kept.pairs), (&saved.setup.surrounds, &mut kept.surrounds), (&saved.setup.subs, &mut kept.subs)] {
                if from.contains(room) {
                    to.insert(room.clone());
                }
            }
        }
    }
    let state = if kept == saved.setup { SetupState::Same } else { SetupState::Changed { when: stamp(saved.seen, offset), changes: compare(&saved.setup, &kept) } };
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

    fn set(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    fn den() -> Setup {
        Setup { rooms: set(&["Den", "Kitchen"]), pairs: set(&["Kitchen"]), surrounds: set(&["Den"]), subs: set(&["Den"]) }
    }

    #[test]
    fn the_note_is_read_back_as_it_was_written() {
        let saved = Saved { setup: den(), seen: 1_700_000_000, missing: [("Attic".to_string(), 1)].into() };
        assert_eq!(Saved::from_text(&saved.to_text()), Some(saved));
    }

    #[test]
    fn a_note_that_is_not_ours_is_not_read() {
        assert_eq!(Saved::from_text(""), None, "no time");
        assert_eq!(Saved::from_text("room\tDen\n"), None, "no time");
        assert_eq!(Saved::from_text("seen\tsoon\n"), None);
        assert_eq!(Saved::from_text("seen\t5\nthis is not a note"), None);
        // a word we do not know is skipped, so a later version can add one
        assert_eq!(Saved::from_text("seen\t5\nspeaker\tx\nroom\tDen\n").unwrap().setup.rooms, set(&["Den"]));
    }

    #[test]
    fn a_name_cannot_break_the_note_into_more_lines() {
        let saved = Saved { setup: Setup { rooms: set(&["Den\nsub\tFake\tx"]), ..Setup::default() }, seen: 1, missing: BTreeMap::new() };
        let back = Saved::from_text(&saved.to_text()).unwrap();
        assert!(back.setup.subs.is_empty() && back.setup.rooms.len() == 1);
    }

    #[test]
    fn new_surround_speakers_say_to_run_trueplay_again_as_advice_and_a_new_sub_does_not() {
        let mut now = den();
        now.surrounds.insert("Kitchen".into());
        now.subs.insert("Kitchen".into());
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
        let mut now = den();
        now.rooms.remove("Den");
        now.surrounds.clear();
        now.subs.clear();
        assert_eq!(compare(&den(), &now), vec![Change { part: Part::Room, room: "Den".into(), gone: true }]);
        assert!(compare(&den(), &den()).is_empty());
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
        let saved = Saved { setup: den(), seen: 100, missing: BTreeMap::new() };
        let mut without_den = den();
        without_den.rooms.remove("Den");
        without_den.surrounds.clear();
        without_den.subs.clear();
        // once: no message, the note keeps the room with what it had, and the time does not move
        let (state, once) = track(Some(&saved), &without_den, 200, 0);
        assert_eq!(state, SetupState::Same);
        assert_eq!((once.setup.clone(), once.seen, once.missing.get("Den")), (den(), 100, Some(&1)));
        // it is back: the count starts over and the time moves
        let (state, back) = track(Some(&once), &den(), 300, 0);
        assert_eq!((state, back.seen, back.missing.is_empty()), (SetupState::Same, 300, true));
        // twice in a row: gone, said once, and the time is the last time it was whole
        let (state, twice) = track(Some(&once), &without_den, 300, 0);
        let SetupState::Changed { when, changes } = state else { panic!("changed") };
        assert_eq!(when, "1970-01-01 00:01:40");
        assert_eq!(changes, vec![Change { part: Part::Room, room: "Den".into(), gone: true }]);
        assert!(!twice.setup.rooms.contains("Den") && twice.missing.is_empty() && twice.seen == 300);
        assert_eq!(track(Some(&twice), &without_den, 400, 0).0, SetupState::Same);
        // a held room still shows another change that is real
        let mut other = without_den.clone();
        other.pairs.clear();
        let (state, _) = track(Some(&saved), &other, 300, 0);
        let SetupState::Changed { changes, .. } = state else { panic!("changed") };
        assert_eq!(changes, vec![Change { part: Part::Pair, room: "Kitchen".into(), gone: true }]);
    }
}
