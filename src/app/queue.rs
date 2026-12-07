//! Loading a folder or playlist into the speaker's own queue.
//!
//! The speaker keeps the list, so the Sonos app shows it and its buttons skip
//! through it. We still serve the files: the speaker fetches each track from
//! this computer when its turn comes, so sonostune has to keep running while
//! the queue plays. `QueuePlayer` holds the file server open, watches the
//! speaker about once a second, and lets go when the queue has moved on to
//! something that isn't ours.
//!
//! When it moves on is a judgement call, and wrongly stopping is worse than
//! staying up a little long: a stopped server leaves tracks that can't play.
//! So we only let go when the speaker's source is no longer its own queue (the
//! person picked something else), never because of the track it shows, and
//! the end of the queue is not an ending: it can be started again from the app.

use std::path::PathBuf;

use super::playlist::Ending;
use super::ports::{MediaHost, QueueSpeaker, ServedList, Tags};
use crate::domain::tracklist::QueueEntry;
use crate::R;

/// What the command line says once the queue is on its way.
pub const KEEP_OPEN: &str = "Keep sonostune running while the queue plays. Press q and Enter or Ctrl-C to stop serving.";

/// A speaker showing another source this many polls after we started it may
/// just be slow to update; after that it is a takeover.
const LAG_POLLS: u32 = 3;
/// Once the queue has played, this many polls in a row on another source end it.
const AWAY_POLLS: u32 = 2;
/// This many failed questions in a row and we stop.
const GIVE_UP_AFTER: u32 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Empty the queue, put the list in, play it from the first track.
    Replace,
    /// Put the list at the end of the queue. What plays is not touched.
    Add,
}

/// What replacing the queue would throw away. The old queue can't be put back.
#[derive(Debug, PartialEq, Eq)]
pub struct Replacing {
    pub room: String,
    pub tracks: usize,
}

impl Replacing {
    /// "This replaces the queue in Kitchen (12 tracks)."
    pub fn notice(&self) -> String {
        format!("This replaces the queue in {} ({} {}).", self.room, self.tracks, if self.tracks == 1 { "track" } else { "tracks" })
    }

    /// The notice and the question for the command line.
    pub fn question(&self) -> String {
        format!("{} Go on? [y/N]", self.notice())
    }
}

/// What there is to ask about before the queue is replaced, or None when
/// nothing needs asking: adding, an empty queue, or the person already said go
/// on. A room in a group (or one we can't check) is refused first, so nobody is
/// asked about a queue we then won't touch. Nothing on the speaker or the file
/// server is changed.
pub fn prepare(sp: &dyn QueueSpeaker, mode: Mode, assume_yes: bool) -> R<Option<Replacing>> {
    // a room that can't take a queue is refused before anything is asked
    check_room(sp)?;
    if mode == Mode::Add || assume_yes {
        return Ok(None);
    }
    let room = &sp.player().room;
    let n = sp.queue_size().map_err(|e| format!("Couldn't see what is in the queue in {room}: {e}. Check the speaker is on and on the same network, then try again."))?;
    Ok((n > 0).then(|| Replacing { room: room.clone(), tracks: n }))
}

/// Whether an answer to that question is a yes. Anything else, an empty line included, is a no.
pub fn answered_yes(answer: &str) -> bool {
    matches!(answer.trim().to_lowercase().as_str(), "y" | "yes")
}

/// A room that plays with another room has no queue of its own: its queue is
/// the one of the room that leads the group, and switching it to its own
/// would take it out of the group.
fn check_room(sp: &dyn QueueSpeaker) -> R<()> {
    let p = sp.player();
    let leader = sp.coordinator_of(&p.uuid).map_err(|e| format!("Couldn't check whether {} plays together with another room: {e}. Check the speaker is on and on the same network, then try again.", p.room))?;
    if leader != p.uuid {
        return Err(format!("{} plays together with another room, so its queue belongs to the room that leads the group. Pick that room, or take this one out of the group with: sonostune ungroup", p.room).into());
    }
    Ok(())
}

/// One list in the speaker's queue, and the file server that feeds it.
pub struct QueuePlayer {
    /// Dropping it stops serving.
    served: Option<Box<dyn ServedList>>,
    mode: Mode,
    room: String,
    queue_uri: String,
    tracks: usize,
    /// The speaker has shown its queue as its source at least once.
    seen: bool,
    /// Polls in a row that showed another source.
    away: u32,
    /// Questions to the speaker that failed in a row.
    failures: u32,
}

/// Why serving stopped: a way out of `poll` or `quit`.
#[derive(Debug, PartialEq, Eq)]
pub enum QStep {
    Same,
    Over(Ending),
}

impl QStep {
    pub fn is_over(&self) -> bool {
        matches!(self, QStep::Over(_))
    }
}

/// Put `tracks` in the speaker's queue, and for `Mode::Replace` play them from
/// the first. The caller has asked about replacing (see `prepare`).
pub fn load(sp: &dyn QueueSpeaker, host: &dyn MediaHost, tags: &dyn Tags, tracks: &[PathBuf], mode: Mode) -> R<QueuePlayer> {
    let room = sp.player().room.clone();
    if tracks.is_empty() {
        return Err("There are no songs to put in the queue. Pick a folder or playlist with songs in it.".into());
    }
    check_room(sp)?;
    // nothing on the speaker is touched until the files can be served
    let served = host.serve_list(tracks, &sp.player().address)?;
    if served.urls().len() != tracks.len() {
        return Err("Couldn't share every song with the speaker. Try again.".into());
    }
    let entries: Vec<QueueEntry> = tracks.iter().zip(served.urls()).map(|(file, url)| QueueEntry { uri: url.clone(), info: tags.read(file) }).collect();
    if mode == Mode::Replace {
        sp.clear_queue().map_err(|e| format!("Couldn't empty the queue in {room}: {e}"))?;
    }
    sp.add_to_queue(&entries).map_err(|e| match mode {
        Mode::Replace => format!("The queue in {room} was emptied, but the songs didn't all go in: {e}. Run the command again to fill it."),
        Mode::Add => format!("Not every song went into the queue in {room}: {e}. Some may have been added, so check the queue in the Sonos app."),
    })?;
    if mode == Mode::Replace {
        sp.play_queue().map_err(|e| format!("The songs are in the queue in {room}, but it wouldn't start: {e}. Check the speaker is on, then run the command again."))?;
    }
    Ok(QueuePlayer { served: Some(served), mode, room, queue_uri: sp.player().queue_uri(), tracks: tracks.len(), seen: false, away: 0, failures: 0 })
}

impl QueuePlayer {
    /// What was done, for a person.
    pub fn started(&self) -> String {
        let n = format!("{} {}", self.tracks, if self.tracks == 1 { "track" } else { "tracks" });
        match self.mode {
            Mode::Replace => format!("Put {n} in the queue in {} and started it.", self.room),
            Mode::Add => format!("Added {n} to the end of the queue in {}. What was playing carries on.", self.room),
        }
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// How many tracks went in.
    pub fn tracks(&self) -> usize {
        self.tracks
    }

    fn over(&mut self, ending: Ending) -> QStep {
        self.served = None;
        QStep::Over(ending)
    }

    /// Look at the speaker; let go when its queue has moved on to something that isn't ours.
    pub fn poll(&mut self, sp: &dyn QueueSpeaker) -> R<QStep> {
        let uri = match sp.media() {
            Ok(m) => m.uri,
            Err(e) => {
                self.failures += 1;
                if self.failures >= GIVE_UP_AFTER {
                    return Err(format!("lost touch with the speaker ({e}). Check it's on and on the same network, then run the command again. The songs won't play until you do.").into());
                }
                return Ok(QStep::Same);
            }
        };
        self.failures = 0;
        if uri == self.queue_uri {
            (self.seen, self.away) = (true, 0);
            return Ok(QStep::Same);
        }
        let limit = match (self.seen, self.mode) {
            (true, _) => AWAY_POLLS,
            (false, Mode::Replace) => LAG_POLLS,
            // adding while the TV or Spotify plays: the queue just isn't playing yet
            (false, Mode::Add) => return Ok(QStep::Same),
        };
        self.away += 1;
        Ok(if self.away >= limit { self.over(Ending::TakenOver) } else { QStep::Same })
    }

    /// Stop serving. A replaced queue's music is stopped only while the speaker
    /// is still on that queue; an added list never stops anything.
    pub fn quit(&mut self, sp: &dyn QueueSpeaker) -> R<QStep> {
        let (ending, stopped) = match (self.mode, sp.media()) {
            (Mode::Add, _) => (Ending::Quit, Ok(())),
            (Mode::Replace, Ok(m)) if m.uri == self.queue_uri => (Ending::Quit, sp.stop()),
            (Mode::Replace, Ok(_)) => (Ending::Quit, Ok(())),
            // can't tell whose music it is: leave it, and don't claim it stopped
            (Mode::Replace, Err(_)) => (Ending::QuitUnchecked, Ok(())),
        };
        let step = self.over(ending);
        stopped.map(|_| step)
    }

    /// Stop serving and leave the speaker as it is: the music is not stopped.
    pub fn stop_sharing(&mut self) -> String {
        self.served = None;
        format!("Stopped sharing your songs. What plays in {} was left alone. The songs are still in the queue, but won't play until you run the command again.", self.room)
    }

    /// What to tell a person about a step, if anything.
    pub fn say(&self, step: &QStep) -> Option<String> {
        let QStep::Over(ending) = step else { return None };
        let gone = "They are still in the queue, but won't play until you run the command again.";
        Some(match (ending, self.mode) {
            (Ending::TakenOver, _) => format!("Something else started playing in {}, so we stopped sharing your songs. {gone}", self.room),
            (Ending::QuitUnchecked, _) => "Stopped sharing your songs. Couldn't check the speaker, so it may still be playing. Check the Sonos app.".into(),
            (_, Mode::Replace) => format!("Stopped the music and stopped sharing your songs. {gone}"),
            (_, Mode::Add) => format!("Stopped sharing your songs. {gone} What was playing was left alone."),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeHost, FakeSpeaker, FakeTags};
    use crate::app::ports::Speaker;
    use crate::domain::Media;

    fn files(n: usize) -> Vec<PathBuf> {
        (0..n).map(|i| PathBuf::from(format!("/music/{:02}_Song_{i}.flac", i + 1))).collect()
    }

    fn start(sp: &FakeSpeaker, host: &FakeHost, n: usize, mode: Mode) -> QueuePlayer {
        load(sp, host, &FakeTags, &files(n), mode).unwrap()
    }

    fn elsewhere(sp: &FakeSpeaker) {
        sp.set_media(&Media { uri: "x-sonos-spotify:abc".into(), meta: String::new() }).unwrap();
        sp.edit(|s| s.transport = "PLAYING".into());
    }

    #[test]
    fn replacing_empties_fills_and_starts_the_queue_with_names_from_the_tags() {
        let (sp, host) = (FakeSpeaker::new(), FakeHost::default());
        let p = start(&sp, &host, 3, Mode::Replace);
        assert_eq!(sp.queue_log(), ["clear", "add 3", "play queue"]);
        let q = sp.queue();
        assert_eq!(q.len(), 3);
        assert_eq!(q[0].info.title, "01 Song 0");
        assert_eq!(q[0].info.artist, "Artist of 01 Song 0");
        assert_eq!(q[2].uri, "http://192.0.2.9:5000/secret/2.mp3");
        assert_eq!(sp.media().unwrap().uri, sp.player().queue_uri());
        assert_eq!(sp.transport().unwrap(), "PLAYING");
        assert_eq!(host.lists_live(), 1);
        assert_eq!(host.served.lock().unwrap()[0], files(3));
        assert_eq!(p.started(), "Put 3 tracks in the queue in Fake Room and started it.");
    }

    #[test]
    fn replacing_a_queue_with_something_in_it_asks_first_and_says_how_many() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(12);
        let ask = prepare(&sp, Mode::Replace, false).unwrap().unwrap();
        assert_eq!(ask.question(), "This replaces the queue in Fake Room (12 tracks). Go on? [y/N]");
        assert_eq!(ask.notice(), "This replaces the queue in Fake Room (12 tracks).");
        sp.fill_queue(1);
        assert_eq!(prepare(&sp, Mode::Replace, false).unwrap().unwrap().question(), "This replaces the queue in Fake Room (1 track). Go on? [y/N]");
        // asking touches nothing
        assert!(sp.queue_log().is_empty());
        assert_eq!(sp.queue().len(), 1);
    }

    #[test]
    fn no_question_for_an_empty_queue_for_yes_or_for_adding() {
        let sp = FakeSpeaker::new();
        assert_eq!(prepare(&sp, Mode::Replace, false).unwrap(), None);
        sp.fill_queue(5);
        assert_eq!(prepare(&sp, Mode::Replace, true).unwrap(), None);
        assert_eq!(prepare(&sp, Mode::Add, false).unwrap(), None);
        // neither of those even asks the speaker how big the queue is
        sp.fail_queue_size(true);
        assert_eq!(prepare(&sp, Mode::Replace, true).unwrap(), None);
        assert_eq!(prepare(&sp, Mode::Add, false).unwrap(), None);
    }

    #[test]
    fn a_queue_that_cant_be_read_is_never_taken_for_an_empty_one() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(5);
        sp.fail_queue_size(true);
        let e = prepare(&sp, Mode::Replace, false).unwrap_err().to_string();
        assert!(e.contains("Couldn't see what is in the queue in Fake Room") && e.contains("try again"), "{e}");
    }

    #[test]
    fn the_answer_is_a_yes_only_for_y_or_yes() {
        for yes in ["y", "Y", " yes ", "YES\n"] {
            assert!(answered_yes(yes), "{yes:?}");
        }
        for no in ["", "n", "no", "yep", "ok", "\n", "y y"] {
            assert!(!answered_yes(no), "{no:?}");
        }
    }

    #[test]
    fn adding_goes_to_the_end_and_leaves_what_plays_alone() {
        let (sp, host) = (FakeSpeaker::new(), FakeHost::default());
        sp.fill_queue(2);
        let before = sp.media().unwrap();
        let p = start(&sp, &host, 3, Mode::Add);
        assert_eq!(sp.queue_log(), ["add 3"]);
        let titles: Vec<_> = sp.queue().iter().map(|e| e.info.title.clone()).collect();
        assert_eq!(titles, ["Old 0", "Old 1", "01 Song 0", "02 Song 1", "03 Song 2"]);
        assert_eq!(sp.media().unwrap(), before, "still on the TV");
        assert_eq!(sp.transport().unwrap(), "PLAYING");
        assert_eq!(p.started(), "Added 3 tracks to the end of the queue in Fake Room. What was playing carries on.");
        assert_eq!(host.lists_live(), 1);
    }

    #[test]
    fn nothing_is_touched_when_the_files_cant_be_served_or_there_are_none() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(4);
        let host = FakeHost { fail: true, ..Default::default() };
        let e = load(&sp, &host, &FakeTags, &files(2), Mode::Replace).err().unwrap().to_string();
        assert!(e.contains("no free port"), "{e}");
        assert!(sp.queue_log().is_empty());
        assert_eq!(sp.queue().len(), 4);
        let e = load(&sp, &FakeHost::default(), &FakeTags, &[], Mode::Replace).err().unwrap().to_string();
        assert!(e.contains("no songs") && e.contains("Pick a folder"), "{e}");
        assert!(sp.queue_log().is_empty());
    }

    #[test]
    fn a_room_that_cant_take_a_queue_is_refused_before_anyone_is_asked() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(5);
        sp.set_coordinator("RINCON_FAKE01400", "RINCON_OTHER");
        for (mode, yes) in [(Mode::Replace, false), (Mode::Replace, true), (Mode::Add, false)] {
            let e = prepare(&sp, mode, yes).unwrap_err().to_string();
            assert!(e.contains("plays together") && e.contains("sonostune ungroup"), "{e}");
        }
        sp.set_coordinator("RINCON_FAKE01400", "RINCON_FAKE01400");
        sp.fail_group_check(true);
        let e = prepare(&sp, Mode::Replace, false).unwrap_err().to_string();
        assert!(e.contains("Couldn't check") && e.contains("try again"), "{e}");
        assert!(sp.queue_log().is_empty());
    }

    #[test]
    fn stopping_the_sharing_leaves_the_speaker_alone() {
        let (sp, host) = (FakeSpeaker::new(), FakeHost::default());
        let mut p = start(&sp, &host, 2, Mode::Replace);
        let said = p.stop_sharing();
        assert!(said.contains("left alone") && said.contains("run the command again"), "{said}");
        assert_eq!(host.lists_live(), 0);
        assert_eq!(sp.transport().unwrap(), "PLAYING");
        assert_eq!(sp.media().unwrap().uri, sp.player().queue_uri());
    }

    #[test]
    fn a_room_in_a_group_is_refused_before_anything_changes() {
        let (sp, host) = (FakeSpeaker::new(), FakeHost::default());
        sp.set_coordinator("RINCON_FAKE01400", "RINCON_OTHER");
        let e = load(&sp, &host, &FakeTags, &files(2), Mode::Replace).err().unwrap().to_string();
        assert!(e.contains("plays together") && e.contains("sonostune ungroup"), "{e}");
        assert!(sp.queue_log().is_empty());
        assert_eq!(host.lists_live(), 0);
        assert_eq!(sp.media().unwrap().uri, sp.player().tv_uri());
        // a room that leads its group is fine
        sp.set_coordinator("RINCON_FAKE01400", "RINCON_FAKE01400");
        assert!(load(&sp, &host, &FakeTags, &files(2), Mode::Replace).is_ok());
        // a layout we can't read is not an answer
        sp.fail_group_check(true);
        let e = load(&sp, &host, &FakeTags, &files(2), Mode::Add).err().unwrap().to_string();
        assert!(e.contains("Couldn't check") && e.contains("try again"), "{e}");
    }

    #[test]
    fn a_failure_after_the_queue_was_emptied_says_so_and_stops_serving() {
        let (sp, host) = (FakeSpeaker::new(), FakeHost::default());
        sp.fill_queue(4);
        sp.fail_add(true);
        let e = load(&sp, &host, &FakeTags, &files(2), Mode::Replace).err().unwrap().to_string();
        assert!(e.contains("emptied") && e.contains("Run the command again"), "{e}");
        assert_eq!(host.lists_live(), 0, "nothing keeps serving for a queue that never got its songs");
        let e = load(&sp, &host, &FakeTags, &files(2), Mode::Add).err().unwrap().to_string();
        assert!(e.contains("Some may have been added") && e.contains("Sonos app"), "{e}");
        assert_eq!(host.lists_live(), 0);
    }

    #[test]
    fn a_speaker_that_wont_start_the_queue_stops_the_serving_too() {
        let (sp, host) = (FakeSpeaker::new(), FakeHost::default());
        sp.cut_buttons(true);
        let e = load(&sp, &host, &FakeTags, &files(2), Mode::Replace).err().unwrap().to_string();
        assert!(e.contains("it wouldn't start") && e.contains("run the command again"), "{e}");
        assert_eq!(host.lists_live(), 0);
    }

    #[test]
    fn while_the_speaker_is_on_its_queue_we_keep_serving_whatever_it_is_doing() {
        let (sp, host) = (FakeSpeaker::new(), FakeHost::default());
        let mut p = start(&sp, &host, 2, Mode::Replace);
        for state in ["PLAYING", "PAUSED_PLAYBACK", "STOPPED", "TRANSITIONING"] {
            sp.edit(|s| s.transport = state.into());
            assert_eq!(p.poll(&sp).unwrap(), QStep::Same, "{state}");
        }
        assert_eq!(host.lists_live(), 1, "the end of the queue is not an ending");
    }

    #[test]
    fn something_else_playing_ends_serving_after_a_short_wait_and_says_so() {
        let (sp, host) = (FakeSpeaker::new(), FakeHost::default());
        let mut p = start(&sp, &host, 2, Mode::Replace);
        assert_eq!(p.poll(&sp).unwrap(), QStep::Same);
        elsewhere(&sp);
        assert_eq!(p.poll(&sp).unwrap(), QStep::Same, "one poll may just be lag");
        assert_eq!(p.poll(&sp).unwrap(), QStep::Over(Ending::TakenOver));
        assert_eq!(host.lists_live(), 0);
        let said = p.say(&QStep::Over(Ending::TakenOver)).unwrap();
        assert!(said.contains("Something else started playing in Fake Room") && said.contains("run the command again"), "{said}");
        assert_eq!(sp.media().unwrap().uri, "x-sonos-spotify:abc", "their music is left alone");
        assert_eq!(sp.transport().unwrap(), "PLAYING");
    }

    #[test]
    fn a_blip_back_to_the_queue_is_not_a_takeover() {
        let (sp, host) = (FakeSpeaker::new(), FakeHost::default());
        let mut p = start(&sp, &host, 2, Mode::Replace);
        p.poll(&sp).unwrap();
        let ours = sp.media().unwrap();
        elsewhere(&sp);
        assert_eq!(p.poll(&sp).unwrap(), QStep::Same);
        sp.set_media(&ours).unwrap();
        assert_eq!(p.poll(&sp).unwrap(), QStep::Same);
        elsewhere(&sp);
        assert_eq!(p.poll(&sp).unwrap(), QStep::Same, "the count starts over");
        assert_eq!(host.lists_live(), 1);
    }

    #[test]
    fn a_speaker_slow_to_show_its_queue_gets_a_few_polls_before_it_counts_as_a_takeover() {
        let (sp, host) = (FakeSpeaker::new(), FakeHost::default());
        let mut p = start(&sp, &host, 2, Mode::Replace);
        elsewhere(&sp); // never showed the queue at all
        assert_eq!(p.poll(&sp).unwrap(), QStep::Same);
        assert_eq!(p.poll(&sp).unwrap(), QStep::Same);
        assert_eq!(p.poll(&sp).unwrap(), QStep::Over(Ending::TakenOver));
    }

    #[test]
    fn adding_while_something_else_plays_is_not_a_takeover_until_the_queue_has_played() {
        let (sp, host) = (FakeSpeaker::new(), FakeHost::default());
        let mut p = start(&sp, &host, 2, Mode::Add);
        for _ in 0..20 {
            assert_eq!(p.poll(&sp).unwrap(), QStep::Same, "the TV is still on: the new tracks just aren't playing yet");
        }
        assert_eq!(host.lists_live(), 1);
        // the person starts the queue from the Sonos app, and later moves on
        sp.set_media(&Media { uri: sp.player().queue_uri(), meta: String::new() }).unwrap();
        assert_eq!(p.poll(&sp).unwrap(), QStep::Same);
        elsewhere(&sp);
        assert_eq!(p.poll(&sp).unwrap(), QStep::Same);
        assert_eq!(p.poll(&sp).unwrap(), QStep::Over(Ending::TakenOver));
        assert_eq!(host.lists_live(), 0);
    }

    #[test]
    fn losing_the_speaker_for_good_is_an_error_that_says_what_to_do() {
        let (sp, host) = (FakeSpeaker::new(), FakeHost::default());
        let mut p = start(&sp, &host, 2, Mode::Replace);
        sp.fail_media(true);
        for _ in 1..GIVE_UP_AFTER {
            assert_eq!(p.poll(&sp).unwrap(), QStep::Same);
        }
        let e = p.poll(&sp).unwrap_err().to_string();
        assert!(e.contains("lost touch") && e.contains("same network") && e.contains("timed out"), "{e}");
        // a success in between starts the count over
        let mut p = start(&sp, &host, 2, Mode::Replace);
        sp.fail_media(true);
        for _ in 1..GIVE_UP_AFTER {
            p.poll(&sp).unwrap();
        }
        sp.fail_media(false);
        p.poll(&sp).unwrap();
        sp.fail_media(true);
        assert_eq!(p.poll(&sp).unwrap(), QStep::Same);
    }

    #[test]
    fn quitting_a_replaced_queue_stops_the_music_and_the_serving() {
        let (sp, host) = (FakeSpeaker::new(), FakeHost::default());
        let mut p = start(&sp, &host, 2, Mode::Replace);
        assert_eq!(p.quit(&sp).unwrap(), QStep::Over(Ending::Quit));
        assert_eq!(sp.transport().unwrap(), "STOPPED");
        assert_eq!(host.lists_live(), 0);
        assert!(p.say(&QStep::Over(Ending::Quit)).unwrap().starts_with("Stopped the music and stopped sharing"));
    }

    #[test]
    fn quitting_leaves_someone_elses_music_alone() {
        let (sp, host) = (FakeSpeaker::new(), FakeHost::default());
        let mut p = start(&sp, &host, 2, Mode::Replace);
        elsewhere(&sp);
        p.quit(&sp).unwrap();
        assert_eq!(sp.transport().unwrap(), "PLAYING");
        assert_eq!(host.lists_live(), 0);
    }

    #[test]
    fn quitting_an_added_list_never_stops_the_speaker_even_on_the_queue() {
        let (sp, host) = (FakeSpeaker::new(), FakeHost::default());
        let mut p = start(&sp, &host, 2, Mode::Add);
        sp.set_media(&Media { uri: sp.player().queue_uri(), meta: String::new() }).unwrap();
        sp.edit(|s| s.transport = "PLAYING".into());
        p.poll(&sp).unwrap();
        assert_eq!(p.quit(&sp).unwrap(), QStep::Over(Ending::Quit));
        assert_eq!(sp.transport().unwrap(), "PLAYING");
        assert_eq!(host.lists_live(), 0);
        assert!(p.say(&QStep::Over(Ending::Quit)).unwrap().contains("left alone"));
    }

    #[test]
    fn quitting_when_the_speaker_cant_be_asked_leaves_it_and_does_not_claim_it_stopped() {
        let (sp, host) = (FakeSpeaker::new(), FakeHost::default());
        let mut p = start(&sp, &host, 2, Mode::Replace);
        sp.fail_media(true);
        assert_eq!(p.quit(&sp).unwrap(), QStep::Over(Ending::QuitUnchecked));
        assert_eq!(host.lists_live(), 0);
        assert!(p.say(&QStep::Over(Ending::QuitUnchecked)).unwrap().contains("may still be playing"));
        assert_eq!(p.say(&QStep::Same), None);
    }

    #[test]
    fn dropping_the_player_stops_serving_whatever_way_it_goes_out() {
        let (sp, host) = (FakeSpeaker::new(), FakeHost::default());
        drop(start(&sp, &host, 2, Mode::Replace));
        assert_eq!(host.lists_live(), 0);
        // and a panic while it is held
        let held = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _p = start(&sp, &host, 2, Mode::Add);
            panic!("boom");
        }));
        assert!(held.is_err());
        assert_eq!(host.lists_live(), 0);
    }
}
