//! A profile for a while: reading how long a person typed. Pure: nothing here talks to a speaker.

use std::time::Duration;

use super::sleep;
use crate::i18n::msg;

/// The longest a profile is held: half a day. A note older than a day is only reported, never put back, so a hold
/// has to end well inside that.
pub const MAX: Duration = Duration::from_secs(12 * 3600);

/// The lengths the window's menu offers, in minutes.
pub const MENU_MINUTES: [u64; 5] = [30, 60, 120, 240, 480];

/// Said when a length is over the cap. The cap is passed in, so the sentence never goes stale.
fn too_long() -> String {
    msg!("hold-too-long", hours = ((MAX.as_secs() / 3600) as i64))
}

/// What was typed: "30m", "2h", "1h30m" or "90" (a bare number is minutes).
pub fn parse(text: &str) -> Result<Duration, String> {
    let t: String = text.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
    let minutes = sleep::minutes(&t).ok_or_else(|| msg!("hold-unreadable", text = text.trim()))?;
    if minutes == 0 {
        return Err(msg!("hold-too-short"));
    }
    let d = Duration::from_secs(minutes.saturating_mul(60));
    if d > MAX {
        return Err(too_long());
    }
    Ok(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mins(m: u64) -> Duration {
        Duration::from_secs(m * 60)
    }

    #[test]
    fn lengths_are_read_in_the_usual_ways() {
        assert_eq!(parse("2h").unwrap(), mins(120));
        assert_eq!(parse(" 1h 30m ").unwrap(), mins(90));
        assert_eq!(parse("45").unwrap(), mins(45));
        assert_eq!(parse("12H").unwrap(), MAX);
    }

    #[test]
    fn nothing_readable_zero_or_too_long_is_refused_with_what_to_do() {
        for bad in ["", "soon", "off", "2 hours", "-5", "1.5h"] {
            let e = parse(bad).unwrap_err();
            assert!(e.contains("2h"), "{bad}: {e}");
        }
        assert_eq!(parse("0").unwrap_err(), msg!("hold-too-short"));
        assert_eq!(parse("0h0m").unwrap_err(), msg!("hold-too-short"));
        let long = parse("12h1m").unwrap_err();
        assert_eq!(long, too_long());
        assert!(long.contains("12 hours"), "{long}");
        assert_eq!(parse("99999999999999999999").unwrap_err(), msg!("hold-unreadable", text = "99999999999999999999"));
    }
}
