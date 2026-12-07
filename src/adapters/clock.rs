//! The computer's clock in local time. The standard library only knows UTC, so
//! the offset of the time zone comes from the system, and is asked again every
//! minute so a change to summer time moves the rules with it.

use std::sync::Mutex;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::app::auto::Wall;
use crate::domain::auto::minute_of_day;

/// The local UTC offset in seconds, from `date +%z` (e.g. +0100); on Windows from PowerShell.
/// 0 if that fails, which reads as UTC.
pub fn local_offset() -> i64 {
    let (program, args): (&str, &[&str]) = if cfg!(windows) {
        ("powershell", &["-NoProfile", "-Command", "[TimeZoneInfo]::Local.GetUtcOffset([DateTime]::UtcNow).TotalSeconds"])
    } else {
        ("date", &["+%z"])
    };
    std::process::Command::new(program)
        .args(args)
        .output()
        .ok()
        .and_then(|o| {
            let text = String::from_utf8_lossy(&o.stdout);
            if cfg!(windows) {
                text.trim().parse::<f64>().ok().map(|s| s as i64)
            } else {
                parse_offset(text.trim())
            }
        })
        .unwrap_or(0)
}

fn parse_offset(s: &str) -> Option<i64> {
    let (sign, rest) = match s.as_bytes().first()? {
        b'+' => (1, &s[1..]),
        b'-' => (-1, &s[1..]),
        _ => return None,
    };
    if rest.len() != 4 {
        return None;
    }
    let h: i64 = rest[..2].parse().ok()?;
    let m: i64 = rest[2..].parse().ok()?;
    Some(sign * (h * 3600 + m * 60))
}

/// The wall clock, in local time.
pub struct LocalWall {
    /// The offset, and when it was asked.
    offset: Mutex<Option<(Instant, i64)>>,
}

impl LocalWall {
    pub fn new() -> LocalWall {
        LocalWall { offset: Mutex::new(None) }
    }

    fn offset(&self) -> i64 {
        let mut cached = self.offset.lock().unwrap_or_else(|e| e.into_inner());
        match *cached {
            Some((at, v)) if at.elapsed().as_secs() < 60 => v,
            _ => {
                let v = local_offset();
                *cached = Some((Instant::now(), v));
                v
            }
        }
    }
}

impl Default for LocalWall {
    fn default() -> Self {
        Self::new()
    }
}

impl Wall for LocalWall {
    fn minute(&self) -> u16 {
        let secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        minute_of_day(secs, self.offset())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_read_like_date_prints_them() {
        assert_eq!(parse_offset("+0100"), Some(3600));
        assert_eq!(parse_offset("-0530"), Some(-(5 * 3600 + 30 * 60)));
        assert_eq!(parse_offset("CET"), None);
        assert_eq!(parse_offset(""), None);
    }

    #[test]
    fn the_local_minute_is_a_minute_of_the_day() {
        assert!(LocalWall::new().minute() < 24 * 60);
    }
}
