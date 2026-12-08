//! Pause everywhere, and start again only what that paused. Leaving the house, and coming back.
//!
//! Pausing: every room that plays is paused, a group once through its leader (a member follows its
//! leader, so it is skipped). A room whose source can't be paused (the TV, a line-in) is left alone and
//! said. The rooms paused are kept, each with a fingerprint of what it played. Resuming: a kept room that
//! still holds the same music, paused, is started again; one that someone started, changed or grouped
//! since is left alone and forgotten.

use super::grouping::names;
use super::playback::{self, Action, Ours};
use super::ports::{Speaker, Store};
use crate::domain::now::clean_text;
use crate::domain::paused::{self, Paused};
use crate::domain::{Play, Player, Source};
use crate::i18n::msg;

/// Which of the two to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Pause,
    Resume,
}

/// Why a room was left alone while pausing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// It plays the TV, and a TV can't be paused.
    Tv,
    /// It plays something else with no pause (a line-in).
    NoPause,
}

impl Why {
    /// The word `--json` uses.
    pub fn word(self) -> &'static str {
        match self {
            Why::Tv => "tv",
            Why::NoPause => "no_pause",
        }
    }
}

/// What happened, room by room.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Rooms paused, or started again.
    pub done: Vec<String>,
    /// Rooms left alone while pausing, and why.
    pub left: Vec<(String, Why)>,
    /// Rooms someone started, changed or grouped since they were paused: left alone and forgotten (resuming).
    pub forgotten: Vec<String>,
    /// A sentence for each room that could not be reached or refused.
    pub failed: Vec<String>,
    /// Said when the rooms could not be remembered, or the list could not be read.
    pub warning: Option<String>,
    pub resuming: bool,
}

impl Report {
    /// Did a room fail, or could the list not be kept or read? A script wants to know. Rooms left alone are not failures.
    pub fn any_failed(&self) -> bool {
        !self.failed.is_empty() || self.warning.is_some()
    }

    /// The whole story in short sentences, one per line.
    pub fn text(&self) -> String {
        let mut lines = Vec::new();
        if !self.done.is_empty() {
            let rooms = names(&self.done);
            lines.push(if self.resuming { msg!("everywhere-resumed", rooms = rooms) } else { msg!("everywhere-paused", rooms = rooms) });
        }
        let left = |why: Why| names(&self.left.iter().filter(|(_, w)| *w == why).map(|(r, _)| r.clone()).collect::<Vec<_>>());
        if self.left.iter().any(|(_, w)| *w == Why::Tv) {
            lines.push(msg!("everywhere-tv-left", rooms = left(Why::Tv)));
        }
        if self.left.iter().any(|(_, w)| *w == Why::NoPause) {
            lines.push(msg!("everywhere-no-pause-left", rooms = left(Why::NoPause)));
        }
        if !self.forgotten.is_empty() {
            lines.push(msg!("everywhere-changed", rooms = names(&self.forgotten)));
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

/// Do one of the two over `rooms`. `at` is the time now, in seconds since 1970.
pub fn run(store: &dyn Store, rooms: &[&dyn Speaker], ours: Ours, which: Which, at: u64) -> Report {
    match which {
        Which::Pause => pause_all(store, rooms, ours, at),
        Which::Resume => resume_all(store, rooms, ours, at),
    }
}

/// Pause every room that plays.
pub fn pause_all(store: &dyn Store, rooms: &[&dyn Speaker], ours: Ours, at: u64) -> Report {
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
        // nothing to press: not an error, the room just stays as it is
        if !n.controls.pause {
            report.left.push((room, if n.source == Source::Tv { Why::Tv } else { Why::NoPause }));
            continue;
        }
        match playback::press(sp, &n, &Vec::<Player>::new, Action::Pause) {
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
            report.forgotten.push(room);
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
        let report = pause_all(&store, &refs(&[&k, &d, &o]), &none, AT);
        assert_eq!(report.done, ["Kitchen", "Office"]);
        assert_eq!(report.left, [("Den".to_string(), Why::Tv)]);
        assert_eq!(k.actions(), ["pause"]);
        assert_eq!(o.actions(), ["pause"]);
        assert!(d.actions().is_empty(), "the TV room was not touched");
        assert!(!report.any_failed(), "a room left alone is not a failure");
        assert_eq!(report.text(), "Paused Kitchen and Office.\nLeft alone, because a TV can't be paused: Den.");
        let kept: Vec<String> = store.load_paused().unwrap().into_iter().map(|p| p.uuid).collect();
        assert_eq!(kept, ["K", "O"], "only what was paused is remembered");
    }

    #[test]
    fn a_group_is_paused_once_through_its_leader() {
        let leader = speaker("Living Room", "L", playing("Song", Source::Queue));
        let member = speaker("Bath", "B", NowPlaying { state: Play::Playing, ..Default::default() }.with_source(Source::Following("L".into())));
        let report = pause_all(&MemStore::default(), &refs(&[&member, &leader]), &none, AT);
        assert_eq!(report.done, ["Living Room"]);
        assert_eq!(leader.actions(), ["pause"]);
        assert!(member.actions().is_empty(), "a member has no buttons of its own");
    }

    #[test]
    fn a_group_on_the_tv_is_left_alone_as_one_room() {
        let leader = speaker("Living Room", "L", playing("", Source::Tv));
        let member = speaker("Bath", "B", NowPlaying { state: Play::Playing, ..Default::default() }.with_source(Source::Following("L".into())));
        let report = pause_all(&MemStore::default(), &refs(&[&leader, &member]), &none, AT);
        assert_eq!(report.left, [("Living Room".to_string(), Why::Tv)]);
        assert!(report.done.is_empty() && leader.actions().is_empty() && member.actions().is_empty());
    }

    #[test]
    fn rooms_that_are_not_playing_are_skipped_quietly() {
        let idle = speaker("Den", "D", NowPlaying { state: Play::Paused, ..playing("Song", Source::Queue) });
        let off = speaker("Hall", "H", NowPlaying::default());
        let report = pause_all(&MemStore::default(), &refs(&[&idle, &off]), &none, AT);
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
        let report = pause_all(&store, &refs(&[&k, &d, &o, &ok]), &none, AT);
        assert_eq!(report.done, ["Hall"]);
        assert_eq!(report.failed.len(), 2);
        assert!(report.failed[0].contains("Kitchen") && report.failed[1].contains("Office"));
        assert!(report.any_failed());
        assert_eq!(store.load_paused().unwrap().len(), 1, "a room that was not paused is not remembered");
    }

    #[test]
    fn a_line_in_room_is_left_alone_and_said_and_is_not_a_failure() {
        let line_in = speaker("Shed", "S", playing("", Source::LineIn));
        let store = MemStore::default();
        let report = pause_all(&store, &refs(&[&line_in]), &none, AT);
        assert!(report.done.is_empty() && line_in.actions().is_empty());
        assert_eq!(report.left, [("Shed".to_string(), Why::NoPause)]);
        assert!(!report.any_failed() && report.failed.is_empty());
        assert_eq!(report.text(), "Left alone, because what plays there can't be paused: Shed.");
        assert!(store.load_paused().unwrap().is_empty(), "nothing was paused, so nothing is remembered");
    }

    #[test]
    fn not_being_able_to_remember_is_said_and_the_rooms_are_still_paused() {
        let (k, _, _) = house();
        let store = MemStore::default();
        store.fail_paused_saves.store(true, Ordering::SeqCst);
        let report = pause_all(&store, &refs(&[&k]), &none, AT);
        assert_eq!(k.actions(), ["pause"]);
        assert!(report.warning.as_deref().unwrap().contains("resume"), "{:?}", report.warning);
        assert!(report.any_failed());
    }

    #[test]
    fn resume_starts_only_what_was_paused() {
        let (k, d, o) = house();
        let store = MemStore::default();
        let all = refs(&[&k, &d, &o]);
        pause_all(&store, &all, &none, AT);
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
        pause_all(&store, &all, &none, AT);
        // someone started Kitchen again by hand, and chose another song in Office
        k.set_now(playing("Song", Source::Queue));
        o.set_now(NowPlaying { state: Play::Paused, ..playing("Other tune", Source::Spotify) });
        let report = resume_all(&store, &all, &none, AT + 60);
        assert!(report.done.is_empty());
        assert_eq!(report.forgotten, ["Kitchen", "Office"]);
        assert_eq!(k.actions(), ["pause"], "no button was pressed in a room someone touched");
        assert_eq!(o.actions(), ["pause"]);
        assert!(store.load_paused().unwrap().is_empty(), "a room left alone is forgotten, not tried again later");
    }

    #[test]
    fn resume_leaves_a_room_alone_that_joined_a_group_since() {
        let (k, _, _) = house();
        let store = MemStore::default();
        pause_all(&store, &refs(&[&k]), &none, AT);
        k.set_now(NowPlaying { state: Play::Paused, ..Default::default() }.with_source(Source::Following("X".into())));
        let report = resume_all(&store, &refs(&[&k]), &none, AT + 1);
        assert_eq!(report.forgotten, ["Kitchen"]);
        assert_eq!(k.actions(), ["pause"]);
    }

    #[test]
    fn resume_keeps_a_room_it_could_not_reach_for_the_next_try() {
        let (k, _, o) = house();
        let store = MemStore::default();
        let all = refs(&[&k, &o]);
        pause_all(&store, &all, &none, AT);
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
        pause_all(&store, &refs(&[&k, &o]), &none, AT);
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
        pause_all(&store, &refs(&[&k]), &none, AT);
        let report = resume_all(&store, &refs(&[&k]), &none, AT + paused::MAX_AGE_SECS + 1);
        assert!(report.done.is_empty());
        assert_eq!(k.actions(), ["pause"]);
        assert!(store.load_paused().unwrap().is_empty());
    }

    #[test]
    fn pausing_twice_keeps_what_the_first_run_paused() {
        let (k, _, o) = house();
        let store = MemStore::default();
        pause_all(&store, &refs(&[&k]), &none, AT);
        pause_all(&store, &refs(&[&k, &o]), &none, AT + 10);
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
