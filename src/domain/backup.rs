//! A backup of the whole system as plain text (#122): what sonostune can read of every room, the saved profiles,
//! the alarms, the pinned rooms and the automatic rules. The file is made of sections, one "key = value" per line:
//!
//! ~~~text
//! sonostune-backup 1
//! created = 1765187000
//! [room]
//! id = RINCON_000E58FE3AEA01400
//! name = Living room
//! model = Sonos Arc Ultra
//! has = sub surrounds height tv
//! group = alone
//! set vol = 33
//! [profile]
//! name = evening
//! set bass = 2
//! [changed]
//! name = music
//! set bass = 2
//! [alarm]
//! room = RINCON_000E58FE3AEA01400
//! start = 07:00:00
//! ...
//! [pins]
//! pin = Living room
//! [rules]
//! switch = on
//! rule = tv 22:00-07:00 late
//! end
//! ~~~
//!
//! The first line says the version, the last line is "end" so a file that was cut short is noticed. A key this
//! version doesn't know is ignored, so a later version can add keys without breaking this one. The same goes for a section:
//! `[changed]` holds the person's own version of one of the four built-in profiles, and a version from before it skips it
//! (the original sound of that profile stays there). Nothing from the
//! speaker's account goes in: no alarm descriptors, no service ids, no tokens. Trueplay tuning is not in it either,
//! because it can't be written back.

use super::alarm::{Recurrence, TimeOfDay};
use super::auto::AutoFile;
use super::channels::{Job, Seat};
use super::now::clean_text;
use super::profile::{built_in_key, check_stored_name, Sound};
use super::setting::{Setting, Value};
use crate::i18n::msg;

/// The first word of the file.
pub const MAGIC: &str = "sonostune-backup";
/// The version of this format.
pub const VERSION: u32 = 1;
/// A real backup is a few tens of kilobytes. A file bigger than this is not one.
pub const MAX_BYTES: usize = 1024 * 1024;

const MAX_ROOMS: usize = 64;
const MAX_SEATS: usize = 16;
const MAX_ALARMS: usize = 500;
const MAX_PROFILES: usize = 200;
const MAX_PINS: usize = 100;
pub const MAX_RULES: usize = 500;
const MAX_TEXT: usize = 120;
/// A rule can name several rooms, so it gets more room than a name does.
pub const MAX_RULE_LINE: usize = 1000;

/// What hardware a room had, so a restore can tell a room that lost its sub from another speaker.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Has {
    pub sub: bool,
    pub surrounds: bool,
    pub height: bool,
    pub tv: bool,
    /// A Sonos Amp (it has a crossover).
    pub amp: bool,
}

impl Has {
    const WORDS: [&'static str; 5] = ["sub", "surrounds", "height", "tv", "amp"];

    fn flags(self) -> [bool; 5] {
        [self.sub, self.surrounds, self.height, self.tv, self.amp]
    }

    fn text(self) -> String {
        Has::WORDS.iter().zip(self.flags()).filter(|(_, on)| *on).map(|(w, _)| *w).collect::<Vec<_>>().join(" ")
    }

    fn parse(text: &str) -> Has {
        let has = |w: &str| text.split_whitespace().any(|t| t == w);
        Has { sub: has("sub"), surrounds: has("surrounds"), height: has("height"), tv: has("tv"), amp: has("amp") }
    }
}

/// How a room was grouped when the backup was made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Grouping {
    /// The layout could not be read: a restore leaves this room's group alone.
    Unknown,
    /// On its own, or leading a group (the rooms that follow it say so).
    Alone,
    /// Playing together with the group led by the room with this id.
    Follows(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomEntry {
    /// The unit id, which a factory reset keeps. Rooms are matched by it, never by name.
    pub id: String,
    pub name: String,
    /// The model name; empty when it could not be read.
    pub model: String,
    pub has: Has,
    pub settings: Sound,
    pub group: Grouping,
    /// Which speaker did which job in the room when the backup was made, by unit id. Empty when the speaker gave no map
    /// and in a file from before this was kept. Only read, never written back to a speaker.
    pub layout: Vec<Seat>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlarmEntry {
    /// The id of the room it rings in.
    pub room: String,
    pub start: String,
    pub duration: String,
    pub recurrence: String,
    pub enabled: bool,
    pub play_mode: String,
    pub volume: String,
    pub include_linked: String,
    /// Plays the Sonos chime. Any other music is not kept (its description can hold account data): the alarm is
    /// put back with the chime, and the person sets the music again in the Sonos app.
    pub chime: bool,
    /// What it played, in words, for the person reading the preview.
    pub plays: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RulesEntry {
    pub on: bool,
    pub lines: Vec<String>,
}

impl RulesEntry {
    pub fn of(file: &AutoFile) -> RulesEntry {
        let mut lines: Vec<String> = file.rules.iter().map(|r| r.to_line()).collect();
        lines.extend(file.unread.iter().cloned());
        RulesEntry { on: file.on, lines }
    }

    pub fn file(&self) -> AutoFile {
        let mut f = AutoFile::from_text(&self.lines.join("\n"));
        f.on = self.on;
        f
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Backup {
    /// Seconds since 1970 when it was made.
    pub created: u64,
    pub rooms: Vec<RoomEntry>,
    pub profiles: Vec<(String, Sound)>,
    /// The person's own version of a built-in profile, by its one name (small letters).
    pub built_ins: Vec<(String, Sound)>,
    pub alarms: Vec<AlarmEntry>,
    /// None when they could not be read: a restore leaves the pinned rooms alone then.
    pub pins: Option<Vec<String>>,
    pub rules: Option<RulesEntry>,
}

/// A line value with nothing in it that could break a line or a file: no control characters, bounded.
fn plain(s: &str) -> String {
    clean_text(s).chars().take(MAX_TEXT).collect()
}

/// The same for a rule, which is never cut (a cut rule is a different rule): the caller checks the length first.
fn plain_rule(s: &str) -> String {
    clean_text(s)
}

/// Can this alarm be written to a backup and read back? The speaker's own words only, and only the characters they
/// use, because they go back to the speaker as they are. One check for both ways, so a file that is written can be read.
pub fn alarm_ok(a: &AlarmEntry) -> bool {
    let word = |s: &str| !s.is_empty() && s.len() <= 24 && s.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b':' | b',' | b'-'));
    !plain(&a.room).is_empty()
        && plain(&a.room) == a.room
        && TimeOfDay::parse(&a.start).is_some()
        && TimeOfDay::parse(&a.duration).is_some()
        && word(&a.recurrence)
        && !matches!(Recurrence::from_speaker(&a.recurrence), Recurrence::Other(_))
        && word(&a.play_mode)
        && a.volume.parse::<u8>().is_ok_and(|v| v <= 100)
        && matches!(a.include_linked.as_str(), "0" | "1")
}

/// Can this rule line be kept whole?
pub fn rule_fits(line: &str) -> bool {
    plain_rule(line).chars().count() <= MAX_RULE_LINE
}

/// The text of the file.
pub fn encode(b: &Backup) -> String {
    let mut t = format!("{MAGIC} {VERSION}\ncreated = {}\n", b.created);
    // a room's settings may keep a speech level (`off:4`); a profile says plain `off`
    let sets = |t: &mut String, sound: &Sound, own: bool| {
        for (s, v) in sound.iter().filter(|(s, _)| *s != Setting::TvVolume) {
            t.push_str(&format!("set {} = {}\n", s.key(), if own { v.kept_text() } else { v.text() }));
        }
    };
    for r in &b.rooms {
        t.push_str(&format!("\n[room]\nid = {}\nname = {}\nmodel = {}\nhas = {}\n", plain(&r.id), plain(&r.name), plain(&r.model), r.has.text()));
        t.push_str(&match &r.group {
            Grouping::Unknown => "group = unknown\n".to_string(),
            Grouping::Alone => "group = alone\n".to_string(),
            Grouping::Follows(lead) => format!("group = {}\n", plain(lead)),
        });
        // one line for each speaker of the room: a line an older version does not know is skipped by it
        for seat in &r.layout {
            t.push_str(&format!("seat = {} {}\n", plain(&seat.unit), seat.job.key()));
        }
        sets(&mut t, &r.settings, true);
    }
    for (name, sound) in &b.profiles {
        t.push_str(&format!("\n[profile]\nname = {}\n", plain(name)));
        sets(&mut t, sound, false);
    }
    for (name, sound) in &b.built_ins {
        t.push_str(&format!("\n[changed]\nname = {}\n", plain(name)));
        sets(&mut t, sound, false);
    }
    for a in &b.alarms {
        t.push_str(&format!(
            "\n[alarm]\nroom = {}\nstart = {}\nduration = {}\nrecurrence = {}\nenabled = {}\nplay mode = {}\nvolume = {}\ninclude linked = {}\nchime = {}\nplays = {}\n",
            plain(&a.room), plain(&a.start), plain(&a.duration), plain(&a.recurrence), if a.enabled { "on" } else { "off" },
            plain(&a.play_mode), plain(&a.volume), plain(&a.include_linked), if a.chime { "yes" } else { "no" }, plain(&a.plays)
        ));
    }
    if let Some(pins) = &b.pins {
        t.push_str("\n[pins]\n");
        for p in pins {
            t.push_str(&format!("pin = {}\n", plain(p)));
        }
    }
    if let Some(r) = &b.rules {
        t.push_str(&format!("\n[rules]\nswitch = {}\n", if r.on { "on" } else { "off" }));
        for l in &r.lines {
            t.push_str(&format!("rule = {}\n", plain_rule(l)));
        }
    }
    t.push_str("\nend\n");
    t
}

enum Section {
    Header,
    Room(RoomEntry),
    Profile(Option<String>, Sound),
    /// The own version of a built-in profile.
    Changed(Option<String>, Sound),
    Alarm(AlarmEntry),
    Pins,
    Rules,
    /// A section this version doesn't know: skipped.
    Other,
}

/// The command that makes a backup.
pub const COMMAND: &str = "sonostune backup";

/// Does this text start the way a backup does? Only the first line is looked at: a picture, a note or an empty file does not.
/// A yes does not make it a good backup (`decode` says that); a no means it is another kind of file altogether.
pub fn is_ours(text: &str) -> bool {
    let first = text.trim_start_matches('\u{feff}').lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#'));
    first.is_some_and(|l| l.starts_with(MAGIC))
}

fn not_ours() -> String {
    msg!("backup-not-ours", command = COMMAND)
}

/// Read the text of a backup. A file that isn't one, one from a newer version, one that was cut short and one with
/// a line that makes no sense each give a message that says what to do. Nothing is written anywhere.
pub fn decode(text: &str) -> Result<Backup, String> {
    if text.len() > MAX_BYTES {
        return Err(msg!("backup-too-big"));
    }
    let mut lines = text.trim_start_matches('\u{feff}').lines().enumerate().map(|(i, l)| (i + 1, l.trim())).filter(|(_, l)| !l.is_empty() && !l.starts_with('#'));
    let (_, first) = lines.next().ok_or_else(not_ours)?;
    let version = match first.strip_prefix(MAGIC).map(str::trim) {
        Some(v) if !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()) => v.parse::<u32>().unwrap_or(u32::MAX),
        _ => return Err(not_ours()),
    };
    if version > VERSION {
        return Err(msg!("backup-newer"));
    }
    if version == 0 {
        return Err(not_ours());
    }
    let mut b = Backup::default();
    let mut section = Section::Header;
    let mut ended = false;
    for (n, line) in lines {
        let bad = || msg!("backup-damaged-line", line = (n as i64));
        if ended {
            return Err(bad());
        }
        if line == "end" {
            close(&mut b, std::mem::replace(&mut section, Section::Other)).map_err(|_| bad())?;
            ended = true;
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            close(&mut b, std::mem::replace(&mut section, Section::Other)).map_err(|_| bad())?;
            section = match name.trim() {
                "room" => Section::Room(RoomEntry { id: String::new(), name: String::new(), model: String::new(), has: Has::default(), settings: Vec::new(), group: Grouping::Alone, layout: Vec::new() }),
                "profile" => Section::Profile(None, Vec::new()),
                "changed" => Section::Changed(None, Vec::new()),
                "alarm" => Section::Alarm(AlarmEntry { room: String::new(), start: String::new(), duration: String::new(), recurrence: String::new(), enabled: true, play_mode: "NORMAL".into(), volume: "20".into(), include_linked: "0".into(), chime: false, plays: String::new() }),
                "pins" => {
                    b.pins = Some(Vec::new());
                    Section::Pins
                }
                "rules" => {
                    b.rules = Some(RulesEntry::default());
                    Section::Rules
                }
                _ => Section::Other,
            };
            continue;
        }
        let (key, value) = line.split_once('=').map(|(k, v)| (k.trim(), v.trim())).ok_or_else(bad)?;
        if value.chars().count() > if key == "rule" { MAX_RULE_LINE } else { MAX_TEXT } {
            return Err(bad());
        }
        match &mut section {
            Section::Header => {
                if key == "created" {
                    b.created = value.parse().map_err(|_| bad())?;
                }
            }
            Section::Room(r) => match key {
                "id" => r.id = value.into(),
                "name" => r.name = value.into(),
                "model" => r.model = value.into(),
                "has" => r.has = Has::parse(value),
                "seat" => {
                    // "RINCON_A front": a unit and its job. A job from a newer version reads as one we do not know.
                    let (unit, job) = value.split_once(' ').map(|(u, j)| (u.trim(), j.trim())).unwrap_or((value, ""));
                    if unit.is_empty() || r.layout.len() >= MAX_SEATS || r.layout.iter().any(|s| s.unit == unit) {
                        return Err(bad());
                    }
                    r.layout.push(Seat { unit: unit.into(), job: Job::from_key(job) });
                }
                "group" => {
                    r.group = match value {
                        "unknown" => Grouping::Unknown,
                        "alone" => Grouping::Alone,
                        lead if !lead.is_empty() => Grouping::Follows(lead.into()),
                        _ => return Err(bad()),
                    }
                }
                _ => setting_line(key, value, &mut r.settings, true).map_err(|_| bad())?,
            },
            Section::Profile(name, sound) => match key {
                "name" => *name = Some(value.into()),
                _ => setting_line(key, value, sound, false).map_err(|_| bad())?,
            },
            Section::Changed(name, sound) => match key {
                "name" => *name = Some(value.into()),
                _ => setting_line(key, value, sound, false).map_err(|_| bad())?,
            },
            Section::Alarm(a) => match key {
                "room" => a.room = value.into(),
                "start" => a.start = value.into(),
                "duration" => a.duration = value.into(),
                "recurrence" => a.recurrence = value.into(),
                "enabled" => a.enabled = value == "on",
                "play mode" => a.play_mode = value.into(),
                "volume" => a.volume = value.into(),
                "include linked" => a.include_linked = value.into(),
                "chime" => a.chime = value == "yes",
                "plays" => a.plays = value.into(),
                _ => {}
            },
            Section::Pins => {
                if key == "pin" {
                    let pins = b.pins.get_or_insert_with(Vec::new);
                    if pins.len() >= MAX_PINS || value.is_empty() {
                        return Err(bad());
                    }
                    pins.push(value.into());
                }
            }
            Section::Rules => {
                let rules = b.rules.get_or_insert_with(RulesEntry::default);
                match key {
                    "switch" => rules.on = value == "on",
                    "rule" => {
                        if rules.lines.len() >= MAX_RULES {
                            return Err(bad());
                        }
                        rules.lines.push(value.into());
                    }
                    _ => {}
                }
            }
            Section::Other => {}
        }
    }
    if !ended {
        return Err(msg!("backup-cut-short"));
    }
    Ok(b)
}

/// A "set key = value" line. A setting this version doesn't know is skipped; a value that makes no sense is an error.
/// The settings of a room are our own memory of it and may keep a speech level (`off:4`); a profile may not.
fn setting_line(key: &str, value: &str, into: &mut Sound, own: bool) -> Result<(), ()> {
    let Some(k) = key.strip_prefix("set ") else { return Ok(()) };
    let Some(s) = Setting::from_key(k).filter(|s| *s != Setting::TvVolume) else { return Ok(()) };
    let v: Value = if own { s.parse_kept(value) } else { s.parse(value) }.map_err(|_| ())?;
    if !into.iter().any(|(have, _)| *have == s) {
        into.push((s, v));
    }
    Ok(())
}

/// Finish a section: check it holds what it must, and keep it.
fn close(b: &mut Backup, section: Section) -> Result<(), ()> {
    match section {
        Section::Room(r) => {
            if r.id.is_empty() || r.name.is_empty() || b.rooms.len() >= MAX_ROOMS || b.rooms.iter().any(|o| o.id == r.id) {
                return Err(());
            }
            b.rooms.push(r);
        }
        Section::Profile(name, sound) => {
            let name = name.ok_or(())?;
            // a name Windows keeps for devices is read: a backup from before it was refused may hold one, and a Mac or Linux
            // can restore it. The restore skips it on Windows.
            if check_stored_name(&name).is_err() || b.profiles.len() >= MAX_PROFILES || b.profiles.iter().any(|(n, _)| *n == name) {
                return Err(());
            }
            b.profiles.push((name, sound));
        }
        Section::Changed(name, sound) => {
            // only one of the four, once, with something in it: an own version with nothing in it would be silence
            let key = name.as_deref().and_then(built_in_key).ok_or(())?;
            if sound.is_empty() || b.built_ins.iter().any(|(n, _)| n == key) {
                return Err(());
            }
            b.built_ins.push((key.to_string(), sound));
        }
        Section::Alarm(a) => {
            if !alarm_ok(&a) || b.alarms.len() >= MAX_ALARMS {
                return Err(());
            }
            b.alarms.push(a);
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::setting::Speech;

    #[test]
    fn your_own_version_of_a_built_in_profile_survives_the_text_and_a_bad_one_is_refused() {
        let mut b = small();
        b.built_ins = vec![("music".into(), vec![(Setting::Bass, Value::Level(3)), (Setting::Speech, Value::Speech(Speech::Off))])];
        let text = encode(&b);
        assert!(text.contains("[changed]\nname = music\n"), "{text}");
        assert_eq!(decode(&text).unwrap(), b);
        // the name may come in any capitals, and is kept in one
        let loud = text.replace("name = music", "name = MUSIC");
        assert_eq!(decode(&loud).unwrap().built_ins[0].0, "music");
        // one of the four only, once, with something in it
        for bad in [text.replace("name = music", "name = evening"), text.replace("name = music", "name = "), text.replace("set bass = 3\nset speech = off\n", ""), text.replace("\nend\n", "\n[changed]\nname = Music\nset bass = 1\nend\n")] {
            assert!(decode(&bad).is_err(), "{bad}");
        }
        // a backup without any is the same as before
        assert!(decode(&encode(&small())).unwrap().built_ins.is_empty());
        assert!(!encode(&small()).contains("[changed]"));
    }

    #[test]
    fn a_version_from_before_skips_the_section_it_does_not_know() {
        // what an older sonostune does with the section: an unknown section is skipped, the rest is read
        let mut b = small();
        b.built_ins = vec![("late".into(), vec![(Setting::Sub, Value::Level(1))])];
        let text = encode(&b);
        let old = text.split("\n[changed]").next().unwrap().to_string() + "\nend\n";
        let seen = decode(&old).unwrap();
        assert_eq!(seen.profiles, b.profiles);
        assert!(seen.built_ins.is_empty());
    }

    #[test]
    fn only_text_that_starts_like_a_backup_is_ours() {
        assert!(is_ours("sonostune-backup 1\nend\n"));
        assert!(is_ours("\u{feff}# a note\n\nsonostune-backup 1\n"));
        for other in ["", "   \n\n", "# only a note\n", "hello", "[room]\nid = x\n", " x sonostune-backup 1", "\u{89}PNG\r\n"] {
            assert!(!is_ours(other), "{other:?}");
        }
    }

    fn small() -> Backup {
        Backup {
            created: 1_765_187_000,
            rooms: vec![
                RoomEntry {
                    id: "RINCON_L".into(),
                    name: "Living room".into(),
                    model: "Sonos Arc".into(),
                    has: Has { sub: true, surrounds: false, height: true, tv: true, amp: false },
                    settings: vec![(Setting::Volume, Value::Level(33)), (Setting::Sub, Value::Level(2)), (Setting::Speech, Value::Speech(Speech::High)), (Setting::Night, Value::On(true))],
                    group: Grouping::Alone,
                    layout: Vec::new(),
                },
                RoomEntry { id: "RINCON_K".into(), name: "Kitchen".into(), model: String::new(), has: Has::default(), settings: vec![(Setting::Bass, Value::Level(-1))], group: Grouping::Follows("RINCON_L".into()), layout: Vec::new() },
            ],
            profiles: vec![("evening".into(), vec![(Setting::Bass, Value::Level(2))])],
            built_ins: Vec::new(),
            alarms: vec![AlarmEntry { room: "RINCON_L".into(), start: "07:30:00".into(), duration: "01:00:00".into(), recurrence: "WEEKDAYS".into(), enabled: true, play_mode: "NORMAL".into(), volume: "25".into(), include_linked: "0".into(), chime: true, plays: String::new() }],
            pins: Some(vec!["Kitchen".into()]),
            rules: Some(RulesEntry { on: true, lines: vec!["tv 22:00-07:00 late".into()] }),
        }
    }

    fn with_layout() -> Backup {
        let mut b = small();
        let seat = |unit: &str, job| Seat { unit: unit.into(), job };
        b.rooms[0].layout = vec![seat("RINCON_000E58FE3AEA01400", Job::Front(super::super::channels::Side::Both)), seat("RINCON_000E58FE3AEB01400", Job::Sub), seat("RINCON_000E58FE3AEC01400", Job::LeftRear), seat("RINCON_000E58FE3AED01400", Job::RightRear)];
        b
    }

    #[test]
    fn the_layout_of_a_room_is_kept_one_line_for_each_speaker_and_read_back() {
        let b = with_layout();
        let text = encode(&b);
        assert!(text.contains("seat = RINCON_000E58FE3AEA01400 front\nseat = RINCON_000E58FE3AEB01400 sub\nseat = RINCON_000E58FE3AEC01400 left-rear\nseat = RINCON_000E58FE3AED01400 right-rear\n"), "{text}");
        assert_eq!(decode(&text).unwrap(), b);
        // the version is the same, and an older version reads the file: it skips a key it does not know, as long as the line is
        // a "key = value" no longer than a text value may be and the key does not start a setting ("set ")
        assert!(text.starts_with("sonostune-backup 1\n"));
        for line in text.lines().filter(|l| l.starts_with("seat")) {
            let (key, value) = line.split_once('=').unwrap();
            assert!(value.trim().chars().count() <= MAX_TEXT && !key.trim().starts_with("set "), "{line}");
        }
    }

    #[test]
    fn a_backup_from_before_the_layout_was_kept_is_read_with_no_layout() {
        let b = decode(SNAPSHOT).unwrap();
        assert!(b.rooms.iter().all(|r| r.layout.is_empty()));
        assert!(!encode(&b).contains("seat"), "a room with no layout writes no line");
    }

    #[test]
    fn a_job_from_a_newer_version_reads_as_one_we_do_not_know_and_a_bad_seat_line_is_refused() {
        let with = |lines: &str| SNAPSHOT.replacen("group = alone\n", &format!("group = alone\n{lines}"), 1);
        let b = decode(&with("seat = RINCON_A height\n")).unwrap();
        assert_eq!(b.rooms[0].layout, [Seat { unit: "RINCON_A".into(), job: Job::Unknown }]);
        assert!(decode(&with("seat = RINCON_A sub\nseat = RINCON_A front\n")).is_err(), "a unit twice");
        assert!(decode(&with("seat = \n")).is_err());
        let many: String = (0..17).map(|i| format!("seat = U{i} sub\n")).collect();
        assert!(decode(&with(&many)).is_err(), "more speakers than a room has");
    }

    #[test]
    fn a_profile_named_like_a_windows_device_is_read_from_a_backup() {
        for name in ["aux", "NUL", "com1"] {
            let b = decode(&SNAPSHOT.replace("name = evening", &format!("name = {name}"))).unwrap();
            assert_eq!(b.profiles[0].0, name);
            assert!(decode(&encode(&b)).is_ok(), "{name} reads back");
        }
        assert!(decode(&SNAPSHOT.replace("name = evening", "name = ../aux")).is_err(), "a name that leaves the folder is still damage");
        assert!(decode(&SNAPSHOT.replace("name = evening", "name = film")).is_err(), "so is a built-in name");
    }

    #[test]
    fn a_kept_speech_level_is_read_in_a_room_but_not_in_a_profile() {
        let room = SNAPSHOT.replace("set speech = high", "set speech = off:4");
        let b = decode(&room).unwrap();
        let speech = b.rooms[0].settings.iter().find(|(s, _)| *s == Setting::Speech).unwrap().1;
        assert_eq!(speech.kept_text(), "off:4");
        assert!(encode(&b).contains("set speech = off:4\n"), "the file keeps it for the next restore");
        assert_eq!(speech.text(), "off");
        let profile = SNAPSHOT.replace("[profile]\nname = evening\nset bass = 2", "[profile]\nname = evening\nset speech = off:4");
        assert!(decode(&profile).is_err(), "a profile says plain off");
    }

    /// The file as people see it, so a change to the format shows up here and in the version.
    const SNAPSHOT: &str = "sonostune-backup 1
created = 1765187000

[room]
id = RINCON_L
name = Living room
model = Sonos Arc
has = sub height tv
group = alone
set vol = 33
set sub = 2
set speech = high
set night = on

[room]
id = RINCON_K
name = Kitchen
model = 
has = 
group = RINCON_L
set bass = -1

[profile]
name = evening
set bass = 2

[alarm]
room = RINCON_L
start = 07:30:00
duration = 01:00:00
recurrence = WEEKDAYS
enabled = on
play mode = NORMAL
volume = 25
include linked = 0
chime = yes
plays = 

[pins]
pin = Kitchen

[rules]
switch = on
rule = tv 22:00-07:00 late

end
";

    #[test]
    fn the_file_looks_like_this() {
        assert_eq!(encode(&small()), SNAPSHOT);
    }

    #[test]
    fn the_file_reads_back_as_it_was_written() {
        assert_eq!(decode(SNAPSHOT).unwrap(), small());
        // a file that went through Windows: a mark at the start and CRLF line ends
        assert_eq!(decode(&format!("\u{feff}{}", SNAPSHOT.replace('\n', "\r\n"))).unwrap(), small());
    }

    #[test]
    fn a_file_that_is_not_a_backup_says_what_to_do() {
        for text in ["", "hello", "sonostune1:abc", "sonostune-backup", "sonostune-backup x", "sonostune-backup 0\nend\n", "{\"rooms\": []}"] {
            let e = decode(text).unwrap_err();
            assert!(e.contains("isn't a sonostune backup") && e.contains("sonostune backup"), "{text:?}: {e}");
        }
    }

    #[test]
    fn a_newer_file_asks_for_an_update() {
        let e = decode("sonostune-backup 2\nfuture = yes\nend\n").unwrap_err();
        assert!(e.contains("newer sonostune") && e.contains("Update"), "{e}");
        assert!(decode("sonostune-backup 99999999999999\nend\n").unwrap_err().contains("newer"));
    }

    #[test]
    fn a_file_cut_short_is_noticed() {
        let cut = SNAPSHOT.replace("\nend\n", "\n");
        let e = decode(&cut).unwrap_err();
        assert!(e.contains("cut short") && e.contains("another copy"), "{e}");
        // cut in the middle of a line too
        assert!(decode(&SNAPSHOT[..SNAPSHOT.len() / 2]).is_err());
        for n in (0..SNAPSHOT.len()).step_by(7) {
            if SNAPSHOT.is_char_boundary(n) && n < SNAPSHOT.len() - 5 {
                assert!(decode(&SNAPSHOT[..n]).is_err(), "cut at {n} was read as a whole backup");
            }
        }
    }

    #[test]
    fn a_damaged_line_is_named_by_its_number() {
        for (from, to) in [
            ("set vol = 33", "set vol = loud"),
            ("start = 07:30:00", "start = soon"),
            ("volume = 25", "volume = 250"),
            ("recurrence = WEEKDAYS", "recurrence = SOMETIMES"),
            ("name = evening", "name = ../evil"),
            ("name = evening", "name = film"),
            ("include linked = 0", "include linked = 5"),
            ("created = 1765187000", "created = yesterday"),
            ("group = alone", "group = "),
            ("pin = Kitchen", "pin = "),
            ("set sub = 2", "this line has no equals sign"),
        ] {
            let text = SNAPSHOT.replacen(from, to, 1);
            let e = decode(&text).unwrap_err();
            assert!(e.contains("damaged near line") && e.contains("another copy"), "{to}: {e}");
        }
        // the number is right
        let e = decode(&SNAPSHOT.replacen("set vol = 33", "set vol = loud", 1)).unwrap_err();
        assert!(e.contains("line 10"), "{e}");
    }

    #[test]
    fn a_room_twice_a_room_with_no_id_or_anything_after_the_end_is_damaged() {
        assert!(decode(&SNAPSHOT.replacen("id = RINCON_K", "id = RINCON_L", 1)).is_err());
        assert!(decode(&SNAPSHOT.replacen("id = RINCON_K\n", "", 1)).is_err());
        assert!(decode(&format!("{SNAPSHOT}[room]\nid = X\n")).is_err());
        assert!(decode(&SNAPSHOT.replacen("name = evening", "name = evening\nname = evening", 1)).is_ok(), "a repeated key is the last one");
    }

    #[test]
    fn a_file_that_is_too_big_is_refused_before_it_is_read() {
        let big = format!("{SNAPSHOT}{}", "# padding\n".repeat(MAX_BYTES / 10));
        assert!(decode(&big).unwrap_err().contains("too big"));
        let many = "sonostune-backup 1\n[room]\nid = A\nname = A\nend\n";
        assert!(decode(many).is_ok());
        let mut rooms = String::from("sonostune-backup 1\n");
        for i in 0..=MAX_ROOMS {
            rooms.push_str(&format!("[room]\nid = R{i}\nname = N{i}\n"));
        }
        rooms.push_str("end\n");
        assert!(decode(&rooms).is_err(), "more rooms than a house has");
    }

    #[test]
    fn what_a_later_version_may_add_is_ignored() {
        let text = SNAPSHOT.replacen("[pins]", "[scenes]\nname = movie\n\n[pins]", 1).replacen("group = alone", "group = alone\nfavourite colour = red\nset sparkle = 9", 1);
        assert_eq!(decode(&text).unwrap(), small());
    }

    #[test]
    fn the_volume_in_a_hand_edited_file_stays_in_range() {
        let text = SNAPSHOT.replacen("set vol = 33", "set vol = 400", 1);
        assert_eq!(decode(&text).unwrap().rooms[0].settings[0], (Setting::Volume, Value::Level(100)));
    }

    #[test]
    fn names_with_line_breaks_or_marks_cannot_break_the_file() {
        let mut b = small();
        b.rooms[0].name = "Living\nroom\u{202e}[room]".into();
        b.pins = Some(vec!["a\r\nend".into()]);
        let again = decode(&encode(&b)).unwrap();
        assert_eq!(again.rooms[0].name, "Livingroom[room]");
        assert_eq!(again.pins.unwrap(), ["aend"]);
        assert_eq!(again.rooms.len(), 2);
    }

    #[test]
    fn no_pins_and_pins_that_could_not_be_read_are_not_the_same() {
        let mut b = small();
        b.pins = Some(Vec::new());
        assert_eq!(decode(&encode(&b)).unwrap().pins, Some(Vec::new()));
        b.pins = None;
        assert!(!encode(&b).contains("[pins]"));
        assert_eq!(decode(&encode(&b)).unwrap().pins, None);
    }

    #[test]
    fn a_long_rule_is_kept_whole_and_one_too_long_is_a_problem_not_a_cut() {
        let long = format!("any 06:55-07:30 +lead {}", (0..12).map(|i| format!("Room number {i}")).collect::<Vec<_>>().join(", "));
        assert!(long.chars().count() > MAX_TEXT && rule_fits(&long));
        let mut b = small();
        b.rules = Some(RulesEntry { on: false, lines: vec![long.clone()] });
        assert_eq!(decode(&encode(&b)).unwrap().rules.unwrap().lines, [long]);
        assert!(!rule_fits(&"x".repeat(MAX_RULE_LINE + 1)));
    }

    #[test]
    fn the_alarm_check_is_the_one_both_ways_use() {
        let mut a = small().alarms[0].clone();
        assert!(alarm_ok(&a));
        for bad in [
            AlarmEntry { volume: String::new(), ..a.clone() },
            AlarmEntry { duration: String::new(), ..a.clone() },
            AlarmEntry { play_mode: "SHUFFLE NO REPEAT".into(), ..a.clone() },
            AlarmEntry { include_linked: String::new(), ..a.clone() },
            AlarmEntry { recurrence: "SOMETIMES".into(), ..a.clone() },
            AlarmEntry { room: String::new(), ..a.clone() },
            AlarmEntry { room: "RIN\nCON".into(), ..a.clone() },
        ] {
            assert!(!alarm_ok(&bad), "{bad:?}");
        }
        a.volume = "100".into();
        assert!(alarm_ok(&a));
    }

    #[test]
    fn nothing_but_the_chime_is_ever_written_as_an_alarm_program() {
        let text = encode(&small());
        assert!(!text.contains("program") && !text.contains("meta") && !text.contains("uri"));
    }
}
