//! Alarms: what the speaker stores, said in plain words, and what a person
//! types to make one. Pure: nothing here talks to a speaker.
//!
//! An alarm keeps the speaker's own text for every field. Changing one thing
//! (on or off) sends the rest back exactly as it came, so an alarm that was
//! set up in the Sonos app (a playlist, an odd schedule) is never rewritten.

use super::auto::{Action, Rule, Trigger, Window};
use super::library::Entry;
use super::now::clean_text;
use crate::i18n::{list_and, msg};
use std::fmt;

/// The Sonos chime: what a new alarm plays.
pub const CHIME: &str = "x-rincon-buzzer:0";

/// Is this address the speaker's own alarm chime (it plays while an alarm rings or is snoozed)?
pub fn is_chime_uri(uri: &str) -> bool {
    uri.trim().to_ascii_lowercase().starts_with("x-rincon-buzzer:")
}
/// The volume of a new alarm.
pub const DEFAULT_VOLUME: u8 = 20;
/// How long a new alarm rings before it stops by itself.
const DURATION: &str = "01:00:00";
/// How many minutes before an alarm the rooms that ring with it are grouped.
pub const GROUP_BEFORE: u16 = 3;

/// The short name of a day, 0 being Sunday as the speaker counts.
fn day_name(day: u8) -> String {
    match day {
        0 => msg!("alarm-day-sun"),
        1 => msg!("alarm-day-mon"),
        2 => msg!("alarm-day-tue"),
        3 => msg!("alarm-day-wed"),
        4 => msg!("alarm-day-thu"),
        5 => msg!("alarm-day-fri"),
        _ => msg!("alarm-day-sat"),
    }
}
/// Monday first, as a week reads.
const WEEK: [u8; 7] = [1, 2, 3, 4, 5, 6, 0];
const WEEKDAYS: u8 = 0b0011_1110;
const WEEKENDS: u8 = 0b0100_0001;
const EVERY_DAY: u8 = 0b0111_1111;


/// What was typed after --volume: 1 to 100.
pub fn parse_volume(text: &str) -> Result<u8, String> {
    let t = text.trim();
    match t.parse::<i64>() {
        Ok(0) => Err(msg!("alarm-volume-zero")),
        Ok(v @ 1..=100) => Ok(v as u8),
        Ok(_) => Err(msg!("alarm-volume-range", got = clean_text(t))),
        Err(_) => Err(msg!("alarm-volume-unreadable", text = clean_text(text))),
    }
}

/// The longest an alarm may ring: a day less a minute, as `HH:MM` can say.
const LONGEST: u64 = 24 * 60 - 1;

/// What was typed after --length: how long an alarm rings, in whole minutes (`30m`, `1h`, `1h30m` or `90`).
pub fn parse_length(text: &str) -> Result<u16, String> {
    let t: String = text.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
    match super::sleep::minutes(&t) {
        None => Err(msg!("alarm-length-unreadable", text = clean_text(text))),
        Some(0) => Err(msg!("alarm-length-zero")),
        Some(m) if m > LONGEST => Err(msg!("alarm-length-long")),
        Some(m) => Ok(m as u16),
    }
}

/// What was typed for a snooze: whole minutes, from 1 minute to 1 hour (`10m`, `1h` or `10`).
pub fn parse_snooze(text: &str) -> Result<u16, String> {
    let t: String = text.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
    match super::sleep::minutes(&t) {
        None => Err(msg!("alarm-snooze-unreadable", text = clean_text(text))),
        Some(m) if !(1..=60).contains(&m) => Err(msg!("alarm-snooze-range")),
        Some(m) => Ok(m as u16),
    }
}

/// What the speaker's own clock says: the day (counted from 1 January 1970), its day of the week (0 is Sunday, as for an
/// alarm) and the time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpeakerTime {
    pub date: u32,
    pub weekday: u8,
    pub time: TimeOfDay,
}

impl SpeakerTime {
    /// A day (counted from 1 January 1970, a Thursday) and a time.
    pub fn on(date: u32, time: TimeOfDay) -> SpeakerTime {
        SpeakerTime { date, weekday: ((date + 4) % 7) as u8, time }
    }

    /// The speaker's "2026-12-08 07:01:12". None when it does not read as a date and a time.
    pub fn parse(text: &str) -> Option<SpeakerTime> {
        let (date, time) = text.trim().split_once(' ')?;
        let mut d = date.split('-');
        let (y, m, day): (i64, i64, i64) = (d.next()?.parse().ok()?, d.next()?.parse().ok()?, d.next()?.parse().ok()?);
        if d.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&day) || !(1970..=2999).contains(&y) {
            return None;
        }
        // days since 1970-01-01 (the civil calendar, March first)
        let y = if m <= 2 { y - 1 } else { y };
        let era = y / 400;
        let yoe = y - era * 400;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        let days = u32::try_from(era * 146_097 + doe - 719_468).ok()?;
        Some(SpeakerTime::on(days, TimeOfDay::parse(time)?))
    }

    /// For tests: some day with this day of the week.
    #[cfg(test)]
    pub fn weekday_at(weekday: u8, time: TimeOfDay) -> SpeakerTime {
        SpeakerTime::on(20_000 + (u32::from(weekday) + 2) % 7, time)
    }
}

/// A time on the clock, to the minute. It is the speaker's own clock, never this computer's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeOfDay {
    pub hour: u8,
    pub minute: u8,
}

impl TimeOfDay {
    /// "7:30", "07:30" or "07:30:00" (what the speaker says).
    pub fn parse(text: &str) -> Option<TimeOfDay> {
        let mut parts = text.trim().split(':');
        let (h, m, s) = (parts.next()?, parts.next()?, parts.next());
        if parts.next().is_some() {
            return None;
        }
        let num = |t: &str, max: u8, width: std::ops::RangeInclusive<usize>| -> Option<u8> {
            if !width.contains(&t.len()) || !t.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            t.parse().ok().filter(|n| *n <= max)
        };
        if let Some(s) = s {
            num(s, 59, 2..=2)?;
        }
        Some(TimeOfDay { hour: num(h, 23, 1..=2)?, minute: num(m, 59, 2..=2)? })
    }

    /// What a person typed, or a sentence on what to type.
    pub fn parse_typed(text: &str) -> Result<TimeOfDay, String> {
        Self::parse(text).ok_or_else(|| msg!("alarm-time-unreadable", text = clean_text(text)))
    }

    /// The way the speaker wants it: HH:MM:SS.
    pub fn for_speaker(self) -> String {
        format!("{:02}:{:02}:00", self.hour, self.minute)
    }

    /// "07:30".
    pub fn words(self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }
}

/// On which days an alarm rings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Recurrence {
    Once,
    Daily,
    Weekdays,
    Weekends,
    /// These days, one bit each: Sunday is bit 0, as on the speaker.
    Days(u8),
    /// A schedule we don't know. It is kept as it came and shown as it is.
    Other(String),
}

impl Recurrence {
    /// The speaker's text: ONCE, DAILY, WEEKDAYS, WEEKENDS or ON_ and day numbers (0 is Sunday).
    pub fn from_speaker(text: &str) -> Recurrence {
        match text.trim() {
            "ONCE" => Recurrence::Once,
            "DAILY" => Recurrence::Daily,
            "WEEKDAYS" => Recurrence::Weekdays,
            "WEEKENDS" => Recurrence::Weekends,
            t => match t.strip_prefix("ON_") {
                Some(d) if !d.is_empty() && d.bytes().all(|b| (b'0'..=b'6').contains(&b)) => {
                    Recurrence::Days(d.bytes().fold(0, |m, b| m | 1 << (b - b'0')))
                }
                _ => Recurrence::Other(t.to_string()),
            },
        }
    }

    /// The text the speaker takes.
    pub fn for_speaker(&self) -> String {
        match self {
            Recurrence::Once => "ONCE".into(),
            Recurrence::Daily => "DAILY".into(),
            Recurrence::Weekdays => "WEEKDAYS".into(),
            Recurrence::Weekends => "WEEKENDS".into(),
            Recurrence::Days(mask) => format!("ON_{}", (0..7u8).filter(|d| mask & (1 << d) != 0).map(|d| d.to_string()).collect::<String>()),
            Recurrence::Other(t) => t.clone(),
        }
    }

    /// Does it ring on this day (0 is Sunday)? A schedule we don't know counts as yes.
    pub fn rings_on(&self, weekday: u8) -> bool {
        match self {
            Recurrence::Weekdays => (1..=5).contains(&weekday),
            Recurrence::Weekends => weekday == 0 || weekday == 6,
            Recurrence::Days(mask) => mask & (1 << (weekday % 7)) != 0,
            _ => true,
        }
    }

    /// The days as a schedule: a word for the usual ones, the days otherwise.
    pub fn of_mask(mask: u8) -> Recurrence {
        match mask {
            EVERY_DAY => Recurrence::Daily,
            WEEKDAYS => Recurrence::Weekdays,
            WEEKENDS => Recurrence::Weekends,
            m => Recurrence::Days(m),
        }
    }

    /// The choices the window's menu offers, the safest first.
    pub fn presets() -> [Recurrence; 4] {
        [Recurrence::Once, Recurrence::Daily, Recurrence::Weekdays, Recurrence::Weekends]
    }

    /// What was typed after --days: a word, or days like "mon,wed,fri".
    pub fn parse_typed(text: &str) -> Result<Recurrence, String> {
        let t = text.trim().to_lowercase();
        let unreadable = || msg!("alarm-days-unreadable", text = clean_text(text));
        match t.as_str() {
            "once" | "one" => return Ok(Recurrence::Once),
            "daily" | "everyday" | "every-day" | "every day" => return Ok(Recurrence::Daily),
            "weekdays" | "weekday" => return Ok(Recurrence::Weekdays),
            "weekends" | "weekend" => return Ok(Recurrence::Weekends),
            _ => {}
        }
        let mut mask = 0u8;
        for name in t.split(',') {
            let day = match name.trim() {
                "sun" | "sunday" => 0,
                "mon" | "monday" => 1,
                "tue" | "tues" | "tuesday" => 2,
                "wed" | "wednesday" => 3,
                "thu" | "thur" | "thurs" | "thursday" => 4,
                "fri" | "friday" => 5,
                "sat" | "saturday" => 6,
                _ => return Err(unreadable()),
            };
            mask |= 1 << day;
        }
        Ok(Recurrence::of_mask(mask))
    }

    /// The days as one bit each (Sunday is bit 0). A one-off and a schedule we don't know have none.
    pub fn mask(&self) -> u8 {
        match self {
            Recurrence::Daily => EVERY_DAY,
            Recurrence::Weekdays => WEEKDAYS,
            Recurrence::Weekends => WEEKENDS,
            Recurrence::Days(mask) => mask & EVERY_DAY,
            Recurrence::Once | Recurrence::Other(_) => 0,
        }
    }

    /// What to type for these days, as --days and "+days" read it: `weekdays`, `weekends`, `daily` or `mon,wed,fri`.
    pub fn typed(&self) -> String {
        match self {
            Recurrence::Daily => "daily".into(),
            Recurrence::Weekdays => "weekdays".into(),
            Recurrence::Weekends => "weekends".into(),
            other => other.day_keys().join(","),
        }
    }

    /// A fixed word for scripts, never translated: `once`, `daily`, `weekdays`, `weekends`, `days` (some days,
    /// see `day_keys`) or `own` (a schedule only the speaker's own app makes).
    pub fn key(&self) -> &'static str {
        match self {
            Recurrence::Once => "once",
            Recurrence::Daily => "daily",
            Recurrence::Weekdays => "weekdays",
            Recurrence::Weekends => "weekends",
            Recurrence::Days(mask) => match Recurrence::of_mask(*mask) {
                Recurrence::Days(_) => "days",
                other => other.key(),
            },
            // no days at all is how the speaker (and SoCo) write a one-off alarm
            Recurrence::Other(t) if clean_text(t) == "ON_" => "once",
            Recurrence::Other(_) => "own",
        }
    }

    /// The days it rings on as fixed words for scripts, never translated: `mon` to `sun`, Monday first. Empty for a
    /// one-off and for a schedule we don't know.
    pub fn day_keys(&self) -> Vec<&'static str> {
        const NAMES: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];
        WEEK.iter().filter(|d| self.mask() & (1 << **d) != 0).map(|d| NAMES[*d as usize]).collect()
    }

    /// In plain words: "Every day", "Mon to Fri", "Sat and Sun", "Mon, Wed and Fri".
    pub fn words(&self) -> String {
        match self {
            Recurrence::Once => msg!("alarm-days-once"),
            Recurrence::Daily => msg!("alarm-days-every-day"),
            Recurrence::Weekdays => msg!("alarm-days-weekdays"),
            Recurrence::Weekends => msg!("alarm-days-weekends"),
            Recurrence::Days(mask) => days_in_words(*mask),
            // no days at all is how the speaker (and SoCo) write a one-off alarm
            Recurrence::Other(t) => match clean_text(t).as_str() {
                "ON_" => msg!("alarm-days-once"),
                "" => msg!("alarm-days-own-schedule"),
                t => msg!("alarm-days-own-schedule-with", what = t),
            },
        }
    }
}

fn days_in_words(mask: u8) -> String {
    if mask & EVERY_DAY == EVERY_DAY {
        return msg!("alarm-days-every-day");
    }
    // runs of days that follow each other, Monday first
    let mut parts: Vec<String> = Vec::new();
    let mut i = 0;
    while i < 7 {
        if mask & (1 << WEEK[i]) == 0 {
            i += 1;
            continue;
        }
        let mut j = i;
        while j + 1 < 7 && mask & (1 << WEEK[j + 1]) != 0 {
            j += 1;
        }
        if j - i >= 2 {
            parts.push(msg!("alarm-days-range", from = day_name(WEEK[i]), to = day_name(WEEK[j])));
        } else {
            parts.extend((i..=j).map(|k| day_name(WEEK[k])));
        }
        i = j + 1;
    }
    if parts.is_empty() {
        return msg!("alarm-days-none");
    }
    list_and(&parts)
}

/// What an alarm plays instead of the chime: the address and description of it
/// exactly as the speaker gave them to us (a favourite's description can carry
/// the music service's account details). It lives in memory only and goes back
/// to the speaker as it came: it is never shown, logged or saved, and `Debug`
/// leaves it out.
#[derive(Clone, PartialEq, Eq)]
pub struct Program {
    uri: String,
    meta: String,
    /// Its name for a person, cleaned.
    pub title: String,
}

impl fmt::Debug for Program {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Program").field("title", &self.title).finish_non_exhaustive()
    }
}

impl Program {
    /// A favourite, handed back the way the speaker listed it.
    pub fn from_entry(entry: &Entry) -> Program {
        Program { uri: entry.uri.clone(), meta: entry.meta.clone(), title: clean_text(&entry.title) }
    }
}

/// One alarm, as the speaker keeps it. Every field is the speaker's own text
/// (so editing one thing leaves the rest as it was); the methods read it for people.
/// `Debug` leaves the program's description out: it can carry account details.
#[derive(Clone, PartialEq, Eq)]
pub struct Alarm {
    /// Empty for an alarm that isn't made yet.
    pub id: String,
    pub start: String,
    pub duration: String,
    pub recurrence: String,
    pub enabled: bool,
    pub room_uuid: String,
    pub program_uri: String,
    pub program_meta: String,
    pub play_mode: String,
    pub volume: String,
    pub include_linked: String,
}

impl Alarm {
    /// A new alarm in a room, playing the Sonos chime.
    pub fn new(time: TimeOfDay, days: &Recurrence, room_uuid: &str, volume: u8) -> Alarm {
        Alarm {
            id: String::new(),
            start: time.for_speaker(),
            duration: DURATION.into(),
            recurrence: days.for_speaker(),
            enabled: true,
            room_uuid: room_uuid.into(),
            program_uri: CHIME.into(),
            program_meta: String::new(),
            play_mode: "NORMAL".into(),
            volume: volume.to_string(),
            include_linked: "0".into(),
        }
    }

    /// The same alarm playing something else than the chime.
    pub fn with_program(&self, program: &Program) -> Alarm {
        Alarm { program_uri: program.uri.clone(), program_meta: program.meta.clone(), ..self.clone() }
    }

    /// The same alarm at another time. Nothing else changes.
    pub fn with_time(&self, time: TimeOfDay) -> Alarm {
        Alarm { start: time.for_speaker(), ..self.clone() }
    }

    /// The same alarm on other days. Nothing else changes.
    pub fn with_days(&self, days: &Recurrence) -> Alarm {
        Alarm { recurrence: days.for_speaker(), ..self.clone() }
    }

    /// The same alarm at another volume (the speaker's own volume for it). Nothing else changes.
    pub fn with_volume(&self, volume: u8) -> Alarm {
        Alarm { volume: volume.to_string(), ..self.clone() }
    }

    /// The same alarm ringing for this many minutes. Nothing else changes.
    pub fn with_minutes(&self, minutes: u16) -> Alarm {
        Alarm { duration: format!("{:02}:{:02}:00", minutes / 60, minutes % 60), ..self.clone() }
    }

    /// The same alarm in another room. Nothing else changes.
    pub fn with_room(&self, room_uuid: &str) -> Alarm {
        Alarm { room_uuid: room_uuid.into(), ..self.clone() }
    }

    /// The same alarm playing the Sonos chime.
    pub fn with_chime(&self) -> Alarm {
        Alarm { program_uri: CHIME.into(), program_meta: String::new(), ..self.clone() }
    }

    /// Does it play what this favourite is (the same address)? The chime is not a favourite.
    pub fn plays_program(&self, program: &Program) -> bool {
        !self.program_uri.trim().is_empty() && self.program_uri.trim() == program.uri.trim()
    }

    /// The same alarm with the speaker's "include grouped rooms" switch on or off. Nothing else changes.
    pub fn with_linked(&self, on: bool) -> Alarm {
        Alarm { include_linked: if on { "1" } else { "0" }.into(), ..self.clone() }
    }

    /// Does the switch "include grouped rooms" say yes?
    pub fn linked(&self) -> bool {
        self.include_linked.trim() == "1"
    }

    /// The same alarm with another on or off. Nothing else changes.
    pub fn with_enabled(&self, on: bool) -> Alarm {
        Alarm { enabled: on, ..self.clone() }
    }

    /// The time it rings, if the speaker's text reads as one.
    pub fn time(&self) -> Option<TimeOfDay> {
        TimeOfDay::parse(&self.start)
    }

    pub fn days(&self) -> Recurrence {
        Recurrence::from_speaker(&self.recurrence)
    }

    /// How long it rings, in minutes, when the speaker's text reads as a length (a new alarm rings for an hour).
    pub fn minutes_long(&self) -> Option<u16> {
        let mut parts = self.duration.trim().split(':').map(|p| p.parse::<u16>().ok());
        let (h, m) = (parts.next()??, parts.next()??);
        (m < 60 && h < 24).then(|| h * 60 + m).filter(|n| *n > 0)
    }

    /// The rule that groups `rooms` for this alarm, marked `+alarm <number>` when the alarm has a number: this room leads and they join it a few minutes before the alarm,
    /// on the days it rings, until it is over. None for an alarm that rings once or on a schedule we don't know (a
    /// rule that repeats would group the rooms on days it does not ring).
    pub fn group_rule(&self, rooms: &[String]) -> Option<Rule> {
        let (time, mask) = (self.time()?, self.days().mask());
        if mask == 0 || rooms.is_empty() {
            return None;
        }
        let at = u16::from(time.hour) * 60 + u16::from(time.minute);
        let (from, to) = ((at + 1440 - GROUP_BEFORE) % 1440, (at + self.minutes_long().unwrap_or(60)) % 1440);
        // a rule counts the day its window starts on: for an alarm in the first minutes of a day that is the day before
        let mask = if at < GROUP_BEFORE { (mask >> 1) | ((mask & 1) << 6) } else { mask };
        let alarm = Some(self.id.clone()).filter(|id| !id.is_empty());
        Some(Rule { trigger: Trigger::Any, window: Some(Window { from, to }), action: Action::Lead(rooms.to_vec()), regroup: false, light: None, lock: None, ceiling: None, play: None, days: Some(mask), off: false, alarm })
    }

    /// Is this rule the one `alarm add --with` made for this alarm? Only the marker counts: the rule says `+alarm` and
    /// this alarm's number. A rule written by hand has no marker, so it is never taken for ours, whatever its time,
    /// days or rooms. (The speaker's numbers are not reused for a new alarm, as far as we know.)
    pub fn owns(&self, rule: &Rule) -> bool {
        !self.id.is_empty() && rule.alarm.as_deref() == Some(self.id.as_str()) && matches!(rule.action, Action::Lead(_))
    }

    /// The rule, switched on or off.
    pub fn switched(rule: &Rule, on: bool) -> Rule {
        Rule { off: !on, ..rule.clone() }
    }

    /// The rooms that join this alarm's room for it, according to these rules. Empty for an alarm that has none.
    pub fn rooms_with(&self, rules: &[Rule]) -> Vec<String> {
        let mut rooms: Vec<String> = Vec::new();
        for rule in rules.iter().filter(|r| self.owns(r)) {
            if let Action::Lead(names) = &rule.action {
                for n in names {
                    if !rooms.iter().any(|r| super::rooms::same(r, n)) {
                        rooms.push(n.clone());
                    }
                }
            }
        }
        rooms
    }

    /// "07:30", or the speaker's text when it doesn't read as a time.
    pub fn time_words(&self) -> String {
        self.time().map(TimeOfDay::words).unwrap_or_else(|| clean_text(&self.start))
    }

    pub fn volume_percent(&self) -> Option<u8> {
        self.volume.trim().parse().ok().filter(|v| *v <= 100)
    }

    /// What it plays as a fixed word for scripts, never translated: `chime`, `named` (the Sonos app gave it a name),
    /// `unnamed` (no address at all) or `chosen` (something picked, with no name we can read).
    pub fn source_key(&self) -> &'static str {
        let uri = self.program_uri.trim();
        if is_chime_uri(uri) {
            "chime"
        } else if !clean_text(&didl_title(&self.program_meta)).is_empty() {
            "named"
        } else if uri.is_empty() {
            "unnamed"
        } else {
            "chosen"
        }
    }

    /// What it plays: the chime, the name the Sonos app gave it, or what the address says.
    pub fn plays(&self) -> String {
        let uri = self.program_uri.trim();
        if is_chime_uri(uri) {
            return msg!("alarm-plays-chime");
        }
        let title = clean_text(&didl_title(&self.program_meta));
        if !title.is_empty() {
            return title;
        }
        match uri {
            "" => msg!("alarm-plays-unnamed"),
            _ => msg!("alarm-plays-chosen"),
        }
    }
}

impl fmt::Debug for Alarm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Alarm")
            .field("id", &self.id)
            .field("start", &self.start)
            .field("recurrence", &self.recurrence)
            .field("enabled", &self.enabled)
            .field("room_uuid", &self.room_uuid)
            .field("program_uri", &"..")
            .field("program_meta", &format_args!("{} bytes", self.program_meta.len()))
            .finish_non_exhaustive()
    }
}

/// The title in an item's metadata (the speaker keeps what an alarm plays as one).
fn didl_title(meta: &str) -> String {
    let Some(a) = meta.find("<dc:title>") else { return String::new() };
    let rest = &meta[a + "<dc:title>".len()..];
    let Some(b) = rest.find("</dc:title>") else { return String::new() };
    rest[..b].replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// The alarms a speaker has, and how many it listed that we couldn't read (no number to act on).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AlarmList {
    pub alarms: Vec<Alarm>,
    pub unreadable: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_an_alarm_plays_never_shows_in_its_debug_text() {
        let secret = "SA_RINCON9999_X_#Svc9999-0-Token";
        let p = Program::from_entry(&Entry { title: "Radio".into(), uri: format!("x-sonosapi-stream:s1?sid=254&sn={secret}"), meta: format!("<desc id=\"cdudn\">{secret}</desc>"), ..Default::default() });
        let a = Alarm::new(TimeOfDay { hour: 7, minute: 0 }, &Recurrence::Daily, "RINCON_A", 20).with_program(&p);
        assert_eq!((a.program_uri.as_str(), a.program_meta.as_str()), (format!("x-sonosapi-stream:s1?sid=254&sn={secret}").as_str(), format!("<desc id=\"cdudn\">{secret}</desc>").as_str()));
        for text in [format!("{p:?}"), format!("{a:?}"), format!("{:#?}", Some(&a))] {
            assert!(!text.contains(secret) && !text.contains("cdudn") && !text.contains("sid=254"), "{text}");
        }
        assert!(format!("{p:?}").contains("Radio"));
    }

    #[test]
    fn a_favourite_keeps_the_speakers_text_and_a_name_without_control_characters() {
        let e = Entry { title: "Ra\x1b[2Jdio".into(), uri: "u:1?a=1&b=2".into(), meta: "<m/>".into(), ..Default::default() };
        let p = Program::from_entry(&e);
        let a = Alarm::new(TimeOfDay { hour: 7, minute: 0 }, &Recurrence::Daily, "RINCON_A", 20).with_program(&p);
        assert_eq!((a.program_uri.as_str(), a.program_meta.as_str(), p.title.as_str()), ("u:1?a=1&b=2", "<m/>", "Ra[2Jdio"));
    }

    #[test]
    fn days_and_sources_have_fixed_words_that_never_follow_the_language() {
        let key = |text: &str| Recurrence::from_speaker(text).key();
        assert_eq!([key("ONCE"), key("ON_"), key("DAILY"), key("WEEKDAYS"), key("WEEKENDS"), key("ON_135"), key("ON_0123456"), key("ON_12345"), key("ON_06"), key("SOMETIMES"), key("")], ["once", "once", "daily", "weekdays", "weekends", "days", "daily", "weekdays", "weekends", "own", "own"]);
        let days = |text: &str| Recurrence::from_speaker(text).day_keys();
        assert_eq!(days("WEEKDAYS"), ["mon", "tue", "wed", "thu", "fri"]);
        assert_eq!(days("WEEKENDS"), ["sat", "sun"], "Monday first, Sunday last");
        assert_eq!(days("ON_531"), ["mon", "wed", "fri"]);
        assert_eq!(days("DAILY").len(), 7);
        assert!(days("ONCE").is_empty() && days("ON_").is_empty() && days("SOMETIMES").is_empty());
        // the same in a made-up language: the words in the answer are not the words a person reads
        crate::i18n::tests::in_language("xx", || {
            assert_ne!(Recurrence::Weekdays.words(), "weekdays");
            assert_eq!(Recurrence::Weekdays.key(), "weekdays");
            assert_eq!(Recurrence::Days(0b0000_0010).day_keys(), ["mon"]);
        });
    }

    #[test]
    fn what_an_alarm_plays_has_a_fixed_word() {
        let mut a = Alarm::new(TimeOfDay { hour: 7, minute: 0 }, &Recurrence::Daily, "RINCON_A", 20);
        assert_eq!(a.source_key(), "chime");
        a.program_uri = "".into();
        assert_eq!(a.source_key(), "unnamed");
        a.program_uri = "x-sonosapi-stream:s1".into();
        assert_eq!(a.source_key(), "chosen");
        a.program_meta = "<dc:title>Morning radio</dc:title>".into();
        assert_eq!(a.source_key(), "named");
        crate::i18n::tests::in_language("xx", || assert_eq!(a.source_key(), "named"));
    }

    fn t(text: &str) -> Option<(u8, u8)> {
        TimeOfDay::parse(text).map(|t| (t.hour, t.minute))
    }

    #[test]
    fn times_in_every_spelling() {
        assert_eq!(t("07:30"), Some((7, 30)));
        assert_eq!(t("7:30"), Some((7, 30)));
        assert_eq!(t("07:30:00"), Some((7, 30)));
        assert_eq!(t(" 23:59 "), Some((23, 59)));
        assert_eq!(t("00:00"), Some((0, 0)));
    }

    #[test]
    fn odd_times_are_refused_with_an_example() {
        for bad in ["24:00", "7:60", "730", "7", "", "7:5", "7:30:5", "7:30:00:00", "-1:30", "+7:30", "07.30", "7:30pm", "ab:cd", ":30", "007:30"] {
            assert_eq!(t(bad), None, "{bad:?}");
            let e = TimeOfDay::parse_typed(bad).unwrap_err();
            assert!(e.starts_with("Couldn't read") && e.contains("07:30"), "{bad:?}: {e}");
        }
        assert_eq!(TimeOfDay::parse_typed("7:30").unwrap().for_speaker(), "07:30:00");
        assert_eq!(TimeOfDay::parse_typed("7:05").unwrap().words(), "07:05");
    }

    #[test]
    fn the_speakers_words_read_back() {
        use Recurrence::*;
        assert_eq!(Recurrence::from_speaker("ONCE"), Once);
        assert_eq!(Recurrence::from_speaker("DAILY"), Daily);
        assert_eq!(Recurrence::from_speaker("WEEKDAYS"), Weekdays);
        assert_eq!(Recurrence::from_speaker("WEEKENDS"), Weekends);
        assert_eq!(Recurrence::from_speaker("ON_12345"), Days(WEEKDAYS));
        assert_eq!(Recurrence::from_speaker("ON_06"), Days(WEEKENDS));
        assert_eq!(Recurrence::from_speaker("ON_1123"), Days(0b0000_1110), "a repeated day counts once");
    }

    #[test]
    fn odd_schedules_are_kept_as_they_came() {
        assert_eq!(Recurrence::from_speaker("ON_").words(), "Once", "no days is a one-off, as the speaker writes it");
        for odd in ["ON_", "ON_7", "ON_1x", "on_12", "", "SOMETIMES", "ON_-1"] {
            assert_eq!(Recurrence::from_speaker(odd), Recurrence::Other(odd.into()), "{odd:?}");
            assert_eq!(Recurrence::from_speaker(odd).for_speaker(), odd, "sent back unchanged");
        }
        assert_eq!(Recurrence::from_speaker("SOMETIMES").words(), "On its own schedule (SOMETIMES)");
        assert_eq!(Recurrence::from_speaker("").words(), "On its own schedule");
    }

    #[test]
    fn schedules_in_plain_words() {
        let w = |s: &str| Recurrence::from_speaker(s).words();
        assert_eq!(w("ONCE"), "Once");
        assert_eq!(w("DAILY"), "Every day");
        assert_eq!(w("WEEKDAYS"), "Mon to Fri");
        assert_eq!(w("WEEKENDS"), "Sat and Sun");
        assert_eq!(w("ON_12345"), "Mon to Fri");
        assert_eq!(w("ON_0123456"), "Every day");
        assert_eq!(w("ON_135"), "Mon, Wed and Fri");
        assert_eq!(w("ON_1"), "Mon");
        assert_eq!(w("ON_16"), "Mon and Sat");
        assert_eq!(w("ON_012"), "Mon, Tue and Sun");
        assert_eq!(w("ON_1234"), "Mon to Thu");
        assert_eq!(w("ON_123456"), "Mon to Sat");
        assert_eq!(w("ON_0"), "Sun");
        assert_eq!(w("ON_1356"), "Mon, Wed, Fri and Sat");
    }

    #[test]
    fn typed_days_become_sorted_days_without_repeats() {
        let p = |s: &str| Recurrence::parse_typed(s).unwrap();
        assert_eq!(p("mon,tue").for_speaker(), "ON_12");
        assert_eq!(p("Fri, MON,mon").for_speaker(), "ON_15");
        assert_eq!(p("sun,sat").for_speaker(), "WEEKENDS");
        assert_eq!(p("mon,tue,wed,thu,fri").for_speaker(), "WEEKDAYS");
        assert_eq!(p("sun,mon,tue,wed,thu,fri,sat").for_speaker(), "DAILY");
        assert_eq!(p("thursday").for_speaker(), "ON_4");
        assert_eq!(p("sunday,tues").for_speaker(), "ON_02");
        for (word, speaker) in [("once", "ONCE"), ("DAILY", "DAILY"), ("weekdays", "WEEKDAYS"), (" weekends ", "WEEKENDS"), ("everyday", "DAILY")] {
            assert_eq!(p(word).for_speaker(), speaker);
        }
    }

    #[test]
    fn the_menu_choices_are_words_a_person_knows() {
        let words: Vec<String> = Recurrence::presets().iter().map(Recurrence::words).collect();
        assert_eq!(words, ["Once", "Every day", "Mon to Fri", "Sat and Sun"]);
        for p in Recurrence::presets() {
            assert_eq!(Recurrence::from_speaker(&p.for_speaker()), p, "what we send, the speaker's words read back");
        }
    }

    #[test]
    fn bad_days_say_what_to_type() {
        for bad in ["", " ", "soon", "mon,", ",mon", "mon,,tue", "mon;tue", "funday", "mon-fri", "1,2"] {
            let e = Recurrence::parse_typed(bad).unwrap_err();
            assert!(e.starts_with("Couldn't read") && e.contains("weekdays") && e.contains("mon,wed,fri"), "{bad:?}: {e}");
        }
    }

    #[test]
    fn lengths_and_snoozes_are_read_with_their_limits() {
        assert_eq!(parse_length("45m"), Ok(45));
        assert_eq!(parse_length(" 1H30m "), Ok(90));
        assert_eq!(parse_length("90"), Ok(90));
        assert_eq!(parse_length("23h59m"), Ok(1439));
        for bad in ["", "0", "0m", "24h", "1440", "soon", "-5", "1h-5"] {
            assert!(parse_length(bad).is_err(), "{bad}");
        }
        assert_eq!(parse_snooze("10m"), Ok(10));
        assert_eq!(parse_snooze("1"), Ok(1));
        assert_eq!(parse_snooze("1h"), Ok(60));
        for bad in ["", "0", "61", "1h1m", "2h", "later"] {
            assert!(parse_snooze(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn volumes_are_one_to_a_hundred() {
        assert_eq!(parse_volume("20"), Ok(20));
        assert_eq!(parse_volume(" 1 "), Ok(1));
        assert_eq!(parse_volume("100"), Ok(100));
        assert!(parse_volume("0").unwrap_err().contains("would not make a sound"));
        for bad in ["101", "-5", "99999999999999999999", "loud", "", "2.5", "20%"] {
            let e = parse_volume(bad).unwrap_err();
            assert!(e.contains("1 to 100") && (e.starts_with("The alarm volume") || e.starts_with("Couldn't read")), "{bad:?}: {e}");
        }
    }

    fn stored() -> Alarm {
        Alarm {
            id: "14".into(),
            start: "07:00:00".into(),
            duration: "02:00:00".into(),
            recurrence: "ON_12345".into(),
            enabled: true,
            room_uuid: "RINCON_A".into(),
            program_uri: "x-rincon-cpcontainer:1006206cplaylist%3a1".into(),
            program_meta: "<DIDL-Lite><item><dc:title>Morning &amp; Coffee</dc:title></item></DIDL-Lite>".into(),
            play_mode: "SHUFFLE_NOREPEAT".into(),
            volume: "25".into(),
            include_linked: "1".into(),
        }
    }

    #[test]
    fn a_new_alarm_plays_the_chime_at_the_asked_volume() {
        let a = Alarm::new(TimeOfDay { hour: 7, minute: 30 }, &Recurrence::Weekdays, "RINCON_A", 20);
        assert_eq!((a.id.as_str(), a.start.as_str(), a.recurrence.as_str(), a.volume.as_str()), ("", "07:30:00", "WEEKDAYS", "20"));
        assert!(a.enabled);
        assert_eq!(a.plays(), "the Sonos chime");
        assert_eq!(a.program_uri, "x-rincon-buzzer:0");
        assert_eq!(a.room_uuid, "RINCON_A");
    }

    #[test]
    fn turning_one_on_or_off_changes_nothing_else() {
        let a = stored();
        let off = a.with_enabled(false);
        assert!(!off.enabled);
        assert_eq!(Alarm { enabled: true, ..off.clone() }, a);
        assert_eq!(off.with_enabled(true), a);
    }

    #[test]
    fn what_it_plays_is_said_in_words() {
        assert_eq!(stored().plays(), "Morning & Coffee");
        let mut a = stored();
        a.program_meta = String::new();
        assert_eq!(a.plays(), "something other than the chime");
        a.program_uri = "X-Rincon-Buzzer:0".into();
        assert_eq!(a.plays(), "the Sonos chime", "case does not matter");
        a.program_uri = String::new();
        assert_eq!(a.plays(), "nothing we can name");
        a.program_uri = "x-rincon-playlist:RINCON_A#A:ALBUM/x".into();
        a.program_meta = "<dc:title>unterminated".into();
        assert_eq!(a.plays(), "something other than the chime");
        a.program_meta = "<dc:title>Wake\u{202e}up</dc:title>".into();
        assert_eq!(a.plays(), "Wakeup", "spoofing characters are dropped");
    }

    #[test]
    fn time_and_volume_read_even_when_odd() {
        let mut a = stored();
        assert_eq!(a.time_words(), "07:00");
        assert_eq!(a.volume_percent(), Some(25));
        a.start = "later".into();
        a.volume = "loud".into();
        assert_eq!(a.time(), None);
        assert_eq!(a.time_words(), "later");
        assert_eq!(a.volume_percent(), None);
        a.volume = "101".into();
        assert_eq!(a.volume_percent(), None);
    }

    fn rooms(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn the_rule_for_an_alarm_starts_three_minutes_before_and_ends_when_it_does() {
        let a = Alarm::new(TimeOfDay { hour: 7, minute: 0 }, &Recurrence::Weekdays, "RINCON_A", 20);
        let rule = a.group_rule(&rooms(&["Kitchen", "Office"])).unwrap();
        assert_eq!(rule.to_line(), "any 06:57-08:00 +lead Kitchen, Office +days weekdays");
        assert_eq!(Rule::parse_line(&rule.to_line()).unwrap(), rule, "the rules file reads back what was written");
        // a speaker's own length is used when it reads
        let long = Alarm { duration: "02:30:00".into(), ..a.clone() };
        assert_eq!(long.group_rule(&rooms(&["Kitchen"])).unwrap().window, Window::parse("06:57-09:30").ok());
        let odd = Alarm { duration: "later".into(), ..a.clone() };
        assert_eq!(odd.group_rule(&rooms(&["Kitchen"])).unwrap().window, Window::parse("06:57-08:00").ok());
    }

    #[test]
    fn the_rule_for_an_alarm_around_midnight_wraps_the_clock() {
        let early = Alarm::new(TimeOfDay { hour: 0, minute: 1 }, &Recurrence::Daily, "RINCON_A", 20);
        assert_eq!(early.group_rule(&rooms(&["Kitchen"])).unwrap().window, Window::parse("23:58-01:01").ok());
        let late = Alarm::new(TimeOfDay { hour: 23, minute: 30 }, &Recurrence::parse_typed("sat").unwrap(), "RINCON_A", 20);
        let rule = late.group_rule(&rooms(&["Kitchen"])).unwrap();
        assert_eq!(rule.window, Window::parse("23:27-00:30").ok());
        assert_eq!(rule.days, Some(1 << 6));
    }

    fn numbered(id: &str, time: TimeOfDay, days: &Recurrence) -> Alarm {
        Alarm { id: id.into(), ..Alarm::new(time, days, "RINCON_A", 20) }
    }

    #[test]
    fn an_alarm_just_after_midnight_starts_its_rule_on_the_day_before() {
        // Monday to Friday at 00:01: the rooms join on Sunday to Thursday evenings, at 23:58
        let a = numbered("4", TimeOfDay { hour: 0, minute: 1 }, &Recurrence::Weekdays);
        let rule = a.group_rule(&rooms(&["Kitchen"])).unwrap();
        assert_eq!(rule.days, Some(0b0001_1111), "Sunday to Thursday");
        assert!(a.owns(&rule));
        // Sunday only at 00:02 starts on Saturday
        let sun = Alarm::new(TimeOfDay { hour: 0, minute: 2 }, &Recurrence::parse_typed("sun").unwrap(), "RINCON_A", 20);
        assert_eq!(sun.group_rule(&rooms(&["Kitchen"])).unwrap().days, Some(1 << 6));
        // three minutes past midnight starts at 00:00 the same day: nothing moves
        let on_time = Alarm::new(TimeOfDay { hour: 0, minute: 3 }, &Recurrence::Weekdays, "RINCON_A", 20);
        assert_eq!(on_time.group_rule(&rooms(&["Kitchen"])).unwrap().days, Some(0b0011_1110));
    }

    #[test]
    fn a_rule_is_switched_off_and_on_without_losing_its_rooms() {
        let a = numbered("12", TimeOfDay { hour: 7, minute: 0 }, &Recurrence::Weekdays);
        let rule = a.group_rule(&rooms(&["Kitchen", "Office"])).unwrap();
        let off = Alarm::switched(&rule, false);
        assert_eq!(off.to_line(), "any 06:57-08:00 +lead Kitchen, Office +days weekdays +alarm 12 +off");
        assert_eq!(Rule::parse_line(&off.to_line()).unwrap(), off);
        assert_eq!(Alarm::switched(&off, true), rule);
        assert_eq!(a.rooms_with(&[off]), ["Kitchen", "Office"]);
    }

    #[test]
    fn an_alarm_that_rings_once_or_has_no_rooms_has_no_rule() {
        let once = Alarm::new(TimeOfDay { hour: 7, minute: 0 }, &Recurrence::Once, "RINCON_A", 20);
        assert!(once.group_rule(&rooms(&["Kitchen"])).is_none(), "a repeating rule would group on days nothing rings");
        let own = Alarm { recurrence: "ON_".into(), ..once.clone() };
        assert!(own.group_rule(&rooms(&["Kitchen"])).is_none());
        let daily = Alarm::new(TimeOfDay { hour: 7, minute: 0 }, &Recurrence::Daily, "RINCON_A", 20);
        assert!(daily.group_rule(&[]).is_none());
    }

    #[test]
    fn an_alarm_owns_the_rule_with_its_marker_and_no_other() {
        let a = numbered("12", TimeOfDay { hour: 7, minute: 0 }, &Recurrence::Weekdays);
        let mine = a.group_rule(&rooms(&["Kitchen"])).unwrap();
        assert_eq!(mine.to_line(), "any 06:57-08:00 +lead Kitchen +days weekdays +alarm 12");
        assert!(a.owns(&mine));
        assert!(a.owns(&Alarm::switched(&mine, false)), "switched off is still its rule");
        // the marker is all that counts: the rooms or the time may have been edited
        assert!(a.owns(&Rule::parse_line("any 05:00-06:00 +lead Office +alarm 12").unwrap()));
        for other in [
            // written by hand: the same window and days, other rooms, no marker
            "any 06:57-08:00 +lead Garage +days weekdays",
            "any 06:57-08:00 +lead Kitchen +days weekdays",
            // the marker of another alarm (12 is not 1, and not 120)
            "any 06:57-08:00 +lead Kitchen +days weekdays +alarm 1",
            "any 06:57-08:00 +lead Kitchen +days weekdays +alarm 120",
            // a rule that does not lead
            "any 06:57-08:00 +join Kitchen +days weekdays +alarm 12",
        ] {
            assert!(!a.owns(&Rule::parse_line(other).unwrap()), "{other}");
        }
        // an alarm without a number owns nothing, not even a rule without a marker
        let none = numbered("", TimeOfDay { hour: 7, minute: 0 }, &Recurrence::Weekdays);
        assert!(!none.owns(&mine) && !none.owns(&Rule::parse_line("any 06:57-08:00 +lead Kitchen").unwrap()));
        assert!(none.group_rule(&rooms(&["Kitchen"])).unwrap().alarm.is_none());
        assert_eq!(a.rooms_with(&[Rule::parse_line("any 22:00-23:00 Late").unwrap(), mine, Rule::parse_line("any 06:57-08:00 +lead Garage +days weekdays").unwrap(), Rule::parse_line("any 06:57-08:00 +lead kitchen, Office +alarm 12").unwrap()]), ["Kitchen", "Office"]);
    }

    #[test]
    fn the_marker_is_a_plain_number_or_name_and_not_twice() {
        for bad in ["any 07:00-08:00 +lead Kitchen +alarm", "any 07:00-08:00 +lead Kitchen +alarm a-b", "any 07:00-08:00 +lead Kitchen +alarm 1 +alarm 2", "any 07:00-08:00 +lead Kitchen +alarm 123456789012345678901"] {
            assert!(Rule::parse_line(bad).is_err(), "{bad}");
        }
        assert_eq!(Rule::parse_line("any 07:00-08:00 +lead Kitchen +alarm 7").unwrap().alarm.as_deref(), Some("7"));
    }

    #[test]
    fn the_switch_for_grouped_rooms_is_set_and_read_and_nothing_else_changes() {
        let a = Alarm::new(TimeOfDay { hour: 7, minute: 0 }, &Recurrence::Daily, "RINCON_A", 20);
        assert!(!a.linked());
        let on = a.with_linked(true);
        assert!(on.linked());
        assert_eq!(on.include_linked, "1");
        assert_eq!(on.with_linked(false), a);
    }
}
