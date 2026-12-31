//! A speaker's state as read in one go, and what hardware it has.

use super::format::AudioFormat;
use crate::i18n::msg;
use super::setting::{Distance, MusicMode, Needs, Setting, Speech, Value};

/// Optional hardware. Controls for hardware a speaker lacks are hidden, and
/// changing them is refused with a plain sentence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capabilities {
    pub sub: bool,
    pub surrounds: bool,
    pub height: bool,
    pub tv: bool,
    pub line_in: bool,
    /// The volume is set to fixed (a Port, an Amp or a Connect can be): it ignores volume commands.
    pub fixed_volume: bool,
}

impl Default for Capabilities {
    /// Until we know better, assume everything is there: hiding a control
    /// someone has is worse than showing one they don't.
    fn default() -> Self {
        Capabilities { sub: true, surrounds: true, height: true, tv: true, line_in: true, fixed_volume: false }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Trueplay {
    On,
    Off,
    /// Trueplay was never run for this room, so there is nothing to switch.
    #[default]
    NotTuned,
}

impl Trueplay {
    pub fn word(self) -> &'static str {
        match self {
            Trueplay::On => "on",
            Trueplay::Off => "off",
            Trueplay::NotTuned => "not tuned",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub volume: i64,
    pub mute: bool,
    pub bass: i64,
    pub treble: i64,
    pub loudness: bool,
    pub sub: i64,
    pub surround: i64,
    pub height: i64,
    pub night: bool,
    pub speech: Speech,
    /// None when the speaker didn't say.
    pub light: Option<bool>,
    pub lock: Option<bool>,
    pub trueplay: Trueplay,
    /// The settings below are None when this speaker has no such thing, or said a number outside what Sonos allows
    /// (a speaker answering a call is not proof it has the setting). Then the window hides them and nothing writes them.
    pub surrounds_on: Option<bool>,
    pub music_mode: Option<MusicMode>,
    pub music_surround: Option<i64>,
    pub audio_delay: Option<i64>,
    /// How far each rear speaker is from where you sit. Only for a bar with rear surrounds, and only a step of 0, 1 or 2.
    pub left_rear: Option<Distance>,
    pub right_rear: Option<Distance>,
    /// A Sonos Amp only.
    pub crossover: Option<i64>,
    pub format: AudioFormat,
    /// PLAYING, STOPPED, PAUSED_PLAYBACK, ...
    pub transport: String,
    /// What's playing, as a person would say it.
    pub now: String,
    /// What plays is the TV input and nothing named it: the program reads this, never the words of `now`.
    pub now_is_tv: bool,
    pub caps: Capabilities,
    /// The battery of a Move or a Roam. `Absent` for every other speaker, and then nothing shows it.
    pub battery: super::battery::Reading,
    /// The model name from the speaker's description ("Sonos Arc"), empty when it could not be read. Matched, never shown.
    pub model: String,
    /// The names of the other rooms in this room's Sonos group. Empty when the room is on its own, and also empty when
    /// the layout could not be read: `layout_unread` tells those two apart, so check it before reading an empty list as "alone".
    pub grouped_with: Vec<String>,
    /// The room layout could not be read this time (or does not list this speaker), so `grouped_with` says nothing. A
    /// put-back must never group or ungroup rooms, or skip a step, on the strength of this. False for a room that is alone.
    pub layout_unread: bool,
    /// Settings the speaker has but whose read failed this time. Not the same as a setting the speaker does not have
    /// (that one answers and says so): a put-back that finds a setting here does not know what it is, so it is not done.
    pub unread: Vec<Setting>,
}

impl State {
    /// Does this speaker have what `s` needs?
    pub fn supports(&self, s: Setting) -> bool {
        self.has_hardware(s) && (!s.is_extra() || self.value(s).is_some())
    }

    fn has_hardware(&self, s: Setting) -> bool {
        match s.needs() {
            Needs::Nothing => true,
            Needs::Sub => self.caps.sub,
            Needs::Surrounds => self.caps.surrounds,
            Needs::Height => self.caps.height,
            Needs::Tv => self.caps.tv,
            Needs::Amp => self.crossover.is_some(),
            Needs::Tuning => self.trueplay != Trueplay::NotTuned,
        }
    }

    /// Why `s` can't be changed on this speaker, if it can't.
    pub fn missing(&self, s: Setting) -> Option<String> {
        if s == Setting::Volume && self.caps.fixed_volume {
            Some(msg!("volume-fixed"))
        } else if self.supports(s) {
            None
        } else if self.has_hardware(s) {
            Some(msg!("setting-not-said", name = s.name()))
        } else {
            s.missing_hardware()
        }
    }

    /// The level of one of the sliders of the sound (not the volume, and not the ones the speaker may not have).
    pub fn level(&self, s: Setting) -> i64 {
        match s {
            Setting::Sub => self.sub,
            Setting::Bass => self.bass,
            Setting::Treble => self.treble,
            Setting::Surround => self.surround,
            Setting::Height => self.height,
            _ => 0,
        }
    }

    /// Set one of those levels, or one the speaker may not have (nothing happens for one it doesn't have).
    pub fn set_level(&mut self, s: Setting, v: i64) {
        match s {
            Setting::Sub => self.sub = v,
            Setting::Bass => self.bass = v,
            Setting::Treble => self.treble = v,
            Setting::Surround => self.surround = v,
            Setting::Height => self.height = v,
            _ => {
                if let Some(x) = self.level_mut(s) {
                    *x = v;
                }
            }
        }
    }

    /// The number behind one of the levels the speaker may not have, to move a slider on. None when it isn't there.
    pub fn level_mut(&mut self, s: Setting) -> Option<&mut i64> {
        match s {
            Setting::MusicSurround => self.music_surround.as_mut(),
            Setting::AudioDelay => self.audio_delay.as_mut(),
            Setting::Crossover => self.crossover.as_mut(),
            _ => None,
        }
    }

    /// The current value of a setting, when we know it.
    pub fn value(&self, s: Setting) -> Option<Value> {
        Some(match s {
            Setting::Volume => Value::Level(self.volume),
            Setting::Bass => Value::Level(self.bass),
            Setting::Treble => Value::Level(self.treble),
            Setting::Loudness => Value::On(self.loudness),
            Setting::Sub => Value::Level(self.sub),
            Setting::Surround => Value::Level(self.surround),
            Setting::Height => Value::Level(self.height),
            Setting::Night => Value::On(self.night),
            Setting::Speech => Value::Speech(self.speech),
            Setting::Light => Value::On(self.light?),
            Setting::Lock => Value::On(self.lock?),
            Setting::Trueplay => match self.trueplay {
                Trueplay::On => Value::On(true),
                Trueplay::Off => Value::On(false),
                Trueplay::NotTuned => return None,
            },
            // the speaker only tells us this per source; we never read it
            Setting::TvVolume => return None,
            Setting::SurroundsOn => Value::On(self.surrounds_on?),
            Setting::MusicMode => Value::MusicMode(self.music_mode?),
            Setting::MusicSurround => Value::Level(self.music_surround?),
            Setting::AudioDelay => Value::Level(self.audio_delay?),
            Setting::Crossover => Value::Level(self.crossover?),
            Setting::LeftRearDistance => Value::Distance(self.left_rear?),
            Setting::RightRearDistance => Value::Distance(self.right_rear?),
        })
    }

    /// Everything an undo step or a saved profile holds, limited to the
    /// hardware this speaker has.
    pub fn sound(&self) -> Vec<(Setting, Value)> {
        Setting::ALL
            .into_iter()
            .filter(|&s| self.supports(s))
            .filter_map(|s| self.value(s).map(|v| (s, v)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar_without_extras() -> State {
        State {
            caps: Capabilities { sub: false, surrounds: false, height: false, tv: true, line_in: true, fixed_volume: false },
            trueplay: Trueplay::NotTuned,
            light: Some(false),
            ..Default::default()
        }
    }

    #[test]
    fn missing_hardware_is_explained_not_written() {
        let st = bar_without_extras();
        assert!(st.missing(Setting::Sub).unwrap().contains("no sub"));
        assert!(st.missing(Setting::Height).unwrap().contains("height"));
        assert!(st.missing(Setting::Trueplay).unwrap().contains("Sonos app"));
        assert_eq!(st.missing(Setting::Volume), None);
        let fixed = State { caps: Capabilities { fixed_volume: true, ..st.caps }, ..st.clone() };
        assert!(fixed.missing(Setting::Volume).unwrap().contains("fixed"), "a fixed volume is refused like hardware that is not there");
        assert_eq!(fixed.missing(Setting::Bass), None);
        assert_eq!(st.missing(Setting::Night), None);
    }

    #[test]
    fn the_home_theatre_extras_need_the_hardware_and_a_value() {
        let full = State { surrounds_on: Some(true), music_mode: Some(MusicMode::Full), music_surround: Some(2), audio_delay: Some(1), ..Default::default() };
        for s in [Setting::SurroundsOn, Setting::MusicMode, Setting::MusicSurround, Setting::AudioDelay] {
            assert!(full.supports(s), "{s:?}");
            assert_eq!(full.missing(s), None);
        }
        assert_eq!(full.value(Setting::MusicMode), Some(Value::MusicMode(MusicMode::Full)));
        // a room without surrounds hides all three, with the reason
        let none = State { caps: Capabilities { surrounds: false, ..Capabilities::default() }, ..full.clone() };
        for s in [Setting::SurroundsOn, Setting::MusicMode, Setting::MusicSurround] {
            assert!(!none.supports(s));
            assert!(none.missing(s).unwrap().contains("no surround speakers"));
        }
        // surrounds that answered with nothing usable are hidden too, with a different reason
        let unsaid = State { music_surround: None, ..full.clone() };
        assert!(!unsaid.supports(Setting::MusicSurround));
        let why = unsaid.missing(Setting::MusicSurround).unwrap();
        assert!(why.contains("music surround") && why.contains("Try again"), "{why}");
        assert!(unsaid.supports(Setting::SurroundsOn));
        // the crossover is for an Amp: no value, no crossover
        assert!(!full.supports(Setting::Crossover) && full.missing(Setting::Crossover).unwrap().contains("Sonos Amp"));
        let amp = State { crossover: Some(80), ..full.clone() };
        assert!(amp.supports(Setting::Crossover));
        // a delay needs a TV input as well as a value
        let no_tv = State { caps: Capabilities { tv: false, ..Capabilities::default() }, ..full.clone() };
        assert!(!no_tv.supports(Setting::AudioDelay));
    }

    #[test]
    fn a_rear_distance_needs_rear_surrounds_and_a_value_that_was_read() {
        let bar = State { left_rear: Some(Distance::Far), right_rear: Some(Distance::Near), ..Default::default() };
        for s in [Setting::LeftRearDistance, Setting::RightRearDistance] {
            assert!(bar.supports(s) && bar.missing(s).is_none());
        }
        assert_eq!(bar.value(Setting::LeftRearDistance), Some(Value::Distance(Distance::Far)));
        assert_eq!(bar.value(Setting::RightRearDistance), Some(Value::Distance(Distance::Near)));
        // one side not read: only that side is hidden, and it says it did not give a value
        let one = State { right_rear: None, ..bar.clone() };
        assert!(one.supports(Setting::LeftRearDistance) && !one.supports(Setting::RightRearDistance));
        assert!(one.missing(Setting::RightRearDistance).unwrap().contains("did not give a usable value"));
        // no rear surrounds: hidden with the reason, even with a value left in the state
        let none = State { caps: Capabilities { surrounds: false, ..Capabilities::default() }, ..bar.clone() };
        assert!(!none.supports(Setting::LeftRearDistance));
        assert!(none.missing(Setting::LeftRearDistance).unwrap().contains("no surround speakers"));
        assert!(none.sound().iter().all(|(s, _)| !matches!(s, Setting::LeftRearDistance | Setting::RightRearDistance)));
        // the sound (undo, backups) holds them where they are
        assert!(bar.sound().contains(&(Setting::LeftRearDistance, Value::Distance(Distance::Far))));
        assert!(one.sound().iter().all(|(s, _)| *s != Setting::RightRearDistance));
    }

    #[test]
    fn the_sound_keeps_the_home_theatre_extras_only_where_they_are() {
        let full = State { surrounds_on: Some(false), music_mode: Some(MusicMode::Ambient), music_surround: Some(-2), audio_delay: Some(3), crossover: Some(70), ..Default::default() };
        let sound = full.sound();
        for (s, v) in [
            (Setting::SurroundsOn, Value::On(false)),
            (Setting::MusicMode, Value::MusicMode(MusicMode::Ambient)),
            (Setting::MusicSurround, Value::Level(-2)),
            (Setting::AudioDelay, Value::Level(3)),
            (Setting::Crossover, Value::Level(70)),
        ] {
            assert!(sound.contains(&(s, v)), "{s:?} is saved");
        }
        let bare = bar_without_extras().sound();
        assert!(bare.iter().all(|(s, _)| !matches!(s, Setting::SurroundsOn | Setting::MusicMode | Setting::MusicSurround | Setting::AudioDelay | Setting::Crossover)));
    }

    #[test]
    fn the_sound_leaves_out_what_the_speaker_lacks_or_never_said() {
        let st = bar_without_extras();
        let keys: Vec<&str> = st.sound().iter().map(|(s, _)| s.key()).collect();
        assert_eq!(keys, ["vol", "bass", "treble", "loudness", "night", "speech", "light"]);
        let full = State { trueplay: Trueplay::On, lock: Some(true), ..Default::default() };
        let keys: Vec<&str> = full.sound().iter().map(|(s, _)| s.key()).collect();
        assert!(keys.contains(&"sub") && keys.contains(&"trueplay") && keys.contains(&"lock"));
        assert!(!keys.contains(&"light"), "an unread light is not saved as off");
        assert!(!keys.contains(&"tvvol"));
    }

    #[test]
    fn a_slider_level_is_read_and_set_by_setting_and_unknown_ones_are_left_alone() {
        let mut s = bar_without_extras();
        for (setting, v) in [(Setting::Sub, 3), (Setting::Bass, -4), (Setting::Treble, 5), (Setting::Surround, -6), (Setting::Height, 7)] {
            s.set_level(setting, v);
            assert_eq!(s.level(setting), v, "{setting:?}");
        }
        assert_eq!((s.sub, s.bass, s.treble, s.surround, s.height), (3, -4, 5, -6, 7));
        // a home theatre level the speaker does not have is not made up, and a setting that is no slider reads 0
        s.set_level(Setting::AudioDelay, 9);
        assert_eq!(s.audio_delay, None);
        s.audio_delay = Some(1);
        s.set_level(Setting::AudioDelay, 9);
        assert_eq!(s.audio_delay, Some(9));
        assert_eq!(s.level(Setting::Volume), 0);
        s.set_level(Setting::Volume, 50);
        assert_eq!(s.volume, bar_without_extras().volume);
    }
}
