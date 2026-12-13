//! What a speaker is playing right now, and which controls make sense for it.
//! Pure: the adapter reads the speaker and hands the pieces to this.

use std::time::Duration;

use crate::i18n::msg;

/// Where the sound comes from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Source {
    Tv,
    LineIn,
    /// The speaker's own play queue (a playlist, an album, your music library).
    Queue,
    Spotify,
    Radio,
    /// A file that sonostune serves from this computer.
    File,
    /// Any other web address.
    Stream,
    /// This room plays what another room plays. Holds that room's id.
    Following(String),
    #[default]
    Nothing,
}

impl Source {
    /// What one address means. `ours` is how our own file server's addresses start.
    pub fn classify(uri: &str, ours: Option<&str>) -> Source {
        let uri = uri.trim();
        let low = uri.to_ascii_lowercase();
        if uri.is_empty() {
            Source::Nothing
        } else if ours.is_some_and(|o| !o.is_empty() && uri.starts_with(o)) {
            // checked first: a file of ours can have any name, whatever it says
            Source::File
        } else if low.starts_with("x-sonos-htastream:") {
            Source::Tv
        } else if low.starts_with("x-rincon-stream:") {
            Source::LineIn
        } else if low.starts_with("x-rincon-queue:") {
            Source::Queue
        } else if low.starts_with("x-rincon:") {
            Source::Following(uri["x-rincon:".len()..].to_string())
        } else if low.starts_with("x-sonos-spotify:") || is_spotify_radio(&low) || is_spotify_connect(&low) || is_spotify_hls(&low) {
            Source::Spotify
        } else if ["x-rincon-mp3radio:", "x-sonosapi-stream:", "x-sonosapi-radio:", "x-sonosapi-hls:", "aac:", "hls-radio:"]
            .iter()
            .any(|p| low.starts_with(p))
        {
            Source::Radio
        } else if low.starts_with("x-file-cifs:") || low.starts_with("x-sonos-http:") {
            // a track out of the queue: the library on a computer or a music service
            Source::Queue
        } else {
            Source::Stream
        }
    }

    /// The source from what the speaker reports: the transport's address says
    /// what is loaded, the track's address says what is playing inside it.
    pub fn from_uris(current: &str, track: &str, ours: Option<&str>) -> Source {
        match Source::classify(current, ours) {
            Source::Queue => match Source::classify(track, ours) {
                Source::Spotify => Source::Spotify,
                _ => Source::Queue,
            },
            Source::Nothing => Source::classify(track, ours),
            other => other,
        }
    }

    /// A short name for a person to read.
    pub fn word(&self) -> String {
        msg!("source-word", source = self.key())
    }

    /// The fixed key the messages choose their words by. Never shown.
    pub fn key(&self) -> &'static str {
        match self {
            Source::Tv => "tv",
            Source::LineIn => "line-in",
            Source::Queue => "queue",
            Source::Spotify => "spotify",
            Source::Radio => "radio",
            Source::File => "file",
            Source::Stream => "stream",
            Source::Following(_) => "following",
            Source::Nothing => "nothing",
        }
    }

    /// Like `word`, with the words a person might not know explained. For text
    /// that says what is playing, not for a label inside another sentence.
    pub fn explained(&self) -> String {
        msg!("source-explained", source = self.key(), label = self.word())
    }

    /// What can be done with this source.
    pub fn controls(&self) -> Controls {
        match self {
            Source::Tv | Source::LineIn | Source::Following(_) | Source::Nothing => Controls::default(),
            Source::Radio => Controls { pause: true, ..Controls::default() },
            // an address we know nothing about: only pause, never a promise it can seek
            Source::Stream => Controls { pause: true, ..Controls::default() },
            Source::File => Controls { pause: true, seek: true, ..Controls::default() },
            Source::Queue | Source::Spotify => Controls { pause: true, next: true, previous: true, seek: true },
        }
    }
}

/// Which buttons make sense. A source that can't do something hides it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Controls {
    pub pause: bool,
    pub next: bool,
    pub previous: bool,
    pub seek: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Play {
    Playing,
    Paused,
    #[default]
    Stopped,
    /// Starting up or switching track.
    Busy,
}

impl Play {
    /// From the speaker's transport state (PLAYING, PAUSED_PLAYBACK, ...).
    pub fn from_transport(s: &str) -> Play {
        match s.trim().to_ascii_uppercase().as_str() {
            "PLAYING" => Play::Playing,
            "PAUSED_PLAYBACK" => Play::Paused,
            "TRANSITIONING" => Play::Busy,
            _ => Play::Stopped,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Play::Playing => "playing",
            Play::Paused => "paused",
            Play::Stopped => "stopped",
            Play::Busy => "starting",
        }
    }
}

/// Everything the speaker says about what it plays. Text the speaker didn't
/// give is empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NowPlaying {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// A full web address, ready to fetch.
    pub art: Option<String>,
    /// For Spotify: the picture on Spotify's own server, from the track details. Only ever tried after the speaker's
    /// own copy (`art`) gave nothing, and only when it passed `spotify_art_on_web`. Not shown in `now` or `--json`.
    pub art_web: Option<String>,
    /// The address of what's playing, as the speaker holds it.
    pub uri: String,
    pub source: Source,
    pub state: Play,
    pub position: Option<Duration>,
    pub duration: Option<Duration>,
    pub controls: Controls,
    /// How good what plays is, when the speaker's track details say. None when they don't: it is never guessed.
    pub quality: Option<Quality>,
}

/// What a track's details say about its sound: the kind of file, and how finely it is stored.
/// Each part is None when it was not given or looked wrong.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Quality {
    /// FLAC, MP3, AAC and so on. A fixed name, the same in every language.
    pub codec: Option<&'static str>,
    pub bits: Option<u32>,
    /// Samples per second.
    pub hz: Option<u32>,
    /// Thousands of bits per second.
    pub kbps: Option<u32>,
}

impl Quality {
    /// From the pieces of a track's `<res>`: the file type (the third field of protocolInfo), the bit depth, the
    /// sample rate and the bitrate in bytes per second, as the UPnP standard counts it. Numbers outside what audio
    /// can be are dropped. None when nothing is left.
    pub fn from_parts(mime: &str, bits: Option<u32>, hz: Option<u32>, bytes_per_second: Option<u32>) -> Option<Quality> {
        let q = Quality {
            codec: codec_of(mime),
            bits: bits.filter(|b| (8..=32).contains(b)),
            hz: hz.filter(|h| (8_000..=384_000).contains(h)),
            kbps: bytes_per_second.map(|b| b.saturating_mul(8) / 1000).filter(|k| (8..=3_200).contains(k)),
        };
        (q != Quality::default()).then_some(q)
    }

    /// "FLAC, 16-bit, 44.1 kHz": the parts that are known, and None when none are.
    pub fn text(&self) -> Option<String> {
        let mut parts = Vec::new();
        parts.extend(self.codec.map(str::to_string));
        parts.extend(self.bits.map(|b| msg!("quality-bits", bits = b)));
        parts.extend(self.hz.map(|h| msg!("quality-khz", khz = khz(h))));
        parts.extend(self.kbps.map(|k| msg!("quality-kbps", kbps = k)));
        (!parts.is_empty()).then(|| crate::i18n::list_comma(&parts))
    }
}

/// The name of a file type, for the types a person would know.
fn codec_of(mime: &str) -> Option<&'static str> {
    match mime.trim().to_ascii_lowercase().as_str() {
        "audio/flac" | "audio/x-flac" => Some("FLAC"),
        "audio/mpeg" | "audio/mp3" | "audio/x-mpeg" => Some("MP3"),
        "audio/mp4" | "audio/aac" | "audio/x-aac" | "audio/aacp" | "audio/x-m4a" => Some("AAC"),
        "audio/wav" | "audio/x-wav" | "audio/wave" | "audio/vnd.wave" => Some("WAV"),
        "audio/aiff" | "audio/x-aiff" => Some("AIFF"),
        "audio/ogg" | "application/ogg" => Some("Ogg"),
        "audio/alac" | "audio/x-alac" => Some("ALAC"),
        _ => None,
    }
}

/// 44100 is "44.1", 48000 is "48", 22050 is "22.05".
fn khz(hz: u32) -> String {
    let s = format!("{:.2}", f64::from(hz) / 1000.0);
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

impl NowPlaying {
    /// Settle the source once the controls are known to depend on it.
    pub fn with_source(mut self, source: Source) -> NowPlaying {
        self.controls = source.controls();
        self.source = source;
        self
    }

    /// Remove control characters from everything the speaker told us in words.
    pub fn sanitized(mut self) -> NowPlaying {
        for t in [&mut self.title, &mut self.artist, &mut self.album] {
            *t = clean_text(t);
        }
        if let Source::Following(id) = &mut self.source {
            *id = clean_text(id);
        }
        self
    }

    /// Our own file server's addresses are files, not just any stream.
    pub fn with_ours(self, ours: Option<&str>) -> NowPlaying {
        if self.source == Source::Stream && Source::classify(&self.uri, ours) == Source::File {
            return self.with_source(Source::File);
        }
        self
    }
}

/// "1:23", "1:02:03", "83" or "0:01:23.500" as a length of time. The speaker's
/// "NOT_IMPLEMENTED", an empty text, a negative number or a minute over 59
/// give None.
pub fn parse_clock(s: &str) -> Option<Duration> {
    let s = s.trim();
    let parts: Vec<&str> = s.split(':').collect();
    if s.is_empty() || parts.len() > 3 {
        return None;
    }
    let number = |p: &str| -> Option<u64> {
        if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        p.parse().ok()
    };
    let (last, rest) = parts.split_last()?;
    let (whole, fraction) = last.split_once('.').unwrap_or((last, ""));
    if !fraction.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut secs = number(whole)?;
    if parts.len() > 1 && secs > 59 {
        return None;
    }
    let mut unit = 60;
    for p in rest.iter().rev() {
        let n = number(p)?;
        if unit == 60 && parts.len() == 3 && n > 59 {
            return None;
        }
        secs = secs.checked_add(n.checked_mul(unit)?)?;
        unit = 3600;
    }
    Some(Duration::from_secs(secs))
}

/// "1:23", or "1:02:03" from an hour on.
pub fn clock(d: Duration) -> String {
    let s = d.as_secs();
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// "H:MM:SS", the way the speaker wants a time.
pub fn clock_for_speaker(d: Duration) -> String {
    let s = d.as_secs();
    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// Text from the speaker (a radio station chooses its own), safe to print:
/// control characters, escape sequences included, are removed. Letters from
/// any language stay.
pub fn clean_text(s: &str) -> String {
    s.chars().filter(|c| !c.is_control() && !is_spoofing(*c)).collect::<String>().trim().to_string()
}

/// Invisible characters that can reorder or hide text on screen: the
/// left-to-right and right-to-left marks and overrides, isolates, zero-width
/// spaces and joiners, line and paragraph separators, the soft hyphen, the
/// deprecated format controls, interlinear annotation marks, the byte order
/// mark and the invisible "tag" block.
fn is_spoofing(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{061C}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{2028}'..='\u{202E}'
            | '\u{2060}'
            | '\u{2066}'..='\u{206F}'
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{E0000}'..='\u{E007F}'
    )
}

/// Words of a source's address that say it is Spotify's radio: the scheme,
/// then "spotify", then a separator (a colon, or its escaped form).
fn is_spotify_radio(low: &str) -> bool {
    low.strip_prefix("x-sonosapi-radio:spotify").is_some_and(|rest| rest.starts_with(':') || rest.starts_with("%3a"))
}

/// What the Spotify app sends to a speaker: "x-sonos-vli:RINCON_X:2,spotify:abc". The part after the comma names the service.
fn is_spotify_connect(low: &str) -> bool {
    // one parser for these addresses: `Session::of`
    crate::domain::Session::of(low) == Some(crate::domain::Session::SpotifyApp)
}

/// A Spotify track the speaker streams itself: "x-sonosapi-hls-static:spotify%3atrack%3a1?sid=12". Another service
/// also uses these addresses, so it must be Spotify's own name in the path, or Spotify's service number (9 or 12).
fn is_spotify_hls(low: &str) -> bool {
    let Some(rest) = low.strip_prefix("x-sonosapi-hls-static:").or_else(|| low.strip_prefix("x-sonosapi-hls:")) else { return false };
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let named = path.strip_prefix("spotify").is_some_and(|r| r.starts_with(':') || r.starts_with("%3a"));
    named || query.split('&').any(|p| p == "sid=9" || p == "sid=12")
}

/// The speaker keeps its own copy of the art for what it plays, and hands it out on its own address. Spotify names its art
/// on the internet (https), which the window never fetches, so for Spotify the speaker's copy is asked for instead. `track`
/// is the address of what is playing; `art` is what `art_url` made of the track's own art.
pub fn art_from_speaker(source: &Source, art: Option<String>, track: &str, base: &str) -> Option<String> {
    let base = base.trim_end_matches('/');
    let on_speaker = art.as_deref().is_some_and(|a| a.len() > base.len() && a[..base.len()].eq_ignore_ascii_case(base) && a[base.len()..].starts_with('/'));
    let track = track.trim();
    if *source != Source::Spotify || on_speaker || track.is_empty() || track.chars().any(|c| c.is_control() || is_spoofing(c)) {
        return art;
    }
    let mut encoded = String::new();
    for b in track.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => encoded.push(b as char),
            _ => encoded.push_str(&format!("%{b:02X}")),
        }
    }
    Some(format!("{base}/getaa?s=1&u={encoded}"))
}

/// Where a picture may be fetched from. The speaker's address is for the speaker's own port, the web address for the one
/// host Spotify keeps its pictures on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArtAddress {
    Speaker(String),
    Web(String),
}

/// The one host Spotify's pictures are on.
pub const SPOTIFY_ART_HOST: &str = "i.scdn.co";

/// The picture address from a Spotify track's details, when it is safe to fetch: https, exactly Spotify's picture host,
/// port 443 or none, no user name, a path, and no fragment. Gives the address in a plain form (no port, no fragment).
/// Anything else, and any source but Spotify, is None.
pub fn spotify_art_on_web(source: &Source, raw: &str) -> Option<String> {
    let raw = raw.trim();
    if *source != Source::Spotify || raw.chars().any(|c| c.is_whitespace() || c.is_control() || c == '\\' || is_spoofing(c)) {
        return None;
    }
    let rest = raw.get(..8).filter(|p| p.eq_ignore_ascii_case("https://")).map(|_| &raw[8..])?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(end);
    let host = match authority.split_once(':') {
        Some((host, "443")) => host,
        Some(_) => return None,
        None => authority,
    };
    let tail = tail.split('#').next().unwrap_or_default();
    (host.eq_ignore_ascii_case(SPOTIFY_ART_HOST) && tail.starts_with('/') && tail.len() > 1).then(|| format!("https://{SPOTIFY_ART_HOST}{tail}"))
}

impl NowPlaying {
    /// The addresses to take the picture from, in the order to try them: the speaker's own copy, then (Spotify only) the
    /// picture on Spotify's server. A web address in `art` is not the speaker's and is left out. Empty: no picture.
    pub fn art_addresses(&self) -> Vec<ArtAddress> {
        let mut out = Vec::new();
        if let Some(a) = self.art.as_deref().filter(|a| !a.get(..8).is_some_and(|p| p.eq_ignore_ascii_case("https://"))) {
            out.push(ArtAddress::Speaker(a.to_string()));
        }
        // checked again here: the field can be set by anyone who builds a NowPlaying
        if let Some(w) = self.art_web.as_deref().and_then(|w| spotify_art_on_web(&self.source, w)) {
            out.push(ArtAddress::Web(w));
        }
        out
    }
}

/// An art address as it may be shown or written down: scheme, host, port and path, and no query. The query of a speaker's
/// picture address holds the address of what plays, which can carry the account serial number (`sn=`) in any spelling, so all of
/// it goes. The address the speaker is asked for keeps it.
pub fn art_for_show(art: &str) -> String {
    art.split(['?', '#']).next().unwrap_or_default().to_string()
}

/// A web address for the album art. `base` is the speaker's own address
/// ("http://192.168.1.20:1400"), for art given as a path on the speaker.
/// Anything that isn't a web address or such a path gives None.
pub fn art_url(raw: &str, base: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() || raw.chars().any(|c| c.is_whitespace() || c.is_control() || is_spoofing(c)) {
        return None;
    }
    let low = raw.to_ascii_lowercase();
    if low.starts_with("http://") || low.starts_with("https://") {
        let rest = &raw[low.find("://")? + 3..];
        return (!rest.is_empty() && !rest.starts_with('/')).then(|| raw.to_string());
    }
    if raw.starts_with('/') && !raw.starts_with("//") {
        return Some(format!("{}{raw}", base.trim_end_matches('/')));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const OURS: Option<&str> = Some("http://192.0.2.9:5000/");

    #[test]
    fn every_address_has_a_source() {
        let c = |u| Source::classify(u, OURS);
        assert_eq!(c("x-sonos-htastream:RINCON_X:spdif"), Source::Tv);
        assert_eq!(c("x-rincon-stream:RINCON_X"), Source::LineIn);
        assert_eq!(c("x-rincon-queue:RINCON_X#0"), Source::Queue);
        assert_eq!(c("x-sonos-spotify:spotify%3atrack%3a123?sid=9"), Source::Spotify);
        assert_eq!(c("x-sonosapi-radio:spotify%3aartistRadio%3a1"), Source::Spotify, "spotify radio is still spotify");
        assert_eq!(c("x-sonosapi-radio:spotify:artistRadio:1"), Source::Spotify);
        assert_eq!(c("X-SONOSAPI-RADIO:SPOTIFY%3Aartist"), Source::Spotify);
        assert_eq!(c("x-sonosapi-radio:spotifyfoo"), Source::Radio, "a word that merely starts with spotify");
        assert_eq!(c("x-sonosapi-radio:spotify"), Source::Radio, "no delimiter, no id");
        assert_eq!(c("x-sonos-spotifyfoo:1"), Source::Stream);
        assert_eq!(c("x-sonos-vli:RINCON_X01400:2,spotify:6f3a9c"), Source::Spotify, "playing from the Spotify app");
        assert_eq!(c("X-SONOS-VLI:RINCON_X01400:2,SPOTIFY%3A6f3a"), Source::Spotify);
        assert_eq!(c("x-sonos-vli:RINCON_X01400:2,amazon:6f3a9c"), Source::Stream, "another service");
        assert_eq!(c("x-sonos-vli:RINCON_X01400:2,notspotify:1"), Source::Stream);
        assert_eq!(c("x-sonos-vli:spotify:1"), Source::Stream, "no service part after a comma");
        assert_eq!(c("x-sonosapi-hls-static:spotify%3atrack%3a1?sid=12&flags=8232&sn=1"), Source::Spotify);
        assert_eq!(c("x-sonosapi-hls-static:ST%3a1?sid=12&flags=8"), Source::Spotify, "Spotify's service number");
        assert_eq!(c("x-sonosapi-hls-static:ST%3a1?sid=9"), Source::Spotify);
        assert_eq!(c("x-sonosapi-hls-static:ST%3a1?sid=129"), Source::Stream, "another service number");
        assert_eq!(c("x-sonosapi-hls-static:ST%3a1?sid=254"), Source::Stream);
        assert_eq!(c("x-sonosapi-hls-static:spotifyfoo?sid=254"), Source::Stream);
        assert_eq!(c("x-sonosapi-hls:spotify%3atrack%3a1"), Source::Spotify);
        assert_eq!(c("x-sonosapi-hls:r%3a123?sid=9&flags=8"), Source::Spotify, "Spotify's number on the plain hls address");
        assert_eq!(c("x-sonosapi-hls-static:ST%3a1?SID=12&flags=8"), Source::Spotify, "the key in capitals");
        assert_eq!(c("x-sonosapi-hls:r%3a123?SID=9"), Source::Spotify);
        assert_eq!(c("x-sonosapi-hls:r%3a123?sid=90"), Source::Radio);
        assert_eq!(c("x-sonosapi-hls:r%3a123?sid=254"), Source::Radio, "radio stays radio");
        assert_eq!(c("x-rincon-mp3radio://stream.example/live"), Source::Radio);
        assert_eq!(c("x-sonosapi-stream:s1234?sid=254"), Source::Radio);
        assert_eq!(c("x-sonosapi-radio:ST%3a1"), Source::Radio);
        assert_eq!(c("aac://stream.example/live"), Source::Radio);
        assert_eq!(c("hls-radio://stream.example/live.m3u8"), Source::Radio);
        assert_eq!(c("http://192.0.2.9:5000/song.flac"), Source::File);
        assert_eq!(c("http://192.0.2.9:5000/spotify-mix.flac"), Source::File, "our own file, whatever its name says");
        assert_eq!(c("http://stream.example/spotify/live.mp3"), Source::Stream, "spotify in a path is not Spotify");
        assert_eq!(c("x-rincon-mp3radio://spotify.example/live"), Source::Radio);
        assert_eq!(c("https://evil.example/?u=x-sonos-spotify:1"), Source::Stream);
        assert_eq!(c("http://stream.example/live.mp3"), Source::Stream);
        assert_eq!(c("https://stream.example/live.mp3"), Source::Stream);
        assert_eq!(c("x-rincon:RINCON_OTHER01400"), Source::Following("RINCON_OTHER01400".into()));
        assert_eq!(c("x-file-cifs://nas/music/a.flac"), Source::Queue);
        assert_eq!(c(""), Source::Nothing);
        assert_eq!(c("   "), Source::Nothing);
    }

    #[test]
    fn weird_addresses_do_not_panic_or_match_by_accident() {
        assert_eq!(Source::classify("X-SONOS-HTASTREAM:RINCON_X:spdif", None), Source::Tv, "case does not matter");
        assert_eq!(Source::classify("http://192.0.2.9:5000/song.flac", None), Source::Stream, "no file server known");
        assert_eq!(Source::classify("http://192.0.2.9:5000/song.flac", Some("")), Source::Stream, "an empty prefix matches nothing");
        assert_eq!(Source::classify("http://192.0.2.99:5000/song.flac", OURS), Source::Stream, "another computer's server");
        assert_eq!(Source::classify("x-rincon:", None), Source::Following(String::new()));
        assert_eq!(Source::classify("ünïcode://日本語", None), Source::Stream);
    }

    #[test]
    fn a_queue_holding_spotify_is_spotify() {
        let from = |cur, track| Source::from_uris(cur, track, OURS);
        assert_eq!(from("x-rincon-queue:RINCON_X#0", "x-sonos-spotify:spotify%3atrack%3a1"), Source::Spotify);
        assert_eq!(from("x-rincon-queue:RINCON_X#0", "x-file-cifs://nas/a.flac"), Source::Queue);
        assert_eq!(from("x-rincon-queue:RINCON_X#0", ""), Source::Queue);
        assert_eq!(from("x-sonos-htastream:RINCON_X:spdif", "x-sonos-htastream:RINCON_X:spdif"), Source::Tv);
        assert_eq!(from("", "http://192.0.2.9:5000/a.flac"), Source::File, "the track's own address when nothing is loaded");
        assert_eq!(from("", ""), Source::Nothing);
    }

    #[test]
    fn controls_follow_the_source() {
        let c = |s: Source| s.controls();
        let none = Controls::default();
        assert_eq!(c(Source::Tv), none);
        assert_eq!(c(Source::LineIn), none);
        assert_eq!(c(Source::Following("X".into())), none);
        assert_eq!(c(Source::Nothing), none);
        assert_eq!(c(Source::Radio), Controls { pause: true, next: false, previous: false, seek: false });
        assert_eq!(c(Source::File), Controls { pause: true, next: false, previous: false, seek: true });
        assert_eq!(c(Source::Stream), Controls { pause: true, next: false, previous: false, seek: false });
        assert_eq!(c(Source::Queue), Controls { pause: true, next: true, previous: true, seek: true });
        assert_eq!(c(Source::Spotify), c(Source::Queue));
    }

    #[test]
    fn the_transport_state_becomes_a_word() {
        assert_eq!(Play::from_transport("PLAYING"), Play::Playing);
        assert_eq!(Play::from_transport(" paused_playback "), Play::Paused);
        assert_eq!(Play::from_transport("TRANSITIONING"), Play::Busy);
        assert_eq!(Play::from_transport("STOPPED"), Play::Stopped);
        assert_eq!(Play::from_transport("NO_MEDIA_PRESENT"), Play::Stopped);
        assert_eq!(Play::from_transport(""), Play::Stopped);
    }

    #[test]
    fn a_stream_on_our_own_server_turns_into_a_file() {
        let n = NowPlaying { uri: "http://192.0.2.9:5000/a.flac".into(), ..Default::default() }.with_source(Source::Stream);
        assert_eq!(n.clone().with_ours(None).source, Source::Stream);
        assert_eq!(n.clone().with_ours(OURS).source, Source::File);
        assert_eq!(n.with_ours(OURS).controls, Source::File.controls());
        let tv = NowPlaying { uri: "x-sonos-htastream:X:spdif".into(), ..Default::default() }.with_source(Source::Tv);
        assert_eq!(tv.with_ours(OURS).source, Source::Tv);
    }

    #[test]
    fn text_from_the_speaker_loses_control_characters_but_not_letters() {
        assert_eq!(clean_text("\x1b[31mRed\x1b[0m"), "[31mRed[0m", "the escape itself is gone, so nothing can steer the terminal");
        assert_eq!(clean_text("a\x07b\x00c\r\nd\u{9b}e\x7f"), "abcde");
        assert_eq!(clean_text("Beyoncé – Café del Mar 日本語 🎵"), "Beyoncé – Café del Mar 日本語 🎵");
        assert_eq!(clean_text("  padded \t"), "padded");
        assert_eq!(clean_text("gnp\u{202E}.exe\u{202C} \u{2066}x\u{2069}"), "gnp.exe x", "bidi overrides and isolates");
        assert_eq!(clean_text("a\u{200B}b\u{200C}c\u{200D}d\u{200E}e\u{200F}f\u{2060}g\u{FEFF}h"), "abcdefgh", "zero-width characters");
        assert_eq!(clean_text("\u{202A}\u{202B}\u{202D}\u{2067}\u{2068}"), "");
        assert_eq!(clean_text("\u{200B}\u{FEFF}"), "");
        let hidden = ['\u{00AD}', '\u{061C}', '\u{180E}', '\u{2028}', '\u{2029}', '\u{FFF9}', '\u{FFFA}', '\u{FFFB}'];
        let ranges = ['\u{200B}'..='\u{200F}', '\u{202A}'..='\u{202E}', '\u{2060}'..='\u{2060}', '\u{2066}'..='\u{2069}', '\u{206A}'..='\u{206F}', '\u{E0000}'..='\u{E007F}'];
        for c in hidden.into_iter().chain(ranges.into_iter().flatten()) {
            assert_eq!(clean_text(&format!("a{c}b")), "ab", "U+{:04X} must go", c as u32);
        }
        assert_eq!(clean_text("Zoë – Ünïcode 日本語 ñ ß ‘quoted’ …"), "Zoë – Ünïcode 日本語 ñ ß ‘quoted’ …", "ordinary punctuation and letters stay");
        assert_eq!(clean_text("a\u{00A0}b"), "a\u{00A0}b", "a non-breaking space is visible, it stays");
        let n = NowPlaying { title: "\x1b]0;pwned\x07Song".into(), artist: "A\x1b[2Jrtist".into(), album: "Älbum\n".into(), ..Default::default() }.sanitized();
        assert_eq!((n.title.as_str(), n.artist.as_str(), n.album.as_str()), ("]0;pwnedSong", "A[2Jrtist", "Älbum"));
        assert!(![&n.title, &n.artist, &n.album].iter().any(|t| t.chars().any(char::is_control)));
        assert_eq!(art_url("http://a.example/\x1b[2J", "http://h:1400"), None);
        for c in ['\u{202E}', '\u{2066}', '\u{200B}', '\u{FEFF}', '\u{2060}', '\u{E0041}'] {
            assert_eq!(art_url(&format!("http://a.example/a{c}.jpg"), "http://h:1400"), None, "U+{:04X} in an address", c as u32);
            assert_eq!(art_url(&format!("/getaa{c}?s=1"), "http://h:1400"), None, "U+{:04X} in a speaker path", c as u32);
        }
    }

    #[test]
    fn times_are_read_the_way_people_and_speakers_write_them() {
        let s = Duration::from_secs;
        assert_eq!(parse_clock("0:01:23"), Some(s(83)));
        assert_eq!(parse_clock("1:23"), Some(s(83)));
        assert_eq!(parse_clock("83"), Some(s(83)));
        assert_eq!(parse_clock("1:02:03"), Some(s(3723)));
        assert_eq!(parse_clock(" 0:00:00 "), Some(s(0)));
        assert_eq!(parse_clock("0:01:23.500"), Some(s(83)));
        assert_eq!(parse_clock("120"), Some(s(120)), "plain seconds may pass a minute");
        assert_eq!(parse_clock("NOT_IMPLEMENTED"), None);
        assert_eq!(parse_clock(""), None);
        assert_eq!(parse_clock("  "), None);
        assert_eq!(parse_clock("1:75"), None);
        assert_eq!(parse_clock("1:61:00"), None);
        assert_eq!(parse_clock("-5"), None);
        assert_eq!(parse_clock("1:-5"), None);
        assert_eq!(parse_clock("1::5"), None);
        assert_eq!(parse_clock(":30"), None);
        assert_eq!(parse_clock("1:2:3:4"), None);
        assert_eq!(parse_clock("1.5.5"), None);
        assert_eq!(parse_clock("one"), None);
        assert_eq!(parse_clock("99999999999999999999"), None, "too big for a number");
    }

    #[test]
    fn times_are_written_for_people_and_for_the_speaker() {
        let s = Duration::from_secs;
        assert_eq!(clock(s(0)), "0:00");
        assert_eq!(clock(s(83)), "1:23");
        assert_eq!(clock(s(3599)), "59:59");
        assert_eq!(clock(s(3723)), "1:02:03");
        assert_eq!(clock_for_speaker(s(83)), "0:01:23");
        assert_eq!(clock_for_speaker(s(3723)), "1:02:03");
        assert_eq!(parse_clock(&clock_for_speaker(s(4000))), Some(s(4000)));
    }

    #[test]
    fn spotify_art_comes_from_the_speaker_not_the_internet() {
        let base = "http://192.168.1.20:1400";
        let track = "x-sonos-vli:RINCON_X01400:2,spotify:6f3a";
        let want = "http://192.168.1.20:1400/getaa?s=1&u=x-sonos-vli%3ARINCON_X01400%3A2%2Cspotify%3A6f3a";
        let web = Some("https://i.scdn.co/image/abc".to_string());
        assert_eq!(art_from_speaker(&Source::Spotify, web.clone(), track, base).as_deref(), Some(want), "an internet address is swapped for the speaker's copy");
        assert_eq!(art_from_speaker(&Source::Spotify, None, track, base).as_deref(), Some(want), "no art named: ask the speaker anyway");
        let own = Some("http://192.168.1.20:1400/getaa?s=1&u=x".to_string());
        assert_eq!(art_from_speaker(&Source::Spotify, own.clone(), track, base), own, "art on the speaker stays");
        let lookalike = Some("http://192.168.1.20:14000/x".to_string());
        assert_eq!(art_from_speaker(&Source::Spotify, lookalike, track, base).as_deref(), Some(want), "another port is not the speaker");
        assert_eq!(art_from_speaker(&Source::Spotify, web.clone(), "", base), web, "nothing to ask for");
        assert_eq!(art_from_speaker(&Source::Spotify, None, "a\u{1b}b", base), None, "no control characters in an address");
        assert_eq!(art_from_speaker(&Source::Radio, web.clone(), track, base), web, "only Spotify is rewritten");
        assert_eq!(art_from_speaker(&Source::Queue, None, track, base), None);
        let q = art_from_speaker(&Source::Spotify, None, "x-sonos-spotify:spotify%3atrack%3a1?sid=9&flags=8232", "http://192.168.1.20:1400/").unwrap();
        assert_eq!(q, "http://192.168.1.20:1400/getaa?s=1&u=x-sonos-spotify%3Aspotify%253atrack%253a1%3Fsid%3D9%26flags%3D8232");
        assert!(art_url(&q, base).is_some(), "what we build is a plain address");
    }

    #[test]
    fn spotify_art_on_the_web_is_only_taken_from_spotifys_own_host_over_https() {
        let ok = |raw: &str| spotify_art_on_web(&Source::Spotify, raw);
        let want = Some("https://i.scdn.co/image/ab67616d".to_string());
        assert_eq!(ok("https://i.scdn.co/image/ab67616d"), want);
        assert_eq!(ok(" HTTPS://I.SCDN.CO:443/image/ab67616d#x "), want, "case, port 443 and a fragment do not matter");
        assert_eq!(ok("https://i.scdn.co/image/a?b=c").as_deref(), Some("https://i.scdn.co/image/a?b=c"));
        for bad in [
            "http://i.scdn.co/image/a",
            "https://i.scdn.co.evil.example/image/a",
            "https://evil.example/i.scdn.co/image/a",
            "https://evil-i.scdn.co/image/a",
            "https://scdn.co/image/a",
            "https://a.i.scdn.co/image/a",
            "https://i.scdn.co@evil.example/image/a",
            "https://evil.example@i.scdn.co/image/a",
            "https://i.scdn.co:8443/image/a",
            "https://i.scdn.co:/image/a",
            "https://i.scdn.co./image/a",
            "https://i.scdn.co\\@evil.example/a",
            "https://i.scdn.co",
            "https://i.scdn.co/",
            "https://i.scdn.co?x=/a",
            "//i.scdn.co/image/a",
            "/image/a",
            "https://i.scdn.co/image/a b",
            "https://i.scdn.co/image/a\u{1b}",
            "",
        ] {
            assert_eq!(ok(bad), None, "{bad:?}");
        }
        // decided by the kind of source, not by the address
        for s in [Source::Radio, Source::Queue, Source::Stream, Source::File, Source::Nothing] {
            assert_eq!(spotify_art_on_web(&s, "https://i.scdn.co/image/a"), None, "{s:?}");
        }
    }

    #[test]
    fn the_speaker_is_asked_first_and_spotifys_server_second() {
        let spotify = |art: Option<&str>, web: Option<&str>| NowPlaying { art: art.map(String::from), art_web: web.map(String::from), ..Default::default() }.with_source(Source::Spotify);
        let own = "http://192.168.1.20:1400/getaa?s=1&u=x";
        let web = "https://i.scdn.co/image/abc";
        assert_eq!(spotify(Some(own), Some(web)).art_addresses(), vec![ArtAddress::Speaker(own.into()), ArtAddress::Web(web.into())]);
        assert_eq!(spotify(Some(own), None).art_addresses(), vec![ArtAddress::Speaker(own.into())]);
        assert_eq!(spotify(None, Some(web)).art_addresses(), vec![ArtAddress::Web(web.into())]);
        assert_eq!(spotify(None, None).art_addresses(), vec![]);
        // a web address that does not pass the check is never offered, even when it was set by hand
        assert_eq!(spotify(Some(own), Some("https://evil.example/a")).art_addresses(), vec![ArtAddress::Speaker(own.into())]);
        // the fallback is https only: the same address over http is never offered
        assert_eq!(spotify(Some(own), Some("http://i.scdn.co/image/abc")).art_addresses(), vec![ArtAddress::Speaker(own.into())]);
        assert_eq!(spotify(None, Some("http://i.scdn.co/image/abc")).art_addresses(), vec![]);
        // art on the web in the speaker's field is not the speaker's
        assert_eq!(spotify(Some(web), None).art_addresses(), vec![]);
        // another source never gets the web address
        let radio = NowPlaying { art: Some(own.into()), art_web: Some(web.into()), ..Default::default() }.with_source(Source::Radio);
        assert_eq!(radio.art_addresses(), vec![ArtAddress::Speaker(own.into())]);
    }

    #[test]
    fn the_account_serial_never_shows_in_an_art_address() {
        // plain, double-encoded, an encoded separator and encoded key letters: none of them gets through
        for q in ["sn=SECRET1", "u=x%3Fsid%3D9%26sn%3DSECRET1", "u=x%253Fsn%253DSECRET1", "u=x%3Bsn%3DSECRET1", "u=x%26%73n%3DSECRET1", "u=x&SN=SECRET1"] {
            let shown = art_for_show(&format!("http://h:1400/getaa?s=1&{q}"));
            assert_eq!(shown, "http://h:1400/getaa", "{q}");
        }
        assert_eq!(art_for_show("https://i.scdn.co/image/abc?sn=SECRET1#top"), "https://i.scdn.co/image/abc");
        assert_eq!(art_for_show("http://h:1400/a.jpg"), "http://h:1400/a.jpg", "no query, nothing to cut");
        assert_eq!(art_for_show("http://h:1400/ä"), "http://h:1400/ä");
        assert_eq!(art_for_show(""), "");
        // the address we ask the speaker for keeps it
        let ask = art_from_speaker(&Source::Spotify, None, "x-sonos-spotify:spotify%3atrack%3a1?sid=9&sn=SECRET1", "http://h:1400").unwrap();
        assert!(ask.contains("sn%3DSECRET1"), "{ask}");
        assert_eq!(art_for_show(&ask), "http://h:1400/getaa");
    }

    #[test]
    fn quality_says_what_is_known_and_nothing_more() {
        let q = Quality::from_parts("audio/flac", Some(16), Some(44100), None).unwrap();
        assert_eq!(q.text().as_deref(), Some("FLAC, 16-bit, 44.1 kHz"));
        let q = Quality::from_parts("AUDIO/MPEG", None, Some(48000), Some(40000)).unwrap();
        assert_eq!(q.text().as_deref(), Some("MP3, 48 kHz, 320 kbps"));
        assert_eq!(Quality::from_parts("audio/flac", None, None, None).unwrap().text().as_deref(), Some("FLAC"));
        assert_eq!(Quality::from_parts("*", None, Some(22050), None).unwrap().text().as_deref(), Some("22.05 kHz"));
        // nothing known, or only nonsense: nothing is said
        assert_eq!(Quality::from_parts("*", None, None, None), None);
        assert_eq!(Quality::from_parts("application/x-secret", Some(0), Some(5), Some(1)), None);
        assert_eq!(Quality::from_parts("", Some(64), Some(9_999_999), Some(u32::MAX)), None);
        crate::i18n::tests::in_language("xx", || {
            let q = Quality::from_parts("audio/flac", Some(16), Some(44100), None).unwrap();
            assert_eq!(q.text().as_deref(), Some("xx: xx: FLAC, xx: 16-bit, xx: 44.1 kHz"));
        });
        // one part out of range is dropped, the rest stays
        assert_eq!(Quality::from_parts("audio/flac", Some(99), Some(96000), None).unwrap().text().as_deref(), Some("FLAC, 96 kHz"));
    }

    #[test]
    fn album_art_is_resolved_against_the_speaker() {
        let base = "http://192.168.1.20:1400";
        assert_eq!(art_url("/getaa?s=1&u=x-sonos-spotify%3a1", base).as_deref(), Some("http://192.168.1.20:1400/getaa?s=1&u=x-sonos-spotify%3a1"));
        assert_eq!(art_url("/getaa?s=1", "http://192.168.1.20:1400/").as_deref(), Some("http://192.168.1.20:1400/getaa?s=1"));
        assert_eq!(art_url("https://i.scdn.co/image/abc", base).as_deref(), Some("https://i.scdn.co/image/abc"));
        assert_eq!(art_url("HTTP://cdn.example/a.jpg", base).as_deref(), Some("HTTP://cdn.example/a.jpg"));
        assert_eq!(art_url("", base), None);
        assert_eq!(art_url("   ", base), None);
        assert_eq!(art_url("getaa?s=1", base), None, "a bare relative path is not a speaker path");
        assert_eq!(art_url("//evil.example/a.jpg", base), None, "no borrowing another host");
        assert_eq!(art_url("javascript:alert(1)", base), None);
        assert_eq!(art_url("file:///etc/passwd", base), None);
        assert_eq!(art_url("http://", base), None);
        assert_eq!(art_url("http:///x", base), None);
        assert_eq!(art_url("/a b", base), None, "spaces can't be in an address");
    }
}
