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

/// Everything under `id`, asked a page at a time, and whether that is all of it: false when the speaker stopped before the number
/// it said it has (or we did, at `MOST`).
fn read(sp: &dyn Speaker, id: &str) -> R<(Vec<Entry>, bool)> {
    let mut out = Vec::new();
    let mut start = 0;
    loop {
        let page = sp.browse(id, start, PAGE)?;
        out.extend(page.entries);
        // the speaker's own count says where the next page starts: some entries may have been left out
        start += page.returned;
        if page.returned == 0 || start >= page.total || start >= MOST {
            return Ok((out, start >= page.total));
        }
    }
}

fn all(sp: &dyn Speaker, id: &str) -> R<Vec<Entry>> {
    Ok(read(sp, id)?.0)
}

pub fn favourites(sp: &dyn Speaker) -> R<Vec<Entry>> {
    all(sp, FAVOURITES)
}

pub fn playlists(sp: &dyn Speaker) -> R<Vec<Entry>> {
    all(sp, PLAYLISTS)
}

/// The Sonos playlists, or None when the speaker gave fewer than it says it has. For a caller to whom "not in the list" is proof.
pub fn whole_playlists(sp: &dyn Speaker) -> R<Option<Vec<Entry>>> {
    let (list, whole) = read(sp, PLAYLISTS)?;
    Ok(whole.then_some(list))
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

/// Where an added favourite goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// At the end of the queue.
    End,
    /// Right after the track that plays now, when the speaker plays from its queue. When it doesn't (radio, TV), no track is
    /// next: it goes to the end and the answer says it won't play until the queue plays.
    Next,
}

impl Place {
    /// The flag a person typed, for the messages.
    pub fn flag(self) -> &'static str {
        match self {
            Place::End => "--add",
            Place::Next => "--next",
        }
    }
}

/// The speaker plays from its queue, but the number of the track can't be read, so "right after it" can't be told. Nothing was added.
/// A typed error, so the command line can name its own flag (`for_command`) and the window names none (`Display`).
#[derive(Debug)]
pub struct NoTrackNumber {
    room: String,
    title: String,
}

impl NoTrackNumber {
    fn said(&self, how: &str, flag: &str) -> String {
        msg!("favourite-next-unreadable", room = self.room.as_str(), title = self.title.as_str(), how = how, flag = flag)
    }

    /// The same for the command line, which says which flag puts it at the end.
    pub fn for_command(&self, flag: &str) -> String {
        self.said("command", flag)
    }
}

impl std::fmt::Display for NoTrackNumber {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.said("window", ""))
    }
}

impl std::error::Error for NoTrackNumber {}

/// What `add` did.
#[derive(Debug, PartialEq, Eq)]
pub struct Added {
    pub room: String,
    pub title: String,
    /// The track numbers it got in the queue, first and last. None when the queue could not be counted again afterwards, and
    /// when shuffle is on with "next": the speaker then chooses where the tracks go, so no place is claimed (`count` still is).
    pub numbers: Option<(usize, usize)>,
    /// How many tracks went in. None when the queue could not be counted again afterwards.
    pub count: Option<usize>,
    /// How it was placed: right after what plays, at the end, or at the end because nothing from the queue plays.
    pub placed: Placed,
    /// Shuffle is on, so the queue isn't played in order.
    pub shuffled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placed {
    AfterCurrent,
    End,
    /// Asked for next, but the speaker doesn't play from its queue.
    EndNotPlaying,
}

impl Added {
    /// What was done, for a person.
    pub fn words(&self) -> String {
        let (title, room) = (clean_text(&self.title), self.room.as_str());
        let place = match self.placed {
            Placed::AfterCurrent => "next",
            Placed::End | Placed::EndNotPlaying => "end",
        };
        if self.shuffled && self.placed == Placed::AfterCurrent {
            return match self.count {
                Some(count) => msg!("favourite-added-shuffled", title = title, room = room, count = (count as i64)),
                None => msg!("favourite-added-shuffled-uncounted", title = title, room = room),
            };
        }
        let mut s = match self.numbers {
            Some((first, last)) => msg!("favourite-added", title = title, room = room, place = place, count = ((last - first + 1) as i64), first = (first as i64), last = (last as i64)),
            None => msg!("favourite-added-uncounted", title = title, room = room, place = place),
        };
        if self.placed == Placed::EndNotPlaying {
            s += &format!(" {}", msg!("favourite-added-not-playing", room = room));
        }
        s
    }
}

/// Put `entry` in the queue without touching what plays: at the end, or right after the track that plays now. The queue is never
/// emptied or replaced, and the play mode and the volume are left alone. Nothing is asked of the speaker when the favourite
/// can't wait in the queue (a radio station, a line-in) or the room follows another one. The caller picked the room that
/// leads its group (see `leader::lead`).
///
/// The queue is counted before and after, so the answer says how many tracks went in and where. When the speaker fails
/// or the answer is lost, the queue is counted again to say what is known, and nothing is added a second time.
pub fn add(sp: &dyn QueueSpeaker, entry: &Entry, place: Place) -> R<Added> {
    let (room, title) = (sp.player().room.clone(), clean_text(&entry.title));
    if !entry.can_queue() {
        return Err(msg!("favourite-cant-queue", title = title, flag = place.flag()).into());
    }
    // a room that follows another has no queue of its own
    queue::prepare(sp, Mode::Add, true)?;
    let before = sp.queue_size().map_err(|e| msg!("load-cant-see", room = room.as_str(), why = e.to_string()))?;
    let (at, placed) = match place {
        Place::End => (0, Placed::End),
        Place::Next => match sp.current_track().map_err(|e| msg!("favourite-cant-see-playing", room = room.as_str(), why = e.to_string()))? {
            // the last track has nothing after it: that is the end
            Some(n) if n >= before => (0, Placed::AfterCurrent),
            Some(n) => (n + 1, Placed::AfterCurrent),
            None => {
                // no number: either the speaker plays something else (radio, TV), or it plays from its queue and the number can't be read.
                // The first goes to the end; the second stops here, because the end is not what was asked for
                let on_queue = sp.media().map_err(|e| msg!("favourite-cant-see-playing", room = room.as_str(), why = e.to_string()))?.uri == sp.player().queue_uri();
                if on_queue {
                    return Err(NoTrackNumber { room, title }.into());
                }
                (0, Placed::EndNotPlaying)
            }
        },
    };
    // shuffle only matters for "next"; a speaker that can't say is taken as not shuffling
    let shuffled = place == Place::Next && sp.play_modes().ok().and_then(|m| m.mode.shuffle()).unwrap_or(false);
    let first = if at == 0 { before + 1 } else { at };
    let item = Media { uri: entry.uri.clone(), meta: entry.meta.clone() };
    if let Err(e) = sp.insert_item_in_queue(&item, at) {
        // the demo refuses and changes nothing: its own words
        if e.downcast_ref::<NoSound>().is_some() {
            return Err(e);
        }
        let why = sentence(&*e);
        return Err(match sp.queue_size() {
            Ok(now) if now == before => msg!("favourite-add-nothing", title = title, room = room.as_str(), why = why),
            Ok(now) if now > before => msg!("favourite-add-some", title = title, room = room.as_str(), count = ((now - before) as i64), why = why),
            _ => msg!("favourite-add-unsure", title = title, room = room.as_str(), why = why),
        }
        .into());
    }
    let count = match sp.queue_size() {
        Ok(now) if now > before => Some(now - before),
        Ok(now) => return Err(msg!("favourite-add-unseen", title = title, room = room.as_str(), count = (now as i64)).into()),
        Err(_) => None,
    };
    // With shuffle on, the speaker put the tracks at the end of the queue's own order, not after the track that plays (seen on an
    // Arc Ultra), so "next" claims no numbers: only how many went in
    let claims_place = !(shuffled && placed == Placed::AfterCurrent);
    let numbers = count.filter(|_| claims_place).map(|n| (first, first + n - 1));
    Ok(Added { room, title: entry.title.clone(), numbers, count, placed, shuffled })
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

    /// A fake speaker that plays track `at` of a queue of `held`, with playlists that open into `tracks` tracks.
    fn playing_queue(held: usize, at: usize, tracks: usize) -> FakeSpeaker {
        let sp = FakeSpeaker::new();
        sp.fill_queue(held);
        sp.containers_hold(tracks);
        sp.queue_to_track(at).unwrap();
        sp.play().unwrap();
        sp
    }

    fn numbers(a: &Added) -> Option<(usize, usize)> {
        a.numbers
    }

    #[test]
    fn at_the_end_goes_after_the_last_track_and_what_plays_carries_on() {
        let sp = playing_queue(5, 2, 12);
        let log_before = sp.actions();
        let a = add(&sp, &playlist(), Place::End).unwrap();
        assert_eq!((numbers(&a), a.placed), (Some((6, 17)), Placed::End));
        assert_eq!(sp.queue().len(), 17);
        assert_eq!(sp.queue_log().last().unwrap(), &format!("insert {} at 0", playlist().uri));
        assert_eq!(sp.current_track().unwrap(), Some(2), "the same track plays");
        assert_eq!(sp.transport().unwrap(), "PLAYING");
        assert_eq!(sp.actions(), log_before, "nothing was pressed, set or changed");
        assert!(!sp.queue_log().iter().any(|l| l == "clear"), "the queue is never emptied");
        let words = a.words();
        assert!(words.contains("end of the queue in Fake Room") && words.contains("12 tracks, numbers 6 to 17") && words.contains("Nothing was started or stopped"), "{words}");
    }

    #[test]
    fn next_goes_right_after_the_track_that_plays_now() {
        let sp = playing_queue(5, 2, 3);
        let a = add(&sp, &playlist(), Place::Next).unwrap();
        assert_eq!((numbers(&a), a.placed), (Some((3, 5)), Placed::AfterCurrent));
        assert_eq!(sp.queue_log().last().unwrap(), &format!("insert {} at 3", playlist().uri));
        assert_eq!(sp.queue().len(), 8);
        assert_eq!(sp.current_track().unwrap(), Some(2));
        assert!(a.words().contains("right after the track that plays now") && a.words().contains("3 tracks, numbers 3 to 5"), "{}", a.words());
    }

    #[test]
    fn next_after_the_last_track_is_the_end_and_one_track_is_said_as_one() {
        let sp = playing_queue(4, 4, 1);
        let a = add(&sp, &playlist(), Place::Next).unwrap();
        assert_eq!(numbers(&a), Some((5, 5)));
        assert!(sp.queue_log().last().unwrap().ends_with(" at 0"));
        assert!(a.words().contains("track number 5"), "{}", a.words());
    }

    #[test]
    fn next_when_the_queue_is_not_what_plays_goes_to_the_end_and_says_it_waits() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(3);
        sp.containers_hold(2);
        // the fake starts on the TV
        let a = add(&sp, &playlist(), Place::Next).unwrap();
        assert_eq!((numbers(&a), a.placed), (Some((4, 5)), Placed::EndNotPlaying));
        assert!(sp.queue_log().last().unwrap().ends_with(" at 0"));
        assert!(sp.media().unwrap().uri.starts_with("x-sonos-htastream:"), "the TV plays on");
        assert!(a.words().contains("won't play until you play the queue") && a.words().contains("isn't playing from its queue"), "{}", a.words());
    }

    #[test]
    fn next_stops_before_anything_is_sent_when_what_plays_cannot_be_seen() {
        let sp = playing_queue(3, 1, 2);
        sp.fail_media(true);
        let log_before = sp.actions();
        let e = add(&sp, &playlist(), Place::Next).unwrap_err().to_string();
        assert!(e.contains("Couldn't see what plays in Fake Room") && e.contains("Nothing was added"), "{e}");
        sp.fail_media(false);
        assert_eq!(sp.queue().len(), 3);
        assert!(!sp.queue_log().iter().any(|l| l.starts_with("insert")), "{:?}", sp.queue_log());
        assert_eq!(sp.actions(), log_before);
    }

    #[test]
    fn next_stops_when_there_is_no_track_number_and_what_is_loaded_cannot_be_read_either() {
        let sp = playing_queue(3, 1, 2);
        sp.playing_track(0);
        // the track number is asked first and reads what is loaded once; the question after it gets no answer
        sp.fail_media_after(1);
        let log_before = sp.actions();
        let e = add(&sp, &playlist(), Place::Next).unwrap_err().to_string();
        sp.fail_media_after(usize::MAX);
        assert!(e.contains("Couldn't see what plays in Fake Room") && e.contains("Nothing was added"), "{e}");
        assert_eq!(sp.queue().len(), 3, "not put at the end as if the speaker played something else");
        assert!(!sp.queue_log().iter().any(|l| l.starts_with("insert")), "{:?}", sp.queue_log());
        assert_eq!(sp.actions(), log_before);
    }

    #[test]
    fn next_stops_before_anything_is_added_when_the_queue_plays_but_the_track_number_cannot_be_read() {
        let sp = playing_queue(5, 2, 3);
        sp.playing_track(0);
        let log_before = sp.actions();
        let e = add(&sp, &playlist(), Place::Next).unwrap_err();
        let said = e.to_string();
        assert!(said.contains("Couldn't tell which track plays in Fake Room") && said.contains("Nothing was added") && said.contains("add to the queue"), "{said}");
        assert!(!said.contains("--add") && !said.contains("isn't playing from its queue"), "{said}");
        let t = e.downcast_ref::<NoTrackNumber>().expect("a typed error, so the command line can name its own flag");
        assert!(t.for_command("--add").contains("Use --add to put it at the end") && !t.for_command("--add").contains("add to the queue"), "{}", t.for_command("--add"));
        assert_eq!(sp.queue().len(), 5);
        assert!(!sp.queue_log().iter().any(|l| l.starts_with("insert")));
        assert_eq!(sp.actions(), log_before);
        // the end needs no track number: it still works
        assert_eq!(add(&sp, &playlist(), Place::End).unwrap().placed, Placed::End);
    }

    #[test]
    fn with_shuffle_on_next_says_how_many_went_in_and_claims_no_place() {
        use crate::domain::playmode::{Mode, Repeat};
        let sp = playing_queue(5, 2, 2);
        sp.set_play_mode(&Mode::Known { shuffle: true, repeat: Repeat::Off }).unwrap();
        let before = sp.actions();
        let a = add(&sp, &playlist(), Place::Next).unwrap();
        let words = a.words();
        assert!(a.shuffled && a.numbers.is_none() && a.count == Some(2), "{a:?}");
        assert!(words.contains("2 tracks") && words.contains("Shuffle is on") && words.contains("any moment"), "{words}");
        assert!(!words.contains("right after") && !words.contains("numbers") && !words.contains("track number"), "{words}");
        assert_eq!(sp.queue_log().last().unwrap(), &format!("insert {} at 3", playlist().uri));
        assert_eq!(sp.actions(), before, "shuffle is left on");
        assert_eq!(sp.play_modes().unwrap().mode.shuffle(), Some(true));
        // the end has no such note: it is the end whatever the order
        let b = add(&sp, &playlist(), Place::End).unwrap();
        assert!(!b.words().contains("Shuffle") && b.numbers.is_some(), "{}", b.words());
    }

    #[test]
    fn with_shuffle_on_and_the_queue_not_countable_next_names_no_place_and_no_number() {
        use crate::domain::playmode::{Mode, Repeat};
        let sp = playing_queue(5, 2, 2);
        sp.set_play_mode(&Mode::Known { shuffle: true, repeat: Repeat::Off }).unwrap();
        sp.blind_after_insert(true);
        let a = add(&sp, &playlist(), Place::Next).unwrap();
        let words = a.words();
        assert!(a.shuffled && a.count.is_none() && a.numbers.is_none(), "{a:?}");
        assert!(words.contains("Shuffle is on") && words.contains("any moment") && words.contains("didn't say how many"), "{words}");
        assert!(!words.contains("right after") && !words.contains("numbers") && !words.contains("track number") && !words.contains("end of the queue"), "{words}");
        assert!(!words.chars().any(|c| c.is_ascii_digit()), "{words}");
    }

    #[test]
    fn a_radio_station_and_a_stream_never_reach_the_speaker_and_say_what_to_do() {
        let sp = playing_queue(3, 1, 1);
        for place in [Place::End, Place::Next] {
            let e = add(&sp, &radio(1), place).unwrap_err().to_string();
            assert!(e.contains("Station 1") && e.contains("can't wait in the queue") && e.contains(&format!("leave out {}", place.flag())), "{e}");
        }
        assert_eq!(sp.queue().len(), 3);
        assert!(sp.queue_log().is_empty(), "{:?}", sp.queue_log());
        assert!(sp.browses().is_empty());
    }

    #[test]
    fn a_room_in_a_group_is_refused_before_anything_is_added() {
        let sp = playing_queue(3, 1, 1);
        sp.set_coordinator("RINCON_FAKE01400", "RINCON_OTHER");
        let e = add(&sp, &playlist(), Place::End).unwrap_err().to_string();
        assert!(e.contains("plays together with another room"), "{e}");
        assert_eq!(sp.queue().len(), 3);
    }

    #[test]
    fn a_speaker_that_says_no_leaves_the_queue_alone_and_says_so() {
        let sp = playing_queue(3, 1, 1);
        sp.refuse_queue(true);
        let e = add(&sp, &playlist(), Place::End).unwrap_err().to_string();
        assert!(e.contains("didn't go into the queue in Fake Room") && e.contains("The queue is as it was"), "{e}");
        assert_eq!(sp.queue().len(), 3);
    }

    #[test]
    fn a_lost_answer_after_the_tracks_went_in_says_so_and_does_not_invite_a_second_add_blindly() {
        let sp = playing_queue(3, 1, 4);
        sp.lose_answer(true);
        let e = add(&sp, &playlist(), Place::End).unwrap_err().to_string();
        assert!(e.contains("4 more tracks") && e.contains("all of \"Focus\" or only part") && e.contains("so it isn't added twice") && !e.contains("only in part"), "{e}");
        assert_eq!(sp.queue().len(), 7, "added once");
    }

    #[test]
    fn when_the_queue_can_not_be_read_again_nothing_is_claimed() {
        let sp = playing_queue(3, 1, 4);
        sp.lose_answer(true);
        sp.blind_after_insert(true);
        let e = add(&sp, &playlist(), Place::End).unwrap_err().to_string();
        assert!(e.contains("Can't tell if") && e.contains("so it isn't added twice"), "{e}");
        // and when the answer came but the count after it did not, it went in and is said without numbers
        let sp = playing_queue(3, 1, 4);
        sp.blind_after_insert(true);
        let a = add(&sp, &playlist(), Place::End).unwrap();
        assert_eq!(a.numbers, None);
        assert!(a.words().contains("didn't say how many"), "{}", a.words());
    }

    #[test]
    fn a_yes_that_changed_nothing_is_not_called_a_success() {
        let sp = playing_queue(3, 1, 0);
        let e = add(&sp, &playlist(), Place::End).unwrap_err().to_string();
        assert!(e.contains("still holds 3 tracks") && e.contains("so it isn't added twice"), "{e}");
    }

    #[test]
    fn a_queue_that_can_not_be_read_before_stops_before_anything_is_added() {
        let sp = playing_queue(3, 1, 1);
        sp.fail_queue_size(true);
        let e = add(&sp, &playlist(), Place::End).unwrap_err().to_string();
        assert!(e.contains("Couldn't see what is in the queue"), "{e}");
        assert!(!sp.queue_log().iter().any(|l| l.starts_with("insert")));
    }

    #[test]
    fn a_single_song_can_be_queued() {
        let sp = playing_queue(2, 1, 1);
        let song = Entry { kind: Kind::Song, uri: "x-sonos-spotify:spotify%3atrack%3a1?sid=9".into(), ..playlist() };
        assert_eq!(numbers(&add(&sp, &song, Place::Next).unwrap()), Some((2, 2)));
    }
}
