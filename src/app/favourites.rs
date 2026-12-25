//! Sonos favourites and Sonos playlists: list them, and play one.
//!
//! The speaker keeps both itself, so no Sonos account is needed. A favourite
//! from a streaming service plays the way the speaker plays it; we never sign
//! in anywhere. Something with one song or one stream (a radio station) is
//! pointed at directly. Something with many songs (a playlist, an album)
//! goes into the speaker's queue, which it empties first.

use super::ports::{NoSound, QueueSpeaker, Speaker};
use super::queue::{self, Mode, Replacing};
use crate::domain::library::{Entry, How};
use crate::domain::now::clean_text;
use crate::domain::Media;
use crate::i18n::msg;
use crate::R;

/// Where the speaker keeps the favourites.
pub const FAVOURITES: &str = "FV:2";
/// Where it keeps the Sonos playlists.
pub const PLAYLISTS: &str = "SQ:";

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

/// What `start` did.
#[derive(Debug, PartialEq, Eq)]
pub enum Started {
    Playing,
    /// Nothing was changed: playing it would replace the songs in the queue, so ask first
    /// (`Replacing::question` has the words).
    Replaces(Replacing),
}

/// What the person said yes to, for a favourite that replaces the queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Agreed {
    No,
    /// Yes to replacing whatever the queue holds when it is done (a flag typed with the command: no number was ever shown with it).
    Any,
    /// Yes to losing this many songs: when the queue holds another number right before it is emptied, it is left alone.
    Songs(usize),
}

impl From<bool> for Agreed {
    fn from(yes: bool) -> Agreed {
        if yes { Agreed::Any } else { Agreed::No }
    }
}

/// An error as a sentence that ends in a full stop.
fn sentence<E: std::fmt::Display + ?Sized>(e: &E) -> String {
    let t = e.to_string();
    if t.ends_with('.') { t } else { format!("{t}.") }
}

/// Play `entry`. Something that goes in the queue replaces it, so unless
/// `agreed` (the person already said yes) that is asked first: when the queue
/// holds songs nothing is changed and the answer says so. The room checks of
/// the queue (it must lead its group) run first, as for `play --queue`.
pub fn start(sp: &dyn QueueSpeaker, entry: &Entry, agreed: bool) -> R<Started> {
    // a yes to a number is the only one that can come back as "changed", and a bool is not one
    Ok(start_if(sp, entry, agreed.into())?.unwrap_or_else(Started::Replaces))
}

/// The same, with a yes that may be to a number of songs: the queue is counted again right before it is emptied, and it is left
/// alone when songs came or went since (an empty queue loses nothing, so it is never in the way).
/// `Err` is the queue as it is now when its number is not the one said yes to: nothing was changed.
pub fn start_if(sp: &dyn QueueSpeaker, entry: &Entry, agreed: Agreed) -> R<Result<Started, Replacing>> {
    match entry.how() {
        How::Direct => sp.play_media(&Media { uri: entry.uri.clone(), meta: entry.meta.clone() })?,
        How::Queue => {
            if let Some(replacing) = queue::prepare(sp, Mode::Replace, agreed != Agreed::No)? {
                return Ok(Ok(Started::Replaces(replacing)));
            }
            let room = &sp.player().room;
            if let Agreed::Songs(said) = agreed {
                let now = sp.queue_size().map_err(|e| msg!("load-cant-see", room = room.as_str(), why = e.to_string()))?;
                if now != 0 && now != said {
                    return Ok(Err(Replacing { room: room.clone(), tracks: now }));
                }
            }
            let name = clean_text(&entry.title);
            sp.clear_queue()?;
            // from here the old queue is gone: whatever fails, say so and what to do
            sp.add_item_to_queue(&Media { uri: entry.uri.clone(), meta: entry.meta.clone() }).map_err(|e| -> Box<dyn std::error::Error + Send + Sync> {
                // the demo refuses and plays nothing: its own words, not "the queue was emptied"
                if e.downcast_ref::<NoSound>().is_some() {
                    return e;
                }
                msg!("favourite-queue-emptied", room = room.as_str(), title = name.as_str(), why = sentence(&*e)).into()
            })?;
            sp.play_queue().map_err(|e| {
                msg!("favourite-wont-start", title = name.as_str(), room = room.as_str(), why = sentence(&*e))
            })?;
        }
    }
    Ok(Ok(Started::Playing))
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
        assert_eq!(start(&sp, &e, false).unwrap(), Started::Playing, "nothing is thrown away, so nobody is asked");
        let m = sp.media().unwrap();
        assert_eq!((m.uri.as_str(), m.meta.as_str()), (e.uri.as_str(), e.meta.as_str()), "the address and description go back as they came");
        assert_eq!(sp.transport().unwrap(), "PLAYING");
        assert_eq!(sp.queue().len(), 5);
        assert!(sp.queue_log().is_empty());
    }

    #[test]
    fn a_station_in_a_grouped_room_is_not_held_up_by_the_queue_checks() {
        let sp = FakeSpeaker::new();
        sp.set_coordinator("RINCON_FAKE01400", "RINCON_OTHER");
        assert_eq!(start(&sp, &radio(1), false).unwrap(), Started::Playing);
    }

    #[test]
    fn a_playlist_empties_the_queue_fills_it_and_plays_from_it() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(7);
        let e = playlist();
        assert_eq!(start(&sp, &e, true).unwrap(), Started::Playing);
        assert_eq!(sp.queued_items(), [Media { uri: e.uri.clone(), meta: e.meta.clone() }], "address and description as listed");
        assert_eq!(sp.queue().len(), 1);
        assert_eq!(sp.queue_log(), ["clear".to_string(), format!("add item {}", e.uri), "play queue".to_string()]);
        assert_eq!(sp.media().unwrap().uri, "x-rincon-queue:RINCON_FAKE01400#0");
        assert_eq!(sp.transport().unwrap(), "PLAYING");
    }

    #[test]
    fn a_queue_with_songs_is_asked_about_first_and_nothing_changes_meanwhile() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(3);
        let Started::Replaces(r) = start(&sp, &playlist(), false).unwrap() else { panic!("it must ask") };
        assert_eq!((r.room.as_str(), r.tracks), ("Fake Room", 3));
        assert!(r.question().contains("replaces the queue in Fake Room (3 tracks)"), "{}", r.question());
        assert_eq!(sp.queue().len(), 3, "the queue is as it was");
        assert!(sp.queue_log().is_empty() && sp.actions().is_empty());
        assert!(sp.media().unwrap().uri.starts_with("x-sonos-htastream:"), "still on the TV");
    }

    /// A yes is for the number of songs that was named: songs that came (or went) after it leave the queue alone, with nothing changed.
    #[test]
    fn a_yes_to_a_number_of_songs_is_not_a_yes_to_another_number() {
        for (held, said) in [(5, 3), (2, 3)] {
            let sp = FakeSpeaker::new();
            sp.fill_queue(held);
            let Err(now) = start_if(&sp, &playlist(), Agreed::Songs(said)).unwrap() else { panic!("{held} songs, said yes to {said}: it must stop") };
            assert_eq!((now.room.as_str(), now.tracks), ("Fake Room", held));
            assert_eq!(sp.queue().len(), held, "the queue is as it was");
            assert!(sp.queue_log().is_empty(), "nothing was emptied or added");
        }
        let sp = FakeSpeaker::new();
        sp.fill_queue(3);
        assert_eq!(start_if(&sp, &playlist(), Agreed::Songs(3)).unwrap(), Ok(Started::Playing));
        assert_eq!(sp.queue().len(), 1, "the number that was named: replaced");
    }

    #[test]
    fn a_yes_to_a_number_never_stops_an_empty_queue_and_a_yes_to_anything_is_taken_as_it_is() {
        let sp = FakeSpeaker::new();
        assert_eq!(start_if(&sp, &playlist(), Agreed::Songs(4)).unwrap(), Ok(Started::Playing), "nothing is thrown away");
        let sp = FakeSpeaker::new();
        sp.fill_queue(9);
        assert_eq!(start_if(&sp, &playlist(), Agreed::Any).unwrap(), Ok(Started::Playing), "a yes typed with the command names no number");
        let sp = FakeSpeaker::new();
        sp.fill_queue(2);
        let Ok(Started::Replaces(r)) = start_if(&sp, &playlist(), Agreed::No).unwrap() else { panic!("no yes: ask") };
        assert_eq!(r.tracks, 2);
    }

    #[test]
    fn a_queue_that_cannot_be_counted_again_is_left_alone() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(3);
        sp.fail_queue_size(true);
        assert!(start_if(&sp, &playlist(), Agreed::Songs(3)).is_err());
        assert_eq!(sp.queue().len(), 3);
        assert!(sp.queue_log().is_empty());
    }

    #[test]
    fn an_empty_queue_loses_nothing_so_nobody_is_asked() {
        let sp = FakeSpeaker::new();
        assert_eq!(start(&sp, &playlist(), false).unwrap(), Started::Playing);
        assert_eq!(sp.queue().len(), 1);
    }

    #[test]
    fn a_grouped_room_is_refused_for_a_playlist_even_when_agreed() {
        let sp = FakeSpeaker::new();
        sp.set_coordinator("RINCON_FAKE01400", "RINCON_OTHER");
        sp.fill_queue(2);
        let e = start(&sp, &playlist(), true).unwrap_err().to_string();
        assert!(e.contains("plays together with another room") && e.contains("sonostune ungroup"), "{e}");
        assert_eq!(sp.queue().len(), 2, "the queue is untouched");
    }

    #[test]
    fn a_queue_that_cannot_be_counted_is_an_error_and_not_a_yes() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(2);
        sp.fail_queue_size(true);
        assert!(start(&sp, &playlist(), false).is_err());
        assert_eq!(sp.queue().len(), 2);
    }

    #[test]
    fn a_playlist_that_will_not_go_in_after_the_queue_was_emptied_says_so() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(4);
        sp.refuse_queue(true);
        let e = start(&sp, &playlist(), true).unwrap_err().to_string();
        assert_eq!(e, "The queue in Fake Room was emptied, but \"Focus\" didn't go in: no. Play it again to fill the queue.");
        assert_eq!(sp.queue().len(), 0, "the old songs really are gone, as the message says");
    }

    #[test]
    fn a_playlist_that_is_in_but_will_not_start_says_so() {
        let sp = FakeSpeaker::new();
        sp.fail_buttons(true);
        let e = start(&sp, &playlist(), false).unwrap_err().to_string();
        assert!(e.starts_with("\"Focus\" is in the queue in Fake Room, but it wouldn't start: ") && e.ends_with(". Check the speaker is on, then play it again."), "{e}");
        assert_eq!(sp.queue().len(), 1);
    }

    #[test]
    fn a_failure_before_the_queue_is_emptied_is_not_called_that() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(2);
        sp.fail_queue_size(true);
        let e = start(&sp, &playlist(), false).unwrap_err().to_string();
        assert!(!e.contains("was emptied"), "{e}");
        assert_eq!(sp.queue().len(), 2);
    }

    #[test]
    fn a_speaker_that_says_no_leaves_the_error_for_the_caller() {
        let sp = FakeSpeaker::new();
        sp.refuse_queue(true);
        assert!(start(&sp, &playlist(), true).is_err());
        assert!(start(&sp, &radio(1), false).is_err());
    }
}
