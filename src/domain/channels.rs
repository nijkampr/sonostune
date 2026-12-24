//! Which speaker does which job in a room (#273): front, left rear, right rear, Sub, the left or right of a stereo pair.
//!
//! The speaker gives this in its room layout, as a map like `RINCON_A:LF,RF;RINCON_B:SW;RINCON_C:LR;RINCON_D:RR` (the
//! unit, then the channels it plays). This is the one place that reads such a map. A channel we do not know is a job we
//! do not know, never a guess, and a map that cannot be read is said so, never turned into a wrong layout.
//!
//! The unit ids in a map hold a hardware address: they are kept only to match a speaker with the same one later (in a
//! backup file) and never go into the check's report.

use super::check::scrub;
use super::dropoff::stamp;
use crate::i18n::msg;

/// The most speakers a room can have. A map with more is not one.
const MOST_SEATS: usize = 16;
/// The longest unit id we take.
const MOST_ID: usize = 64;

/// Which sides of the front a speaker plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Both,
}

/// What one speaker does in its room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    Front(Side),
    LeftRear,
    RightRear,
    Sub,
    /// The left speaker of a stereo pair.
    PairLeft,
    /// The right speaker of a stereo pair.
    PairRight,
    /// Channels we have no name for.
    Unknown,
}

impl Job {
    /// The job for the channels one unit has in the map ("LF,RF", "SW", "LR", "RR", "LF,LF", "RF,RF"). Anything else is `Unknown`.
    pub fn of_channels(channels: &str) -> Job {
        let mut list: Vec<&str> = channels.split(',').map(str::trim).collect();
        list.sort_unstable();
        match list.as_slice() {
            ["SW"] | ["SW", "SW"] => Job::Sub,
            ["LF", "RF"] => Job::Front(Side::Both),
            ["LF"] => Job::Front(Side::Left),
            ["RF"] => Job::Front(Side::Right),
            ["LF", "LF"] => Job::PairLeft,
            ["RF", "RF"] => Job::PairRight,
            ["LR"] => Job::LeftRear,
            ["RR"] => Job::RightRear,
            _ => Job::Unknown,
        }
    }

    /// The word in a backup file and in the JSON. Fixed, never translated.
    pub fn key(self) -> &'static str {
        match self {
            Job::Front(Side::Both) => "front",
            Job::Front(Side::Left) => "front-left",
            Job::Front(Side::Right) => "front-right",
            Job::LeftRear => "left-rear",
            Job::RightRear => "right-rear",
            Job::Sub => "sub",
            Job::PairLeft => "pair-left",
            Job::PairRight => "pair-right",
            Job::Unknown => "unknown",
        }
    }

    /// The job for a word from a backup file. A word we do not know (from a newer version) is `Unknown`.
    pub fn from_key(key: &str) -> Job {
        [Job::Front(Side::Both), Job::Front(Side::Left), Job::Front(Side::Right), Job::LeftRear, Job::RightRear, Job::Sub, Job::PairLeft, Job::PairRight]
            .into_iter()
            .find(|j| j.key() == key)
            .unwrap_or(Job::Unknown)
    }

    /// A label for the job, shown before a colon.
    pub fn title(self) -> String {
        msg!("layout-job", job = self.key())
    }

    /// Where the job comes in the list: the front first, the Sub last.
    fn rank(self) -> u8 {
        match self {
            Job::Front(_) => 0,
            Job::PairLeft | Job::PairRight => 1,
            Job::LeftRear | Job::RightRear => 2,
            Job::Sub => 3,
            Job::Unknown => 4,
        }
    }
}

/// One unit of a room and its job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seat {
    /// The unit id. Never shown.
    pub unit: String,
    pub job: Job,
}

/// What a speaker's map says about its room.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Channels {
    /// The speaker gives no map: a speaker on its own.
    #[default]
    None,
    /// The speaker gives a map that cannot be read.
    Unreadable,
    Map(Vec<Seat>),
}

impl Channels {
    /// Read the text of a map. Nothing (or only white space) is `None`. An entry with no unit or no colon, a unit id that is
    /// not plain letters, digits, dashes and underscores, a unit twice and too many units are `Unreadable`.
    pub fn read(map: Option<&str>) -> Channels {
        let map = map.map(str::trim).unwrap_or_default();
        if map.is_empty() {
            return Channels::None;
        }
        let mut seats: Vec<Seat> = Vec::new();
        for entry in map.split(';').map(str::trim).filter(|e| !e.is_empty()) {
            let Some((unit, channels)) = entry.split_once(':') else { return Channels::Unreadable };
            let unit = unit.trim();
            let plain = !unit.is_empty() && unit.len() <= MOST_ID && unit.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
            if !plain || seats.iter().any(|s| s.unit == unit) || seats.len() >= MOST_SEATS {
                return Channels::Unreadable;
            }
            seats.push(Seat { unit: unit.to_string(), job: Job::of_channels(channels) });
        }
        if seats.is_empty() { Channels::Unreadable } else { Channels::Map(seats) }
    }

    /// The units and their jobs. Empty for no map and for one that cannot be read.
    pub fn seats(&self) -> &[Seat] {
        match self {
            Channels::Map(seats) => seats,
            _ => &[],
        }
    }
}

/// One speaker of a room, as it is shown: the job, the model when the speaker told us, and whether it answers now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub job: Job,
    /// Cleaned like every name in the report. Empty when we do not know it.
    pub model: String,
    /// False when the map names it but the network does not show it now.
    pub found: bool,
}

/// What each speaker of a room does, ready to show.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    /// Nothing to say: no map.
    #[default]
    Nothing,
    Unreadable,
    Places(Vec<Place>),
}

impl Layout {
    /// The layout of a room from its map. `model_of` gives the model of a unit the network shows, None for one it does not.
    pub fn of(channels: &Channels, model_of: &dyn Fn(&str) -> Option<String>) -> Layout {
        match channels {
            Channels::None => Layout::Nothing,
            Channels::Unreadable => Layout::Unreadable,
            Channels::Map(seats) => {
                let mut places: Vec<Place> = seats
                    .iter()
                    .map(|s| {
                        let model = model_of(&s.unit);
                        Place { job: s.job, found: model.is_some(), model: model.map(|m| scrub(&m)).unwrap_or_default() }
                    })
                    .collect();
                places.sort_by_key(|p| p.job.rank());
                Layout::Places(places)
            }
        }
    }

    /// Is there something to tell? A speaker alone in its room (one front speaker, found) says nothing a person did not know.
    fn worth_saying(&self) -> bool {
        match self {
            Layout::Nothing => false,
            Layout::Unreadable => true,
            Layout::Places(p) => p.len() > 1 || p.iter().any(|p| !p.found || p.job != Job::Front(Side::Both)),
        }
    }
}

/// What is different between a layout now and an earlier one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Difference {
    /// A speaker that had this job is not part of the room now.
    Gone(Job),
    /// A speaker that was not part of the room then has this job now.
    Added(Job),
    /// Two speakers have traded jobs (left and right swapped).
    Swapped(Job, Job),
    /// One speaker has another job.
    Changed { was: Job, now: Job },
}

impl Difference {
    /// The word in the JSON. Fixed, never translated.
    pub fn key(self) -> &'static str {
        match self {
            Difference::Gone(_) => "gone",
            Difference::Added(_) => "added",
            Difference::Swapped(..) => "swapped",
            Difference::Changed { .. } => "changed",
        }
    }

    /// The jobs it is about: the one, or the two (the old one, then the new one; the two that traded).
    pub fn jobs(self) -> (Job, Option<Job>) {
        match self {
            Difference::Gone(j) | Difference::Added(j) => (j, None),
            Difference::Swapped(a, b) => (a, Some(b)),
            Difference::Changed { was, now } => (was, Some(now)),
        }
    }

    /// The difference in a sentence.
    pub fn text(self) -> String {
        match self {
            Difference::Gone(job) => msg!("layout-diff-gone", title = job.title()),
            Difference::Added(job) => msg!("layout-diff-added", title = job.title()),
            Difference::Swapped(a, b) => msg!("layout-diff-swapped", first = a.title(), second = b.title()),
            Difference::Changed { was, now } => msg!("layout-diff-changed", was = was.title(), now = now.title()),
        }
    }
}

/// What changed from `then` to `now`, matching the speakers by their unit id. Two speakers that traded jobs are one `Swapped`.
pub fn compare(now: &[Seat], then: &[Seat]) -> Vec<Difference> {
    let mut out = Vec::new();
    let mut moved: Vec<(Job, Job)> = Vec::new();
    for old in then {
        match now.iter().find(|n| n.unit == old.unit) {
            None => out.push(Difference::Gone(old.job)),
            Some(n) if n.job != old.job => moved.push((old.job, n.job)),
            Some(_) => {}
        }
    }
    let mut i = 0;
    while i < moved.len() {
        let (was, is) = moved[i];
        if let Some(j) = (i + 1..moved.len()).find(|&j| moved[j] == (is, was)) {
            out.push(Difference::Swapped(was, is));
            moved.remove(j);
        } else {
            out.push(Difference::Changed { was, now: is });
        }
        i += 1;
    }
    out.extend(now.iter().filter(|n| !then.iter().any(|o| o.unit == n.unit)).map(|n| Difference::Added(n.job)));
    out
}

/// The layout of a room compared with the one in a backup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Compared {
    /// When the backup was made, as a date and time on this computer's clock.
    pub when: String,
    pub differences: Vec<Difference>,
}

impl Compared {
    pub fn new(made: u64, offset: i64, differences: Vec<Difference>) -> Compared {
        Compared { when: stamp(made, offset), differences }
    }
}

/// The lines for a room in the report: each speaker with its job, and how it compares with the backup. Nothing for a speaker on
/// its own. The first line is not indented, the ones under it are.
pub fn lines(layout: &Layout, compared: Option<&Compared>) -> Vec<String> {
    let differs = compared.is_some_and(|c| !c.differences.is_empty());
    if !layout.worth_saying() && !differs {
        return Vec::new();
    }
    let mut out = Vec::new();
    match layout {
        Layout::Nothing => {}
        Layout::Unreadable => out.push(msg!("check-layout-unreadable")),
        Layout::Places(places) => {
            out.push(msg!("check-layout-heading"));
            for p in places {
                let title = p.job.title();
                out.push(format!("  {}", match (p.found, p.model.is_empty()) {
                    (false, _) => msg!("check-layout-missing", title = title),
                    (true, true) => msg!("check-layout-no-model", title = title),
                    (true, false) => msg!("check-layout-seat", title = title, model = p.model.as_str()),
                }));
            }
        }
    }
    if let Some(c) = compared {
        if c.differences.is_empty() {
            out.push(msg!("check-layout-same", when = c.when.as_str()));
        } else {
            out.push(msg!("check-layout-compared", when = c.when.as_str()));
            out.extend(c.differences.iter().map(|d| format!("  {}", d.text())));
        }
    }
    out
}

/// For a restore: the one note about a room whose layout is not the one in the backup, or None when it is the same. It says
/// nothing is changed. Swapped sides come first, then a speaker that is not part of the room, then anything else.
pub fn restore_note(room: &str, differences: &[Difference]) -> Option<String> {
    let what = if differences.iter().any(|d| matches!(d, Difference::Swapped(..))) {
        "swapped"
    } else if differences.iter().any(|d| matches!(d, Difference::Gone(_))) {
        "gone"
    } else if !differences.is_empty() {
        "other"
    } else {
        return None;
    };
    Some(msg!("backup-layout-differs", room = room, what = what))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seats(map: &str) -> Vec<Seat> {
        Channels::read(Some(map)).seats().to_vec()
    }

    #[test]
    fn every_channel_we_know_has_its_job_and_anything_else_is_unknown() {
        for (channels, job) in [
            ("LF,RF", Job::Front(Side::Both)),
            ("RF,LF", Job::Front(Side::Both)),
            ("LF", Job::Front(Side::Left)),
            ("RF", Job::Front(Side::Right)),
            ("LF,LF", Job::PairLeft),
            ("RF,RF", Job::PairRight),
            ("LR", Job::LeftRear),
            ("RR", Job::RightRear),
            ("SW", Job::Sub),
            // not guessed: a bar that plays a rear too, a unit with two rears, a word we have never seen, nothing
            ("LF,RF,SW", Job::Unknown),
            ("LR,RR", Job::Unknown),
            ("HF", Job::Unknown),
            ("", Job::Unknown),
            ("lf,rf", Job::Unknown),
        ] {
            assert_eq!(Job::of_channels(channels), job, "{channels:?}");
        }
    }

    #[test]
    fn a_map_is_read_in_the_order_it_is_given() {
        let s = seats("RINCON_A:LF,RF;RINCON_B:SW;RINCON_C:LR;RINCON_D:RR");
        assert_eq!(s.iter().map(|s| (s.unit.as_str(), s.job)).collect::<Vec<_>>(), [("RINCON_A", Job::Front(Side::Both)), ("RINCON_B", Job::Sub), ("RINCON_C", Job::LeftRear), ("RINCON_D", Job::RightRear)]);
        // two Subs, and a stereo pair with a Sub
        assert_eq!(seats("A:LF,RF;S1:SW;S2:SW").iter().filter(|s| s.job == Job::Sub).count(), 2);
        assert_eq!(seats("A:LF,LF;B:RF,RF;S:SW").iter().map(|s| s.job).collect::<Vec<_>>(), [Job::PairLeft, Job::PairRight, Job::Sub]);
        // a trailing semicolon and spaces are fine
        assert_eq!(seats(" A:LF,RF ; B:SW ;").len(), 2);
    }

    #[test]
    fn no_map_is_none_and_a_map_that_makes_no_sense_is_unreadable() {
        for none in [None, Some(""), Some("   ")] {
            assert_eq!(Channels::read(none), Channels::None, "{none:?}");
        }
        let too_many = (0..17).map(|i| format!("U{i}:SW")).collect::<Vec<_>>().join(";");
        let long_id = format!("{}:SW", "A".repeat(65));
        for bad in ["garbage", "A", ":LF,RF", "A:LF,RF;B", "A:LF,RF;A:SW", "A B:SW", "A=1:SW", ";", " ; ", too_many.as_str(), long_id.as_str(), "RINCON_\u{1b}[2J:SW"] {
            assert_eq!(Channels::read(Some(bad)), Channels::Unreadable, "{bad:?}");
        }
        assert!(Channels::read(Some("garbage")).seats().is_empty());
    }

    #[test]
    fn the_words_for_a_job_read_back() {
        for job in [Job::Front(Side::Both), Job::Front(Side::Left), Job::Front(Side::Right), Job::LeftRear, Job::RightRear, Job::Sub, Job::PairLeft, Job::PairRight, Job::Unknown] {
            assert_eq!(Job::from_key(job.key()), job);
        }
        assert_eq!(Job::from_key("height"), Job::Unknown);
        assert_eq!(Job::from_key(""), Job::Unknown);
    }

    #[test]
    fn a_missing_speaker_a_swap_a_new_job_and_a_new_speaker_are_told_apart() {
        let then = seats("A:LF,RF;B:SW;C:LR;D:RR");
        assert!(compare(&then, &then).is_empty());
        assert_eq!(compare(&seats("A:LF,RF;B:SW;C:LR"), &then), [Difference::Gone(Job::RightRear)]);
        assert_eq!(compare(&seats("A:LF,RF;B:SW;C:RR;D:LR"), &then), [Difference::Swapped(Job::LeftRear, Job::RightRear)]);
        assert_eq!(compare(&seats("A:LF,RF;B:SW;C:LR;D:LR"), &then), [Difference::Changed { was: Job::RightRear, now: Job::LeftRear }]);
        assert_eq!(compare(&seats("A:LF,RF;B:SW;C:LR;D:RR;E:SW"), &then), [Difference::Added(Job::Sub)]);
        // a pair that traded sides
        assert_eq!(compare(&seats("A:RF,RF;B:LF,LF"), &seats("A:LF,LF;B:RF,RF")), [Difference::Swapped(Job::PairLeft, Job::PairRight)]);
        // a layout that is gone altogether
        assert_eq!(compare(&[], &seats("A:LF,LF;B:RF,RF")), [Difference::Gone(Job::PairLeft), Difference::Gone(Job::PairRight)]);
    }

    #[test]
    fn a_restore_note_says_swapped_before_gone_before_the_rest_and_nothing_when_the_same() {
        assert_eq!(restore_note("Den", &[]), None);
        let swapped = restore_note("Den", &[Difference::Gone(Job::Sub), Difference::Swapped(Job::LeftRear, Job::RightRear)]).unwrap();
        assert!(swapped.contains("left and right are swapped"), "{swapped}");
        assert!(restore_note("Den", &[Difference::Gone(Job::Sub)]).unwrap().contains("is not part of the room now"));
        assert!(restore_note("Den", &[Difference::Added(Job::Sub)]).unwrap().contains("do not have the same jobs"));
        assert!(swapped.contains("never changes"), "{swapped}");
    }
}
