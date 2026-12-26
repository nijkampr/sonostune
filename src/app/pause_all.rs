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
use crate::domain::{NowPlaying, Play, Player, Source};
use crate::i18n::msg;
use std::collections::HashSet;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

/// How many rooms are worked on at the same time.
const AT_ONCE: usize = 8;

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

/// What one room's work came to, made on a thread of its own. It holds no text: the texts are made on the calling
/// thread, from this, because the language is chosen per thread in the tests.
enum Pausing {
    /// Not playing, or a member that follows its leader: nothing to do and nothing to say.
    Quiet,
    Unreached,
    Left(Why),
    Paused(Paused),
    /// The room refused the button, or could not be reached for it.
    Refused(Box<dyn std::error::Error + Send + Sync>),
}

enum Resuming {
    Unreached,
    /// Someone started, changed or grouped it since.
    Touched,
    Started,
    /// What plays has no pause, so there is no button to press.
    NoButton(Box<NowPlaying>),
    Refused(Box<dyn std::error::Error + Send + Sync>),
}

/// A kept room, the speaker of it among the rooms when there is one, and how `ours` says its address starts.
type Job<'a> = (Paused, Option<(&'a dyn Speaker, Option<String>)>);

/// Call `work` for each position in `0..count`, on at most `AT_ONCE` threads at the same time, and hand back what each
/// came to, by position. A room that is slow holds up its own thread only. None: the work of that position panicked
/// (or no thread could be started for it). Every thread has ended when this returns.
fn side_by_side<T: Send>(count: usize, work: impl Fn(usize) -> T + Sync) -> Vec<Option<T>> {
    let next = AtomicUsize::new(0);
    let done: Mutex<Vec<(usize, T)>> = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..AT_ONCE.min(count) {
            let worker = || loop {
                let i = next.fetch_add(1, Ordering::SeqCst);
                if i >= count {
                    break;
                }
                // a bug in one room's work is that room's failure: the thread goes on with the next room
                if let Ok(out) = catch_unwind(AssertUnwindSafe(|| work(i))) {
                    done.lock().unwrap_or_else(PoisonError::into_inner).push((i, out));
                }
            };
            // a thread that can't be started leaves its rooms to the others, and to the report if there are none
            let _ = std::thread::Builder::new().spawn_scoped(s, worker);
        }
    });
    let mut out: Vec<Option<T>> = (0..count).map(|_| None).collect();
    for (i, o) in done.into_inner().unwrap_or_else(PoisonError::into_inner) {
        out[i] = Some(o);
    }
    out
}

fn pause_one(sp: &dyn Speaker, ours: Option<&str>, at: u64) -> Pausing {
    let Ok(n) = playback::read(sp, ours) else { return Pausing::Unreached };
    // a member plays what its leader plays: pausing the leader pauses it
    if matches!(n.source, Source::Following(_)) || !matches!(n.state, Play::Playing | Play::Busy) {
        return Pausing::Quiet;
    }
    // nothing to press: not an error, the room just stays as it is
    if !n.controls.pause {
        return Pausing::Left(if n.source == Source::Tv { Why::Tv } else { Why::NoPause });
    }
    match sp.pause() {
        Ok(()) => Pausing::Paused(Paused { uuid: sp.player().uuid.clone(), room: room_of(sp), at, seen: paused::fingerprint(&n) }),
        Err(e) => Pausing::Refused(e),
    }
}

/// Pause every room that plays. The rooms are asked and pressed side by side, so a room that is off or slow does not
/// keep the others playing. The report lists them in the order of `rooms`, whichever answered first.
pub fn pause_all(store: &dyn Store, rooms: &[&dyn Speaker], ours: Ours, at: u64) -> Report {
    let mut report = Report::default();
    let mut fresh: Vec<Paused> = Vec::new();
    // the same unit twice is one room: the first one is asked and pressed, so it is never pressed twice at once
    let mut seen = HashSet::new();
    let rooms: Vec<&dyn Speaker> = rooms.iter().copied().filter(|sp| seen.insert(sp.player().uuid.clone())).collect();
    // `ours` is not safe to share between threads: asked here, once for each room
    let prefixes: Vec<Option<String>> = rooms.iter().map(|&sp| ours(sp)).collect();
    let outcomes = side_by_side(rooms.len(), |i| pause_one(rooms[i], prefixes[i].as_deref(), at));
    for (&sp, outcome) in rooms.iter().zip(outcomes) {
        let room = room_of(sp);
        match outcome {
            None => report.failed.push(msg!("everywhere-internal", room = room)),
            Some(Pausing::Quiet) => {}
            Some(Pausing::Unreached) => report.failed.push(msg!("everywhere-cant-reach", room = room)),
            Some(Pausing::Left(why)) => report.left.push((room, why)),
            Some(Pausing::Paused(p)) => {
                fresh.push(p);
                report.done.push(room);
            }
            Some(Pausing::Refused(e)) => report.failed.push(msg!("everywhere-room-failed", room = room, why = playback::next_step(e).to_string())),
        }
    }
    // written once, here, when every room is done: a program that is killed before this has paused rooms it can't resume,
    // which is how it was when each room was kept after its own press, because the list was only ever written at the end
    if !fresh.is_empty() {
        // a list that can't be read is still replaced by what was just paused: the old entries only helped a resume
        let kept = store.load_paused().unwrap_or_default();
        if let Err(e) = store.save_paused(&paused::merged(&kept, fresh, at)) {
            report.warning = Some(msg!("everywhere-cant-remember", why = e.to_string()));
        }
    }
    report
}

/// Is there a room that a resume could start again? An entry that is too old does not count, as a resume leaves it out.
/// A list that can't be read says no.
pub fn waiting(store: &dyn Store, at: u64) -> bool {
    store.load_paused().is_ok_and(|l| l.iter().any(|p| !paused::expired(p, at)))
}

fn resume_one(sp: &dyn Speaker, ours: Option<&str>, p: &Paused) -> Resuming {
    let Ok(n) = playback::read(sp, ours) else { return Resuming::Unreached };
    if n.state != Play::Paused || matches!(n.source, Source::Following(_)) || paused::fingerprint(&n) != p.seen {
        return Resuming::Touched;
    }
    if !n.controls.pause {
        return Resuming::NoButton(Box::new(n));
    }
    match sp.resume() {
        Ok(()) => Resuming::Started,
        Err(e) => Resuming::Refused(e),
    }
}

/// Start again the rooms that were paused, and only those nobody touched since. `at` is the time now. The rooms are
/// asked and pressed side by side; the report keeps the order of the list that was kept.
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
    let mut seen = HashSet::new();
    // each kept room, the speaker of it among `rooms` when there is one, and how `ours` says its address starts
    let jobs: Vec<Job> = kept
        .into_iter()
        .filter(|p| !paused::expired(p, at))
        // the same unit kept twice is one room, the first entry wins
        .filter(|p| seen.insert(p.uuid.clone()))
        .map(|p| {
            let found = rooms.iter().find(|sp| sp.player().uuid == p.uuid).map(|&sp| (sp, ours(sp)));
            (p, found)
        })
        .collect();
    let outcomes = side_by_side(jobs.len(), |i| match &jobs[i] {
        (p, Some((sp, prefix))) => resume_one(*sp, prefix.as_deref(), p),
        (_, None) => Resuming::Unreached,
    });
    for ((p, _), outcome) in jobs.into_iter().zip(outcomes) {
        let room = clean_text(&p.room);
        match outcome {
            None => {
                report.failed.push(msg!("everywhere-internal", room = room));
                remaining.push(p);
            }
            Some(Resuming::Unreached) => {
                report.failed.push(msg!("everywhere-cant-reach-resume", room = room));
                remaining.push(p);
            }
            Some(Resuming::Touched) => report.forgotten.push(room),
            Some(Resuming::Started) => report.done.push(room),
            Some(Resuming::NoButton(n)) => {
                let why = playback::refusal(&n, Action::Resume, &Vec::<Player>::new).unwrap_or_default();
                report.failed.push(msg!("everywhere-room-failed", room = room, why = why));
                remaining.push(p);
            }
            Some(Resuming::Refused(e)) => {
                report.failed.push(msg!("everywhere-room-failed", room = room, why = playback::next_step(e).to_string()));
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
    use std::sync::atomic::AtomicBool;
    use std::sync::{Arc, Condvar};
    use std::time::Duration;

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

    /// Rooms count in at one end and wait for each other at the other, so a test proves "at the same time" without a clock:
    /// the wait only runs out when the code under test would never let the rooms meet.
    #[derive(Default)]
    struct Gate {
        arrived: Mutex<usize>,
        changed: Condvar,
    }

    impl Gate {
        fn arrive(&self) -> usize {
            let mut n = self.arrived.lock().unwrap();
            *n += 1;
            self.changed.notify_all();
            *n
        }

        /// Wait until `n` have arrived. False when that did not happen in half a minute (the test is about to fail).
        fn wait_for(&self, n: usize) -> bool {
            let (_guard, timeout) = self.changed.wait_timeout_while(self.arrived.lock().unwrap(), Duration::from_secs(30), |a| *a < n).unwrap();
            !timeout.timed_out()
        }
    }

    fn songs(rooms: &[&str]) -> Vec<FakeSpeaker> {
        rooms.iter().map(|r| speaker(r, &r.to_uppercase(), playing("Song", Source::Queue))).collect()
    }

    fn kept(store: &MemStore) -> Vec<String> {
        store.load_paused().unwrap().into_iter().map(|p| p.uuid).collect()
    }

    #[test]
    fn a_slow_room_does_not_hold_up_the_others_and_the_report_keeps_the_order() {
        let list = songs(&["Slow", "A", "B", "C"]);
        let gate = Arc::new(Gate::default());
        let released_by_the_others = Arc::new(AtomicBool::new(false));
        // the first room answers only after the other three have been paused
        let (g, flag) = (gate.clone(), released_by_the_others.clone());
        list[0].on_call(move |what| {
            if what == "now" {
                flag.store(g.wait_for(3), Ordering::SeqCst);
            }
        });
        for sp in &list[1..] {
            let g = gate.clone();
            sp.on_call(move |what| {
                if what == "pause" {
                    g.arrive();
                }
            });
        }
        let store = MemStore::default();
        let all: Vec<&FakeSpeaker> = list.iter().collect();
        let report = pause_all(&store, &refs(&all), &none, AT);
        assert!(released_by_the_others.load(Ordering::SeqCst), "the rooms after the slow one were not paused while it was still answering");
        assert_eq!(report.done, ["Slow", "A", "B", "C"], "the order of the rooms, not of who finished first");
        assert_eq!(kept(&store), ["SLOW", "A", "B", "C"]);
    }

    #[test]
    fn resume_does_not_wait_for_a_slow_room_either() {
        let list = songs(&["Slow", "A", "B"]);
        let store = MemStore::default();
        let all: Vec<&FakeSpeaker> = list.iter().collect();
        pause_all(&store, &refs(&all), &none, AT);
        let gate = Arc::new(Gate::default());
        let released = Arc::new(AtomicBool::new(false));
        let (g, flag) = (gate.clone(), released.clone());
        list[0].on_call(move |what| {
            if what == "now" {
                flag.store(g.wait_for(2), Ordering::SeqCst);
            }
        });
        for sp in &list[1..] {
            let g = gate.clone();
            sp.on_call(move |what| {
                if what == "play" {
                    g.arrive();
                }
            });
        }
        let report = resume_all(&store, &refs(&all), &none, AT + 1);
        assert!(released.load(Ordering::SeqCst), "the rooms after the slow one were not started while it was still answering");
        assert_eq!(report.done, ["Slow", "A", "B"]);
        assert!(kept(&store).is_empty());
    }

    #[test]
    fn no_more_rooms_than_the_cap_are_worked_on_at_the_same_time_and_the_cap_is_reached() {
        assert!((4..=16).contains(&AT_ONCE), "a cap that is sensible for a house, and enough rooms at once for the slow-room tests: no flood of connections");
        let names: Vec<String> = (0..AT_ONCE * 2).map(|i| format!("Room {i}")).collect();
        let list = songs(&names.iter().map(String::as_str).collect::<Vec<_>>());
        let (now, most) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let gate = Arc::new(Gate::default());
        for sp in &list {
            let (now, most, gate) = (now.clone(), most.clone(), gate.clone());
            sp.on_call(move |what| {
                if what == "now" {
                    let here = now.fetch_add(1, Ordering::SeqCst) + 1;
                    most.fetch_max(here, Ordering::SeqCst);
                    // the first AT_ONCE rooms wait for each other: all of them in at once is what lets them go
                    gate.arrive();
                    assert!(gate.wait_for(AT_ONCE), "the rooms never met");
                    now.fetch_sub(1, Ordering::SeqCst);
                }
            });
        }
        let all: Vec<&FakeSpeaker> = list.iter().collect();
        let report = pause_all(&MemStore::default(), &refs(&all), &none, AT);
        assert_eq!(report.done.len(), AT_ONCE * 2, "{:?}", report.failed);
        assert_eq!(most.load(Ordering::SeqCst), AT_ONCE);
    }

    #[test]
    fn the_list_is_written_once_after_every_room_is_done_and_holds_exactly_the_paused_rooms() {
        let list = songs(&["A", "B", "C", "D"]);
        list[1].fail_buttons(true);
        let store = Arc::new(MemStore::default());
        let written_early = Arc::new(AtomicBool::new(false));
        for sp in &list {
            let (store, early) = (store.clone(), written_early.clone());
            sp.on_call(move |_| {
                if !store.load_paused().unwrap().is_empty() {
                    early.store(true, Ordering::SeqCst);
                }
            });
        }
        let all: Vec<&FakeSpeaker> = list.iter().collect();
        let report = pause_all(&*store, &refs(&all), &none, AT);
        assert!(!written_early.load(Ordering::SeqCst), "a room was kept before the others were done");
        assert_eq!(report.done, ["A", "C", "D"]);
        assert_eq!(kept(&store), ["A", "C", "D"], "B was not paused, so it is not kept");
    }

    #[test]
    fn a_room_that_panics_is_said_and_the_others_are_still_paused_and_kept() {
        let list = songs(&["A", "Bad", "C", "D"]);
        list[1].on_call(|what| {
            if what == "now" {
                panic!("a bug in one room");
            }
        });
        let store = MemStore::default();
        let all: Vec<&FakeSpeaker> = list.iter().collect();
        let report = pause_all(&store, &refs(&all), &none, AT);
        assert_eq!(report.done, ["A", "C", "D"]);
        assert_eq!(report.failed.len(), 1);
        assert!(report.failed[0].contains("Bad") && report.failed[0].contains("inside sonostune"), "{:?}", report.failed);
        assert!(report.any_failed());
        assert_eq!(kept(&store), ["A", "C", "D"]);
    }

    #[test]
    fn a_room_that_panics_in_the_press_is_not_kept_and_the_rest_is() {
        let list = songs(&["A", "Bad", "C"]);
        list[1].on_call(|what| {
            if what == "pause" {
                panic!("a bug in one room");
            }
        });
        let store = MemStore::default();
        let all: Vec<&FakeSpeaker> = list.iter().collect();
        let report = pause_all(&store, &refs(&all), &none, AT);
        assert_eq!(report.done, ["A", "C"]);
        assert!(report.failed[0].contains("Bad"));
        assert_eq!(kept(&store), ["A", "C"]);
    }

    #[test]
    fn resume_keeps_a_room_that_panicked_for_the_next_try_and_starts_the_others() {
        let list = songs(&["A", "Bad", "C"]);
        let store = MemStore::default();
        let all: Vec<&FakeSpeaker> = list.iter().collect();
        pause_all(&store, &refs(&all), &none, AT);
        list[1].on_call(|what| {
            if what == "play" {
                panic!("a bug in one room");
            }
        });
        let report = resume_all(&store, &refs(&all), &none, AT + 1);
        assert_eq!(report.done, ["A", "C"]);
        assert!(report.failed[0].contains("Bad") && report.any_failed());
        assert_eq!(kept(&store), ["BAD"], "the room that blew up can be tried again");
    }

    #[test]
    fn a_failed_read_and_a_failed_press_leave_the_other_rooms_alone_and_in_order() {
        let list = songs(&["A", "B", "C", "D", "E"]);
        list[1].fail_reads(true);
        list[3].fail_buttons(true);
        let store = MemStore::default();
        let all: Vec<&FakeSpeaker> = list.iter().collect();
        let report = pause_all(&store, &refs(&all), &none, AT);
        assert_eq!(report.done, ["A", "C", "E"]);
        assert_eq!(report.failed.len(), 2);
        assert!(report.failed[0].starts_with("Couldn't reach B"), "{:?}", report.failed);
        assert!(report.failed[1].starts_with("D: "), "{:?}", report.failed);
        assert_eq!(kept(&store), ["A", "C", "E"]);
    }

    #[test]
    fn a_room_waits_for_a_resume_until_its_pause_is_a_day_old() {
        let store = MemStore::default();
        assert!(!waiting(&store, AT), "nothing was paused");
        let den = speaker("Den", "D", playing("Tune", Source::Queue));
        pause_all(&store, &refs(&[&den]), &none, AT);
        let day = 24 * 60 * 60;
        assert!(waiting(&store, AT) && waiting(&store, AT + day));
        assert!(!waiting(&store, AT + day + 1), "a resume would leave it out too");
        assert!(resume_all(&store, &refs(&[&den]), &none, AT + day + 1).done.is_empty());
    }

    #[test]
    fn a_member_is_still_skipped_when_rooms_are_worked_on_together() {
        let leader = speaker("Living Room", "L", playing("Song", Source::Queue));
        // a pause button of its own, so only the check for a member keeps it from being pressed
        let mut follows = NowPlaying { state: Play::Playing, ..Default::default() }.with_source(Source::Following("L".into()));
        follows.controls.pause = true;
        let member = speaker("Bath", "B", follows);
        let other = speaker("Den", "D", playing("Tune", Source::Queue));
        let store = MemStore::default();
        let report = pause_all(&store, &refs(&[&member, &leader, &other]), &none, AT);
        assert_eq!(report.done, ["Living Room", "Den"]);
        assert!(member.actions().is_empty());
        assert!(report.left.is_empty() && report.failed.is_empty(), "{report:?}");
        assert_eq!(kept(&store), ["L", "D"]);
    }

    #[test]
    fn a_failed_write_after_pausing_in_parallel_still_names_every_paused_room() {
        let list = songs(&["A", "B", "C"]);
        let store = MemStore::default();
        store.fail_paused_saves.store(true, Ordering::SeqCst);
        let all: Vec<&FakeSpeaker> = list.iter().collect();
        let report = pause_all(&store, &refs(&all), &none, AT);
        assert_eq!(report.done, ["A", "B", "C"]);
        assert!(report.warning.is_some());
        assert!(list.iter().all(|s| s.actions() == ["pause"]));
    }

    #[test]
    fn the_texts_are_made_on_the_calling_thread_so_they_follow_its_language() {
        let list = songs(&["A", "B"]);
        list[0].cut_buttons(true);
        list[1].fail_reads(true);
        let all: Vec<&FakeSpeaker> = list.iter().collect();
        let (dutch, cant_reach, press_failed) = crate::i18n::tests::in_language("nl", || {
            (pause_all(&MemStore::default(), &refs(&all), &none, AT), msg!("everywhere-cant-reach", room = "B"), msg!("playback-cant-reach"))
        });
        assert_eq!(dutch.failed[0], format!("A: {press_failed}"));
        assert_eq!(dutch.failed[1], cant_reach);
        assert!(!cant_reach.starts_with("Couldn't"), "{cant_reach}");
    }

    #[test]
    fn the_same_unit_twice_in_the_rooms_is_paused_and_kept_once_and_the_first_one_wins() {
        let first = speaker("Kitchen", "K", playing("Song", Source::Queue));
        let again = speaker("Kitchen again", "K", playing("Song", Source::Queue));
        let other = speaker("Den", "D", playing("Tune", Source::Queue));
        let store = MemStore::default();
        let report = pause_all(&store, &refs(&[&first, &again, &other]), &none, AT);
        assert_eq!(report.done, ["Kitchen", "Den"]);
        assert_eq!((first.actions(), again.actions()), (vec!["pause".to_string()], Vec::<String>::new()));
        assert_eq!(kept(&store), ["K", "D"]);
    }

    #[test]
    fn the_same_unit_twice_in_the_kept_list_is_started_once_and_the_first_entry_wins() {
        let k = speaker("Kitchen", "K", playing("Song", Source::Queue));
        let store = MemStore::default();
        pause_all(&store, &refs(&[&k]), &none, AT);
        let one = store.load_paused().unwrap();
        let mut twice = one.clone();
        twice.push(Paused { room: "Kitchen again".into(), ..one[0].clone() });
        store.save_paused(&twice).unwrap();
        let report = resume_all(&store, &refs(&[&k]), &none, AT + 1);
        assert_eq!(report.done, ["Kitchen"]);
        assert!(report.forgotten.is_empty() && report.failed.is_empty(), "the second entry is not looked at: {report:?}");
        assert_eq!(k.actions(), ["pause", "play"], "one play");
        assert!(kept(&store).is_empty());
    }

    #[test]
    fn a_kept_room_whose_music_has_no_pause_button_is_said_and_stays_kept() {
        let k = speaker("Kitchen", "K", playing("Song", Source::Queue));
        let o = speaker("Office", "O", playing("Tune", Source::Queue));
        let store = MemStore::default();
        let all = refs(&[&k, &o]);
        pause_all(&store, &all, &none, AT);
        // the same song, still paused, but the speaker now offers no pause button for it
        let now = k.now_playing().unwrap();
        k.set_now(NowPlaying { controls: crate::domain::now::Controls { pause: false, ..now.controls }, ..now });
        let report = resume_all(&store, &all, &none, AT + 1);
        assert_eq!(report.done, ["Office"]);
        assert_eq!(report.failed.len(), 1);
        assert!(report.failed[0].starts_with("Kitchen: ") && report.any_failed(), "{:?}", report.failed);
        assert_eq!(k.actions(), ["pause"], "no button was pressed");
        assert_eq!(kept(&store), ["K"], "it can be tried again");
    }
}
