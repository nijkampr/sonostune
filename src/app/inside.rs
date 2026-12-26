//! Looking inside a Sonos playlist: the songs in it, in order, read from the speaker. Read only: nothing is renamed, deleted or
//! changed, and no sound is made.
//!
//! The speaker lists a playlist's songs the same way it lists the playlists (`browse`, a page at a time), so this reuses that read with
//! limits on size (`MOST` songs) and time (`WITHIN`): a long playlist or a slow speaker gives the first part, and the answer says so.
//! A favourite that is a playlist of a streaming service can't be read this way (the speaker keeps only its address, not its songs), so
//! `playlist_id` gives none for it and nobody offers to look inside.

use super::favourites::{playlists, PLAYLISTS};
use super::ports::Speaker;
use crate::domain::fold::fold;
use crate::domain::library::Entry;
use crate::domain::now::clean_text;
use crate::i18n::msg;
use crate::R;
use std::time::{Duration, Instant};

/// How many songs are asked for at a time.
const PAGE: usize = 100;
/// The most songs we read from one playlist (the speaker's queue holds 1000).
pub const MOST: usize = 500;
/// How many songs the window puts on the page at first, and how many more each "Show more songs" adds.
pub const SHOW: usize = 50;
/// The longest we keep reading one playlist.
pub const WITHIN: Duration = Duration::from_secs(20);

/// One song in a playlist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Song {
    /// Its place in the playlist, from 1.
    pub number: usize,
    pub title: String,
    pub artist: String,
    pub album: String,
}

/// What a playlist holds, as far as it was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inside {
    /// The speaker's own id of the playlist, like `SQ:5`.
    pub id: String,
    pub title: String,
    pub songs: Vec<Song>,
    /// How many songs there are: what the speaker says, or the count when the read reached the end. None when the speaker did not say
    /// and the read stopped before the end (the limit, the time, a part that could not be read): no number is made up.
    pub total: Option<usize>,
    /// Entries the speaker listed that can't be shown (no address to play).
    pub left_out: usize,
    /// Only part of it is here: fewer songs were read than there are, or the total is unknown and the end was not reached. `cut` says why.
    pub more: bool,
    pub cut: Cut,
}

/// Why the read ended before the last song.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    /// The most songs, or the time, was reached.
    Limit,
    /// The speaker stopped giving songs, though it said there were more.
    Short,
    /// A later part could not be read.
    Failed,
}

/// The playlist is not on the speaker any more. The words for what to do next depend on where it is said: the command line names the
/// command to run again, the window names its own button, so the window turns this into its own text with `in_window`.
#[derive(Debug)]
pub struct Gone {
    pub title: String,
}

impl Gone {
    pub fn in_window(&self) -> String {
        msg!("inside-gone", title = self.title.as_str(), next = msg!("inside-gone-next-window", button = msg!("window-phone-favourites-reload")))
    }
}

impl std::fmt::Display for Gone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&msg!("inside-gone", title = self.title.as_str(), next = msg!("inside-gone-next-command", command = "sonostune playlists")))
    }
}

impl std::error::Error for Gone {}

/// The speaker's id of the Sonos playlist an entry is, when it is one: an entry of the playlists list (`SQ:5`), or a favourite that
/// points at one. A favourite from a streaming service has none: its songs are not on the speaker.
pub fn playlist_id(entry: &Entry) -> Option<String> {
    if let Some(n) = entry.id.strip_prefix("SQ:").filter(|n| is_number(n)) {
        return Some(format!("SQ:{n}"));
    }
    let uri = entry.uri.trim();
    let n = uri.split_once("savedqueues.rsq#").or_else(|| uri.starts_with("x-rincon-playlist:").then(|| uri.split_once("#SQ:")).flatten()).map(|(_, n)| n);
    n.filter(|n| is_number(n)).map(|n| format!("SQ:{n}"))
}

fn is_number(s: &str) -> bool {
    !s.is_empty() && s.len() <= 9 && s.bytes().all(|b| b.is_ascii_digit())
}

impl Inside {
    /// The line above the songs.
    pub fn heading(&self) -> String {
        msg!("inside-heading", title = self.title.as_str(), count = (self.songs.len() as i64))
    }

    /// Nothing to show and nothing missing: an empty playlist. (No songs with more said to be there is not empty: the notes say so.)
    pub fn is_empty(&self) -> bool {
        self.songs.is_empty() && !self.more
    }

    /// What to say when there are no songs to show: an empty playlist.
    pub fn empty_note(&self) -> String {
        msg!("inside-empty", title = self.title.as_str())
    }

    /// What a person should know about the list: that it is only the first part, and that some entries can't be shown.
    pub fn notes(&self) -> Vec<String> {
        let mut notes = Vec::new();
        if self.more {
            let shown = self.songs.len() as i64;
            notes.push(match (self.total.map(|t| t as i64), self.cut) {
                (Some(total), Cut::Limit) => msg!("inside-first-part", shown = shown, total = total),
                (Some(total), Cut::Short) => msg!("inside-short", shown = shown, total = total),
                (Some(total), Cut::Failed) => msg!("inside-failed-later", shown = shown, total = total),
                // no number to give: how many there are is not known (the speaker stopping short only happens with a total)
                (None, Cut::Failed) => msg!("inside-failed-later-unknown", shown = shown),
                (None, _) => msg!("inside-first-part-unknown", shown = shown),
            });
        }
        if self.left_out > 0 {
            notes.push(msg!("inside-left-out", count = (self.left_out as i64)));
        }
        notes
    }
}

/// The songs in a Sonos playlist, in no more than `within` and `MOST` songs. `stop` is asked between pages: when it says yes the read
/// ends at once and the answer is an error nobody needs to show. Without a playlist that is on the speaker (a streaming service's) it
/// is an error that says so; a playlist that is gone, a speaker that can't be read and a speaker that is slow each say what to do.
pub fn look(sp: &dyn Speaker, entry: &Entry, within: Duration, stop: &dyn Fn() -> bool) -> R<Inside> {
    let title = clean_text(&entry.title);
    let id = playlist_id(entry).ok_or_else(|| msg!("inside-not-sonos", title = title.as_str()))?;
    let until = Instant::now() + within;
    let mut inside = Inside { id: id.clone(), title: title.clone(), songs: Vec::new(), total: None, left_out: 0, more: false, cut: Cut::Limit };
    let mut start = 0;
    loop {
        if stop() {
            return Err(msg!("inside-stopped", title = title.as_str()).into());
        }
        let asked = PAGE.min(MOST - start);
        let page = match sp.browse(&id, start, asked) {
            Ok(p) => p,
            // the first part can't be read: that is an error. A later part: the songs read so far are shown, with a note that the rest is missing
            // (`inside.total` is what the page before said: unknown when the speaker gave none, so the list is a part either way)
            Err(e) if start == 0 || stop() => return Err(failed(sp, &id, &title, &*e, until, stop)),
            Err(_) => {
                inside.cut = Cut::Failed;
                break;
            }
        };
        inside.left_out += page.returned.saturating_sub(page.entries.len());
        for e in page.entries {
            let number = inside.songs.len() + 1;
            let named = |s: &str| clean_text(s);
            let title = Some(named(&e.title)).filter(|t| !t.is_empty()).unwrap_or_else(|| msg!("inside-untitled"));
            inside.songs.push(Song { number, title, artist: named(&e.artist), album: named(&e.album) });
        }
        start += page.returned;
        // A speaker that leaves out the total makes it only as long as this page, so a full page with such a total says nothing: the total is
        // unknown until a page comes back short or empty. (A total that shrank can be less than what is read.)
        let unknown = page.returned >= asked && page.total <= page.returned;
        inside.total = (!unknown).then(|| page.total.max(start));
        if page.returned == 0 {
            // the speaker says there are more and gives none: what is here is all it gave
            inside.cut = Cut::Short;
            break;
        }
        if inside.total.is_some_and(|t| start >= t) {
            break;
        }
        if start >= MOST || Instant::now() >= until {
            inside.cut = Cut::Limit;
            // at the most with no total: one more song asked for tells whether this is the end, and is not kept
            if start >= MOST && unknown && sp.browse(&id, start, 1).is_ok_and(|p| p.returned == 0) {
                inside.total = Some(start);
            }
            break;
        }
    }
    inside.more = inside.total.is_none_or(|t| start < t);
    // an id that is not there answers with nothing on some speakers: an empty answer is checked against the list before it is believed
    if inside.songs.is_empty() && inside.left_out == 0 && gone(sp, &id) {
        return Err(Gone { title }.into());
    }
    Ok(inside)
}

/// Whether the speaker's list of playlists no longer has `id`. A list that can't be read says nothing.
fn gone(sp: &dyn Speaker, id: &str) -> bool {
    debug_assert!(id.starts_with(PLAYLISTS));
    playlists(sp).is_ok_and(|list| !list.iter().any(|e| e.id == id))
}

fn failed(sp: &dyn Speaker, id: &str, title: &str, why: &(dyn std::error::Error + Send + Sync + 'static), until: Instant, stop: &dyn Fn() -> bool) -> Box<dyn std::error::Error + Send + Sync> {
    if stop() {
        return msg!("inside-stopped", title = title).into();
    }
    if Instant::now() >= until {
        return msg!("inside-slow", title = title).into();
    }
    if gone(sp, id) {
        return Gone { title: title.into() }.into();
    }
    let why = clean_text(&why.to_string());
    msg!("inside-cant-read", title = title, why = why.trim_end_matches('.')).into()
}

/// The entries that have `query` in their name, with the number each has in the whole list (the one `play --favourite` takes), in
/// order. Capital letters and accents don't matter (`cafe` finds `Café`). An empty query matches everything.
pub fn narrowed<'a>(list: &'a [Entry], query: &str) -> Vec<(usize, &'a Entry)> {
    let query = fold(clean_text(query).trim());
    list.iter().enumerate().filter(|(_, e)| query.is_empty() || fold(&clean_text(&e.title)).contains(&query)).map(|(i, e)| (i + 1, e)).collect()
}

/// A list is long enough to want a filter from this many entries on (favourites and playlists together).
pub const FILTER_FROM: usize = 10;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::FakeSpeaker;
    use crate::domain::library::Kind;

    fn playlist(n: usize, title: &str) -> Entry {
        Entry { id: format!("SQ:{n}"), title: title.into(), uri: format!("file:///jffs/settings/savedqueues.rsq#{n}"), kind: Kind::Playlist, ..Default::default() }
    }

    fn song(n: usize) -> Entry {
        Entry { id: format!("S:{n}"), title: format!("Song {n}"), artist: format!("Artist {n}"), album: "Album".into(), uri: format!("x-file-cifs://nas/{n}.mp3"), kind: Kind::Song, ..Default::default() }
    }

    fn speaker(songs: usize) -> FakeSpeaker {
        let sp = FakeSpeaker::new();
        sp.put_library(PLAYLISTS, vec![playlist(1, "Friday night"), playlist(2, "Empty one")]);
        sp.put_library("SQ:1", (1..=songs).map(song).collect());
        sp
    }

    const LONG: Duration = Duration::from_secs(30);

    fn never() -> bool {
        false
    }

    #[test]
    fn the_songs_come_in_order_with_number_title_and_artist() {
        let sp = speaker(3);
        let inside = look(&sp, &playlist(1, "Friday night"), LONG, &never).unwrap();
        assert_eq!(inside.songs.iter().map(|s| (s.number, s.title.as_str(), s.artist.as_str())).collect::<Vec<_>>(), [(1, "Song 1", "Artist 1"), (2, "Song 2", "Artist 2"), (3, "Song 3", "Artist 3")]);
        assert!(!inside.more && inside.total == Some(3) && inside.notes().is_empty());
        assert!(inside.heading().contains("Friday night") && inside.heading().contains('3'), "{}", inside.heading());
    }

    #[test]
    fn a_long_playlist_is_read_a_page_at_a_time_and_stops_at_the_most() {
        let sp = speaker(MOST + 120);
        let inside = look(&sp, &playlist(1, "Friday night"), LONG, &never).unwrap();
        assert_eq!(inside.songs.len(), MOST);
        assert!(inside.more && inside.total == Some(MOST + 120));
        assert_eq!(inside.songs.last().unwrap().number, MOST);
        let reads: Vec<_> = sp.browses().into_iter().filter(|(id, _, _)| id == "SQ:1").collect();
        assert_eq!(reads.len(), MOST / PAGE, "{reads:?}");
        assert!(reads.iter().all(|(_, _, n)| *n <= PAGE));
        let note = inside.notes().join(" ");
        assert!(note.contains(&MOST.to_string()) && note.contains(&(MOST + 120).to_string()), "{note}");
    }

    #[test]
    fn exactly_the_most_is_all_of_it() {
        let sp = speaker(MOST);
        let inside = look(&sp, &playlist(1, "Friday night"), LONG, &never).unwrap();
        assert_eq!((inside.songs.len(), inside.more), (MOST, false));
    }

    #[test]
    fn a_speaker_that_answers_in_small_pages_still_gives_every_song() {
        let sp = speaker(25);
        sp.list_at_most(10);
        let inside = look(&sp, &playlist(1, "Friday night"), LONG, &never).unwrap();
        assert_eq!(inside.songs.len(), 25);
        assert_eq!(inside.songs[24].number, 25);
    }

    #[test]
    fn running_out_of_time_gives_the_first_part_and_says_so() {
        let sp = speaker(250);
        sp.list_at_most(100);
        let inside = look(&sp, &playlist(1, "Friday night"), Duration::ZERO, &never).unwrap();
        assert_eq!(inside.songs.len(), 100, "one page is always read");
        assert!(inside.more);
        assert!(inside.notes()[0].contains("100") && inside.notes()[0].contains("250"), "{:?}", inside.notes());
    }

    #[test]
    fn an_empty_playlist_is_an_answer_of_its_own() {
        let sp = speaker(0);
        let inside = look(&sp, &playlist(2, "Empty one"), LONG, &never).unwrap();
        assert!(inside.songs.is_empty() && !inside.more);
        assert!(inside.empty_note().contains("Empty one") && inside.empty_note().contains("Sonos app"), "{}", inside.empty_note());
    }

    #[test]
    fn a_playlist_that_is_gone_says_so_and_what_to_do() {
        let sp = speaker(3);
        // the list on screen was read before it was deleted: the speaker no longer lists it, and answers with nothing
        let gone = playlist(7, "Old mix");
        let e = look(&sp, &gone, LONG, &never).unwrap_err().to_string();
        assert!(e.contains("Old mix") && e.contains("not on the speaker") && e.contains("sonostune playlists"), "{e}");
        // a speaker that says no to a playlist that is gone says the same
        sp.refuse_list("SQ:7");
        let e = look(&sp, &gone, LONG, &never).unwrap_err().to_string();
        assert!(e.contains("not on the speaker"), "{e}");
    }

    #[test]
    fn a_read_that_fails_says_why_and_to_try_again() {
        let sp = speaker(3);
        sp.refuse_list("SQ:1");
        let e = look(&sp, &playlist(1, "Friday night"), LONG, &never).unwrap_err().to_string();
        assert!(e.contains("Friday night") && e.contains("Try again"), "{e}");
        assert!(!e.contains("not on the speaker"), "{e}");
    }

    #[test]
    fn a_slow_speaker_that_then_fails_says_it_was_slow() {
        let sp = std::sync::Arc::new(speaker(3));
        sp.refuse_list("SQ:1");
        let release = sp.hold_list("SQ:1");
        let later = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(60));
            drop(release);
        });
        let e = look(&*sp, &playlist(1, "Friday night"), Duration::from_millis(10), &never).unwrap_err().to_string();
        later.join().unwrap();
        assert!(e.contains("too long") && e.contains("Friday night"), "{e}");
    }

    #[test]
    fn a_stop_ends_the_read_before_the_speaker_is_asked() {
        let sp = speaker(3);
        let e = look(&sp, &playlist(1, "Friday night"), LONG, &|| true).unwrap_err().to_string();
        assert!(e.contains("Stopped"), "{e}");
        assert!(sp.browses().is_empty(), "{:?}", sp.browses());
    }

    #[test]
    fn a_stop_between_pages_asks_for_no_more_pages() {
        let sp = speaker(300);
        sp.list_at_most(100);
        let asked = std::cell::Cell::new(0);
        let stop = || {
            asked.set(asked.get() + 1);
            asked.get() > 1
        };
        assert!(look(&sp, &playlist(1, "Friday night"), LONG, &stop).is_err());
        assert_eq!(sp.browses().iter().filter(|(id, _, _)| id == "SQ:1").count(), 1);
    }

    #[test]
    fn a_favourite_from_a_streaming_service_is_not_looked_into() {
        let service = Entry { id: "FV:2/4".into(), title: "Today's hits".into(), uri: "x-rincon-cpcontainer:1006206cplaylist%3a37i9dQ?sid=9&flags=8300&sn=1".into(), kind: Kind::Playlist, ..Default::default() };
        assert_eq!(playlist_id(&service), None);
        let sp = speaker(3);
        let e = look(&sp, &service, LONG, &never).unwrap_err().to_string();
        assert!(e.contains("Today's hits") && e.contains("music service"), "{e}");
        assert!(sp.browses().is_empty());
    }

    #[test]
    fn the_playlist_ids_come_from_the_list_and_from_a_favourite_that_points_at_one() {
        assert_eq!(playlist_id(&playlist(5, "x")).as_deref(), Some("SQ:5"));
        let fav = Entry { id: "FV:2/9".into(), uri: "file:///jffs/settings/savedqueues.rsq#12".into(), kind: Kind::Playlist, ..Default::default() };
        assert_eq!(playlist_id(&fav).as_deref(), Some("SQ:12"));
        let own = Entry { id: "FV:2/9".into(), uri: "x-rincon-playlist:RINCON_1#SQ:3".into(), ..Default::default() };
        assert_eq!(playlist_id(&own).as_deref(), Some("SQ:3"));
        for bad in ["SQ:", "SQ:../x", "SQ:5/6"] {
            assert_eq!(playlist_id(&Entry { id: bad.into(), ..Default::default() }), None, "{bad}");
        }
        assert_eq!(playlist_id(&Entry { id: "FV:2/1".into(), uri: "x-sonosapi-stream:s1".into(), ..Default::default() }), None);
    }

    #[test]
    fn texts_from_the_speaker_are_cleaned_and_a_missing_title_is_named() {
        let sp = speaker(0);
        sp.put_library("SQ:1", vec![Entry { title: "Bad\u{202E}name\n".into(), artist: "A\u{0007}rtist".into(), ..song(1) }, Entry { title: String::new(), ..song(2) }]);
        let inside = look(&sp, &playlist(1, "Friday\u{202E} night"), LONG, &never).unwrap();
        assert_eq!(inside.title, "Friday night");
        assert_eq!((inside.songs[0].title.as_str(), inside.songs[0].artist.as_str()), ("Badname", "Artist"));
        assert_eq!(inside.songs[1].title, "(no title)");
    }

    #[test]
    fn entries_the_speaker_listed_without_details_are_said_not_numbered() {
        let inside = Inside { id: "SQ:1".into(), title: "x".into(), songs: vec![], total: Some(3), left_out: 1, more: false, cut: Cut::Limit };
        let notes = inside.notes();
        assert_eq!(notes.len(), 1);
        assert!(notes[0].contains("One entry"), "{notes:?}");
        let more = Inside { left_out: 4, ..inside };
        assert!(more.notes()[0].contains("4 entries"), "{:?}", more.notes());
    }

    #[test]
    fn narrowing_keeps_each_entrys_own_number_and_ignores_capitals() {
        let list = vec![playlist(1, "Friday Night"), playlist(2, "Cooking"), playlist(3, "NIGHT shift"), playlist(4, "Radio")];
        assert_eq!(narrowed(&list, "night").iter().map(|(n, _)| *n).collect::<Vec<_>>(), [1, 3]);
        assert_eq!(narrowed(&list, "  NIGHT ").iter().map(|(n, _)| *n).collect::<Vec<_>>(), [1, 3]);
        assert_eq!(narrowed(&list, "").len(), 4);
        assert!(narrowed(&list, "zzz").is_empty());
    }

    #[test]
    fn narrowing_ignores_accents_both_ways() {
        let list = vec![playlist(1, "Café Del Mar"), playlist(2, "Straße of Dreams"), playlist(3, "Plain cafe")];
        assert_eq!(narrowed(&list, "cafe").iter().map(|(n, _)| *n).collect::<Vec<_>>(), [1, 3]);
        assert_eq!(narrowed(&list, "CAFÉ").iter().map(|(n, _)| *n).collect::<Vec<_>>(), [1, 3]);
        assert_eq!(narrowed(&list, "strasse").len(), 1);
        assert!(narrowed(&list, "cafes").is_empty());
    }

    #[test]
    fn a_playlist_that_stops_giving_songs_early_is_a_part_and_says_so() {
        let sp = speaker(250);
        sp.list_at_most(100);
        // the speaker says 250 and answers with nothing from the 101st on
        sp.cut_list("SQ:1", 100, false);
        let inside = look(&sp, &playlist(1, "Friday night"), LONG, &never).unwrap();
        assert_eq!((inside.songs.len(), inside.total), (100, Some(250)));
        assert!(inside.more && inside.cut == Cut::Short, "{inside:?}");
        let note = inside.notes().join(" ");
        assert!(note.contains("100") && note.contains("250") && note.contains("stopped"), "{note}");
        assert_eq!(sp.browses().iter().filter(|(id, _, _)| id == "SQ:1").count(), 2, "it stops asking after the empty answer");
    }

    #[test]
    fn a_speaker_that_gives_nothing_at_all_for_a_playlist_it_says_has_songs_is_not_an_empty_playlist() {
        let sp = speaker(5);
        sp.cut_list("SQ:1", 0, false);
        let inside = look(&sp, &playlist(1, "Friday night"), LONG, &never).unwrap();
        assert!(inside.songs.is_empty() && inside.more && !inside.is_empty(), "{inside:?}");
        assert!(inside.notes()[0].contains('5'), "{:?}", inside.notes());
        assert!(look(&speaker(0), &playlist(2, "Empty one"), LONG, &never).unwrap().is_empty());
    }

    #[test]
    fn a_later_part_that_fails_keeps_the_songs_read_and_says_the_rest_is_missing() {
        let sp = speaker(250);
        sp.list_at_most(100);
        sp.cut_list("SQ:1", 100, true);
        let inside = look(&sp, &playlist(1, "Friday night"), LONG, &never).unwrap();
        assert_eq!(inside.songs.len(), 100);
        assert!(inside.more && inside.cut == Cut::Failed, "{inside:?}");
        let note = inside.notes().join(" ");
        assert!(note.contains("100") && note.contains("250") && note.contains("couldn't be read") && note.contains("Try again"), "{note}");
    }

    #[test]
    fn a_stop_while_a_later_part_fails_is_a_stop_and_the_first_part_failing_is_an_error() {
        let sp = speaker(250);
        sp.list_at_most(100);
        sp.cut_list("SQ:1", 100, true);
        let calls = std::cell::Cell::new(0);
        // not asked to stop before the first page and the second page's check, then yes after the second page failed
        let stop = || {
            calls.set(calls.get() + 1);
            calls.get() > 2
        };
        let e = look(&sp, &playlist(1, "Friday night"), LONG, &stop).unwrap_err().to_string();
        assert!(e.contains("Stopped"), "{e}");
        let first = speaker(250);
        first.cut_list("SQ:1", 0, true);
        let e = look(&first, &playlist(1, "Friday night"), LONG, &never).unwrap_err().to_string();
        assert!(e.contains("Try again") && e.contains("Couldn't read"), "{e}");
    }

    #[test]
    fn the_gone_text_names_the_command_on_the_command_line_and_the_button_in_the_window() {
        let g = Gone { title: "Old mix".into() };
        let line = g.to_string();
        assert!(line.contains("Old mix") && line.contains("sonostune playlists"), "{line}");
        let window = g.in_window();
        assert!(window.contains("Old mix") && window.contains("'Read the list again'") && !window.contains("sonostune"), "{window}");
        let sp = speaker(3);
        let e = look(&sp, &playlist(7, "Old mix"), LONG, &never).unwrap_err();
        assert!(e.downcast_ref::<Gone>().is_some());
    }

    #[test]
    fn a_total_that_grows_between_pages_is_followed_and_every_song_is_read() {
        let sp = speaker(150);
        sp.list_at_most(100);
        let calls = std::cell::Cell::new(0);
        // someone adds songs after the first page was read
        let stop = || {
            calls.set(calls.get() + 1);
            if calls.get() == 2 {
                sp.put_library("SQ:1", (1..=250).map(song).collect());
            }
            false
        };
        let inside = look(&sp, &playlist(1, "Friday night"), LONG, &stop).unwrap();
        assert_eq!((inside.songs.len(), inside.total, inside.more), (250, Some(250), false), "{inside:?}");
        assert_eq!(inside.songs[249].number, 250);
    }

    #[test]
    fn a_total_that_shrinks_between_pages_ends_the_read_at_the_new_end() {
        let sp = speaker(250);
        sp.list_at_most(100);
        let calls = std::cell::Cell::new(0);
        let stop = || {
            calls.set(calls.get() + 1);
            if calls.get() == 2 {
                sp.put_library("SQ:1", (1..=120).map(song).collect());
            }
            false
        };
        let inside = look(&sp, &playlist(1, "Friday night"), LONG, &stop).unwrap();
        assert_eq!((inside.songs.len(), inside.total, inside.more), (120, Some(120), false), "{inside:?}");
        assert!(inside.notes().is_empty());
    }

    #[test]
    fn a_total_that_shrinks_below_what_was_read_is_not_a_part_and_does_not_panic() {
        let sp = speaker(250);
        sp.list_at_most(100);
        let calls = std::cell::Cell::new(0);
        let stop = || {
            calls.set(calls.get() + 1);
            if calls.get() == 2 {
                sp.put_library("SQ:1", (1..=60).map(song).collect());
            }
            false
        };
        let inside = look(&sp, &playlist(1, "Friday night"), LONG, &stop).unwrap();
        assert_eq!(inside.songs.len(), 100, "what was read is kept");
        assert!(!inside.more && inside.notes().is_empty(), "{inside:?}");
        assert_eq!(sp.browses().iter().filter(|(id, _, _)| id == "SQ:1").count(), 2, "it stops asking once the list ends");
    }

    #[test]
    fn a_speaker_that_leaves_out_the_total_still_gives_a_list_of_more_than_one_page() {
        let sp = speaker(250);
        sp.list_at_most(100);
        sp.list_without_total(true);
        let inside = look(&sp, &playlist(1, "Friday night"), LONG, &never).unwrap();
        assert_eq!((inside.songs.len(), inside.more), (250, false), "{inside:?}");
        assert_eq!(inside.total, Some(250));
        assert_eq!(inside.songs[249].number, 250);
        // a list of exactly one full page: one more page is asked and it is empty
        let one = speaker(100);
        one.list_without_total(true);
        let inside = look(&one, &playlist(1, "Friday night"), LONG, &never).unwrap();
        assert_eq!((inside.songs.len(), inside.more), (100, false));
        assert_eq!(one.browses().iter().filter(|(id, _, _)| id == "SQ:1").count(), 2);
    }

    fn read_of(songs: usize, with_total: bool) -> Inside {
        let sp = speaker(songs);
        sp.list_at_most(100);
        sp.list_without_total(!with_total);
        look(&sp, &playlist(1, "Friday night"), LONG, &never).unwrap()
    }

    #[test]
    fn the_total_is_known_when_the_speaker_gives_it_or_the_read_reached_the_end_and_never_made_up() {
        for with_total in [true, false] {
            for n in [1, 99, 100, 101, 200, 499, 500] {
                let inside = read_of(n, with_total);
                assert_eq!((inside.songs.len(), inside.total, inside.more), (n, Some(n), false), "{n} songs, total given {with_total}");
                assert!(inside.notes().is_empty(), "{n}: {:?}", inside.notes());
            }
            for n in [MOST + 1, MOST + 120] {
                let inside = read_of(n, with_total);
                assert_eq!((inside.songs.len(), inside.more, inside.cut), (MOST, true, Cut::Limit), "{n} songs, total given {with_total}");
                let note = inside.notes().join(" ");
                if with_total {
                    assert_eq!(inside.total, Some(n));
                    assert!(note.contains(&format!("first {MOST} of {n} songs")), "{note}");
                } else {
                    assert_eq!(inside.total, None, "no number is made up");
                    assert!(note.contains(&MOST.to_string()) && note.contains("may be more"), "{note}");
                    assert!(!note.contains(" of "), "{note}");
                }
            }
        }
    }

    #[test]
    fn a_list_of_exactly_the_most_without_a_total_asks_for_one_more_and_is_complete() {
        let sp = speaker(MOST);
        sp.list_at_most(100);
        sp.list_without_total(true);
        let inside = look(&sp, &playlist(1, "Friday night"), LONG, &never).unwrap();
        assert_eq!((inside.songs.len(), inside.total, inside.more), (MOST, Some(MOST), false));
        let reads: Vec<_> = sp.browses().into_iter().filter(|(id, _, _)| id == "SQ:1").collect();
        assert_eq!(reads.last().map(|(_, start, count)| (*start, *count)), Some((MOST, 1)), "{reads:?}");
    }

    #[test]
    fn a_later_page_that_fails_after_a_full_page_without_a_total_is_a_part_and_says_so() {
        let sp = speaker(250);
        sp.list_at_most(100);
        sp.list_without_total(true);
        sp.cut_list("SQ:1", 100, true);
        let inside = look(&sp, &playlist(1, "Friday night"), LONG, &never).unwrap();
        assert_eq!((inside.songs.len(), inside.total, inside.more, inside.cut), (100, None, true, Cut::Failed), "{inside:?}");
        let note = inside.notes().join(" ");
        assert!(note.contains("100") && note.contains("may be more") && note.contains("Try again") && !note.contains(" of "), "{note}");
    }

    #[test]
    fn running_out_of_time_without_a_total_says_there_may_be_more() {
        let sp = speaker(250);
        sp.list_at_most(100);
        sp.list_without_total(true);
        let inside = look(&sp, &playlist(1, "Friday night"), Duration::ZERO, &never).unwrap();
        assert_eq!((inside.songs.len(), inside.total, inside.more), (100, None, true));
        assert!(inside.notes()[0].contains("may be more"), "{:?}", inside.notes());
    }

    #[test]
    fn an_unknown_total_reads_right_in_every_note_and_in_dutch() {
        let part = Inside { id: "SQ:1".into(), title: "x".into(), songs: (1..=2).map(|number| Song { number, title: "a".into(), artist: String::new(), album: String::new() }).collect(), total: None, left_out: 0, more: true, cut: Cut::Limit };
        for cut in [Cut::Limit, Cut::Short, Cut::Failed] {
            let note = Inside { cut, ..part.clone() }.notes().join(" ");
            assert!(note.contains("may be more") && note.contains('2') && !note.contains(" of "), "{cut:?}: {note}");
        }
        let dutch = crate::i18n::tests::in_language("nl", || Inside { cut: Cut::Failed, ..part.clone() }.notes().join(" "));
        assert!(!dutch.contains("may be more") && dutch.contains("Probeer"), "{dutch}");
    }
}
