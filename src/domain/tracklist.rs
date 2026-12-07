//! A list of tracks to play one after another: which files count, how a
//! folder is ordered, how a playlist file (.m3u / .m3u8) is read, and the
//! shuffle. No file access in here: the caller says which paths exist.

use std::cmp::Ordering;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use super::now::clean_text;

/// The file types a speaker plays from this computer.
pub const AUDIO_EXTENSIONS: &[&str] = &["flac", "mp3", "wav", "m4a", "aac", "aiff", "aif", "ogg"];

pub fn is_audio(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| AUDIO_EXTENSIONS.contains(&e.to_lowercase().as_str()))
}

/// A playlist file, going by its name.
pub fn is_playlist(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e.to_lowercase().as_str(), "m3u" | "m3u8"))
}

/// The tracks found, and what was left out on the way.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Listing {
    pub tracks: Vec<PathBuf>,
    /// Entries that point to a file that isn't there.
    pub missing: usize,
    /// Entries that aren't a file type we play.
    pub unsupported: usize,
    /// Entries that are web addresses (http, https): we only play files from this computer.
    pub web: usize,
    /// Folders inside a folder that couldn't be opened.
    pub unreadable: usize,
    /// Links to folders: not followed, so nothing loops.
    pub linked: usize,
}

impl Listing {
    /// "Left out: 2 missing files, 1 web address." or nothing when nothing was left out.
    pub fn left_out(&self) -> Option<String> {
        let mut parts = Vec::new();
        if self.missing > 0 {
            parts.push(format!("{} not found", self.missing));
        }
        if self.unsupported > 0 {
            parts.push(format!("{} not a song file", self.unsupported));
        }
        if self.unreadable > 0 {
            parts.push(format!("{} {} that couldn't be opened", self.unreadable, if self.unreadable == 1 { "folder" } else { "folders" }));
        }
        if self.linked > 0 {
            parts.push(format!("{} linked {} not opened", self.linked, if self.linked == 1 { "folder" } else { "folders" }));
        }
        if self.web > 0 {
            parts.push(format!("{} web {}", self.web, if self.web == 1 { "address" } else { "addresses" }));
        }
        if parts.is_empty() {
            None
        } else {
            Some(format!("Left out: {}.", parts.join(", ")))
        }
    }
}

/// Order text the way a person would: ignoring case, and numbers by their
/// value, so "2 x" comes before "10 x". Ties fall back to plain order so the
/// result is always the same.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let (n, m) = (digits(&mut x), digits(&mut y));
                // longer without leading zeros is bigger; same length compares as text
                let (n, m) = (n.trim_start_matches('0'), m.trim_start_matches('0'));
                match n.len().cmp(&m.len()).then_with(|| n.cmp(m)) {
                    Ordering::Equal => {}
                    other => return other,
                }
            }
            (Some(c), Some(d)) => {
                x.next();
                y.next();
                match c.to_lowercase().cmp(d.to_lowercase()) {
                    Ordering::Equal => {}
                    other => return other,
                }
            }
        }
    }
}

fn digits(it: &mut std::iter::Peekable<std::str::Chars>) -> String {
    let mut s = String::new();
    while let Some(c) = it.peek().copied().filter(char::is_ascii_digit) {
        s.push(c);
        it.next();
    }
    s
}

/// Sort paths folder by folder, each part in natural order.
pub fn sort_paths(paths: &mut [PathBuf]) {
    fn parts(p: &Path) -> Vec<String> {
        p.components().filter(|c| !matches!(c, Component::RootDir | Component::CurDir)).map(|c| c.as_os_str().to_string_lossy().to_string()).collect()
    }
    paths.sort_by(|a, b| {
        let (x, y) = (parts(a), parts(b));
        for (p, q) in x.iter().zip(&y) {
            match natural_cmp(p, q) {
                Ordering::Equal => {}
                other => return other,
            }
        }
        x.len().cmp(&y.len())
    });
}

/// Read a playlist file's text. Blank lines and "#" lines are skipped; paths
/// without a folder are relative to the playlist's own folder (`base`); both / and
/// \ work as separators; file:// addresses are accepted. `exists` says whether
/// a path is a file on this computer.
pub fn parse_m3u(text: &str, base: &Path, exists: &dyn Fn(&Path) -> bool) -> Listing {
    let mut out = Listing::default();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let lower = line.to_lowercase();
        if lower.starts_with("http://") || lower.starts_with("https://") {
            out.web += 1;
            continue;
        }
        let raw = match lower.strip_prefix("file://") {
            // a Windows address looks like file:///C:/music/a.mp3
            Some(_) => {
                let rest = percent_decode(&line["file://".len()..]);
                let rest = rest.strip_prefix("localhost").unwrap_or(&rest).to_string();
                match rest.as_bytes() {
                    [b'/', d, b':', ..] if d.is_ascii_alphabetic() => rest[1..].to_string(),
                    _ => rest,
                }
            }
            None => line.to_string(),
        };
        let path = PathBuf::from(raw.replace('\\', "/"));
        let path = if path.is_absolute() { path } else { base.join(path) };
        if !is_audio(&path) {
            out.unsupported += 1;
        } else if !exists(&path) {
            out.missing += 1;
        } else {
            out.tracks.push(path);
        }
    }
    out
}

pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |k: usize| b.get(k).and_then(|c| (*c as char).to_digit(16));
        match (b[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (c, _, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Shuffle once (Fisher-Yates). The same seed gives the same order.
pub fn shuffle<T>(items: &mut [T], seed: u64) {
    let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    for i in (1..items.len()).rev() {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        items.swap(i, (s % (i as u64 + 1)) as usize);
    }
}

/// What the speaker shows for a song: from the file's tags, or its name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrackInfo {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: Option<Duration>,
}

impl TrackInfo {
    /// Only the name of the file: the title is the name without its type, with
    /// "_" read as a space.
    pub fn from_file_name(path: &Path) -> TrackInfo {
        let stem = path.file_stem().or_else(|| path.file_name()).map(|s| s.to_string_lossy().replace('_', " ")).unwrap_or_default();
        let title = clean_text(&stem);
        TrackInfo { title: if title.is_empty() { "audio".into() } else { title }, ..Default::default() }
    }

    /// The tags read from the file, cleaned of control characters; a title
    /// that is missing or empty becomes the file's name.
    pub fn with_tags(path: &Path, title: Option<&str>, artist: Option<&str>, album: Option<&str>, duration: Option<Duration>) -> TrackInfo {
        let say = |s: Option<&str>| s.map(clean_text).unwrap_or_default();
        let named = TrackInfo::from_file_name(path);
        let title = say(title);
        TrackInfo {
            title: if title.is_empty() { named.title } else { title },
            artist: say(artist),
            album: say(album),
            duration: duration.filter(|d| !d.is_zero()),
        }
    }
}

/// One song on its way into the speaker's queue: the address the speaker
/// fetches it from, and how to show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueEntry {
    pub uri: String,
    pub info: TrackInfo,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_song_without_tags_is_shown_by_its_file_name() {
        let i = TrackInfo::from_file_name(Path::new("/music/01_My_Song.flac"));
        assert_eq!(i, TrackInfo { title: "01 My Song".into(), ..Default::default() });
        assert_eq!(TrackInfo::from_file_name(Path::new("/music/.flac")).title, ".flac");
        assert_eq!(TrackInfo::from_file_name(Path::new("")).title, "audio");
    }

    #[test]
    fn tags_win_but_an_empty_title_falls_back_to_the_file_name() {
        let p = Path::new("/m/a.mp3");
        let i = TrackInfo::with_tags(p, Some(" Tom \u{1b}[31m& Jerry "), Some("The Band"), Some("Live"), Some(Duration::from_secs(201)));
        assert_eq!((i.title.as_str(), i.artist.as_str(), i.album.as_str(), i.duration), ("Tom [31m& Jerry", "The Band", "Live", Some(Duration::from_secs(201))));
        let blank = TrackInfo::with_tags(p, Some("   "), None, None, Some(Duration::ZERO));
        assert_eq!(blank, TrackInfo { title: "a".into(), ..Default::default() });
        assert_eq!(TrackInfo::with_tags(p, None, None, None, None).title, "a");
    }

    fn p(s: &str) -> PathBuf {
        PathBuf::from(s)
    }

    #[test]
    fn audio_files_are_told_by_their_ending_in_any_case() {
        assert!(is_audio(&p("a/Song.FLAC")));
        assert!(is_audio(&p("b.m4a")));
        assert!(!is_audio(&p("cover.jpg")));
        assert!(!is_audio(&p("noending")));
        assert!(is_playlist(&p("x.M3U8")) && is_playlist(&p("x.m3u")) && !is_playlist(&p("x.mp3")));
    }

    #[test]
    fn numbers_sort_by_value_and_case_is_ignored() {
        assert_eq!(natural_cmp("2 x", "10 x"), Ordering::Less);
        assert_eq!(natural_cmp("10 x", "2 x"), Ordering::Greater);
        assert_eq!(natural_cmp("a", "B"), Ordering::Less);
        assert_eq!(natural_cmp("track 02", "track 2"), natural_cmp("track 02", "track 2"));
        assert_eq!(natural_cmp("track 007", "track 8"), Ordering::Less);
        assert_eq!(natural_cmp("abc", "abc"), Ordering::Equal);
        assert_eq!(natural_cmp("ab", "abc"), Ordering::Less);
        // same letters in a different case are not "equal": the order stays fixed
        assert_ne!(natural_cmp("a", "A"), Ordering::Equal);
    }

    #[test]
    fn paths_sort_folder_by_folder() {
        let mut v = vec![p("m/10 b.mp3"), p("m/2 a.mp3"), p("m/Album 3/1.mp3"), p("m/album 10/1.mp3"), p("m/album 2/0.mp3")];
        sort_paths(&mut v);
        let got: Vec<_> = v.iter().map(|x| x.to_string_lossy().to_string()).collect();
        assert_eq!(got, ["m/2 a.mp3", "m/10 b.mp3", "m/album 2/0.mp3", "m/Album 3/1.mp3", "m/album 10/1.mp3"]);
    }

    fn all(_: &Path) -> bool {
        true
    }

    #[test]
    fn a_playlist_skips_blank_and_comment_lines_and_resolves_relative_paths() {
        let text = "#EXTM3U\n#EXTINF:123,Name\n\n  one.mp3  \nsub/two.flac\n/abs/three.wav\n";
        let l = parse_m3u(text, Path::new("/music/list"), &all);
        assert_eq!(l.tracks, [p("/music/list/one.mp3"), p("/music/list/sub/two.flac"), p("/abs/three.wav")]);
        assert_eq!(l.left_out(), None);
    }

    #[test]
    fn backslashes_and_file_addresses_work() {
        let text = "sub\\one.mp3\nfile:///music/a%20b.flac\nfile://localhost/music/c.mp3\n";
        let l = parse_m3u(text, Path::new("/base"), &all);
        assert_eq!(l.tracks, [p("/base/sub/one.mp3"), p("/music/a b.flac"), p("/music/c.mp3")]);
    }

    #[test]
    fn web_missing_and_unsupported_entries_are_counted() {
        let text = "http://radio.example/live\nHTTPS://x.example/a.mp3\nthere.mp3\ngone.mp3\nnotes.txt\nfolder/\n";
        let l = parse_m3u(text, Path::new("/m"), &|f| f.ends_with("there.mp3"));
        assert_eq!(l.tracks, [p("/m/there.mp3")]);
        assert_eq!((l.web, l.missing, l.unsupported), (2, 1, 2));
        assert_eq!(l.left_out().unwrap(), "Left out: 1 not found, 2 not a song file, 2 web addresses.");
    }

    #[test]
    fn a_byte_order_mark_and_utf8_names_are_fine() {
        let l = parse_m3u("\u{feff}#EXTM3U\nmuziek/Beyoncé – Halo.mp3\n日本/曲.flac\n", Path::new("/m"), &all);
        assert_eq!(l.tracks, [p("/m/muziek/Beyoncé – Halo.mp3"), p("/m/日本/曲.flac")]);
    }

    #[test]
    fn shuffle_is_repeatable_and_keeps_every_item() {
        let mut a: Vec<u32> = (0..20).collect();
        let mut b = a.clone();
        shuffle(&mut a, 7);
        shuffle(&mut b, 7);
        assert_eq!(a, b);
        assert_ne!(a, (0..20).collect::<Vec<_>>());
        let mut sorted = a.clone();
        sorted.sort();
        assert_eq!(sorted, (0..20).collect::<Vec<_>>());
        let mut c: Vec<u32> = (0..20).collect();
        shuffle(&mut c, 8);
        assert_ne!(a, c);
        let mut none: Vec<u32> = vec![];
        shuffle(&mut none, 1);
        let mut one = vec![1];
        shuffle(&mut one, 1);
        assert_eq!(one, [1]);
    }
}
