//! Clock rules for the phone with the app closed (#88). A clock rule is a rule of #22 that only looks at the
//! time: "any 21:00-23:00 Late". Rules that listen to the TV or to music need something watching the speaker,
//! and nothing does that with the app closed, so they are left to the window or a computer running `sonostune auto`.
//! Pure: which rule is in charge at a minute, the minutes when that changes, and the small file the phone keeps
//! about what it switched and what it missed. What to do about it lives in app/clock.rs.

use super::auto::{Rule, Trigger};
use super::note::CLOCK_SLACK;
use crate::i18n::msg;

/// Most misses kept: an app that is never opened must not grow a file without end.
pub const MAX_MISSED: usize = 20;
/// A miss older than this (seconds) is dropped: it is no news any more, and never applied.
pub const MISS_STALE_AFTER: u64 = 24 * 60 * 60;
/// How long (seconds) the phone keeps trying to put a profile back after its time is over and the speaker could not be reached.
pub const RETRY_FOR: u64 = 4 * 60 * 60;

/// A rule that only looks at the time of day.
pub fn is_clock(rule: &Rule) -> bool {
    // a rule that groups rooms needs more than the phone does with the app closed (that comes later)
    rule.trigger == Trigger::Any && rule.window.is_some() && (rule.profile().is_some() || !rule.switches().is_empty()) && rule.play.is_none() && rule.days.is_none() && !rule.off
}

/// The minutes of the day (after midnight) when a clock rule starts or ends, in order, each once.
pub fn edges(rules: &[Rule]) -> Vec<u16> {
    let mut all: Vec<u16> = rules.iter().filter(|r| is_clock(r)).filter_map(|r| r.window).flat_map(|w| [w.from, w.to]).collect();
    all.sort_unstable();
    all.dedup();
    all
}

/// The clock rule in charge at `minute`: the first one in the list whose window holds it.
pub fn due(rules: &[Rule], minute: u16) -> Option<&Rule> {
    rules.iter().find(|r| is_clock(r) && r.window.is_some_and(|w| w.contains(minute)))
}

/// Why a rule did not run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The speaker could not be reached: the phone was away from home, or the speaker was off.
    Away,
    /// Another sonostune had the room.
    Busy,
}

impl Why {
    fn word(self) -> &'static str {
        match self {
            Why::Away => "away",
            Why::Busy => "busy",
        }
    }
}

/// A rule that was due and did not run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Miss {
    /// When it was due (seconds since 1970).
    pub at: u64,
    /// The minute of the day it was due for.
    pub minute: u16,
    pub rule: Rule,
    pub why: Why,
    /// The rule's time ended and its profile could not be put back (the start of a rule is the other kind of miss).
    pub end: bool,
}

impl Miss {
    /// What a person reads: when, which rule, and why.
    pub fn says(&self) -> String {
        let time = format!("{:02}:{:02}", self.minute / 60, self.minute % 60);
        match self.why {
            Why::Away => msg!("clock-missed-away", time = time, rule = self.rule.says()),
            Why::Busy => msg!("clock-missed-busy", time = time, rule = self.rule.says()),
        }
    }
}

/// The room's profile that a clock rule switched on, so the window does not put it back while its time is on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    /// The room's Sonos unit id.
    pub room: String,
    pub rule: Rule,
    /// When the rule's time ends (seconds since 1970), worked out when it was switched on. The phone's retries to put
    /// the sound back are counted from here, and nothing else moves it, so they always stop.
    pub until: u64,
}

/// When the rule's window ends, for a switch made at `minute` (inside the window) at Unix time `now`. Within an hour
/// of the truth if the clocks change in between, which the retry limit does not mind.
pub fn ends_at(rule: &Rule, minute: u16, now: u64) -> u64 {
    debug_assert!(rule.window.is_some(), "a clock rule has a window");
    let Some(w) = rule.window else { return now };
    let ahead = (u64::from(w.to) + 1440 - u64::from(minute)) % 1440;
    now - now % 60 + ahead * 60
}

/// Until when the phone may try to put the sound back: [RETRY_FOR] after the end of the held profile, whatever else
/// happened to the files. An end more than a day ahead of `now` cannot be ours (a rule's time is under a day long):
/// the file is damaged or was written by a clock that was wrong. It is not believed, and gives no retries at all,
/// since clamping it would keep them going for ever (each look would move the clamp on).
pub fn retry_until(held: &Held, now: u64) -> u64 {
    if held.until > now.saturating_add(24 * 60 * 60) {
        return 0;
    }
    held.until.saturating_add(RETRY_FOR)
}

/// What the phone keeps between one alarm and the next.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClockFile {
    pub holding: Option<Held>,
    /// Oldest first.
    pub missed: Vec<Miss>,
}

const HEADER: &str = "# sonostune: what the clock rules on the phone did. Written by the app, not for editing.\n";

impl ClockFile {
    /// Keep a miss.
    ///
    /// * A start that did not run replaces an older one for the same rule and minute.
    /// * An end that could not run is kept once per rule, with the time it was first noticed. A later failure never
    ///   refreshes it: the phone's retries (RETRY_FOR) count from that first time, so they stop.
    /// * Starts and ends have a limit of [MAX_MISSED] each, so one never pushes the other out.
    pub fn miss(&mut self, miss: Miss) {
        if miss.end {
            if self.missed.iter().any(|m| m.end && m.rule == miss.rule) {
                return;
            }
        } else {
            self.missed.retain(|m| m.end || !(m.minute == miss.minute && m.rule == miss.rule));
        }
        let end = miss.end;
        self.missed.push(miss);
        let same = self.missed.iter().filter(|m| m.end == end).count();
        let mut extra = same.saturating_sub(MAX_MISSED);
        // the oldest of its own kind goes
        self.missed.retain(|m| {
            if m.end == end && extra > 0 {
                extra -= 1;
                false
            } else {
                true
            }
        });
    }

    /// When the end of this rule was first noticed not to have run, if it did not.
    pub fn end_noticed(&self, rule: &Rule) -> Option<u64> {
        self.missed.iter().find(|m| m.end && m.rule == *rule).map(|m| m.at)
    }

    /// Drop what is too old to matter (or dated in the future).
    pub fn forget_old(&mut self, now: u64) {
        self.missed.retain(|m| m.at <= now.saturating_add(CLOCK_SLACK) && now.saturating_sub(m.at) <= MISS_STALE_AFTER);
    }

    pub fn to_text(&self) -> String {
        let mut t = String::from(HEADER);
        if let Some(h) = &self.holding {
            t += &format!("holding {} {} {}\n", h.room, h.until, h.rule.to_line());
        }
        for m in &self.missed {
            t += &format!("missed {} {} {} {} {}\n", m.at, m.minute, m.why.word(), if m.end { "end" } else { "start" }, m.rule.to_line());
        }
        t
    }

    /// Strict: a line that is not exactly what we write is left out, never guessed at. The file may have been edited
    /// or damaged, and nothing in it may make us write to a speaker.
    pub fn from_text(txt: &str) -> ClockFile {
        let mut f = ClockFile::default();
        for line in txt.trim_start_matches('\u{feff}').lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let words: Vec<&str> = line.split_whitespace().collect();
            match words.as_slice() {
                ["holding", room, until, rule @ ..] if room.len() <= 80 => {
                    if let (Ok(until), Some(rule)) = (until.parse::<u64>(), Rule::parse(rule).ok().filter(is_clock)) {
                        f.holding = Some(Held { room: room.to_string(), rule, until });
                    }
                }
                ["missed", at, minute, why, kind, rule @ ..] => {
                    let (Ok(at), Ok(minute)) = (at.parse::<u64>(), minute.parse::<u16>()) else { continue };
                    let end = match *kind {
                        "start" => false,
                        "end" => true,
                        _ => continue,
                    };
                    let why = match *why {
                        "away" => Why::Away,
                        "busy" => Why::Busy,
                        _ => continue,
                    };
                    if let Some(rule) = Rule::parse(rule).ok().filter(is_clock).filter(|_| minute < 24 * 60) {
                        f.miss(Miss { at, minute, rule, why, end });
                    }
                }
                _ => {}
            }
        }
        f
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(s: &str) -> Rule {
        Rule::parse_line(s).unwrap()
    }
    fn at(h: u16, m: u16) -> u16 {
        h * 60 + m
    }

    #[test]
    fn only_a_rule_with_a_time_and_no_source_is_a_clock_rule() {
        assert!(is_clock(&rule("any 21:00-23:00 late")));
        assert!(!is_clock(&rule("any late")), "no time: it always fits, there is no moment to act on");
        assert!(!is_clock(&rule("tv 21:00-23:00 late")), "needs the TV to be watched");
        assert!(!is_clock(&rule("music 21:00-23:00 late")));
        assert!(is_clock(&rule("any 22:00-07:00 +light off")), "the light and the lock need no source either");
        assert!(!is_clock(&rule("any +lock on")), "but they need a time");
        assert!(!is_clock(&rule("any 07:00-09:00 Late +play Radio")), "music is for the window or a computer, not the phone with the app closed");
    }

    #[test]
    fn the_edges_are_every_start_and_end_once_in_order() {
        let rules = [rule("any 22:00-07:00 late"), rule("tv 23:30-23:45 film"), rule("any 07:00-09:30 music"), rule("any 06:00-07:00 film")];
        assert_eq!(edges(&rules), [at(6, 0), at(7, 0), at(9, 30), at(22, 0)]);
        assert_eq!(edges(&[]), Vec::<u16>::new());
        assert_eq!(edges(&[rule("tv 21:00-22:00 late")]), Vec::<u16>::new());
    }

    #[test]
    fn the_first_clock_rule_that_holds_the_minute_is_in_charge() {
        let rules = [rule("tv 00:00-23:59 film"), rule("any 22:00-07:00 late"), rule("any 06:00-08:00 music")];
        assert_eq!(due(&rules, at(23, 0)).unwrap().profile(), Some("late"), "the TV rule is not a clock rule");
        assert_eq!(due(&rules, at(6, 30)).unwrap().profile(), Some("late"), "first in the list wins, across midnight");
        assert_eq!(due(&rules, at(7, 0)).unwrap().profile(), Some("music"), "the end of a window does not count");
        assert!(due(&rules, at(12, 0)).is_none());
        assert!(due(&rules, at(22, 0)).is_some(), "the start counts");
    }

    #[test]
    fn the_file_is_written_and_read_back() {
        let mut f = ClockFile { holding: Some(Held { room: "RINCON_1".into(), rule: rule("any 21:00-23:00 late"), until: 1_800_007_200 }), missed: Vec::new() };
        f.miss(Miss { at: 1_000, minute: at(21, 0), rule: rule("any 21:00-23:00 late"), why: Why::Away, end: false });
        f.miss(Miss { at: 2_000, minute: at(7, 0), rule: rule("any 07:00-09:00 film"), why: Why::Busy, end: false });
        f.miss(Miss { at: 3_000, minute: at(9, 0), rule: rule("any 07:00-09:00 film"), why: Why::Away, end: true });
        assert_eq!(ClockFile::from_text(&f.to_text()), f);
    }

    #[test]
    fn a_new_miss_replaces_the_same_one_and_the_list_has_a_limit() {
        let mut f = ClockFile::default();
        let r = rule("any 21:00-23:00 late");
        f.miss(Miss { at: 1, minute: at(21, 0), rule: r.clone(), why: Why::Away, end: false });
        f.miss(Miss { at: 2, minute: at(21, 0), rule: r.clone(), why: Why::Busy, end: false });
        assert_eq!(f.missed.len(), 1);
        assert_eq!((f.missed[0].at, f.missed[0].why), (2, Why::Busy));
        for n in 0..(MAX_MISSED as u64 + 5) {
            f.miss(Miss { at: 10 + n, minute: n as u16, rule: r.clone(), why: Why::Away, end: false });
        }
        assert_eq!(f.missed.len(), MAX_MISSED);
        assert_eq!(f.missed.last().unwrap().at, 10 + MAX_MISSED as u64 + 4, "the newest are kept");
    }

    #[test]
    fn a_damaged_or_edited_file_reads_as_far_as_it_can_and_never_guesses() {
        let text = "\u{feff}# comment\nholding RINCON_1 5 tv 21:00-23:00 late\nholding RINCON_3 any 21:00-23:00 late\nholding RINCON_2 7 any 21:00-23:00 late\n\
missed x 1260 away start any 21:00-23:00 late\nmissed 5 99999 away start any 21:00-23:00 late\nmissed 5 1500 away start any 21:00-23:00 late\n\
missed 5 1260 later start any 21:00-23:00 late\nmissed 5 1260 away start any late\nmissed 7 1260 away whenever any 21:00-23:00 late\nmissed 5 1260 away start any 21:00-23:00 \nmissed 6 1260 busy start any 21:00-23:00 late\nnonsense\n";
        let f = ClockFile::from_text(text);
        assert_eq!(f.holding.as_ref().map(|h| h.room.as_str()), Some("RINCON_2"), "a held rule that is not a clock rule is not believed");
        assert_eq!(f.missed.len(), 1, "{:?}", f.missed);
        assert_eq!((f.missed[0].at, f.missed[0].why), (6, Why::Busy));
        assert_eq!(ClockFile::from_text(""), ClockFile::default());
        assert_eq!(ClockFile::from_text("\0\0\u{1}garbage \u{202e}"), ClockFile::default());
    }

    #[test]
    fn an_end_is_kept_once_per_rule_with_its_first_time_and_has_a_limit_of_its_own() {
        let r = rule("any 21:00-23:00 late");
        let mut f = ClockFile::default();
        f.miss(Miss { at: 100, minute: at(23, 0), rule: r.clone(), why: Why::Away, end: true });
        f.miss(Miss { at: 200, minute: at(23, 15), rule: r.clone(), why: Why::Busy, end: true });
        f.miss(Miss { at: 300, minute: at(23, 30), rule: r.clone(), why: Why::Away, end: true });
        assert_eq!(f.missed.len(), 1);
        assert_eq!((f.missed[0].at, f.missed[0].why), (100, Why::Away), "never refreshed");
        assert_eq!(f.end_noticed(&r), Some(100));
        assert_eq!(f.end_noticed(&rule("any 07:00-08:00 film")), None);
        // starts fill their own list and do not push the end out, nor the other way round
        for n in 0..(MAX_MISSED as u64 + 3) {
            f.miss(Miss { at: 1_000 + n, minute: n as u16, rule: rule("any 07:00-08:00 film"), why: Why::Away, end: false });
        }
        assert_eq!(f.missed.iter().filter(|m| !m.end).count(), MAX_MISSED);
        assert_eq!(f.end_noticed(&r), Some(100), "the end is still there");
        for n in 0..(MAX_MISSED as u16 + 3) {
            f.miss(Miss { at: 5_000 + n as u64, minute: n, rule: rule(&format!("any 0{}:00-0{}:30 film", n % 9 + 1, n % 9 + 1)), why: Why::Away, end: true });
        }
        assert!(f.missed.iter().filter(|m| m.end).count() <= MAX_MISSED);
        assert_eq!(f.missed.iter().filter(|m| !m.end).count(), MAX_MISSED, "the starts are still there");
    }

    #[test]
    fn the_end_of_a_rule_is_worked_out_from_the_minute_it_was_switched_on() {
        let r = rule("any 21:00-23:00 late");
        let t = 1_800_000_000; // a whole minute
        assert_eq!(ends_at(&r, at(21, 0), t), t + 7200);
        assert_eq!(ends_at(&r, at(22, 59), t + 30), t + 60, "the seconds do not count");
        let night = rule("any 22:00-07:00 late");
        assert_eq!(ends_at(&night, at(23, 0), t), t + 8 * 3600, "across midnight");
        assert_eq!(ends_at(&night, at(6, 0), t), t + 3600);
        let held = Held { room: "R".into(), rule: r, until: 100 };
        assert_eq!(retry_until(&held, 50), 100 + RETRY_FOR);
        let far = Held { until: u64::MAX, ..held.clone() };
        assert_eq!(retry_until(&far, 1_000), 0, "an end more than a day ahead is not believed");
        let edge = Held { until: 1_000 + 86_400, ..held.clone() };
        assert_eq!(retry_until(&edge, 1_000), 1_000 + 86_400 + RETRY_FOR, "a day ahead is a rule that ends tomorrow");
    }

    #[test]
    fn old_misses_are_forgotten() {
        let r = rule("any 21:00-23:00 late");
        let mut f = ClockFile::default();
        f.miss(Miss { at: 100, minute: 1, rule: r.clone(), why: Why::Away, end: false });
        f.miss(Miss { at: 100 + MISS_STALE_AFTER, minute: 2, rule: r.clone(), why: Why::Away, end: false });
        f.miss(Miss { at: 100 + MISS_STALE_AFTER + 10_000, minute: 3, rule: r, why: Why::Away, end: false });
        f.forget_old(100 + MISS_STALE_AFTER + 60);
        let kept: Vec<u16> = f.missed.iter().map(|m| m.minute).collect();
        assert_eq!(kept, [2], "too old and dated far ahead both go");
    }
}
