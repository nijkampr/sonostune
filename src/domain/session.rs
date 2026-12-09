//! A session another app started on the speaker (the Spotify app, AirPlay). The speaker holds it as a link
//! to that app, not as music it can load again, so sonostune can't put it back after it has been interrupted.
//! Pure: reads only the start of the address, never what is in it.

use crate::i18n::msg;

/// Which app started the session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Session {
    SpotifyApp,
    AirPlay,
    /// Another app. We don't know which.
    OtherApp,
}

impl Session {
    /// The session an address stands for, or none when it is something the speaker can load again. This is the one place
    /// that reads such an address (`Source::classify` asks it too). Only the scheme and the one word that names the app are
    /// read: "x-sonos-vli:RINCON_X:2,spotify:abc" is the Spotify app. A word with no ":" or "%3a" after it is no name.
    pub fn of(uri: &str) -> Option<Session> {
        let low = uri.trim().to_ascii_lowercase();
        let rest = low.strip_prefix("x-sonos-vli:")?;
        let named = rest.split_once(',').and_then(|(_, after)| {
            let end = after.find([':', '%'])?;
            after[end..].starts_with(':').then_some(&after[..end]).or_else(|| after[end..].starts_with("%3a").then_some(&after[..end]))
        });
        Some(match named {
            Some("spotify") => Session::SpotifyApp,
            Some("airplay") => Session::AirPlay,
            _ => Session::OtherApp,
        })
    }

    /// The fixed key the messages choose their words by. Never shown.
    pub fn key(self) -> &'static str {
        match self {
            Session::SpotifyApp => "spotify",
            Session::AirPlay => "airplay",
            Session::OtherApp => "other",
        }
    }

    /// What a person calls it.
    pub fn word(self) -> String {
        msg!("session-word", app = self.key())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_speaker_links_to_the_app_and_that_cant_be_loaded_again() {
        assert_eq!(Session::of("x-sonos-vli:RINCON_X01400:2,spotify:6f3a9c"), Some(Session::SpotifyApp));
        assert_eq!(Session::of("X-SONOS-VLI:RINCON_X01400:2,SPOTIFY%3A6f3a"), Some(Session::SpotifyApp));
        assert_eq!(Session::of("  x-sonos-vli:RINCON_X01400:1,airplay:abc"), Some(Session::AirPlay));
        assert_eq!(Session::of("x-sonos-vli:RINCON_X01400:3,amazon:abc"), Some(Session::OtherApp));
        assert_eq!(Session::of("x-sonos-vli:RINCON_X01400:3"), Some(Session::OtherApp), "no app named");
        assert_eq!(Session::of("x-sonos-vli:RINCON_X01400:2,spotify"), Some(Session::OtherApp), "no id after the name: not named");
        assert_eq!(Session::of("x-sonos-vli:RINCON_X01400:2,notspotify:1"), Some(Session::OtherApp));
        assert_eq!(Session::of("x-sonos-vli:spotify:1"), Some(Session::OtherApp), "no comma");
    }

    #[test]
    fn what_the_speaker_can_load_again_is_not_a_session() {
        for uri in ["", "x-rincon-queue:RINCON_X#0", "x-sonos-htastream:RINCON_X:spdif", "x-rincon-stream:RINCON_X", "x-sonos-spotify:spotify%3atrack%3a1", "x-rincon-mp3radio://s.example/live", "http://h/x-sonos-vli:a,spotify:b", "x-sonos-vlifoo:1,spotify:2"] {
            assert_eq!(Session::of(uri), None, "{uri}");
        }
    }

    #[test]
    fn the_keys_are_fixed_and_never_words() {
        assert_eq!([Session::SpotifyApp, Session::AirPlay, Session::OtherApp].map(Session::key), ["spotify", "airplay", "other"]);
    }
}
