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
/// The command that makes a backup, for the texts that tell a person to type it. Never translated.
const BACKUP_COMMAND: &str = "sonostune backup";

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
    /// One unit that plays both rear channels (an Amp that drives both rear speakers).
    Rears,
    Sub,
    /// The left speaker of a stereo pair.
    PairLeft,
    /// The right speaker of a stereo pair.
    PairRight,
    /// Channels we have no name for.
    Unknown,
}

impl Job {
    /// The job for the channels one unit has in the map ("LF,RF", "SW", "LR,LTR", "RR,RTR", "LF,LF", "RF,RF", "LR,RR").
    ///
    /// Channel names seen on a real speaker (an Arc Ultra with a Sub 4 and two Era 300 rears): LF and RF (the front), SW (a
    /// Sub), LR and RR (the rears) and LTR and RTR (the upward, top rear channels of an Era 300, which come with LR and RR).
    /// Not seen by us, taken from older notes and other people's reports, and so only believed: LF,LF and RF,RF for the two
    /// halves of a stereo pair, SW,SW, and LR,RR in one unit (an Amp that drives both rears).
    ///
    /// A channel we have no name for does not change a job that is clear without it ("LR,XYZ" is the left rear). Channels
    /// that name no job, or that contradict each other ("LF,RF,SW": a front that is also a Sub), are `Unknown`. Case counts.
    pub fn of_channels(channels: &str) -> Job {
        let list: Vec<&str> = channels.split(',').map(str::trim).filter(|c| !c.is_empty()).collect();
        let count = |name: &str| list.iter().filter(|c| **c == name).count();
        let (sub, lf, rf, lr, rr) = (count("SW") > 0, count("LF"), count("RF"), count("LR") > 0, count("RR") > 0);
        let front = lf > 0 || rf > 0;
        let rear = lr || rr;
        // a job comes from one group of channels only
        if [sub, front, rear].iter().filter(|g| **g).count() != 1 {
            return Job::Unknown;
        }
        if sub {
            Job::Sub
        } else if rear {
            match (lr, rr) {
                (true, true) => Job::Rears,
                (true, false) => Job::LeftRear,
                _ => Job::RightRear,
            }
        } else {
            match (lf, rf) {
                (_, 0) if lf >= 2 => Job::PairLeft,
                (0, _) if rf >= 2 => Job::PairRight,
                (_, 0) => Job::Front(Side::Left),
                (0, _) => Job::Front(Side::Right),
                _ => Job::Front(Side::Both),
            }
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
            Job::Rears => "rears",
            Job::Sub => "sub",
            Job::PairLeft => "pair-left",
            Job::PairRight => "pair-right",
            Job::Unknown => "unknown",
        }
    }

    /// The job for a word from a backup file. A word we do not know (from a newer version) is `Unknown`.
    pub fn from_key(key: &str) -> Job {
        [Job::Front(Side::Both), Job::Front(Side::Left), Job::Front(Side::Right), Job::LeftRear, Job::RightRear, Job::Rears, Job::Sub, Job::PairLeft, Job::PairRight]
            .into_iter()
            .find(|j| j.key() == key)
            .unwrap_or(Job::Unknown)
    }

    /// A label for the job, shown before a colon.
    pub fn title(self) -> String {
        msg!("layout-job", job = self.key())
    }

    /// Where the job comes in the list: the front first, left before right, the Sub last.
    fn rank(self) -> u8 {
        match self {
            Job::Front(Side::Both) => 0,
            Job::Front(Side::Left) => 1,
            Job::Front(Side::Right) => 2,
            Job::PairLeft => 3,
            Job::PairRight => 4,
            Job::LeftRear => 5,
            Job::RightRear => 6,
            Job::Rears => 7,
            Job::Sub => 8,
            Job::Unknown => 9,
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
    /// The room's layout could not be read from the network just now, so we do not know whether there is a map. This is not
    /// "a speaker on its own": nothing is said about the room's speakers.
    NotRead,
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

    /// The seats of the room to compare, or None when there is nothing to compare (a map that cannot be read, a layout that was
    /// not read). No map is the main unit `main` alone: it is always in its own room, so a bar whose Sub was taken out is a bar
    /// alone, never a room with nobody in it.
    pub fn seats_for(&self, main: &str) -> Option<Vec<Seat>> {
        match self {
            Channels::None => Some(vec![Seat { unit: main.to_string(), job: Job::Front(Side::Both) }]),
            Channels::Map(seats) => Some(seats.clone()),
            Channels::Unreadable | Channels::NotRead => None,
        }
    }

    /// The units and their jobs. Empty for no map and for one that cannot be read.
    pub fn seats(&self) -> &[Seat] {
        match self {
            Channels::Map(seats) => seats,
            _ => &[],
        }
    }
}

/// What the network says about a speaker the map names. Three different things, never lumped into one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    /// It answers.
    Answers,
    /// The room's layout lists it, with an address, but it does not answer there (off, unplugged, or out of reach).
    Silent,
    /// The map names it but the room's layout does not list it.
    NotListed,
}

impl Presence {
    /// The word in the JSON. Fixed, never translated.
    pub fn key(self) -> &'static str {
        match self {
            Presence::Answers => "answers",
            Presence::Silent => "silent",
            Presence::NotListed => "not_listed",
        }
    }
}

/// What the check found out about one unit the map names: its model when it answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unit {
    Answers { model: String },
    Silent,
    NotListed,
}

/// One speaker of a room, as it is shown: the job, the model when the speaker told us, and whether it answers now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub job: Job,
    /// Cleaned like every name in the report. Empty when we do not know it.
    pub model: String,
    pub presence: Presence,
}

/// What each speaker of a room does, ready to show.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    /// Nothing to say: no map.
    #[default]
    Nothing,
    Unreadable,
    /// The room's layout could not be read from the network just now.
    NotRead,
    Places(Vec<Place>),
}

impl Layout {
    /// The layout of a room from its map. `unit_is` says what the network shows of each unit the map names.
    pub fn of(channels: &Channels, unit_is: &dyn Fn(&str) -> Unit) -> Layout {
        match channels {
            Channels::None => Layout::Nothing,
            Channels::Unreadable => Layout::Unreadable,
            Channels::NotRead => Layout::NotRead,
            Channels::Map(seats) => {
                let mut places: Vec<Place> = seats
                    .iter()
                    .map(|s| match unit_is(&s.unit) {
                        Unit::Answers { model } => Place { job: s.job, presence: Presence::Answers, model: scrub(&model) },
                        Unit::Silent => Place { job: s.job, presence: Presence::Silent, model: String::new() },
                        Unit::NotListed => Place { job: s.job, presence: Presence::NotListed, model: String::new() },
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
            Layout::Unreadable | Layout::NotRead => true,
            Layout::Places(p) => p.len() > 1 || p.iter().any(|p| p.presence != Presence::Answers || p.job != Job::Front(Side::Both)),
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
            Difference::Swapped(a, b) => msg!("layout-diff-swapped", kind = swapped_kind(a, b)),
            Difference::Changed { was, now } => msg!("layout-diff-changed", was = was.title(), now = now.title()),
        }
    }
}

/// What two jobs that traded places are, as a fixed key for the message: the two rears, the two halves of a pair, the two
/// front sides, or two others. Left before right, in either order of the two.
fn swapped_kind(a: Job, b: Job) -> &'static str {
    let is = |x: Job, y: Job| (a == x && b == y) || (a == y && b == x);
    if is(Job::LeftRear, Job::RightRear) {
        "rears"
    } else if is(Job::PairLeft, Job::PairRight) {
        "pair"
    } else if is(Job::Front(Side::Left), Job::Front(Side::Right)) {
        "front"
    } else {
        "other"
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

/// The oldest and the newest date a backup can say it was made on and be believed: from 2001 to 2100. Anything else is no date.
const DATES: std::ops::RangeInclusive<u64> = 1_000_000_000..=4_102_444_800;

/// What we know of which backup it is, as a fixed key for the messages that name it: both the file name and when it was made,
/// only the file, only the date, or neither. Each message chooses its own words for the four.
fn known(file: &str, when: &str) -> &'static str {
    match (file.is_empty(), when.is_empty()) {
        (false, false) => "both",
        (false, true) => "file",
        (true, false) => "when",
        (true, true) => "none",
    }
}

/// When a backup was made, or empty when it does not say or says something that cannot be right.
fn made_on(made: u64, offset: i64) -> String {
    if DATES.contains(&made) { stamp(made, offset) } else { String::new() }
}

/// The layout of a room compared with the one in a backup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Compared {
    /// When the backup was made, as a date and time on this computer's clock. Empty when the backup does not say.
    pub when: String,
    /// The name of the backup file, without its folder, cleaned like every name in the report. Empty when we do not know it.
    pub file: String,
    pub differences: Vec<Difference>,
}

impl Compared {
    pub fn new(made: u64, offset: i64, file: Option<&str>, differences: Vec<Difference>) -> Compared {
        Compared { when: made_on(made, offset), file: file.map(scrub).unwrap_or_default(), differences }
    }
}

/// Why a backup that was given was not compared with the layouts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The file could not be read: damaged, or made by a newer sonostune.
    Unreadable,
    /// No speaker answered, so there was nothing to compare: none was found, or none could be described.
    NoAnswer,
    /// Speakers were found but none takes commands (for example their UPnP setting is off), so there was nothing to compare.
    /// Also the reason for one speaker that was left out while others were compared.
    NoCommands,
    /// None of the rooms we see is in the backup.
    NoRooms,
    /// The rooms are there, but the backup does not say which speaker does which job (it is from an older sonostune).
    NoLayout,
    /// One speaker's room is not in the backup at all, while other rooms were compared.
    NotInBackup,
}

impl Why {
    /// The word in the JSON. Fixed, never translated.
    pub fn key(self) -> &'static str {
        match self {
            Why::Unreadable => "unreadable",
            Why::NoAnswer => "no_answer",
            Why::NoCommands => "no_commands",
            Why::NoRooms => "no_rooms",
            Why::NoLayout => "no_layout",
            Why::NotInBackup => "not_in_backup",
        }
    }
}

/// A backup that was given and that nothing was compared with, and why: one line in the report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotCompared {
    pub why: Why,
    /// The file name, when we know it.
    pub file: String,
    /// When the backup was made, empty when we do not know.
    pub when: String,
}

impl NotCompared {
    pub fn new(why: Why, made: u64, offset: i64, file: Option<&str>) -> NotCompared {
        NotCompared { why, file: file.map(scrub).unwrap_or_default(), when: made_on(made, offset) }
    }

    pub fn text(&self) -> String {
        let (known, file, when) = (known(&self.file, &self.when), self.file.as_str(), self.when.as_str());
        match self.why {
            Why::Unreadable => msg!("check-backup-unreadable", known = known, file = file, when = when, command = BACKUP_COMMAND),
            Why::NoAnswer => msg!("check-backup-no-answer", known = known, file = file, when = when),
            Why::NoCommands => msg!("check-backup-no-commands", known = known, file = file, when = when),
            Why::NoRooms => msg!("check-backup-no-rooms", known = known, file = file, when = when),
            Why::NoLayout => msg!("check-backup-no-layout", known = known, file = file, when = when, command = BACKUP_COMMAND),
            Why::NotInBackup => msg!("check-room-not-in-backup", known = known, file = file, when = when, command = BACKUP_COMMAND),
        }
    }

    /// The same for one speaker in a report that did compare the others: this one was left out, because it takes no commands
    /// or because the backup has no layout for its room.
    pub fn text_for_the_speaker(&self) -> String {
        let (known, file, when) = (known(&self.file, &self.when), self.file.as_str(), self.when.as_str());
        match self.why {
            Why::NoLayout => msg!("check-room-no-layout", known = known, file = file, when = when, command = BACKUP_COMMAND),
            Why::NotInBackup => msg!("check-room-not-in-backup", known = known, file = file, when = when, command = BACKUP_COMMAND),
            _ => msg!("check-room-not-compared", known = known, file = file, when = when),
        }
    }
}

/// Which changes of the setup note a set of differences says completely, so the note does not say them a second time, as
/// (part, whether it is gone). A Sub that is gone is said by its line, and so is a Sub that is new when it is the only one. Surround
/// speakers that are gone are said when the backup had them all: the left and the right rear, or the one speaker that plays
/// both. A stereo pair that came apart is said when both its halves are in the lines (one gone or changed, and the other too).
/// When the backup knew only one of two rears, the other is told by nobody, and the note still says it.
pub fn told_in_the_note(differences: &[Difference]) -> Vec<(super::setup::Part, bool)> {
    use super::setup::Part;
    let gone = |job: Job| differences.contains(&Difference::Gone(job));
    // the pair halves the backup had that are not halves now: gone, or doing another job
    let was_half = |job: Job| gone(job) || differences.iter().any(|d| matches!(d, Difference::Changed { was, .. } if *was == job));
    let mut out = Vec::new();
    if gone(Job::Sub) {
        out.push((Part::Sub, true));
    }
    // one Sub that is new and none that went: with another Sub gone it is a replaced Sub, and the note says something else
    if !gone(Job::Sub) && differences.iter().filter(|d| **d == Difference::Added(Job::Sub)).count() == 1 {
        out.push((Part::Sub, false));
    }
    if gone(Job::Rears) || (gone(Job::LeftRear) && gone(Job::RightRear)) {
        out.push((Part::Surrounds, true));
    }
    if was_half(Job::PairLeft) && was_half(Job::PairRight) {
        out.push((Part::Pair, true));
    }
    out
}

/// "The speakers do the same jobs as in your backup ...", or for a speaker alone in its room, "This speaker does the same job".
fn same_as(c: &Compared, alone: bool) -> String {
    let (known, file, when) = (known(&c.file, &c.when), c.file.as_str(), c.when.as_str());
    if alone { msg!("check-layout-same-alone", known = known, file = file, when = when) } else { msg!("check-layout-same", known = known, file = file, when = when) }
}

/// What changed in a room, when the unit that answers (`main`) may not be in the map now: a speaker that answered this check
/// in this room is never called gone, so the main unit is left out of the backup's side when the map does not list it.
pub fn compare_in_room(main: &str, now: &[Seat], then: &[Seat]) -> Vec<Difference> {
    if now.iter().any(|s| s.unit == main) {
        return compare(now, then);
    }
    let then: Vec<Seat> = then.iter().filter(|s| s.unit != main).cloned().collect();
    compare(now, &then)
}

/// The lines for a room in the report: each speaker with its job, and how it compares with the backup. Nothing for a speaker on
/// its own. The first line is not indented, the ones under it are.
pub fn lines(layout: &Layout, compared: Option<&Compared>) -> Vec<String> {
    let differs = compared.is_some_and(|c| !c.differences.is_empty());
    // alone in the room: nothing to list, but a backup that has it is still said to match
    let alone = !matches!(layout, Layout::Places(p) if p.len() > 1);
    if !layout.worth_saying() && !differs {
        return compared.map(|c| vec![same_as(c, alone)]).unwrap_or_default();
    }
    let mut out = Vec::new();
    match layout {
        Layout::Nothing => {}
        Layout::Unreadable => out.push(msg!("check-layout-unreadable")),
        Layout::NotRead => out.push(msg!("check-layout-not-read")),
        Layout::Places(places) => {
            out.push(msg!("check-layout-heading"));
            for p in places {
                let title = p.job.title();
                out.push(format!("  {}", match (p.presence, p.model.is_empty()) {
                    (Presence::Silent, _) => msg!("check-layout-silent", title = title),
                    (Presence::NotListed, _) => msg!("check-layout-missing", title = title),
                    (Presence::Answers, true) => msg!("check-layout-no-model", title = title),
                    (Presence::Answers, false) => msg!("check-layout-seat", title = title, model = p.model.as_str()),
                }));
            }
        }
    }
    if let Some(c) = compared {
        if c.differences.is_empty() {
            out.push(same_as(c, alone));
        } else {
            out.push(msg!("check-layout-compared", known = known(&c.file, &c.when), file = c.file.as_str(), when = c.when.as_str()));
            out.extend(c.differences.iter().map(|d| format!("  {}", d.text())));
        }
    }
    out
}

/// For a restore: the lines about a room whose layout is not the one in the backup, or none when it is the same. The first says
/// nothing is changed, once; the rest are the differences, in the same words as the check uses.
pub fn restore_note(room: &str, differences: &[Difference]) -> Vec<String> {
    if differences.is_empty() {
        return Vec::new();
    }
    let mut out = vec![msg!("backup-layout-differs", room = room)];
    out.extend(differences.iter().map(|d| format!("  {}", d.text())));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The map of a real Arc Ultra with a Sub 4 and two Era 300 rears, with made up ids.
    const REAL: &str = "RINCON_A:LF,RF;RINCON_B:SW;RINCON_C:LR,LTR;RINCON_D:RR,RTR";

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
            // the real rears of an Era 300 have an upward channel too
            ("LR,LTR", Job::LeftRear),
            ("RR,RTR", Job::RightRear),
            ("LTR,LR", Job::LeftRear),
            // one unit for both rears (an Amp)
            ("LR,RR", Job::Rears),
            ("RR,LR", Job::Rears),
            // a channel we have no name for does not change a job that is clear without it
            ("LR,XYZ", Job::LeftRear),
            ("XYZ,RF,LF", Job::Front(Side::Both)),
            ("SW,XYZ", Job::Sub),
            ("SW", Job::Sub),
            ("SW,SW", Job::Sub),
            // not guessed: a bar that plays a rear too, a unit with two rears, a word we have never seen, nothing
            ("LF,RF,SW", Job::Unknown),
            ("LR,RR,LF", Job::Unknown),
            ("LF,LR", Job::Unknown),
            ("HF", Job::Unknown),
            ("LTR", Job::Unknown),
            ("LF,RF,LF", Job::Front(Side::Both)),
            ("", Job::Unknown),
            ("lf,rf", Job::Unknown),
        ] {
            assert_eq!(Job::of_channels(channels), job, "{channels:?}");
        }
    }

    #[test]
    fn a_map_is_read_in_the_order_it_is_given() {
        let s = seats(REAL);
        assert_eq!(s.iter().map(|s| (s.unit.as_str(), s.job)).collect::<Vec<_>>(), [("RINCON_A", Job::Front(Side::Both)), ("RINCON_B", Job::Sub), ("RINCON_C", Job::LeftRear), ("RINCON_D", Job::RightRear)]);
        // the same with bare rear channels
        assert_eq!(seats("A:LF,RF;B:SW;C:LR;D:RR").iter().map(|s| s.job).collect::<Vec<_>>(), [Job::Front(Side::Both), Job::Sub, Job::LeftRear, Job::RightRear]);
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
        for job in [Job::Front(Side::Both), Job::Front(Side::Left), Job::Front(Side::Right), Job::LeftRear, Job::RightRear, Job::Rears, Job::Sub, Job::PairLeft, Job::PairRight, Job::Unknown] {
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
    fn a_unit_answers_or_is_silent_or_is_not_listed_and_a_layout_not_read_has_no_places() {
        let map = Channels::read(Some(REAL));
        let layout = Layout::of(&map, &|unit| match unit {
            "RINCON_A" => Unit::Answers { model: "Sonos Arc Ultra".into() },
            "RINCON_B" => Unit::Silent,
            "RINCON_C" => Unit::NotListed,
            _ => Unit::Answers { model: "Sonos Era 300".into() },
        });
        let Layout::Places(places) = layout else { panic!("places") };
        assert_eq!(places.iter().map(|p| (p.job, p.presence)).collect::<Vec<_>>(), [(Job::Front(Side::Both), Presence::Answers), (Job::LeftRear, Presence::NotListed), (Job::RightRear, Presence::Answers), (Job::Sub, Presence::Silent)]);
        assert!(places.iter().filter(|p| p.presence != Presence::Answers).all(|p| p.model.is_empty()));
        assert_eq!([Presence::Answers, Presence::Silent, Presence::NotListed].map(Presence::key), ["answers", "silent", "not_listed"]);
        // a layout that could not be read is not a speaker on its own, and says nothing about any speaker
        assert_eq!(Layout::of(&Channels::NotRead, &|_| Unit::Silent), Layout::NotRead);
        assert_eq!(Layout::of(&Channels::None, &|_| Unit::Silent), Layout::Nothing);
        assert!(Channels::NotRead.seats().is_empty());
        let lines = lines(&Layout::NotRead, None);
        assert_eq!(lines.len(), 1);
    }

    #[test]
    fn a_restore_note_says_every_difference_in_the_words_of_the_check_and_that_nothing_is_changed_once() {
        assert!(restore_note("Den", &[]).is_empty());
        let said = |d: &[Difference]| restore_note("Den", d);
        // each difference on its own line, the same text the check gives
        for d in [
            Difference::Gone(Job::Sub),
            Difference::Added(Job::Sub),
            Difference::Swapped(Job::LeftRear, Job::RightRear),
            Difference::Swapped(Job::Sub, Job::LeftRear),
            Difference::Changed { was: Job::PairLeft, now: Job::Front(Side::Both) },
        ] {
            let lines = said(&[d]);
            assert_eq!(lines.len(), 2, "{lines:?}");
            assert!(lines[0].starts_with("In Den, the speakers are not set up the way they were in the backup.") && lines[0].contains("never changes"), "{lines:?}");
            assert_eq!(lines[1], format!("  {}", d.text()));
        }
        // a swap and a missing speaker are both told, and the Sub trading with a rear is not "left and right"
        let lines = said(&[Difference::Swapped(Job::LeftRear, Job::RightRear), Difference::Gone(Job::Sub), Difference::Swapped(Job::Sub, Job::LeftRear)]);
        assert_eq!(lines.len(), 4, "{lines:?}");
        assert!(lines[1].contains("left and the right rear speaker"), "{lines:?}");
        assert!(lines[2].starts_with("  Sub: it was part of this room"), "{lines:?}");
        assert!(lines[3].contains("Two speakers have swapped jobs"), "{lines:?}");
        assert_eq!(lines.iter().filter(|l| l.contains("never changes")).count(), 1, "said once");
    }

    #[test]
    fn a_layout_is_worth_saying_when_there_is_more_than_one_place_or_something_is_off_or_it_is_not_a_plain_front() {
        let place = |job, presence| Place { job, model: "Sonos X".into(), presence };
        let says = |places: Vec<Place>| !lines(&Layout::Places(places), None).is_empty();
        // one front speaker that answers: nothing a person did not know
        assert!(!says(vec![place(Job::Front(Side::Both), Presence::Answers)]));
        // each of the other clauses on its own
        assert!(says(vec![place(Job::Front(Side::Both), Presence::Answers), place(Job::Sub, Presence::Answers)]), "more than one place");
        assert!(says(vec![place(Job::Front(Side::Both), Presence::Silent)]), "does not answer");
        assert!(says(vec![place(Job::Front(Side::Both), Presence::NotListed)]), "not listed");
        assert!(says(vec![place(Job::Front(Side::Left), Presence::Answers)]), "not a plain front");
        assert!(says(vec![place(Job::Unknown, Presence::Answers)]), "a job we do not know");
        // nothing at all, and the layouts that say they are not known
        assert!(lines(&Layout::Nothing, None).is_empty());
        assert!(!lines(&Layout::Unreadable, None).is_empty() && !lines(&Layout::NotRead, None).is_empty());
    }

    #[test]
    fn only_a_sub_or_all_the_rears_the_backup_had_are_told_by_the_layout_lines() {
        use crate::domain::setup::Part;
        let gone = |jobs: &[Job]| jobs.iter().map(|j| Difference::Gone(*j)).collect::<Vec<_>>();
        assert_eq!(told_in_the_note(&gone(&[Job::Sub])), [(Part::Sub, true)]);
        assert_eq!(told_in_the_note(&gone(&[Job::LeftRear, Job::RightRear])), [(Part::Surrounds, true)]);
        assert_eq!(told_in_the_note(&gone(&[Job::Rears])), [(Part::Surrounds, true)]);
        assert_eq!(told_in_the_note(&gone(&[Job::Sub, Job::Rears])), [(Part::Sub, true), (Part::Surrounds, true)]);
        // one of two rears, a front, or one half of a pair: the note still says its part
        assert!(told_in_the_note(&gone(&[Job::LeftRear])).is_empty());
        assert!(told_in_the_note(&gone(&[Job::RightRear])).is_empty());
        assert!(told_in_the_note(&gone(&[Job::PairRight])).is_empty());
        assert!(told_in_the_note(&[Difference::Changed { was: Job::PairLeft, now: Job::Front(Side::Both) }]).is_empty());
        // a pair that came apart: each half gone, or one gone and the other alone now
        assert_eq!(told_in_the_note(&gone(&[Job::PairLeft, Job::PairRight])), [(Part::Pair, true)]);
        assert_eq!(told_in_the_note(&[Difference::Gone(Job::PairRight), Difference::Changed { was: Job::PairLeft, now: Job::Front(Side::Both) }]), [(Part::Pair, true)]);
        // swapped halves are not a pair that came apart
        assert!(told_in_the_note(&[Difference::Swapped(Job::PairLeft, Job::PairRight)]).is_empty());
        // one new Sub is said by its line; with a Sub gone, or two new ones, the note is not covered
        assert_eq!(told_in_the_note(&[Difference::Added(Job::Sub)]), [(Part::Sub, false)]);
        assert!(told_in_the_note(&[Difference::Added(Job::Sub), Difference::Added(Job::Sub)]).is_empty());
        assert_eq!(told_in_the_note(&[Difference::Added(Job::Sub), Difference::Gone(Job::Sub)]), [(Part::Sub, true)]);
        assert!(told_in_the_note(&[Difference::Added(Job::LeftRear), Difference::Changed { was: Job::Sub, now: Job::LeftRear }]).is_empty());
    }

    #[test]
    fn a_job_that_moved_one_way_is_a_change_and_not_a_swap() {
        // the left rear is now the right rear, and the right rear is now a Sub: nobody traded with anybody
        let then = [Seat { unit: "A".into(), job: Job::LeftRear }, Seat { unit: "B".into(), job: Job::RightRear }];
        let now = [Seat { unit: "A".into(), job: Job::RightRear }, Seat { unit: "B".into(), job: Job::Sub }];
        assert_eq!(compare(&now, &then), [Difference::Changed { was: Job::LeftRear, now: Job::RightRear }, Difference::Changed { was: Job::RightRear, now: Job::Sub }]);
        // two that really traded are one swap, and a third that moved on its own stays a change
        let then = [then[0].clone(), then[1].clone(), Seat { unit: "C".into(), job: Job::Sub }];
        let now = [Seat { unit: "A".into(), job: Job::RightRear }, Seat { unit: "B".into(), job: Job::LeftRear }, Seat { unit: "C".into(), job: Job::Unknown }];
        assert_eq!(compare(&now, &then), [Difference::Swapped(Job::LeftRear, Job::RightRear), Difference::Changed { was: Job::Sub, now: Job::Unknown }]);
    }

    #[test]
    fn a_speaker_that_answered_is_never_gone_even_when_the_map_does_not_list_it() {
        let then = [Seat { unit: "MAIN".into(), job: Job::Front(Side::Both) }, Seat { unit: "SUB".into(), job: Job::Sub }];
        // a map that names only the Sub: the main unit answered, so only the Sub is compared
        let now = [Seat { unit: "SUB".into(), job: Job::Sub }];
        assert!(compare_in_room("MAIN", &now, &then).is_empty());
        assert_eq!(compare(&now, &then), [Difference::Gone(Job::Front(Side::Both))], "the plain comparison would say it");
        // a map that lists it compares it like any other
        let now = [Seat { unit: "SUB".into(), job: Job::Sub }, Seat { unit: "MAIN".into(), job: Job::Front(Side::Left) }];
        assert_eq!(compare_in_room("MAIN", &now, &then), [Difference::Changed { was: Job::Front(Side::Both), now: Job::Front(Side::Left) }]);
        // another unit that is not listed is still gone
        assert_eq!(compare_in_room("MAIN", &[Seat { unit: "MAIN".into(), job: Job::Front(Side::Both) }], &then), [Difference::Gone(Job::Sub)]);
    }

    #[test]
    fn no_map_is_the_main_unit_alone_and_a_map_that_cannot_be_read_gives_nothing_to_compare() {
        assert_eq!(Channels::None.seats_for("A"), Some(vec![Seat { unit: "A".into(), job: Job::Front(Side::Both) }]));
        assert_eq!(Channels::read(Some(REAL)).seats_for("RINCON_A").map(|s| s.len()), Some(4));
        assert_eq!(Channels::Unreadable.seats_for("A"), None);
        assert_eq!(Channels::NotRead.seats_for("A"), None);
        // a bar whose Sub went: only the Sub is gone, the bar is not
        let then = Channels::read(Some("A:LF,RF;B:SW")).seats_for("A").unwrap();
        assert_eq!(compare(&Channels::None.seats_for("A").unwrap(), &then), [Difference::Gone(Job::Sub)]);
    }

    #[test]
    fn a_date_outside_a_sane_range_is_no_date() {
        for made in [0, 5, 999_999_999, 4_102_444_801, i64::MAX as u64, u64::MAX] {
            assert_eq!(Compared::new(made, 0, None, Vec::new()).when, "", "{made}");
        }
        assert_eq!(Compared::new(1_765_187_000, 0, None, Vec::new()).when, "2025-12-08 09:43:20");
        assert_eq!(NotCompared::new(Why::NoRooms, u64::MAX, 0, Some("a.txt")).when, "");
    }
}
