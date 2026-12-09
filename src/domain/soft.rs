//! Soft alarms: an alarm made with `alarm add --soft` is kept on the speaker at a start volume you can hear (`start_for`),
//! and sonostune, while it runs, brings the volume up from there when the alarm rings. What is kept here is only what the
//! climb needs: which alarm, which room, how loud it gets to and how long it takes. Never what the alarm plays.
//! Pure: nothing here talks to a speaker or a disk.

use std::time::Duration;

use super::alarm::{Alarm, Recurrence, SpeakerTime};

/// The quietest start volume: soft, but still heard.
const MIN_START: u8 = 5;

/// How many minutes after its start time an alarm still counts as ringing.
pub const WINDOW_MINUTES: u16 = 5;

/// The volume a soft alarm that climbs to `to` is kept at on the speaker: a third of it, at least 5 and always below `to`
/// (so there is something to climb). `to` is 2 or more.
pub fn start_for(to: u8) -> u8 {
    (to / 3).max(MIN_START).min(to.saturating_sub(1))
}

/// One soft alarm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Soft {
    /// The alarm's number on the speaker.
    pub id: String,
    /// The room it rings in (its Sonos unit id).
    pub room: String,
    /// How loud it gets to, above its start volume and up to 100.
    pub to: u8,
    /// How long the climb takes.
    pub length: Duration,
}

/// Is this alarm still the one we made: at the start volume of a climb to `to`? An alarm given another volume in the Sonos
/// app is the person's now and is left alone.
pub fn is_ours(alarm: &Alarm, to: u8) -> bool {
    alarm.volume_percent() == Some(start_for(to))
}

/// How many minutes ago the alarm started, when it is ringing now by the speaker's clock: its time was within the last
/// `WINDOW_MINUTES`, today is one of its days, and it is on. A Once alarm that is off counts when it was on the last time
/// anyone looked (`was_on`): the Sonos app turns a Once alarm off as it rings. One that was off before its time never
/// rings. None for an alarm that is not ringing now. Music started by hand at any other time is never taken for an alarm.
pub fn ringing(alarm: &Alarm, now: &SpeakerTime, was_on: bool) -> Option<u16> {
    let start = alarm.time()?;
    let (n, s) = (u16::from(now.time.hour) * 60 + u16::from(now.time.minute), u16::from(start.hour) * 60 + u16::from(start.minute));
    let since = (n + 1440 - s) % 1440;
    if since > WINDOW_MINUTES {
        return None;
    }
    // just after midnight the day it started on is yesterday
    let day = if n < s { (now.weekday + 6) % 7 } else { now.weekday };
    let days = alarm.days();
    if !days.rings_on(day) {
        return None;
    }
    (alarm.enabled || (is_once(alarm) && was_on)).then_some(since)
}

/// How many minutes until the alarm starts ringing by the speaker's clock: 0 while it rings, None when it never will (it is
/// off, or its start does not read). The speaker's seconds are not known, so the answer is up to a minute too high.
pub fn minutes_to_ring(alarm: &Alarm, now: &SpeakerTime, was_on: bool) -> Option<u32> {
    if ringing(alarm, now, was_on).is_some() {
        return Some(0);
    }
    if !alarm.enabled {
        return None;
    }
    let start = alarm.time()?;
    let (n, s) = (i64::from(now.time.hour) * 60 + i64::from(now.time.minute), i64::from(start.hour) * 60 + i64::from(start.minute));
    let days = alarm.days();
    (0..=7i64).find_map(|d| {
        let wait = d * 1440 + s - n;
        (wait > 0 && days.rings_on(((i64::from(now.weekday) + d) % 7) as u8)).then_some(wait as u32)
    })
}

/// Does the alarm ring once and then turn itself off?
pub fn is_once(alarm: &Alarm) -> bool {
    alarm.days() == Recurrence::Once || alarm.recurrence.trim() == "ON_"
}

/// The day an alarm that is ringing now started on (after midnight that is yesterday), counted like `SpeakerTime::date`.
pub fn start_day(alarm: &Alarm, now: &SpeakerTime) -> Option<u32> {
    let start = alarm.time()?;
    let before = (now.time.hour, now.time.minute) < (start.hour, start.minute);
    Some(if before { now.date.saturating_sub(1) } else { now.date })
}

/// The text kept in the settings folder: one soft alarm per line, "id room to seconds".
pub fn to_text(list: &[Soft]) -> String {
    list.iter()
        .filter(|s| ok_word(&s.id) && ok_word(&s.room))
        .map(|s| format!("{} {} {} {}\n", s.id, s.room, s.to, s.length.as_secs()))
        .collect()
}

fn ok_word(w: &str) -> bool {
    !w.is_empty() && !w.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// Read the text back. A line that does not read is dropped, never guessed at.
pub fn from_text(text: &str) -> Vec<Soft> {
    let mut out: Vec<Soft> = Vec::new();
    for line in text.lines() {
        let p: Vec<&str> = line.split_whitespace().collect();
        let [id, room, to, secs] = p[..] else { continue };
        let (Ok(to), Ok(secs)) = (to.parse::<u8>(), secs.parse::<u64>()) else { continue };
        if !(2..=100).contains(&to) || secs == 0 || secs > super::fade::MAX.as_secs() {
            continue;
        }
        if out.iter().any(|s| s.id == id && s.room == room) {
            continue;
        }
        out.push(Soft { id: id.into(), room: room.into(), to, length: Duration::from_secs(secs) });
    }
    out
}

/// The list with this soft alarm in it (replacing the one with the same alarm and room).
pub fn with(list: &[Soft], soft: Soft) -> Vec<Soft> {
    let mut out: Vec<Soft> = list.iter().filter(|s| !(s.id == soft.id && s.room == soft.room)).cloned().collect();
    out.push(soft);
    out
}

/// The list without the soft alarm with this number, in any room.
pub fn without(list: &[Soft], id: &str) -> Vec<Soft> {
    list.iter().filter(|s| s.id != id).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::alarm::TimeOfDay;

    fn soft(id: &str, to: u8, mins: u64) -> Soft {
        Soft { id: id.into(), room: "RINCON_A".into(), to, length: Duration::from_secs(mins * 60) }
    }

    #[test]
    fn the_text_round_trips() {
        let list = vec![soft("14", 30, 10), soft("15", 100, 180)];
        assert_eq!(from_text(&to_text(&list)), list);
    }

    #[test]
    fn lines_that_do_not_read_are_dropped() {
        let text = "14 RINCON_A 30 600\nnonsense\n15 RINCON_A 1 600\n16 RINCON_A 101 600\n17 RINCON_A 30 0\n18 RINCON_A 30 99999\n19 RINCON_A x 600\n14 RINCON_A 40 60\n20 RINCON_A 30 600 extra\n";
        assert_eq!(from_text(text), vec![soft("14", 30, 10)], "a start volume or less, over 100, no time, too long, a repeat, extra words");
    }

    #[test]
    fn a_word_with_a_space_in_it_is_not_written() {
        let bad = Soft { id: "1 2".into(), ..soft("1", 30, 5) };
        assert_eq!(to_text(&[bad, soft("", 30, 5)]), "");
    }

    #[test]
    fn with_replaces_and_without_removes() {
        let list = with(&[soft("14", 30, 10)], soft("14", 50, 20));
        assert_eq!(list, vec![soft("14", 50, 20)]);
        assert!(without(&list, "14").is_empty());
        assert_eq!(without(&list, "15"), list);
    }

    fn at(weekday: u8, hour: u8, minute: u8) -> SpeakerTime {
        SpeakerTime::weekday_at(weekday, TimeOfDay { hour, minute })
    }

    fn alarm(days: &Recurrence, volume: u8) -> Alarm {
        Alarm::new(TimeOfDay { hour: 7, minute: 0 }, days, "RINCON_A", volume)
    }

    #[test]
    fn the_start_volume_is_a_third_at_least_five_and_below_the_target() {
        for (to, start) in [(100, 33), (30, 10), (15, 5), (12, 5), (6, 5), (5, 4), (3, 2), (2, 1)] {
            assert_eq!(start_for(to), start, "to {to}");
            assert!(start_for(to) < to);
        }
    }

    #[test]
    fn an_alarm_is_ours_only_at_the_start_volume_of_its_climb() {
        assert!(is_ours(&alarm(&Recurrence::Daily, 10), 30));
        assert!(!is_ours(&alarm(&Recurrence::Daily, 11), 30), "given another volume in the Sonos app");
        assert!(!is_ours(&Alarm { volume: "x".into(), ..alarm(&Recurrence::Daily, 10) }, 30));
    }

    #[test]
    fn an_alarm_rings_for_a_few_minutes_after_its_time() {
        let a = alarm(&Recurrence::Daily, 10);
        assert_eq!(ringing(&a, &at(1, 7, 0), false), Some(0));
        assert_eq!(ringing(&a, &at(1, 7, 5), false), Some(5));
        assert_eq!(ringing(&a, &at(1, 7, 6), false), None, "the window is over");
        assert_eq!(ringing(&a, &at(1, 6, 59), false), None, "not yet");
        assert_eq!(ringing(&a, &at(1, 23, 30), false), None, "music resumed at night");
    }

    #[test]
    fn the_window_goes_over_midnight_and_the_day_is_the_one_it_started_on() {
        let late = Alarm::new(TimeOfDay { hour: 23, minute: 58 }, &Recurrence::Weekdays, "RINCON_A", 10);
        // Monday 00:01 is three minutes after a Sunday 23:58 alarm, which weekdays do not include
        assert_eq!(ringing(&late, &at(1, 0, 1), false), None);
        // Tuesday 00:01 follows Monday 23:58
        assert_eq!(ringing(&late, &at(2, 0, 1), false), Some(3));
    }

    #[test]
    fn the_days_of_an_alarm_count() {
        let weekdays = alarm(&Recurrence::Weekdays, 10);
        assert_eq!(ringing(&weekdays, &at(6, 7, 1), false), None, "Saturday");
        assert_eq!(ringing(&weekdays, &at(5, 7, 1), false), Some(1));
        let mon_wed = alarm(&Recurrence::parse_typed("mon,wed").unwrap(), 10);
        assert_eq!(ringing(&mon_wed, &at(2, 7, 1), false), None);
        assert_eq!(ringing(&mon_wed, &at(3, 7, 1), false), Some(1));
    }

    #[test]
    fn an_alarm_that_is_off_rings_only_when_it_is_a_once_alarm_that_was_on_when_last_looked_at() {
        let off = |a: Alarm| a.with_enabled(false);
        assert_eq!(ringing(&off(alarm(&Recurrence::Daily, 10)), &at(1, 7, 1), true), None, "a repeating alarm that is off is the person's");
        assert_eq!(ringing(&off(alarm(&Recurrence::Once, 10)), &at(1, 7, 1), true), Some(1), "turned off as it rang");
        assert_eq!(ringing(&off(alarm(&Recurrence::Once, 10)), &at(1, 7, 1), false), None, "off before its time");
        let on_underscore = Alarm { recurrence: "ON_".into(), enabled: false, ..alarm(&Recurrence::Once, 10) };
        assert_eq!(ringing(&on_underscore, &at(1, 7, 1), true), Some(1));
        assert_eq!(ringing(&on_underscore, &at(1, 7, 1), false), None);
        assert_eq!(ringing(&alarm(&Recurrence::Once, 10), &at(1, 7, 1), false), Some(1), "on is on");
    }

    #[test]
    fn the_minutes_until_an_alarm_rings_follow_its_days_and_never_come_for_one_that_is_off() {
        let daily = alarm(&Recurrence::Daily, 10);
        assert_eq!(minutes_to_ring(&daily, &at(1, 6, 0), false), Some(60));
        assert_eq!(minutes_to_ring(&daily, &at(1, 6, 57), false), Some(3));
        assert_eq!(minutes_to_ring(&daily, &at(1, 7, 0), false), Some(0), "ringing now");
        assert_eq!(minutes_to_ring(&daily, &at(1, 7, 5), false), Some(0), "still in the window");
        assert_eq!(minutes_to_ring(&daily, &at(1, 7, 6), false), Some(24 * 60 - 6), "tomorrow's");
        assert_eq!(minutes_to_ring(&daily, &at(1, 23, 59), false), Some(7 * 60 + 1));
        // a weekday alarm on a Friday evening waits for Monday, and on a Saturday too
        let weekdays = alarm(&Recurrence::Weekdays, 10);
        assert_eq!(minutes_to_ring(&weekdays, &at(5, 8, 0), false), Some(3 * 1440 - 60));
        assert_eq!(minutes_to_ring(&weekdays, &at(6, 8, 0), false), Some(2 * 1440 - 60));
        // an alarm on one day a week is at most a week away
        let sunday = alarm(&Recurrence::parse_typed("sun").unwrap(), 10);
        assert_eq!(minutes_to_ring(&sunday, &at(0, 7, 6), false), Some(7 * 1440 - 6));
        // off: the person's, never ours (a Once alarm turned off as it rang still counts while it rings)
        assert_eq!(minutes_to_ring(&daily.clone().with_enabled(false), &at(1, 6, 0), false), None);
        let once_off = alarm(&Recurrence::Once, 10).with_enabled(false);
        assert_eq!(minutes_to_ring(&once_off, &at(1, 7, 1), true), Some(0));
        assert_eq!(minutes_to_ring(&once_off, &at(1, 8, 0), true), None);
        // a start time that does not read
        assert_eq!(minutes_to_ring(&Alarm { start: "x".into(), ..daily }, &at(1, 6, 0), false), None);
    }

    #[test]
    fn the_day_an_alarm_started_on_is_yesterday_after_midnight() {
        let late = Alarm::new(TimeOfDay { hour: 23, minute: 58 }, &Recurrence::Daily, "RINCON_A", 10);
        let now = SpeakerTime::on(20_000, TimeOfDay { hour: 0, minute: 1 });
        assert_eq!(start_day(&late, &now), Some(19_999));
        let now = SpeakerTime::on(20_000, TimeOfDay { hour: 23, minute: 59 });
        assert_eq!(start_day(&late, &now), Some(20_000));
    }

    #[test]
    fn the_speakers_date_and_time_read_with_the_day_of_the_week() {
        // 2026-12-08 is a Tuesday, 2024-02-29 a Thursday, 2000-01-01 a Saturday
        let t = |text: &str| SpeakerTime::parse(text).map(|t| (t.date, t.weekday, t.time.hour, t.time.minute));
        assert_eq!(t("1970-01-01 00:00:00"), Some((0, 4, 0, 0)));
        assert_eq!(t("2026-12-08 07:01:12"), Some((20_795, 2, 7, 1)));
        assert_eq!(t("2024-02-29 23:59:59"), Some((19_782, 4, 23, 59)));
        assert_eq!(t(" 2000-01-01 00:00:00 "), Some((10_957, 6, 0, 0)));
        for bad in ["", "07:01:12", "2026-13-08 07:01:12", "2026-12 07:01:12", "2026-12-08", "2026-12-08 25:00:00", "x-y-z 07:00:00"] {
            assert_eq!(SpeakerTime::parse(bad), None, "{bad:?}");
        }
    }
}
