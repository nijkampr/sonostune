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
    /// A move, which hands the music over and may stop it: asked with its own words.
    pub moving: bool,
}

impl CantPutBack {
    /// The question for a person who can answer it.
    pub fn question(&self) -> String {
        if self.moving {
            msg!("session-ask-move", what = self.session.word(), room = self.room.as_str())
        } else {
            msg!("session-ask", what = self.session.word(), room = self.room.as_str())
        }
    }

    /// What it was about, for a message that names the source.
    pub fn what(&self) -> String {
        self.session.word()
    }
}

/// The refusal for a script or a person who can't be asked: nothing was changed, and how to go on.
impl std::fmt::Display for CantPutBack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (what, room) = (self.session.word(), self.room.as_str());
        f.write_str(&if self.moving { msg!("session-refused-move", what = what, room = room, flag = ANYWAY) } else { msg!("session-refused", what = what, room = room, flag = ANYWAY) })
    }
}

impl std::error::Error for CantPutBack {}

/// Several rooms play a session that can't be put back (`announce --all`): one refusal that names them all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CantPutBackMany(pub Vec<CantPutBack>);

impl std::fmt::Display for CantPutBackMany {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let items: Vec<String> = self.0.iter().map(|c| msg!("session-item", what = c.session.word(), room = c.room.as_str())).collect();
        f.write_str(&msg!("session-refused-many", items = crate::i18n::list_and(&items), flag = ANYWAY))
    }
}

impl std::error::Error for CantPutBackMany {}

/// Does the room play a session that can't be put back? Only the start of the address is read. A room that can't be
/// read says nothing here: what changes it reads it again, and says so.
pub fn looking(sp: &dyn Speaker) -> Option<CantPutBack> {
    read(sp).ok().flatten()
}

/// [looking], for a caller that must tell "no session" from "can't tell": `Err` when what is loaded can't be read.
pub fn read(sp: &dyn Speaker) -> crate::R<Option<CantPutBack>> {
    let media = sp.media()?;
    Ok(Session::of(&media.uri).map(|session| CantPutBack { room: clean_text(&sp.player().room), session, moving: false }))
}

/// [looking] for a move.
pub fn looking_move(sp: &dyn Speaker) -> Option<CantPutBack> {
    looking(sp).map(|c| CantPutBack { moving: true, ..c })
}

/// [check] for a move: it hands the music over, which may stop it.
pub fn check_move(sp: &dyn Speaker, anyway: bool) -> Result<(), CantPutBack> {
    match looking_move(sp) {
        Some(c) if !anyway => Err(c),
        _ => Ok(()),
    }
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
        assert_eq!(looking(&sp), Some(CantPutBack { room: "Den".into(), session: Session::SpotifyApp, moving: false }));
        sp.plays_session(AIRPLAY);
        assert_eq!(looking(&sp).unwrap().session, Session::AirPlay);
    }

    #[test]
    fn check_refuses_unless_anyway_and_says_how_to_go_on() {
        let sp = FakeSpeaker::with_room("Den");
        sp.plays_session(SPOTIFY);
        let e = check(&sp, false).unwrap_err();
        let text = e.to_string();
        assert!(text.contains("Spotify is playing in Den") && text.contains("Den") && text.contains("nothing was changed") && text.contains("--anyway"), "{text}");
        assert!(!text.contains("6f3a9c") && !text.contains("RINCON"), "the address is never shown: {text}");
        assert!(check(&sp, true).is_ok());
        assert_eq!(e.question(), "Spotify is playing in Den, and sonostune can't put it back. If it is interrupted, you start it again in the app. If it does not start, choose the speaker again in that app. Go on?");
        let m = check_move(&sp, false).unwrap_err();
        assert_eq!(m.question(), "Spotify is playing in Den. Moving it may stop it, and then you start it again in the app. If it does not start, choose the speaker again in that app. Go on?");
        assert!(m.to_string().contains("may stop it") && m.to_string().contains("--anyway") && !m.to_string().contains("can't put it back"), "{m}");
        assert!(check_move(&sp, true).is_ok());
        let both = CantPutBackMany(vec![e.clone(), CantPutBack { room: "Kitchen".into(), session: Session::AirPlay, moving: false }]);
        let said = both.to_string();
        assert!(said.contains("Spotify in Den and AirPlay in Kitchen") && said.contains("--anyway"), "{said}");
    }
}
