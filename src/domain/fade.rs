//! Fading the volume: reading how long a fade takes, and working out the steps. Pure: nothing here
//! talks to a speaker.

use std::time::Duration;

use super::sleep;
use crate::i18n::msg;

/// The longest fade: 3 hours.
pub const MAX: Duration = Duration::from_secs(3 * 3600);

/// The lengths the window's menu offers, in minutes.
pub const MENU_MINUTES: [u64; 4] = [5, 15, 30, 60];

/// The shortest wait between two volume changes. A speaker is not asked more often than this.
const EVERY: Duration = Duration::from_secs(5);

/// Which way the volume goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// From quiet up to the volume the person wants.
    In,
    /// From the volume now down to silence.
    Out,
}

/// How long a fade takes, as typed: "10m", "1h", "1h30m" or "90" (minutes).
pub fn parse(text: &str) -> Result<Duration, String> {
    let t: String = text.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
    let unreadable = || msg!("fade-unreadable", text = text.trim());
    let minutes = sleep::minutes(&t).ok_or_else(unreadable)?;
    if minutes == 0 {
        return Err(msg!("fade-too-short"));
    }
    let d = Duration::from_secs(minutes.saturating_mul(60));
    if d > MAX {
        return Err(msg!("fade-too-long"));
    }
    Ok(d)
}

/// The steps of a fade from volume `from` to volume `to` over `length`: when each volume is set (counted from the start)
/// and what it is set to. The volume only moves towards `to`, never past it, and the last step is `to` itself.
pub fn steps(from: i64, to: i64, length: Duration) -> Vec<(Duration, i64)> {
    let distance = (to - from).abs();
    if distance == 0 {
        return Vec::new();
    }
    let by_time = (length.as_secs_f64() / EVERY.as_secs_f64()).floor() as i64;
    let n = distance.min(by_time.max(1));
    (1..=n)
        .map(|i| {
            let at = length.mul_f64(i as f64 / n as f64);
            // rounded, and kept between the two ends
            let v = from + ((to - from) as f64 * i as f64 / n as f64).round() as i64;
            (at, v.clamp(from.min(to), from.max(to)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mins(m: u64) -> Duration {
        Duration::from_secs(m * 60)
    }

    #[test]
    fn a_length_is_read_like_a_sleep_time() {
        assert_eq!(parse("10m"), Ok(mins(10)));
        assert_eq!(parse("1h30m"), Ok(mins(90)));
        assert_eq!(parse(" 15 "), Ok(mins(15)));
        assert_eq!(parse("3h"), Ok(MAX));
    }

    #[test]
    fn a_length_that_makes_no_sense_says_what_to_type() {
        for bad in ["", "soon", "off", "-5", "5x", "1m30"] {
            let e = parse(bad).unwrap_err();
            assert!(e.contains("10m"), "{bad}: {e}");
        }
        assert!(parse("0").unwrap_err().contains("at least 1 minute"));
        assert!(parse("3h1m").unwrap_err().contains("3 hours"));
    }

    #[test]
    fn the_steps_climb_to_the_end_and_never_pass_it() {
        let up = steps(0, 25, mins(10));
        assert_eq!(up.last(), Some(&(mins(10), 25)));
        assert!(up.windows(2).all(|w| w[0].1 < w[1].1 && w[0].0 < w[1].0), "{up:?}");
        assert!(up.iter().all(|&(_, v)| (0..=25).contains(&v)));
        let down = steps(30, 0, mins(10));
        assert_eq!(down.last(), Some(&(mins(10), 0)));
        assert!(down.windows(2).all(|w| w[0].1 > w[1].1), "{down:?}");
        assert!(down.iter().all(|&(_, v)| (0..=30).contains(&v)));
    }

    #[test]
    fn a_speaker_is_not_asked_more_often_than_every_few_seconds() {
        let s = steps(0, 100, mins(1));
        assert_eq!(s.len(), 12);
        assert!(s.windows(2).all(|w| w[1].0 - w[0].0 >= EVERY));
        // a short fade still has one step, and a small distance has one step per notch
        assert_eq!(steps(0, 40, Duration::from_secs(2)), vec![(Duration::from_secs(2), 40)]);
        assert_eq!(steps(10, 13, mins(30)).iter().map(|s| s.1).collect::<Vec<_>>(), [11, 12, 13]);
    }

    #[test]
    fn nothing_to_fade_is_no_steps() {
        assert!(steps(7, 7, mins(5)).is_empty());
    }
}
