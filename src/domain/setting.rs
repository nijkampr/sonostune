//! The settings a Sonos speaker has, in one catalogue: the word you type, the
//! range, and the hardware each one needs. Clamping, the command-line help,
//! the sliders and what gets hidden all read from here.

use crate::i18n::msg;

/// One setting on the speaker.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Setting {
    Volume,
    Bass,
    Treble,
    Loudness,
    Sub,
    Surround,
    Height,
    Night,
    Speech,
    Light,
    Lock,
    Trueplay,
    TvVolume,
    /// The surround speakers on or off.
    SurroundsOn,
    /// Surround for music: ambient (quiet, at the back) or full.
    MusicMode,
    /// The surround level for music, apart from `Surround` (TV).
    MusicSurround,
    /// TV dialog sync: a delay of 0 to 5 added to the sound from the TV.
    AudioDelay,
    /// The frequency below which a Sonos Amp sends sound to the sub, in Hz.
    Crossover,
    /// How far the left rear speaker is from where you sit: one of three steps.
    LeftRearDistance,
    /// The same for the right rear speaker.
    RightRearDistance,
}

/// What kind of value a setting takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Level { min: i64, max: i64 },
    Switch,
    Speech,
    /// A fixed volume for when the TV turns on, or off for "use the last one".
    TvVolume,
    /// Surround for music: ambient or full.
    MusicMode,
    /// How far a rear speaker is from where you sit: far, middle or near.
    Distance,
}

/// Hardware a setting only makes sense with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Needs {
    Nothing,
    Sub,
    Surrounds,
    Height,
    Tv,
    /// A Sonos Amp.
    Amp,
    /// Trueplay has been run for this room.
    Tuning,
}

/// Speech enhancement. Sonos stores it as a switch plus a dialog level 1 to 4, and the level stays when the switch
/// is off. `Off` is off with no level to keep. `OffAt` is off with the level that is still in the speaker, so
/// an undo can put it back (the person who switches speech on in the Sonos app later gets that level).
/// Two offs are equal whatever level they keep: the level is memory, not a setting anyone hears.
#[derive(Clone, Copy, Debug, Default, Eq)]
pub enum Speech {
    #[default]
    Off,
    /// Off, with this dialog level (1 to 4) kept in the speaker.
    OffAt(u8),
    Low,
    Medium,
    High,
    Max,
}

/// A typed value for a setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    Level(i64),
    On(bool),
    Speech(Speech),
    TvVolume(Option<i64>),
    MusicMode(MusicMode),
    Distance(Distance),
}

/// How far a rear speaker is from where you sit, the three steps of "Surround distance" in the Sonos app. It is a
/// step, not a time: how much delay a step adds is not known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Distance {
    /// More than 3 m (10 ft).
    Far,
    /// 0.6 to 3 m (2 to 10 ft).
    Middle,
    /// Less than 0.6 m (2 ft).
    Near,
}

/// How the surround speakers play music: quietly at the back, or as loud as the front.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MusicMode {
    Ambient,
    Full,
}

impl Setting {
    pub const ALL: [Setting; 20] = [
        Setting::Volume,
        Setting::Bass,
        Setting::Treble,
        Setting::Loudness,
        Setting::Sub,
        Setting::Surround,
        Setting::Height,
        Setting::Night,
        Setting::Speech,
        Setting::Light,
        Setting::Lock,
        Setting::Trueplay,
        Setting::TvVolume,
        Setting::SurroundsOn,
        Setting::MusicMode,
        Setting::MusicSurround,
        Setting::AudioDelay,
        Setting::Crossover,
        Setting::LeftRearDistance,
        Setting::RightRearDistance,
    ];

    /// The word used on the command line and in profile files.
    pub fn key(self) -> &'static str {
        match self {
            Setting::Volume => "vol",
            Setting::Bass => "bass",
            Setting::Treble => "treble",
            Setting::Loudness => "loudness",
            Setting::Sub => "sub",
            Setting::Surround => "surround",
            Setting::Height => "height",
            Setting::Night => "night",
            Setting::Speech => "speech",
            Setting::Light => "light",
            Setting::Lock => "lock",
            Setting::Trueplay => "trueplay",
            Setting::TvVolume => "tvvol",
            Setting::SurroundsOn => "surrounds",
            Setting::MusicMode => "musicmode",
            Setting::MusicSurround => "musicsurround",
            Setting::AudioDelay => "delay",
            Setting::Crossover => "crossover",
            Setting::LeftRearDistance => "leftrear",
            Setting::RightRearDistance => "rightrear",
        }
    }

    /// The name people say.
    pub fn name(self) -> String {
        msg!("setting-name", setting = self.key())
    }

    pub fn kind(self) -> Kind {
        match self {
            Setting::Volume => Kind::Level { min: 0, max: 100 },
            Setting::Bass | Setting::Treble | Setting::Height => Kind::Level { min: -10, max: 10 },
            Setting::Sub | Setting::Surround | Setting::MusicSurround => Kind::Level { min: -15, max: 15 },
            Setting::AudioDelay => Kind::Level { min: 0, max: 5 },
            Setting::Crossover => Kind::Level { min: 50, max: 110 },
            Setting::Loudness | Setting::Night | Setting::Light | Setting::Lock | Setting::Trueplay | Setting::SurroundsOn => Kind::Switch,
            Setting::MusicMode => Kind::MusicMode,
            Setting::LeftRearDistance | Setting::RightRearDistance => Kind::Distance,
            Setting::Speech => Kind::Speech,
            Setting::TvVolume => Kind::TvVolume,
        }
    }

    /// A setting only some speakers have, believed only when the speaker gave a value inside the range.
    /// Without a read of the speaker it is never written.
    pub fn is_extra(self) -> bool {
        matches!(self, Setting::SurroundsOn | Setting::MusicMode | Setting::MusicSurround | Setting::AudioDelay | Setting::Crossover | Setting::LeftRearDistance | Setting::RightRearDistance)
    }

    /// Is `n` a number this setting can really have? A speaker may answer a call and still say something else.
    pub fn in_range(self, n: i64) -> bool {
        match self.kind() {
            Kind::Level { min, max } => (min..=max).contains(&n),
            Kind::MusicMode => MusicMode::from_device(n).is_some(),
            Kind::Distance => Distance::from_device(n).is_some(),
            Kind::Switch => n == 0 || n == 1,
            _ => true,
        }
    }

    pub fn needs(self) -> Needs {
        match self {
            Setting::Sub => Needs::Sub,
            Setting::Surround | Setting::SurroundsOn | Setting::MusicMode | Setting::MusicSurround | Setting::LeftRearDistance | Setting::RightRearDistance => Needs::Surrounds,
            Setting::Height => Needs::Height,
            Setting::Night | Setting::Speech | Setting::TvVolume | Setting::AudioDelay => Needs::Tv,
            Setting::Crossover => Needs::Amp,
            Setting::Trueplay => Needs::Tuning,
            _ => Needs::Nothing,
        }
    }

    pub fn from_key(key: &str) -> Option<Setting> {
        let k = key.trim().to_lowercase();
        Setting::ALL.into_iter().find(|s| s.key() == k).or(match k.as_str() {
            "volume" => Some(Setting::Volume),
            "led" => Some(Setting::Light),
            _ => None,
        })
    }

    /// Like `parse`, for our own files: a speech value may also say the level kept while off (`off:4`).
    pub fn parse_kept(self, raw: &str) -> Result<Value, String> {
        match (self.kind(), Speech::parse_kept(raw.trim().to_lowercase().as_str())) {
            (Kind::Speech, Some(s)) => Ok(Value::Speech(s)),
            _ => self.parse(raw),
        }
    }

    /// Read a value for this setting. Numbers outside the range are pulled
    /// into it; anything that isn't a number or a known word is refused,
    /// never read as 0 (`vol loud` must not mute the room).
    pub fn parse(self, raw: &str) -> Result<Value, String> {
        let t = raw.trim().to_lowercase();
        match self.kind() {
            Kind::Level { min, max } => t
                .parse::<i64>()
                .map(|v| Value::Level(v.clamp(min, max)))
                .map_err(|_| msg!("setting-level-bad", name = self.name(), min = min, max = max, raw = raw)),
            Kind::Switch => switch(&t).map(Value::On).ok_or_else(|| msg!("setting-switch-bad", name = self.name(), raw = raw)),
            Kind::Speech => Speech::parse(&t)
                .map(Value::Speech)
                .ok_or_else(|| msg!("setting-speech-bad", raw = raw)),
            Kind::MusicMode => MusicMode::parse(&t).map(Value::MusicMode).ok_or_else(|| msg!("setting-mode-bad", raw = raw)),
            Kind::Distance => Distance::parse(&t).map(Value::Distance).ok_or_else(|| msg!("setting-distance-bad", name = self.name(), raw = raw)),
            Kind::TvVolume => match t.as_str() {
                "off" | "variable" | "none" => Ok(Value::TvVolume(None)),
                _ => t
                    .parse::<i64>()
                    .map(|v| Value::TvVolume(Some(v.clamp(0, 100))))
                    .map_err(|_| msg!("setting-tvvolume-bad", raw = raw)),
            },
        }
    }

    /// A one-line report of a change: `sub -> +4`.
    pub fn describe(self, v: Value) -> String {
        msg!("setting-describe", name = self.name(), value = self.shown(v))
    }

    /// A value for a person to read: a level of a setting other than the volume has its sign (+4).
    pub fn shown(self, v: Value) -> String {
        match (self, v) {
            (Setting::Volume | Setting::AudioDelay | Setting::Crossover, Value::Level(n)) => n.to_string(),
            (_, Value::Level(n)) => format!("{n:+}"),
            (_, other) => other.shown(),
        }
    }

    /// "sub to +4": for a list of what to set by hand.
    pub fn set_to(self, v: Value) -> String {
        msg!("setting-set-to", name = self.name(), value = self.shown(v))
    }

    /// The sentence for when a speaker lacks the hardware for this setting.
    pub fn missing_hardware(self) -> Option<String> {
        let why = match self.needs() {
            Needs::Nothing => return None,
            Needs::Sub => msg!("setting-needs-sub"),
            Needs::Surrounds => msg!("setting-needs-surrounds"),
            Needs::Height => msg!("setting-needs-height"),
            Needs::Tv => msg!("setting-needs-tv"),
            Needs::Amp => msg!("setting-needs-amp"),
            Needs::Tuning => not_tuned(),
        };
        Some(why)
    }
}

fn switch(t: &str) -> Option<bool> {
    match t {
        "on" | "1" | "true" | "yes" => Some(true),
        "off" | "0" | "false" | "no" => Some(false),
        _ => None,
    }
}

impl PartialEq for Speech {
    fn eq(&self, other: &Speech) -> bool {
        std::mem::discriminant(&self.plain()) == std::mem::discriminant(&other.plain())
    }
}

impl Speech {
    pub const ALL: [Speech; 5] = [Speech::Off, Speech::Low, Speech::Medium, Speech::High, Speech::Max];

    /// Without the kept level: what a saved profile or a shared one says.
    pub fn plain(self) -> Speech {
        match self {
            Speech::OffAt(_) => Speech::Off,
            other => other,
        }
    }

    /// The level kept in the speaker while it is off.
    pub fn kept_level(self) -> Option<u8> {
        match self {
            Speech::OffAt(n) => Some(n),
            _ => None,
        }
    }

    /// Both off, and each keeping a different level.
    pub fn keeps_other_level(self, other: Speech) -> bool {
        matches!((self.kept_level(), other.kept_level()), (Some(a), Some(b)) if a != b)
    }

    /// The dialog level the speaker holds, on or off.
    pub fn held_level(self) -> Option<u8> {
        self.dialog_level().map(|n| n as u8).or(self.kept_level())
    }

    /// What the speaker holds after `new` is written over `self`: switching off keeps the level it had, as the speaker does.
    pub fn after_write(self, new: Speech) -> Speech {
        match (new, self.held_level()) {
            (Speech::Off, Some(n)) => Speech::OffAt(n),
            (new, _) => new,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Speech::Off | Speech::OffAt(_) => "off",
            Speech::Low => "low",
            Speech::Medium => "med",
            Speech::High => "high",
            Speech::Max => "max",
        }
    }

    pub fn parse(t: &str) -> Option<Speech> {
        Some(match t {
            "off" | "0" => Speech::Off,
            "low" | "1" => Speech::Low,
            "med" | "medium" | "2" => Speech::Medium,
            "high" | "on" | "3" => Speech::High,
            "max" | "4" => Speech::Max,
            _ => return None,
        })
    }

    /// The same, and the form our own files keep (the undo step, the notes and a backup): `off:4` is off with the level
    /// still in the speaker. Never for what a person types or a profile holds.
    pub fn parse_kept(t: &str) -> Option<Speech> {
        match t.strip_prefix("off:") {
            Some(n) => n.parse::<u8>().ok().filter(|n| (1..=4).contains(n)).map(Speech::OffAt),
            None => Speech::parse(t),
        }
    }

    /// From the speaker's two values: the switch and the dialog level.
    pub fn from_device(enabled: bool, level: i64) -> Speech {
        match (enabled, level) {
            (false, 1..=4) => Speech::OffAt(level as u8),
            (false, _) => Speech::Off,
            (true, 1) => Speech::Low,
            (true, 2) => Speech::Medium,
            (true, 4) => Speech::Max,
            (true, _) => Speech::High,
        }
    }

    /// The dialog level to write for a speech that is on, or None for off.
    pub fn dialog_level(self) -> Option<i64> {
        match self {
            Speech::Off | Speech::OffAt(_) => None,
            Speech::Low => Some(1),
            Speech::Medium => Some(2),
            Speech::High => Some(3),
            Speech::Max => Some(4),
        }
    }
}

impl MusicMode {
    pub const ALL: [MusicMode; 2] = [MusicMode::Ambient, MusicMode::Full];

    pub fn word(self) -> &'static str {
        match self {
            MusicMode::Ambient => "ambient",
            MusicMode::Full => "full",
        }
    }

    pub fn parse(t: &str) -> Option<MusicMode> {
        match t {
            "ambient" | "0" => Some(MusicMode::Ambient),
            "full" | "1" => Some(MusicMode::Full),
            _ => None,
        }
    }

    /// From the speaker's number: 0 is ambient, 1 is full. Anything else is not something we know how to show.
    pub fn from_device(n: i64) -> Option<MusicMode> {
        match n {
            0 => Some(MusicMode::Ambient),
            1 => Some(MusicMode::Full),
            _ => None,
        }
    }

    /// The number to write.
    pub fn device(self) -> i64 {
        self as i64
    }
}

impl Distance {
    pub const ALL: [Distance; 3] = [Distance::Far, Distance::Middle, Distance::Near];

    /// The word typed on the command line and kept in files.
    pub fn word(self) -> &'static str {
        match self {
            Distance::Far => "far",
            Distance::Middle => "middle",
            Distance::Near => "near",
        }
    }

    /// The word, or the speaker's own number.
    pub fn parse(t: &str) -> Option<Distance> {
        match t {
            "far" | "0" => Some(Distance::Far),
            "middle" | "1" => Some(Distance::Middle),
            "near" | "2" => Some(Distance::Near),
            _ => None,
        }
    }

    /// From the speaker's number: 0 is far, 1 is middle, 2 is near. Anything else is not something we know, and is
    /// never pulled to the nearest step.
    pub fn from_device(n: i64) -> Option<Distance> {
        match n {
            0 => Some(Distance::Far),
            1 => Some(Distance::Middle),
            2 => Some(Distance::Near),
            _ => None,
        }
    }

    /// The number to write: only ever 0, 1 or 2.
    pub fn device(self) -> i64 {
        self as i64
    }
}

impl Value {
    /// Speech is off in both, and the speaker keeps another level than `was` had.
    pub fn level_differs(self, was: Value) -> bool {
        matches!((self, was), (Value::Speech(a), Value::Speech(b)) if a.keeps_other_level(b))
    }

    /// The level that speech enhancement keeps while off is the one sonostune left there: it wrote `wrote` over `was`,
    /// and the speaker (this one, `self`) is off at another level than `was` had, so the switch went off and the level
    /// did not follow. Put back like any other change of ours. Off at some other level is the person's, and left alone.
    /// What cannot be told apart: a person who switches off at exactly the level the rule wrote.
    pub fn level_left_behind(self, was: Value, wrote: Value) -> bool {
        match (self, was, wrote) {
            (Value::Speech(now), Value::Speech(was), Value::Speech(wrote)) if now.keeps_other_level(was) => now.kept_level() == was.after_write(wrote).held_level(),
            _ => false,
        }
    }

    /// Without a speech level kept while off: what a profile holds.
    pub fn plain(self) -> Value {
        match self {
            Value::Speech(s) => Value::Speech(s.plain()),
            other => other,
        }
    }

    /// The text form used on the command line and in profile files. Speech that is off says `off`, whatever level the
    /// speaker keeps: that level is for `kept_text`.
    pub fn text(self) -> String {
        match self {
            Value::Level(n) => n.to_string(),
            Value::On(b) => if b { "on" } else { "off" }.to_string(),
            Value::Speech(s) => s.word().to_string(),
            Value::TvVolume(None) => "off".to_string(),
            Value::TvVolume(Some(n)) => n.to_string(),
            Value::MusicMode(m) => m.word().to_string(),
            Value::Distance(d) => d.word().to_string(),
        }
    }

    /// The form our own files keep (the undo step, the notes and a backup of a room): the same as `text`, and for speech
    /// that is off the level the speaker keeps, `off:4`. Read back with `Setting::parse_kept`. Nothing a person, a script
    /// or another program sees comes from here.
    pub fn kept_text(self) -> String {
        match self {
            Value::Speech(Speech::OffAt(n)) => format!("off:{n}"),
            other => other.text(),
        }
    }

    /// The same for a person to read: the words on and off are in their language.
    pub fn shown(self) -> String {
        match self {
            Value::On(b) => msg!("setting-value", value = if b { "on" } else { "off" }),
            Value::Speech(s) => msg!("setting-value", value = s.word()),
            Value::TvVolume(None) => msg!("setting-value", value = "off"),
            Value::MusicMode(m) => msg!("setting-value", value = m.word()),
            Value::Distance(d) => msg!("setting-value", value = d.word()),
            other => other.text(),
        }
    }
}

/// What we say when a room has never been tuned.
pub fn not_tuned() -> String {
    msg!("setting-not-tuned")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_has_a_unique_key_that_round_trips() {
        for s in Setting::ALL {
            assert_eq!(Setting::from_key(s.key()), Some(s));
            assert_eq!(Setting::ALL.iter().filter(|o| o.key() == s.key()).count(), 1);
        }
        assert_eq!(Setting::from_key(" Volume "), Some(Setting::Volume));
        assert_eq!(Setting::from_key("led"), Some(Setting::Light));
        assert_eq!(Setting::from_key("musicsurround"), Some(Setting::MusicSurround));
        assert_eq!(Setting::from_key("subpolarity"), None, "the speaker has SubPolarity (0 and 1), but its effect is not measured yet, so there is no setting for it");
        assert_eq!(Setting::from_key("reardelay"), None);
    }

    #[test]
    fn levels_clamp_into_range_and_garbage_is_refused() {
        assert_eq!(Setting::Sub.parse("99"), Ok(Value::Level(15)));
        assert_eq!(Setting::Volume.parse("150"), Ok(Value::Level(100)));
        assert_eq!(Setting::Bass.parse(" -4 "), Ok(Value::Level(-4)));
        assert_eq!(Setting::Height.parse("-30"), Ok(Value::Level(-10)));
        let e = Setting::Volume.parse("loud").unwrap_err();
        assert!(e.contains("number") && e.contains("0 to 100"), "{e}");
        assert!(Setting::Sub.parse("").is_err());
    }

    #[test]
    fn switches_take_on_off_words_and_nothing_else() {
        assert_eq!(Setting::Night.parse("ON"), Ok(Value::On(true)));
        assert_eq!(Setting::Loudness.parse("0"), Ok(Value::On(false)));
        assert!(Setting::Loudness.parse("banana").is_err(), "a typo must not quietly switch it off");
    }

    #[test]
    fn speech_levels_round_trip_through_the_device_values() {
        for s in Speech::ALL {
            let (on, lvl) = (s.dialog_level().is_some(), s.dialog_level().unwrap_or(0));
            assert_eq!(Speech::from_device(on, lvl), s);
            assert_eq!(Speech::from_device(on, lvl).dialog_level(), s.dialog_level());
            assert_eq!(Speech::parse(s.word()), Some(s));
        }
        let e = Setting::Speech.parse("loud").unwrap_err();
        assert!(e.contains("off | low"), "a bad speech level explains itself: {e}");
    }

    #[test]
    fn the_level_kept_while_speech_is_off_is_read_written_and_compared_as_off() {
        // == ignores the kept level, so the level is looked at on its own
        assert_eq!(Speech::from_device(false, 4).kept_level(), Some(4));
        assert_eq!(Speech::from_device(false, 1).kept_level(), Some(1));
        assert_eq!(Speech::from_device(false, 0).kept_level(), None, "a speaker without a dialog level keeps none");
        assert_eq!(Speech::from_device(false, 9).kept_level(), None, "a level outside 1 to 4 is not kept");
        assert_eq!(Speech::from_device(true, 4).kept_level(), None, "on keeps nothing: the level is the setting");
        // still off to everything that only asks if it is on, and still the same word
        assert_eq!(Speech::OffAt(4), Speech::Off);
        assert_ne!(Speech::OffAt(4), Speech::High);
        assert_eq!(Speech::OffAt(4).word(), "off");
        assert_eq!(Speech::OffAt(4).dialog_level(), None);
        assert_eq!((Speech::OffAt(4).kept_level(), Speech::Off.kept_level(), Speech::Max.kept_level()), (Some(4), None, None));
        // the text kept in files round-trips, and a file from before the level still reads as plain off
        let v = Value::Speech(Speech::OffAt(4));
        assert_eq!(v.text(), "off", "the text a person or a script sees never has the level");
        assert_eq!(v.kept_text(), "off:4", "our own files do");
        assert_eq!(Value::Speech(Speech::Off).kept_text(), "off");
        assert_eq!(Value::Speech(Speech::High).kept_text(), "high");
        assert_eq!(Setting::Speech.parse("off").map(|v| v.text()), Ok("off".to_string()));
        // "off:4" is for our own files: what a person types or a profile holds is refused with the usual message
        for raw in ["off:4", "off:0", "off:5"] {
            assert!(Speech::parse(raw).is_none(), "{raw}");
            let e = Setting::Speech.parse(raw).unwrap_err();
            assert!(e.contains("off | low"), "{raw}: {e}");
        }
        assert_eq!(v.plain().text(), "off");
        assert_eq!(Value::Speech(Speech::Max).plain().text(), "max");
        assert_eq!(v.shown(), Value::Speech(Speech::Off).shown(), "a person reads the same word");
    }

    #[test]
    fn our_own_files_may_keep_the_level_that_stays_while_speech_is_off() {
        assert_eq!(Setting::Speech.parse_kept("off:4").map(|v| v.kept_text()), Ok("off:4".to_string()));
        assert_eq!(Setting::Speech.parse_kept(" OFF:2 ").map(|v| v.kept_text()), Ok("off:2".to_string()));
        assert_eq!(Setting::Speech.parse_kept("off").map(|v| v.text()), Ok("off".to_string()), "an older file");
        assert_eq!(Setting::Speech.parse_kept("high").map(|v| v.text()), Ok("high".to_string()));
        for bad in ["off:0", "off:5", "off:", "off:x", "off:-1", "high:3"] {
            assert!(Setting::Speech.parse_kept(bad).is_err(), "{bad}");
        }
        assert!(Setting::Sub.parse_kept("off:4").is_err(), "only speech takes it");
        assert_eq!(Setting::Sub.parse_kept("3"), Ok(Value::Level(3)));
    }

    #[test]
    fn only_the_level_sonostune_wrote_is_left_behind() {
        let v = |s| Value::Speech(s);
        // the rule wrote high (level 3) over off at 4, and the speaker is off at 3: the level did not follow the switch
        assert!(v(Speech::OffAt(3)).level_left_behind(v(Speech::OffAt(4)), v(Speech::High)));
        // off at another level than the one written is the person's
        assert!(!v(Speech::OffAt(2)).level_left_behind(v(Speech::OffAt(4)), v(Speech::High)));
        // a rule that wrote off leaves the level where it was, so any other level is the person's
        assert!(!v(Speech::OffAt(2)).level_left_behind(v(Speech::OffAt(4)), v(Speech::Off)));
        assert!(!v(Speech::OffAt(3)).level_left_behind(v(Speech::OffAt(4)), v(Speech::Off)));
        assert!(v(Speech::OffAt(2)).level_differs(v(Speech::OffAt(4))));
        // nothing to put back: the same level, no level before, or not off
        assert!(!v(Speech::OffAt(4)).level_left_behind(v(Speech::OffAt(4)), v(Speech::High)));
        assert!(!v(Speech::OffAt(3)).level_left_behind(v(Speech::Off), v(Speech::High)), "no level to put back");
        assert!(!v(Speech::High).level_left_behind(v(Speech::OffAt(4)), v(Speech::High)));
        assert!(!Value::Level(3).level_left_behind(Value::Level(4), Value::Level(3)));
        // the one case that cannot be told apart: they switch off at exactly the level the rule wrote
        assert!(v(Speech::OffAt(3)).level_left_behind(v(Speech::OffAt(4)), v(Speech::High)));
    }

    #[test]
    fn switching_speech_off_keeps_the_level_the_speaker_had() {
        assert_eq!(Speech::Max.after_write(Speech::Off).kept_level(), Some(4));
        assert_eq!(Speech::OffAt(2).after_write(Speech::Off).kept_level(), Some(2));
        assert_eq!(Speech::Off.after_write(Speech::Off).kept_level(), None);
        assert_eq!(Speech::Max.after_write(Speech::OffAt(1)).kept_level(), Some(1));
        assert_eq!(Speech::OffAt(2).after_write(Speech::Low).kept_level(), None);
        assert_eq!(Speech::OffAt(2).after_write(Speech::Low).dialog_level(), Some(1));
    }

    #[test]
    fn tv_volume_is_a_number_or_off() {
        assert_eq!(Setting::TvVolume.parse("off"), Ok(Value::TvVolume(None)));
        assert_eq!(Setting::TvVolume.parse("130"), Ok(Value::TvVolume(Some(100))));
        assert!(Setting::TvVolume.parse("loud").is_err());
    }

    #[test]
    fn the_home_theatre_ranges_are_the_ones_sonos_allows() {
        // SoCo (core.py): music surround -15..15, audio delay 0..5, sub crossover 50..110 (an Amp only)
        assert_eq!(Setting::MusicSurround.parse("-99"), Ok(Value::Level(-15)));
        assert_eq!(Setting::MusicSurround.parse("99"), Ok(Value::Level(15)));
        assert_eq!(Setting::AudioDelay.parse("-1"), Ok(Value::Level(0)));
        assert_eq!(Setting::AudioDelay.parse("6"), Ok(Value::Level(5)));
        assert_eq!(Setting::Crossover.parse("49"), Ok(Value::Level(50)));
        assert_eq!(Setting::Crossover.parse("111"), Ok(Value::Level(110)));
        assert_eq!(Setting::Crossover.parse("80"), Ok(Value::Level(80)));
        assert_eq!(Setting::SurroundsOn.parse("off"), Ok(Value::On(false)));
        assert!(Setting::SurroundsOn.parse("ambient").is_err());
        assert!(Setting::Crossover.parse("low").is_err(), "a word is never read as a frequency");
        assert_eq!(Setting::Crossover.needs(), Needs::Amp);
        assert_eq!(Setting::AudioDelay.needs(), Needs::Tv);
        for s in [Setting::SurroundsOn, Setting::MusicMode, Setting::MusicSurround] {
            assert_eq!(s.needs(), Needs::Surrounds);
        }
    }

    #[test]
    fn music_mode_is_ambient_or_full_and_nothing_else() {
        assert_eq!(Setting::MusicMode.parse(" Ambient "), Ok(Value::MusicMode(MusicMode::Ambient)));
        assert_eq!(Setting::MusicMode.parse("full"), Ok(Value::MusicMode(MusicMode::Full)));
        let e = Setting::MusicMode.parse("loud").unwrap_err();
        assert!(e.contains("ambient or full") && e.contains("loud"), "{e}");
        for m in MusicMode::ALL {
            assert_eq!(MusicMode::from_device(m.device()), Some(m));
            assert_eq!(Setting::MusicMode.parse(&Value::MusicMode(m).text()), Ok(Value::MusicMode(m)));
        }
        assert_eq!(MusicMode::from_device(2), None);
        assert_eq!(MusicMode::from_device(-1), None);
    }

    #[test]
    fn a_distance_is_far_middle_or_near_and_nothing_else() {
        for (word, number, d) in [("far", 0, Distance::Far), ("middle", 1, Distance::Middle), ("near", 2, Distance::Near)] {
            for s in [Setting::LeftRearDistance, Setting::RightRearDistance] {
                assert_eq!(s.parse(&format!(" {} ", word.to_uppercase())), Ok(Value::Distance(d)));
                assert_eq!(s.parse(&number.to_string()), Ok(Value::Distance(d)), "the speaker's own number is read too");
                assert_eq!(s.parse(&Value::Distance(d).text()), Ok(Value::Distance(d)));
            }
            assert_eq!(Distance::from_device(number), Some(d));
            assert_eq!(d.device(), number);
        }
        // never pulled to the nearest step: a number or a word outside the three is refused, with the words that work
        for bad in ["3", "-1", "9", "close", "1.5", "", "on"] {
            let e = Setting::LeftRearDistance.parse(bad).unwrap_err();
            assert!(e.contains("far") && e.contains("middle") && e.contains("near") && e.contains("left rear distance"), "{bad:?}: {e}");
        }
        assert_eq!((Distance::from_device(3), Distance::from_device(-1), Distance::from_device(i64::MAX)), (None, None, None));
        assert!((0..=2).all(|n| Setting::LeftRearDistance.in_range(n)) && !Setting::RightRearDistance.in_range(3) && !Setting::RightRearDistance.in_range(-1));
    }

    #[test]
    fn the_rear_distances_are_two_extra_settings_for_a_room_with_surrounds() {
        for s in [Setting::LeftRearDistance, Setting::RightRearDistance] {
            assert!(s.is_extra());
            assert_eq!(s.needs(), Needs::Surrounds);
            assert_eq!(Setting::from_key(s.key()), Some(s));
        }
        assert_eq!((Setting::LeftRearDistance.key(), Setting::RightRearDistance.key()), ("leftrear", "rightrear"));
        assert_eq!(Setting::LeftRearDistance.describe(Value::Distance(Distance::Far)), "left rear distance -> more than 3 m");
        assert_eq!(Value::Distance(Distance::Middle).shown(), "0.6 to 3 m");
        assert_eq!(Value::Distance(Distance::Near).shown(), "less than 0.6 m");
    }

    #[test]
    fn a_number_from_the_speaker_counts_only_inside_the_range() {
        assert!(Setting::AudioDelay.in_range(0) && Setting::AudioDelay.in_range(5));
        assert!(!Setting::AudioDelay.in_range(6) && !Setting::AudioDelay.in_range(-1));
        assert!(Setting::Crossover.in_range(50) && Setting::Crossover.in_range(110));
        assert!(!Setting::Crossover.in_range(0) && !Setting::Crossover.in_range(111));
        assert!(Setting::MusicSurround.in_range(-15) && !Setting::MusicSurround.in_range(16));
        assert!(Setting::SurroundsOn.in_range(1) && !Setting::SurroundsOn.in_range(2));
        assert!(Setting::MusicMode.in_range(0) && !Setting::MusicMode.in_range(5));
    }

    #[test]
    fn describe_reads_like_a_desk() {
        assert_eq!(Setting::MusicSurround.describe(Value::Level(-3)), "music surround level -> -3");
        assert_eq!(Setting::AudioDelay.describe(Value::Level(2)), "TV delay -> 2", "a delay has no plus sign");
        assert_eq!(Setting::Crossover.describe(Value::Level(80)), "sub crossover (Hz) -> 80");
        assert_eq!(Setting::MusicMode.describe(Value::MusicMode(MusicMode::Full)), "music at the back -> full");
        assert_eq!(Setting::SurroundsOn.describe(Value::On(false)), "surround speakers -> off");
        assert_eq!(Setting::Sub.describe(Value::Level(4)), "sub -> +4");
        assert_eq!(Setting::Bass.describe(Value::Level(-2)), "bass -> -2");
        assert_eq!(Setting::Volume.describe(Value::Level(30)), "volume -> 30");
        assert_eq!(Setting::Speech.describe(Value::Speech(Speech::High)), "speech enhancement -> high");
        assert_eq!(Setting::Night.describe(Value::On(true)), "night sound -> on");
    }
}
