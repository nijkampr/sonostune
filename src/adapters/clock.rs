//! The computer's clock in local time. The standard library only knows UTC, so
//! the offset of the time zone comes from the system (libc on Mac and Linux,
//! the Windows time zone call there), and is asked again every minute so a
//! change to summer time moves the rules with it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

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
    fn weekday(&self) -> u8 {
        let secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        weekday_of_day(secs, self.offset())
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

    #[test]
    fn the_local_minute_is_a_minute_of_the_day() {
        assert!(LocalWall::new().minute() < 24 * 60);
    }
}
