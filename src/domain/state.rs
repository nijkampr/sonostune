//! A speaker's state as read in one go, and what hardware it has.

use super::format::AudioFormat;
use super::setting::{Needs, Setting, Speech, Value};

/// Optional hardware. Controls for hardware a speaker lacks are hidden, and
/// changing them is refused with a plain sentence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capabilities {
    pub sub: bool,
    pub surrounds: bool,
    pub height: bool,
    pub tv: bool,
    pub line_in: bool,
}

impl Default for Capabilities {
    /// Until we know better, assume everything is there: hiding a control
    /// someone has is worse than showing one they don't.
    fn default() -> Self {
        Capabilities { sub: true, surrounds: true, height: true, tv: true, line_in: true }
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
    pub format: AudioFormat,
    /// PLAYING, STOPPED, PAUSED_PLAYBACK, ...
    pub transport: String,
    /// What's playing, as a person would say it.
    pub now: String,
    /// What plays is the TV input and nothing named it: the program reads this, never the words of `now`.
    pub now_is_tv: bool,
    pub caps: Capabilities,
    /// The names of the other rooms in this room's Sonos group. Empty when
    /// the room is on its own, or when the layout didn't say.
    pub grouped_with: Vec<String>,
}

impl State {
    /// Does this speaker have what `s` needs?
    pub fn supports(&self, s: Setting) -> bool {
        match s.needs() {
            Needs::Nothing => true,
            Needs::Sub => self.caps.sub,
            Needs::Surrounds => self.caps.surrounds,
            Needs::Height => self.caps.height,
            Needs::Tv => self.caps.tv,
            Needs::Tuning => self.trueplay != Trueplay::NotTuned,
        }
    }

    /// Why `s` can't be changed on this speaker, if it can't.
    pub fn missing(&self, s: Setting) -> Option<String> {
        if self.supports(s) {
            None
        } else {
            s.missing_hardware()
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
            caps: Capabilities { sub: false, surrounds: false, height: false, tv: true, line_in: true },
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
        assert_eq!(st.missing(Setting::Night), None);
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
}
