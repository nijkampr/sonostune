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
}

/// What kind of value a setting takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Level { min: i64, max: i64 },
    Switch,
    Speech,
    /// A fixed volume for when the TV turns on, or off for "use the last one".
    TvVolume,
}

/// Hardware a setting only makes sense with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Needs {
    Nothing,
    Sub,
    Surrounds,
    Height,
    Tv,
    /// Trueplay has been run for this room.
    Tuning,
}

/// Speech enhancement. Sonos stores it as a switch plus a dialog level 1 to 4.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Speech {
    #[default]
    Off,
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
}

impl Setting {
    pub const ALL: [Setting; 13] = [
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
            Setting::Sub | Setting::Surround => Kind::Level { min: -15, max: 15 },
            Setting::Loudness | Setting::Night | Setting::Light | Setting::Lock | Setting::Trueplay => Kind::Switch,
            Setting::Speech => Kind::Speech,
            Setting::TvVolume => Kind::TvVolume,
        }
    }

    pub fn needs(self) -> Needs {
        match self {
            Setting::Sub => Needs::Sub,
            Setting::Surround => Needs::Surrounds,
            Setting::Height => Needs::Height,
            Setting::Night | Setting::Speech | Setting::TvVolume => Needs::Tv,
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
            (Setting::Volume, Value::Level(n)) => n.to_string(),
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

impl Speech {
    pub const ALL: [Speech; 5] = [Speech::Off, Speech::Low, Speech::Medium, Speech::High, Speech::Max];

    pub fn word(self) -> &'static str {
        match self {
            Speech::Off => "off",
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

    /// From the speaker's two values: the switch and the dialog level.
    pub fn from_device(enabled: bool, level: i64) -> Speech {
        match (enabled, level) {
            (false, _) => Speech::Off,
            (true, 1) => Speech::Low,
            (true, 2) => Speech::Medium,
            (true, 4) => Speech::Max,
            (true, _) => Speech::High,
        }
    }

    /// The dialog level to write, or None for off.
    pub fn dialog_level(self) -> Option<i64> {
        match self {
            Speech::Off => None,
            Speech::Low => Some(1),
            Speech::Medium => Some(2),
            Speech::High => Some(3),
            Speech::Max => Some(4),
        }
    }
}

impl Value {
    /// The text form used on the command line and in profile files.
    pub fn text(self) -> String {
        match self {
            Value::Level(n) => n.to_string(),
            Value::On(b) => if b { "on" } else { "off" }.to_string(),
            Value::Speech(s) => s.word().to_string(),
            Value::TvVolume(None) => "off".to_string(),
            Value::TvVolume(Some(n)) => n.to_string(),
        }
    }

    /// The same for a person to read: the words on and off are in their language.
    pub fn shown(self) -> String {
        match self {
            Value::On(b) => msg!("setting-value", value = if b { "on" } else { "off" }),
            Value::Speech(s) => msg!("setting-value", value = s.word()),
            Value::TvVolume(None) => msg!("setting-value", value = "off"),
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
        assert_eq!(Setting::from_key("musicsurround"), None);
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
            assert_eq!(Speech::parse(s.word()), Some(s));
        }
        let e = Setting::Speech.parse("loud").unwrap_err();
        assert!(e.contains("off | low"), "a bad speech level explains itself: {e}");
    }

    #[test]
    fn tv_volume_is_a_number_or_off() {
        assert_eq!(Setting::TvVolume.parse("off"), Ok(Value::TvVolume(None)));
        assert_eq!(Setting::TvVolume.parse("130"), Ok(Value::TvVolume(Some(100))));
        assert!(Setting::TvVolume.parse("loud").is_err());
    }

    #[test]
    fn describe_reads_like_a_desk() {
        assert_eq!(Setting::Sub.describe(Value::Level(4)), "sub -> +4");
        assert_eq!(Setting::Bass.describe(Value::Level(-2)), "bass -> -2");
        assert_eq!(Setting::Volume.describe(Value::Level(30)), "volume -> 30");
        assert_eq!(Setting::Speech.describe(Value::Speech(Speech::High)), "speech enhancement -> high");
        assert_eq!(Setting::Night.describe(Value::On(true)), "night sound -> on");
    }
}
