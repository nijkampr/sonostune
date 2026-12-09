//! A session another app started (the Spotify app, AirPlay) can't be put back by sonostune: the speaker holds
//! it as a link to that app, and loading the link again does not start it. So before anything changes that would
//! interrupt it, the person is told and asked. This is the one place that looks; the commands and the window call it.

use super::ports::Speaker;
use crate::domain::now::clean_text;
use crate::domain::Session;
use crate::i18n::msg;

/// The flag that goes on anyway.
pub const ANYWAY: &str = "--anyway";

/// What plays in a room can't be put back, and the person has not said to go on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CantPutBack {
    pub room: String,
    pub session: Session,
}

impl CantPutBack {
    /// The question for a person who can answer it.
    pub fn question(&self) -> String {
        msg!("session-ask", what = self.session.word(), room = self.room.as_str())
    }

    /// What it was about, for a message that names the source.
    pub fn what(&self) -> String {
        self.session.word()
    }
}

/// The refusal for a script or a person who can't be asked: nothing was changed, and how to go on.
impl std::fmt::Display for CantPutBack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&msg!("session-refused", what = self.session.word(), room = self.room.as_str(), flag = ANYWAY))
    }
}

impl std::error::Error for CantPutBack {}

/// Does the room play a session that can't be put back? Only the start of the address is read. A room that can't be
/// read says nothing here: what changes it reads it again, and says so.
pub fn looking(sp: &dyn Speaker) -> Option<CantPutBack> {
    let media = sp.media().ok()?;
    Session::of(&media.uri).map(|session| CantPutBack { room: clean_text(&sp.player().room), session })
}

/// Before the first change: refuse when the room plays a session that can't be put back, unless `anyway`.
pub fn check(sp: &dyn Speaker, anyway: bool) -> Result<(), CantPutBack> {
    match looking(sp) {
        Some(c) if !anyway => Err(c),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::FakeSpeaker;

    pub const SPOTIFY: &str = "x-sonos-vli:RINCON_FAKE01400:2,spotify:6f3a9c";
    pub const AIRPLAY: &str = "x-sonos-vli:RINCON_FAKE01400:1,airplay:abc123";

    #[test]
    fn a_session_is_found_by_the_start_of_its_address() {
        let sp = FakeSpeaker::with_room("Den");
        assert_eq!(looking(&sp), None, "a queue can be loaded again");
        sp.plays_session(SPOTIFY);
        assert_eq!(looking(&sp), Some(CantPutBack { room: "Den".into(), session: Session::SpotifyApp }));
        sp.plays_session(AIRPLAY);
        assert_eq!(looking(&sp).unwrap().session, Session::AirPlay);
    }

    #[test]
    fn check_refuses_unless_anyway_and_says_how_to_go_on() {
        let sp = FakeSpeaker::with_room("Den");
        sp.plays_session(SPOTIFY);
        let e = check(&sp, false).unwrap_err();
        let text = e.to_string();
        assert!(text.contains("Spotify from the Spotify app") && text.contains("Den") && text.contains("nothing was changed") && text.contains("--anyway"), "{text}");
        assert!(!text.contains("6f3a9c") && !text.contains("RINCON"), "the address is never shown: {text}");
        assert!(check(&sp, true).is_ok());
        assert_eq!(e.question(), "Spotify from the Spotify app in Den can't be put back by sonostune. If it is interrupted, you start it again in the app. Go on?");
    }
}
