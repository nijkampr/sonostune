//! The sleep timer: reading what a person types, and saying how long is left.
//! Pure: nothing here talks to a speaker.

use std::time::Duration;

/// The most the speaker takes: 23 hours and 59 minutes.
pub const MAX: Duration = Duration::from_secs(23 * 3600 + 59 * 60);

/// The lengths the window's menu offers, in minutes.
pub const MENU_MINUTES: [u64; 5] = [15, 30, 45, 60, 90];

const EXAMPLES: &str = "Use something like 30m, 1h, 1h30m or 90 (minutes), or off to cancel it.";

/// What was typed: Some(length) to set a timer, None for "off".
/// "30m", "1h", "1h30m" and "90" (a bare number is minutes) are lengths.
pub fn parse(text: &str) -> Result<Option<Duration>, String> {
    let t: String = text.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
    let unreadable = || format!("Couldn't read \"{}\" as a sleep time. {EXAMPLES}", text.trim());
    if t.is_empty() {
        return Err(unreadable());
    }
    if t == "off" {
        return Ok(None);
    }
    let minutes = minutes(&t).ok_or_else(unreadable)?;
    if minutes == 0 {
        return Err(format!("A sleep timer needs at least 1 minute. {EXAMPLES}"));
    }
    let d = Duration::from_secs(minutes.saturating_mul(60));
    if d > MAX {
        return Err(format!("The longest sleep timer is 23 hours and 59 minutes. {EXAMPLES}"));
    }
    Ok(Some(d))
}

/// Minutes in "90", "30m", "1h" or "1h30m". Each unit once, hours first.
fn minutes(t: &str) -> Option<u64> {
    let digits = |s: &str| -> Option<u64> {
        if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        s.parse().ok()
    };
    if let Some(n) = digits(t) {
        return Some(n);
    }
    let (hours, rest) = match t.split_once('h') {
        Some((h, rest)) => (Some(digits(h)?), rest),
        None => (None, t),
    };
    let mins = match rest.strip_suffix('m') {
        Some(m) => Some(digits(m)?),
        None if rest.is_empty() => None,
        None => return None,
    };
    if hours.is_none() && mins.is_none() {
        return None;
    }
    hours.unwrap_or(0).checked_mul(60)?.checked_add(mins.unwrap_or(0))
}

/// How the speaker wants it: HH:MM:SS.
pub fn for_speaker(d: Duration) -> String {
    let s = d.as_secs();
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// What the speaker says is left. An empty answer, or nothing left, is no timer.
pub fn from_speaker(text: &str) -> Option<Duration> {
    super::now::parse_clock(text).filter(|d| !d.is_zero())
}

/// Time left for a person: "1 h 25 min", "1 h", "4 min". A part of a minute counts as a whole one.
pub fn left(d: Duration) -> String {
    let m = d.as_secs().div_ceil(60);
    match (m / 60, m % 60) {
        (0, 0) => "less than a minute".into(),
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// A menu entry: "15 min", "1 h", "1 h 30 min".
pub fn menu_label(minutes: u64) -> String {
    left(Duration::from_secs(minutes * 60))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mins(text: &str) -> Option<u64> {
        parse(text).unwrap().map(|d| d.as_secs() / 60)
    }

    #[test]
    fn lengths_in_every_spelling() {
        assert_eq!(mins("30m"), Some(30));
        assert_eq!(mins("1h"), Some(60));
        assert_eq!(mins("1h30m"), Some(90));
        assert_eq!(mins("90"), Some(90));
        assert_eq!(mins("  1H 30M "), Some(90));
        assert_eq!(mins("2h5m"), Some(125));
        assert_eq!(mins("0h30m"), Some(30));
        assert_eq!(mins("90m"), Some(90));
    }

    #[test]
    fn off_is_none_in_any_case() {
        assert_eq!(parse("off").unwrap(), None);
        assert_eq!(parse(" OFF ").unwrap(), None);
    }

    #[test]
    fn the_edges_are_one_minute_and_23_59() {
        assert_eq!(mins("1"), Some(1));
        assert_eq!(mins("23h59m"), Some(1439));
        assert_eq!(mins("1439"), Some(1439));
        for over in ["24h", "1440", "23h60m", "24h1m", "99999999999999999999"] {
            let e = parse(over).unwrap_err();
            assert!(e.contains("23 hours and 59 minutes") || e.contains("Couldn't read"), "{over}: {e}");
        }
        assert!(parse("1440").unwrap_err().contains("longest"));
    }

    #[test]
    fn zero_is_refused_with_an_example() {
        for zero in ["0", "0m", "0h", "0h0m", "00"] {
            let e = parse(zero).unwrap_err();
            assert!(e.starts_with("A sleep timer needs at least 1 minute") && e.contains("30m"), "{zero}: {e}");
        }
    }

    #[test]
    fn bad_input_says_what_to_type() {
        for bad in ["", "  ", "soon", "-5", "30s", "m", "h", "1m1h", "1h1h", "30mm", "1.5h", "1:30", "30 minutes", "+5"] {
            let e = parse(bad).unwrap_err();
            assert!(e.starts_with("Couldn't read") && e.contains("30m") && e.contains("off"), "{bad:?}: {e}");
        }
        assert!(parse("soon").unwrap_err().contains("\"soon\""));
    }

    #[test]
    fn the_speaker_gets_hh_mm_ss() {
        assert_eq!(for_speaker(Duration::from_secs(1800)), "00:30:00");
        assert_eq!(for_speaker(MAX), "23:59:00");
        assert_eq!(for_speaker(Duration::from_secs(60)), "00:01:00");
    }

    #[test]
    fn what_is_left_comes_back_from_the_speaker() {
        assert_eq!(from_speaker("00:25:03"), Some(Duration::from_secs(1503)));
        assert_eq!(from_speaker("1:25:00"), Some(Duration::from_secs(5100)));
        assert_eq!(from_speaker(""), None);
        assert_eq!(from_speaker("  "), None);
        assert_eq!(from_speaker("00:00:00"), None);
        assert_eq!(from_speaker("NOT_IMPLEMENTED"), None);
    }

    #[test]
    fn time_left_reads_for_people() {
        let s = Duration::from_secs;
        assert_eq!(left(s(85 * 60)), "1 h 25 min");
        assert_eq!(left(s(4 * 60)), "4 min");
        assert_eq!(left(s(3600)), "1 h");
        assert_eq!(left(s(3 * 60 + 1)), "4 min", "a part of a minute counts as a whole one");
        assert_eq!(left(s(1)), "1 min");
        assert_eq!(left(s(0)), "less than a minute");
        assert_eq!(left(MAX), "23 h 59 min");
    }

    #[test]
    fn menu_entries_read_the_same_way() {
        let labels: Vec<String> = MENU_MINUTES.iter().map(|m| menu_label(*m)).collect();
        assert_eq!(labels, ["15 min", "30 min", "45 min", "1 h", "1 h 30 min"]);
    }
}
