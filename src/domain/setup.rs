//! Is the setup still what it was? (#209) The rooms, the stereo pairs, the surround speakers and the subs, kept between
//! two checks so the next one can say what changed and when it was last as before.
//!
//! Only names of rooms are kept, already cleaned by `scrub` when the speaker line was made. Nothing the speaker says
//! beyond that goes in: no address, no unit id, no network name.

use std::collections::BTreeSet;

use super::check::SpeakerLine;
use super::dropoff::stamp;
use crate::i18n::msg;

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

/// The setup as it was, and the last time a check saw it so. Times are seconds since 1970.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    pub setup: Setup,
    pub seen: u64,
}

fn one_line(name: &str) -> String {
    name.chars().filter(|c| !c.is_control()).collect()
}

impl Saved {
    /// The note as text for a file: one line for the time, then one line for each room, pair, surround and sub.
    pub fn to_text(&self) -> String {
        let mut out = format!("seen\t{}\n", self.seen);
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
        for line in text.lines().take(MOST_LINES) {
            let (word, name) = line.split_once('\t')?;
            let set = match word {
                "seen" => {
                    seen = Some(name.trim().parse().ok()?);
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
        Some(Saved { setup, seen: seen? })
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
    /// Not compared, because a speaker did not answer and its part of the setup is not known.
    NotCompared,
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
            SetupState::NotCompared => "not_compared",
        }
    }
}

/// The state from the note of before and the setup now. `offset` is the offset of local time from UTC, in seconds.
pub fn state(before: Option<&Saved>, now: &Setup, offset: i64) -> SetupState {
    match before {
        None => SetupState::First,
        Some(saved) if saved.setup == *now => SetupState::Same,
        Some(saved) => SetupState::Changed { when: stamp(saved.seen, offset), changes: compare(&saved.setup, now) },
    }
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
            SetupState::NotCompared => vec![msg!("check-setup-not-compared")],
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
        let saved = Saved { setup: den(), seen: 1_700_000_000 };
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
        let saved = Saved { setup: Setup { rooms: set(&["Den\nsub\tFake\tx"]), ..Setup::default() }, seen: 1 };
        let back = Saved::from_text(&saved.to_text()).unwrap();
        assert!(back.setup.subs.is_empty() && back.setup.rooms.len() == 1);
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
        assert_eq!(state(None, &den(), 0), SetupState::First);
        let saved = Saved { setup: den(), seen: 86_400 + 3_600 };
        assert_eq!(state(Some(&saved), &den(), 0), SetupState::Same);
        let mut now = den();
        now.subs.clear();
        let SetupState::Changed { when, changes } = state(Some(&saved), &now, 3_600) else { panic!("changed") };
        assert_eq!(when, "1970-01-02 02:00:00");
        assert_eq!(changes.len(), 1);
    }
}
