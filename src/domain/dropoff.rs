//! Watch for speakers that drop off (#140): which speaker stopped answering when, for how long, and how it is
//! connected. Pure: the tracker takes "did it answer" for each speaker each round and says when something changed.
//! Like the check report it only ever holds names that were scrubbed when they came in, and never an address, a unit
//! id or anything a speaker said beyond its name and model.

use super::check::scrub;
use super::tuning::civil;
use crate::i18n::msg;

/// Answers missed in a row before a speaker counts as gone. One lost answer is a busy network, not a drop.
pub const DOWN_AFTER: u32 = 2;
/// Seconds between rounds when nothing else is said, and the least allowed: a speaker is not a thing to hammer.
pub const DEFAULT_EVERY: u64 = 30;
pub const MIN_EVERY: u64 = 5;
/// The most seconds between looks: a day-long watch asked once an hour is still a watch.
pub const MAX_EVERY: u64 = 3600;
/// After this computer wakes, answers missed for this many rounds (or this many seconds, whichever is longer) say
/// nothing about the speakers: the Wi-Fi may take a minute to come back.
pub const GRACE_ROUNDS: u64 = 2;
pub const GRACE_SECS: u64 = 90;

/// Seconds between looks, kept between the least and the most allowed. Less than 5 becomes 5, more than 3600 becomes 3600.
pub fn clamp_every(secs: u64) -> u64 {
    secs.clamp(MIN_EVERY, MAX_EVERY)
}

/// How a speaker is connected, when it can be told.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Link {
    Wifi,
    Cable,
    #[default]
    Unknown,
}

impl Link {
    /// The word in the JSON. Fixed, never translated.
    pub fn key(self) -> &'static str {
        match self {
            Link::Wifi => "wifi",
            Link::Cable => "cable",
            Link::Unknown => "unknown",
        }
    }
}

/// One time a speaker stopped answering. Times are seconds since 1970.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gap {
    pub room: String,
    pub link: Link,
    pub from: u64,
    /// None while it is still gone.
    pub to: Option<u64>,
    /// This computer went to sleep during the gap, so it ends where we last looked, not where the speaker came back.
    pub slept: bool,
}

/// What a round changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Gone { room: String, link: Link, at: u64 },
    Back { room: String, link: Link, from: u64, to: u64 },
}

struct Entry {
    room: String,
    link: Link,
    misses: u32,
    first_miss: u64,
    /// The place in the list of gaps of the one that is open.
    open: Option<usize>,
}

pub struct Tracker {
    started: u64,
    entries: Vec<Entry>,
    gaps: Vec<Gap>,
    /// Stretches when this computer was asleep or paused, so nothing was watched.
    pauses: Vec<(u64, u64)>,
    /// Until this time a missed answer is not counted: this computer has only just woken.
    grace_until: u64,
}

/// The name a speaker goes by in the report: scrubbed, and numbered when two share one.
fn label(room: &str, taken: &[String]) -> String {
    let room = scrub(room);
    let base = if room.is_empty() { msg!("dropoff-unnamed") } else { room };
    let mut name = base.clone();
    let mut n = 1;
    while taken.contains(&name) {
        n += 1;
        name = format!("{base} ({n})");
    }
    name
}

impl Tracker {
    /// The names of the speakers being watched (as the speakers call themselves) and when the watch began.
    pub fn new(rooms: &[String], started: u64) -> Tracker {
        let mut names: Vec<String> = Vec::new();
        for r in rooms {
            let l = label(r, &names);
            names.push(l);
        }
        Tracker { started, entries: names.into_iter().map(|room| Entry { room, link: Link::Unknown, misses: 0, first_miss: 0, open: None }).collect(), gaps: Vec::new(), pauses: Vec::new(), grace_until: 0 }
    }

    pub fn names(&self) -> Vec<String> {
        self.entries.iter().map(|e| e.room.clone()).collect()
    }

    pub fn is_gone(&self, speaker: usize) -> bool {
        self.entries.get(speaker).is_some_and(|e| e.open.is_some())
    }

    /// What is known of how a speaker is connected. Unknown does not overwrite what was known.
    pub fn set_link(&mut self, speaker: usize, link: Link) {
        if let Some(e) = self.entries.get_mut(speaker).filter(|_| link != Link::Unknown) {
            e.link = link;
        }
    }

    /// One speaker's answer (or none) at time `now`.
    pub fn record(&mut self, speaker: usize, answered: bool, now: u64) -> Option<Change> {
        let e = self.entries.get_mut(speaker)?;
        if answered {
            e.misses = 0;
            let i = e.open.take()?;
            self.gaps[i].to = Some(now);
            return Some(Change::Back { room: e.room.clone(), link: e.link, from: self.gaps[i].from, to: now });
        }
        if now < self.grace_until {
            e.misses = 0;
            return None;
        }
        if e.misses == 0 {
            e.first_miss = now;
        }
        e.misses += 1;
        if e.misses >= DOWN_AFTER && e.open.is_none() {
            e.open = Some(self.gaps.len());
            self.gaps.push(Gap { room: e.room.clone(), link: e.link, from: e.first_miss, to: None, slept: false });
            return Some(Change::Gone { room: e.room.clone(), link: e.link, at: e.first_miss });
        }
        None
    }

    /// This computer was away from `from` to `to`: nothing was watched. A gap that was open is cut at `from`, where we
    /// last looked, because we can't say what the speaker did while we slept. Answers missed just after waking say
    /// nothing about the speakers (the network may not be back yet), so for a while they are not counted, and the
    /// count of misses starts again.
    pub fn paused(&mut self, from: u64, to: u64, every: u64) {
        self.pauses.push((from, to));
        self.grace_until = to.saturating_add((GRACE_ROUNDS * every).max(GRACE_SECS));
        for e in &mut self.entries {
            e.misses = 0;
            if let Some(i) = e.open.take() {
                self.gaps[i].to = Some(from);
                self.gaps[i].slept = true;
            }
        }
    }

    /// The watch is over.
    pub fn finish(self, ended: u64, every: u64) -> Summary {
        Summary { started: self.started, ended, every, speakers: self.entries.into_iter().map(|e| e.room).collect(), gaps: self.gaps, pauses: self.pauses }
    }
}

/// How the watch went, safe to show and to paste.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Summary {
    pub started: u64,
    pub ended: u64,
    pub every: u64,
    pub speakers: Vec<String>,
    pub gaps: Vec<Gap>,
    pub pauses: Vec<(u64, u64)>,
}

/// The offset of local time from UTC as people write it: UTC+01:00, UTC-03:30.
pub fn zone(offset: i64) -> String {
    let (sign, secs) = if offset < 0 { ('-', -offset) } else { ('+', offset) };
    format!("UTC{sign}{:02}:{:02}", secs / 3600, secs / 60 % 60)
}

/// A date and time on this computer's clock, from seconds since 1970 and the offset of local time from UTC.
pub fn stamp(unix: u64, offset: i64) -> String {
    let (y, mo, d, h, mi, s) = civil((unix as i64).saturating_add(offset).max(0) as u64);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02}")
}

/// A length of time in words: "3 minutes 30 seconds". Only the two biggest parts.
pub fn length(secs: u64) -> String {
    let (h, m, s) = ((secs / 3600) as i64, (secs / 60 % 60) as i64, (secs % 60) as i64);
    let parts = if h > 0 {
        [Some(msg!("dropoff-hours", count = h)), (m > 0).then(|| msg!("dropoff-minutes", count = m))]
    } else if m > 0 {
        [Some(msg!("dropoff-minutes", count = m)), (s > 0).then(|| msg!("dropoff-seconds", count = s))]
    } else {
        [Some(msg!("dropoff-seconds", count = s)), None]
    };
    parts.into_iter().flatten().collect::<Vec<_>>().join(" ")
}

/// The line for one change, as it is written while the watch runs.
pub fn change_text(c: &Change, offset: i64) -> String {
    match c {
        Change::Gone { room, link, at } => msg!("dropoff-gone", room = room.as_str(), time = stamp(*at, offset), link = link.key()),
        Change::Back { room, link, from, to } => msg!("dropoff-back", room = room.as_str(), from = stamp(*from, offset), to = stamp(*to, offset), length = length(to.saturating_sub(*from)), link = link.key()),
    }
}

impl Summary {
    /// Every watched speaker (and there are at least two) was gone at the same moment at some point. Two of five
    /// dropping together says nothing about this computer or the router.
    fn together(&self) -> bool {
        let span = |g: &Gap| (g.from, g.to.unwrap_or(self.ended));
        self.speakers.len() >= 2
            // if all are gone at once, they all are at the moment the last of them went
            && self.gaps.iter().any(|a| {
                let at = a.from;
                self.speakers.iter().all(|room| self.gaps.iter().any(|g| &g.room == room && span(g).0 <= at && at <= span(g).1))
            })
    }

    /// The summary as plain text, for the screen and for pasting.
    pub fn text(&self, offset: i64) -> String {
        let n = self.speakers.len() as i64;
        let mut out = vec![
            msg!("dropoff-intro", version = env!("CARGO_PKG_VERSION"), system = std::env::consts::OS),
            String::new(),
            msg!("dropoff-span", count = n, from = stamp(self.started, offset), to = stamp(self.ended, offset), length = length(self.ended.saturating_sub(self.started)), every = (self.every as i64)),
            format!("  {}", self.speakers.join(", ")),
            String::new(),
        ];
        if self.gaps.is_empty() {
            out.push(msg!("dropoff-quiet"));
        } else {
            out.push(msg!("dropoff-gaps", count = (self.gaps.len() as i64)));
            for g in &self.gaps {
                let line = match g.to {
                    Some(to) => msg!("dropoff-gap", room = g.room.as_str(), from = stamp(g.from, offset), to = stamp(to, offset), length = length(to.saturating_sub(g.from)), link = g.link.key()),
                    None => msg!("dropoff-gap-open", room = g.room.as_str(), from = stamp(g.from, offset), length = length(self.ended.saturating_sub(g.from)), link = g.link.key()),
                };
                out.push(format!("  {line}{}", if g.slept { format!(" {}", msg!("dropoff-gap-slept")) } else { String::new() }));
            }
            if self.together() {
                out.push(String::new());
                out.push(msg!("dropoff-together"));
            }
        }
        for (from, to) in &self.pauses {
            out.push(String::new());
            out.push(msg!("dropoff-pause", from = stamp(*from, offset), to = stamp(*to, offset), length = length(to.saturating_sub(*from))));
        }
        out.push(String::new());
        out.push(msg!("dropoff-note", count = i64::from(DOWN_AFTER), every = (self.every as i64)));
        out.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tracker() -> Tracker {
        Tracker::new(&["Kitchen".to_string(), "Den".to_string()], 1000)
    }

    #[test]
    fn a_speaker_that_goes_and_comes_back_gives_one_gone_and_one_back_with_both_times() {
        let mut t = tracker();
        t.set_link(0, Link::Wifi);
        assert_eq!(t.record(0, true, 1000), None);
        assert_eq!(t.record(0, false, 1030), None, "one miss is not a drop");
        assert_eq!(t.record(0, false, 1060), Some(Change::Gone { room: "Kitchen".into(), link: Link::Wifi, at: 1030 }));
        assert_eq!(t.record(0, false, 1090), None, "said once");
        assert!(t.is_gone(0) && !t.is_gone(1));
        assert_eq!(t.record(0, true, 1120), Some(Change::Back { room: "Kitchen".into(), link: Link::Wifi, from: 1030, to: 1120 }));
        assert_eq!(t.record(0, true, 1150), None);
        let s = t.finish(1200, 30);
        assert_eq!(s.gaps, vec![Gap { room: "Kitchen".into(), link: Link::Wifi, from: 1030, to: Some(1120), slept: false }]);
    }

    #[test]
    fn one_missed_answer_between_good_ones_is_never_a_drop() {
        let mut t = tracker();
        for (i, answered) in [true, false, true, false, true, false, true].into_iter().enumerate() {
            assert_eq!(t.record(1, answered, 1000 + i as u64 * 30), None);
        }
        assert!(t.finish(1300, 30).gaps.is_empty());
    }

    #[test]
    fn a_speaker_still_gone_at_the_end_is_in_the_summary_as_still_gone() {
        let mut t = tracker();
        t.record(1, false, 1030);
        t.record(1, false, 1060);
        let s = t.finish(1090, 30);
        assert_eq!(s.gaps[0].to, None);
        let text = s.text(0);
        assert!(text.contains("Den: gone since 1970-01-01 00:17:10 and still not answering"), "{text}");
    }

    #[test]
    fn two_rooms_with_one_name_and_a_nameless_one_are_told_apart() {
        let t = Tracker::new(&["Kitchen".into(), "Kitchen".into(), String::new()], 0);
        assert_eq!(t.names(), vec!["Kitchen", "Kitchen (2)", "A speaker"]);
    }

    #[test]
    fn a_pause_forgets_the_misses_so_a_slow_network_after_waking_is_no_drop() {
        let mut t = tracker();
        t.record(0, false, 1030);
        t.paused(1030, 9000, 30);
        assert_eq!(t.record(0, false, 9000), None, "the count starts again");
        let s = t.finish(9100, 30);
        assert!(s.gaps.is_empty());
        assert!(s.text(0).contains("asleep or switched off"), "{}", s.text(0));
    }

    #[test]
    fn after_waking_misses_are_not_counted_for_two_rounds_or_ninety_seconds_whichever_is_longer() {
        // 30 seconds between looks: 90 seconds of grace
        let mut t = tracker();
        t.paused(1000, 5000, 30);
        for at in [5000, 5030, 5060, 5089] {
            assert_eq!(t.record(0, false, at), None, "{at}");
        }
        assert_eq!(t.record(0, false, 5090), None, "the first miss that counts");
        assert!(matches!(t.record(0, false, 5120), Some(Change::Gone { at: 5090, .. })));
        // 120 seconds between looks: two rounds is longer than 90 seconds
        let mut t = tracker();
        t.paused(1000, 5000, 120);
        assert_eq!(t.record(0, false, 5000), None);
        assert_eq!(t.record(0, false, 5120), None);
        assert_eq!(t.record(0, false, 5239), None);
        assert_eq!(t.record(0, false, 5240), None, "counts from here");
        assert!(matches!(t.record(0, false, 5360), Some(Change::Gone { at: 5240, .. })));
    }

    #[test]
    fn a_gap_open_when_the_computer_sleeps_is_cut_where_we_last_looked_and_says_so() {
        let mut t = tracker();
        t.record(0, false, 1030);
        t.record(0, false, 1060);
        assert!(t.is_gone(0));
        t.paused(1090, 9000, 30);
        assert!(!t.is_gone(0), "the gap is closed");
        assert_eq!(t.record(0, true, 9000), None, "no Back for a gap we slept through");
        let s = t.finish(9100, 30);
        assert_eq!(s.gaps, vec![Gap { room: "Kitchen".into(), link: Link::Unknown, from: 1030, to: Some(1090), slept: true }]);
        assert!(s.text(0).contains("(this computer slept during this gap)"), "{}", s.text(0));
    }

    #[test]
    fn the_least_and_the_most_seconds_between_looks_are_kept() {
        assert_eq!([0, 1, 5, 30, 3600, 3601, u64::MAX].map(clamp_every), [5, 5, 5, 30, 3600, 3600, 3600]);
    }

    #[test]
    fn two_of_five_dropping_together_says_nothing_but_all_five_do() {
        let rooms: Vec<String> = ["A", "B", "C", "D", "E"].map(String::from).to_vec();
        let drop = |who: &[usize]| {
            let mut t = Tracker::new(&rooms, 1000);
            for &s in who {
                t.record(s, false, 1030);
                t.record(s, false, 1060);
            }
            t.finish(1200, 30).text(0)
        };
        assert!(!drop(&[0, 1]).contains("the router"), "two of five");
        assert!(!drop(&[0, 1, 2, 3]).contains("the router"), "four of five");
        assert!(drop(&[0, 1, 2, 3, 4]).contains("the router"), "all five");
        // all of them, but one after the other: never gone at the same time
        let mut t = Tracker::new(&rooms[..2], 1000);
        for (s, up, at) in [(0, false, 1030), (0, false, 1060), (0, true, 1090), (1, false, 1200), (1, false, 1230)] {
            t.record(s, up, at);
        }
        assert!(!t.finish(1300, 30).text(0).contains("the router"));
        // one speaker alone is no pattern
        let mut t = Tracker::new(&rooms[..1], 1000);
        t.record(0, false, 1030);
        t.record(0, false, 1060);
        assert!(!t.finish(1300, 30).text(0).contains("the router"));
    }

    #[test]
    fn the_zone_is_written_the_way_people_write_it() {
        assert_eq!([0, 3600, -10_800 - 1800, 19_800, 45_900].map(zone), ["UTC+00:00", "UTC+01:00", "UTC-03:30", "UTC+05:30", "UTC+12:45"]);
    }

    #[test]
    fn speakers_that_drop_at_the_same_time_point_to_this_computer_or_the_router() {
        let mut t = tracker();
        for (s, at) in [(0, 1030), (0, 1060), (1, 1060), (1, 1090), (0, 1120), (1, 1150)] {
            t.record(s, at >= 1120, at);
        }
        let text = t.finish(1200, 30).text(0);
        assert!(text.contains("this computer or the router"), "{text}");
        // one after the other: no such hint
        let mut t = tracker();
        for (s, up, at) in [(0, false, 1030), (0, false, 1060), (0, true, 1090), (1, false, 1200), (1, false, 1230), (1, true, 1260)] {
            t.record(s, up, at);
        }
        let text = t.finish(1300, 30).text(0);
        assert!(!text.contains("the router"), "{text}");
    }

    #[test]
    fn times_and_lengths_read_plainly() {
        assert_eq!(stamp(0, 0), "1970-01-01 00:00:00");
        assert_eq!(stamp(86_399, 3600), "1970-01-02 00:59:59");
        assert_eq!(stamp(10, -3600), "1970-01-01 00:00:00", "never before 1970");
        assert_eq!(length(1), "1 second");
        assert_eq!(length(45), "45 seconds");
        assert_eq!(length(210), "3 minutes 30 seconds");
        assert_eq!(length(3600), "1 hour");
        assert_eq!(length(7500), "2 hours 5 minutes");
    }

    #[test]
    fn the_lines_name_both_times_and_how_it_is_connected() {
        let back = Change::Back { room: "Kitchen".into(), link: Link::Wifi, from: 1030, to: 1240 };
        assert_eq!(change_text(&back, 0), "Kitchen is back at 1970-01-01 00:20:40. It was gone from 1970-01-01 00:17:10, for 3 minutes 30 seconds. It is on Wi-Fi.");
        let cable = Change::Gone { room: "Den".into(), link: Link::Cable, at: 5 };
        assert_eq!(change_text(&cable, 0), "Den stopped answering at 1970-01-01 00:00:05. It is on a cable.");
        let unknown = Change::Gone { room: "Den".into(), link: Link::Unknown, at: 5 };
        assert_eq!(change_text(&unknown, 0), "Den stopped answering at 1970-01-01 00:00:05.");
    }

    #[test]
    fn nothing_dropped_is_said_in_one_line_and_the_text_follows_the_writing_rules() {
        let mut t = tracker();
        t.record(0, true, 1030);
        let text = t.finish(1000 + 3 * 3600, 30).text(0);
        for want in ["Watched 2 speakers", "Kitchen, Den", "Every speaker answered the whole time."] {
            assert!(text.contains(want), "{want}:\n{text}");
        }
        let mut t = tracker();
        t.record(0, false, 1);
        t.record(0, false, 2);
        t.paused(3, 4, 30);
        let busy = t.finish(100, 30).text(3600);
        for shown in [text, busy] {
            assert!(!shown.contains(['\u{2014}', '\u{2013}']), "no em or en dashes:\n{shown}");
        }
    }
}
