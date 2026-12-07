//! Looking at the speaker's queue and changing it: play a track, take tracks
//! out, move one, empty it, keep it as a Sonos playlist.
//!
//! A read gives a `Snapshot`: the tracks and the speaker's number for that state
//! of the queue. Every change goes back with that number, so a queue someone
//! changed in the Sonos app in the meantime is turned down by the speaker
//! instead of the wrong track going. The caller reads again after a change.
//!
//! A room that plays together with another room has no queue of its own: its
//! queue is the one of the room that leads the group. `leader` finds that room.

use super::ports::{QueueSpeaker, SaidNo, Speaker};
use crate::domain::now::clean_text;
use crate::domain::playqueue::{self as pq, Block};
use crate::domain::tracklist::TrackInfo;
use crate::domain::Player;
use crate::R;

/// What a person is told when the queue is not the one they looked at.
pub const CHANGED: &str = "The queue changed in the Sonos app. Look again and retry.";

/// How many tracks are asked for at a time.
const PAGE: usize = 100;

/// The queue of one room, as it was when it was read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// The room whose queue this is: the one that leads the group.
    pub room: String,
    pub tracks: Vec<TrackInfo>,
    /// The speaker's number for this state of the queue.
    pub update_id: u64,
    /// The track playing from the queue (counted from 1), when it is playing from it.
    pub current: Option<usize>,
}

impl Snapshot {
    /// The track a person means, or a sentence on what is wrong with the number.
    fn check(&self, n: usize) -> R<()> {
        if self.tracks.is_empty() {
            return Err(format!("The queue in {} is empty. Put songs in it first.", self.room).into());
        }
        if n == 0 || n > self.tracks.len() {
            return Err(format!("There is no track {n} in the queue in {}. It has {}. Look at the queue for the numbers.", self.room, pq::tracks(self.tracks.len())).into());
        }
        Ok(())
    }

    fn named(&self, n: usize) -> String {
        format!("track {n} (\"{}\")", pq::label(&self.tracks[n - 1]))
    }
}

/// The room whose queue is the one to work on: None when it is this room's own,
/// the room that leads the group when this one plays together with others.
/// `rooms` lists the rooms on the network, asked only when it is needed.
pub fn leader(sp: &dyn Speaker, rooms: &dyn Fn() -> Vec<Player>) -> R<Option<Player>> {
    let p = sp.player();
    let room = clean_text(&p.room);
    let lead = sp.coordinator_of(&p.uuid).map_err(|e| format!("Couldn't check whether {room} plays together with another room: {e}. Check the speaker is on and on the same network, then try again."))?;
    if lead == p.uuid {
        return Ok(None);
    }
    match rooms().into_iter().find(|r| r.uuid == lead) {
        Some(l) => Ok(Some(l)),
        None => Err(format!("{room} plays together with another room, but the room that leads the group wasn't found. Check the speakers are on and on the same Wi-Fi, then try again.").into()),
    }
}

/// "Kitchen plays together with Den, so this is the queue of Den, which leads the group."
pub fn lead_note(asked: &Player, leader: &Player) -> String {
    format!("{} plays together with {}, so this is the queue of {}, which leads the group.", clean_text(&asked.room), clean_text(&leader.room), clean_text(&leader.room))
}

/// The speaker said no (it says what to do), or could not be reached.
fn plain(e: Box<dyn std::error::Error + Send + Sync>) -> Box<dyn std::error::Error + Send + Sync> {
    if e.downcast_ref::<SaidNo>().is_some() {
        return e;
    }
    "Couldn't reach the speaker. Check that it is on and on the same Wi-Fi, then try again.".into()
}

/// A change the speaker turned down. When the queue is not the state we
/// changed from, that is the reason; otherwise the speaker's own words stand.
fn refused(sp: &dyn QueueSpeaker, sent: u64, e: Box<dyn std::error::Error + Send + Sync>) -> Box<dyn std::error::Error + Send + Sync> {
    if e.downcast_ref::<SaidNo>().is_some() && matches!(sp.read_queue(1, 1), Ok(p) if p.update_id != sent) {
        return Box::new(SaidNo(CHANGED.into()));
    }
    plain(e)
}

/// Read the whole queue, a page at a time.
pub fn read(sp: &dyn QueueSpeaker) -> R<Snapshot> {
    let room = clean_text(&sp.player().room);
    let (mut tracks, mut update) = (Vec::new(), None);
    let total = loop {
        let page = sp.read_queue(tracks.len() + 1, PAGE).map_err(plain)?;
        match update {
            None => update = Some(page.update_id),
            // the queue changed while we were reading it: what we hold is a mix
            Some(u) if u != page.update_id => return Err(CHANGED.into()),
            Some(_) => {}
        }
        let total = page.total;
        let got = page.tracks.len();
        tracks.extend(page.tracks.into_iter().map(clean));
        if got == 0 || tracks.len() >= total {
            break total;
        }
    };
    if tracks.len() < total {
        return Err(format!("Couldn't read the whole queue in {room}: got {} of {total} tracks. Try again.", tracks.len()).into());
    }
    tracks.truncate(total);
    // not knowing what plays is not a reason to hide the list
    let current = sp.current_track().ok().flatten().filter(|n| *n <= tracks.len());
    Ok(Snapshot { room, tracks, update_id: update.unwrap_or_default(), current })
}

fn clean(t: TrackInfo) -> TrackInfo {
    TrackInfo { title: clean_text(&t.title), artist: clean_text(&t.artist), album: clean_text(&t.album), duration: t.duration }
}

/// Play from this track on.
pub fn play(sp: &dyn QueueSpeaker, snap: &Snapshot, n: usize) -> R<String> {
    snap.check(n)?;
    sp.play_track(n).map_err(plain)?;
    Ok(format!("Playing {} from the queue in {}.", snap.named(n), snap.room))
}

/// Take these tracks out. The rest close up, so the numbers after them move down.
pub fn remove(sp: &dyn QueueSpeaker, snap: &Snapshot, block: Block) -> R<String> {
    snap.check(block.first)?;
    snap.check(block.last)?;
    sp.remove_tracks(block.first, block.count(), snap.update_id).map_err(|e| refused(sp, snap.update_id, e))?;
    Ok(if block.count() == 1 {
        format!("Removed {} from the queue in {}.", snap.named(block.first), snap.room)
    } else {
        format!("Removed tracks {} to {} ({}) from the queue in {}.", block.first, block.last, pq::tracks(block.count()), snap.room)
    })
}

/// Put track `from` in place `to`; the tracks between shift by one.
pub fn move_track(sp: &dyn QueueSpeaker, snap: &Snapshot, from: usize, to: usize) -> R<String> {
    snap.check(from)?;
    snap.check(to)?;
    let Some(before) = pq::insert_before(from, to) else {
        return Ok(format!("Track {from} is already in place {to}. Nothing changed."));
    };
    sp.move_tracks(from, 1, before, snap.update_id).map_err(|e| refused(sp, snap.update_id, e))?;
    Ok(format!("Moved {} to place {to} in the queue in {}.", snap.named(from), snap.room))
}

/// What emptying the queue would throw away. It can't be put back.
#[derive(Debug, PartialEq, Eq)]
pub struct Emptying {
    pub room: String,
    pub tracks: usize,
}

impl Emptying {
    /// "This empties the queue in Kitchen (12 tracks). It can't be put back."
    pub fn notice(&self) -> String {
        format!("This empties the queue in {} ({}). It can't be put back.", self.room, pq::tracks(self.tracks))
    }

    /// The notice and the question for the command line.
    pub fn question(&self) -> String {
        format!("{} Go on? [y/N]", self.notice())
    }
}

/// What emptying would throw away, asked fresh. Nothing is changed.
pub fn emptying(sp: &dyn QueueSpeaker) -> R<Emptying> {
    Ok(Emptying { room: clean_text(&sp.player().room), tracks: sp.queue_size().map_err(plain)? })
}

/// Empty the queue. The caller has asked first (see `emptying`).
pub fn clear(sp: &dyn QueueSpeaker) -> R<String> {
    let room = clean_text(&sp.player().room);
    sp.clear_queue().map_err(plain)?;
    Ok(format!("Emptied the queue in {room}."))
}

/// Keep the queue as a Sonos playlist with this name.
pub fn save(sp: &dyn QueueSpeaker, name: &str) -> R<String> {
    let (room, name) = (clean_text(&sp.player().room), clean_text(name));
    if name.is_empty() {
        return Err("Give the playlist a name.".into());
    }
    let n = sp.queue_size().map_err(plain)?;
    if n == 0 {
        return Err(format!("The queue in {room} is empty, so there is nothing to save. Put songs in it first.").into());
    }
    sp.save_queue(&name).map_err(plain)?;
    Ok(format!("Saved the queue in {room} ({}) as the Sonos playlist \"{name}\". It shows with the other playlists in the Sonos app.", pq::tracks(n)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::FakeSpeaker;
    use crate::domain::playqueue::parse_block;

    fn titles(sp: &FakeSpeaker) -> Vec<String> {
        sp.queue().iter().map(|e| e.info.title.clone()).collect()
    }

    fn block(s: &str) -> Block {
        parse_block(s).unwrap()
    }

    #[test]
    fn the_queue_is_read_with_its_numbers_and_what_plays() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(3);
        sp.play_from_queue_at(2);
        let s = read(&sp).unwrap();
        assert_eq!((s.room.as_str(), s.tracks.len(), s.current), ("Fake Room", 3, Some(2)));
        assert_eq!(s.tracks[1].title, "Old 1");
        assert_eq!(s.update_id, sp.queue_update_id());
    }

    #[test]
    fn nothing_is_marked_when_the_speaker_plays_something_else_or_cant_say() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(3);
        assert_eq!(read(&sp).unwrap().current, None, "the TV is on");
        sp.play_from_queue_at(2);
        sp.fail_media(true);
        let s = read(&sp).unwrap();
        assert_eq!((s.tracks.len(), s.current), (3, None), "the list still shows");
    }

    #[test]
    fn a_long_queue_is_read_in_pages_until_every_track_is_there() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(250);
        sp.list_at_most(40);
        let s = read(&sp).unwrap();
        assert_eq!(s.tracks.len(), 250);
        assert_eq!((s.tracks[0].title.as_str(), s.tracks[249].title.as_str()), ("Old 0", "Old 249"));
        let starts: Vec<usize> = sp.browses().iter().map(|b| b.1).collect();
        assert_eq!(starts, [1, 41, 81, 121, 161, 201, 241]);
        assert!(sp.browses().iter().all(|b| b.2 == PAGE));
    }

    #[test]
    fn an_empty_queue_reads_as_empty() {
        let sp = FakeSpeaker::new();
        let s = read(&sp).unwrap();
        assert!(s.tracks.is_empty());
        assert!(remove(&sp, &s, block("1")).unwrap_err().to_string().contains("is empty"));
    }

    #[test]
    fn a_speaker_that_stops_giving_tracks_is_an_error_not_a_short_queue() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(10);
        sp.list_at_most(0);
        let e = read(&sp).unwrap_err().to_string();
        assert!(e.contains("got 0 of 10") && e.contains("Try again"), "{e}");
    }

    #[test]
    fn a_queue_that_cant_be_reached_says_what_to_do() {
        let sp = FakeSpeaker::new();
        sp.fail_queue_size(true);
        let e = read(&sp).unwrap_err().to_string();
        assert!(e.contains("Couldn't reach the speaker") && e.contains("try again"), "{e}");
        assert!(!e.contains("HTTP"), "no raw errors: {e}");
    }

    #[test]
    fn removing_one_track_takes_that_one_and_says_which() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(5);
        let s = read(&sp).unwrap();
        assert_eq!(remove(&sp, &s, block("2")).unwrap(), "Removed track 2 (\"Old 1\") from the queue in Fake Room.");
        assert_eq!(titles(&sp), ["Old 0", "Old 2", "Old 3", "Old 4"]);
        assert_eq!(sp.queue_log(), ["remove 2"]);
    }

    #[test]
    fn removing_a_block_takes_the_whole_block() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(6);
        let s = read(&sp).unwrap();
        assert_eq!(remove(&sp, &s, block("2-4")).unwrap(), "Removed tracks 2 to 4 (3 tracks) from the queue in Fake Room.");
        assert_eq!(titles(&sp), ["Old 0", "Old 4", "Old 5"]);
        assert_eq!(sp.queue_log(), ["remove 2-4"]);
        // the last one, and a block to the end
        let s = read(&sp).unwrap();
        remove(&sp, &s, block("2-3")).unwrap();
        assert_eq!(titles(&sp), ["Old 0"]);
    }

    #[test]
    fn a_number_past_the_end_is_refused_before_the_speaker_is_asked() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(3);
        let s = read(&sp).unwrap();
        for b in ["4", "2-4", "9"] {
            let e = remove(&sp, &s, block(b)).unwrap_err().to_string();
            assert!(e.contains("There is no track") && e.contains("It has 3 tracks"), "{b}: {e}");
        }
        assert!(play(&sp, &s, 0).unwrap_err().to_string().contains("There is no track 0"));
        assert!(move_track(&sp, &s, 1, 4).is_err() && move_track(&sp, &s, 4, 1).is_err());
        assert!(sp.queue_log().is_empty());
        assert_eq!(sp.queue().len(), 3);
    }

    #[test]
    fn moving_up_down_to_the_end_and_to_the_start() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(5);
        let order = |sp: &FakeSpeaker| titles(sp).iter().map(|t| t.trim_start_matches("Old ").to_string()).collect::<Vec<_>>().join("");
        let s = read(&sp).unwrap();
        assert_eq!(move_track(&sp, &s, 5, 2).unwrap(), "Moved track 5 (\"Old 4\") to place 2 in the queue in Fake Room.");
        assert_eq!(order(&sp), "04123");
        let s = read(&sp).unwrap();
        move_track(&sp, &s, 2, 5).unwrap();
        assert_eq!(order(&sp), "01234");
        let s = read(&sp).unwrap();
        move_track(&sp, &s, 1, 5).unwrap();
        assert_eq!(order(&sp), "12340");
        let s = read(&sp).unwrap();
        move_track(&sp, &s, 5, 1).unwrap();
        assert_eq!(order(&sp), "01234");
        // what the speaker was told: in front of the track in place 2, and in front of what is in 6 (past the end)
        assert_eq!(sp.queue_log(), ["move 5+1 before 2", "move 2+1 before 6", "move 1+1 before 6", "move 5+1 before 1"]);
    }

    #[test]
    fn moving_a_track_to_where_it_is_changes_nothing_and_says_so() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(3);
        let s = read(&sp).unwrap();
        assert_eq!(move_track(&sp, &s, 2, 2).unwrap(), "Track 2 is already in place 2. Nothing changed.");
        assert!(sp.queue_log().is_empty());
    }

    #[test]
    fn a_queue_changed_elsewhere_is_refused_and_nothing_else_is_touched() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(5);
        let s = read(&sp).unwrap();
        sp.change_queue_elsewhere(); // "Old 0" goes in the Sonos app: the numbers all shift
        let before = titles(&sp);
        for e in [remove(&sp, &s, block("2")).unwrap_err(), move_track(&sp, &s, 3, 1).unwrap_err()] {
            assert_eq!(e.to_string(), CHANGED);
            assert!(e.downcast_ref::<SaidNo>().is_some());
        }
        assert_eq!(titles(&sp), before, "the wrong track did not go");
        assert!(sp.queue_log().is_empty());
        // looking again and retrying works
        let s = read(&sp).unwrap();
        remove(&sp, &s, block("1")).unwrap();
        assert_eq!(titles(&sp), ["Old 2", "Old 3", "Old 4"]);
    }

    #[test]
    fn a_speaker_that_says_no_for_another_reason_is_not_blamed_on_the_queue_changing() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(5);
        let s = read(&sp).unwrap();
        sp.refuse_edits(true);
        let e = remove(&sp, &s, block("2")).unwrap_err().to_string();
        assert!(e.contains("said no") && !e.contains("changed in the Sonos app"), "{e}");
        assert_eq!(sp.queue().len(), 5);
    }

    #[test]
    fn two_edits_in_a_row_each_from_a_fresh_read_both_go_through() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(5);
        let s = read(&sp).unwrap();
        move_track(&sp, &s, 2, 1).unwrap();
        // the first snapshot is out of date now: the window reads again after its own edit
        assert_eq!(move_track(&sp, &s, 3, 2).unwrap_err().to_string(), CHANGED);
        let s = read(&sp).unwrap();
        move_track(&sp, &s, 3, 2).unwrap();
    }

    #[test]
    fn playing_a_track_switches_to_the_queue_and_starts_it_there() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(5);
        let s = read(&sp).unwrap();
        assert_eq!(play(&sp, &s, 4).unwrap(), "Playing track 4 (\"Old 3\") from the queue in Fake Room.");
        assert_eq!(sp.queue_log(), ["play track 4"]);
        assert_eq!(sp.media().unwrap().uri, sp.player().queue_uri());
        assert_eq!(sp.transport().unwrap(), "PLAYING");
        assert_eq!(read(&sp).unwrap().current, Some(4));
    }

    #[test]
    fn emptying_asks_how_many_first_and_changes_nothing_by_asking() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(12);
        let e = emptying(&sp).unwrap();
        assert_eq!(e.question(), "This empties the queue in Fake Room (12 tracks). It can't be put back. Go on? [y/N]");
        assert_eq!(sp.queue().len(), 12);
        sp.fill_queue(1);
        assert!(emptying(&sp).unwrap().notice().contains("(1 track)"));
        sp.fail_queue_size(true);
        assert!(emptying(&sp).unwrap_err().to_string().contains("Couldn't reach"), "an unreadable queue is never taken for an empty one");
    }

    #[test]
    fn clearing_empties_the_queue() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(3);
        assert_eq!(clear(&sp).unwrap(), "Emptied the queue in Fake Room.");
        assert!(sp.queue().is_empty());
        assert_eq!(sp.queue_log(), ["clear"]);
    }

    #[test]
    fn saving_keeps_the_queue_under_the_name_given() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(3);
        let said = save(&sp, "  Friday night  ").unwrap();
        assert!(said.contains("(3 tracks)") && said.contains("\"Friday night\"") && said.contains("Sonos app"), "{said}");
        assert_eq!(sp.queue_log(), ["save Friday night"]);
    }

    #[test]
    fn saving_needs_a_name_and_something_to_save() {
        let sp = FakeSpeaker::new();
        assert!(save(&sp, "Mix").unwrap_err().to_string().contains("nothing to save"));
        sp.fill_queue(2);
        for name in ["", "   ", "\u{200b}\n"] {
            assert!(save(&sp, name).unwrap_err().to_string().contains("Give the playlist a name"), "{name:?}");
        }
        assert!(sp.queue_log().is_empty());
    }

    #[test]
    fn a_room_in_a_group_works_on_the_queue_of_the_room_that_leads_it() {
        let sp = FakeSpeaker::new();
        let den = Player { address: "192.0.2.60".into(), uuid: "RINCON_DEN".into(), room: "Den".into() };
        let rooms = { let d = den.clone(); move || vec![d.clone()] };
        assert_eq!(leader(&sp, &rooms).unwrap(), None, "alone: its own queue");
        sp.set_coordinator("RINCON_FAKE01400", "RINCON_DEN");
        let lead = leader(&sp, &rooms).unwrap().unwrap();
        assert_eq!(lead, den);
        assert_eq!(lead_note(sp.player(), &lead), "Fake Room plays together with Den, so this is the queue of Den, which leads the group.");
        // a leader that isn't in the list is an error with a next step, not a guess
        let e = leader(&sp, &Vec::new).unwrap_err().to_string();
        assert!(e.contains("wasn't found") && e.contains("try again"), "{e}");
        sp.fail_group_check(true);
        assert!(leader(&sp, &rooms).unwrap_err().to_string().contains("Couldn't check whether Fake Room plays together"));
    }
}
