//! A list of what each room played, kept on this computer when the person turns it on.
//!
//! Only what a person would look for is kept: the time, the room, the title, the artist and the album. For a radio
//! station the album holds the station's name, and the title and artist are what the station said it was playing.
//! The address of what plays is never kept (a stream address can carry an account key), and nothing from the
//! speaker's notices: the fields come from what the speaker reports as playing, cleaned, and each is cut short.

use super::now::{clean_text, NowPlaying, Play, Source};
use crate::i18n::msg;

/// The longest a title, artist, album or room is kept, in characters. A station can send anything.
pub const MAX_FIELD: usize = 200;
/// The most entries kept. The oldest go first.
pub const MAX_ENTRIES: usize = 5000;
/// The file may grow to this many bytes before it is cut back.
pub const MAX_FILE: u64 = 1024 * 1024;
/// A cut back file is this many bytes at most, so it doesn't need cutting again at once.
pub const CUT_TO: u64 = 768 * 1024;
/// The most a file may hold to be read. Ours never gets near it, so a bigger one is not ours.
pub const MAX_READ: u64 = 2 * 1024 * 1024;
/// The same song in the same room within this many seconds of the last entry is the same listening, for a
/// program that was started again in the middle of a song.
pub const SAME_LISTENING_SECS: u64 = 30 * 60;

/// One song a room played.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Seconds since 1970 when it was first seen playing.
    pub at: u64,
    pub room: String,
    /// The fixed key of the source (queue, spotify, radio, file or stream), never shown as it is.
    pub source: String,
    pub title: String,
    pub artist: String,
    pub album: String,
}

/// What a reading of a room says about what plays, and nothing else: no address, no controls.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Heard {
    pub source: Source,
    pub playing: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
}

impl Heard {
    pub fn of(n: &NowPlaying) -> Heard {
        Heard { source: n.source.clone(), playing: n.state == Play::Playing, title: n.title.clone(), artist: n.artist.clone(), album: n.album.clone() }
    }

    /// The entry for this, or nothing when it is not a song to keep: nothing plays, the TV or a line-in has no
    /// song, a room that follows another room is the other room's business, and a track with no title says nothing.
    pub fn entry(&self, room: &str, at: u64) -> Option<Entry> {
        if !self.playing {
            return None;
        }
        let source = match self.source {
            Source::Queue | Source::Spotify | Source::Radio | Source::File | Source::Stream => self.source.key(),
            Source::Tv | Source::LineIn | Source::Following(_) | Source::Nothing => return None,
        };
        let (title, artist, album) = if self.source == Source::Radio { radio_parts(&self.title, &self.artist, &self.album) } else { (self.title.clone(), self.artist.clone(), self.album.clone()) };
        let title = field(&title);
        if title.is_empty() {
            return None;
        }
        Some(Entry { at, room: field(room), source: source.into(), title, artist: field(&artist), album: field(&album) })
    }
}

/// A station is shown with its name as the title and what it plays now ("Artist - Song") where the artist goes.
/// Kept the other way round: the song and the artist, and the station as the album. A station that says nothing
/// about the song is kept by its name alone.
fn radio_parts(station: &str, content: &str, album: &str) -> (String, String, String) {
    let (station, content) = (station.trim(), content.trim());
    if content.is_empty() {
        return (station.to_string(), String::new(), album.to_string());
    }
    match content.split_once(" - ") {
        Some((artist, song)) => (song.trim().to_string(), artist.trim().to_string(), station.to_string()),
        None => (content.to_string(), String::new(), station.to_string()),
    }
}

/// Does this look like an address of music (a web address, or the speaker's own kind)? Never kept.
fn looks_like_address(s: &str) -> bool {
    let low = s.to_lowercase();
    // the kinds of address the speaker holds. A title like "X-Ray Vision: Live" is not one
    const SCHEMES: [&str; 9] = ["x-sonos", "x-rincon", "x-file-cifs", "x-sonosapi", "aac:", "hls-radio:", "file:", "http:", "https:"];
    // an address has no spaces in it; a title with a colon does
    low.contains("://") || (!low.contains(char::is_whitespace) && SCHEMES.iter().any(|p| low.starts_with(p)))
}

/// Text from the speaker made safe to keep: no control characters (so no tab or line break that could break a
/// line), no address, and cut short.
fn field(s: &str) -> String {
    let s = clean_text(s);
    if looks_like_address(&s) {
        return String::new();
    }
    s.chars().take(MAX_FIELD).collect()
}

impl Entry {
    fn line(&self) -> String {
        format!("{}\t{}\t{}\t{}\t{}\t{}\n", self.at, self.room, self.source, self.title, self.artist, self.album)
    }

    fn from_line(line: &str) -> Option<Entry> {
        let mut parts = line.split('\t');
        let at = parts.next()?.parse().ok()?;
        let (room, source, title, artist, album) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?, parts.next()?);
        if parts.next().is_some() || !["queue", "spotify", "radio", "file", "stream"].contains(&source) {
            return None;
        }
        // read back through the same cleaning, so a hand edited file can't bring in more than we would have kept
        let title = field(title);
        (!title.is_empty()).then(|| Entry { at, room: field(room), source: source.into(), title, artist: field(artist), album: field(album) })
    }

    /// What was played, as a sentence a person reads.
    pub fn what(&self) -> String {
        let radio = self.source == "radio";
        let shape = match (radio, !self.artist.is_empty(), !self.album.is_empty()) {
            (true, true, true) => "radio-song",
            (true, false, true) => "radio-title",
            (true, false, false) => "radio-station",
            (false, true, true) => "by-album",
            (false, true, false) | (true, true, false) => "by",
            (false, false, _) => "plain",
        };
        msg!("history-what", shape = shape, title = self.title.as_str(), artist = self.artist.as_str(), album = self.album.as_str())
    }

    /// One line for the screen: the time (this computer's clock, `offset` seconds from UTC), the room and what played.
    pub fn text(&self, offset: i64) -> String {
        msg!("history-line", time = stamp(self.at, offset), room = self.room.as_str(), what = self.what())
    }
}

/// The time as 2026-12-08 21:14, on the clock that is `offset` seconds from UTC.
pub fn stamp(at: u64, offset: i64) -> String {
    let shifted = (at as i64).saturating_add(offset).max(0) as u64;
    let (y, mo, d, h, mi, _) = super::tuning::civil(shifted);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}")
}

/// The file's text for a list, the oldest first.
pub fn to_text(list: &[Entry]) -> String {
    list.iter().map(Entry::line).collect()
}

/// The list in a file's text. A line that makes no sense is skipped.
pub fn from_text(text: &str) -> Vec<Entry> {
    text.lines().filter_map(Entry::from_line).collect()
}

/// The newest entries that fit in `budget` bytes of file, and no more than `MAX_ENTRIES`, oldest first.
pub fn trimmed(list: &[Entry], budget: u64) -> Vec<Entry> {
    let mut used = 0u64;
    let mut kept: Vec<Entry> = list
        .iter()
        .rev()
        .take(MAX_ENTRIES)
        .take_while(|e| {
            used += e.line().len() as u64;
            used <= budget
        })
        .cloned()
        .collect();
    kept.reverse();
    kept
}

/// The entries that match every word of `query` (any case) in the room, the title, the artist, the album or the
/// source, newest first. No words matches everything.
pub fn search<'a>(list: &'a [Entry], query: &str) -> Vec<&'a Entry> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    list.iter()
        .rev()
        .filter(|e| {
            let hay = format!("{} {} {} {} {}", e.room, e.title, e.artist, e.album, e.source).to_lowercase();
            words.iter().all(|w| hay.contains(w.as_str()))
        })
        .collect()
}

/// A cell of a spreadsheet file. A cell that starts with = + - or @ would be read as a formula by a spreadsheet,
/// and a title comes from outside, so it gets a quote mark in front. Quoted when it holds a comma or a quote.
fn cell(s: &str) -> String {
    let s = if s.starts_with(['=', '+', '-', '@']) { format!("'{s}") } else { s.to_string() };
    if s.contains([',', '"']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
}

/// The list as a spreadsheet file (CSV, starting with a UTF-8 byte order mark), newest first. The headers are fixed English words for programs to read;
/// the time is UTC, like 2026-12-08T20:14:00Z, so it means the same on every computer.
pub fn to_csv(list: &[Entry]) -> String {
    // a byte order mark first, so a spreadsheet program reads accents right
    let mut out = String::from("\u{feff}time,room,source,title,artist,album\r\n");
    for e in list.iter().rev() {
        let row = [super::tuning::iso(e.at), cell(&e.room), e.source.clone(), cell(&e.title), cell(&e.artist), cell(&e.album)];
        out.push_str(&row.join(","));
        out.push_str("\r\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(source: Source, title: &str, artist: &str, album: &str) -> Heard {
        Heard { source, playing: true, title: title.into(), artist: artist.into(), album: album.into() }
    }

    fn entry(at: u64, room: &str, title: &str) -> Entry {
        Entry { at, room: room.into(), source: "queue".into(), title: title.into(), artist: "Band".into(), album: String::new() }
    }

    #[test]
    fn a_song_from_a_queue_is_kept_with_its_words_and_nothing_else() {
        let e = heard(Source::Queue, "So What", "Miles", "Kind of Blue").entry("Den", 100).unwrap();
        assert_eq!(e, Entry { at: 100, room: "Den".into(), source: "queue".into(), title: "So What".into(), artist: "Miles".into(), album: "Kind of Blue".into() });
    }

    #[test]
    fn a_radio_song_is_kept_as_song_artist_and_station() {
        let e = heard(Source::Radio, "Radio 2", "Miles - So What", "").entry("Den", 1).unwrap();
        assert_eq!((e.title.as_str(), e.artist.as_str(), e.album.as_str(), e.source.as_str()), ("So What", "Miles", "Radio 2", "radio"));
        let plain = heard(Source::Radio, "Radio 2", "Just a jingle", "").entry("Den", 1).unwrap();
        assert_eq!((plain.title.as_str(), plain.artist.as_str(), plain.album.as_str()), ("Just a jingle", "", "Radio 2"));
        let station = heard(Source::Radio, "Radio 2", "", "").entry("Den", 1).unwrap();
        assert_eq!((station.title.as_str(), station.artist.as_str(), station.album.as_str()), ("Radio 2", "", ""));
    }

    #[test]
    fn what_has_no_song_is_not_kept() {
        for s in [Source::Tv, Source::LineIn, Source::Nothing, Source::Following("RINCON_1".into())] {
            assert!(heard(s.clone(), "Film", "x", "").entry("Den", 1).is_none(), "{s:?}");
        }
        let mut paused = heard(Source::Queue, "So What", "Miles", "");
        paused.playing = false;
        assert!(paused.entry("Den", 1).is_none(), "a paused song is not a song that played");
        assert!(heard(Source::Queue, "  ", "Miles", "").entry("Den", 1).is_none(), "no title says nothing");
    }

    #[test]
    fn an_address_is_never_kept_even_when_a_title_is_one() {
        for bad in ["http://s.example/live?key=SECRET", "x-rincon-mp3radio://s.example/live", "x-sonosapi-stream:s6534?sid=254", "HTTPS://S.EXAMPLE/A"] {
            assert!(heard(Source::Stream, bad, "Band", "").entry("Den", 1).is_none(), "{bad}");
            let e = heard(Source::Queue, "Song", bad, bad).entry("Den", 1).unwrap();
            assert!(e.artist.is_empty() && e.album.is_empty(), "{bad}");
            assert!(heard(Source::Radio, "Radio 2", bad, "").entry("Den", 1).is_none(), "a station whose song is an address says nothing to keep: {bad}");
            assert!(!to_text(&[e]).to_lowercase().contains("example"), "{bad}");
        }
    }

    #[test]
    fn a_title_that_only_looks_like_an_address_is_kept() {
        for ok in ["X-Ray Vision: Live", "x-files theme", "File: a love story", "Http is dead"] {
            assert_eq!(heard(Source::Queue, ok, "Band", "").entry("Den", 1).unwrap().title, ok);
        }
        assert!(heard(Source::Queue, "x-file-cifs://nas/music/a.mp3", "Band", "").entry("Den", 1).is_none());
        assert!(heard(Source::Queue, "x-sonos-http:song.mp4?sid=9", "Band", "").entry("Den", 1).is_none());
    }

    #[test]
    fn the_address_of_what_plays_never_gets_in() {
        let n = NowPlaying { title: "T".into(), uri: "x-sonos-http:SECRET-TOKEN.mp4?sid=9".into(), state: Play::Playing, ..Default::default() }.with_source(Source::Queue);
        let e = Heard::of(&n).entry("Den", 1).unwrap();
        assert!(!to_text(&[e]).contains("SECRET"));
    }

    #[test]
    fn a_field_is_cut_short_and_cannot_break_the_file() {
        let long = "x".repeat(10_000);
        let e = heard(Source::Queue, &format!("a\tb\nc{long}"), "Band", "").entry("Den", 1).unwrap();
        assert_eq!(e.title.chars().count(), MAX_FIELD);
        let text = to_text(std::slice::from_ref(&e));
        assert_eq!(text.lines().count(), 1, "one line");
        assert_eq!(text.matches('\t').count(), 5);
        assert_eq!(from_text(&text), vec![e]);
    }

    #[test]
    fn the_file_text_round_trips_and_skips_what_makes_no_sense() {
        let list = vec![entry(1, "Den", "One"), entry(2, "Kitchen", "Two")];
        assert_eq!(from_text(&to_text(&list)), list);
        let junk = "garbage\n5\tDen\tqueue\n7\tDen\tbogus\tTitle\tA\tB\n8\tDen\tqueue\t\tA\tB\n9\tDen\tqueue\tT\tA\tB\textra\n";
        assert!(from_text(junk).is_empty());
        assert_eq!(from_text(&format!("{junk}1\tDen\tqueue\tOk\t\t\n")).len(), 1);
        assert!(from_text("3\tDen\tqueue\thttp://x/y\tA\tB\n").is_empty(), "an address read from the file is not kept either");
    }

    #[test]
    fn trimming_keeps_the_newest_that_fit() {
        let list: Vec<Entry> = (0..10).map(|i| entry(i, "Den", &format!("Song {i}"))).collect();
        let one = list[0].line().len() as u64;
        let kept = trimmed(&list, one * 3);
        assert_eq!(kept.iter().map(|e| e.at).collect::<Vec<_>>(), vec![7, 8, 9]);
        assert_eq!(trimmed(&list, u64::MAX).len(), 10);
        let many: Vec<Entry> = (0..(MAX_ENTRIES as u64 + 50)).map(|i| entry(i, "Den", "S")).collect();
        let kept = trimmed(&many, u64::MAX);
        assert_eq!((kept.len(), kept[0].at), (MAX_ENTRIES, 50), "the oldest go first");
        assert!(trimmed(&list, 0).is_empty());
    }

    #[test]
    fn search_matches_every_word_in_any_field_in_any_case_newest_first() {
        let mut a = entry(1, "Living Room", "So What");
        a.album = "Kind of Blue".into();
        let b = entry(2, "Den", "Blue Monday");
        let list = vec![a, b];
        let titles = |q: &str| search(&list, q).iter().map(|e| e.title.clone()).collect::<Vec<_>>();
        assert_eq!(titles("blue"), ["Blue Monday", "So What"]);
        assert_eq!(titles("BLUE living"), ["So What"], "every word has to match");
        assert_eq!(titles("band den"), ["Blue Monday"], "the artist and the room");
        assert_eq!(titles(""), ["Blue Monday", "So What"]);
        assert!(titles("nothing like this").is_empty());
        assert_eq!(titles("queue").len(), 2, "the source key counts too");
    }

    #[test]
    fn the_time_is_on_the_clock_of_the_computer() {
        // 2026-12-08 20:14:00 UTC
        let at = 1_796_760_840;
        assert_eq!(stamp(at, 0), "2026-12-08 20:14");
        assert_eq!(stamp(at, 3600), "2026-12-08 21:14");
        assert_eq!(stamp(at, 4 * 3600), "2026-12-09 00:14", "over midnight");
        assert_eq!(stamp(0, -3600), "1970-01-01 00:00", "before 1970 reads as the start");
    }

    #[test]
    fn a_csv_cell_cannot_be_a_formula_and_quotes_commas() {
        let mut e = entry(1_796_760_840, "Den", "=HYPERLINK(\"y\")");
        e.artist = "Doe, Jane".into();
        e.album = "@x".into();
        let csv = to_csv(&[entry(1, "Den", "Old"), e]);
        let lines: Vec<&str> = csv.split("\r\n").collect();
        assert_eq!(lines[0], "\u{feff}time,room,source,title,artist,album", "the mark lets Excel read accents");
        assert_eq!(lines[1], "2026-12-08T20:14:00Z,Den,queue,\"'=HYPERLINK(\"\"y\"\")\",\"Doe, Jane\",'@x", "newest first");
        assert!(lines[2].starts_with("1970-01-01T00:00:01Z,Den,queue,Old,Band,"));
    }
}
