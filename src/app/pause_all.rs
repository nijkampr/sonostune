//! Pause everywhere, and start again only what that paused. Leaving the house, and coming back.
//!
//! Pausing: every room that plays is paused, a group once through its leader (a member follows its
//! leader, so it is skipped). A room that plays the TV is left alone unless asked. The rooms paused are
//! kept, each with a fingerprint of what it played. Resuming: a kept room that still holds the same
//! music, paused, is started again; one that someone started, changed or grouped since is left alone.

use super::playback::{self, Action, Ours};
use super::ports::{Speaker, Store};
use crate::domain::now::clean_text;
use crate::domain::paused::{self, Paused};
use crate::domain::{Play, Player, Source};
use crate::i18n::msg;

use super::grouping::names;

/// What happened, room by room.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Rooms paused, or started again.
    pub done: Vec<String>,
    /// Rooms on the TV that were left alone (pausing), or rooms someone changed since (resuming).
    pub left: Vec<String>,
    /// A sentence for each room that could not be reached or refused.
    pub failed: Vec<String>,
    /// Said when the rooms could not be remembered, or the list could not be read.
    pub warning: Option<String>,
    resuming: bool,
}

impl Report {
    /// Did any room fail? A script wants to know.
    pub fn any_failed(&self) -> bool {
        !self.failed.is_empty() || self.warning.is_some()
    }

    /// Were rooms on the TV left alone? The command line then says how to include them.
    pub fn left_tv(&self) -> bool {
        !self.resuming && !self.left.is_empty()
    }

    /// The whole story in short sentences, one per line.
    pub fn text(&self) -> String {
        let mut lines = Vec::new();
        if !self.done.is_empty() {
            let rooms = names(&self.done);
            lines.push(if self.resuming { msg!("everywhere-resumed", rooms = rooms) } else { msg!("everywhere-paused", rooms = rooms) });
        }
        if !self.left.is_empty() {
            let rooms = names(&self.left);
            lines.push(if self.resuming { msg!("everywhere-changed", rooms = rooms) } else { msg!("everywhere-tv-left", rooms = rooms) });
        }
        lines.extend(self.failed.iter().cloned());
        lines.extend(self.warning.iter().cloned());
        if lines.is_empty() {
            lines.push(if self.resuming { msg!("everywhere-resume-nothing", command = "sonostune pause --all") } else { msg!("everywhere-nothing") });
        }
        lines.join("\n")
    }
}

fn room_of(sp: &dyn Speaker) -> String {
    clean_text(&sp.player().room)
}

/// Pause every room that plays. `tv`: pause the rooms that play the TV too. `at` is the time now, in seconds since 1970.
pub fn pause_all(store: &dyn Store, rooms: &[&dyn Speaker], ours: Ours, tv: bool, at: u64) -> Report {
    let mut report = Report::default();
    let mut fresh: Vec<Paused> = Vec::new();
    for &sp in rooms {
        let room = room_of(sp);
        let Ok(n) = playback::now(sp, ours(sp).as_deref()) else {
            report.failed.push(msg!("everywhere-cant-reach", room = room));
            continue;
        };
        // a member plays what its leader plays: pausing the leader pauses it
        if matches!(n.source, Source::Following(_)) || !matches!(n.state, Play::Playing | Play::Busy) {
            continue;
        }
        if n.source == Source::Tv && !tv {
            report.left.push(room);
            continue;
        }
        // the TV has no pause button, so with --tv the speaker is asked anyway and says what it can do
        let pressed = if n.source == Source::Tv { playback::pause_anyway(sp, &n) } else { playback::press(sp, &n, &Vec::<Player>::new, Action::Pause) };
        match pressed {
            Ok(_) => {
                fresh.push(Paused { uuid: sp.player().uuid.clone(), room: room.clone(), at, seen: paused::fingerprint(&n) });
                report.done.push(room);
            }
            Err(e) => report.failed.push(msg!("everywhere-room-failed", room = room, why = e.to_string())),
        }
    }
    if !fresh.is_empty() {
        // a list that can't be read is still replaced by what was just paused: the old entries only helped a resume
        let kept = store.load_paused().unwrap_or_default();
        if let Err(e) = store.save_paused(&paused::merged(&kept, fresh, at)) {
            report.warning = Some(msg!("everywhere-cant-remember", why = e.to_string()));
        }
    }
    report
}

/// Start again the rooms that were paused, and only those nobody touched since. `at` is the time now.
pub fn resume_all(store: &dyn Store, rooms: &[&dyn Speaker], ours: Ours, at: u64) -> Report {
    let mut report = Report { resuming: true, ..Report::default() };
    let kept = match store.load_paused() {
        Ok(k) => k,
        Err(e) => {
            report.warning = Some(e.to_string());
            return report;
        }
    };
    let mut remaining: Vec<Paused> = Vec::new();
    for p in kept.into_iter().filter(|p| !paused::expired(p, at)) {
        let room = clean_text(&p.room);
        let reached = rooms.iter().find(|sp| sp.player().uuid == p.uuid).and_then(|&sp| playback::now(sp, ours(sp).as_deref()).ok().map(|n| (sp, n)));
        let Some((sp, n)) = reached else {
            report.failed.push(msg!("everywhere-cant-reach-resume", room = room));
            remaining.push(p);
            continue;
        };
        if n.state != Play::Paused || matches!(n.source, Source::Following(_)) || paused::fingerprint(&n) != p.seen {
            report.left.push(room);
            continue;
        }
        match playback::press(sp, &n, &Vec::<Player>::new, Action::Resume) {
            Ok(_) => report.done.push(room),
            Err(e) => {
                report.failed.push(msg!("everywhere-room-failed", room = room, why = e.to_string()));
                remaining.push(p);
            }
        }
    }
    if let Err(e) = store.save_paused(&remaining) {
        report.warning = Some(msg!("everywhere-cant-forget", why = e.to_string()));
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeSpeaker, MemStore};
    use crate::domain::NowPlaying;
    use std::sync::atomic::Ordering;

    const AT: u64 = 1_000_000;

    fn player(room: &str, uuid: &str) -> Player {
        Player { address: "192.0.2.10".into(), uuid: uuid.into(), room: room.into() }
    }

    fn playing(title: &str, source: Source) -> NowPlaying {
        NowPlaying { title: title.into(), artist: "Band".into(), state: Play::Playing, source: source.clone(), ..Default::default() }.with_source(source)
    }

    fn speaker(room: &str, uuid: &str, now: NowPlaying) -> FakeSpeaker {
        let sp = FakeSpeaker::with_player(player(room, uuid));
        sp.set_now(now);
        sp
    }

    fn none(_: &dyn Speaker) -> Option<String> {
        None
    }

    /// Kitchen plays a song, Den plays a film from the TV, Office plays a song of its own.
    fn house() -> (FakeSpeaker, FakeSpeaker, FakeSpeaker) {
        (speaker("Kitchen", "K", playing("Song", Source::Queue)), speaker("Den", "D", playing("", Source::Tv)), speaker("Office", "O", playing("Tune", Source::Spotify)))
    }

    fn refs<'a>(list: &[&'a FakeSpeaker]) -> Vec<&'a dyn Speaker> {
        list.iter().map(|s| *s as &'a dyn Speaker).collect()
    }

    #[test]
    fn pauses_every_room_that_plays_and_leaves_the_tv_alone() {
        let (k, d, o) = house();
        let store = MemStore::default();
        let report = pause_all(&store, &refs(&[&k, &d, &o]), &none, false, AT);
        assert_eq!(report.done, ["Kitchen", "Office"]);
        assert_eq!(report.left, ["Den"]);
        assert_eq!(k.actions(), ["pause"]);
        assert_eq!(o.actions(), ["pause"]);
        assert!(d.actions().is_empty(), "the TV room was not touched");
        assert!(report.left_tv() && !report.any_failed());
        assert_eq!(report.text(), "Paused Kitchen and Office.\nLeft alone because of the TV: Den.");
        let kept: Vec<String> = store.load_paused().unwrap().into_iter().map(|p| p.uuid).collect();
        assert_eq!(kept, ["K", "O"], "only what was paused is remembered");
    }

    #[test]
    fn the_tv_is_paused_when_asked() {
        let (k, d, o) = house();
        let store = MemStore::default();
        let report = pause_all(&store, &refs(&[&k, &d, &o]), &none, true, AT);
        assert_eq!(report.done, ["Kitchen", "Den", "Office"]);
        assert_eq!(d.actions(), ["pause"]);
        assert!(report.left.is_empty());
    }

    #[test]
    fn a_group_is_paused_once_through_its_leader() {
        let leader = speaker("Living Room", "L", playing("Song", Source::Queue));
        let member = speaker("Bath", "B", NowPlaying { state: Play::Playing, ..Default::default() }.with_source(Source::Following("L".into())));
        let report = pause_all(&MemStore::default(), &refs(&[&member, &leader]), &none, false, AT);
        assert_eq!(report.done, ["Living Room"]);
        assert_eq!(leader.actions(), ["pause"]);
        assert!(member.actions().is_empty(), "a member has no buttons of its own");
    }

    #[test]
    fn a_group_on_the_tv_is_left_alone_as_one_room() {
        let leader = speaker("Living Room", "L", playing("", Source::Tv));
        let member = speaker("Bath", "B", NowPlaying { state: Play::Playing, ..Default::default() }.with_source(Source::Following("L".into())));
        let report = pause_all(&MemStore::default(), &refs(&[&leader, &member]), &none, false, AT);
        assert_eq!(report.left, ["Living Room"]);
        assert!(report.done.is_empty() && leader.actions().is_empty() && member.actions().is_empty());
    }

    #[test]
    fn rooms_that_are_not_playing_are_skipped_quietly() {
        let idle = speaker("Den", "D", NowPlaying { state: Play::Paused, ..playing("Song", Source::Queue) });
        let off = speaker("Hall", "H", NowPlaying::default());
        let report = pause_all(&MemStore::default(), &refs(&[&idle, &off]), &none, false, AT);
        assert_eq!(report.text(), "Nothing is playing, so there is nothing to pause.");
        assert!(idle.actions().is_empty() && off.actions().is_empty());
    }

    #[test]
    fn a_room_that_cannot_be_reached_or_refuses_is_said_and_the_rest_still_pause() {
        let (k, d, o) = house();
        k.fail_reads(true);
        o.fail_buttons(true);
        let ok = speaker("Hall", "H", playing("Song", Source::Queue));
        let store = MemStore::default();
        let report = pause_all(&store, &refs(&[&k, &d, &o, &ok]), &none, false, AT);
        assert_eq!(report.done, ["Hall"]);
        assert_eq!(report.failed.len(), 2);
        assert!(report.failed[0].contains("Kitchen") && report.failed[1].contains("Office"));
        assert!(report.any_failed());
        assert_eq!(store.load_paused().unwrap().len(), 1, "a room that was not paused is not remembered");
    }

    #[test]
    fn a_source_that_cannot_pause_is_said_in_plain_words() {
        let line_in = speaker("Shed", "S", playing("", Source::LineIn));
        let report = pause_all(&MemStore::default(), &refs(&[&line_in]), &none, false, AT);
        assert!(report.done.is_empty() && line_in.actions().is_empty());
        assert!(report.failed[0].starts_with("Shed: ") && report.failed[0].contains("Use the"), "{:?}", report.failed);
    }

    #[test]
    fn not_being_able_to_remember_is_said_and_the_rooms_are_still_paused() {
        let (k, _, _) = house();
        let store = MemStore::default();
        store.fail_paused_saves.store(true, Ordering::SeqCst);
        let report = pause_all(&store, &refs(&[&k]), &none, false, AT);
        assert_eq!(k.actions(), ["pause"]);
        assert!(report.warning.as_deref().unwrap().contains("resume"), "{:?}", report.warning);
        assert!(report.any_failed());
    }

    #[test]
    fn resume_starts_only_what_was_paused() {
        let (k, d, o) = house();
        let store = MemStore::default();
        let all = refs(&[&k, &d, &o]);
        pause_all(&store, &all, &none, false, AT);
        let report = resume_all(&store, &all, &none, AT + 60);
        assert_eq!(report.done, ["Kitchen", "Office"]);
        assert_eq!(k.actions(), ["pause", "play"]);
        assert!(d.actions().is_empty(), "the TV room never got a button pressed");
        assert_eq!(report.text(), "Playing again on Kitchen and Office.");
        assert!(store.load_paused().unwrap().is_empty(), "what was resumed is forgotten");
        assert_eq!(resume_all(&store, &all, &none, AT + 61).text(), "I haven't paused anything, so there is nothing to resume. Run sonostune pause --all first.");
    }

    #[test]
    fn resume_leaves_a_room_alone_when_someone_changed_it_since() {
        let (k, d, o) = house();
        let store = MemStore::default();
        let all = refs(&[&k, &d, &o]);
        pause_all(&store, &all, &none, false, AT);
        // someone started Kitchen again by hand, and chose another song in Office
        k.set_now(playing("Song", Source::Queue));
        o.set_now(NowPlaying { state: Play::Paused, ..playing("Other tune", Source::Spotify) });
        let report = resume_all(&store, &all, &none, AT + 60);
        assert!(report.done.is_empty());
        assert_eq!(report.left, ["Kitchen", "Office"]);
        assert_eq!(k.actions(), ["pause"], "no button was pressed in a room someone touched");
        assert_eq!(o.actions(), ["pause"]);
        assert!(store.load_paused().unwrap().is_empty(), "a room left alone is forgotten, not tried again later");
    }

    #[test]
    fn resume_leaves_a_room_alone_that_joined_a_group_since() {
        let (k, _, _) = house();
        let store = MemStore::default();
        pause_all(&store, &refs(&[&k]), &none, false, AT);
        k.set_now(NowPlaying { state: Play::Paused, ..Default::default() }.with_source(Source::Following("X".into())));
        let report = resume_all(&store, &refs(&[&k]), &none, AT + 1);
        assert_eq!(report.left, ["Kitchen"]);
        assert_eq!(k.actions(), ["pause"]);
    }

    #[test]
    fn resume_keeps_a_room_it_could_not_reach_for_the_next_try() {
        let (k, _, o) = house();
        let store = MemStore::default();
        let all = refs(&[&k, &o]);
        pause_all(&store, &all, &none, false, AT);
        k.fail_reads(true);
        let report = resume_all(&store, &all, &none, AT + 5);
        assert_eq!(report.done, ["Office"]);
        assert!(report.failed[0].contains("Kitchen") && report.any_failed());
        let kept: Vec<String> = store.load_paused().unwrap().into_iter().map(|p| p.uuid).collect();
        assert_eq!(kept, ["K"]);
        k.fail_reads(false);
        assert_eq!(resume_all(&store, &all, &none, AT + 10).done, ["Kitchen"]);
    }

    #[test]
    fn resume_keeps_a_room_whose_button_failed_and_a_room_that_left_the_house() {
        let (k, _, o) = house();
        let store = MemStore::default();
        pause_all(&store, &refs(&[&k, &o]), &none, false, AT);
        k.fail_buttons(true);
        // Office is not in the list of rooms found this time
        let report = resume_all(&store, &refs(&[&k]), &none, AT + 5);
        assert_eq!(report.failed.len(), 2);
        assert_eq!(store.load_paused().unwrap().len(), 2);
    }

    #[test]
    fn a_pause_from_yesterday_is_not_resumed() {
        let (k, _, _) = house();
        let store = MemStore::default();
        pause_all(&store, &refs(&[&k]), &none, false, AT);
        let report = resume_all(&store, &refs(&[&k]), &none, AT + paused::MAX_AGE_SECS + 1);
        assert!(report.done.is_empty());
        assert_eq!(k.actions(), ["pause"]);
        assert!(store.load_paused().unwrap().is_empty());
    }

    #[test]
    fn pausing_twice_keeps_what_the_first_run_paused() {
        let (k, _, o) = house();
        let store = MemStore::default();
        pause_all(&store, &refs(&[&k]), &none, false, AT);
        pause_all(&store, &refs(&[&k, &o]), &none, false, AT + 10);
        let kept: Vec<String> = store.load_paused().unwrap().into_iter().map(|p| p.uuid).collect();
        assert_eq!(kept, ["K", "O"], "Kitchen was already paused the second time, and is still remembered");
    }

    #[test]
    fn an_unreadable_list_says_so_and_presses_nothing() {
        let (k, _, _) = house();
        let store = MemStore::default();
        store.fail_paused_loads.store(true, Ordering::SeqCst);
        let report = resume_all(&store, &refs(&[&k]), &none, AT);
        assert!(report.warning.is_some() && report.any_failed());
        assert!(k.actions().is_empty());
    }
}
