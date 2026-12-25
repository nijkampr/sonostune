//! Shuffle, repeat and crossfade of the speaker's queue: four AVTransport calls. All of what sonostune adds for them is here.
//! The calls go to the speaker that leads the group; the use case in `app/playmode.rs` picks it.

use super::http::{soap_error, AVT};
use super::speaker::UpnpSpeaker;
use super::xml::tag;
use crate::app::ports::SaidNo;
use crate::domain::playmode::{Mode, Modes};
use crate::i18n::msg;
use crate::R;

const ZERO: &str = "<InstanceID>0</InstanceID>";

/// A refusal from the speaker in words a person can act on. 712 is "play mode not supported", which is what a speaker without a
/// queue says. A speaker that could not be reached stays the error it was.
fn plain(e: Box<dyn std::error::Error + Send + Sync>) -> Box<dyn std::error::Error + Send + Sync> {
    if soap_error(e.as_ref()).is_none() {
        return e;
    }
    Box::new(SaidNo(msg!("playmode-refused")))
}

/// The two replies together: GetTransportSettings (`PlayMode`) and GetCrossfadeMode (`CrossfadeMode`, 0 or 1).
pub(super) fn parse(settings: &str, crossfade: &str) -> Option<Modes> {
    let word = tag(settings, "PlayMode")?;
    let fade = tag(crossfade, "CrossfadeMode")?;
    Some(Modes { mode: Mode::from_speaker(&word), crossfade: matches!(fade.trim(), "1" | "true") })
}

impl UpnpSpeaker {
    pub(super) fn read_play_modes(&self) -> R<Modes> {
        let read = || -> R<Modes> {
            let settings = self.call(AVT, "GetTransportSettings", ZERO)?;
            let crossfade = self.call(AVT, "GetCrossfadeMode", ZERO)?;
            parse(&settings, &crossfade).ok_or_else(|| msg!("upnp-reply-missing", tag = "PlayMode", action = "GetTransportSettings").into())
        };
        read().map_err(plain)
    }

    pub(super) fn write_play_mode(&self, mode: &Mode) -> R<()> {
        let args = format!("{ZERO}<NewPlayMode>{}</NewPlayMode>", super::xml::escape(&mode.for_speaker()));
        self.call(AVT, "SetPlayMode", &args).map(|_| ()).map_err(plain)
    }

    pub(super) fn write_crossfade(&self, on: bool) -> R<()> {
        self.call(AVT, "SetCrossfadeMode", &format!("{ZERO}<CrossfadeMode>{}</CrossfadeMode>", on as u8)).map(|_| ()).map_err(plain)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::playmode::Repeat;

    #[test]
    fn the_two_answers_make_one_reading() {
        let m = parse("<PlayMode>SHUFFLE</PlayMode><RecQualityMode>NOT_IMPLEMENTED</RecQualityMode>", "<CrossfadeMode>1</CrossfadeMode>").unwrap();
        assert_eq!(m.mode, Mode::Known { shuffle: true, repeat: Repeat::All });
        assert!(m.crossfade);
        let m = parse("<PlayMode>NORMAL</PlayMode>", "<CrossfadeMode>0</CrossfadeMode>").unwrap();
        assert!(!m.crossfade);
    }

    #[test]
    fn a_mode_we_do_not_know_is_read_as_it_came_and_a_missing_field_is_no_reading() {
        let m = parse("<PlayMode>TOMORROW</PlayMode>", "<CrossfadeMode>0</CrossfadeMode>").unwrap();
        assert_eq!(m.mode, Mode::Other("TOMORROW".into()));
        assert!(parse("<RecQualityMode>x</RecQualityMode>", "<CrossfadeMode>0</CrossfadeMode>").is_none());
        assert!(parse("<PlayMode>NORMAL</PlayMode>", "").is_none());
    }
}
