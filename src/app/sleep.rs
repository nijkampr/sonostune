//! The sleep timer: set it, cancel it, read what is left.

use std::time::Duration;

use super::fade::{self, Ended, Opts, Pace};
use super::ports::{SaidNo, Speaker, Store};
use crate::domain::fade::Way;
use crate::domain::now::clean_text;
use crate::domain::sleep;
use crate::domain::Play;
use crate::i18n::msg;
use crate::R;

/// What a person is told when the speaker answers no to the timer.
pub fn refused() -> String {
    msg!("sleep-refused")
}
/// The speaker answered no to a sleep timer. Its own type, so callers tell it
/// from other refusals without comparing text.
#[derive(Debug)]
pub struct SleepRefused;

impl std::fmt::Display for SleepRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&refused())
    }
}

impl std::error::Error for SleepRefused {}

/// What a person is told when the speaker answers no to the question.
pub fn cant_say() -> String {
    msg!("sleep-cant-say")
}

/// Start the timer (Some) or cancel it (None), and say what happened.
pub fn set(sp: &dyn Speaker, after: Option<Duration>) -> R<String> {
    sp.set_sleep_timer(after).map_err(next_step)?;
    let room = clean_text(&sp.player().room);
    Ok(match after {
        Some(d) => msg!("sleep-set", room = room, left = sleep::left(d)),
        None => msg!("sleep-off", room = room),
    })
}

/// How far the timer may be from where it should be when the fade is due (the speaker counts in whole seconds and the
/// wait is not exact) before it is taken for one that somebody changed.
const TIMER_SLACK: Duration = Duration::from_secs(90);

/// How much longer than asked a wait may take by the wall clock before the computer is taken to have slept meanwhile.
const SLEPT_SLACK: Duration = Duration::from_secs(120);

/// How a sleep timer with a fade ended, in words for the person.
#[derive(Debug)]
pub struct Faded {
    pub said: String,
    /// The volume or the music is not as it should be: `said` says what to do.
    pub trouble: bool,
    /// The wait for the fade was stopped, so nothing was faded. `said` is worded for the command line; a window says its own.
    pub stopped_waiting: bool,
}

/// A sleep timer that fades the volume down over its last `length`. The speaker's own timer is set for the whole time
/// first, so the music stops even if sonostune is closed (without the fade). Then it waits until the fade is due and
/// runs a fade out (see `fade`), which pauses the music and puts the volume back for next time.
///
/// Ways out: finished (the music is paused and the volume is back); stopped while waiting (nothing was changed on the
/// volume; the speaker's timer stays and is said); stopped, failed, turned by hand or killed during the fade (what `fade`
/// does: the volume goes back, or stays where the person put it, and a note is kept when killed); the timer was
/// cancelled or changed in the Sonos app, or the music was paused (no fade; the timer, if there is one, is theirs).
/// `log` gets the progress lines.
pub fn set_fading(sp: &dyn Speaker, store: &dyn Store, after: Duration, length: Duration, pace: &dyn Pace, log: &mut dyn FnMut(&str)) -> R<Faded> {
    let room = clean_text(&sp.player().room);
    if length >= after {
        return Err(msg!("sleep-fade-too-long", length = sleep::left(length), time = sleep::left(after)).into());
    }
    // a fixed volume ignores the fade: said before the timer is set, not after a wait of most of the time
    if sp.has_fixed_volume() == Some(true) {
        return Err(msg!("fade-volume-fixed", room = room.as_str()).into());
    }
    log(&set(sp, Some(after))?);
    log(&msg!("sleep-fade-plan", room = room.as_str(), length = sleep::left(length), start = sleep::left(after - length)));
    let said = |s: String| Ok(Faded { said: s, trouble: false, stopped_waiting: false });
    let began = std::time::SystemTime::now();
    if !pace.wait(after - length) {
        return Ok(Faded {
            said: msg!("sleep-fade-stopped-waiting", room = room.as_str(), command = format!("sonostune sleep off --room {}", super::regroup::shell_word(&room))),
            trouble: false,
            stopped_waiting: true,
        });
    }
    // a timer that no longer matches: either this computer slept while it waited (the wait is timed by a clock that stops
    // then, so it took much longer by the wall clock), or the timer was cancelled or changed in the Sonos app and is theirs.
    // No fade under it either way (a question that fails is asked of the fade itself)
    let mismatch = match sp.sleep_timer() {
        Ok(None) => Some(msg!("sleep-fade-timer-gone", room = room.as_str())),
        Ok(Some(left)) if left.abs_diff(length) > TIMER_SLACK => Some(msg!("sleep-fade-timer-changed", room = room.as_str())),
        _ => None,
    };
    if let Some(why) = mismatch {
        let overslept = pace.wall_since(began) > (after - length) + SLEPT_SLACK;
        return said(if overslept { msg!("sleep-fade-computer-slept", room = room.as_str()) } else { why });
    }
    // a speaker that is switching track says "busy": ask again before deciding nothing plays
    for _ in 0..5 {
        if !sp.now_playing().is_ok_and(|n| n.state == Play::Busy) {
            break;
        }
        pace.settle();
    }
    if sp.now_playing().is_ok_and(|n| n.state != Play::Playing) {
        return said(msg!("sleep-fade-nothing-playing", room = room.as_str()));
    }
    let o = Opts { way: Way::Out, length, to: None, only_if_playing: false };
    match fade::fade(sp, store, &o, pace, log) {
        Ok(done) => {
            let mut said = done.said;
            // the timer still stands: it stops the music when it ends, whatever became of the fade
            if done.ended != Ended::Finished {
                said = format!("{said} {}", msg!("sleep-fade-timer-still", room = room.as_str()));
            }
            Ok(Faded { said, trouble: done.trouble, stopped_waiting: false })
        }
        // nothing was changed by the fade
        Err(e) => said(msg!("sleep-fade-not-run", room = room.as_str(), why = e.to_string())),
    }
}

/// How long is left, if a timer is set.
pub fn remaining(sp: &dyn Speaker) -> R<Option<Duration>> {
    sp.sleep_timer().map_err(next_step)
}

/// What `sonostune sleep` says when it is asked.
pub fn status(sp: &dyn Speaker) -> R<String> {
    Ok(match remaining(sp)? {
        Some(d) => msg!("sleep-status", left = sleep::left(d), room = clean_text(&sp.player().room)),
        None => msg!("sleep-none"),
    })
}

/// A speaker that answered no has already said what to do; any other failure means it wasn't reached.
fn next_step(e: Box<dyn std::error::Error + Send + Sync>) -> Box<dyn std::error::Error + Send + Sync> {
    if e.downcast_ref::<SaidNo>().is_some() || e.downcast_ref::<SleepRefused>().is_some() {
        return e;
    }
    msg!("speaker-no-wifi").into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::FakeSpeaker;

    fn wifi() -> String {
        msg!("speaker-no-wifi")
    }
    fn mins(m: u64) -> Option<Duration> {
        Some(Duration::from_secs(m * 60))
    }

    #[test]
    fn a_timer_is_set_read_and_cancelled() {
        let sp = FakeSpeaker::new();
        assert_eq!(status(&sp).unwrap(), "No sleep timer is set.");
        assert_eq!(set(&sp, mins(90)).unwrap(), "sleep timer set: Fake Room stops in 1 h 30 min");
        assert_eq!(remaining(&sp).unwrap(), mins(90));
        assert_eq!(status(&sp).unwrap(), "1 h 30 min left on the sleep timer on Fake Room.");
        assert_eq!(set(&sp, None).unwrap(), "sleep timer off on Fake Room");
        assert_eq!(remaining(&sp).unwrap(), None);
        assert_eq!(sp.actions(), ["sleep 5400", "sleep off"]);
    }

    #[test]
    fn setting_again_replaces_the_timer() {
        let sp = FakeSpeaker::new();
        set(&sp, mins(30)).unwrap();
        set(&sp, mins(15)).unwrap();
        assert_eq!(remaining(&sp).unwrap(), mins(15));
    }

    #[test]
    fn a_speaker_that_refuses_keeps_what_it_had_and_says_what_to_do() {
        let sp = FakeSpeaker::new();
        set(&sp, mins(30)).unwrap();
        sp.refuse_sleep(true);
        for after in [mins(10), None] {
            let e = set(&sp, after).unwrap_err().to_string();
            assert_eq!(e, refused());
            assert!(e.contains("Sonos app"));
            assert!(set(&sp, after).unwrap_err().downcast_ref::<SleepRefused>().is_some(), "a refusal is its own type");
        }
        sp.refuse_sleep(false);
        assert_eq!(remaining(&sp).unwrap(), mins(30), "the refused calls changed nothing");
    }

    #[test]
    fn a_refused_question_has_its_own_sentence() {
        let sp = FakeSpeaker::new();
        sp.refuse_sleep(true);
        assert_eq!(remaining(&sp).unwrap_err().to_string(), cant_say());
        assert_eq!(status(&sp).unwrap_err().to_string(), cant_say());
    }

    #[test]
    fn a_speaker_that_cannot_be_reached_says_to_check_the_wifi() {
        let sp = FakeSpeaker::new();
        sp.cut_buttons(true);
        assert_eq!(set(&sp, mins(5)).unwrap_err().to_string(), wifi());
        sp.fail_reads(true);
        assert_eq!(remaining(&sp).unwrap_err().to_string(), wifi());
        assert_eq!(status(&sp).unwrap_err().to_string(), wifi());
    }

    #[test]
    fn the_room_name_is_cleaned() {
        let sp = FakeSpeaker::with_room("Kit\x1b[2Jchen");
        assert_eq!(set(&sp, mins(5)).unwrap(), "sleep timer set: Kit[2Jchen stops in 5 min");
    }

    // The sleep timer with a fade (#169). The pace's first wait is the one before the fade; the next ones are the fade's steps.
    use crate::app::fakes::MemStore;
    use crate::app::fade::Pace as FadePace;
    use crate::app::recover::{self, Recovery};
    use crate::domain::NowPlaying;
    use std::cell::{Cell, RefCell};

    struct Script<'a> {
        hook: &'a dyn Fn(usize) -> bool,
        settle_hook: &'a dyn Fn(usize),
        calls: Cell<usize>,
        settles: Cell<usize>,
        waits: RefCell<Vec<Duration>>,
        /// How long the wait took by the wall clock.
        wall: Cell<Duration>,
    }

    impl FadePace for Script<'_> {
        fn wait(&self, d: Duration) -> bool {
            self.waits.borrow_mut().push(d);
            self.calls.set(self.calls.get() + 1);
            (self.hook)(self.calls.get())
        }
        fn wall_since(&self, _: std::time::SystemTime) -> Duration {
            self.wall.get()
        }
        fn settle(&self) {
            self.settles.set(self.settles.get() + 1);
            (self.settle_hook)(self.settles.get());
        }
    }

    fn script<'a>(hook: &'a dyn Fn(usize) -> bool, settle_hook: &'a dyn Fn(usize)) -> Script<'a> {
        Script { hook, settle_hook, calls: Cell::new(0), settles: Cell::new(0), waits: RefCell::new(Vec::new()), wall: Cell::new(Duration::ZERO) }
    }

    fn quiet(_: usize) {}

    fn mins_d(m: u64) -> Duration {
        Duration::from_secs(m * 60)
    }

    fn room(volume: i64, state: Play) -> (FakeSpeaker, MemStore) {
        let sp = FakeSpeaker::new();
        sp.edit(|s| s.volume = volume);
        sp.set_now(NowPlaying { state, ..Default::default() });
        (sp, MemStore::default())
    }

    /// Ten minutes with a three minute fade. Waiting for the fade to be due is the first wait: by then the speaker's timer
    /// has run down to the length of the fade, which is what `pass` makes it say.
    fn run(sp: &FakeSpeaker, store: &MemStore, pace: &Script<'_>) -> Faded {
        set_fading(sp, store, mins_d(10), mins_d(3), pace, &mut |_| {}).unwrap()
    }

    fn pass(sp: &FakeSpeaker) {
        sp.set_sleep_timer(Some(mins_d(3))).unwrap();
    }

    #[test]
    fn a_sleep_timer_with_a_fade_fades_pauses_and_puts_the_volume_back() {
        let (sp, store) = room(30, Play::Playing);
        let hook = |n: usize| {
            if n == 1 {
                pass(&sp);
            }
            true
        };
        let pace = script(&hook, &quiet);
        let f = run(&sp, &store, &pace);
        assert!(!f.trouble, "{}", f.said);
        assert_eq!(sp.actions()[0], "sleep 600", "the speaker's own timer is set first, for the whole time");
        assert_eq!(pace.waits.borrow()[0], mins_d(7), "it waits until the last three minutes");
        assert_eq!(sp.now_playing().unwrap().state, Play::Paused);
        assert_eq!(sp.state().volume, 30, "ready for next time");
        assert!(sp.volumes_written().iter().any(|v| *v < 30), "the volume went down");
        assert_eq!(store.note_count(), 0);
        assert!(f.said.contains("30"), "{}", f.said);
    }

    #[test]
    fn a_sleep_fade_on_a_fixed_volume_is_refused_before_the_timer_is_set() {
        let (sp, store) = room(30, Play::Playing);
        sp.edit(|s| s.caps.fixed_volume = true);
        let e = set_fading(&sp, &store, mins_d(30), mins_d(5), &script(&|_| true, &quiet), &mut |_| {}).unwrap_err().to_string();
        assert!(e.contains("volume of Fake Room is fixed") && e.contains("Nothing was changed"), "{e}");
        assert!(sp.actions().is_empty() && sp.volumes_written().is_empty() && store.note_count() == 0, "no timer, no volume: {:?}", sp.actions());
        // a speaker that does not say it is fixed goes on as before
        let (sp, store) = room(30, Play::Playing);
        assert!(set_fading(&sp, &store, mins_d(30), mins_d(5), &script(&|n| n != 1, &quiet), &mut |_| {}).unwrap().stopped_waiting);
    }

    #[test]
    fn a_fade_that_is_not_shorter_than_the_timer_is_refused_before_anything_changes() {
        for length in [10, 11, 60] {
            let (sp, store) = room(30, Play::Playing);
            let e = set_fading(&sp, &store, mins_d(10), mins_d(length), &script(&|_| true, &quiet), &mut |_| {}).unwrap_err().to_string();
            assert!(e.contains("shorter than the sleep timer"), "{e}");
            assert!(sp.actions().is_empty() && sp.volumes_written().is_empty() && store.note_count() == 0);
        }
        // one minute shorter is fine
        let (sp, store) = room(30, Play::Playing);
        let hook = |n: usize| {
            if n == 1 {
                sp.set_sleep_timer(Some(mins_d(1))).unwrap();
            }
            true
        };
        let f = set_fading(&sp, &store, mins_d(10), mins_d(1), &script(&hook, &quiet), &mut |_| {}).unwrap();
        assert!(!f.trouble, "{}", f.said);
    }

    #[test]
    fn stopping_while_it_waits_changes_no_volume_and_says_the_timer_stays() {
        let (sp, store) = room(30, Play::Playing);
        let f = run(&sp, &store, &script(&|_| false, &quiet));
        assert!(sp.volumes_written().is_empty());
        assert_eq!(sp.state().volume, 30);
        assert_eq!(sp.sleep_timer().unwrap(), Some(mins_d(10)), "the timer on the speaker stays");
        assert!(f.said.contains("no fade") && f.said.contains("still stops the music") && f.said.contains("sonostune sleep off"), "{}", f.said);
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn stopping_during_the_fade_puts_the_volume_back_and_says_the_timer_stays() {
        let (sp, store) = room(30, Play::Playing);
        let hook = |n: usize| {
            if n == 1 {
                pass(&sp);
            }
            n < 4
        };
        let f = run(&sp, &store, &script(&hook, &quiet));
        assert!(!f.trouble, "{}", f.said);
        assert_eq!(sp.state().volume, 30);
        assert_eq!(store.note_count(), 0);
        assert!(f.said.contains("still set"), "{}", f.said);
    }

    #[test]
    fn a_volume_turned_by_hand_during_the_fade_is_left_alone() {
        let (sp, store) = room(30, Play::Playing);
        let hook = |n: usize| {
            if n == 1 {
                pass(&sp);
            }
            if n == 4 {
                sp.edit(|s| s.volume = 11);
            }
            true
        };
        let f = run(&sp, &store, &script(&hook, &quiet));
        assert_eq!(sp.state().volume, 11, "not put back to 30");
        assert!(f.said.contains("changed while it faded") && f.said.contains("still set"), "{}", f.said);
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_timer_cancelled_or_changed_in_the_sonos_app_means_no_fade() {
        // cancelled
        let (sp, store) = room(30, Play::Playing);
        let hook = |n: usize| {
            if n == 1 {
                sp.set_sleep_timer(None).unwrap();
            }
            true
        };
        let f = run(&sp, &store, &script(&hook, &quiet));
        assert!(f.said.contains("was cancelled"), "{}", f.said);
        assert!(sp.volumes_written().is_empty());
        assert_eq!(sp.now_playing().unwrap().state, Play::Playing, "the music is not paused by us");
        // made longer
        let (sp, store) = room(30, Play::Playing);
        let hook = |n: usize| {
            if n == 1 {
                sp.set_sleep_timer(Some(mins_d(60))).unwrap();
            }
            true
        };
        let f = run(&sp, &store, &script(&hook, &quiet));
        assert!(f.said.contains("was changed") && !f.trouble, "{}", f.said);
        assert!(sp.volumes_written().is_empty());
        assert_eq!(sp.sleep_timer().unwrap(), Some(mins_d(60)), "their timer is left as they made it");
    }

    #[test]
    fn a_computer_that_slept_while_it_waited_says_so_and_does_not_blame_the_sonos_app() {
        for timer in [None, Some(mins_d(1))] {
            let (sp, store) = room(30, Play::Playing);
            let hook = |n: usize| {
                if n == 1 {
                    sp.set_sleep_timer(timer).unwrap();
                }
                true
            };
            let pace = script(&hook, &quiet);
            // the wait of 7 minutes took 3 hours by the wall clock
            pace.wall.set(Duration::from_secs(3 * 3600));
            let f = run(&sp, &store, &pace);
            assert!(f.said.contains("went to sleep") && !f.said.contains("Sonos app"), "{}", f.said);
            assert!(!f.trouble && sp.volumes_written().is_empty());
        }
        // a wait that took about as long as asked is not that: the timer really was changed
        let (sp, store) = room(30, Play::Playing);
        let hook = |n: usize| {
            if n == 1 {
                sp.set_sleep_timer(None).unwrap();
            }
            true
        };
        let pace = script(&hook, &quiet);
        pace.wall.set(mins_d(7) + Duration::from_secs(30));
        assert!(run(&sp, &store, &pace).said.contains("was cancelled"));
    }

    #[test]
    fn music_paused_before_the_fade_means_no_fade_and_the_timer_stays() {
        let (sp, store) = room(30, Play::Playing);
        let hook = |n: usize| {
            if n == 1 {
                pass(&sp);
                sp.set_now(NowPlaying { state: Play::Paused, ..Default::default() });
            }
            true
        };
        let f = run(&sp, &store, &script(&hook, &quiet));
        assert!(f.said.contains("Nothing is playing") && f.said.contains("still set"), "{}", f.said);
        assert!(sp.volumes_written().is_empty());
    }

    #[test]
    fn a_busy_speaker_at_the_start_is_asked_again_and_counts_as_playing() {
        let (sp, store) = room(30, Play::Playing);
        let hook = |n: usize| {
            if n == 1 {
                pass(&sp);
                sp.set_now(NowPlaying { state: Play::Busy, ..Default::default() });
            }
            true
        };
        // the speaker is busy for the first two looks, then says playing
        let settle = |n: usize| {
            if n == 2 {
                sp.set_now(NowPlaying { state: Play::Playing, ..Default::default() });
            }
        };
        let pace = script(&hook, &settle);
        let f = run(&sp, &store, &pace);
        assert!(!f.trouble, "{}", f.said);
        assert!(pace.settles.get() >= 2);
        assert_eq!((sp.state().volume, sp.now_playing().unwrap().state), (30, Play::Paused), "the fade ran");
        // a speaker that stays busy is not taken for one that plays: no fade, and nothing changed
        let (sp, store) = room(30, Play::Playing);
        let hook = |n: usize| {
            if n == 1 {
                pass(&sp);
                sp.set_now(NowPlaying { state: Play::Busy, ..Default::default() });
            }
            true
        };
        let pace = script(&hook, &quiet);
        let f = run(&sp, &store, &pace);
        assert_eq!(pace.settles.get(), 5, "asked a few times, then gave up");
        assert!(f.said.contains("Nothing is playing"), "{}", f.said);
        assert!(sp.volumes_written().is_empty());
    }

    #[test]
    fn a_speaker_that_fails_during_the_fade_gets_the_volume_back() {
        let (sp, store) = room(30, Play::Playing);
        let hook = |n: usize| {
            if n == 1 {
                pass(&sp);
            }
            if n == 4 {
                sp.fail_next_volume_reads(1);
            }
            true
        };
        let f = run(&sp, &store, &script(&hook, &quiet));
        assert!(!f.trouble, "{}", f.said);
        assert_eq!(sp.state().volume, 30);
        assert!(f.said.contains("didn't answer") && f.said.contains("still set"), "{}", f.said);
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_kill_in_the_middle_leaves_a_note_that_the_next_start_puts_right() {
        let (sp, store) = room(30, Play::Playing);
        // the speaker stops answering writes in the middle, as it does when the program is gone
        let hook = |n: usize| {
            if n == 1 {
                pass(&sp);
            }
            if n == 4 {
                sp.fail_all_writes(true);
            }
            true
        };
        let f = run(&sp, &store, &script(&hook, &quiet));
        assert!(f.trouble, "{}", f.said);
        assert_eq!(store.note_count(), 1, "the note stays");
        sp.clear_write_failures();
        assert!(matches!(recover::recover_locked(&sp, &store), Recovery::Done(Some(_))));
        assert_eq!((sp.state().volume, store.note_count()), (30, 0));
    }

    #[test]
    fn another_sonostune_holding_the_room_means_no_fade_and_the_timer_still_stops_the_music() {
        let (sp, store) = room(30, Play::Playing);
        store.foreign.lock().unwrap().push(sp.player().uuid.clone()); // another sonostune holds the room and never makes room
        let hook = |n: usize| {
            if n == 1 {
                pass(&sp);
            }
            true
        };
        let f = run(&sp, &store, &script(&hook, &quiet));
        assert!(f.said.contains("did not start") && f.said.contains("still stops the music") && f.said.contains("Another sonostune"), "{}", f.said);
        assert!(sp.volumes_written().is_empty());
    }

    #[test]
    fn the_fade_stays_under_the_ceiling_of_the_room() {
        let (sp, store) = room(30, Play::Playing);
        store.save_ceilings(&crate::domain::ceiling::with(&[], &sp.player().uuid, "Fake Room", Some(20))).unwrap();
        let hook = |n: usize| {
            if n == 1 {
                pass(&sp);
            }
            true
        };
        let f = run(&sp, &store, &script(&hook, &quiet));
        assert!(!f.trouble, "{}", f.said);
        assert!(sp.volumes_written().iter().all(|v| *v <= 20), "{:?}", sp.volumes_written());
        assert_eq!(sp.state().volume, 20, "gives back no more than the ceiling");
    }

    #[test]
    fn a_timer_the_speaker_refuses_stops_everything_before_a_wait() {
        let (sp, store) = room(30, Play::Playing);
        sp.refuse_sleep(true);
        let pace = script(&|_| true, &quiet);
        let e = set_fading(&sp, &store, mins_d(10), mins_d(3), &pace, &mut |_| {}).unwrap_err();
        assert!(e.downcast_ref::<SleepRefused>().is_some());
        assert_eq!(pace.calls.get(), 0);
    }

}
