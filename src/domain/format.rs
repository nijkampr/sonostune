//! The audio format the TV is sending, as the speaker reports it.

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

impl AudioFormat {
    pub fn code(self) -> i64 {
        self.0
    }

    /// The name, from the speaker's own table.
    pub fn name(self) -> String {
        let n = match self.0 {
            0 => "No input connected",
            2 => "Stereo",
            7 => "Dolby 2.0",
            18 => "Dolby 5.1",
            21 => "No input",
            22 => "No audio",
            59 => "Dolby Atmos (DD+)",
            61 => "Dolby Atmos (TrueHD)",
            63 => "Dolby Atmos (MAT 2.0)",
            33554434 => "PCM 2.0",
            33554490 => "Dolby Digital Plus 2.0",
            84934658 => "Multichannel PCM 5.1",
            84934713 => "Dolby 5.1",
            84934714 => "Dolby Digital Plus 5.1",
            84934716 => "Dolby TrueHD 5.1",
            84934721 => "DTS 5.1",
            118489146 => "Dolby Digital Plus 7.1",
            code => return format!("Unknown ({code})"),
        };
        n.to_string()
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
    }
}
