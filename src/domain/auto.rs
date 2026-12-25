//! Rules for switching profiles by themselves: "when the TV is on, between
//! 22:00 and 07:00, use Late". Pure: the rule text, the time windows and the
//! choice of which rule fits. What to do about it lives in app/auto.rs.

use super::alarm::Recurrence;
use super::format::Layout;
use super::now::Source;
use crate::i18n::{list_and, msg};
use super::profile::{check_name, BUILT_IN};
use super::setting::{Setting, Value};
use super::state::Capabilities;

/// What a rule listens to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    /// The TV is on: the speaker is on its TV input and the TV is sending sound.
    Tv,
    /// Music from anywhere but the TV and the line-in.
    Music,
    /// Something plugged into the speaker's line-in.
    LineIn,
    /// The TV is on and sends Dolby Atmos.
    Atmos,
    /// The TV is on and sends five channels or more, without Atmos.
    Surround,
    /// The TV is on and sends two channels.
    Stereo,
    /// Whatever is playing, or nothing: only the time window counts.
    Any,
}

impl Trigger {
    /// The word used on the command line and in the rules file.
    pub fn word(self) -> &'static str {
        match self {
            Trigger::Tv => "tv",
            Trigger::Music => "music",
            Trigger::LineIn => "line-in",
            Trigger::Atmos => "atmos",
            Trigger::Surround => "surround",
            Trigger::Stereo => "stereo",
            Trigger::Any => "any",
        }
    }

    /// The format of the TV's sound, if this trigger listens to it.
    pub fn layout(self) -> Option<Layout> {
        match self {
            Trigger::Atmos => Some(Layout::Atmos),
            Trigger::Surround => Some(Layout::Surround),
            Trigger::Stereo => Some(Layout::Stereo),
            _ => None,
        }
    }

    /// Does this trigger listen to the TV: any sound from it, or one format of it?
    pub fn is_tv(self) -> bool {
        self == Trigger::Tv || self.layout().is_some()
    }

    pub fn parse(s: &str) -> Result<Trigger, String> {
        match s.trim().to_lowercase().as_str() {
            "tv" => Ok(Trigger::Tv),
            "music" => Ok(Trigger::Music),
            "line-in" | "linein" => Ok(Trigger::LineIn),
            "atmos" => Ok(Trigger::Atmos),
            "surround" => Ok(Trigger::Surround),
            "stereo" => Ok(Trigger::Stereo),
            "any" => Ok(Trigger::Any),
            _ => Err(msg!("rule-trigger-unknown", text = s)),
        }
    }
}

/// From and to, in minutes after midnight. The start counts, the end doesn't.
/// A start later than the end crosses midnight ("22:00-07:00").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub from: u16,
    pub to: u16,
}

impl Window {
    pub fn parse(s: &str) -> Result<Window, String> {
        let bad = || msg!("rule-times-unreadable", text = s);
        let (a, b) = s.trim().split_once('-').ok_or_else(bad)?;
        let (from, to) = (clock(a).ok_or_else(bad)?, clock(b).ok_or_else(bad)?);
        if from == to {
            return Err(msg!("rule-times-same", text = s));
        }
        Ok(Window { from, to })
    }

    /// Do the two windows share a minute?
    pub fn overlaps(self, other: Window) -> bool {
        self.contains(other.from) || other.contains(self.from)
    }

    pub fn contains(self, minute: u16) -> bool {
        if self.from < self.to {
            (self.from..self.to).contains(&minute)
        } else {
            minute >= self.from || minute < self.to
        }
    }

    pub fn text(self) -> String {
        format!("{:02}:{:02}-{:02}:{:02}", self.from / 60, self.from % 60, self.to / 60, self.to % 60)
    }

    /// The two times, as the window text writes them.
    fn ends(self) -> (String, String) {
        let t = self.text();
        (t[..5].to_string(), t[6..].to_string())
    }
}

fn clock(s: &str) -> Option<u16> {
    let (h, m) = s.trim().split_once(':')?;
    let digits = |p: &str, len: &[usize]| len.contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit());
    if !digits(h, &[1, 2]) || !digits(m, &[2]) {
        return None;
    }
    let (h, m): (u16, u16) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// Minutes after midnight, local time, from the Unix time and the offset of the time zone.
pub fn minute_of_day(unix_secs: u64, utc_offset_secs: i64) -> u16 {
    ((unix_secs as i64 + utc_offset_secs).rem_euclid(86_400) / 60) as u16
}

/// The day of the week (0 is Sunday), local time, from the Unix time and the offset of the time zone.
pub fn weekday_of_day(unix_secs: u64, utc_offset_secs: i64) -> u8 {
    // 1 January 1970 was a Thursday
    ((unix_secs as i64 + utc_offset_secs).div_euclid(86_400) + 4).rem_euclid(7) as u8
}

/// What a rule does when it is in charge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Use a profile (built in, or one you saved).
    Profile(String),
    /// This room joins the group of the room with this name.
    Join(String),
    /// This room leads, and the rooms with these names join it.
    Lead(Vec<String>),
    /// Nothing is switched: the rule is there for `regroup` alone.
    Nothing,
}

/// The word that starts a join action in the rules file. A profile name can't hold a plus sign.
const JOIN: &str = "+join";
const LEAD: &str = "+lead";
/// The last word of a TV rule that puts the room back in its group when the TV is off.
const REGROUP: &str = "+regroup";
/// "+light off" and "+lock on" end a rule too: the status light and the button lock while the rule is in charge.
const LIGHT: &str = "+light";
const LOCK: &str = "+lock";
/// "+ceiling 30" ends a rule too: the room's volume may not stay above that while the rule is in charge.
const CEILING: &str = "+ceiling";
/// "+play Morning radio" ends a clock rule too: a favourite that starts when the rule begins. "+volume 15" sets the volume for it.
const PLAY: &str = "+play";
const VOLUME: &str = "+volume";
/// "+days weekdays" or "+days mon,wed,fri" ends a rule too: it only fits on those days (the computer's local day).
const DAYS: &str = "+days";
/// "+off" ends a rule too: the rule is kept but never fits. An alarm that is turned off switches its rooms rule off this way.
const OFF: &str = "+off";
/// "+alarm 12" ends a rule too: the rule belongs to the speaker's alarm with that number. Only "alarm add --with" writes
/// it; "alarm remove", "alarm off" and "alarm on" look for it, and a rule without it is never touched by them.
const ALARM: &str = "+alarm";

/// The music a clock rule starts when its time begins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Start {
    /// The name of a Sonos favourite, as the speaker lists it (capitals don't matter).
    pub favourite: String,
    /// The volume to start at, 1 to 100. It never goes above the room's ceiling. None leaves the volume alone.
    pub volume: Option<i64>,
}

/// One rule: when this is so, do that.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub trigger: Trigger,
    pub window: Option<Window>,
    pub action: Action,
    /// A TV rule only: Sonos takes the soundbar out of its group when the TV starts, so when the rule ends
    /// the room goes back into the group it was in, at the volume from before.
    pub regroup: bool,
    /// The status light while this rule is in charge: on or off. None leaves it alone.
    pub light: Option<bool>,
    /// The button lock while this rule is in charge: on (locked) or off. None leaves it alone.
    pub lock: Option<bool>,
    /// The volume this room may not stay above while this rule is in charge: 1 to 100. It only ever lowers a volume.
    pub ceiling: Option<i64>,
    /// Music that starts once, when the rule's time begins. A clock rule only (trigger "any" with a time window).
    pub play: Option<Start>,
    /// The days the rule fits on, one bit each (Sunday is bit 0). None fits every day. A rule with a time window that
    /// crosses midnight counts the day it starts on.
    pub days: Option<u8>,
    /// The rule is switched off: it stays in the file but never fits (and starts nothing).
    pub off: bool,
    /// The number the speaker gave the alarm this rule groups rooms for. None for a rule written by hand.
    pub alarm: Option<String>,
}

/// What a rule looks at: what the speaker is doing, and the time.
pub struct Input<'a> {
    pub source: &'a Source,
    /// The speaker has a TV input and the TV is sending sound. A soundbar stays
    /// on its TV input all day, so the source alone doesn't say the TV is on.
    pub tv_sound: bool,
    /// What the TV sends, when the speaker has a TV input and knows the format.
    pub layout: Option<Layout>,
    /// Something is playing or paused, not stopped.
    pub active: bool,
    /// Local time, minutes after midnight.
    pub minute: u16,
    /// Local day of the week, 0 is Sunday.
    pub weekday: u8,
}

impl Rule {
    /// "tv 22:00-07:00 Late", or "any Film": what the rules file and the command line both use.
    pub fn parse(words: &[&str]) -> Result<Rule, String> {
        // a word from the command line may hold spaces ("Morning radio"): the rules file has them apart
        let flat: Vec<&str> = words.iter().flat_map(|w| w.split_whitespace()).collect();
        let (first, rest) = flat.split_first().ok_or_else(|| msg!("rule-needs-source"))?;
        let trigger = Trigger::parse(first)?;
        let (window, mut name) = match rest.split_first() {
            // a profile name never holds a colon, so a word with one is the time window
            Some((w, name)) if w.contains(':') => (Some(Window::parse(w)?), name),
            _ => (None, rest),
        };
        // +regroup, +light on|off and +lock on|off end the rule, in any order
        let (mut regroup, mut light, mut lock, mut ceiling) = (false, None, None, None::<i64>);
        // +play takes every word up to the next ending word, so its name can hold spaces
        let is_end = |w: &str| [REGROUP, LIGHT, LOCK, CEILING, VOLUME, DAYS, OFF, ALARM].iter().any(|k| w.eq_ignore_ascii_case(k));
        let mut play: Option<String> = None;
        let mut volume: Option<i64> = None;
        let mut days: Option<u8> = None;
        let mut off = false;
        let mut alarm: Option<String> = None;
        let mut rebuilt: Vec<&str> = Vec::new();
        if let Some(at) = name.iter().rposition(|w| w.eq_ignore_ascii_case(PLAY)) {
            let tail = &name[at + 1..];
            let stop = tail.iter().position(|w| is_end(w)).unwrap_or(tail.len());
            let fav = tail[..stop].join(" ");
            let fav = fav.strip_prefix('"').and_then(|f| f.strip_suffix('"')).unwrap_or(&fav).trim().to_string();
            if fav.is_empty() || fav.contains('"') || fav.split(' ').any(|w| w.starts_with('+')) || fav.chars().count() > 100 {
                return Err(msg!("rule-play-name", word = PLAY));
            }
            if name[..at].iter().any(|w| w.eq_ignore_ascii_case(PLAY)) {
                return Err(msg!("rule-extras-twice", word = PLAY));
            }
            play = Some(fav);
            rebuilt.extend_from_slice(&name[..at]);
            rebuilt.extend_from_slice(&tail[stop..]);
            name = &rebuilt;
        }
        loop {
            let is = |w: &str, key: &str| w.eq_ignore_ascii_case(key);
            match name {
                [before @ .., last] if is(last, OFF) => {
                    if std::mem::replace(&mut off, true) {
                        return Err(msg!("rule-extras-twice", word = OFF));
                    }
                    name = before;
                }
                [before @ .., last] if is(last, REGROUP) => {
                    if std::mem::replace(&mut regroup, true) {
                        return Err(msg!("rule-extras-twice", word = REGROUP));
                    }
                    name = before;
                }
                [before @ .., key, value] if is(key, CEILING) => {
                    let level = value.parse::<i64>().ok().filter(|n| (1..=100).contains(n)).ok_or_else(|| msg!("rule-ceiling-value", word = CEILING))?;
                    if ceiling.replace(level).is_some() {
                        return Err(msg!("rule-extras-twice", word = CEILING));
                    }
                    name = before;
                }
                [.., last] if is(last, CEILING) => return Err(msg!("rule-ceiling-value", word = CEILING)),
                [before @ .., key, value] if is(key, VOLUME) => {
                    let level = value.parse::<i64>().ok().filter(|n| (1..=100).contains(n)).ok_or_else(|| msg!("rule-ceiling-value", word = VOLUME))?;
                    if volume.replace(level).is_some() {
                        return Err(msg!("rule-extras-twice", word = VOLUME));
                    }
                    name = before;
                }
                [.., last] if is(last, VOLUME) => return Err(msg!("rule-ceiling-value", word = VOLUME)),
                [before @ .., key, value] if is(key, DAYS) => {
                    let mask = Recurrence::parse_typed(value).ok().map(|r| r.mask()).filter(|m| *m != 0).ok_or_else(|| msg!("rule-days-value", word = DAYS))?;
                    if days.replace(mask).is_some() {
                        return Err(msg!("rule-extras-twice", word = DAYS));
                    }
                    name = before;
                }
                [.., last] if is(last, DAYS) => return Err(msg!("rule-days-value", word = DAYS)),
                [before @ .., key, value] if is(key, ALARM) => {
                    let number = Some(value.to_string()).filter(|v| v.len() <= 20 && v.bytes().all(|b| b.is_ascii_alphanumeric()));
                    let number = number.ok_or_else(|| msg!("rule-alarm-value", word = ALARM))?;
                    if alarm.replace(number).is_some() {
                        return Err(msg!("rule-extras-twice", word = ALARM));
                    }
                    name = before;
                }
                [.., last] if is(last, ALARM) => return Err(msg!("rule-alarm-value", word = ALARM)),
                [before @ .., key, value] if is(key, LIGHT) || is(key, LOCK) => {
                    let (slot, word) = if is(key, LIGHT) { (&mut light, LIGHT) } else { (&mut lock, LOCK) };
                    let on = match value.to_lowercase().as_str() {
                        "on" => true,
                        "off" => false,
                        _ => return Err(msg!("rule-switch-value", word = word)),
                    };
                    if slot.replace(on).is_some() {
                        return Err(msg!("rule-extras-twice", word = word));
                    }
                    name = before;
                }
                [.., last] if is(last, LIGHT) => return Err(msg!("rule-switch-value", word = LIGHT)),
                [.., last] if is(last, LOCK) => return Err(msg!("rule-switch-value", word = LOCK)),
                _ => break,
            }
        }
        if regroup && trigger != Trigger::Tv {
            return Err(msg!("rule-regroup-tv-only"));
        }
        if name.iter().any(|w| w.eq_ignore_ascii_case(REGROUP)) {
            return Err(msg!("rule-regroup-last"));
        }
        if name.iter().any(|w| w.eq_ignore_ascii_case(LIGHT) || w.eq_ignore_ascii_case(LOCK) || w.eq_ignore_ascii_case(CEILING) || w.eq_ignore_ascii_case(VOLUME) || w.eq_ignore_ascii_case(DAYS) || w.eq_ignore_ascii_case(OFF) || w.eq_ignore_ascii_case(ALARM)) {
            return Err(msg!("rule-extras-last"));
        }
        let sets = light.is_some() || lock.is_some();
        let action = match name.split_first() {
            None if regroup || sets || ceiling.is_some() || play.is_some() => Action::Nothing,
            None => return Err(msg!("rule-needs-profile")),
            Some((w, room)) if w.eq_ignore_ascii_case(JOIN) => {
                let room = room.join(" ");
                if room.is_empty() {
                    return Err(msg!("rule-needs-room"));
                }
                if trigger.is_tv() {
                    return Err(msg!("rule-join-tv"));
                }
                Action::Join(room)
            }
            Some((w, rooms)) if w.eq_ignore_ascii_case(LEAD) => {
                let rooms: Vec<String> = rooms.join(" ").split(',').map(|r| r.trim().to_string()).filter(|r| !r.is_empty()).collect();
                if rooms.is_empty() {
                    return Err(msg!("rule-needs-rooms"));
                }
                Action::Lead(rooms)
            }
            Some(_) => {
                let profile = name.join(" ");
                if !BUILT_IN.contains(&profile.to_lowercase().as_str()) {
                    check_name(&profile)?;
                }
                Action::Profile(profile)
            }
        };
        if sets && matches!(action, Action::Join(_) | Action::Lead(_)) {
            return Err(msg!("rule-extras-no-group"));
        }
        if volume.is_some() && play.is_none() {
            return Err(msg!("rule-volume-needs-play", word = VOLUME, play = PLAY));
        }
        if play.is_some() && (trigger != Trigger::Any || window.is_none()) {
            return Err(msg!("rule-play-clock-only", word = PLAY));
        }
        if play.is_some() && matches!(action, Action::Join(_)) {
            return Err(msg!("rule-play-join", word = PLAY));
        }
        let play = play.map(|favourite| Start { favourite, volume });
        Ok(Rule { trigger, window, action, regroup, light, lock, ceiling, play, days, off, alarm })
    }

    /// What was done, in the past tense, for the light or the lock set to `v`: "turned the status light off".
    pub fn did(s: Setting, v: Value) -> Option<String> {
        Some(match (s, v) {
            (Setting::Light, Value::On(true)) => msg!("rule-did-light-on"),
            (Setting::Light, Value::On(false)) => msg!("rule-did-light-off"),
            (Setting::Lock, Value::On(true)) => msg!("rule-did-lock-on"),
            (Setting::Lock, Value::On(false)) => msg!("rule-did-lock-off"),
            _ => return None,
        })
    }

    /// The status light and the button lock this rule sets, as settings.
    pub fn switches(&self) -> Vec<(Setting, Value)> {
        [(Setting::Light, self.light), (Setting::Lock, self.lock)].into_iter().filter_map(|(s, on)| Some((s, Value::On(on?)))).collect()
    }

    /// The profile this rule switches to, if it switches one.
    pub fn profile(&self) -> Option<&str> {
        match &self.action {
            Action::Profile(p) => Some(p),
            _ => None,
        }
    }

    /// Does this rule group rooms?
    pub fn groups(&self) -> bool {
        matches!(self.action, Action::Join(_) | Action::Lead(_))
    }

    pub fn parse_line(line: &str) -> Result<Rule, String> {
        Rule::parse(&line.split_whitespace().collect::<Vec<_>>())
    }

    pub fn to_line(&self) -> String {
        let mut words = vec![self.trigger.word().to_string()];
        words.extend(self.window.map(Window::text));
        match &self.action {
            Action::Profile(p) => words.push(p.clone()),
            Action::Join(room) => words.push(format!("{JOIN} {room}")),
            Action::Lead(rooms) => words.push(format!("{LEAD} {}", rooms.join(", "))),
            Action::Nothing => {}
        }
        for (key, on) in [(LIGHT, self.light), (LOCK, self.lock)] {
            if let Some(on) = on {
                words.push(format!("{key} {}", if on { "on" } else { "off" }));
            }
        }
        if let Some(level) = self.ceiling {
            words.push(format!("{CEILING} {level}"));
        }
        if let Some(p) = &self.play {
            words.push(format!("{PLAY} \"{}\"", p.favourite));
            if let Some(level) = p.volume {
                words.push(format!("{VOLUME} {level}"));
            }
        }
        if let Some(mask) = self.days {
            words.push(format!("{DAYS} {}", Recurrence::of_mask(mask).typed()));
        }
        if let Some(number) = &self.alarm {
            words.push(format!("{ALARM} {number}"));
        }
        if self.off {
            words.push(OFF.to_string());
        }
        if self.regroup {
            words.push(REGROUP.to_string());
        }
        words.join(" ")
    }

    /// Does this speaker have what the rule listens to?
    pub fn applies(&self, caps: &Capabilities) -> bool {
        match self.trigger {
            Trigger::Tv | Trigger::Atmos | Trigger::Surround | Trigger::Stereo => caps.tv,
            Trigger::LineIn => caps.line_in,
            Trigger::Music | Trigger::Any => true,
        }
    }

    /// Why the rule can't fire on this speaker, in words.
    pub fn not_applicable(&self, caps: &Capabilities) -> Option<String> {
        if self.applies(caps) {
            None
        } else if self.trigger.is_tv() {
            Some(msg!("rule-no-tv"))
        } else {
            Some(msg!("rule-no-line-in"))
        }
    }

    pub fn matches(&self, i: &Input) -> bool {
        let source = match self.trigger {
            Trigger::Tv => i.source == &Source::Tv && i.tv_sound,
            Trigger::LineIn => i.source == &Source::LineIn && i.active,
            Trigger::Atmos | Trigger::Surround | Trigger::Stereo => i.source == &Source::Tv && i.tv_sound && i.layout == self.trigger.layout(),
            Trigger::Music => i.active && matches!(i.source, Source::Queue | Source::Spotify | Source::Radio | Source::File | Source::Stream),
            Trigger::Any => true,
        };
        !self.off && source && self.window.is_none_or(|w| w.contains(i.minute)) && self.on_day(i)
    }

    /// Does the rule fit on this day? A window that crosses midnight counts the day it started on, so the part after
    /// midnight belongs to the day before.
    fn on_day(&self, i: &Input) -> bool {
        let Some(mask) = self.days else { return true };
        let day = match self.window {
            Some(w) if w.from > w.to && i.minute < w.to => (i.weekday + 6) % 7,
            _ => i.weekday,
        };
        mask & (1 << (day % 7)) != 0
    }

    /// What the rule does, in words that follow "when ..., ".
    fn does(&self) -> String {
        let mut parts = match &self.action {
            Action::Profile(p) => vec![msg!("rule-action-profile", profile = p.as_str())],
            Action::Join(room) => vec![msg!("rule-action-join", room = room.as_str())],
            Action::Lead(rooms) => vec![msg!("rule-action-lead", rooms = list_and(rooms))],
            Action::Nothing => Vec::new(),
        };
        match self.light {
            Some(true) => parts.push(msg!("rule-action-light-on")),
            Some(false) => parts.push(msg!("rule-action-light-off")),
            None => {}
        }
        match self.lock {
            Some(true) => parts.push(msg!("rule-action-lock-on")),
            Some(false) => parts.push(msg!("rule-action-lock-off")),
            None => {}
        }
        if let Some(level) = self.ceiling {
            parts.push(msg!("rule-action-ceiling", level = level));
        }
        if let Some(p) = &self.play {
            match p.volume {
                Some(level) => parts.push(msg!("rule-action-play-volume", name = p.favourite.as_str(), level = level)),
                None => parts.push(msg!("rule-action-play", name = p.favourite.as_str())),
            }
        }
        match (parts.is_empty(), self.regroup) {
            (true, _) => msg!("rule-action-regroup"),
            (false, true) => msg!("rule-action-and-regroup", action = list_and(&parts)),
            (false, false) => list_and(&parts),
        }
    }

    /// The rule in a sentence.
    pub fn says(&self) -> String {
        let trigger = self.trigger.word();
        let said = match self.window.map(Window::ends) {
            Some((from, to)) => msg!("rule-says-window", trigger = trigger, from = from, to = to, action = self.does()),
            None => msg!("rule-says", trigger = trigger, action = self.does()),
        };
        let said = match self.days {
            Some(mask) => msg!("rule-says-days", rule = said, days = Recurrence::of_mask(mask).words()),
            None => said,
        };
        if self.off {
            msg!("rule-says-off", rule = said)
        } else {
            said
        }
    }

    /// Why this rule is in charge now, for "switched to ... because ...".
    pub fn because(&self) -> String {
        let trigger = self.trigger.word();
        match self.window.map(Window::ends) {
            Some((from, to)) => msg!("rule-because-window", trigger = trigger, from = from, to = to),
            None => msg!("rule-because", trigger = trigger),
        }
    }
}

/// The first rule that applies to this speaker and fits right now.
pub fn pick<'a>(rules: &'a [Rule], caps: &Capabilities, input: &Input) -> Option<&'a Rule> {
    rules.iter().find(|r| r.applies(caps) && r.matches(input))
}

/// The lowest volume ceiling of every rule that applies to this speaker and fits right now. Not "the first rule that
/// fits": that one picks the profile, but a ceiling holds whichever rule is in charge of the sound.
pub fn ceiling_of(rules: &[Rule], caps: &Capabilities, input: &Input) -> Option<i64> {
    rules.iter().filter(|r| r.applies(caps) && r.matches(input)).filter_map(|r| r.ceiling).min()
}

/// What is in the rules file: the on/off switch for the window, and the rules.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AutoFile {
    /// The switch in the window. The command line ignores it.
    pub on: bool,
    pub rules: Vec<Rule>,
    /// Lines we couldn't read. They are written back as they were, so a hand edit is never lost.
    pub unread: Vec<String>,
}

const HEADER: &str = "# sonostune automatic profiles. One rule per line: <tv|atmos|surround|stereo|music|line-in|any> [HH:MM-HH:MM] <profile>\n\
# The first rule that fits wins. 'switch on' or 'switch off' is the switch in the window.\n";

impl AutoFile {
    pub fn to_text(&self) -> String {
        let mut t = String::from(HEADER);
        t += if self.on { "switch on\n" } else { "switch off\n" };
        for r in &self.rules {
            t += &r.to_line();
            t.push('\n');
        }
        for l in &self.unread {
            t += l;
            t.push('\n');
        }
        t
    }

    pub fn from_text(txt: &str) -> AutoFile {
        let mut f = AutoFile::default();
        // Notepad can save a file with an invisible mark at the start; it would hide the first line
        for line in txt.trim_start_matches('\u{feff}').lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            match line.split_whitespace().collect::<Vec<_>>().as_slice() {
                ["switch", "on"] => f.on = true,
                ["switch", "off"] => f.on = false,
                _ => match Rule::parse_line(line) {
                    Ok(r) => f.rules.push(r),
                    Err(_) => f.unread.push(line.to_string()),
                },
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

    fn input(source: &Source, minute: u16) -> Input<'_> {
        Input { source, tv_sound: true, layout: Some(Layout::Atmos), active: true, minute, weekday: 1 }
    }

    #[test]
    fn a_window_that_crosses_midnight_counts_the_start_and_not_the_end() {
        let w = Window::parse("22:00-07:00").unwrap();
        assert!(!w.contains(at(21, 59)));
        assert!(w.contains(at(22, 0)));
        assert!(w.contains(at(23, 59)));
        assert!(w.contains(at(0, 0)));
        assert!(w.contains(at(6, 59)));
        assert!(!w.contains(at(7, 0)));
        assert!(!w.contains(at(12, 0)));
    }

    #[test]
    fn a_window_inside_one_day_counts_the_start_and_not_the_end() {
        let w = Window::parse("9:30-17:00").unwrap();
        assert!(!w.contains(at(9, 29)));
        assert!(w.contains(at(9, 30)));
        assert!(w.contains(at(16, 59)));
        assert!(!w.contains(at(17, 0)));
        assert!(!w.contains(at(0, 0)));
    }

    #[test]
    fn times_that_cannot_be_read_say_what_to_write() {
        for bad in ["", "22:00", "24:00-07:00", "22:60-07:00", "22-07", "ab:cd-07:00", "22:00-", "-07:00", "22:0-07:00", "22:00-07:00-08:00"] {
            let e = Window::parse(bad).unwrap_err();
            assert!(e.contains("22:00-07:00"), "{bad:?}: {e}");
        }
        let same = Window::parse("08:00-08:00").unwrap_err();
        assert!(same.contains("same time"), "{same}");
    }

    #[test]
    fn minutes_after_midnight_follow_the_time_zone() {
        assert_eq!(minute_of_day(0, 0), 0);
        assert_eq!(minute_of_day(3600 * 23 + 60 * 59 + 59, 0), at(23, 59));
        assert_eq!(minute_of_day(3600 * 23, 3600), 0, "an hour ahead of UTC wraps past midnight");
        assert_eq!(minute_of_day(1800, -3600), at(23, 30), "an hour behind goes back to yesterday");
    }

    #[test]
    fn a_rule_is_read_from_words_and_written_back_the_same() {
        assert_eq!(rule("tv 22:00-07:00 Late"), Rule { trigger: Trigger::Tv, window: Window::parse("22:00-07:00").ok(), action: Action::Profile("Late".into()), regroup: false, light: None, lock: None, ceiling: None, play: None, days: None, off: false, alarm: None });
        assert_eq!(rule("music film").window, None);
        assert_eq!(rule("LINE-IN music").trigger, Trigger::LineIn);
        assert_eq!(rule("tv   22:00-07:00   Movie  night").profile(), Some("Movie night"), "names can have spaces");
        assert_eq!(rule("any 6:00-8:30 music").to_line(), "any 06:00-08:30 music");
        for line in ["tv 22:00-07:00 Late", "any film", "line-in 09:00-10:00 Movie night"] {
            assert_eq!(rule(line).to_line(), line);
        }
    }

    #[test]
    fn a_bad_rule_says_what_is_wrong() {
        assert!(Rule::parse(&[]).unwrap_err().contains("source and a profile"));
        assert!(Rule::parse_line("radio late").unwrap_err().contains("tv, atmos, surround, stereo, music, line-in or any"));
        assert!(Rule::parse_line("tv").unwrap_err().contains("no profile"));
        assert!(Rule::parse_line("tv 22:00-07:00").unwrap_err().contains("no profile"));
        assert!(Rule::parse_line("tv 25:00-07:00 late").unwrap_err().contains("24-hour"));
        // a profile that already has a name Windows keeps for devices can be used in a rule where it can exist
        assert_eq!(Rule::parse_line("tv aux").is_ok(), !cfg!(windows));
        assert!(Rule::parse_line("tv ../aux").is_err());
        assert!(Rule::parse_line("tv ../evil").unwrap_err().contains("won't work as a profile name"));
    }

    #[test]
    fn the_first_rule_that_fits_wins() {
        let rules = vec![rule("tv 22:00-07:00 Late"), rule("tv Film"), rule("any Music")];
        let caps = Capabilities::default();
        let tv = Source::Tv;
        assert_eq!(pick(&rules, &caps, &input(&tv, at(23, 0))).unwrap().profile(), Some("Late"));
        assert_eq!(pick(&rules, &caps, &input(&tv, at(12, 0))).unwrap().profile(), Some("Film"));
        let spotify = Source::Spotify;
        assert_eq!(pick(&rules, &caps, &input(&spotify, at(12, 0))).unwrap().profile(), Some("Music"));
        assert_eq!(pick(&rules[..2], &caps, &input(&spotify, at(12, 0))), None);
    }

    #[test]
    fn the_tv_counts_as_on_only_while_it_sends_sound() {
        let r = rule("tv late");
        let tv = Source::Tv;
        assert!(r.matches(&input(&tv, 0)));
        assert!(!r.matches(&Input { tv_sound: false, ..input(&tv, 0) }), "a soundbar sits on its TV input with the TV off");
        assert!(!r.matches(&input(&Source::Spotify, 0)));
    }

    #[test]
    fn a_format_rule_follows_what_the_tv_sends_and_nothing_else() {
        let tv = Source::Tv;
        for (word, fits, others) in [("atmos", Layout::Atmos, [Layout::Surround, Layout::Stereo]), ("surround", Layout::Surround, [Layout::Atmos, Layout::Stereo]), ("stereo", Layout::Stereo, [Layout::Atmos, Layout::Surround])] {
            let r = rule(&format!("{word} 22:00-07:00 late"));
            assert_eq!(r.to_line(), format!("{word} 22:00-07:00 late"));
            assert!(r.matches(&Input { layout: Some(fits), ..input(&tv, at(23, 0)) }), "{word}");
            for o in others {
                assert!(!r.matches(&Input { layout: Some(o), ..input(&tv, at(23, 0)) }), "{word} not {o:?}");
            }
            assert!(!r.matches(&Input { layout: None, ..input(&tv, at(23, 0)) }), "{word}: an unknown format fits no rule");
            assert!(!r.matches(&Input { layout: Some(fits), tv_sound: false, ..input(&tv, at(23, 0)) }), "{word}: no sound");
            assert!(!r.matches(&Input { layout: Some(fits), ..input(&Source::Spotify, at(23, 0)) }), "{word}: not the TV input");
            assert!(!r.matches(&Input { layout: Some(fits), ..input(&tv, at(12, 0)) }), "{word}: outside the window");
        }
        assert_eq!(Trigger::parse(" Atmos ").unwrap(), Trigger::Atmos);
        assert!(Trigger::parse("dolby").unwrap_err().contains("atmos, surround, stereo"));
    }

    #[test]
    fn a_format_rule_needs_a_tv_input_and_cannot_join_a_group() {
        let no_tv = Capabilities { tv: false, ..Capabilities::default() };
        for word in ["atmos", "surround", "stereo"] {
            let r = rule(&format!("{word} film"));
            assert_eq!(r.not_applicable(&no_tv), Some("this speaker has no TV input".to_string()));
            assert!(pick(std::slice::from_ref(&r), &no_tv, &input(&Source::Tv, 0)).is_none());
            assert!(r.not_applicable(&Capabilities::default()).is_none());
            assert!(Rule::parse(&[word, "+join", "Den"]).unwrap_err().contains("loses the TV sound"));
            assert!(Rule::parse(&[word, "film", "+regroup"]).unwrap_err().contains("tv rule"));
            assert_eq!(rule(&format!("{word} +lead Den")).trigger.word(), word);
        }
    }

    #[test]
    fn a_format_rule_is_said_in_words() {
        assert_eq!(rule("atmos Film").says(), "when the TV sends Dolby Atmos, use Film");
        assert_eq!(rule("surround 22:00-07:00 Late").says(), "when the TV sends surround sound, between 22:00 and 07:00, use Late");
        assert_eq!(rule("stereo Music").says(), "when the TV sends stereo, use Music");
        assert_eq!(rule("atmos Film").because(), "the TV sends Dolby Atmos");
        assert_eq!(rule("stereo 22:00-07:00 Late").because(), "the TV sends stereo, between 22:00 and 07:00");
    }

    #[test]
    fn music_and_line_in_need_something_playing() {
        let (music, line) = (rule("music late"), rule("line-in late"));
        for s in [Source::Queue, Source::Spotify, Source::Radio, Source::File, Source::Stream] {
            assert!(music.matches(&input(&s, 0)), "{s:?}");
            assert!(!music.matches(&Input { active: false, ..input(&s, 0) }), "{s:?} stopped");
        }
        for s in [Source::Tv, Source::LineIn, Source::Nothing, Source::Following("x".into())] {
            assert!(!music.matches(&input(&s, 0)), "{s:?}");
        }
        assert!(line.matches(&input(&Source::LineIn, 0)));
        assert!(!line.matches(&Input { active: false, ..input(&Source::LineIn, 0) }));
        assert!(!line.matches(&input(&Source::Spotify, 0)));
        assert!(rule("any late").matches(&Input { active: false, ..input(&Source::Nothing, 0) }));
    }

    #[test]
    fn a_rule_for_hardware_the_speaker_lacks_is_skipped_and_explained() {
        let no_tv = Capabilities { tv: false, ..Capabilities::default() };
        let no_line = Capabilities { line_in: false, ..Capabilities::default() };
        let (tv, line, any) = (rule("tv late"), rule("line-in late"), rule("any film"));
        assert_eq!(tv.not_applicable(&no_tv), Some("this speaker has no TV input".to_string()));
        assert_eq!(line.not_applicable(&no_line), Some("this speaker has no line-in".to_string()));
        assert_eq!(tv.not_applicable(&no_line), None);
        assert_eq!(any.not_applicable(&no_tv), None);
        // the TV rule is skipped, so the one after it still gets its turn
        let rules = vec![tv, any];
        let src = Source::Tv;
        assert_eq!(pick(&rules, &no_tv, &input(&src, 0)).unwrap().profile(), Some("film"));
    }

    #[test]
    fn rules_are_told_in_plain_words() {
        assert_eq!(rule("tv 22:00-07:00 Late").says(), "when the TV is on, between 22:00 and 07:00, use Late");
        assert_eq!(rule("music film").says(), "when music is playing, use film");
        assert_eq!(rule("any 22:00-07:00 late").says(), "between 22:00 and 07:00, use late");
        assert_eq!(rule("any late").says(), "always, use late");
        assert_eq!(rule("line-in party").says(), "when the line-in is playing, use party");
        assert_eq!(rule("tv 22:00-07:00 Late").because(), "the TV is on, between 22:00 and 07:00");
    }

    #[test]
    fn the_rules_file_round_trips_and_keeps_what_it_cannot_read() {
        let txt = "# my own note\nswitch on\ntv 22:00-07:00 Late\nmusic film\nnonsense here\nany 25:00-26:00 late\n";
        let f = AutoFile::from_text(txt);
        assert!(f.on);
        assert_eq!(f.rules.len(), 2);
        assert_eq!(f.unread, ["nonsense here", "any 25:00-26:00 late"]);
        assert_eq!(AutoFile::from_text(&f.to_text()), f, "writing and reading again changes nothing");
        assert!(f.to_text().contains("nonsense here"), "a line we couldn't read is not thrown away");
        assert_eq!(AutoFile::from_text(""), AutoFile::default());
        assert!(!AutoFile::from_text("switch off\ntv late").on);
    }

    #[test]
    fn a_rule_can_join_a_group_or_lead_one_and_is_written_back_the_same() {
        let join = rule("any 06:55-07:30 +join Living Room");
        assert_eq!(join.action, Action::Join("Living Room".into()));
        assert_eq!(join.profile(), None);
        assert!(join.groups());
        let lead = rule("any 06:55-07:30 +lead Kitchen,  Living Room , Office");
        assert_eq!(lead.action, Action::Lead(vec!["Kitchen".into(), "Living Room".into(), "Office".into()]));
        for line in ["any 06:55-07:30 +join Living Room", "any 06:55-07:30 +lead Kitchen, Living Room, Office", "tv Film +regroup", "tv 22:00-07:00 +lead Kitchen +regroup", "tv +regroup", "music +join Den"] {
            assert_eq!(rule(line).to_line(), line);
            assert_eq!(AutoFile::from_text(&AutoFile { on: true, rules: vec![rule(line)], unread: vec![] }.to_text()).rules, vec![rule(line)]);
        }
        assert_eq!(rule("TV +REGROUP"), Rule { trigger: Trigger::Tv, window: None, action: Action::Nothing, regroup: true, light: None, lock: None, ceiling: None, play: None, days: None, off: false, alarm: None });
    }

    #[test]
    fn a_rule_that_groups_says_so_in_plain_words() {
        assert_eq!(rule("any 06:55-07:30 +join Kitchen").says(), "between 06:55 and 07:30, join the group of Kitchen");
        assert_eq!(rule("any 06:55-07:30 +lead Kitchen, Office").says(), "between 06:55 and 07:30, lead a group with Kitchen and Office");
        assert_eq!(rule("tv Film +regroup").says(), "when the TV is on, use Film, and put the room back in its group when it ends");
        assert_eq!(rule("tv +regroup").says(), "when the TV is on, put the room back in its group when it ends");
    }

    #[test]
    fn a_rule_that_groups_wrongly_says_what_to_write() {
        assert!(Rule::parse_line("any +join").unwrap_err().contains("no room to join"));
        assert!(Rule::parse_line("any 06:00-07:00 +lead , ,").unwrap_err().contains("separated by commas"));
        assert!(Rule::parse_line("music film +regroup").unwrap_err().contains("only goes with a tv rule"));
        assert!(Rule::parse_line("tv +join Kitchen").unwrap_err().contains("loses the TV sound"));
        assert!(Rule::parse_line("tv +regroup Film").unwrap_err().contains("Put +regroup at the end"), "+regroup is the last word");
    }

    #[test]
    fn a_rule_that_groups_is_not_a_clock_rule_for_the_phone() {
        let rules = vec![rule("any 06:55-07:30 +join Kitchen"), rule("any 06:00-08:00 Late")];
        assert!(!crate::domain::clock::is_clock(&rules[0]));
        assert_eq!(crate::domain::clock::due(&rules, at(7, 0)).unwrap().profile(), Some("Late"));
        assert_eq!(crate::domain::clock::edges(&rules), [at(6, 0), at(8, 0)]);
    }

    #[test]
    fn a_rule_can_set_the_light_and_the_lock_and_is_written_back_the_same() {
        let r = rule("any 22:00-07:00 +light off");
        assert_eq!((r.action.clone(), r.light, r.lock), (Action::Nothing, Some(false), None));
        assert!(r.switches() == [(Setting::Light, Value::On(false))]);
        for line in ["any 22:00-07:00 +light off", "any +lock on", "tv 22:00-07:00 Late +light off +lock on", "any 06:55-07:30 Film +lock off", "tv +light on +regroup", "tv Film +lock on +regroup"] {
            assert_eq!(rule(line).to_line(), line, "{line}");
        }
        // any order, any case; it is written back in one order
        assert_eq!(rule("tv Late +LOCK On +light OFF").to_line(), "tv Late +light off +lock on");
        assert_eq!(rule("tv +regroup +light off").to_line(), "tv +light off +regroup");
        assert_eq!(rule("any Late +light off").profile(), Some("Late"));
        assert!(rule("any Late").switches().is_empty());
    }

    #[test]
    fn light_and_lock_words_are_checked_with_a_sentence_that_says_what_to_type() {
        for (line, says) in [
            ("any +light", "+light needs on or off"),
            ("any +light dim", "+light needs on or off"),
            ("any +lock", "+lock needs on or off"),
            ("any Late +lock maybe", "+lock needs on or off"),
            ("any +light on +light off", "+light is in this rule twice"),
            ("any +lock on Late +lock off", "at the end"),
            ("any +lock off +lock on", "+lock is in this rule twice"),
            ("any +light off Late", "at the end"),
            ("any +join Kitchen +light off", "same rule as"),
            ("any +lead Kitchen, Office +lock on", "same rule as"),
            ("music +regroup +light off", "only goes with a tv rule"),
        ] {
            let e = Rule::parse_line(line).unwrap_err();
            assert!(e.contains(says), "{line}: {e}");
        }
    }

    #[test]
    fn a_rule_with_light_and_lock_says_so_in_plain_words() {
        assert_eq!(rule("any 22:00-07:00 +light off").says(), "between 22:00 and 07:00, turn the status light off");
        assert_eq!(rule("any +lock on").says(), "always, lock the buttons");
        assert_eq!(rule("any +lock off").says(), "always, unlock the buttons");
        assert_eq!(rule("tv Late +light off +lock on").says(), "when the TV is on, use Late, turn the status light off and lock the buttons");
        assert_eq!(rule("tv Late +light on +regroup").says(), "when the TV is on, use Late and turn the status light on, and put the room back in its group when it ends");
    }

    #[test]
    fn rules_files_written_before_light_and_lock_read_the_same() {
        let f = AutoFile::from_text("switch on\ntv 22:00-07:00 Late\nany +regroup junk\nany Film\n");
        assert_eq!(f.rules.len(), 2);
        assert_eq!(f.unread, ["any +regroup junk"]);
        assert!(f.rules.iter().all(|r| r.light.is_none() && r.lock.is_none()));
        let again = AutoFile::from_text(&AutoFile { rules: vec![rule("any 22:00-07:00 +light off +lock on")], ..f }.to_text());
        assert_eq!(again.rules[0].light, Some(false));
        assert_eq!(again.rules[0].lock, Some(true));
    }

    #[test]
    fn a_rule_can_cap_the_volume_alone_or_after_a_profile_or_a_group() {
        let r = rule("any 22:00-07:00 +ceiling 30");
        assert_eq!((r.ceiling, r.action.clone(), r.profile()), (Some(30), Action::Nothing, None));
        assert_eq!(r.to_line(), "any 22:00-07:00 +ceiling 30");
        assert_eq!(rule("tv Late +ceiling 25 +light off").ceiling, Some(25));
        assert_eq!(rule("tv Late +ceiling 25 +light off").to_line(), "tv Late +light off +ceiling 25", "written in one fixed order");
        assert_eq!(rule("any +lead Kitchen, Den +ceiling 40").ceiling, Some(40));
        assert_eq!(rule("TV +regroup +CEILING 100").ceiling, Some(100));
        assert_eq!(rule("any Late").ceiling, None);
        for line in ["any 22:00-07:00 +ceiling 30", "tv Late +ceiling 25 +light off +regroup", "any +join Den +ceiling 40"] {
            assert_eq!(rule(&rule(line).to_line()), rule(line), "{line}");
        }
    }

    #[test]
    fn a_ceiling_rule_with_a_bad_number_or_twice_is_refused_and_says_what_to_type() {
        for bad in ["any +ceiling", "any +ceiling 0", "any +ceiling 101", "any +ceiling loud", "any +ceiling off", "any Late +ceiling -5"] {
            let e = Rule::parse_line(bad).unwrap_err();
            assert!(e.contains("+ceiling") && e.contains("1 to 100"), "{bad}: {e}");
        }
        assert!(Rule::parse_line("any +ceiling 30 +ceiling 40").unwrap_err().contains("+ceiling"));
        assert!(Rule::parse_line("any +ceiling 30 Late").is_err(), "it ends the rule");
    }

    #[test]
    fn the_lowest_ceiling_of_every_rule_that_fits_counts_not_only_the_first_rule() {
        let rules = [rule("tv Film"), rule("any 22:00-07:00 +ceiling 30"), rule("tv +ceiling 40"), rule("music +ceiling 10"), rule("any 08:00-09:00 +ceiling 5")];
        let caps = Capabilities { tv: true, ..Default::default() };
        let tv = input(&Source::Tv, at(23, 0));
        assert_eq!(pick(&rules, &caps, &tv), Some(&rules[0]), "the first rule picks the profile");
        assert_eq!(ceiling_of(&rules, &caps, &tv), Some(30), "and the lowest ceiling of the ones that fit holds: 30, not 40, and not the 10 of music");
        assert_eq!(ceiling_of(&rules, &caps, &input(&Source::Tv, at(12, 0))), Some(40), "outside the window only the tv rule fits");
        assert_eq!(ceiling_of(&rules, &caps, &input(&Source::Spotify, at(12, 0))), Some(10));
        assert_eq!(ceiling_of(&rules, &Capabilities { tv: false, ..Default::default() }, &tv), Some(30), "a speaker without a TV skips the tv rules, the any rule still holds");
        assert_eq!(ceiling_of(&rules[..1], &caps, &tv), None);
    }

    #[test]
    fn a_ceiling_rule_says_what_it_does_in_words() {
        let said = rule("any 22:00-07:00 +ceiling 30").says();
        assert!(said.contains("22:00") && said.contains("30") && said.contains("volume"), "{said}");
        assert!(rule("tv Late +ceiling 30").says().contains("Late"));
    }
    #[test]
    fn a_clock_rule_can_start_a_favourite_and_the_line_reads_back() {
        let r = rule("any 07:00-09:00 +play \"Morning radio\" +volume 15");
        assert_eq!(r.play, Some(Start { favourite: "Morning radio".into(), volume: Some(15) }));
        assert_eq!(r.action, Action::Nothing);
        assert_eq!(rule(&r.to_line()), r);
        // the shell hands a quoted name over as one word, the file has the words apart, and the order of the endings is free
        assert_eq!(Rule::parse(&["any", "07:00-09:00", "+play", "Morning radio", "+volume", "15"]).unwrap(), r);
        assert_eq!(rule("any 07:00-09:00 +volume 15 +play Morning radio"), r);
        let all = rule("any 07:00-09:00 +lead Kitchen, Bathroom +play Morning radio +volume 15 +ceiling 30");
        assert_eq!(all.action, Action::Lead(vec!["Kitchen".into(), "Bathroom".into()]));
        assert_eq!(all.ceiling, Some(30));
        assert_eq!(rule(&all.to_line()), all);
        let quiet = rule("any 07:00-09:00 Morning +play Jazz");
        assert_eq!((quiet.profile(), quiet.play.as_ref().map(|p| (p.favourite.as_str(), p.volume))), (Some("Morning"), Some(("Jazz", None))));
        assert_eq!(rule(&quiet.to_line()), quiet);
        assert!(r.says().contains("Morning radio") && r.says().contains("15"), "{}", r.says());
    }

    #[test]
    fn play_is_for_clock_rules_only_and_each_part_is_checked() {
        for bad in [
            "tv 07:00-09:00 +play Radio",
            "music 07:00-09:00 +play Radio",
            "any +play Radio",
            "any 07:00-09:00 +join Kitchen +play Radio",
            "any 07:00-09:00 +play",
            "any 07:00-09:00 +play \"\"",
            "any 07:00-09:00 +play Radio +play Jazz",
            "any 07:00-09:00 +volume 15",
            "any 07:00-09:00 +play Radio +volume",
            "any 07:00-09:00 +play Radio +volume 0",
            "any 07:00-09:00 +play Radio +volume 101",
            "any 07:00-09:00 +play Radio +volume x",
            "any 07:00-09:00 +play Radio +volume 5 +volume 6",
            "any 07:00-09:00 +play +lead Kitchen",
            "any 07:00-09:00 +play Radio +volume 15 Late",
        ] {
            let e = Rule::parse_line(bad).unwrap_err();
            assert!(!e.is_empty(), "{bad}");
        }
        assert!(Rule::parse_line("any 07:00-09:00 +play Radio +volume 100").is_ok());
        assert!(Rule::parse_line("any 07:00-09:00 +play Radio +volume 1").is_ok());
    }

    fn on_day(r: &Rule, weekday: u8, minute: u16) -> bool {
        r.matches(&Input { weekday, ..input(&Source::Nothing, minute) })
    }

    #[test]
    fn a_rule_with_days_only_fits_on_those_days() {
        let r = rule("any 07:00-09:00 Morning +days mon,wed");
        assert_eq!(r.days, Some(0b0000_1010));
        assert!(on_day(&r, 1, at(8, 0)) && on_day(&r, 3, at(8, 0)));
        for day in [0, 2, 4, 5, 6] {
            assert!(!on_day(&r, day, at(8, 0)), "day {day}");
        }
        assert!(!on_day(&r, 1, at(9, 30)), "the time still counts");
        let every = rule("any 07:00-09:00 Morning");
        assert!((0..7).all(|d| on_day(&every, d, at(8, 0))), "no days is every day");
    }

    #[test]
    fn a_window_across_midnight_belongs_to_the_day_it_starts_on() {
        let r = rule("any 23:30-01:00 +lead Kitchen +days fri");
        assert!(on_day(&r, 5, at(23, 45)));
        assert!(on_day(&r, 6, at(0, 30)), "Saturday just after midnight is still Friday's window");
        assert!(!on_day(&r, 5, at(0, 30)), "Friday just after midnight is Thursday's");
        assert!(!on_day(&r, 6, at(23, 45)));
        let sunday = rule("any 23:30-01:00 +lead Kitchen +days sat");
        assert!(on_day(&sunday, 0, at(0, 30)), "Sunday after Saturday's window, the week wraps");
    }

    #[test]
    fn days_are_written_and_read_back_the_same_and_said_in_words() {
        for (line, words) in [
            ("any 06:57-08:00 +lead Kitchen +days weekdays", "Mon to Fri"),
            ("any 06:57-08:00 +lead Kitchen +days weekends", "Sat and Sun"),
            ("any 06:57-08:00 +lead Kitchen +days mon,wed,fri", "Mon, Wed and Fri"),
            ("any 06:57-08:00 +lead Kitchen +days daily", "Every day"),
        ] {
            let r = rule(line);
            assert_eq!(r.to_line(), line);
            assert!(r.says().ends_with(&format!(", but only on {words}")), "{}", r.says());
        }
        // in any order with the other endings
        assert_eq!(rule("any 07:00-09:00 Late +days sat +ceiling 30").to_line(), "any 07:00-09:00 Late +ceiling 30 +days sat");
        assert_eq!(rule("any 07:00-09:00 Late +ceiling 30 +days sat").days, Some(1 << 6));
        assert!(rule("any 07:00-09:00 Late").says().find("only on").is_none());
    }

    #[test]
    fn days_that_cannot_be_read_are_said_and_a_rule_with_days_is_not_a_phone_clock_rule() {
        for bad in ["any 07:00-09:00 Late +days", "any 07:00-09:00 Late +days once", "any 07:00-09:00 Late +days funday", "any 07:00-09:00 Late +days mon +days tue", "any 07:00-09:00 +days mon Late"] {
            assert!(Rule::parse_line(bad).is_err(), "{bad}");
        }
        let e = Rule::parse_line("any 07:00-09:00 Late +days").unwrap_err();
        assert!(e.contains("+days needs days after it"), "{e}");
        assert!(crate::domain::clock::is_clock(&rule("any 07:00-09:00 Late")));
        assert!(!crate::domain::clock::is_clock(&rule("any 07:00-09:00 Late +days mon")), "the phone does not know days yet");
    }

    #[test]
    fn the_day_of_the_week_comes_from_the_unix_time_and_the_zone() {
        // 1 January 1970 was a Thursday
        assert_eq!(weekday_of_day(0, 0), 4);
        // 2026-12-09 is a Wednesday (20_796 days after the start)
        assert_eq!(weekday_of_day(20_796 * 86_400 + 3_600, 0), 3);
        // one hour before midnight UTC is already the next day in Amsterdam
        assert_eq!(weekday_of_day(20_796 * 86_400 + 23 * 3_600 + 1_800, 0), 3);
        assert_eq!(weekday_of_day(20_796 * 86_400 + 23 * 3_600 + 1_800, 3_600), 4);
        // before 1970 and west of Greenwich still count right
        assert_eq!(weekday_of_day(0, -3_600), 3);
    }

    #[test]
    fn windows_that_share_a_minute_overlap() {
        let w = |s: &str| Window::parse(s).unwrap();
        assert!(w("06:00-09:00").overlaps(w("08:00-10:00")) && w("08:00-10:00").overlaps(w("06:00-09:00")));
        assert!(!w("06:00-08:00").overlaps(w("08:00-10:00")), "the end does not count");
        assert!(w("22:00-07:00").overlaps(w("06:00-08:00")));
        assert!(w("22:00-07:00").overlaps(w("23:00-23:30")));
        assert!(!w("22:00-07:00").overlaps(w("12:00-13:00")));
    }

    #[test]
    fn a_rule_that_is_switched_off_never_fits_and_reads_back_off() {
        let r = rule("any 07:00-09:00 Late +days mon +off");
        assert!(r.off);
        assert!(!on_day(&r, 1, at(8, 0)));
        assert!(on_day(&Rule { off: false, ..r.clone() }, 1, at(8, 0)));
        assert_eq!(r.to_line(), "any 07:00-09:00 Late +days mon +off");
        assert!(r.says().ends_with("(switched off)"), "{}", r.says());
        assert!(Rule::parse_line("any 07:00-09:00 Late +off +off").is_err());
        assert!(!crate::domain::clock::is_clock(&r));
    }
}
