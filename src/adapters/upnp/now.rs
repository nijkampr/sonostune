//! Reading what the speaker plays out of its AVTransport replies.

use std::time::Duration;

use super::http::{endpoint, SoapError};
use crate::app::ports::SaidNo;
use super::xml::{attr, elements, tag};
use crate::domain::now::Quality;
use crate::domain::now::{art_from_speaker, art_url, parse_clock, spotify_art_on_web};
use crate::domain::{NowPlaying, Play, Source};
use crate::i18n::msg;

/// "http://192.168.1.20:1400", the speaker's own web address, for art that is
/// given as a path on the speaker.
pub fn base_url(address: &str) -> String {
    let (host, port) = endpoint(address);
    if host.contains(':') {
        format!("http://[{host}]:{port}")
    } else {
        format!("http://{host}:{port}")
    }
}

/// A line of metadata, or nothing when it is missing or empty.
fn field(meta: &str, name: &str) -> String {
    tag(meta, name).map(|v| v.trim().to_string()).unwrap_or_default()
}

/// Put the three replies together: GetPositionInfo, the transport state from
/// GetTransportInfo and GetMediaInfo. A file from sonostune still reads as a
/// stream here; the use case knows our own addresses.
pub fn now_playing(position: &str, transport: &str, media: &str, base: &str) -> NowPlaying {
    let track_uri = tag(position, "TrackURI").unwrap_or_default();
    let current_uri = tag(media, "CurrentURI").unwrap_or_default();
    let source = Source::from_uris(&current_uri, &track_uri, None);
    let meta = tag(position, "TrackMetaData").unwrap_or_default();
    let mut title = field(&meta, "dc:title");
    if title.is_empty() && source == Source::Radio {
        // a station's name is held with what was loaded, not with the track
        title = field(&tag(media, "CurrentURIMetaData").unwrap_or_default(), "dc:title");
    }
    // as long as the speaker holds the alarm chime as what plays (it does while an alarm rings or is snoozed), its address is no text for a person
    let chime = |uri: &str| crate::domain::alarm::is_chime_uri(uri);
    if (chime(&track_uri) || chime(&current_uri)) && (title.is_empty() || chime(&title)) {
        title = msg!("now-alarm-chime");
    }
    let mut artist = field(&meta, "dc:creator");
    if artist.is_empty() {
        artist = field(&meta, "r:streamContent");
    }
    let art_field = field(&meta, "upnp:albumArtURI");
    let nothing = Duration::ZERO;
    let length = |name: &str| tag(position, name).and_then(|v| parse_clock(&v)).filter(|d| *d > nothing);
    NowPlaying {
        title,
        artist,
        album: field(&meta, "upnp:album"),
        art: art_from_speaker(&source, art_url(&art_field, base), &track_uri, base),
        art_web: spotify_art_on_web(&source, &art_field),
        uri: if track_uri.is_empty() { current_uri } else { track_uri },
        state: Play::from_transport(transport),
        position: tag(position, "RelTime").and_then(|v| parse_clock(&v)),
        duration: length("TrackDuration"),
        quality: quality(&meta),
        ..Default::default()
    }
    .with_source(source)
}

/// The sound quality in the first <res> of a track, from its file type and its numbers only.
/// The rest of the tag (the address and what the speaker keeps in protocolInfo for a music service) is not read or kept.
fn quality(meta: &str) -> Option<Quality> {
    let res = *elements(meta, "res").first()?;
    let number = |name: &str| attr(res, name).and_then(|v| v.trim().parse::<u32>().ok());
    // protocolInfo is "protocol:network:file type:extras"
    let info = attr(res, "protocolInfo").unwrap_or_default();
    let mime = info.split(':').nth(2).unwrap_or_default();
    Quality::from_parts(mime, number("bitsPerSample"), number("sampleFrequency"), number("bitrate"))
}

/// An answer from the speaker becomes `SaidNo`; anything else (it couldn't be
/// reached) stays as it is.
pub fn plain(e: Box<dyn std::error::Error + Send + Sync>) -> Box<dyn std::error::Error + Send + Sync> {
    let Some(s) = e.downcast_ref::<SoapError>() else { return e };
    Box::new(SaidNo(match s.upnp {
        Some(701 | 711 | 712 | 713 | 714 | 715) => msg!("speaker-button-wrong-state"),
        _ => msg!("speaker-button-no"),
    }))
}

/// A sleep timer the speaker refused: it answered, so it is a no with a next step.
pub fn plain_sleep(e: Box<dyn std::error::Error + Send + Sync>) -> Box<dyn std::error::Error + Send + Sync> {
    if e.downcast_ref::<SoapError>().is_none() {
        return e;
    }
    Box::new(crate::app::sleep::SleepRefused)
}

/// The same for asking how long is left.
pub fn plain_sleep_read(e: Box<dyn std::error::Error + Send + Sync>) -> Box<dyn std::error::Error + Send + Sync> {
    if e.downcast_ref::<SoapError>().is_none() {
        return e;
    }
    Box::new(SaidNo(crate::app::sleep::cant_say()))
}

/// A failed read: if the speaker answered, say that it couldn't tell.
pub fn plain_read(e: Box<dyn std::error::Error + Send + Sync>) -> Box<dyn std::error::Error + Send + Sync> {
    if e.downcast_ref::<SoapError>().is_none() {
        return e;
    }
    Box::new(SaidNo(msg!("speaker-cant-say-playing")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::upnp::xml::escape;

    fn position(uri: &str, didl: &str, rel: &str, len: &str) -> String {
        format!(
            "<Track>1</Track><TrackDuration>{len}</TrackDuration><TrackMetaData>{}</TrackMetaData><TrackURI>{}</TrackURI><RelTime>{rel}</RelTime>",
            escape(didl),
            escape(uri)
        )
    }
    fn media(uri: &str, meta: &str) -> String {
        format!("<CurrentURI>{}</CurrentURI><CurrentURIMetaData>{}</CurrentURIMetaData>", escape(uri), escape(meta))
    }
    fn item(inner: &str) -> String {
        format!("<DIDL-Lite xmlns:dc=\"d\" xmlns:upnp=\"u\" xmlns:r=\"r\"><item id=\"-1\">{inner}</item></DIDL-Lite>")
    }
    const BASE: &str = "http://192.0.2.49:1400";

    #[test]
    fn a_spotify_track_in_the_queue_is_read_whole() {
        let didl = item(&format!(
            "<dc:title>Tom &amp; Jerry</dc:title><dc:creator>The &lt;Band&gt;</dc:creator><upnp:album>Cartoons</upnp:album><upnp:albumArtURI>{}</upnp:albumArtURI>",
            escape("/getaa?s=1&u=x-sonos-spotify%3aspotify%3atrack%3a1")
        ));
        let p = position("x-sonos-spotify:spotify%3atrack%3a1?sid=9", &didl, "0:01:23", "0:04:56");
        let n = now_playing(&p, "PLAYING", &media("x-rincon-queue:RINCON_X#0", ""), BASE);
        assert_eq!(n.source, Source::Spotify);
        assert_eq!((n.title.as_str(), n.artist.as_str(), n.album.as_str()), ("Tom & Jerry", "The <Band>", "Cartoons"));
        assert_eq!(n.art.as_deref(), Some("http://192.0.2.49:1400/getaa?s=1&u=x-sonos-spotify%3aspotify%3atrack%3a1"));
        assert_eq!((n.position, n.duration), (Some(Duration::from_secs(83)), Some(Duration::from_secs(296))));
        assert_eq!(n.state, Play::Playing);
        assert!(n.controls.next && n.controls.seek);
    }

    #[test]
    fn spotify_from_the_app_reads_as_spotify_with_art() {
        // the Spotify app plays through x-sonos-vli, and names its art on the internet
        let uri = "x-sonos-vli:RINCON_X01400:2,spotify:6f3a9c";
        let didl = item("<dc:title>Song</dc:title><dc:creator>Band</dc:creator><upnp:albumArtURI>https://i.scdn.co/image/ab67616d</upnp:albumArtURI>");
        let p = position(uri, &didl, "0:00:10", "0:03:00");
        let n = now_playing(&p, "PLAYING", &media(uri, ""), BASE);
        assert_eq!(n.source, Source::Spotify);
        assert_eq!(n.art.as_deref(), Some("http://192.0.2.49:1400/getaa?s=1&u=x-sonos-vli%3ARINCON_X01400%3A2%2Cspotify%3A6f3a9c"));
        assert_eq!(n.art_web.as_deref(), Some("https://i.scdn.co/image/ab67616d"), "the internet address is kept for when the speaker has no picture");
        // the speaker's own address for the art, with the & written as &amp; in the DIDL, stays as it is
        let didl = item("<dc:title>Song</dc:title><upnp:albumArtURI>/getaa?s=1&amp;u=x-sonos-vli%3aR</upnp:albumArtURI>");
        let p = position(uri, &didl, "0:00:10", "0:03:00");
        let n = now_playing(&p, "PLAYING", &media(uri, ""), BASE);
        assert_eq!((n.art.as_deref(), n.art_web), (Some("http://192.0.2.49:1400/getaa?s=1&u=x-sonos-vli%3aR"), None));
        // a speaker with no track address has nothing to ask for
        let p = position("", &didl_none(), "0:00:10", "0:03:00");
        assert_eq!(now_playing(&p, "PLAYING", &media(uri, ""), BASE).art, None);
    }

    fn didl_none() -> String {
        item("<dc:title>Song</dc:title>")
    }

    #[test]
    fn spotify_through_hls_reads_as_spotify() {
        let uri = "x-sonosapi-hls-static:spotify%3atrack%3a1?sid=12&flags=8232&sn=1";
        let p = position(uri, &item("<dc:title>Song</dc:title>"), "0:00:10", "0:03:00");
        let n = now_playing(&p, "PLAYING", &media(uri, ""), BASE);
        assert_eq!(n.source, Source::Spotify);
        assert!(n.art.as_deref().is_some_and(|a| a.starts_with("http://192.0.2.49:1400/getaa?s=1&u=x-sonosapi-hls-static%3A")));
    }

    #[test]
    fn a_tracks_quality_is_read_from_its_numbers_and_file_type() {
        let didl = item("<dc:title>T</dc:title><res protocolInfo=\"http-get:*:audio/flac:*\" bitsPerSample=\"24\" sampleFrequency=\"96000\" nrAudioChannels=\"2\">x-file-cifs://nas/a.flac</res>");
        let p = position("x-file-cifs://nas/a.flac", &didl, "0:00:01", "0:03:00");
        let n = now_playing(&p, "PLAYING", &media("x-rincon-queue:RINCON_X#0", ""), BASE);
        assert_eq!(n.quality.and_then(|q| q.text()).as_deref(), Some("FLAC, 24-bit, 96 kHz"));
        // a stream or a service track that gives no numbers and no file type says nothing
        let didl = item("<dc:title>T</dc:title><res protocolInfo=\"sonos.com-http:*:*:*\">x-sonos-http:secret</res>");
        let p = position("x-sonos-http:secret", &didl, "0:00:01", "0:03:00");
        assert_eq!(now_playing(&p, "PLAYING", &media("x-rincon-queue:RINCON_X#0", ""), BASE).quality, None);
        // no res at all
        let p = position("x-rincon-queue:RINCON_X#0", &item("<dc:title>T</dc:title>"), "0:00:01", "0:03:00");
        assert_eq!(now_playing(&p, "PLAYING", &media("x-rincon-queue:RINCON_X#0", ""), BASE).quality, None);
    }

    #[test]
    fn the_tv_has_no_track_details() {
        let p = position("x-sonos-htastream:RINCON_X:spdif", "", "NOT_IMPLEMENTED", "NOT_IMPLEMENTED");
        let n = now_playing(&p, "PLAYING", &media("x-sonos-htastream:RINCON_X:spdif", ""), BASE);
        assert_eq!(n.source, Source::Tv);
        assert_eq!((n.title.as_str(), n.art.clone(), n.position, n.duration), ("", None, None, None));
        assert_eq!(n.controls, Source::Tv.controls());
    }

    #[test]
    fn an_alarm_chime_is_named_not_shown_as_its_address() {
        let uri = "x-rincon-buzzer:0";
        for didl in [item("<dc:title>x-rincon-buzzer:0</dc:title>"), item(""), String::new()] {
            let p = position(uri, &didl, "0:00:05", "NOT_IMPLEMENTED");
            let n = now_playing(&p, "PLAYING", &media(uri, ""), BASE);
            assert_eq!(n.title, "The alarm (the Sonos chime)");
            assert!(!n.title.contains("buzzer"));
        }
        // the address is only on the transport
        let n = now_playing(&position("", "", "NOT_IMPLEMENTED", "NOT_IMPLEMENTED"), "PLAYING", &media("X-Rincon-Buzzer:0", ""), BASE);
        assert_eq!(n.title, "The alarm (the Sonos chime)");
        // a title the speaker really gave stays, and another address is left alone
        let named = item("<dc:title>Wake up</dc:title>");
        let n = now_playing(&position(uri, &named, "0:00:05", "NOT_IMPLEMENTED"), "PLAYING", &media(uri, ""), BASE);
        assert_eq!(n.title, "Wake up");
        let n = now_playing(&position("x-sonosapi-stream:s1", "", "0:00:05", "NOT_IMPLEMENTED"), "PLAYING", &media("x-sonosapi-stream:s1", ""), BASE);
        assert_eq!(n.title, "");
    }

    #[test]
    fn radio_shows_the_station_and_what_it_plays_now() {
        let didl = item("<dc:title>Radio 1</dc:title><r:streamContent>Artist - Song</r:streamContent>");
        let p = position("x-sonosapi-stream:s1?sid=254", &didl, "0:12:00", "0:00:00");
        let n = now_playing(&p, "PLAYING", &media("x-sonosapi-stream:s1?sid=254", ""), BASE);
        assert_eq!(n.source, Source::Radio);
        assert_eq!((n.title.as_str(), n.artist.as_str()), ("Radio 1", "Artist - Song"));
        assert_eq!(n.duration, None, "a live stream has no length");
    }

    #[test]
    fn a_radio_station_name_can_come_from_what_was_loaded() {
        let station = item("<dc:title>Jazz FM</dc:title>");
        let p = position("x-rincon-mp3radio://jazz.example/live", "", "0:00:05", "NOT_IMPLEMENTED");
        let n = now_playing(&p, "TRANSITIONING", &media("x-rincon-mp3radio://jazz.example/live", &station), BASE);
        assert_eq!((n.title.as_str(), n.state), ("Jazz FM", Play::Busy));
        let q = position("x-file-cifs://nas/a.flac", "", "0:00:05", "0:03:00");
        let n = now_playing(&q, "PLAYING", &media("x-rincon-queue:RINCON_X#0", &station), BASE);
        assert_eq!(n.title, "", "the queue's own name is not the track");
    }

    #[test]
    fn empty_and_missing_pieces_read_as_nothing_not_as_a_crash() {
        let n = now_playing("", "", "", BASE);
        assert_eq!(n, NowPlaying::default().with_source(Source::Nothing));
        let n = now_playing("<TrackMetaData>not xml at all", "STOPPED", "<CurrentURI>", BASE);
        assert_eq!((n.title.as_str(), n.source, n.state), ("", Source::Nothing, Play::Stopped));
        let p = position("x-rincon-queue:RINCON_X#0", &item("<dc:title></dc:title><dc:creator></dc:creator><r:streamContent>Fallback</r:streamContent>"), "bad", "bad");
        let n = now_playing(&p, "PAUSED_PLAYBACK", &media("x-rincon-queue:RINCON_X#0", ""), BASE);
        assert_eq!((n.artist.as_str(), n.position, n.duration, n.state), ("Fallback", None, None, Play::Paused));
    }

    #[test]
    fn art_that_is_not_a_web_address_is_dropped() {
        let didl = item("<upnp:albumArtURI>javascript:alert(1)</upnp:albumArtURI>");
        let p = position("x-rincon-queue:RINCON_X#0", &didl, "0:00:01", "0:03:00");
        assert_eq!(now_playing(&p, "PLAYING", &media("x-rincon-queue:RINCON_X#0", ""), BASE).art, None);
        let didl = item("<upnp:albumArtURI>https://i.scdn.co/image/abc</upnp:albumArtURI>");
        let p = position("x-rincon-queue:RINCON_X#0", &didl, "0:00:01", "0:03:00");
        let n = now_playing(&p, "PLAYING", &media("x-rincon-queue:RINCON_X#0", ""), BASE);
        assert_eq!(n.art.as_deref(), Some("https://i.scdn.co/image/abc"));
        assert_eq!(n.art_web, None, "only Spotify's own art is taken from the internet");
        // a Spotify track whose art is on another host, or http, has no internet picture either
        let uri = "x-sonos-vli:RINCON_X01400:2,spotify:6f3a9c";
        for art in ["https://i.scdn.co.evil.example/a", "http://i.scdn.co/a"] {
            let p = position(uri, &item(&format!("<upnp:albumArtURI>{art}</upnp:albumArtURI>")), "0:00:01", "0:03:00");
            assert_eq!(now_playing(&p, "PLAYING", &media(uri, ""), BASE).art_web, None, "{art}");
        }
    }

    #[test]
    fn the_speakers_own_address_has_a_port() {
        assert_eq!(base_url("192.168.1.20"), "http://192.168.1.20:1400");
        assert_eq!(base_url("127.0.0.1:5555"), "http://127.0.0.1:5555");
        assert_eq!(base_url("fe80::1"), "http://[fe80::1]:1400");
        assert_eq!(base_url("living-room.local"), "http://living-room.local:1400");
    }

    #[test]
    fn a_refusal_from_the_speaker_says_what_to_do() {
        let e = Box::new(SoapError { action: "Next".into(), http: 500, upnp: Some(711) });
        assert!(plain(e).to_string().contains("Sonos app"));
        let e = Box::new(SoapError { action: "Next".into(), http: 500, upnp: Some(401) });
        let said = plain(e);
        assert!(said.downcast_ref::<SaidNo>().is_some());
        assert_eq!(said.to_string(), "The speaker said no to that button right now. Check the Sonos app, then try again.");
        let busy = plain(Box::new(SoapError { action: "Pause".into(), http: 500, upnp: None }));
        assert!(busy.downcast_ref::<SaidNo>().is_some() && !busy.to_string().contains("HTTP"), "{busy}");
        let read = plain_read(Box::new(SoapError { action: "GetPositionInfo".into(), http: 500, upnp: None }));
        assert_eq!(read.to_string(), "The speaker couldn't say what it's playing right now. Check the Sonos app, then try again.");
        assert!(plain_read("can't reach 10.0.0.2: timed out".into()).downcast_ref::<SaidNo>().is_none());
        let down = plain("can't reach 10.0.0.2: timed out".into());
        assert!(down.downcast_ref::<SaidNo>().is_none(), "no answer is not a no");
        assert_eq!(down.to_string(), "can't reach 10.0.0.2: timed out");
    }
}
