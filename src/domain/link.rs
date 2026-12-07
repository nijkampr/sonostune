//! A web link to play: a radio stream or a direct audio link. Checking what
//! was typed, picking the first stream out of a playlist, and the address and
//! title the speaker is given. Pure text work: nothing here touches the network.

use super::now::clean_text;

/// A web address we may hand to a speaker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    /// The address as it goes to the speaker, with the scheme in lower case.
    pub url: String,
    pub https: bool,
    pub host: String,
    pub port: u16,
    /// The path and the query, always starting with a slash.
    pub path: String,
}

/// What the end of the address says the link is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// .m3u, .m3u8 or .pls: a list with the stream's address inside.
    Playlist,
    /// .mp3, .flac and the like: one song with a start and an end.
    File,
    /// Anything else: most likely a radio stream that never ends.
    Stream,
}

/// What a server says the thing at the address is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Content {
    Audio,
    Playlist,
}

const FILE_EXTENSIONS: [&str; 10] = ["mp3", "aac", "m4a", "flac", "wav", "ogg", "opus", "wma", "aif", "aiff"];

/// True when the text names a place on the web or some other kind of address,
/// so it is not a path on this computer.
pub fn looks_like_link(text: &str) -> bool {
    text.trim().contains("://")
}

/// Read what a person typed or pasted. Only http and https links are taken.
pub fn parse(input: &str) -> Result<Link, String> {
    let text = input.trim();
    if text.is_empty() {
        return Err("Paste a link first. It starts with http:// or https://, for example the stream link of a radio station.".into());
    }
    let (https, rest) = match text.split_once("://") {
        Some((s, r)) if s.eq_ignore_ascii_case("http") => (false, r),
        Some((s, r)) if s.eq_ignore_ascii_case("https") => (true, r),
        Some(_) => return Err("Only web links work here, ones that start with http:// or https://. Copy the link of the stream from the station's website and try again.".into()),
        None => return Err("That doesn't look like a web link. A link starts with http:// or https://. Copy it from the station's website and try again.".into()),
    };
    let bad = || format!("That link isn't complete: {text}. Copy the whole link from the station's website, from http:// or https:// to the end, and try again.");
    if rest.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(bad());
    }
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(end);
    if authority.contains('@') {
        return Err("Links with a user name and password in them aren't supported. Look for the stream link without the login part, and try again.".into());
    }
    let (host, port) = match authority.strip_prefix('[').and_then(|a| a.split_once(']')) {
        Some((h, after)) => (h, after.strip_prefix(':').or(after.is_empty().then_some("")).ok_or_else(bad)?),
        None => match authority.rsplit_once(':') {
            Some((h, p)) if !h.contains(':') => (h, p),
            _ => (authority, ""),
        },
    };
    let default = if https { 443 } else { 80 };
    let port = if port.is_empty() { default } else { port.parse::<u16>().ok().filter(|p| *p != 0).ok_or_else(bad)? };
    if host.is_empty() || host.contains(['[', ']']) {
        return Err(bad());
    }
    let tail = tail.split('#').next().unwrap_or("");
    let path = if tail.starts_with('/') { tail.to_string() } else { format!("/{tail}") };
    let scheme = if https { "https" } else { "http" };
    Ok(Link { url: format!("{scheme}://{authority}{}", if tail.is_empty() { "" } else { tail }), https, host: host.to_string(), port, path })
}

impl Link {
    fn extension(&self) -> String {
        let path = self.path.split('?').next().unwrap_or("");
        let name = path.rsplit('/').next().unwrap_or("");
        name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
    }

    pub fn shape(&self) -> Shape {
        let e = self.extension();
        match e.as_str() {
            "m3u" | "m3u8" | "pls" => Shape::Playlist,
            e if FILE_EXTENSIONS.contains(&e) => Shape::File,
            _ => Shape::Stream,
        }
    }

    /// The address the speaker is given. An http radio stream goes as x-rincon-mp3radio://, the way Sonos
    /// wants a stream with no end. A song file, and any https link, go as they are: the scheme is not
    /// dropped, because the speaker would then try the stream without encryption.
    pub fn speaker_uri(&self) -> String {
        match (self.shape(), self.https) {
            (Shape::File, _) | (_, true) => self.url.clone(),
            _ => format!("x-rincon-mp3radio{}", &self.url[self.url.find(':').unwrap_or(0)..]),
        }
    }

    /// True for a stream with no end (radio), false for a song file.
    pub fn is_live(&self) -> bool {
        self.shape() != Shape::File
    }

    /// The name shown in the Sonos app: what the station calls itself when it said so, else the file name, else the site.
    pub fn title(&self, station: Option<&str>) -> String {
        let named = station.map(|s| clean_text(s).split_whitespace().collect::<Vec<_>>().join(" ")).filter(|s| !s.is_empty());
        if let Some(n) = named {
            return n.chars().take(80).collect();
        }
        if self.shape() == Shape::File {
            let path = self.path.split('?').next().unwrap_or("");
            let name = path.rsplit('/').next().unwrap_or("");
            let stem = name.rsplit_once('.').map(|(s, _)| s).unwrap_or(name);
            let stem = clean_text(&stem.replace(['_', '+'], " "));
            if !stem.is_empty() {
                return stem.chars().take(80).collect();
            }
        }
        self.host.clone()
    }

    /// An address found inside a playlist, which may be relative to the playlist's own.
    fn resolve(&self, found: &str) -> Result<Link, String> {
        let found = found.trim();
        if found.contains("://") {
            return parse(found);
        }
        let scheme = if self.https { "https" } else { "http" };
        let host = if self.host.contains(':') { format!("[{}]", self.host) } else { self.host.clone() };
        let default = if self.https { 443 } else { 80 };
        let origin = if self.port == default { format!("{scheme}://{host}") } else { format!("{scheme}://{host}:{}", self.port) };
        if let Some(rest) = found.strip_prefix('/') {
            return parse(&format!("{origin}/{rest}"));
        }
        let dir = self.path.split('?').next().unwrap_or("/");
        let dir = &dir[..dir.rfind('/').map(|i| i + 1).unwrap_or(1)];
        parse(&format!("{origin}{dir}{found}"))
    }
}

/// The first stream inside a playlist (.m3u, .m3u8 or .pls). A line that isn't a web link is skipped.
/// A playlist that holds only more lists, an HLS stream (which Sonos can't play from a link) or nothing is refused.
pub fn first_stream(playlist: &Link, text: &str) -> Result<Link, String> {
    let text = text.trim_start_matches('\u{feff}');
    let empty = || "Couldn't find a stream link inside that playlist. Open the playlist in a text editor, copy the first link in it that starts with http:// or https:// and play that.".to_string();
    if text.lines().any(|l| l.trim_start().starts_with("#EXT-X-")) {
        return Err("That link is an HLS stream, which the speaker can't play from a link. Look for the station's MP3 or AAC stream link instead, and try again.".into());
    }
    let found = text.lines().map(str::trim).filter_map(|line| {
        let candidate = match line.split_once('=') {
            Some((k, v)) if k.trim().to_ascii_lowercase().starts_with("file") && k.trim()[4..].chars().all(|c| c.is_ascii_digit()) => v.trim(),
            _ if line.starts_with('#') || line.starts_with('[') || line.contains('=') && !line.contains("://") => return None,
            _ => line,
        };
        if candidate.is_empty() || candidate.starts_with('<') {
            return None;
        }
        playlist.resolve(candidate).ok()
    });
    let link = found.into_iter().next().ok_or_else(empty)?;
    if link.shape() == Shape::Playlist {
        return Err("That playlist points to another playlist. Open it and look for a link that ends in .mp3 or .aac, or the station's stream link.".into());
    }
    Ok(link)
}

/// What the server's content type says. A web page, a picture or a video is refused in plain words.
pub fn content_of(content_type: &str) -> Result<Content, String> {
    let kind = content_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    match kind.as_str() {
        "text/html" | "application/xhtml+xml" => Err("That link opens a web page, not a sound stream. Look for a link that ends in .mp3, .aac or .m3u, or the station's stream link.".into()),
        "audio/x-mpegurl" | "audio/mpegurl" | "application/x-mpegurl" | "application/vnd.apple.mpegurl" | "audio/x-scpls" | "application/pls+xml" => Ok(Content::Playlist),
        k if k.starts_with("image/") || k.starts_with("video/") => Err(format!("That link is a {}, not a sound stream. Look for a link that ends in .mp3, .aac or .m3u, or the station's stream link.", if k.starts_with("image/") { "picture" } else { "video" })),
        _ => Ok(Content::Audio),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(s: &str) -> Link {
        parse(s).unwrap_or_else(|e| panic!("{s}: {e}"))
    }

    #[test]
    fn http_and_https_links_are_taken_and_split() {
        let l = link("  http://stream.example.com:8000/live.mp3?x=1#top ");
        assert_eq!((l.https, l.host.as_str(), l.port, l.path.as_str()), (false, "stream.example.com", 8000, "/live.mp3?x=1"));
        assert_eq!(l.url, "http://stream.example.com:8000/live.mp3?x=1");
        let l = link("HTTPS://radio.example.org");
        assert_eq!((l.https, l.port, l.path.as_str(), l.url.as_str()), (true, 443, "/", "https://radio.example.org"));
        assert_eq!(link("http://[::1]:80/a").host, "::1");
    }

    #[test]
    fn anything_else_is_refused_with_what_to_do() {
        for bad in ["ftp://a.example/x.mp3", "file:///tmp/a.mp3", "x-rincon-mp3radio://a.example/x", "rtsp://a.example/x"] {
            let e = parse(bad).unwrap_err();
            assert!(e.contains("http://") && e.contains("try again"), "{bad}: {e}");
        }
        for bad in ["", "   ", "radio.example.com/live", "http://", "http:///x.mp3", "http://a b.example/x", "http://host:0/x", "http://host:99999/x", "http://user:pw@host/x"] {
            assert!(parse(bad).is_err(), "{bad:?} should be refused");
        }
        assert!(parse("").unwrap_err().contains("Paste a link"));
    }

    #[test]
    fn the_end_of_the_address_says_what_it_is() {
        let shape = |s: &str| link(s).shape();
        assert_eq!(shape("http://a.example/x.M3U"), Shape::Playlist);
        assert_eq!(shape("http://a.example/x.m3u8?token=1"), Shape::Playlist);
        assert_eq!(shape("http://a.example/x.pls"), Shape::Playlist);
        assert_eq!(shape("http://a.example/dir.v2/song.mp3"), Shape::File);
        assert_eq!(shape("http://a.example/song.flac?a=b.m3u"), Shape::File, "the query is not the name");
        assert_eq!(shape("http://a.example/;stream"), Shape::Stream);
        assert_eq!(shape("http://a.example"), Shape::Stream);
        assert_eq!(shape("http://a.example/radio/live"), Shape::Stream);
    }

    #[test]
    fn a_stream_goes_to_the_speaker_as_radio_and_a_file_as_it_is() {
        assert_eq!(link("http://a.example:8000/live").speaker_uri(), "x-rincon-mp3radio://a.example:8000/live");
        assert_eq!(link("http://a.example/live.aac?x=1").speaker_uri(), "http://a.example/live.aac?x=1", "a file keeps its address");
        assert_eq!(link("https://a.example/live").speaker_uri(), "https://a.example/live", "https keeps its scheme, so it stays encrypted");
        assert_eq!(link("https://a.example/song.mp3").speaker_uri(), "https://a.example/song.mp3");
        assert!(link("http://a.example/live").is_live() && !link("http://a.example/a.mp3").is_live());
    }

    #[test]
    fn the_title_is_the_station_name_then_the_file_then_the_site() {
        assert_eq!(link("http://a.example/live").title(Some("  Jazz   FM \n")), "Jazz FM");
        assert_eq!(link("http://a.example/live").title(Some("  ")), "a.example");
        assert_eq!(link("http://a.example/live").title(None), "a.example");
        assert_eq!(link("http://a.example/music/so_what.mp3").title(None), "so what");
        assert_eq!(link("http://a.example/live").title(Some(&"x".repeat(200))).chars().count(), 80);
    }

    #[test]
    fn an_m3u_gives_its_first_link_and_skips_comments() {
        let pl = link("http://a.example/radio/list.m3u");
        let text = "\u{feff}#EXTM3U\n#EXTINF:-1,Jazz\n\n  http://b.example:8000/jazz  \nhttp://c.example/other\n";
        assert_eq!(first_stream(&pl, text).unwrap().url, "http://b.example:8000/jazz");
        assert_eq!(first_stream(&pl, "stream.mp3\n").unwrap().url, "http://a.example/radio/stream.mp3", "relative to the list");
        assert_eq!(first_stream(&pl, "/live\n").unwrap().url, "http://a.example/live");
        assert_eq!(first_stream(&pl, "https://s.example/x\r\n").unwrap().url, "https://s.example/x");
    }

    #[test]
    fn a_pls_gives_its_first_file() {
        let pl = link("http://a.example/x.pls");
        let text = "[playlist]\nNumberOfEntries=2\nFile1=http://b.example/one\nTitle1=One\nFile2=http://b.example/two\nVersion=2\n";
        assert_eq!(first_stream(&pl, text).unwrap().url, "http://b.example/one");
        assert_eq!(first_stream(&pl, "[playlist]\nfile1 = http://b.example/low\n").unwrap().url, "http://b.example/low");
    }

    #[test]
    fn a_playlist_with_nothing_usable_is_refused_with_what_to_do() {
        let pl = link("http://a.example/x.m3u");
        for text in ["", "#EXTM3U\n#only comments\n", "[playlist]\nNumberOfEntries=0\n", "<html>no</html>"] {
            let e = first_stream(&pl, text).unwrap_err();
            assert!(e.contains("Couldn't find a stream link") && e.contains("copy"), "{text:?}: {e}");
        }
        let hls = first_stream(&pl, "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\nhttp://b.example/low.m3u8\n").unwrap_err();
        assert!(hls.contains("HLS") && hls.contains("try again"), "{hls}");
        let nested = first_stream(&pl, "http://b.example/more.m3u\n").unwrap_err();
        assert!(nested.contains("another playlist"), "{nested}");
        assert!(first_stream(&pl, "ftp://b.example/x\n").unwrap_err().contains("Couldn't find a stream link"), "a line that is no web link is skipped");
    }

    #[test]
    fn lines_that_are_not_links_are_skipped_until_one_is() {
        let pl = link("http://a.example/x.m3u");
        let text = "#EXTM3U\nthis is not a link\nftp://b.example/x\nhttp://\n<b>hi</b>\nhttp://c.example:81/live\n";
        assert_eq!(first_stream(&pl, text).unwrap().url, "http://c.example:81/live");
        let pls = link("http://a.example/x.pls");
        assert_eq!(first_stream(&pls, "[playlist]\nFile1=nonsense here\nFile2=https://c.example/s\n").unwrap().url, "https://c.example/s");
    }

    #[test]
    fn a_web_page_a_picture_or_a_video_is_not_sound() {
        let page = content_of("text/html; charset=utf-8").unwrap_err();
        assert!(page.starts_with("That link opens a web page, not a sound stream.") && page.contains(".mp3, .aac or .m3u"), "{page}");
        assert!(content_of("TEXT/HTML").is_err() && content_of("application/xhtml+xml").is_err());
        assert!(content_of("image/png").unwrap_err().contains("picture"));
        assert!(content_of("video/mp4").unwrap_err().contains("video"));
        for ok in ["audio/mpeg", "audio/aacp", "application/ogg", "application/octet-stream", "audio/x-wav", "", "text/plain"] {
            assert_eq!(content_of(ok), Ok(Content::Audio), "{ok}");
        }
        for pl in ["audio/x-mpegurl", "audio/mpegurl; charset=x", "application/vnd.apple.mpegurl", "audio/x-scpls"] {
            assert_eq!(content_of(pl), Ok(Content::Playlist), "{pl}");
        }
    }

    #[test]
    fn only_text_with_a_scheme_is_a_link_rather_than_a_path() {
        assert!(looks_like_link("ftp://x/y") && looks_like_link(" http://x ") && !looks_like_link("/tmp/a.mp3") && !looks_like_link("C:\\songs\\a.mp3"));
    }
}
