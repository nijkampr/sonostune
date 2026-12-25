//! Shuffle, repeat and crossfade of the speaker's own queue. The speaker keeps shuffle and repeat together in one word
//! (its "play mode"); here they are two things a person can change one at a time. Pure: nothing here talks to a speaker.

/// What happens at the end of the queue, or of a track.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Repeat {
    #[default]
    Off,
    /// The whole queue goes round again.
    All,
    /// The same track again and again.
    One,
}

impl Repeat {
    /// The word on the command line, and in `--json`.
    pub fn word(self) -> &'static str {
        match self {
            Repeat::Off => "off",
            Repeat::All => "all",
            Repeat::One => "one",
        }
    }

    /// The word typed on the command line.
    pub fn from_word(text: &str) -> Option<Repeat> {
        match text.trim().to_ascii_lowercase().as_str() {
            "off" => Some(Repeat::Off),
            "all" => Some(Repeat::All),
            "one" => Some(Repeat::One),
            _ => None,
        }
    }

    /// The one a tap on the repeat button goes to: off, then all, then one, then off again.
    pub fn next(self) -> Repeat {
        match self {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        }
    }
}

/// The play mode of a speaker: one of the six words it knows, or a word we do not know. A word we do not know is kept as it
/// came and is never replaced by accident: shuffle and repeat can't be changed on top of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mode {
    Known { shuffle: bool, repeat: Repeat },
    Other(String),
}

impl Mode {
    /// The mode the speaker says. SoCo's table: `SHUFFLE` is shuffle with repeat all (not "shuffle only"), and
    /// `SHUFFLE_NOREPEAT` is shuffle without repeat.
    pub fn from_speaker(word: &str) -> Mode {
        let (shuffle, repeat) = match word.trim() {
            "NORMAL" => (false, Repeat::Off),
            "REPEAT_ALL" => (false, Repeat::All),
            "REPEAT_ONE" => (false, Repeat::One),
            "SHUFFLE_NOREPEAT" => (true, Repeat::Off),
            "SHUFFLE" => (true, Repeat::All),
            "SHUFFLE_REPEAT_ONE" => (true, Repeat::One),
            other => return Mode::Other(other.to_string()),
        };
        Mode::Known { shuffle, repeat }
    }

    /// The word to send to the speaker. A mode we do not know goes back as it came.
    pub fn for_speaker(&self) -> String {
        match self {
            Mode::Known { shuffle, repeat } => match (shuffle, repeat) {
                (false, Repeat::Off) => "NORMAL",
                (false, Repeat::All) => "REPEAT_ALL",
                (false, Repeat::One) => "REPEAT_ONE",
                (true, Repeat::Off) => "SHUFFLE_NOREPEAT",
                (true, Repeat::All) => "SHUFFLE",
                (true, Repeat::One) => "SHUFFLE_REPEAT_ONE",
            }
            .to_string(),
            Mode::Other(word) => word.clone(),
        }
    }

    pub fn shuffle(&self) -> Option<bool> {
        match self {
            Mode::Known { shuffle, .. } => Some(*shuffle),
            Mode::Other(_) => None,
        }
    }

    pub fn repeat(&self) -> Option<Repeat> {
        match self {
            Mode::Known { repeat, .. } => Some(*repeat),
            Mode::Other(_) => None,
        }
    }

    /// The same mode with shuffle changed. None for a mode we do not know.
    pub fn with_shuffle(&self, on: bool) -> Option<Mode> {
        self.repeat().map(|repeat| Mode::Known { shuffle: on, repeat })
    }

    /// The same mode with repeat changed. None for a mode we do not know.
    pub fn with_repeat(&self, repeat: Repeat) -> Option<Mode> {
        self.shuffle().map(|shuffle| Mode::Known { shuffle, repeat })
    }
}

/// All three, as the speaker has them now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Modes {
    pub mode: Mode,
    pub crossfade: bool,
}

/// One of the three, changed by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Shuffle(bool),
    Repeat(Repeat),
    Crossfade(bool),
}

impl Modes {
    /// How these look after `change`, as far as it can be said without asking the speaker. None: a play mode we do not know can't take a
    /// change of shuffle or repeat.
    pub fn after(&self, change: Change) -> Option<Modes> {
        Some(match change {
            Change::Shuffle(on) => Modes { mode: self.mode.with_shuffle(on)?, crossfade: self.crossfade },
            Change::Repeat(repeat) => Modes { mode: self.mode.with_repeat(repeat)?, crossfade: self.crossfade },
            Change::Crossfade(on) => Modes { mode: self.mode.clone(), crossfade: on },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORDS: [(&str, bool, Repeat); 6] = [
        ("NORMAL", false, Repeat::Off),
        ("REPEAT_ALL", false, Repeat::All),
        ("REPEAT_ONE", false, Repeat::One),
        ("SHUFFLE_NOREPEAT", true, Repeat::Off),
        ("SHUFFLE", true, Repeat::All),
        ("SHUFFLE_REPEAT_ONE", true, Repeat::One),
    ];

    #[test]
    fn the_six_words_map_to_shuffle_and_repeat_and_back() {
        for (word, shuffle, repeat) in WORDS {
            let mode = Mode::from_speaker(word);
            assert_eq!(mode, Mode::Known { shuffle, repeat }, "{word}");
            assert_eq!(mode.for_speaker(), word);
        }
    }

    #[test]
    fn a_word_we_do_not_know_is_kept_whole_and_takes_no_change() {
        let mode = Mode::from_speaker(" SHUFFLE_BACKWARDS ");
        assert_eq!(mode, Mode::Other("SHUFFLE_BACKWARDS".into()));
        assert_eq!(mode.for_speaker(), "SHUFFLE_BACKWARDS");
        assert_eq!((mode.shuffle(), mode.repeat()), (None, None));
        assert_eq!(mode.with_shuffle(true), None);
        assert_eq!(mode.with_repeat(Repeat::One), None);
        // the words are exact: a lower case word is not one of ours
        assert!(matches!(Mode::from_speaker("normal"), Mode::Other(_)));
        assert!(matches!(Mode::from_speaker(""), Mode::Other(_)));
    }

    #[test]
    fn each_of_the_three_changes_alone() {
        let before = Modes { mode: Mode::from_speaker("SHUFFLE_REPEAT_ONE"), crossfade: true };
        assert_eq!(before.after(Change::Shuffle(false)).unwrap(), Modes { mode: Mode::from_speaker("REPEAT_ONE"), crossfade: true });
        assert_eq!(before.after(Change::Repeat(Repeat::Off)).unwrap(), Modes { mode: Mode::from_speaker("SHUFFLE_NOREPEAT"), crossfade: true });
        assert_eq!(before.after(Change::Crossfade(false)).unwrap(), Modes { mode: Mode::from_speaker("SHUFFLE_REPEAT_ONE"), crossfade: false });
        let odd = Modes { mode: Mode::Other("X".into()), crossfade: false };
        assert!(odd.after(Change::Shuffle(true)).is_none());
        // crossfade does not depend on the play mode
        assert_eq!(odd.after(Change::Crossfade(true)).unwrap().mode, Mode::Other("X".into()));
    }

    #[test]
    fn repeat_words_and_the_order_of_a_tap() {
        assert_eq!(Repeat::from_word(" ALL "), Some(Repeat::All));
        assert_eq!(Repeat::from_word("one"), Some(Repeat::One));
        assert_eq!(Repeat::from_word("off"), Some(Repeat::Off));
        assert_eq!(Repeat::from_word("twice"), None);
        assert_eq!(Repeat::from_word(""), None);
        assert_eq!(Repeat::Off.next().next().next(), Repeat::Off);
        assert_eq!([Repeat::Off, Repeat::All, Repeat::One].map(Repeat::word), ["off", "all", "one"]);
    }
}
