//! What a measurement switches: one setting and the two values it is measured at. The noise plays
//! once with the setting at the second value and once at the first, over and over, and the result
//! is the difference. For Trueplay that is off and on. No I/O in here.

use super::{Kind, Setting, State, Trueplay, Value};
use crate::i18n::{list_comma, msg};

/// A setting and the two values it is measured at. The first is the baseline, the second is what the
/// result shows the effect of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub setting: Setting,
    pub first: Value,
    pub second: Value,
}

/// Can a measurement switch this setting? Any level or switch, except the ones that change nothing a
/// microphone can hear (the status light, the touch lock, the TV delay, which moves the sound in time and does
/// not change what it sounds like) and the volume, which the noise sets itself. Music mode is a choice between two
/// words, not a switch or a level, so a measurement can't switch it. A setting added later with a level or a
/// switch is measurable without a change here; the Amp's crossover is refused on a speaker that is not an Amp.
pub fn measurable(s: Setting) -> bool {
    match s.kind() {
        Kind::Level { .. } | Kind::Switch => !matches!(s, Setting::Volume | Setting::Light | Setting::Lock | Setting::AudioDelay),
        _ => false,
    }
}

/// The settings a measurement can switch, in the order of the catalogue.
pub fn measurable_settings() -> Vec<Setting> {
    Setting::ALL.into_iter().filter(|&s| measurable(s)).collect()
}

/// Two numbers that make a fair example for a level: 0 and 4, pulled into its range.
fn example(min: i64, max: i64) -> String {
    format!("{},{}", 0.clamp(min, max), 4.clamp(min, max))
}

impl Change {
    /// What a measurement switches when nothing else is asked: Trueplay, off then on.
    pub fn trueplay() -> Change {
        Change { setting: Setting::Trueplay, first: Value::On(false), second: Value::On(true) }
    }

    pub fn is_trueplay(&self) -> bool {
        self.setting == Setting::Trueplay
    }

    /// The setting a person named, with the two values they gave (none for a switch, two numbers for a level).
    /// Refused here, before the speaker is asked anything, with what to type instead.
    pub fn parse(setting: Setting, values: Option<&str>) -> Result<Change, String> {
        let name = setting.name();
        let list = measurable_settings().iter().map(|s| s.key().to_string()).collect::<Vec<_>>();
        match setting.kind() {
            _ if !measurable(setting) => Err(msg!("measure-not-measurable", name = name, list = list_comma(&list))),
            Kind::Switch => match values {
                Some(_) => Err(msg!("measure-values-for-switch", name = name)),
                None => Ok(Change { setting, first: Value::On(false), second: Value::On(true) }),
            },
            Kind::Level { min, max } => {
                let example = example(min, max);
                let Some(raw) = values else { return Err(msg!("measure-values-needed", name = name, min = min, max = max, example = example)) };
                let numbers: Vec<Option<i64>> = raw.split(',').map(|t| t.trim().parse::<i64>().ok()).collect();
                match numbers[..] {
                    [Some(a), Some(b)] => Change::levels(setting, a, b),
                    _ => Err(msg!("measure-values-two", raw = raw, example = example)),
                }
            }
            _ => Err(msg!("measure-not-measurable", name = name, list = list_comma(&list))),
        }
    }

    /// Two levels of a setting, checked against its range.
    pub fn levels(setting: Setting, first: i64, second: i64) -> Result<Change, String> {
        let c = Change { setting, first: Value::Level(first), second: Value::Level(second) };
        match c.problem() {
            Some(why) => Err(why),
            None => Ok(c),
        }
    }

    /// Why these values can't be measured, whatever the speaker is: not a setting we switch, a value
    /// outside the range (never pulled into it), or two values that are the same.
    pub fn problem(&self) -> Option<String> {
        let name = self.setting.name();
        if !measurable(self.setting) {
            let list = measurable_settings().iter().map(|s| s.key().to_string()).collect::<Vec<_>>();
            return Some(msg!("measure-not-measurable", name = name, list = list_comma(&list)));
        }
        let kind_ok = match (self.setting.kind(), self.first, self.second) {
            (Kind::Switch, Value::On(_), Value::On(_)) => true,
            (Kind::Level { min, max }, Value::Level(a), Value::Level(b)) => {
                if let Some(out) = [a, b].into_iter().find(|v| !(min..=max).contains(v)) {
                    return Some(msg!("measure-value-range", name = name, value = out, min = min, max = max));
                }
                true
            }
            _ => false,
        };
        if !kind_ok {
            // a value of another kind than the setting takes: only a hand-edited note gets here
            return Some(msg!("measure-values-mixed-up", name = name));
        }
        if self.first == self.second {
            return Some(msg!("measure-values-same", name = name, value = self.setting.shown(self.first)));
        }
        None
    }

    /// Why this speaker can't be measured with this setting now: it lacks the hardware, or the value is not one we can
    /// read back (so we couldn't put it back). Trueplay in a room that was never tuned is the old sentence.
    pub fn refuse(&self, st: &State) -> Option<String> {
        if self.is_trueplay() {
            return (st.trueplay == Trueplay::NotTuned).then(super::setting::not_tuned);
        }
        if let Some(why) = st.missing(self.setting) {
            return Some(msg!("measure-setting-missing", name = self.setting.name(), why = why));
        }
        if st.value(self.setting).is_none() {
            return Some(msg!("measure-cant-read-setting", name = self.setting.name()));
        }
        None
    }

    /// The key the messages pick their words by: `switch` or `levels`. A fixed key, never a word a person reads.
    pub fn kind_key(&self) -> &'static str {
        if matches!(self.setting.kind(), Kind::Level { .. }) {
            "levels"
        } else {
            "switch"
        }
    }

    /// The value for a pass: the second ("on") or the first ("off").
    pub fn at(&self, second: bool) -> Value {
        if second {
            self.second
        } else {
            self.first
        }
    }

    pub fn shown(&self, v: Value) -> String {
        self.setting.shown(v)
    }

    /// The measured setting's value when the run started.
    pub fn was(&self, st: &State) -> Option<Value> {
        st.value(self.setting)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Capabilities;

    #[test]
    fn switches_and_levels_are_measurable_and_the_rest_is_not() {
        let keys: Vec<&str> = measurable_settings().iter().map(|s| s.key()).collect();
        assert_eq!(keys, ["bass", "treble", "loudness", "sub", "surround", "height", "night", "trueplay", "surrounds", "musicsurround", "crossover"]);
        // music mode is a choice between two words and the TV delay changes no sound: neither is measured
        for s in [Setting::Volume, Setting::Light, Setting::Lock, Setting::Speech, Setting::TvVolume, Setting::MusicMode, Setting::AudioDelay, Setting::LeftRearDistance, Setting::RightRearDistance] {
            assert!(!measurable(s), "{}", s.key());
        }
    }

    #[test]
    fn a_switch_needs_no_values_and_a_level_needs_two() {
        assert_eq!(Change::parse(Setting::Loudness, None), Ok(Change { setting: Setting::Loudness, first: Value::On(false), second: Value::On(true) }));
        assert_eq!(Change::parse(Setting::Sub, Some("0,4")), Ok(Change { setting: Setting::Sub, first: Value::Level(0), second: Value::Level(4) }));
        assert_eq!(Change::parse(Setting::Sub, Some(" -3 , 2 ")).unwrap().first, Value::Level(-3));
        assert_eq!(Change::parse(Setting::Trueplay, None), Ok(Change::trueplay()));
    }

    #[test]
    fn what_cannot_be_measured_is_refused_with_what_to_type() {
        let e = Change::parse(Setting::Volume, None).unwrap_err();
        assert!(e.contains("can't be measured") && e.contains("loudness") && e.contains("try again"), "{e}");
        assert!(Change::parse(Setting::Speech, None).is_err() && Change::parse(Setting::Lock, None).is_err());
        let e = Change::parse(Setting::Loudness, Some("0,4")).unwrap_err();
        assert!(e.contains("on or off") && e.contains("Leave --values out"), "{e}");
        let e = Change::parse(Setting::Sub, None).unwrap_err();
        assert!(e.contains("--values 0,4") && e.contains("-15 to 15"), "{e}");
        for bad in ["4", "0,4,8", "a,b", "0,", ""] {
            let e = Change::parse(Setting::Sub, Some(bad)).unwrap_err();
            assert!(e.contains("two numbers") && e.contains("--values 0,4"), "{bad}: {e}");
        }
    }

    #[test]
    fn a_value_outside_the_range_is_refused_and_never_pulled_in() {
        let e = Change::parse(Setting::Sub, Some("0,16")).unwrap_err();
        assert!(e.contains("16") && e.contains("-15 to 15"), "{e}");
        assert!(Change::parse(Setting::Sub, Some("-16,0")).is_err());
        assert!(Change::parse(Setting::Height, Some("0,11")).is_err());
        assert!(Change::parse(Setting::Sub, Some("-15,15")).is_ok(), "the ends are fine");
        let e = Change::parse(Setting::Sub, Some("3,3")).unwrap_err();
        assert!(e.contains("same") && e.contains("+3"), "{e}");
    }

    #[test]
    fn a_speaker_without_the_hardware_is_refused_and_a_room_never_tuned_can_still_measure_loudness() {
        let bar = State { caps: Capabilities { sub: false, surrounds: false, height: false, tv: true, line_in: true, fixed_volume: false }, trueplay: Trueplay::NotTuned, ..State::default() };
        let sub = Change::parse(Setting::Sub, Some("0,4")).unwrap();
        let e = sub.refuse(&bar).unwrap();
        assert!(e.contains("no sub") && e.contains("Pick another setting"), "{e}");
        assert_eq!(Change::parse(Setting::Loudness, None).unwrap().refuse(&bar), None);
        assert!(Change::trueplay().refuse(&bar).unwrap().contains("Sonos app"));
        let no_tv = State { caps: Capabilities { tv: false, ..Capabilities::default() }, ..State::default() };
        assert!(Change::parse(Setting::Night, None).unwrap().refuse(&no_tv).unwrap().contains("no TV input"));
    }

    #[test]
    fn music_mode_and_the_tv_delay_are_refused_with_the_list_of_what_can_be_measured() {
        for s in [Setting::MusicMode, Setting::AudioDelay, Setting::LeftRearDistance, Setting::RightRearDistance] {
            let e = Change::parse(s, Some("0,1")).unwrap_err();
            assert!(e.contains("can't be measured") && e.contains("musicsurround") && e.contains("surrounds"), "{e}");
        }
    }

    #[test]
    fn the_amps_crossover_is_refused_on_a_speaker_that_is_not_an_amp() {
        let c = Change::parse(Setting::Crossover, Some("70,90")).unwrap();
        let bar = State { crossover: None, ..State::default() };
        let e = c.refuse(&bar).unwrap();
        assert!(e.contains("Sonos Amp") && e.contains("Pick another setting"), "{e}");
        assert_eq!(c.refuse(&State { crossover: Some(80), ..State::default() }), None);
        assert!(Change::parse(Setting::Crossover, Some("40,90")).is_err(), "outside 50 to 110");
    }

    #[test]
    fn values_of_the_wrong_kind_are_a_problem() {
        let c = Change { setting: Setting::Sub, first: Value::On(false), second: Value::On(true) };
        assert!(c.problem().is_some());
        let c = Change { setting: Setting::Night, first: Value::Level(0), second: Value::Level(1) };
        assert!(c.problem().is_some());
    }
}
