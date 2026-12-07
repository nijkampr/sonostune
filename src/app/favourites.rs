//! Sonos favourites and Sonos playlists: list them, and play one.
//!
//! The speaker keeps both itself, so no Sonos account is needed. A favourite
//! from a streaming service plays the way the speaker plays it; we never sign
//! in anywhere. Something with one song or one stream (a radio station) is
//! pointed at directly. Something with many songs (a playlist, an album)
//! goes into the speaker's queue, which it empties first.

use super::ports::Speaker;
use crate::domain::library::{How, Entry};
use crate::domain::Media;
use crate::R;

/// Where the speaker keeps the favourites.
pub const FAVOURITES: &str = "FV:2";
/// Where it keeps the Sonos playlists.
pub const PLAYLISTS: &str = "SQ:";
const QUEUE: &str = "Q:0";

/// How many entries to ask for at a time.
const PAGE: usize = 100;
/// The most entries we read (a sanity limit: no speaker keeps this many favourites).
const MOST: usize = 2000;

/// Everything under `id`, asked a page at a time.
fn all(sp: &dyn Speaker, id: &str) -> R<Vec<Entry>> {
    let mut out = Vec::new();
    let mut start = 0;
    loop {
        let page = sp.browse(id, start, PAGE)?;
        out.extend(page.entries);
        // the speaker's own count says where the next page starts: some entries may have been left out
        start += page.returned;
        if page.returned == 0 || start >= page.total || start >= MOST {
            break;
        }
    }
    Ok(out)
}

pub fn favourites(sp: &dyn Speaker) -> R<Vec<Entry>> {
    all(sp, FAVOURITES)
}

pub fn playlists(sp: &dyn Speaker) -> R<Vec<Entry>> {
    all(sp, PLAYLISTS)
}

/// How many songs playing `entry` would throw away: what is in the queue when
/// it goes in the queue, nothing when it is pointed at directly.
pub fn replaces(sp: &dyn Speaker, entry: &Entry) -> R<usize> {
    match entry.how() {
        How::Direct => Ok(0),
        How::Queue => Ok(sp.browse(QUEUE, 0, 1)?.total),
    }
}

/// What `start` did.
#[derive(Debug, PartialEq, Eq)]
pub enum Started {
    Playing,
    /// Nothing was changed: playing it would replace this many songs in the queue, so ask first.
    Replaces(usize),
}

/// Play `entry`, unless that throws away songs in the queue and `agreed` (the
/// person already said yes) is false: then change nothing and say how many.
pub fn start(sp: &dyn Speaker, entry: &Entry, agreed: bool) -> R<Started> {
    if !agreed {
        let n = replaces(sp, entry)?;
        if n > 0 {
            return Ok(Started::Replaces(n));
        }
    }
    play(sp, entry)?;
    Ok(Started::Playing)
}

/// Start `entry`. When it goes in the queue, what was there is gone: ask first
/// (see `replaces`).
pub fn play(sp: &dyn Speaker, entry: &Entry) -> R<()> {
    let item = Media { uri: entry.uri.clone(), meta: entry.meta.clone() };
    match entry.how() {
        How::Direct => sp.play_media(&item),
        How::Queue => {
            sp.clear_queue()?;
            sp.add_to_queue(&item)?;
            sp.play_media(&Media { uri: sp.player().queue_uri(), meta: String::new() })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::FakeSpeaker;
    use crate::domain::library::Kind;

    fn radio(n: usize) -> Entry {
        Entry {
            id: format!("FV:2/{n}"),
            title: format!("Station {n}"),
            uri: format!("x-sonosapi-stream:s{n}?sid=254&flags=8224&sn=0"),
            meta: format!("<DIDL-Lite><item id=\"R:{n}\"/></DIDL-Lite>"),
            kind: Kind::Radio,
            ..Default::default()
        }
    }

    fn playlist() -> Entry {
        Entry {
            id: "FV:2/9".into(),
            title: "Focus".into(),
            uri: "x-rincon-cpcontainer:1006206cspotify%3aplaylist%3a1?sid=9".into(),
            meta: "<DIDL-Lite><container id=\"p\"/></DIDL-Lite>".into(),
            kind: Kind::Playlist,
            ..Default::default()
        }
    }

    #[test]
    fn every_page_is_read_until_the_speakers_count_is_reached() {
        let sp = FakeSpeaker::new();
        sp.put_library(FAVOURITES, (0..230).map(radio).collect());
        let all = favourites(&sp).unwrap();
        assert_eq!(all.len(), 230);
        assert_eq!(all[229].title, "Station 229");
        assert_eq!(sp.browses(), [("FV:2".into(), 0, 100), ("FV:2".into(), 100, 100), ("FV:2".into(), 200, 100)]);
    }

    #[test]
    fn a_speaker_that_answers_short_pages_is_asked_again_from_where_it_stopped() {
        let sp = FakeSpeaker::new();
        sp.put_library(PLAYLISTS, (0..25).map(radio).collect());
        sp.list_at_most(10);
        let got = playlists(&sp).unwrap();
        assert_eq!(got.iter().map(|e| e.title.clone()).collect::<Vec<_>>(), (0..25).map(|n| format!("Station {n}")).collect::<Vec<_>>());
        assert_eq!(sp.browses().iter().map(|b| b.1).collect::<Vec<_>>(), [0, 10, 20]);
    }

    #[test]
    fn an_empty_list_and_a_speaker_that_stops_answering_both_end_the_loop() {
        let sp = FakeSpeaker::new();
        assert!(favourites(&sp).unwrap().is_empty());
        assert_eq!(sp.browses().len(), 1);
        // it claims more than it gives: we stop at the first empty answer instead of asking forever
        sp.put_library(FAVOURITES, (0..3).map(radio).collect());
        sp.list_at_most(0);
        assert!(favourites(&sp).unwrap().is_empty());
        assert_eq!(sp.browses().len(), 2);
    }

    #[test]
    fn a_refused_listing_is_an_error() {
        let sp = FakeSpeaker::new();
        sp.refuse_library(true);
        assert!(favourites(&sp).is_err() && playlists(&sp).is_err());
    }

    #[test]
    fn a_radio_station_is_pointed_at_directly_and_the_queue_is_left_alone() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(5);
        let e = radio(3);
        assert_eq!(replaces(&sp, &e).unwrap(), 0, "nothing is thrown away, so nobody is asked");
        play(&sp, &e).unwrap();
        let m = sp.media().unwrap();
        assert_eq!((m.uri.as_str(), m.meta.as_str()), (e.uri.as_str(), e.meta.as_str()), "the address and description go back as they came");
        assert_eq!(sp.transport().unwrap(), "PLAYING");
        assert_eq!(sp.queued().len(), 5);
        assert!(sp.browses().is_empty(), "the queue wasn't even looked at");
    }

    #[test]
    fn a_playlist_empties_the_queue_fills_it_and_plays_from_it() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(7);
        let e = playlist();
        assert_eq!(replaces(&sp, &e).unwrap(), 7);
        play(&sp, &e).unwrap();
        assert_eq!(sp.queued(), [(e.uri.clone(), e.meta.clone())]);
        let m = sp.media().unwrap();
        assert_eq!(m.uri, "x-rincon-queue:RINCON_FAKE01400#0");
        assert_eq!(sp.transport().unwrap(), "PLAYING");
        let steps = sp.actions();
        assert_eq!(&steps[..2], ["clear queue".to_string(), format!("queue {}", e.uri)]);
    }

    #[test]
    fn start_asks_before_a_queue_with_songs_is_thrown_away_and_changes_nothing_meanwhile() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(3);
        assert_eq!(start(&sp, &playlist(), false).unwrap(), Started::Replaces(3));
        assert_eq!(sp.queued().len(), 3, "the queue is as it was");
        assert!(sp.actions().is_empty() && sp.transport().unwrap() == "PLAYING" && sp.media().unwrap().uri.starts_with("x-sonos-htastream:"), "nothing was pressed");
        assert_eq!(start(&sp, &playlist(), true).unwrap(), Started::Playing);
        assert_eq!(sp.queued().len(), 1);
    }

    #[test]
    fn start_plays_at_once_when_nothing_is_lost() {
        let sp = FakeSpeaker::new();
        assert_eq!(start(&sp, &playlist(), false).unwrap(), Started::Playing, "an empty queue loses nothing");
        sp.fill_queue(4);
        assert_eq!(start(&sp, &radio(1), false).unwrap(), Started::Playing, "a station leaves the queue alone");
        assert_eq!(sp.queued().len(), 4);
    }

    #[test]
    fn an_empty_queue_costs_nothing_to_replace() {
        let sp = FakeSpeaker::new();
        assert_eq!(replaces(&sp, &playlist()).unwrap(), 0);
    }

    #[test]
    fn a_speaker_that_says_no_leaves_the_error_for_the_caller() {
        let sp = FakeSpeaker::new();
        sp.refuse_queue(true);
        assert!(play(&sp, &playlist()).is_err());
        assert!(play(&sp, &radio(1)).is_err());
    }
}
