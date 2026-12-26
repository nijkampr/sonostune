//! Fading the volume: up to a volume the person wants (waking up) or down to silence (winding down).
//! The speaker has no fade of its own that we can rely on, so sonostune sets the volume in small steps
//! while it runs, and says that it has to stay open.
//!
//! A fade changes the volume of someone's speaker, so every way out leaves it where the person expects:
//! - finished: a fade in stays at the volume asked for; a fade out has paused the music and puts the
//!   volume back, ready for next time (unless the music would not pause: then the volume stays at 0);
//! - stopped, failed or a bug that panics: the volume goes back to what it was, and music that the fade
//!   itself started is paused. A fade in on music that already plays has nothing to go back to: it stays where it got to;
//! - the volume was changed by hand: the fade stops and leaves the volume where the person put it;
//! - killed: the note kept while the fade runs lets the next start put the volume back (see `recover`).
//!
//! The volume never goes above the loudest of the volume at the start and the volume asked for.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::ports::{LockOutcome, Speaker, Store};
use super::recover::{self, Recovery};
use super::retry::retry;
use crate::domain::fade::{steps, Way};
use crate::domain::note::{Fade, Job, Note};
use crate::domain::now::clean_text;
use crate::domain::Play;
use crate::i18n::msg;
use crate::R;

/// Why a fade did not start, for a caller that has its own words for it (the window has no `--to`). Chosen by the
/// variant, never by the text.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// The volume to fade up to is not between 1 and 100.
    BadTarget { room: String },
    /// A fade in on music that already plays at the target volume or louder.
    InPlaying { room: String, was: i64, to: i64 },
    /// A fade in that may only run on music that plays (`Opts::only_if_playing`), and nothing does.
    NotPlaying { room: String },
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&match self {
            Refused::BadTarget { room } => msg!("fade-bad-target", room = room.as_str()),
            Refused::InPlaying { room, was, to } => {
                let (was, to): (i64, i64) = (*was, *to);
                msg!("fade-in-playing", room = room.as_str(), was = was, to = to)
            }
            Refused::NotPlaying { room } => msg!("fade-not-playing", room = room.as_str()),
        })
    }
}

impl std::error::Error for Refused {}

/// What a person asked for.
#[derive(Clone, Copy, Debug)]
pub struct Opts {
    pub way: Way,
    pub length: Duration,
    /// How loud a fade in gets to. None: the volume the room has now. Not used by a fade out.
    pub to: Option<i64>,
    /// A fade in goes ahead only when music plays; with nothing playing it is refused and nothing is changed, instead of
    /// starting the music. For an alarm that was stopped meanwhile: it must stay stopped. Not used by a fade out.
    pub only_if_playing: bool,
}

/// How a fade ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Ended {
    /// It got to the end.
    Finished,
    /// The person stopped it.
    Stopped,
    /// The volume was changed by hand, so the fade left it alone.
    ByHand,
    /// The speaker stopped answering.
    Failed,
    /// A bug inside sonostune.
    Crashed,
}

/// What a fade did, in words for the person.
#[derive(Debug)]
pub struct Done {
    pub ended: Ended,
    pub said: String,
    /// The volume or the music is not as it should be: `said` says what to do.
    pub trouble: bool,
}

/// Waiting between two steps. The real one sleeps; the tests use one that only counts.
pub trait Pace {
    /// Wait this long. False when the person asked to stop, and the fade should end now.
    fn wait(&self, d: Duration) -> bool;
    /// Give the speaker a moment to catch up (it says "paused" a little after it paused). Tests don't wait.
    fn settle(&self) {}
    /// How much time by the wall clock has passed since `since`. A wait that is timed by a clock that stops while the
    /// computer sleeps takes longer than it says, and this is how a caller sees that. Tests say what they like.
    fn wall_since(&self, since: std::time::SystemTime) -> Duration {
        since.elapsed().unwrap_or_default()
    }
}

/// Sleeps, but wakes up early when the person presses stop.
pub struct Waiting<'a>(pub &'a AtomicBool);

impl Pace for Waiting<'_> {
    fn wait(&self, d: Duration) -> bool {
        let end = Instant::now() + d;
        while Instant::now() < end && !self.0.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(50).min(end.saturating_duration_since(Instant::now())));
        }
        !self.0.load(Ordering::SeqCst)
    }

    fn settle(&self) {
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// A speaker that answered no has already said what to do; any other failure means it wasn't reached.
fn wifi() -> Box<dyn std::error::Error + Send + Sync> {
    msg!("speaker-no-wifi").into()
}

fn volume(sp: &dyn Speaker) -> R<i64> {
    sp.room_volume(sp.player())
}

/// Set the volume, never above `high`.
fn put(sp: &dyn Speaker, v: i64, high: i64) -> R<()> {
    sp.write(crate::domain::Setting::Volume, crate::domain::Value::Level(v.clamp(0, high)))
}

/// Might music be playing? Only paused or stopped proves silence: a read that fails, or a speaker that is still busy
/// (starting up or switching track), counts as yes, so the volume is never put back loud under music that may still play.
fn may_play(sp: &dyn Speaker) -> bool {
    sp.now_playing().map_or(true, |n| !matches!(n.state, Play::Paused | Play::Stopped))
}

/// Run a fade on one room until it is done, stopped or fails, and leave the volume right. `log` gets the
/// progress lines; the returned `Done` says how it went. An error means nothing was changed.
pub fn fade(sp: &dyn Speaker, store: &dyn Store, o: &Opts, pace: &dyn Pace, log: &mut dyn FnMut(&str)) -> R<Done> {
    let uuid = sp.player().uuid.clone();
    let room = clean_text(&sp.player().room);
    // a fixed volume ignores every change: said before anything is touched, even the lock
    if sp.has_fixed_volume() == Some(true) {
        return Err(msg!("fade-volume-fixed", room = room.as_str()).into());
    }
    // one run at a time per room: the lock is held until the volume is back. A loop that holds the room (the automatic
    // profiles, the ceilings) lets go of it for us, and takes it back when we are done.
    let (taken, lent) = super::lease::take_room(store, &uuid)?;
    let _lock = match taken {
        LockOutcome::Got(l) => l,
        LockOutcome::HeldHere => return Err(msg!("fade-busy-here", room = room.as_str()).into()),
        LockOutcome::HeldElsewhere => return Err(msg!("fade-busy", room = room.as_str()).into()),
    };
    // a clock rule's profile that is on stays on: this would have to put it back first
    if let Some(said) = recover::held_by_clock(sp, store) {
        return Err(said.into());
    }
    // a note from a run that died comes first: its volume is put back before we look at it again. When a loop lent us
    // the room, its own note is not a dead run's and is left alone; a note of a job that died on this room is ours to put back.
    match recover::recover_for_job(sp, store, lent) {
        Recovery::Nothing | Recovery::Done(None) => {}
        Recovery::Done(Some(said)) => log(&said),
        Recovery::Pending(said) => return Err(said.into()),
    }
    let real = volume(sp).map_err(|_| wifi())?;
    // a room's ceiling is never passed, not by the way up and not by the volume put back (a file that can't be read
    // is an error: nothing is written under a ceiling we can't see)
    let cap = super::ceiling::standing(store, &uuid)?;
    let was = crate::domain::ceiling::capped(real, cap);
    // the music is asked once, before anything changes: when that fails, nothing has been touched
    let music = sp.now_playing().map_err(|_| wifi())?.state == Play::Playing;
    // `restore`: the volume goes back to `was` when the fade does not get to the end. A fade in on music that already
    // plays climbs from where it is, and a stop leaves it where the fade got to.
    let (from, to, restore) = match o.way {
        Way::Out if was == 0 => return Err(msg!("fade-already-quiet", room = room.as_str()).into()),
        // a fade out on music that is not playing has nothing to ramp, pause or put back
        Way::Out if !music => return Err(msg!("fade-nothing-playing", room = room.as_str()).into()),
        Way::Out => (was, 0, true),
        Way::In if o.only_if_playing && !music => return Err(Box::new(Refused::NotPlaying { room: room.clone() })),
        Way::In => {
            let to = crate::domain::ceiling::capped(o.to.unwrap_or(real), cap);
            if !(1..=100).contains(&to) {
                return Err(Box::new(Refused::BadTarget { room: room.clone() }));
            }
            match (music, was < to) {
                (false, _) => (0, to, true),
                (true, true) => (was, to, false),
                (true, false) => return Err(Box::new(Refused::InPlaying { room: room.clone(), was, to })),
            }
        }
    };
    let (low, high) = (from.min(to), from.max(to));
    // the loudest the volume may be while this runs
    let ceiling = high;
    // a fade in starts the music when it is stopped, and pauses it again when it does not get to the end
    let start_music = o.way == Way::In && !music;
    let plan = steps(from, to, o.length);
    log(&match o.way {
        Way::In if restore => msg!("fade-start-in", room = room.as_str(), to = to, length = crate::domain::sleep::left(o.length), was = was),
        Way::In => msg!("fade-start-in-playing", room = room.as_str(), from = from, to = to, length = crate::domain::sleep::left(o.length)),
        Way::Out => msg!("fade-start-out", room = room.as_str(), length = crate::domain::sleep::left(o.length), was = was),
    });

    // Written before the first change, taken away once the volume is back. If this process is killed in
    // between, the next start puts back what it finds still ours.
    let note = Note { room: uuid.clone(), name: room.clone(), since: recover::unix_now(), job: Job::Fade(Fade { before: was, low, high, started: start_music, restore }) };
    // without the note a kill could leave the volume changed, so nothing is changed
    if let Err(e) = store.save_note_for(lent, &note) {
        return Err(recover::refuse_no_note(&e.to_string()).into());
    }

    let mut started = false;
    // what the speaker said the volume was after our last write (it may clamp), and the write that may be in flight
    // (before the first write that is the volume the room had: a first write that fails must not look like a hand on the dial)
    let mut last = real;
    let mut inflight = Some(from);
    // whatever happens inside, including a bug that panics, we get here and put the volume back
    let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> R<Ended> {
        put(sp, from, ceiling)?;
        last = volume(sp)?;
        inflight = None;
        if start_music {
            // a play that was answered with an error may have started anyway: the speaker says whether it did
            let played = sp.play();
            started = played.is_ok() || may_play(sp);
            played?;
        }
        let mut at = Duration::ZERO;
        for (when, v) in plan {
            if !pace.wait(when.saturating_sub(at)) {
                return Ok(Ended::Stopped);
            }
            at = when;
            // the volume somewhere else than where the speaker left it: the person turned it
            if volume(sp)? != last {
                return Ok(Ended::ByHand);
            }
            // a ceiling that was set or lowered since the fade began holds from this step on
            let v = crate::domain::ceiling::capped(v, super::ceiling::standing_or(store, &uuid, cap));
            inflight = Some(v);
            put(sp, v, ceiling)?;
            last = volume(sp)?;
            inflight = None;
        }
        Ok(Ended::Finished)
    }));
    let mut ended = match ran {
        Ok(Ok(e)) => e,
        // what the speaker said is not shown: the person gets plain words, and the end says what to do
        Ok(Err(_)) => Ended::Failed,
        Err(_) => Ended::Crashed,
    };
    if ended == Ended::Failed {
        log(&msg!("fade-log-failed"));
    }
    // A volume that is not the one we left is the person's, whatever ended the fade: it is left alone.
    if matches!(ended, Ended::Stopped | Ended::Failed | Ended::Crashed) {
        if let Ok(now) = volume(sp) {
            if now != last && Some(now) != inflight {
                ended = Ended::ByHand;
            }
        }
    }

    // Music that the fade started is not left playing when the fade did not get to the end. It goes before the
    // volume does, so nobody hears it come back loud.
    let pause_started = started && !matches!(ended, Ended::Finished | Ended::ByHand);
    let mut still_playing = false;
    // the same check after a fade out got to the end and after music that the fade started had to be paused
    if pause_started || (ended == Ended::Finished && o.way == Way::Out) {
        if sp.pause().is_err() {
            let _ = sp.stop();
        }
        // the speaker takes a moment to say it paused: ask a few times before deciding the music is still going
        for _ in 0..5 {
            if !may_play(sp) {
                break;
            }
            pace.settle();
        }
        // read it back rather than trust the answer: a loud volume must not meet music that is still going
        still_playing = may_play(sp);
    }
    // The pause and the wait for it took a while: look once more before anything is put back, and leave a volume
    // that the person turned in the meantime (a fade in that got to the end writes nothing, so it has nothing to check)
    if !(ended == Ended::Finished && o.way == Way::In) && ended != Ended::ByHand {
        if let Ok(now) = volume(sp) {
            if now != last && Some(now) != inflight {
                ended = Ended::ByHand;
            }
        }
    }
    // music that the fade started and that may still play: the volume stays where it is and the note stays, so the next
    // start pauses it and then puts the volume back (the same as `recover`)
    let music_left = pause_started && still_playing;
    // the volume that goes back is held under the ceiling as it stands now: one set or lowered while the fade ran counts
    // (a file that can't be read keeps the ceiling seen at the start, which `was` is already under)
    let was = crate::domain::ceiling::capped(was, super::ceiling::standing_or(store, &uuid, cap));
    // where the volume should be now; None leaves it alone
    let want = match (&ended, o.way) {
        (Ended::ByHand, _) => None,
        // the speaker may hold the volume below the one asked for (a limit): where it is then is where the fade got to
        (Ended::Finished, Way::In) => Some(last),
        // music that would not pause must not meet the volume we had
        (Ended::Finished, Way::Out) if still_playing => Some(0),
        _ if music_left => None,
        _ if restore => Some(was),
        // a fade in on music that plays leaves the volume where it got to, but not above a ceiling that was set or lowered
        // since its last step
        _ if matches!(ended, Ended::Stopped | Ended::Failed | Ended::Crashed) => volume(sp).ok().and_then(|now| {
            let to = crate::domain::ceiling::capped(now, super::ceiling::standing_or(store, &uuid, cap));
            (to < now).then_some(to)
        }),
        _ => None,
    };
    let (mut settled, mut now) = (true, None);
    if let Some(v) = want {
        // a fade in that got to the end has just set it
        if ended == Ended::Finished && o.way == Way::In {
            // nothing is left to put back, so nothing is read again: a read that fails now must not leave a note that
            // makes the next start pause music that played on purpose
            now = Some(last);
        } else {
            // a volume that is already right is not written again (a speaker that did not answer has not changed)
            let set = if volume(sp).ok() == Some(v) { Ok(()) } else { retry(|| put(sp, v, ceiling.max(v))) };
            now = volume(sp).ok();
            settled = set.is_ok() && now == Some(v);
        }
    }
    // the note goes once the volume is where it should be; otherwise it stays, and the next start tries again
    if settled && !music_left {
        if let Err(e) = store.clear_note_for(lent, &uuid) {
            log(&msg!("fade-log-note-stays", why = e.to_string()));
        }
    }
    let room_s = room.as_str();
    // the messages pick their sentence by this key (see the fade-* messages), so a volume that can't be read is never shown as a word
    let shown = |n: Option<i64>| n.map_or_else(|| "unknown".to_string(), |n| n.to_string());
    let mut said = Vec::new();
    if music_left {
        said.push(msg!("fade-music-left", room = room_s, now = shown(volume(sp).ok()), command = format!("sonostune recover {}", super::regroup::option("--room", room_s))));
    } else if !settled {
        match ended {
            Ended::Failed => said.push(msg!("fade-failed", room = room_s)),
            Ended::Crashed => said.push(msg!("fade-internal", room = room_s)),
            _ => {}
        }
        said.push(msg!("fade-not-back", room = room_s, now = shown(now), was = want.unwrap_or(was), command = format!("sonostune recover {}", super::regroup::option("--room", room_s))));
    } else {
        let left = shown(volume(sp).ok());
        // only a volume that goes back to the one the room had is "back": one brought down to a ceiling is "left" there
        let back = want.is_some() && restore;
        // a volume that was brought down to the limit is not "where the fade got to" (unless it could not be read after)
        let at_limit = want.is_some() && !restore && left != "unknown";
        said.push(match (&ended, o.way) {
            (Ended::Finished, Way::In) => msg!("fade-done-in", room = room_s, to = last),
            (Ended::Finished, Way::Out) if still_playing => msg!("fade-done-out-playing", room = room_s),
            (Ended::Finished, Way::Out) => msg!("fade-done-out", room = room_s, was = was),
            (Ended::Stopped, _) if back => msg!("fade-stopped", room = room_s, was = was),
            (Ended::Stopped, _) if at_limit => msg!("fade-stopped-limit", room = room_s, now = left),
            (Ended::Stopped, _) => msg!("fade-stopped-left", room = room_s, now = left),
            (Ended::ByHand, _) => msg!("fade-by-hand", room = room_s, now = left),
            (Ended::Failed, _) if back => msg!("fade-failed-back", room = room_s, was = was),
            (Ended::Failed, _) if at_limit => msg!("fade-failed-limit", room = room_s, now = left),
            (Ended::Failed, _) => msg!("fade-failed-left", room = room_s, now = left),
            (Ended::Crashed, _) if back => msg!("fade-internal-back", room = room_s, was = was),
            (Ended::Crashed, _) if at_limit => msg!("fade-internal-limit", room = room_s, now = left),
            (Ended::Crashed, _) => msg!("fade-internal-left", room = room_s, now = left),
        });
        // the volume is theirs, but a fade out that could not pause the music must still say so
        if still_playing && ended == Ended::ByHand {
            said.push(msg!("fade-pause-music", room = room_s));
        }
    }
    Ok(Done { ended, said: said.join(" "), trouble: still_playing || !settled })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeSpeaker, MemStore};
    use crate::domain::NowPlaying;
    use std::cell::{Cell, RefCell};

    /// A pace that waits for nothing: it counts the calls and lets a test act in between (the number is the step, from 1).
    struct Script<'a> {
        hook: &'a dyn Fn(usize) -> bool,
        /// Called each time the fade gives the speaker a moment to catch up (the number is the call, from 1).
        settle_hook: &'a dyn Fn(usize),
        calls: Cell<usize>,
        settles: Cell<usize>,
        waited: RefCell<Duration>,
    }

    impl Pace for Script<'_> {
        fn wait(&self, d: Duration) -> bool {
            *self.waited.borrow_mut() += d;
            self.calls.set(self.calls.get() + 1);
            (self.hook)(self.calls.get())
        }
        fn settle(&self) {
            self.settles.set(self.settles.get() + 1);
            (self.settle_hook)(self.settles.get());
        }
    }

    fn script(hook: &dyn Fn(usize) -> bool) -> Script<'_> {
        Script { hook, settle_hook: &|_| {}, calls: Cell::new(0), settles: Cell::new(0), waited: RefCell::new(Duration::ZERO) }
    }

    fn on(_: usize) -> bool {
        true
    }

    fn mins(m: u64) -> Duration {
        Duration::from_secs(m * 60)
    }

    fn opts(way: Way, m: u64, to: Option<i64>) -> Opts {
        Opts { way, length: mins(m), to, only_if_playing: false }
    }

    fn room(volume: i64, playing: bool) -> (FakeSpeaker, MemStore) {
        let sp = FakeSpeaker::new();
        sp.edit(|s| s.volume = volume);
        sp.set_now(NowPlaying { state: if playing { Play::Playing } else { Play::Stopped }, ..Default::default() });
        (sp, MemStore::default())
    }

    fn run(sp: &FakeSpeaker, store: &MemStore, o: Opts, hook: &dyn Fn(usize) -> bool) -> Done {
        fade(sp, store, &o, &script(hook), &mut |_| {}).unwrap()
    }

    fn loudest(sp: &FakeSpeaker) -> i64 {
        *sp.volumes_written().iter().max().unwrap()
    }

    #[test]
    fn a_volume_that_could_not_be_read_is_never_shown_as_a_word_in_a_sentence() {
        let (room, command) = ("Den", "sonostune recover --room Den");
        let unread = [
            msg!("fade-stopped-left", room = room, now = "unknown"),
            msg!("fade-by-hand", room = room, now = "unknown"),
            msg!("fade-failed-left", room = room, now = "unknown"),
            msg!("fade-internal-left", room = room, now = "unknown"),
        ];
        for said in unread {
            assert!(!said.contains("unknown") && said.contains("could not be read") && said.contains("Sonos app"), "{said}");
        }
        for said in [msg!("fade-stopped-left", room = room, now = "20"), msg!("fade-by-hand", room = room, now = "20"), msg!("fade-failed-left", room = room, now = "20"), msg!("fade-internal-left", room = room, now = "20")] {
            assert!(said.contains("20") && !said.contains("could not be read"), "a volume that is known is said: {said}");
        }
        let said = msg!("fade-not-back", room = room, now = "unknown", was = 20, command = command);
        assert!(!said.contains("unknown") && said.contains("could not be read") && said.contains(command), "{said}");
        let said = msg!("fade-music-left", room = room, now = "unknown", command = command);
        assert!(!said.contains("unknown") && said.contains("could not be read") && said.contains(command), "{said}");
        assert!(msg!("fade-music-left", room = room, now = "20", command = command).contains("left at 20"));
    }

    #[test]
    fn a_fixed_volume_refuses_a_fade_up_front_and_changes_nothing() {
        for way in [Way::In, Way::Out] {
            let (sp, store) = room(30, true);
            sp.edit(|s| s.caps.fixed_volume = true);
            let e = fade(&sp, &store, &opts(way, 5, None), &script(&on), &mut |_| panic!("no line is logged")).unwrap_err().to_string();
            assert!(e.contains("volume of Fake Room is fixed") && e.contains("Sonos app") && e.contains("try again"), "{e}");
            assert!(sp.writes().is_empty() && sp.actions().is_empty(), "{way:?}");
            assert_eq!((sp.state().volume, store.note_count()), (30, 0), "no note, no lock left");
        }
        // a speaker that does not say it is fixed goes on as before
        let (sp, store) = room(30, true);
        assert!(fade(&sp, &store, &opts(Way::Out, 5, None), &script(&on), &mut |_| {}).is_ok());
    }

    #[test]
    fn a_fade_in_climbs_to_the_volume_and_stays_there() {
        let (sp, store) = room(20, false);
        let seen = Cell::new(false);
        let d = run(&sp, &store, opts(Way::In, 10, None), &|_| {
            seen.set(seen.get() || store.note_count() == 1);
            true
        });
        assert_eq!(d.ended, Ended::Finished);
        assert!(!d.trouble);
        assert_eq!(d.said, "The volume on Fake Room is now 20. The fade is done.");
        assert_eq!(sp.state().volume, 20);
        assert_eq!(sp.volumes_written().first(), Some(&0), "it starts quiet");
        assert!(sp.volumes_written().windows(2).all(|w| w[0] < w[1]), "{:?}", sp.volumes_written());
        assert!(loudest(&sp) <= 20, "never above the volume asked for");
        assert!(seen.get(), "the note was there while it ran");
        assert_eq!(store.note_count(), 0, "and is gone at the end");
        assert_eq!(sp.actions(), ["play"], "the music starts once the volume is low");
    }

    #[test]
    fn without_a_note_a_fade_does_not_start_either_way() {
        for way in [Way::In, Way::Out] {
            let (sp, store) = room(30, way == Way::Out);
            store.fail_note_saves.store(true, Ordering::SeqCst);
            let e = fade(&sp, &store, &opts(way, 5, None), &script(&on), &mut |_| {}).unwrap_err().to_string();
            assert!(e.contains("nothing was changed") && e.contains("try again"), "{e}");
            assert!(sp.volumes_written().is_empty() && sp.actions().is_empty(), "{way:?}");
            assert_eq!(sp.state().volume, 30);
        }
    }

    #[test]
    fn a_clock_rules_profile_that_is_on_is_not_put_back_by_a_fade() {
        let (sp, store) = room(30, true);
        sp.edit(|s| s.sub = 0);
        store.hold_by_clock(&sp.player().uuid);
        let e = fade(&sp, &store, &opts(Way::Out, 5, None), &script(&on), &mut |_| {}).unwrap_err().to_string();
        assert!(e.contains("A profile from a clock rule is on Fake Room") && e.contains("nothing was changed"), "{e}");
        assert!(sp.writes().is_empty() && sp.actions().is_empty());
        assert_eq!((sp.state().sub, sp.state().volume, store.note_count()), (0, 30, 1), "the rule's profile and its note stay");
        // a rule whose time is over, that the phone did not put back, is put back first, and the fade goes ahead
        let (sp, store) = room(30, true);
        sp.edit(|s| s.sub = 0);
        store.hold_by_clock_until(&sp.player().uuid, recover::unix_now() - 60);
        let mut said = Vec::new();
        assert!(fade(&sp, &store, &opts(Way::Out, 5, None), &script(&on), &mut |l| said.push(l.to_string())).is_ok());
        assert_eq!(sp.state().sub, 4, "the profile was put back: {said:?}");
        // a note that is not a clock rule's (a killed fade) is still put back first, as before
        let (sp, store) = room(30, true);
        store.hold_by_clock("RINCON_OTHER_ROOM");
        store.clear_note("RINCON_OTHER_ROOM").unwrap();
        assert!(fade(&sp, &store, &opts(Way::Out, 5, None), &script(&on), &mut |_| {}).is_ok());
    }

    #[test]
    fn a_clock_file_that_cannot_be_read_stops_a_fade_instead_of_starting_it() {
        let (sp, store) = room(30, true);
        store.fail_clock.store(true, Ordering::SeqCst);
        let e = fade(&sp, &store, &opts(Way::Out, 5, None), &script(&on), &mut |_| {}).unwrap_err().to_string();
        assert!(e.contains("Couldn't check whether a clock rule") && e.contains("nothing was changed") && e.contains("try again"), "{e}");
        assert!(sp.writes().is_empty() && sp.actions().is_empty());
        assert_eq!(sp.state().volume, 30);
    }

    #[test]
    fn a_fade_in_that_may_only_run_on_music_does_not_start_it() {
        let (sp, store) = room(20, false);
        let o = Opts { only_if_playing: true, ..opts(Way::In, 5, Some(20)) };
        let e = fade(&sp, &store, &o, &script(&on), &mut |_| {}).unwrap_err();
        assert_eq!(e.downcast_ref::<Refused>(), Some(&Refused::NotPlaying { room: "Fake Room".into() }));
        assert!(e.to_string().contains("did not start"), "{e}");
        assert!(sp.volumes_written().is_empty() && sp.actions().is_empty());
        assert_eq!((sp.state().volume, store.note_count()), (20, 0));
        // on music that plays it climbs as usual, and the way without the option still starts the music
        let (sp, store) = room(20, true);
        sp.edit(|s| s.volume = 5);
        assert_eq!(fade(&sp, &store, &o, &script(&on), &mut |_| {}).unwrap().ended, Ended::Finished);
        let (sp, store) = room(20, false);
        assert_eq!(run(&sp, &store, opts(Way::In, 5, None), &on).ended, Ended::Finished);
        assert_eq!(sp.actions(), ["play"]);
    }

    #[test]
    fn a_fade_in_goes_to_the_volume_asked_for_never_past_it() {
        let (sp, store) = room(33, false);
        let d = run(&sp, &store, opts(Way::In, 10, Some(12)), &on);
        assert_eq!((d.ended, sp.state().volume), (Ended::Finished, 12));
        assert_eq!(loudest(&sp), 12, "the 33 it had is never written while fading");
    }

    #[test]
    fn a_fade_in_starts_music_that_is_stopped() {
        let (sp, store) = room(20, false);
        let d = run(&sp, &store, opts(Way::In, 5, None), &on);
        assert_eq!(d.ended, Ended::Finished);
        assert_eq!(sp.actions(), ["play"]);
        assert_eq!(sp.volumes_written().first(), Some(&0), "the volume is low before the music starts");
    }

    #[test]
    fn a_fade_out_goes_quiet_pauses_and_puts_the_volume_back() {
        let (sp, store) = room(30, true);
        let d = run(&sp, &store, opts(Way::Out, 10, None), &on);
        assert_eq!(d.ended, Ended::Finished);
        assert!(!d.trouble);
        assert_eq!(d.said, "Fake Room faded out and paused. The volume is back at 30, ready for next time.");
        let v = sp.volumes_written();
        let quiet = v.iter().position(|&x| x == 0).expect("it reaches silence");
        assert!(v[..=quiet].windows(2).all(|w| w[0] > w[1]), "{v:?}");
        assert_eq!(&v[quiet + 1..], [30], "only then the volume goes back");
        assert!(loudest(&sp) <= 30);
        assert_eq!(sp.actions(), ["pause"]);
        assert_eq!(sp.state().volume, 30);
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_fade_out_whose_music_will_not_pause_stays_silent() {
        let (sp, store) = room(30, true);
        sp.fail_buttons(true);
        sp.ignore_stop(true);
        let d = run(&sp, &store, opts(Way::Out, 5, None), &on);
        assert_eq!(d.ended, Ended::Finished);
        assert!(d.trouble);
        assert!(d.said.contains("might still be playing") && d.said.contains("Pause the music in the Sonos app"), "{}", d.said);
        assert_eq!(sp.state().volume, 0, "the loud volume never meets music that is still going");
    }

    #[test]
    fn a_stopped_fade_in_puts_the_volume_back_and_pauses_music_it_started() {
        let (sp, store) = room(20, false);
        let d = run(&sp, &store, opts(Way::In, 10, Some(25)), &|n| n < 3);
        assert_eq!(d.ended, Ended::Stopped);
        assert!(!d.trouble);
        assert_eq!(d.said, "The fade on Fake Room was stopped. The volume is back at 20.");
        assert_eq!(sp.state().volume, 20);
        assert_eq!(sp.actions(), ["play", "pause"]);
        assert!(sp.volumes_written()[..sp.volumes_written().len() - 1].iter().all(|&v| v <= 25), "only the volume put back may be louder than asked for");
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_stopped_fade_out_puts_the_volume_back_and_the_music_plays_on() {
        let (sp, store) = room(30, true);
        let d = run(&sp, &store, opts(Way::Out, 10, None), &|n| n < 4);
        assert_eq!(d.ended, Ended::Stopped);
        assert_eq!(sp.state().volume, 30);
        assert!(sp.actions().is_empty(), "nothing was paused");
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_volume_changed_by_hand_ends_the_fade_and_is_left_alone() {
        let (sp, store) = room(30, true);
        let hook = |n: usize| {
            if n == 4 {
                sp.edit(|s| s.volume = 11);
            }
            true
        };
        let d = run(&sp, &store, opts(Way::Out, 10, None), &hook);
        assert_eq!(d.ended, Ended::ByHand);
        assert!(!d.trouble);
        assert_eq!(d.said, "The volume on Fake Room was changed while it faded, so the fade stopped and left it at 11.");
        assert_eq!(sp.state().volume, 11);
        assert_eq!(sp.volumes_written().len(), 4, "the start and three steps, nothing after the change");
        assert!(sp.actions().is_empty());
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_speaker_that_stops_answering_gets_its_volume_back() {
        let (sp, store) = room(30, true);
        let hook = |n: usize| {
            if n == 3 {
                sp.fail_next_volume_reads(1);
            }
            true
        };
        let d = run(&sp, &store, opts(Way::Out, 10, None), &hook);
        assert_eq!(d.ended, Ended::Failed);
        assert!(!d.trouble);
        assert_eq!(d.said, "The fade on Fake Room stopped because the speaker didn't answer. The volume is back at 30.");
        assert_eq!(sp.state().volume, 30);
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_speaker_that_stays_silent_keeps_the_note_and_says_what_to_do() {
        let (sp, store) = room(30, true);
        let hook = |n: usize| {
            if n == 3 {
                sp.fail_all_writes(true);
            }
            true
        };
        let d = run(&sp, &store, opts(Way::Out, 10, None), &hook);
        assert_eq!(d.ended, Ended::Failed);
        assert!(d.trouble);
        assert!(d.said.contains(", not 30.") && d.said.contains("sonostune recover --room"), "{}", d.said);
        assert_eq!(store.note_count(), 1, "the next start puts it right");
        sp.clear_write_failures();
        assert!(matches!(recover::recover_locked(&sp, &store), Recovery::Done(Some(_))));
        assert_eq!((sp.state().volume, store.note_count()), (30, 0));
    }

    #[test]
    fn a_bug_that_panics_still_puts_the_volume_back() {
        let (sp, store) = room(30, true);
        let d = run(&sp, &store, opts(Way::Out, 10, None), &|n| {
            assert!(n < 3, "a bug in the middle of a fade");
            true
        });
        assert_eq!(d.ended, Ended::Crashed);
        assert!(!d.trouble);
        assert_eq!(d.said, "Something went wrong inside sonostune, so the fade on Fake Room stopped. The volume is back at 30. Try again, and if it happens again, restart sonostune.");
        assert_eq!(sp.state().volume, 30);
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_fade_that_was_killed_is_put_right_by_the_next_start() {
        let (sp, store) = room(30, true);
        let kept = RefCell::new(None);
        // the process "dies" at the fourth step: what is on the speaker and in the note then is all that is left
        let (mid, mid_volume) = (RefCell::new(None), Cell::new(0));
        let _ = run(&sp, &store, opts(Way::Out, 10, None), &|n| {
            if n == 4 {
                *kept.borrow_mut() = store.load_note(&sp.player().uuid).unwrap();
                mid_volume.set(sp.state().volume);
                *mid.borrow_mut() = Some(());
            }
            true
        });
        let note = kept.borrow().clone().expect("a note was there while the fade ran");
        assert!(mid.borrow().is_some());
        assert!(matches!(note.job, Job::Fade(f) if f.before == 30 && f.low == 0 && f.high == 30 && !f.started && f.restore));
        // a fresh speaker and store: the volume the dead run left, and its note
        let (sp, store) = room(mid_volume.get(), true);
        assert!(mid_volume.get() < 30);
        store.save_note(&note).unwrap();
        let Recovery::Done(Some(said)) = recover::recover_locked(&sp, &store) else { panic!("should be done") };
        assert!(said.contains("a fade of the volume") && said.contains("Put back: volume to 30"), "{said}");
        assert_eq!((sp.state().volume, store.note_count()), (30, 0));
    }

    #[test]
    fn a_killed_fade_in_pauses_the_music_it_started_before_the_volume_comes_back() {
        let (sp, store) = room(20, false);
        let (kept, mid) = (RefCell::new(None), Cell::new(0));
        let _ = run(&sp, &store, opts(Way::In, 10, None), &|n| {
            if n == 3 {
                *kept.borrow_mut() = store.load_note(&sp.player().uuid).unwrap();
                mid.set(sp.state().volume);
            }
            true
        });
        let note = kept.borrow().clone().expect("a note was there while the fade ran");
        assert!(matches!(note.job, Job::Fade(f) if f.started && f.restore), "the note says the fade started the music");
        // the dead run left the music playing quietly: the music is paused, then the volume goes back
        let (sp2, store2) = room(mid.get(), true);
        store2.save_note(&note).unwrap();
        let Recovery::Done(Some(said)) = recover::recover_locked(&sp2, &store2) else { panic!("should be done") };
        assert!(said.contains("pausing the music") && said.contains("volume to 20"), "{said}");
        assert_eq!((sp2.actions(), sp2.state().volume, store2.note_count()), (vec!["pause".to_string()], 20, 0));
        // music that will not pause keeps the volume where it is, and the note stays
        let (sp3, store3) = room(mid.get(), true);
        sp3.fail_buttons(true);
        store3.save_note(&note).unwrap();
        let Recovery::Pending(said) = recover::recover_locked(&sp3, &store3) else { panic!("should be pending") };
        assert!(said.contains("pausing the music"), "{said}");
        assert_eq!((sp3.state().volume, store3.note_count()), (mid.get(), 1));
    }

    #[test]
    fn a_volume_changed_by_hand_is_left_alone_even_when_the_fade_is_stopped_after() {
        let (sp, store) = room(20, false);
        let d = run(&sp, &store, opts(Way::In, 10, None), &|n| {
            if n == 3 {
                sp.edit(|s| s.volume = 11);
                return false;
            }
            true
        });
        assert_eq!(d.ended, Ended::ByHand);
        assert!(!d.trouble);
        assert_eq!(sp.state().volume, 11, "not put back to 20");
        assert!(!sp.actions().contains(&"pause".to_string()), "their music is not paused either");
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_fade_in_on_music_that_plays_climbs_from_where_it_is_and_stays_where_it_got_to() {
        let (sp, store) = room(10, true);
        let d = run(&sp, &store, opts(Way::In, 10, Some(25)), &|n| n < 4);
        assert_eq!(d.ended, Ended::Stopped);
        assert!(!d.trouble);
        let v = sp.volumes_written();
        assert_eq!(v[0], 10, "no drop to 0");
        assert!(v.iter().all(|&x| (10..=25).contains(&x)), "{v:?}");
        assert_eq!(sp.state().volume, *v.last().unwrap(), "nothing is put back");
        assert!(d.said.contains("is left at") && d.said.contains("where the fade got to"), "{}", d.said);
        assert!(sp.actions().is_empty());
        assert_eq!(store.note_count(), 0);
        // a full run ends at the volume asked for
        let (sp, store) = room(10, true);
        assert_eq!(run(&sp, &store, opts(Way::In, 10, Some(25)), &on).ended, Ended::Finished);
        assert_eq!(sp.state().volume, 25);
    }

    #[test]
    fn a_fade_in_is_refused_on_music_that_is_not_quieter_than_the_target() {
        let (sp, store) = room(30, true);
        for to in [None, Some(30), Some(20)] {
            let e = fade(&sp, &store, &opts(Way::In, 5, to), &script(&on), &mut |_| {}).unwrap_err().to_string();
            assert!(e.contains("A fade in is for starting quietly") && e.contains("--to"), "{e}");
        }
        assert!(sp.volumes_written().is_empty() && store.note_count() == 0);
    }

    #[test]
    fn a_speaker_limit_does_not_end_the_fade_early() {
        let (sp, store) = room(20, false);
        sp.volume_ceiling(10);
        let d = run(&sp, &store, opts(Way::In, 10, Some(20)), &on);
        assert_eq!(d.ended, Ended::Finished, "{}", d.said);
        assert!(!d.trouble);
        assert_eq!(sp.state().volume, 10);
        assert_eq!(d.said, "The volume on Fake Room is now 10. The fade is done.");
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_refusal_is_a_kind_the_window_can_tell_from_the_command_line() {
        let (sp, store) = room(30, true);
        let e = fade(&sp, &store, &opts(Way::In, 5, None), &script(&on), &mut |_| {}).unwrap_err();
        assert_eq!(e.downcast_ref::<Refused>(), Some(&Refused::InPlaying { room: "Fake Room".into(), was: 30, to: 30 }));
        let e = fade(&sp, &store, &opts(Way::In, 5, Some(0)), &script(&on), &mut |_| {}).unwrap_err();
        assert_eq!(e.downcast_ref::<Refused>(), Some(&Refused::BadTarget { room: "Fake Room".into() }));
    }

    #[test]
    fn music_that_cannot_be_asked_about_counts_as_playing_so_the_volume_stays_down() {
        let (sp, store) = room(30, true);
        // the speaker stops saying what it plays half way, and the pause is refused
        sp.fail_buttons(true);
        let hook = |n: usize| {
            if n == 2 {
                sp.fail_read_answer(true);
            }
            true
        };
        let d = run(&sp, &store, opts(Way::Out, 5, None), &hook);
        assert_eq!(d.ended, Ended::Finished);
        assert!(d.trouble && d.said.contains("might still be playing"), "{}", d.said);
        assert_eq!(sp.state().volume, 0, "never put back loud under music that may play");
    }

    #[test]
    fn a_play_that_was_answered_with_an_error_but_started_is_paused_again() {
        let (sp, store) = room(20, false);
        sp.play_answers_no(true);
        let d = run(&sp, &store, opts(Way::In, 5, None), &on);
        assert_eq!(d.ended, Ended::Failed);
        assert!(!d.trouble, "{}", d.said);
        assert_eq!(sp.actions(), ["play", "pause"]);
        assert_eq!(sp.state().volume, 20);
        // a play that did not start anything has nothing to pause
        let (sp, store) = room(20, false);
        sp.stays_stopped(true);
        sp.fail_buttons(true);
        let d = run(&sp, &store, opts(Way::In, 5, None), &on);
        assert_eq!(d.ended, Ended::Failed);
        assert!(sp.actions().is_empty());
        assert_eq!(sp.state().volume, 20);
    }

    #[test]
    fn a_stopped_fade_in_whose_music_will_not_pause_leaves_the_volume_and_keeps_the_note() {
        let (sp, store) = room(20, false);
        let mid = Cell::new(0);
        let d = run(&sp, &store, opts(Way::In, 10, None), &|n| {
            if n == 3 {
                // the speaker stops taking the pause (and the stop) just as the person stops the fade
                sp.fail_buttons(true);
                sp.ignore_stop(true);
                mid.set(sp.state().volume);
                return false;
            }
            true
        });
        assert_eq!(d.ended, Ended::Stopped);
        assert!(d.trouble);
        assert!(d.said.contains("might still be playing") && d.said.contains("sonostune recover --room"), "{}", d.said);
        assert_eq!(sp.state().volume, mid.get(), "not put back loud under music that may play");
        assert_eq!(store.note_count(), 1, "the next start pauses it and puts the volume back");
        sp.fail_buttons(false);
        assert!(matches!(recover::recover_locked(&sp, &store), Recovery::Done(Some(_))));
        assert_eq!((sp.state().volume, store.note_count()), (20, 0));
    }

    #[test]
    fn a_speaker_that_says_paused_a_moment_late_is_asked_again() {
        let (sp, store) = room(30, true);
        // the pause is refused and the music keeps playing, until the speaker catches up on its own
        sp.fail_buttons(true);
        sp.ignore_stop(true);
        let hook = |_: usize| true;
        let catch_up = |n: usize| {
            if n == 3 {
                sp.set_now(NowPlaying { state: Play::Paused, ..Default::default() });
            }
        };
        let pace = Script { settle_hook: &catch_up, ..script(&hook) };
        let d = fade(&sp, &store, &opts(Way::Out, 5, None), &pace, &mut |_| {}).unwrap();
        assert!(!d.trouble, "{}", d.said);
        assert_eq!((pace.settles.get(), sp.state().volume), (3, 30));
    }

    #[test]
    fn a_killed_fade_leaves_a_volume_someone_set_since() {
        let note = Note { room: FakeSpeaker::new().player().uuid.clone(), name: "Fake Room".into(), since: recover::unix_now(), job: Job::Fade(Fade { before: 30, low: 0, high: 30, started: false, restore: true }) };
        // the speaker is louder than the fade ever went, the volume that was there is already back, and a volume in range
        for (now, back, said) in [(55, 55, true), (30, 30, false), (12, 30, true)] {
            let (sp, store) = room(now, true);
            store.save_note(&note).unwrap();
            let r = recover::recover_locked(&sp, &store);
            assert_eq!(sp.state().volume, back, "from {now}");
            assert_eq!(matches!(r, Recovery::Done(Some(_))), said, "from {now}: {r:?}");
            assert_eq!(store.note_count(), 0);
        }
    }

    #[test]
    fn a_note_from_a_dead_fade_is_dealt_with_before_a_new_fade_starts() {
        let (sp, store) = room(10, true);
        store.save_note(&Note { room: sp.player().uuid.clone(), name: "Fake Room".into(), since: recover::unix_now(), job: Job::Fade(Fade { before: 30, low: 0, high: 30, started: false, restore: true }) }).unwrap();
        let mut said = Vec::new();
        let d = fade(&sp, &store, &opts(Way::Out, 5, None), &script(&on), &mut |m| said.push(m.to_string())).unwrap();
        assert!(said[0].contains("Last time a fade"), "{said:?}");
        assert_eq!(d.ended, Ended::Finished);
        assert_eq!(sp.volumes_written()[0], 30, "the volume is put back first, and the new fade starts from it");
    }

    #[test]
    fn nothing_is_changed_when_the_fade_cannot_start() {
        let (sp, store) = room(0, true);
        let e = fade(&sp, &store, &opts(Way::Out, 5, None), &script(&on), &mut |_| {}).unwrap_err().to_string();
        assert!(e.contains("nothing to fade out") && e.contains("try again"), "{e}");
        let e = fade(&sp, &store, &opts(Way::In, 5, None), &script(&on), &mut |_| {}).unwrap_err().to_string();
        assert!(e.contains("--to 25"), "{e}");
        let (sp2, store2) = room(20, true);
        for bad in [0, 101, -4] {
            let e = fade(&sp2, &store2, &opts(Way::In, 5, Some(bad)), &script(&on), &mut |_| {}).unwrap_err().to_string();
            assert!(e.contains("between 1 and 100"), "{bad}: {e}");
        }
        let held = store2.lock_auto(&sp2.player().uuid).unwrap().got().unwrap();
        let e = fade(&sp2, &store2, &opts(Way::Out, 5, None), &script(&on), &mut |_| {}).unwrap_err().to_string();
        assert!(e.contains("busy") && e.contains("this sonostune") && e.contains("try again"), "something here that does not make room: {e}");
        drop(held);
        store2.foreign.lock().unwrap().push(sp2.player().uuid.clone());
        let e = fade(&sp2, &store2, &opts(Way::Out, 5, None), &script(&on), &mut |_| {}).unwrap_err().to_string();
        assert!(e.contains("Another sonostune") && e.contains("try again"), "{e}");
        store2.foreign.lock().unwrap().clear();
        sp2.fail_reads(true);
        let e = fade(&sp2, &store2, &opts(Way::Out, 5, None), &script(&on), &mut |_| {}).unwrap_err().to_string();
        assert_eq!(e, msg!("speaker-no-wifi"));
        assert!(sp.volumes_written().is_empty() && sp2.volumes_written().is_empty());
        assert_eq!((store.note_count(), store2.note_count()), (0, 0));
    }

    #[test]
    fn the_steps_take_the_whole_length() {
        let (sp, store) = room(30, true);
        let pace = script(&on);
        fade(&sp, &store, &opts(Way::Out, 10, None), &pace, &mut |_| {}).unwrap();
        assert_eq!(*pace.waited.borrow(), mins(10));
    }

    #[test]
    fn a_fade_out_on_music_that_is_not_playing_changes_nothing_and_says_so() {
        let (sp, store) = room(30, false);
        let e = fade(&sp, &store, &opts(Way::Out, 10, None), &script(&on), &mut |_| {}).unwrap_err().to_string();
        assert_eq!(e, "Nothing is playing on Fake Room, so there is nothing to fade out. Start the music, then try again.");
        assert!(sp.volumes_written().is_empty(), "no ramp and no restore");
        assert!(sp.actions().is_empty(), "no pause");
        assert_eq!(store.note_count(), 0);
        // a fade in on the same room is still fine
        let (sp, store) = room(30, false);
        assert_eq!(run(&sp, &store, opts(Way::In, 5, None), &on).ended, Ended::Finished);
    }

    #[test]
    fn a_volume_turned_while_the_music_is_being_paused_is_left_alone() {
        // the pause is refused, so the fade asks again; the person turns the volume and pauses it themselves meanwhile
        let (sp, store) = room(30, true);
        sp.fail_buttons(true);
        let pace = Script { hook: &on, settle_hook: &|n| {
            if n == 1 {
                sp.edit(|s| s.volume = 11);
                sp.set_now(NowPlaying { state: Play::Stopped, ..Default::default() });
            }
        }, calls: Cell::new(0), settles: Cell::new(0), waited: RefCell::new(Duration::ZERO) };
        let d = fade(&sp, &store, &opts(Way::Out, 10, None), &pace, &mut |_| {}).unwrap();
        assert_eq!(d.ended, Ended::ByHand);
        assert!(!d.trouble);
        assert_eq!(sp.state().volume, 11, "not put back to 30");
        assert_eq!(d.said, "The volume on Fake Room was changed while it faded, so the fade stopped and left it at 11.");
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_volume_turned_while_music_will_not_pause_is_left_alone_and_the_music_is_named() {
        let (sp, store) = room(30, true);
        sp.fail_buttons(true);
        let pace = Script { hook: &on, settle_hook: &|n| {
            if n == 1 {
                sp.edit(|s| s.volume = 11);
            }
        }, calls: Cell::new(0), settles: Cell::new(0), waited: RefCell::new(Duration::ZERO) };
        let d = fade(&sp, &store, &opts(Way::Out, 10, None), &pace, &mut |_| {}).unwrap();
        assert_eq!(d.ended, Ended::ByHand);
        assert!(d.trouble, "the music may still play");
        assert_eq!(sp.state().volume, 11);
        assert!(d.said.contains("was changed while it faded") && d.said.contains("might still be playing"), "{}", d.said);
    }

    #[test]
    fn a_failed_fade_does_not_show_the_speakers_own_words() {
        let (sp, store) = room(30, true);
        let hook = |n: usize| {
            if n == 3 {
                sp.fail_next_volume_reads(1);
            }
            true
        };
        let mut lines = Vec::new();
        let d = fade(&sp, &store, &opts(Way::Out, 10, None), &script(&hook), &mut |m| lines.push(m.to_string())).unwrap();
        assert_eq!(d.ended, Ended::Failed);
        assert!(lines.iter().any(|l| l == "The fade ran into a problem and is stopping."), "{lines:?}");
        assert!(lines.iter().all(|l| !l.contains("error")), "{lines:?}");
    }

    #[test]
    fn music_that_is_still_busy_after_the_pause_counts_as_playing() {
        let (sp, store) = room(30, true);
        // the pause is refused and the speaker says "busy" (starting up), which does not prove silence
        sp.fail_buttons(true);
        let hook = |n: usize| {
            if n == 2 {
                sp.set_now(NowPlaying { state: Play::Busy, ..Default::default() });
            }
            true
        };
        let d = run(&sp, &store, opts(Way::Out, 10, None), &hook);
        assert_eq!(d.ended, Ended::Finished);
        assert!(d.trouble);
        assert_eq!(sp.state().volume, 0, "never loud under music that may still play");
        assert!(d.said.contains("might still be playing"), "{}", d.said);
    }

    #[test]
    fn a_busy_speaker_that_then_says_paused_gets_the_volume_back() {
        let (sp, store) = room(30, true);
        sp.fail_buttons(true);
        let pace = Script { hook: &|n| {
            if n == 2 {
                sp.set_now(NowPlaying { state: Play::Busy, ..Default::default() });
            }
            true
        }, settle_hook: &|n| {
            if n == 2 {
                sp.set_now(NowPlaying { state: Play::Paused, ..Default::default() });
            }
        }, calls: Cell::new(0), settles: Cell::new(0), waited: RefCell::new(Duration::ZERO) };
        let d = fade(&sp, &store, &opts(Way::Out, 10, None), &pace, &mut |_| {}).unwrap();
        assert_eq!((d.ended, d.trouble, sp.state().volume), (Ended::Finished, false, 30));
        assert_eq!(pace.settles.get(), 2, "asked again after each busy answer");
    }

    #[test]
    fn a_recovery_does_not_put_the_volume_back_under_music_that_is_still_busy() {
        let (sp, store) = room(5, false);
        sp.set_now(NowPlaying { state: Play::Busy, ..Default::default() });
        sp.fail_buttons(true);
        let note = Note { room: sp.player().uuid.clone(), name: "Fake Room".into(), since: recover::unix_now(), job: Job::Fade(Fade { before: 20, low: 0, high: 20, started: true, restore: true }) };
        store.save_note(&note).unwrap();
        let Recovery::Pending(said) = recover::recover_locked(&sp, &store) else { panic!("should be pending") };
        assert!(said.contains("pausing the music"), "{said}");
        assert_eq!((sp.state().volume, store.note_count()), (5, 1));
    }

    #[test]
    fn a_first_write_that_fails_is_a_speaker_that_did_not_answer_not_a_hand_on_the_dial() {
        let (sp, store) = room(30, true);
        sp.fail_all_writes(true);
        let d = run(&sp, &store, opts(Way::Out, 10, None), &on);
        assert_eq!(d.ended, Ended::Failed);
        assert!(!d.trouble, "nothing changed, so nothing is left to put right");
        assert_eq!(d.said, "The fade on Fake Room stopped because the speaker didn't answer. The volume is back at 30.");
        assert_eq!((sp.state().volume, store.note_count()), (30, 0));
    }

    #[test]
    fn a_fade_never_goes_above_the_ceiling_of_the_room() {
        let ceiling = |sp: &FakeSpeaker, store: &MemStore, level: i64| {
            store.save_ceilings(&crate::domain::ceiling::with(&[], &sp.player().uuid, "Fake Room", Some(level))).unwrap();
        };
        // a fade in to a louder volume stops at the ceiling
        let (sp, store) = room(30, false);
        ceiling(&sp, &store, 15);
        let d = run(&sp, &store, opts(Way::In, 10, None), &on);
        assert_eq!((d.ended, sp.state().volume), (Ended::Finished, 15), "{}", d.said);
        assert!(loudest(&sp) <= 15, "{:?}", sp.volumes_written());
        let (sp, store) = room(10, false);
        ceiling(&sp, &store, 15);
        assert_eq!(run(&sp, &store, opts(Way::In, 10, Some(40)), &on).ended, Ended::Finished);
        assert_eq!((sp.state().volume, loudest(&sp)), (15, 15));
        // a fade out starts at the ceiling and gives back no more than that
        let (sp, store) = room(30, true);
        ceiling(&sp, &store, 20);
        let d = run(&sp, &store, opts(Way::Out, 10, None), &on);
        assert_eq!((d.ended, sp.state().volume), (Ended::Finished, 20), "{}", d.said);
        assert!(loudest(&sp) <= 20, "{:?}", sp.volumes_written());
        // a ceiling that can't be read stops the fade before anything changes
        let (sp, store) = room(30, true);
        store.fail_ceiling_loads.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(fade(&sp, &store, &opts(Way::Out, 10, None), &script(&on), &mut |_| {}).is_err());
        assert!(sp.volumes_written().is_empty() && store.note_count() == 0);
    }

    #[test]
    fn a_fade_in_stops_climbing_at_a_ceiling_that_is_lowered_on_the_way() {
        // the ceiling comes at step 2, and is under where the fade is by the last steps
        let (sp, store) = room(30, false);
        let d = run(&sp, &store, opts(Way::In, 10, Some(30)), &|n| {
            if n == 2 {
                store.save_ceilings(&crate::domain::ceiling::with(&[], &sp.player().uuid, "Fake Room", Some(12))).unwrap();
            }
            true
        });
        assert_eq!((d.ended, sp.state().volume, store.note_count()), (Ended::Finished, 12, 0), "{}", d.said);
        assert!(sp.volumes_written().iter().all(|v| *v <= 12), "{:?}", sp.volumes_written());
        assert!(d.said.contains("12") && !d.said.contains("30"), "{}", d.said);
        // lowered under the volume it has already: the next step brings it down
        let (sp, store) = room(30, false);
        let d = run(&sp, &store, opts(Way::In, 10, Some(30)), &|n| {
            if sp.state().volume >= 20 && n > 2 {
                store.save_ceilings(&crate::domain::ceiling::with(&[], &sp.player().uuid, "Fake Room", Some(8))).unwrap();
            }
            true
        });
        assert_eq!((d.ended, sp.state().volume), (Ended::Finished, 8), "{}", d.said);
    }

    #[test]
    fn a_ceiling_lowered_while_a_fade_runs_holds_the_volume_that_is_put_back_and_the_words_say_so() {
        let lower = |sp: &FakeSpeaker, store: &MemStore, level: i64| {
            store.save_ceilings(&crate::domain::ceiling::with(&[], &sp.player().uuid, "Fake Room", Some(level))).unwrap();
        };
        // a fade out that gets to the end: the volume goes back to what it was, but not above the ceiling set meanwhile
        let (sp, store) = room(30, true);
        let d = run(&sp, &store, opts(Way::Out, 10, None), &|n| {
            if n == 2 {
                lower(&sp, &store, 12);
            }
            true
        });
        assert_eq!((d.ended, sp.state().volume, store.note_count()), (Ended::Finished, 12, 0), "{}", d.said);
        assert!(d.said.contains("back at 12") && !d.said.contains("30"), "{}", d.said);
        // a fade that is stopped: the same
        let (sp, store) = room(30, true);
        let d = run(&sp, &store, opts(Way::Out, 10, None), &|n| {
            if n == 2 {
                lower(&sp, &store, 12);
            }
            n < 3
        });
        assert_eq!((d.ended, sp.state().volume), (Ended::Stopped, 12), "{}", d.said);
        assert!(d.said.contains("12") && !d.said.contains("30"), "{}", d.said);
        // a ceiling above where it goes back to changes nothing
        let (sp, store) = room(30, true);
        let d = run(&sp, &store, opts(Way::Out, 10, None), &|n| {
            if n == 2 {
                lower(&sp, &store, 50);
            }
            true
        });
        assert_eq!(sp.state().volume, 30, "{}", d.said);
        // a ceiling that can't be read at the end does not stop the put-back: it goes back, under the ceiling seen at the start
        let (sp, store) = room(30, true);
        lower(&sp, &store, 20);
        let d = run(&sp, &store, opts(Way::Out, 10, None), &|n| {
            if n == 2 {
                store.fail_ceiling_loads.store(true, std::sync::atomic::Ordering::SeqCst);
            }
            true
        });
        assert_eq!((d.ended, sp.state().volume, store.note_count()), (Ended::Finished, 20, 0), "{}", d.said);
    }

    #[test]
    fn a_fade_in_on_music_that_plays_is_brought_down_to_a_ceiling_lowered_after_its_last_step() {
        let lower = |sp: &FakeSpeaker, store: &MemStore, level: i64| {
            store.save_ceilings(&crate::domain::ceiling::with(&[], &sp.player().uuid, "Fake Room", Some(level))).unwrap();
        };
        // stopped: the ceiling comes just as the fade is stopped, so no step has held the volume under it
        let (sp, store) = room(10, true);
        let d = run(&sp, &store, opts(Way::In, 10, Some(30)), &|n| {
            if n == 5 {
                lower(&sp, &store, 12);
                return false;
            }
            true
        });
        assert_eq!(d.ended, Ended::Stopped, "{}", d.said);
        assert!(sp.volumes_written().iter().any(|v| *v > 12), "the fade got above the ceiling first: {:?}", sp.volumes_written());
        assert_eq!((sp.state().volume, store.note_count()), (12, 0), "{}", d.said);
        assert!(!d.trouble && d.said.contains("12") && !d.said.contains("back at"), "{}", d.said);
        // 12 is the limit it was brought down to, not where the fade got to
        assert_eq!(d.said, "The fade on Fake Room was stopped. The volume is left at 12, the volume limit of this room.");
        // failed: the speaker stops answering at the same moment
        let (sp, store) = room(10, true);
        let d = run(&sp, &store, opts(Way::In, 10, Some(30)), &|n| {
            if n == 5 {
                lower(&sp, &store, 12);
                sp.fail_next_volume_reads(1);
            }
            true
        });
        assert_eq!(d.ended, Ended::Failed, "{}", d.said);
        assert_eq!((sp.state().volume, store.note_count()), (12, 0), "{}", d.said);
        assert!(!d.trouble && d.said.contains("12"), "{}", d.said);
        assert_eq!(d.said, "The fade on Fake Room stopped because the speaker didn't answer. The volume is left at 12, the volume limit of this room.");
        // crashed: the same
        let (sp, store) = room(10, true);
        let d = run(&sp, &store, opts(Way::In, 10, Some(30)), &|n| {
            if n == 5 {
                lower(&sp, &store, 12);
                panic!("a bug in the middle of a fade");
            }
            true
        });
        assert_eq!(d.ended, Ended::Crashed, "{}", d.said);
        assert_eq!((sp.state().volume, store.note_count()), (12, 0), "{}", d.said);
        assert_eq!(d.said, "Something went wrong inside sonostune, so the fade on Fake Room stopped. The volume is left at 12, the volume limit of this room. Try again, and if it happens again, restart sonostune.");
        // a ceiling above where the fade got to changes nothing: the volume stays where the fade got to
        let (sp, store) = room(10, true);
        let d = run(&sp, &store, opts(Way::In, 10, Some(30)), &|n| {
            if n == 5 {
                lower(&sp, &store, 50);
                return false;
            }
            true
        });
        assert_eq!(d.ended, Ended::Stopped);
        assert_eq!(sp.state().volume, *sp.volumes_written().last().unwrap(), "{}", d.said);
        // a volume the person turned is left alone, ceiling or not
        let (sp, store) = room(10, true);
        let d = run(&sp, &store, opts(Way::In, 10, Some(30)), &|n| {
            if n == 5 {
                lower(&sp, &store, 12);
                sp.edit(|s| s.volume = 25);
                return false;
            }
            true
        });
        assert_eq!((d.ended, sp.state().volume), (Ended::ByHand, 25), "{}", d.said);
    }

    #[test]
    fn a_volume_that_could_not_be_brought_down_to_a_limit_is_brought_down_by_the_advice_that_was_given() {
        // a fade in on music that plays keeps no volume to go back to: the note is only there to bring it under the limit,
        // so `recover` has to do that when the write failed (stopped, failed and crashed alike)
        for (ended, crash, stop) in [(Ended::Stopped, false, true), (Ended::Failed, false, false), (Ended::Crashed, true, false)] {
            let (sp, store) = room(10, true);
            let d = run(&sp, &store, opts(Way::In, 10, Some(30)), &|n| {
                if n == 5 {
                    store.save_ceilings(&crate::domain::ceiling::with(&[], &sp.player().uuid, "Fake Room", Some(12))).unwrap();
                    sp.fail_all_writes(true);
                    assert!(!crash, "a bug in the middle of a fade");
                    return !stop;
                }
                true
            });
            assert_eq!(d.ended, ended, "{}", d.said);
            assert!(sp.state().volume > 12, "{ended:?}: the write failed, so the volume is still above the limit");
            assert!(d.trouble && d.said.contains("sonostune recover --room") && d.said.contains("not 12"), "{ended:?}: {}", d.said);
            assert_eq!(store.note_count(), 1, "{ended:?}: the note stays for the next start");
            // the advice works: recover brings it under the limit and lets the note go
            sp.clear_write_failures();
            assert!(matches!(recover::recover_locked(&sp, &store), Recovery::Done(Some(_))), "{ended:?}");
            assert_eq!((sp.state().volume, store.note_count()), (12, 0), "{ended:?}");
        }
    }

    #[test]
    fn a_ceiling_file_that_cannot_be_read_later_holds_the_fade_under_the_ceiling_seen_at_the_start() {
        // a fade in: the start ceiling (12) is under where it would go (30), and the file fails from step 2 on
        let (sp, store) = room(30, false);
        store.save_ceilings(&crate::domain::ceiling::with(&[], &sp.player().uuid, "Fake Room", Some(12))).unwrap();
        let d = run(&sp, &store, opts(Way::In, 10, Some(30)), &|n| {
            if n == 2 {
                store.fail_ceiling_loads.store(true, std::sync::atomic::Ordering::SeqCst);
            }
            true
        });
        assert_eq!((d.ended, sp.state().volume, store.note_count()), (Ended::Finished, 12, 0), "{}", d.said);
        assert!(sp.volumes_written().iter().all(|v| *v <= 12), "{:?}", sp.volumes_written());
        // a fade out from a room above its start ceiling: it starts from the ceiling, and goes back to it when the file fails at the end
        let (sp, store) = room(30, true);
        store.save_ceilings(&crate::domain::ceiling::with(&[], &sp.player().uuid, "Fake Room", Some(20))).unwrap();
        let d = run(&sp, &store, opts(Way::Out, 10, None), &|n| {
            if n == 2 {
                store.fail_ceiling_loads.store(true, std::sync::atomic::Ordering::SeqCst);
            }
            true
        });
        assert_eq!((d.ended, sp.state().volume, store.note_count()), (Ended::Finished, 20, 0), "{}", d.said);
        assert!(sp.volumes_written().iter().all(|v| *v <= 20), "{:?}", sp.volumes_written());
    }
}
