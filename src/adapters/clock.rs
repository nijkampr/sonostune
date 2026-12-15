//! The computer's clock in local time. The standard library only knows UTC, so
//! the offset of the time zone comes from the system (libc on Mac and Linux,
//! the Windows time zone call there), and is asked again in every minute so a
//! change to summer time moves the rules with it in that very minute.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::app::auto::Wall;
use crate::domain::auto::{minute_of_day, weekday_of_day};
use crate::i18n::msg;

/// The local UTC offset in seconds, read in the program itself (no helper
/// program to start, nothing to wait for). If the system won't say, it is 0,
/// which reads as UTC, and the first time that happens a line on stderr says so.
pub fn local_offset() -> i64 {
    match system_offset() {
        Some(secs) => secs,
        None => {
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Ordering::Relaxed) {
                eprintln!("{}", msg!("clock-no-time-zone"));
            }
            0
        }
    }
}

#[cfg(unix)]
fn system_offset() -> Option<i64> {
    let now: libc::time_t = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs().try_into().ok()?;
    // SAFETY: `tm` is plain numbers and pointers, all zero is a valid value; localtime_r only writes into it.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // read the zone again, so a change in the system settings shows up in a long run
    extern "C" {
        fn tzset();
    }
    // SAFETY: tzset is in every C library and takes nothing.
    unsafe { tzset() };
    let done = unsafe { libc::localtime_r(&now, &mut tm) };
    if done.is_null() {
        return None;
    }
    // a C long: 32 bits on some systems
    #[allow(clippy::useless_conversion)]
    Some(i64::from(tm.tm_gmtoff))
}

#[cfg(windows)]
fn system_offset() -> Option<i64> {
    use windows_sys::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
    // SAFETY: the struct is plain numbers, all zero is valid; the call only writes into it.
    let mut info: TIME_ZONE_INFORMATION = unsafe { std::mem::zeroed() };
    let id = unsafe { GetTimeZoneInformation(&mut info) };
    windows_offset(id, info.Bias, info.StandardBias, info.DaylightBias)
}

#[cfg(not(any(unix, windows)))]
fn system_offset() -> Option<i64> {
    None
}

/// Windows counts the other way round: minutes to add to local time to get UTC.
/// `id` is what GetTimeZoneInformation returns: 0 no summer time here, 1 standard, 2 summer time, anything else failed.
#[cfg_attr(not(windows), allow(dead_code))]
fn windows_offset(id: u32, bias: i32, standard_bias: i32, daylight_bias: i32) -> Option<i64> {
    let extra = match id {
        0 | 1 => standard_bias,
        2 => daylight_bias,
        _ => return None,
    };
    Some(-(i64::from(bias) + i64::from(extra)) * 60)
}

/// The wall clock, in local time.
pub struct LocalWall {
    /// The offset, and the minute (since 1970) it was asked in. A change to summer time happens on a whole minute, so an
    /// offset is never kept past the minute it was asked in.
    offset: Mutex<Option<(u64, i64)>>,
    /// Where the offset comes from: the system, or a test's own.
    source: fn(u64) -> i64,
}

impl LocalWall {
    pub fn new() -> LocalWall {
        LocalWall { offset: Mutex::new(None), source: |_| local_offset() }
    }

    fn offset(&self, secs: u64) -> i64 {
        let mut cached = self.offset.lock().unwrap_or_else(|e| e.into_inner());
        let minute = secs / 60;
        match *cached {
            Some((at, v)) if at == minute => v,
            _ => {
                let v = (self.source)(secs);
                *cached = Some((minute, v));
                v
            }
        }
    }

    /// The minute of the day and the day of the week at this moment (seconds since 1970).
    fn at(&self, secs: u64) -> (u16, u8) {
        let offset = self.offset(secs);
        (minute_of_day(secs, offset), weekday_of_day(secs, offset))
    }
}

impl Default for LocalWall {
    fn default() -> Self {
        Self::new()
    }
}

impl Wall for LocalWall {
    fn when(&self) -> (u16, u8) {
        self.at(SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_counts_minutes_west_and_flips_in_summer() {
        // Amsterdam: bias -60, summer time adds another -60
        assert_eq!(windows_offset(1, -60, 0, -60), Some(3600));
        assert_eq!(windows_offset(2, -60, 0, -60), Some(7200));
        // New York in winter: bias 300
        assert_eq!(windows_offset(1, 300, 0, -60), Some(-18000));
        // UTC, and a zone without summer time
        assert_eq!(windows_offset(0, 0, 0, 0), Some(0));
        assert_eq!(windows_offset(0, -330, 0, 0), Some(19800));
        // the call failed
        assert_eq!(windows_offset(0xFFFF_FFFF, -60, 0, -60), None);
    }

    #[cfg(unix)]
    #[test]
    fn the_system_offset_is_a_real_one() {
        let secs = system_offset().expect("the system knows its time zone");
        // the whole world is between UTC-12 and UTC+14, in whole quarter hours
        assert!((-12 * 3600..=14 * 3600).contains(&secs), "{secs}");
        assert_eq!(secs % 900, 0);
    }

    /// Amsterdam on 2026-03-29: at 01:00 UTC (02:00 local) the clock goes to 03:00.
    const SPRING: u64 = 1774746000;
    /// And on 2026-10-25: at 01:00 UTC (03:00 local) it goes back to 02:00.
    const AUTUMN: u64 = 1792890000;

    fn amsterdam(secs: u64) -> i64 {
        if secs >= SPRING { 7200 } else { 3600 }
    }

    #[test]
    fn the_offset_changes_in_the_very_minute_summer_time_starts_and_ends() {
        let wall = LocalWall { offset: Mutex::new(None), source: amsterdam };
        // the minute before: 01:59 local, a Sunday (0), and the offset is asked
        assert_eq!(wall.at(SPRING - 30), (60 + 59, 0));
        // a second after the change it is 03:00 and not 02:00 again: a rule for 03:00 is not missed, and one for 02:00 does not run twice
        assert_eq!(wall.at(SPRING), (3 * 60, 0));
        assert_eq!(wall.at(SPRING + 1), (3 * 60, 0));
        // and the same going back, in autumn: the offset is asked again in the minute of the change
        let wall = LocalWall { offset: Mutex::new(None), source: |secs| if secs >= AUTUMN { 3600 } else { 7200 } };
        assert_eq!(wall.at(AUTUMN - 1).0, 2 * 60 + 59);
        assert_eq!(wall.at(AUTUMN).0, 2 * 60);
    }

    #[test]
    fn a_minute_that_has_the_same_offset_asks_the_system_once() {
        use std::sync::atomic::AtomicUsize;
        static ASKED: AtomicUsize = AtomicUsize::new(0);
        let wall = LocalWall { offset: Mutex::new(None), source: |_| { ASKED.fetch_add(1, Ordering::SeqCst); 3600 } };
        let minute = 1_774_000_020;
        for secs in minute..minute + 60 {
            wall.at(secs);
        }
        assert_eq!(ASKED.load(Ordering::SeqCst), 1, "once for the whole minute");
        wall.at(minute + 60);
        assert_eq!(ASKED.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn the_local_minute_is_a_minute_of_the_day() {
        assert!(LocalWall::new().minute() < 24 * 60);
    }
}
