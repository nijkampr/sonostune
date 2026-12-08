//! The audio format the TV is sending, as the speaker reports it.

use crate::i18n::msg;

/// The speaker's own code for its TV input format (`HTAudioIn`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AudioFormat(pub i64);

/// A coarse grouping, for colour and for "is the TV talking at all".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Atmos,
    Dolby,
    Pcm,
    /// Nothing is coming in.
    Silent,
    Other,
}

/// What a rule can tell apart in the sound the TV sends. A format we don't know, or no sound, is none of these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Atmos,
    /// Five channels or more, without Atmos.
    Surround,
    /// Two channels, whatever the codec.
    Stereo,
}

impl AudioFormat {
    pub fn code(self) -> i64 {
        self.0
    }

    /// The name, from the speaker's own table.
    pub fn name(self) -> String {
        match self.0 {
            0 => msg!("format-no-input-connected"),
            2 => msg!("format-stereo"),
            7 => "Dolby 2.0".to_string(),
            18 => "Dolby 5.1".to_string(),
            21 => msg!("format-no-input"),
            22 => msg!("format-no-audio"),
            59 => "Dolby Atmos (DD+)".to_string(),
            61 => "Dolby Atmos (TrueHD)".to_string(),
            63 => "Dolby Atmos (MAT 2.0)".to_string(),
            33554434 => "PCM 2.0".to_string(),
            33554490 => "Dolby Digital Plus 2.0".to_string(),
            84934658 => msg!("format-multichannel-pcm"),
            84934713 => "Dolby 5.1".to_string(),
            84934714 => "Dolby Digital Plus 5.1".to_string(),
            84934716 => "Dolby TrueHD 5.1".to_string(),
            84934721 => "DTS 5.1".to_string(),
            118489146 => "Dolby Digital Plus 7.1".to_string(),
            code => msg!("format-unknown", code = code.to_string()),
        }
    }

    /// DTS, by the speaker's own codes: a different format from Dolby's, and never Atmos. Each code is listed on
    /// purpose, so a number we don't know is not taken for DTS.
    pub fn is_dts(self) -> bool {
        matches!(self.0, 84934721)
    }

    /// For the rules that follow the format. Each code is listed on purpose: a number we don't know matches no rule
    /// (a rule that was in charge lets go of it after the 90 seconds of grace). 84934658 is "Multichannel PCM 5.1"
    /// in the speaker's own table (`format-multichannel-pcm`), so it counts as surround.
    pub fn layout(self) -> Option<Layout> {
        match self.0 {
            59 | 61 | 63 => Some(Layout::Atmos),
            2 | 7 | 33554434 | 33554490 => Some(Layout::Stereo),
            18 | 84934658 | 84934713 | 84934714 | 84934716 | 84934721 | 118489146 => Some(Layout::Surround),
            _ => None,
        }
    }

    pub fn family(self) -> Family {
        match self.0 {
            59 | 61 | 63 => Family::Atmos,
            7 | 18 | 33554490 | 84934713 | 84934714 | 84934716 | 118489146 | 84934721 => Family::Dolby,
            2 | 33554434 | 84934658 => Family::Pcm,
            0 | 21 | 22 => Family::Silent,
            _ => Family::Other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_formats_name_and_family() {
        assert_eq!(AudioFormat(59).family(), Family::Atmos);
        assert_eq!(AudioFormat(84934714).family(), Family::Dolby);
        assert_eq!(AudioFormat(33554434).family(), Family::Pcm);
        for none in [0, 21, 22] {
            assert_eq!(AudioFormat(none).family(), Family::Silent, "code {none}");
        }
        assert!(AudioFormat(59).name().to_lowercase().contains("atmos"));
        assert!(!AudioFormat(123_456).name().is_empty());
        assert!(AudioFormat(84934721).is_dts());
        for (code, layout) in [(59, Some(Layout::Atmos)), (63, Some(Layout::Atmos)), (2, Some(Layout::Stereo)), (33554490, Some(Layout::Stereo)), (18, Some(Layout::Surround)), (84934714, Some(Layout::Surround)), (84934658, Some(Layout::Surround)), (0, None), (22, None), (123_456, None)] {
            assert_eq!(AudioFormat(code).layout(), layout, "code {code}");
        }
        for not in [84934713, 84934714, 59, 0, 123_456, 84934722] {
            assert!(!AudioFormat(not).is_dts(), "code {not}");
        }
    }
}
