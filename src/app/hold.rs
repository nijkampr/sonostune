//! A profile for a while, then back. The sound before is remembered (the settings the profile changes), the
//! profile is switched on, and when the time is up, or the person ends it, only what is still as the profile
//! left it is put back: a setting changed by hand in between stays theirs.
//!
//! It is the automatic profiles' own machinery with one rule that always fits and an end time: the same note
//! before the first write (so a killed run is put back at the next start by `recover`), the same volume
//! ceiling, the same put back on every way out. It takes the room's lock, so it never runs beside the
//! automatic profiles, a measurement or another hold for the same room. It needs sonostune to keep running.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::auto::{Auto, Wake, FAST};
use super::ceiling;
use super::live::Clock;
use super::ports::{Speaker, Store};
use super::recover::{self, Recovery, Told};
use crate::domain::note::Note;
use crate::domain::sleep;
use crate::i18n::msg;
use crate::R;

/// How often the note's time is brought up to date while a hold runs. A note older than `STALE_AFTER` is not put back
/// at the next start, and a hold can run longer than that before it is killed.
const REFRESH_NOTE: Duration = Duration::from_secs(30 * 60);

/// Give the room's note the time of now, so a run that is killed late still finds it fresh. A note that is gone or can't
/// be read or written is left as it is: it is the put-back's business, not the wait's.
fn refresh_note(env: &Env) {
    let uuid = &env.sp.player().uuid;
    if let Ok(Some(note)) = env.store.load_note(uuid) {
        let _ = env.store.save_note(&Note { since: recover::unix_now(), ..note });
    }
}

/// What a hold waits on, besides the clock.
pub struct Env<'a> {
    pub sp: &'a dyn Speaker,
    pub store: &'a dyn Store,
    pub clock: &'a dyn Clock,
    /// Set to end the hold now (the button, Ctrl-C).
    pub stop: &'a AtomicBool,
    /// How often to look at `stop` and the clock.
    pub tick: Duration,
    /// Kept up to date with whether the sound is changed by us, so the window can say it is putting it back.
    pub switched: Option<&'a AtomicBool>,
}

/// How a hold that ran ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    TimeUp,
    Stopped,
}

/// Waits by sleeping: nothing else wakes a hold.
pub struct Nap;

impl Wake for Nap {
    fn wait(&mut self, max: Duration) -> bool {
        std::thread::sleep(max);
        false
    }
}

/// Switch to `profile`, wait `length`, put the sound back. The caller holds the room's lock. Whatever way it
/// ends, including a bug that panics, what is still as the profile left it is put back, and the person is told.
pub fn run(env: &Env, profile: &str, length: Duration, wake: &mut dyn Wake, say: &mut dyn FnMut(Told)) -> R<End> {
    let mut auto = Auto::default();
    let res = catch_unwind(AssertUnwindSafe(|| watch(env, &mut auto, profile, length, wake, say)));
    let res = res.unwrap_or_else(|_| Err(msg!("hold-internal-error").into()));
    let had = auto.switched();
    let back = auto.finish(env.sp, env.store);
    if let Some(s) = env.switched {
        s.store(false, Ordering::SeqCst);
    }
    if had {
        let head = match &res {
            Ok(End::TimeUp) => Some(msg!("hold-time-up")),
            Ok(End::Stopped) => Some(msg!("hold-stopped")),
            Err(_) => None,
        };
        // a sound that is not back says why, and what to do: that is the speaker's problem, not news
        let line = match back {
            Some(why) if auto.left_over() => Told::Stuck(why),
            _ => Told::News(msg!("hold-back", profile = profile)),
        };
        say(match head {
            Some(h) => match line {
                Told::News(t) => Told::News(format!("{h} {t}")),
                Told::Stuck(t) => Told::Stuck(format!("{h} {t}")),
            },
            None => line,
        });
    }
    res
}

fn watch(env: &Env, auto: &mut Auto, profile: &str, length: Duration, wake: &mut dyn Wake, say: &mut dyn FnMut(Told)) -> R<End> {
    // a note from a run that died comes first: nothing new is switched on top of it
    match recover::recover_locked(env.sp, env.store) {
        Recovery::Nothing | Recovery::Done(None) => {}
        Recovery::Done(Some(m)) => say(Told::News(m)),
        Recovery::Pending(m) => return Err(m.into()),
    }
    let extra = auto.hold_profile(env.sp, env.store, profile)?;
    if let Some(s) = env.switched {
        s.store(auto.switched(), Ordering::SeqCst);
    }
    let on = msg!("hold-on", profile = profile, left = sleep::left(length));
    say(Told::News(match extra {
        Some(e) => format!("{on} {e}"),
        None => on,
    }));
    let end = env.clock.now() + length;
    // the volume ceilings keep holding while the profile is on
    let mut guard = ceiling::Guard::default();
    let mut looked: Option<Duration> = None;
    let mut refreshed = env.clock.now();
    loop {
        if env.stop.load(Ordering::SeqCst) {
            return Ok(End::Stopped);
        }
        let now = env.clock.now();
        if now >= end {
            return Ok(End::TimeUp);
        }
        if now.saturating_sub(refreshed) >= REFRESH_NOTE {
            refreshed = now;
            refresh_note(env);
        }
        if looked.is_none_or(|t| now.saturating_sub(t) >= wake.every(FAST)) {
            looked = Some(now);
            for m in guard.look(env.sp, env.store, None) {
                say(Told::News(m));
            }
        }
        wake.wait(env.tick);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeClock, FakeSpeaker, FakeWake, MemStore};
    use crate::app::recover::Looked;
    use crate::domain::ceiling::Ceiling;
    use crate::domain::{Setting, Value};

    const TWO_HOURS: Duration = Duration::from_secs(2 * 3600);

    /// A wake that lets a test act between two looks: the number of the look and the fake clock's way on.
    struct Probe<'a> {
        inner: FakeWake,
        looks: usize,
        act: Box<dyn FnMut(usize) + 'a>,
    }

    impl Wake for Probe<'_> {
        fn wait(&mut self, max: Duration) -> bool {
            self.looks += 1;
            (self.act)(self.looks);
            self.inner.wait(max)
        }
    }

    struct Rig {
        sp: FakeSpeaker,
        store: MemStore,
        clock: FakeClock,
        stop: AtomicBool,
    }

    impl Rig {
        fn new() -> Rig {
            Rig { sp: FakeSpeaker::new(), store: MemStore::default(), clock: FakeClock::default(), stop: AtomicBool::new(false) }
        }

        fn hold<'a>(&self, profile: &str, length: Duration, act: impl FnMut(usize) + 'a) -> (R<End>, Vec<Told>) {
            let env = Env { sp: &self.sp, store: &self.store, clock: &self.clock, stop: &self.stop, tick: Duration::from_millis(250), switched: None };
            let mut wake = Probe { inner: FakeWake::advancing(&self.clock, Duration::from_secs(60)), looks: 0, act: Box::new(act) };
            let mut said = Vec::new();
            let res = run(&env, profile, length, &mut wake, &mut |t| said.push(t));
            (res, said)
        }

        fn before(&self) -> (i64, bool) {
            (self.sp.state().sub, self.sp.state().night)
        }
    }

    fn texts(said: &[Told]) -> String {
        said.iter().map(|t| t.text()).collect::<Vec<_>>().join(" | ")
    }

    #[test]
    fn time_up_switches_for_the_whole_time_and_puts_the_sound_back() {
        let rig = Rig::new();
        let was = rig.before();
        assert_eq!(was, (4, false));
        let mut during = Vec::new();
        let (res, said) = rig.hold("late", TWO_HOURS, |look| {
            if look == 5 || look == 119 {
                during.push((rig.before(), rig.store.note_count()));
            }
        });
        assert_eq!(res.unwrap(), End::TimeUp);
        assert_eq!(during, [((0, true), 1), ((0, true), 1)], "late is on for the whole time, with a note kept");
        assert_eq!(rig.before(), was);
        assert_eq!(rig.store.note_count(), 0, "nothing left to put back, so no note");
        let all = texts(&said);
        assert!(all.contains("'late' is on for 2 h") && all.contains("Time is up.") && all.contains("The sound from before 'late' is back"), "{all}");
        assert!(said.iter().all(|t| matches!(t, Told::News(_))));
        assert!(rig.clock.now() >= TWO_HOURS);
    }

    #[test]
    fn a_hold_of_a_built_in_name_uses_your_own_version_in_any_capitals() {
        for name in ["late", "Late", "LATE"] {
            let rig = Rig::new();
            rig.store.save_profile("late", &vec![(Setting::Sub, Value::Level(7)), (Setting::Night, Value::On(false))]).unwrap();
            let mut during = Vec::new();
            let (res, _) = rig.hold(name, TWO_HOURS, |look| {
                if look == 5 {
                    during.push(rig.before());
                }
            });
            assert_eq!(res.unwrap(), End::TimeUp, "{name}");
            assert_eq!(during, [(7, false)], "{name}: your own sound, not the built-in (0, true)");
            assert_eq!(rig.before(), (4, false), "{name}: the sound from before is back");
        }
    }

    #[test]
    fn a_long_hold_keeps_the_time_on_its_note_fresh_so_a_late_kill_is_still_put_back() {
        use crate::domain::note::{Note, STALE_AFTER};
        let rig = Rig::new();
        let age = |rig: &Rig| rig.store.load_note(&rig.sp.player().uuid).unwrap().expect("a note").age(recover::unix_now()).unwrap();
        let mut ages = Vec::new();
        let (res, _) = rig.hold("late", Duration::from_secs(12 * 3600), |look| {
            if look == 2 {
                // as if it had been written almost a day ago
                let note = rig.store.load_note(&rig.sp.player().uuid).unwrap().unwrap();
                rig.store.save_note(&Note { since: recover::unix_now() - (STALE_AFTER - 600), ..note }).unwrap();
            }
            // 8 minutes after that: not time yet; 100 minutes: refreshed
            if look == 10 || look == 100 {
                ages.push(age(&rig));
            }
        });
        assert_eq!(res.unwrap(), End::TimeUp);
        assert!(ages[0] > STALE_AFTER - 700, "{ages:?}: not rewritten at every look");
        assert!(ages[1] < 60, "{ages:?}: the time on the note is now");
    }

    #[test]
    fn a_setting_changed_by_hand_stays_theirs() {
        let rig = Rig::new();
        let (res, _) = rig.hold("late", TWO_HOURS, |look| {
            if look == 10 {
                rig.sp.edit(|s| s.sub = -3);
            }
        });
        assert_eq!(res.unwrap(), End::TimeUp);
        assert_eq!(rig.sp.state().sub, -3, "the sub was turned down by hand");
        assert!(!rig.sp.state().night, "what was still the profile's came back");
        assert_eq!(rig.sp.values_written(Setting::Sub).last(), Some(&Value::Level(0)), "the sub was not written at the end");
    }

    #[test]
    fn ending_it_now_puts_the_sound_back_at_once() {
        let rig = Rig::new();
        let (res, said) = rig.hold("late", TWO_HOURS, |look| {
            if look == 3 {
                rig.stop.store(true, Ordering::SeqCst);
            }
        });
        assert_eq!(res.unwrap(), End::Stopped);
        assert_eq!(rig.before(), (4, false));
        assert!(rig.clock.now() < Duration::from_secs(600), "it did not wait for the time");
        assert_eq!(rig.store.note_count(), 0);
        assert!(texts(&said).contains("Stopped. The sound from before 'late' is back"), "{}", texts(&said));
    }

    #[test]
    fn a_stop_before_the_first_look_still_switches_and_puts_back() {
        let rig = Rig::new();
        rig.stop.store(true, Ordering::SeqCst);
        let (res, _) = rig.hold("late", TWO_HOURS, |_| {});
        assert_eq!(res.unwrap(), End::Stopped);
        assert_eq!(rig.before(), (4, false));
    }

    #[test]
    fn a_profile_the_speaker_does_not_take_changes_nothing_and_says_what_to_do() {
        let rig = Rig::new();
        rig.sp.fail_all_writes(true);
        let (res, said) = rig.hold("late", TWO_HOURS, |_| panic!("it must not start waiting"));
        let e = res.unwrap_err().to_string();
        assert!(e.contains("Couldn't switch to 'late'") && e.contains("Wi-Fi"), "{e}");
        assert!(said.is_empty(), "nothing was on, so nothing is said about putting back");
        assert_eq!(rig.before(), (4, false));
        assert_eq!(rig.store.note_count(), 0, "no note is left for a switch that never happened");
        // a profile that is not there is the same: nothing changes, and it says so
        rig.sp.fail_all_writes(false);
        let (res, _) = rig.hold("nope", TWO_HOURS, |_| {});
        assert!(res.unwrap_err().to_string().contains("nope"));
        assert!(rig.sp.writes().is_empty());
    }

    #[test]
    fn a_profile_that_sets_nothing_is_refused_before_anything_is_written_or_kept() {
        let rig = Rig::new();
        // an earlier change left an undo step
        let step = vec![(Setting::Sub, Value::Level(9))];
        rig.store.save_undo(&rig.sp.player().uuid, &step).unwrap();
        rig.store.save_profile("loud", &vec![(Setting::Volume, Value::Level(80)), (Setting::Light, Value::On(true)), (Setting::Lock, Value::On(true))]).unwrap();
        let (res, said) = rig.hold("loud", TWO_HOURS, |_| panic!("it must not start waiting"));
        let e = res.unwrap_err().to_string();
        assert!(e.contains("Can't switch to 'loud'") && e.contains("holds nothing that is used any more") && e.contains("Save the profile again"), "{e}");
        assert!(said.is_empty(), "nothing was on: {}", texts(&said));
        assert!(rig.sp.writes().is_empty());
        assert_eq!(rig.store.load_undo(&rig.sp.player().uuid).unwrap(), Some(step), "the undo step stays");
        assert_eq!((rig.store.note_count(), rig.before()), (0, (4, false)));
        // the same when this speaker has none of the settings in it
        rig.sp.edit(|s| s.caps.sub = false);
        rig.store.save_profile("bass", &vec![(Setting::Sub, Value::Level(2))]).unwrap();
        let (res, said) = rig.hold("bass", TWO_HOURS, |_| panic!("it must not start waiting"));
        let e = res.unwrap_err().to_string();
        assert!(e.contains("Can't switch to 'bass'") && e.contains("none of the settings"), "{e}");
        assert!(said.is_empty() && rig.sp.writes().is_empty() && rig.store.note_count() == 0);
    }

    #[test]
    fn a_bug_in_the_wait_still_puts_the_sound_back() {
        let rig = Rig::new();
        let (res, said) = rig.hold("late", TWO_HOURS, |look| {
            if look == 4 {
                panic!("a bug");
            }
        });
        assert!(res.unwrap_err().to_string().contains("internal error"));
        assert_eq!(rig.before(), (4, false), "put back after the panic");
        assert!(texts(&said).contains("The sound from before 'late' is back"));
        assert_eq!(rig.store.note_count(), 0);
    }

    #[test]
    fn a_speaker_that_cannot_be_reached_at_the_end_keeps_a_note_and_the_next_start_puts_it_back() {
        let rig = Rig::new();
        let (res, said) = rig.hold("late", Duration::from_secs(600), |look| {
            if look == 5 {
                rig.sp.fail_reads(true);
            }
        });
        assert_eq!(res.unwrap(), End::TimeUp);
        assert!(said.iter().any(|t| matches!(t, Told::Stuck(_))), "a sound that is not back is a problem: {}", texts(&said));
        assert_eq!(rig.store.note_count(), 1, "the note stays");
        rig.sp.fail_reads(false);
        assert_eq!(rig.before(), (0, true), "still on the profile");
        let Looked::Said(m) = recover::recover(&rig.sp, &rig.store) else { panic!("the note was not used") };
        assert!(m.contains("Put back"), "{m}");
        assert_eq!(rig.before(), (4, false));
        assert_eq!(rig.store.note_count(), 0);
    }

    #[test]
    fn a_killed_run_leaves_a_note_that_puts_back_only_what_is_still_ours() {
        let rig = Rig::new();
        let mut auto = Auto::default();
        auto.hold_profile(&rig.sp, &rig.store, "late").unwrap();
        assert_eq!(rig.store.note_count(), 1, "the note comes with the first write");
        // killed: nothing runs any more, not even a drop
        std::mem::forget(auto);
        rig.sp.edit(|s| s.sub = 6);
        let Looked::Said(m) = recover::recover(&rig.sp, &rig.store) else { panic!("the note was not used") };
        assert!(m.contains("Left alone"), "{m}");
        assert_eq!(rig.before(), (6, false), "the sub is theirs, the night sound is back");
        assert_eq!(rig.store.note_count(), 0);
    }

    #[test]
    fn an_old_note_is_dealt_with_before_a_new_hold_and_one_that_cannot_be_blocks_it() {
        let rig = Rig::new();
        let mut auto = Auto::default();
        auto.hold_profile(&rig.sp, &rig.store, "late").unwrap();
        std::mem::forget(auto);
        // the speaker can't be read: nothing new on top of the old note
        rig.sp.fail_reads(true);
        let (res, _) = rig.hold("film", TWO_HOURS, |_| panic!("must not wait"));
        assert!(res.is_err());
        assert_eq!(rig.store.note_count(), 1);
        // readable again: the old one is put back first, then the hold runs
        rig.sp.fail_reads(false);
        let (res, said) = rig.hold("film", Duration::from_secs(300), |_| {});
        assert_eq!(res.unwrap(), End::TimeUp);
        assert!(texts(&said).contains("Last time"), "{}", texts(&said));
        assert_eq!(rig.before(), (4, false));
    }

    #[test]
    fn a_profile_with_an_old_volume_keeps_the_volume_and_the_ceiling_still_holds_while_it_is_on() {
        let rig = Rig::new();
        rig.sp.edit(|s| s.volume = 20);
        rig.store.save_ceilings(&[Ceiling { uuid: rig.sp.player().uuid.clone(), room: "Fake Room".into(), level: 30 }]).unwrap();
        rig.store.save_profile("loud", &vec![(Setting::Volume, Value::Level(80)), (Setting::Sub, Value::Level(1))]).unwrap();
        let mut seen = Vec::new();
        let (res, _) = rig.hold("loud", TWO_HOURS, |look| {
            if look == 3 {
                seen.push(rig.sp.state().volume);
                rig.sp.edit(|s| s.volume = 90); // the remote
            }
            if look == 6 {
                seen.push(rig.sp.state().volume);
            }
        });
        assert_eq!(res.unwrap(), End::TimeUp);
        assert_eq!(seen, [20, 30], "the profile's 80 was never written, and a louder remote was pulled down");
        assert!(rig.sp.values_written(Setting::Volume).iter().all(|v| *v == Value::Level(30)), "only the ceiling wrote a volume, not the profile and not the put-back");
        assert_eq!(rig.sp.state().sub, 4, "the rest came back");
    }

    /// The thread says it is done a moment before it is gone: look for a little while.
    fn done_soon(h: &crate::app::auto::Handle) -> bool {
        (0..200).any(|_| h.is_done() || {
            std::thread::sleep(Duration::from_millis(10));
            false
        })
    }

    #[test]
    fn a_room_in_use_by_another_run_is_not_touched() {
        use std::sync::Arc;
        let sp = Arc::new(FakeSpeaker::new());
        let store = Arc::new(MemStore::default());
        store.foreign.lock().unwrap().push(sp.player().uuid.clone());
        let (tx, rx) = std::sync::mpsc::channel();
        let h = crate::app::auto::Handle::start_hold(sp.clone(), store.clone(), "late".into(), TWO_HOURS, Box::new(move |t| {
            let _ = tx.send(t);
        }), None);
        let told = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(told.text().contains("already looking after"), "{}", told.text());
        h.finish_within(Duration::from_secs(5));
        assert!(h.refused());
        assert!(done_soon(&h));
        assert!(sp.writes().is_empty());
    }

    #[test]
    fn the_window_s_handle_holds_the_lock_and_ending_it_puts_the_sound_back() {
        use std::sync::Arc;
        let sp = Arc::new(FakeSpeaker::new());
        let store = Arc::new(MemStore::default());
        let (tx, rx) = std::sync::mpsc::channel();
        let h = crate::app::auto::Handle::start_hold(sp.clone(), store.clone(), "late".into(), TWO_HOURS, Box::new(move |t| {
            let _ = tx.send(t);
        }), None);
        assert!(rx.recv_timeout(Duration::from_secs(5)).unwrap().text().contains("is on for 2 h"));
        assert!(h.switched());
        assert!(matches!(store.lock_auto(&sp.player().uuid).unwrap(), crate::app::ports::LockOutcome::HeldHere), "the room is locked while it runs");
        assert_eq!((sp.state().sub, sp.state().night), (0, true));
        h.stop();
        h.finish_within(Duration::from_secs(10));
        assert!(done_soon(&h) && !h.switched());
        assert_eq!((sp.state().sub, sp.state().night), (4, false));
        assert!(matches!(store.lock_auto(&sp.player().uuid).unwrap(), crate::app::ports::LockOutcome::Got(_)), "the lock went with it");
    }

    #[test]
    fn dropping_the_handle_is_the_window_closing_and_puts_the_sound_back() {
        use std::sync::Arc;
        let sp = Arc::new(FakeSpeaker::new());
        let store = Arc::new(MemStore::default());
        let (tx, rx) = std::sync::mpsc::channel();
        let h = crate::app::auto::Handle::start_hold(sp.clone(), store.clone(), "late".into(), TWO_HOURS, Box::new(move |t| {
            let _ = tx.send(t);
        }), None);
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        drop(h);
        assert_eq!((sp.state().sub, sp.state().night), (4, false));
        assert_eq!(store.note_count(), 0);
    }
}
