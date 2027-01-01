//! Profiles by the clock with the app closed (#88). On a phone the system wakes us at the time a clock rule
//! starts or ends (an alarm), and a short job asks this module to make the speaker match the rules at that
//! minute. Nothing here runs a loop: each call looks, acts once and ends, and the note kept for every switch
//! (the same one automatic profiles keep, app/auto.rs) is what carries the "before" sound from the start of a
//! rule to its end, and what puts it back if the phone is killed in between.
//!
//! Only clock rules take part (domain/clock.rs). A rule that listens to the TV or to music needs the window, or a
//! computer running `sonostune auto`. This works while the phone can reach the speaker, so at home.
//!
//! A rule that could not run (the speaker was out of reach, or another sonostune had the room) is kept as a miss.
//! It is never applied late by itself: the window lists the misses and the person applies one now, or skips it.

use std::sync::{Arc, OnceLock};

use super::auto::Auto;
use super::ports::{LockOutcome, Speaker, Store};
use super::recover::{self, Recovery};
use crate::domain::auto::Rule;
use crate::domain::clock::{self, ClockFile, Held, Miss, Why};
use crate::domain::note::STALE_AFTER;
use crate::i18n::msg;

/// What one look at the clock rules came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// No clock rule is in charge and nothing of ours is on the speaker, or the rule in charge is on already.
    Nothing,
    /// The profile of the rule in charge is on.
    Switched(String),
    /// A rule ended, and the sound from before is back (except what the person changed since).
    PutBack(String),
    /// The speaker could not be reached. A rule that was due is kept as a miss.
    Away(String),
    /// Another sonostune had the room. A rule that was due is kept as a miss.
    Busy(String),
    /// A miss that is past: its time is over, so nothing was applied.
    Past,
    /// Something went wrong that the person can act on.
    Problem(String),
}

impl Outcome {
    /// One word for the phone's side to tell the cases apart.
    pub fn word(&self) -> &'static str {
        match self {
            Outcome::Nothing => "nothing",
            Outcome::Switched(_) => "switched",
            Outcome::PutBack(_) => "put_back",
            Outcome::Away(_) => "away",
            Outcome::Busy(_) => "busy",
            Outcome::Past => "past",
            Outcome::Problem(_) => "problem",
        }
    }

    /// What to tell the person.
    pub fn message(&self) -> String {
        match self {
            Outcome::Nothing => msg!("clock-nothing"),
            Outcome::Past => msg!("clock-past"),
            Outcome::Switched(m) | Outcome::PutBack(m) | Outcome::Away(m) | Outcome::Busy(m) | Outcome::Problem(m) => m.clone(),
        }
    }
}

/// Put a miss on the list. Says so when the list can't be kept: a miss nobody can read is a rule that went missing.
fn record(store: &dyn Store, file: &mut ClockFile, rule: &Rule, minute: u16, now: u64, why: Why, end: bool) -> Option<String> {
    file.miss(Miss { at: now, minute, rule: rule.clone(), why, end });
    file.forget_old(now);
    store.save_clock(file).err().map(|e| msg!("clock-cant-keep", why = e.to_string()))
}

fn said(first: String, then: Option<String>) -> String {
    match then {
        Some(t) => format!("{first} {t}"),
        None => first,
    }
}

/// Make the speaker match the clock rules at `minute` (minutes after midnight, local time), once.
///
/// * A clock rule is in charge: its profile goes on. If another clock rule's profile is on, the sound from before
///   the first of them is still what comes back. If the same one is on already, nothing is written (a setting the
///   person changed since stays theirs).
/// * No rule is in charge, and something of ours is on the speaker (a profile we hold, or a note a killed job left):
///   the sound is put back, except what the person changed.
/// * The room's lock is taken first. Another sonostune holding it, or a speaker out of reach, is a miss: a rule that
///   was due is kept to be offered, and a profile that could not be put back is kept so the phone tries again.
pub fn apply_due(sp: &dyn Speaker, store: &dyn Store, minute: u16, now: u64) -> Outcome {
    go(sp, store, minute, now, false)
}

/// Put back the profile a clock rule holds when that rule's time is over (or the rule was taken out), and nothing else:
/// a rule that is in charge now is not started. For the window, which does this when it opens or when a rule is removed.
pub fn put_back_if_over(sp: &dyn Speaker, store: &dyn Store, minute: u16, now: u64) -> Outcome {
    go(sp, store, minute, now, true)
}

fn go(sp: &dyn Speaker, store: &dyn Store, minute: u16, now: u64, ending_only: bool) -> Outcome {
    let rules = match store.load_auto() {
        Ok(f) => f.rules,
        Err(e) => return Outcome::Problem(e.to_string()),
    };
    let mut file = match store.load_clock() {
        Ok(f) => f,
        Err(e) => return Outcome::Problem(msg!("clock-cant-read", why = e.to_string())),
    };
    let uuid = sp.player().uuid.clone();
    let held = file.holding.clone().filter(|h| h.room == uuid);
    let over = held.as_ref().is_some_and(|h| !in_charge(&rules, &h.rule, minute));
    if ending_only && !over {
        return Outcome::Nothing;
    }
    let due = if ending_only { None } else { clock::due(&rules, minute).cloned() };
    // a note a killed job left (switched, killed before the clock file was kept) is ours to put back too
    let has_note = !matches!(store.load_note(&uuid), Ok(None));
    if due.is_none() && held.is_none() && !has_note {
        return Outcome::Nothing;
    }
    // what a failure is kept as: the start of a rule that was due, and the end of a profile we hold that is over
    // (the end is kept once, with the time it was first noticed: the retries count from then)
    let keep = |file: &mut ClockFile, why: Why| {
        let start = due.as_ref().and_then(|rule| record(store, file, rule, minute, now, why, false));
        let end = held.as_ref().filter(|_| over).and_then(|h| record(store, file, &h.rule, minute, now, why, true));
        start.or(end)
    };
    let _lock = match store.lock_auto(&uuid) {
        Ok(LockOutcome::Got(lock)) => lock,
        Ok(_) => {
            let warn = keep(&mut file, Why::Busy);
            return Outcome::Busy(said(msg!("clock-busy"), warn));
        }
        Err(e) => {
            // kept, so the phone's retries have a start and an end
            let warn = keep(&mut file, Why::Busy);
            return Outcome::Problem(said(e.to_string(), warn));
        }
    };
    let Ok(seen) = sp.read() else {
        let warn = keep(&mut file, Why::Away);
        return Outcome::Away(said(msg!("clock-away"), warn));
    };
    // read again under the lock: what was there a moment ago may be gone
    let note = store.load_note(&uuid);
    match due {
        Some(rule) => {
            let fresh = |n: &crate::domain::note::Note| n.age(now).is_ok_and(|a| a <= STALE_AFTER);
            // a rule that changes nothing here has no note, and was said once when it started: it is not applied again
            let nothing = super::auto::changes_nothing(&rule, &seen, store);
            if held.as_ref().is_some_and(|h| h.rule == rule) && (nothing || matches!(&note, Ok(Some(n)) if fresh(n))) {
                // still the same rule: nothing is written to the speaker, but its end is worked out again, so a day
                // whose end was missed cannot leave the old end behind for the retries to count from
                let until = clock::ends_at(&rule, minute, now);
                if file.holding.as_ref().is_some_and(|h| h.until != until) {
                    file.holding = Some(Held { room: uuid, rule, until });
                    if let Err(e) = store.save_clock(&file) {
                        return Outcome::Problem(msg!("clock-cant-keep", why = e.to_string()));
                    }
                }
                return Outcome::Nothing;
            }
            // our own earlier switch, young enough to trust: carry on from its "before"
            let resumed = match (&held, &note) {
                (Some(_), Ok(Some(n))) if fresh(n) => Auto::resume(n),
                _ => None,
            };
            let mut told = None;
            let mut auto = match resumed {
                Some(a) => a,
                None => {
                    // anything else a dead run left comes first: its speaker is put back before a new switch buries the note
                    if !matches!(note, Ok(None)) {
                        match recover::recover_locked(sp, store) {
                            Recovery::Pending(m) => return Outcome::Problem(m),
                            Recovery::Done(m) => told = m,
                            Recovery::Nothing => {}
                        }
                    }
                    Auto::default()
                }
            };
            let switched = match auto.apply_rule(sp, store, &rule) {
                Ok(m) => m.unwrap_or_default(),
                Err(e) => {
                    let why = e.to_string();
                    return Outcome::Problem(match told {
                        Some(t) => format!("{t} {why}"),
                        None => why,
                    });
                }
            };
            let until = clock::ends_at(&rule, minute, now);
            file.holding = Some(Held { room: uuid, rule, until });
            // the speaker was reached: no profile is waiting to be put back any more
            file.missed.retain(|m| !m.end);
            let warn = store.save_clock(&file).err().map(|e| msg!("clock-cant-keep", why = e.to_string()));
            let first = match told {
                Some(t) => format!("{t} {switched}"),
                None => switched,
            };
            Outcome::Switched(said(first, warn))
        }
        None => {
            let back = match recover::recover_locked(sp, store) {
                Recovery::Pending(m) => {
                    let warn = keep(&mut file, Why::Away);
                    return Outcome::Problem(said(m, warn));
                }
                Recovery::Done(Some(m)) => m,
                Recovery::Done(None) => msg!("auto-put-back-done"),
                // no note, so nothing was put back: not said as if it had been
                Recovery::Nothing => msg!("auto-put-back-nothing"),
            };
            file.holding = None;
            file.missed.retain(|m| !m.end);
            let warn = store.save_clock(&file).err().map(|e| msg!("clock-cant-keep", why = e.to_string()));
            Outcome::PutBack(said(back, warn))
        }
    }
}

/// Is this rule still in the rules file and is its time on at `minute`?
fn in_charge(rules: &[Rule], rule: &Rule, minute: u16) -> bool {
    rules.contains(rule) && rule.window.is_some_and(|w| w.contains(minute))
}

/// The speaker could not be asked at all (not found, or not the speaker we remember): the rule due is kept as a miss.
/// A profile that is held and over is kept too, so the phone tries again.
pub fn away(store: &dyn Store, minute: u16, now: u64) -> Outcome {
    let rules = match store.load_auto() {
        Ok(f) => f.rules,
        Err(e) => return Outcome::Problem(e.to_string()),
    };
    let mut file = match store.load_clock() {
        Ok(f) => f,
        Err(e) => return Outcome::Problem(msg!("clock-cant-read", why = e.to_string())),
    };
    let start = clock::due(&rules, minute).and_then(|rule| record(store, &mut file, rule, minute, now, Why::Away, false));
    let held = file.holding.clone().filter(|h| !in_charge(&rules, &h.rule, minute));
    let end = held.and_then(|h| record(store, &mut file, &h.rule, minute, now, Why::Away, true));
    let warn = start.or(end);
    Outcome::Away(said(msg!("clock-away"), warn))
}

/// What the phone is told when it asks for a minute of the day that does not exist (not 0 to 1439).
pub fn bad_minute() -> String {
    msg!("clock-bad-minute")
}

/// Is a clock rule's profile on this room right now, so that opening the window must not put it back?
/// True while the rule is still in the rules file, its time is on, and the note it needs is still there.
pub fn holds(store: &dyn Store, room: &str, minute: u16) -> bool {
    let (Ok(file), Ok(auto)) = (store.load_clock(), store.load_auto()) else { return false };
    let Some(h) = file.holding.filter(|h| h.room == room) else { return false };
    in_charge(&auto.rules, &h.rule, minute) && matches!(store.load_note(room), Ok(Some(_)))
}

/// Should the phone try again soon? True while a profile is held past its end (or its rule was taken out), its note is
/// still there, and the time is before the end the profile was switched on for, plus [clock::RETRY_FOR]. That end is
/// kept with the profile when it is switched on and nothing moves it: not a failed try, not a miss that is kept or
/// forgotten, not an early return. Only a look: nothing is written here.
/// The alarm then comes every quarter of an hour (ClockSchedule.java) and calls [apply_due], which puts back and ends it.
pub fn retry_wanted(store: &dyn Store, minute: u16, now: u64) -> bool {
    let (Ok(file), Ok(auto)) = (store.load_clock(), store.load_auto()) else { return false };
    let Some(h) = file.holding.clone() else { return false };
    !in_charge(&auto.rules, &h.rule, minute) && matches!(store.load_note(&h.room), Ok(Some(_))) && now < clock::retry_until(&h, now)
}

/// A rule that did not run, for the window to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiting {
    /// With the minute, names the miss for [apply_missed] and [skip].
    pub at: u64,
    pub minute: u16,
    pub text: String,
    /// The rule is still in charge, so applying it now makes sense.
    pub due_now: bool,
}

/// The misses to show, oldest first. A file that can't be read shows none: the phone's side says it.
pub fn missed(store: &dyn Store, minute: u16, now: u64) -> Vec<Waiting> {
    let (Ok(mut file), Ok(auto)) = (store.load_clock(), store.load_auto()) else { return Vec::new() };
    file.forget_old(now);
    let in_charge = clock::due(&auto.rules, minute);
    file.missed.iter().filter(|m| !m.end).map(|m| Waiting { at: m.at, minute: m.minute, text: m.says(), due_now: in_charge == Some(&m.rule) }).collect()
}

/// Forget a miss without applying it.
pub fn skip(store: &dyn Store, at: u64, minute: u16) -> crate::R<String> {
    let mut file = store.load_clock().map_err(|e| msg!("clock-cant-read", why = e.to_string()))?;
    file.missed.retain(|m| m.end || !(m.at == at && m.minute == minute));
    store.save_clock(&file)?;
    Ok(msg!("clock-skipped"))
}

/// The person said "apply now" to a miss. It is forgotten either way; the rule goes on only if it is still in charge.
pub fn apply_missed(sp: &dyn Speaker, store: &dyn Store, minute: u16, now: u64, at: u64, missed_minute: u16) -> Outcome {
    let (mut file, rules) = match (store.load_clock(), store.load_auto()) {
        (Ok(f), Ok(a)) => (f, a.rules),
        (Err(e), _) | (_, Err(e)) => return Outcome::Problem(msg!("clock-cant-read", why = e.to_string())),
    };
    let Some(found) = file.missed.iter().find(|m| !m.end && m.at == at && m.minute == missed_minute).cloned() else { return Outcome::Nothing };
    file.missed.retain(|m| *m != found);
    if let Err(e) = store.save_clock(&file) {
        return Outcome::Problem(msg!("clock-cant-keep", why = e.to_string()));
    }
    if clock::due(&rules, minute) != Some(&found.rule) {
        return Outcome::Past;
    }
    apply_due(sp, store, minute, now)
}

/// The phone's side of the clock rules: what the window asks of the phone. The Android build installs one.
pub trait Alarms: Send + Sync {
    /// The rules changed: schedule the next alarm, and ask for the exact-alarm access when this is the first clock rule.
    fn rules_changed(&self);
    /// Alarms may come up to an hour late (the person did not allow exact ones).
    fn may_be_late(&self) -> bool;
}

static ALARMS: OnceLock<Arc<dyn Alarms>> = OnceLock::new();

pub fn install(alarms: Arc<dyn Alarms>) {
    let _ = ALARMS.set(alarms);
}

/// The window changed the rules. Nothing happens on a computer, where nothing is installed.
pub fn rules_changed() {
    if let Some(a) = ALARMS.get() {
        a.rules_changed();
    }
}

/// None on a computer, where clock rules run only while sonostune does.
pub fn may_be_late() -> Option<bool> {
    ALARMS.get().map(|a| a.may_be_late())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeSpeaker, MemStore};
    use crate::domain::auto::AutoFile;

    const T: u64 = 1_800_000_000;

    fn at(h: u16, m: u16) -> u16 {
        h * 60 + m
    }
    fn rig(rules: &[&str]) -> (FakeSpeaker, MemStore) {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        store.save_auto(&AutoFile { on: false, rules: rules.iter().map(|l| Rule::parse_line(l).unwrap()).collect(), unread: Vec::new() }).unwrap();
        (sp, store)
    }
    fn room(sp: &FakeSpeaker) -> String {
        sp.player().uuid.clone()
    }
    fn now() -> u64 {
        recover::unix_now()
    }

    #[test]
    fn the_start_of_a_rule_switches_the_profile_and_keeps_the_note_and_what_it_holds() {
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        let before = sp.state().sound();
        let out = apply_due(&sp, &store, at(21, 0), now());
        assert!(matches!(&out, Outcome::Switched(m) if m.starts_with("Switched to 'late' by itself")), "{out:?}");
        assert!(sp.state().night, "the profile is on");
        assert!(store.note_text(&room(&sp)).is_some(), "the note that lets a dead phone put it back");
        assert_eq!(store.load_clock().unwrap().holding.unwrap().rule.profile(), Some("late"));
        assert_ne!(sp.state().sound(), before);
    }

    #[test]
    fn a_clock_rule_for_the_light_switches_it_at_the_start_and_puts_it_back_at_the_end() {
        let (sp, store) = rig(&["any 22:00-07:00 +light off +lock on"]);
        sp.edit(|s| s.light = Some(true));
        let out = apply_due(&sp, &store, at(22, 0), now());
        assert!(matches!(&out, Outcome::Switched(m) if m.starts_with("Turned the status light off and locked the buttons by itself")), "{out:?}");
        assert_eq!((sp.state().light, sp.state().lock), (Some(false), Some(true)));
        assert!(store.note_text(&room(&sp)).is_some(), "the note that lets a dead phone put it back");
        let out = apply_due(&sp, &store, at(7, 0), now());
        assert!(matches!(out, Outcome::PutBack(_)), "{out:?}");
        assert_eq!((sp.state().light, sp.state().lock), (Some(true), Some(false)));
        assert!(store.note_text(&room(&sp)).is_none());
    }

    #[test]
    fn a_held_rule_that_changes_nothing_is_said_once_and_not_on_every_wake() {
        let (sp, store) = rig(&["any 22:00-07:00 +light off"]);
        sp.edit(|s| s.light = None);
        let out = apply_due(&sp, &store, at(22, 0), now());
        assert!(matches!(&out, Outcome::Switched(m) if m.contains("changed nothing")), "{out:?}");
        for minute in [at(22, 15), at(22, 30), at(3, 0)] {
            assert!(matches!(apply_due(&sp, &store, minute, now()), Outcome::Nothing), "said again at {minute}");
        }
        assert!(sp.writes().is_empty());
        assert!(matches!(apply_due(&sp, &store, at(7, 0), now()), Outcome::PutBack(_)));
    }

    #[test]
    fn a_held_rule_whose_profile_sets_nothing_is_said_once_and_not_on_every_wake() {
        use crate::domain::{Setting, Value};
        for (old, says) in [(vec![(Setting::Volume, Value::Level(80))], "holds nothing that is used any more"), (vec![(Setting::Sub, Value::Level(2))], "none of the settings")] {
            let (sp, store) = rig(&["any 22:00-07:00 loud"]);
            sp.edit(|s| s.caps.sub = false);
            store.save_profile("loud", &old).unwrap();
            let out = apply_due(&sp, &store, at(22, 0), now());
            assert!(matches!(&out, Outcome::Switched(m) if m.contains(says)), "{out:?}");
            for minute in [at(22, 15), at(22, 30), at(3, 0)] {
                assert!(matches!(apply_due(&sp, &store, minute, now()), Outcome::Nothing), "said again at {minute}");
            }
            assert!(sp.writes().is_empty());
            assert!(matches!(apply_due(&sp, &store, at(7, 0), now()), Outcome::PutBack(_)));
        }
    }

    #[test]
    fn a_profile_saved_again_while_its_rule_is_held_is_used_at_the_next_wake() {
        use crate::domain::{Setting, Value};
        let (sp, store) = rig(&["any 22:00-07:00 loud"]);
        store.save_profile("loud", &vec![(Setting::Volume, Value::Level(80))]).unwrap();
        apply_due(&sp, &store, at(22, 0), now());
        store.save_profile("loud", &vec![(Setting::Sub, Value::Level(2))]).unwrap();
        assert!(matches!(apply_due(&sp, &store, at(22, 15), now()), Outcome::Switched(_)));
        assert_eq!(sp.state().sub, 2);
        apply_due(&sp, &store, at(7, 0), now());
        assert_eq!(sp.state().sub, 4, "and put back");
    }

    #[test]
    fn a_start_whose_note_cannot_be_kept_changes_nothing_holds_nothing_and_is_tried_again() {
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        let before = sp.state().sound();
        store.fail_note_saves.store(true, std::sync::atomic::Ordering::SeqCst);
        let out = apply_due(&sp, &store, at(21, 0), now());
        assert!(matches!(&out, Outcome::Problem(m) if m.contains("nothing was changed")), "{out:?}");
        assert_eq!(sp.state().sound(), before);
        assert!(store.load_clock().unwrap().holding.is_none(), "nothing held, so the end has nothing to claim");
        store.fail_note_saves.store(false, std::sync::atomic::Ordering::SeqCst);
        assert!(matches!(apply_due(&sp, &store, at(21, 15), now()), Outcome::Switched(_)));
        assert!(sp.state().night);
    }

    #[test]
    fn the_end_of_a_rule_that_left_no_note_does_not_say_it_put_anything_back() {
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        apply_due(&sp, &store, at(21, 0), now());
        // the note is gone (a person deleted it, or the folder was cleaned)
        store.clear_note(&room(&sp)).unwrap();
        let out = apply_due(&sp, &store, at(23, 0), now());
        match out {
            Outcome::PutBack(m) => assert!(!m.contains("Put the sound back") && m.contains("nothing was put back"), "{m}"),
            other => panic!("{other:?}"),
        }
        assert!(sp.state().night, "and it did not touch the speaker");
    }

    #[test]
    fn the_end_of_a_rule_puts_the_sound_back_and_forgets_it_held_anything() {
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        let before = sp.state().sound();
        apply_due(&sp, &store, at(21, 0), now());
        let out = apply_due(&sp, &store, at(23, 0), now());
        assert!(matches!(out, Outcome::PutBack(_)), "{out:?}");
        assert_eq!(sp.state().sound(), before);
        assert_eq!(store.note_count(), 0);
        assert!(store.load_clock().unwrap().holding.is_none());
        assert_eq!(apply_due(&sp, &store, at(23, 1), now()), Outcome::Nothing, "and a second end has nothing to do");
    }

    #[test]
    fn what_the_person_changed_by_hand_is_not_written_over_at_the_end() {
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        let before = sp.state();
        apply_due(&sp, &store, at(21, 0), now());
        assert!(sp.state().night);
        // the person turns night sound off by hand, then the window ends
        sp.edit(|s| s.night = false);
        let out = apply_due(&sp, &store, at(23, 0), now());
        assert!(matches!(out, Outcome::PutBack(_)), "{out:?}");
        assert!(!sp.state().night, "theirs");
        assert_eq!((sp.state().bass, sp.state().sub), (before.bass, before.sub), "the rest is back");
    }

    #[test]
    fn the_same_rule_twice_writes_nothing_the_second_time() {
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        apply_due(&sp, &store, at(21, 0), now());
        let writes = sp.writes().len();
        sp.edit(|s| s.night = false);
        assert_eq!(apply_due(&sp, &store, at(22, 0), now()), Outcome::Nothing);
        assert_eq!(sp.writes().len(), writes);
        assert!(!sp.state().night, "a hand change is left alone");
    }

    #[test]
    fn two_rules_in_a_row_still_bring_back_the_sound_from_before_the_first() {
        let (sp, store) = rig(&["any 21:00-22:00 late", "any 22:00-23:00 film"]);
        let before = sp.state().sound();
        apply_due(&sp, &store, at(21, 0), now());
        let second = apply_due(&sp, &store, at(22, 0), now());
        assert!(matches!(&second, Outcome::Switched(m) if m.contains("'film'")), "{second:?}");
        assert_eq!(store.load_clock().unwrap().holding.unwrap().rule.profile(), Some("film"));
        let end = apply_due(&sp, &store, at(23, 0), now());
        assert!(matches!(end, Outcome::PutBack(_)), "{end:?}");
        assert_eq!(sp.state().sound(), before, "not the sound the first profile left");
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_rule_across_midnight_is_in_charge_on_both_sides() {
        let (sp, store) = rig(&["any 22:00-07:00 late"]);
        let before = sp.state().sound();
        assert!(matches!(apply_due(&sp, &store, at(23, 30), now()), Outcome::Switched(_)));
        assert_eq!(apply_due(&sp, &store, at(6, 0), now()), Outcome::Nothing, "still the same rule, still on");
        assert!(matches!(apply_due(&sp, &store, at(7, 0), now()), Outcome::PutBack(_)), "the end does not count");
        assert_eq!(sp.state().sound(), before);
    }

    #[test]
    fn nothing_in_charge_and_nothing_on_the_speaker_does_not_even_look_at_the_speaker() {
        let (sp, store) = rig(&["any 21:00-23:00 late", "tv 00:00-23:59 film"]);
        sp.fail_reads(true);
        assert_eq!(apply_due(&sp, &store, at(12, 0), now()), Outcome::Nothing);
        assert!(store.load_clock().unwrap().missed.is_empty(), "no miss: no rule was due");
        let none = rig(&[]);
        assert_eq!(apply_due(&none.0, &none.1, at(21, 0), now()), Outcome::Nothing);
    }

    #[test]
    fn a_speaker_out_of_reach_keeps_a_miss_and_writes_nothing() {
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        sp.fail_reads(true);
        let out = apply_due(&sp, &store, at(21, 0), T);
        assert!(matches!(&out, Outcome::Away(m) if m.contains("Open sonostune")), "{out:?}");
        assert!(sp.writes().is_empty());
        assert_eq!(store.note_count(), 0);
        let miss = store.load_clock().unwrap().missed;
        assert_eq!((miss.len(), miss[0].why, miss[0].minute, miss[0].at), (1, Why::Away, at(21, 0), T));
        // the same minute again replaces it
        apply_due(&sp, &store, at(21, 0), T + 60);
        assert_eq!(store.load_clock().unwrap().missed.len(), 1);
    }

    #[test]
    fn an_end_out_of_reach_is_kept_and_tried_again_until_the_sound_is_back() {
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        let before = sp.state().sound();
        apply_due(&sp, &store, at(21, 0), T);
        sp.fail_reads(true);
        let writes = sp.writes().len();
        let out = apply_due(&sp, &store, at(23, 0), T + 7200);
        assert!(matches!(out, Outcome::Away(_)), "{out:?}");
        let kept = store.load_clock().unwrap();
        assert!(kept.holding.is_some(), "still held");
        assert_eq!((kept.missed.len(), kept.missed[0].end, kept.missed[0].why), (1, true, Why::Away));
        assert!(missed(&store, at(23, 0), T + 7200).is_empty(), "an end is not offered: it is put back by itself");
        assert!(store.note_text(&room(&sp)).is_some(), "the note is how the next open puts it back");
        assert!(!holds(&store, &room(&sp), at(23, 30)), "its time is over: opening the window may put it back");
        // the alarm comes again every quarter of an hour, for a few hours
        assert!(retry_wanted(&store, at(23, 15), T + 7200 + 900));
        assert!(retry_wanted(&store, at(23, 15), T + 7200 + clock::RETRY_FOR - 1));
        assert!(!retry_wanted(&store, at(23, 15), T + 7200 + clock::RETRY_FOR), "and then it stops");
        // every try that fails keeps the first time: the four hours never start over
        let mut t = T + 7200;
        let mut tries = 0;
        while retry_wanted(&store, at(23, 15), t) {
            t += 900;
            tries += 1;
            assert!(tries < 100, "the retries never stopped");
            assert!(matches!(apply_due(&sp, &store, at(23, 15), t), Outcome::Away(_)));
            let kept = store.load_clock().unwrap().missed;
            assert_eq!(kept.len(), 1);
            assert_eq!(kept[0].at, T + 7200, "the first time stays");
        }
        assert_eq!(tries, (clock::RETRY_FOR / 900) as usize, "a quarter of an hour apart, for four hours");
        assert!(retry_wanted(&store, at(23, 15), T + 7200), "a look changes nothing");
        assert_eq!(sp.writes().len(), writes, "nothing was written while out of reach");
        // back in reach: the next try puts the sound back and ends the retries
        sp.fail_reads(false);
        let out = apply_due(&sp, &store, at(23, 15), T + 7200 + 900);
        assert!(matches!(out, Outcome::PutBack(_)), "{out:?}");
        assert_eq!(sp.state().sound(), before);
        let after = store.load_clock().unwrap();
        assert!((after.holding.is_none(), after.missed.is_empty()) == (true, true));
        assert!(!retry_wanted(&store, at(23, 15), T + 7200 + 1000));
    }

    #[test]
    fn the_window_puts_back_a_profile_whose_time_is_over_and_starts_nothing() {
        let (sp, store) = rig(&["any 21:00-22:00 late", "any 22:30-23:30 film"]);
        let before = sp.state().sound();
        apply_due(&sp, &store, at(21, 0), now());
        // a rule is in charge: the window leaves it alone
        assert_eq!(put_back_if_over(&sp, &store, at(21, 30), now()), Outcome::Nothing);
        assert!(sp.state().night);
        // 22:40: the first is over and the second is in charge, but opening the window does not start it
        let out = put_back_if_over(&sp, &store, at(22, 40), now());
        assert!(matches!(out, Outcome::PutBack(_)), "{out:?}");
        assert_eq!(sp.state().sound(), before);
        assert!(store.load_clock().unwrap().holding.is_none());
        assert_eq!(put_back_if_over(&sp, &store, at(22, 40), now()), Outcome::Nothing, "once is enough");
    }

    #[test]
    fn a_rule_taken_out_while_it_is_on_is_put_back_by_the_window_at_once() {
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        let before = sp.state().sound();
        apply_due(&sp, &store, at(21, 0), now());
        assert!(holds(&store, &room(&sp), at(21, 30)));
        store.save_auto(&AutoFile::default()).unwrap();
        assert!(!holds(&store, &room(&sp), at(21, 30)), "the rule is gone: the window must not leave its profile on");
        let out = put_back_if_over(&sp, &store, at(21, 30), now());
        assert!(matches!(out, Outcome::PutBack(_)), "{out:?}");
        assert_eq!(sp.state().sound(), before);
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_rule_taken_out_or_edited_is_put_back_by_the_next_alarm_when_the_window_is_not_open() {
        for edit in [&[][..], &["any 21:00-22:00 late"][..]] {
            let (sp, store) = rig(&["any 21:00-23:00 late"]);
            let before = sp.state().sound();
            apply_due(&sp, &store, at(21, 0), now());
            let rules: Vec<Rule> = edit.iter().map(|l| Rule::parse_line(l).unwrap()).collect();
            store.save_auto(&AutoFile { on: false, rules, unread: Vec::new() }).unwrap();
            let out = apply_due(&sp, &store, at(21, 30), now());
            if edit.is_empty() {
                assert!(matches!(out, Outcome::PutBack(_)), "{out:?}");
                assert_eq!(sp.state().sound(), before);
            } else {
                // an edited rule is another rule: the profile is on again through the new one, from the same "before"
                assert!(matches!(out, Outcome::Switched(_)), "{out:?}");
                apply_due(&sp, &store, at(22, 0), now());
                assert_eq!(sp.state().sound(), before);
            }
        }
    }

    #[test]
    fn a_rule_taken_out_with_the_speaker_out_of_reach_starts_the_retries() {
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        apply_due(&sp, &store, at(21, 0), T);
        store.save_auto(&AutoFile::default()).unwrap();
        sp.fail_reads(true);
        assert!(matches!(put_back_if_over(&sp, &store, at(21, 30), T + 100), Outcome::Away(_)));
        assert!(retry_wanted(&store, at(21, 30), T + 200));
        sp.fail_reads(false);
        assert!(matches!(apply_due(&sp, &store, at(21, 45), T + 900), Outcome::PutBack(_)));
        assert!(!retry_wanted(&store, at(21, 45), T + 901));
        // a rule still in charge never asks for a retry
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        apply_due(&sp, &store, at(21, 0), T);
        assert!(!retry_wanted(&store, at(21, 30), T));
    }

    #[test]
    fn a_job_killed_after_the_change_and_before_the_clock_file_is_put_back_by_the_end_edge() {
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        let before = sp.state().sound();
        // the job switched (note first, then the write) and died before it kept what it holds
        let rule = Rule::parse_line("any 21:00-23:00 late").unwrap();
        Auto::default().apply_rule(&sp, &store, &rule).unwrap();
        assert!(store.load_clock().unwrap().holding.is_none());
        assert_ne!(sp.state().sound(), before);
        // nothing is held and nothing is due, but the note is there
        let out = apply_due(&sp, &store, at(23, 0), now());
        assert!(matches!(out, Outcome::PutBack(_)), "{out:?}");
        assert_eq!(sp.state().sound(), before);
        assert_eq!(store.note_count(), 0);
        assert!(!store.lock_held(&room(&sp)));
    }

    #[test]
    fn nothing_held_nothing_due_and_no_note_does_not_touch_the_speaker() {
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        sp.fail_reads(true);
        assert_eq!(apply_due(&sp, &store, at(12, 0), now()), Outcome::Nothing);
        assert!(store.load_clock().unwrap().missed.is_empty());
    }

    #[test]
    fn a_stale_note_is_not_trusted_even_for_the_same_rule() {
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        apply_due(&sp, &store, at(21, 0), now());
        let writes = sp.writes().len();
        // a day later by our own clock: the note is too old to say what is ours
        let out = apply_due(&sp, &store, at(22, 0), now() + STALE_AFTER + 100);
        assert!(!matches!(out, Outcome::Nothing), "{out:?}");
        assert!(sp.writes().len() > writes, "the rule was applied again, from a fresh look");
    }

    /// Count the quarter-hours the phone would try for, calling `each` at every try.
    fn tries(store: &MemStore, minute: u16, from: u64, mut each: impl FnMut(u64)) -> usize {
        let (mut t, mut n) = (from, 0);
        while retry_wanted(store, minute, t) {
            n += 1;
            assert!(n < 100, "the retries never stopped");
            each(t);
            t += 900;
        }
        n
    }

    #[test]
    fn the_four_hours_stop_when_another_rule_is_due_and_its_switch_fails() {
        // real time: the note is dated by the real clock, and a note from the future is not trusted
        let t0 = now() / 60 * 60;
        let (sp, store) = rig(&["any 21:00-22:00 late", "any 22:00-23:00 film"]);
        apply_due(&sp, &store, at(21, 0), t0);
        // A is over at T + 1 h, B is due, and every write fails: the switch is refused each time
        sp.fail_all_writes(true);
        let n = tries(&store, at(22, 15), t0 + 3600, |t| {
            assert!(matches!(apply_due(&sp, &store, at(22, 15), t), Outcome::Problem(_)));
        });
        assert_eq!(n, (clock::RETRY_FOR / 900) as usize, "four hours after A ended, not after the last try");
        assert!(!retry_wanted(&store, at(22, 15), t0 + 3600 + clock::RETRY_FOR));
        // the speaker out of reach is the same
        let (sp, store) = rig(&["any 21:00-22:00 late", "any 22:00-23:00 film"]);
        apply_due(&sp, &store, at(21, 0), t0);
        sp.fail_reads(true);
        let n = tries(&store, at(22, 15), t0 + 3600, |t| {
            assert!(matches!(apply_due(&sp, &store, at(22, 15), t), Outcome::Away(_)));
        });
        assert_eq!(n, (clock::RETRY_FOR / 900) as usize);
    }

    #[test]
    fn a_day_old_end_miss_that_is_forgotten_does_not_open_the_retries_again() {
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        apply_due(&sp, &store, at(21, 0), T);
        sp.fail_reads(true);
        let over = T + 7200 + clock::RETRY_FOR;
        // a failing try after the four hours keeps a fresh end miss, which must not start them again
        assert!(matches!(apply_due(&sp, &store, at(3, 15), over + 60), Outcome::Away(_)));
        assert!(!retry_wanted(&store, at(3, 15), over + 120));
        // a day later the miss is forgotten by the next save, and still there is nothing to retry
        assert!(matches!(apply_due(&sp, &store, at(3, 15), over + 25 * 3600), Outcome::Away(_)));
        assert!(!retry_wanted(&store, at(3, 15), over + 25 * 3600 + 900));
        let mut gone = store.load_clock().unwrap();
        gone.missed.clear();
        store.save_clock(&gone).unwrap();
        assert!(!retry_wanted(&store, at(3, 15), over + 26 * 3600), "no miss at all, and still no retries");
        assert!(store.load_clock().unwrap().holding.is_some(), "the profile is still held: the window puts it back when it opens");
    }

    #[test]
    fn a_missed_day_does_not_leave_the_old_end_for_the_retries_to_count_from() {
        // real time: the note is dated by the real clock
        let day1 = now() / 60 * 60;
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        apply_due(&sp, &store, at(21, 0), day1);
        assert_eq!(store.load_clock().unwrap().holding.unwrap().until, day1 + 7200);
        // the end on day 1 never ran. Day 2's start edge comes a little less than a day later: the rule is still held
        // and its note is still young enough, so nothing is written, but the end is worked out again
        let day2 = day1 + 86_400 - 600;
        let writes = sp.writes().len();
        assert_eq!(apply_due(&sp, &store, at(21, 0), day2), Outcome::Nothing);
        assert_eq!(sp.writes().len(), writes);
        let held = store.load_clock().unwrap().holding.unwrap();
        assert_eq!(held.until, day2 + 7200, "day 2's end, not day 1's");
        // day 2's end: the speaker cannot be reached. The retries run for four hours after day 2's end, and stop
        sp.fail_reads(true);
        let end2 = day2 + 7200;
        assert!(matches!(apply_due(&sp, &store, at(23, 0), end2), Outcome::Away(_)));
        let n = tries(&store, at(23, 15), end2, |t| {
            assert!(matches!(apply_due(&sp, &store, at(23, 15), t), Outcome::Away(_)));
        });
        assert_eq!(n, (clock::RETRY_FOR / 900) as usize);
        assert!(!retry_wanted(&store, at(23, 15), end2 + clock::RETRY_FOR));
        // a held end more than a day ahead (a damaged file) is not believed: no retries
        let mut far = store.load_clock().unwrap();
        far.holding.as_mut().unwrap().until = u64::MAX;
        store.save_clock(&far).unwrap();
        assert!(!retry_wanted(&store, at(23, 15), end2 + 900));
    }

    #[test]
    fn early_returns_do_not_extend_the_four_hours() {
        for setup in 0..2 {
            let (sp, store) = rig(&["any 21:00-23:00 late"]);
            apply_due(&sp, &store, at(21, 0), T);
            let n = tries(&store, at(23, 15), T + 7200, |t| {
                match setup {
                    0 => store.fail_locks.store(true, std::sync::atomic::Ordering::SeqCst),
                    _ => store.fail_auto_loads.store(true, std::sync::atomic::Ordering::SeqCst),
                }
                let out = apply_due(&sp, &store, at(23, 15), t);
                assert!(!matches!(out, Outcome::PutBack(_)), "{out:?}");
                store.fail_locks.store(false, std::sync::atomic::Ordering::SeqCst);
                store.fail_auto_loads.store(false, std::sync::atomic::Ordering::SeqCst);
            });
            assert_eq!(n, (clock::RETRY_FOR / 900) as usize, "setup {setup}");
        }
    }

    #[test]
    fn an_end_while_the_room_is_busy_is_kept_for_a_retry() {
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        apply_due(&sp, &store, at(21, 0), T);
        store.foreign.lock().unwrap().push(room(&sp));
        assert!(matches!(apply_due(&sp, &store, at(23, 0), T + 7200), Outcome::Busy(_)));
        let kept = store.load_clock().unwrap().missed;
        assert_eq!((kept[0].end, kept[0].why), (true, Why::Busy));
        assert!(retry_wanted(&store, at(23, 0), T + 7300));
    }

    #[test]
    fn a_room_another_sonostune_has_is_skipped_and_kept_as_a_miss() {
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        store.foreign.lock().unwrap().push(room(&sp));
        let out = apply_due(&sp, &store, at(21, 0), T);
        assert!(matches!(&out, Outcome::Busy(m) if m.contains("another sonostune") || m.contains("Another sonostune")), "{out:?}");
        assert!(sp.writes().is_empty());
        assert_eq!(store.load_clock().unwrap().missed[0].why, Why::Busy);
        // a lock held in this very process counts the same
        store.foreign.lock().unwrap().clear();
        let _mine = store.lock_auto(&room(&sp)).unwrap();
        assert!(matches!(apply_due(&sp, &store, at(21, 0), T + 1), Outcome::Busy(_)));
        assert!(sp.writes().is_empty());
        assert_eq!(store.load_clock().unwrap().missed.len(), 1);
    }

    #[test]
    fn the_lock_is_let_go_on_every_way_out() {
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        for minute in [at(21, 0), at(21, 0), at(23, 0), at(12, 0)] {
            apply_due(&sp, &store, minute, now());
            assert!(!store.lock_held(&room(&sp)), "still held after {minute}");
        }
        sp.fail_reads(true);
        apply_due(&sp, &store, at(21, 0), now());
        assert!(!store.lock_held(&room(&sp)));
    }

    #[test]
    fn what_a_dead_run_left_is_put_back_before_the_switch_and_the_new_one_remembers_the_original() {
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        let original = sp.state().sound();
        // a run that switched and was killed: a note, and nothing in the clock file
        let dead = Rule::parse_line("any 07:00-09:00 film").unwrap();
        Auto::default().apply_rule(&sp, &store, &dead).unwrap();
        assert_ne!(sp.state().sound(), original);
        let out = apply_due(&sp, &store, at(21, 0), now());
        assert!(matches!(&out, Outcome::Switched(m) if m.contains("'late'")), "{out:?}");
        apply_due(&sp, &store, at(23, 0), now());
        assert_eq!(sp.state().sound(), original);
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_failed_switch_says_so_and_holds_nothing() {
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        sp.fail_all_writes(true);
        let out = apply_due(&sp, &store, at(21, 0), now());
        assert!(matches!(out, Outcome::Problem(_)), "{out:?}");
        assert!(store.load_clock().unwrap().holding.is_none());
        assert_eq!(store.note_count(), 0, "nothing changed, so nothing to put back");
    }

    #[test]
    fn a_clock_file_that_cannot_be_read_stops_before_anything_is_written() {
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        store.fail_clock.store(true, std::sync::atomic::Ordering::SeqCst);
        let out = apply_due(&sp, &store, at(21, 0), now());
        assert!(matches!(&out, Outcome::Problem(m) if !m.is_empty()), "{out:?}");
        assert!(sp.writes().is_empty());
        assert!(missed(&store, at(21, 0), now()).is_empty());
    }

    #[test]
    fn the_window_does_not_put_back_a_profile_while_its_time_is_on() {
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        assert!(!holds(&store, &room(&sp), at(21, 30)));
        apply_due(&sp, &store, at(21, 0), now());
        assert!(holds(&store, &room(&sp), at(21, 30)));
        assert!(!holds(&store, &room(&sp), at(23, 30)), "past its time");
        assert!(!holds(&store, "RINCON_OTHER", at(21, 30)), "another room");
        store.clear_note(&room(&sp)).unwrap();
        assert!(!holds(&store, &room(&sp), at(21, 30)), "no note: the window's loop already put it back");
    }

    #[test]
    fn a_miss_is_listed_and_applying_it_now_switches_and_forgets_it() {
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        sp.fail_reads(true);
        apply_due(&sp, &store, at(21, 0), T);
        sp.fail_reads(false);
        let list = missed(&store, at(21, 40), T + 2400);
        assert_eq!(list.len(), 1);
        assert!(list[0].due_now);
        assert!(list[0].text.contains("21:00") && list[0].text.contains("late"), "{}", list[0].text);
        assert!(sp.writes().is_empty(), "listing changes nothing");
        let out = apply_missed(&sp, &store, at(21, 40), now(), list[0].at, list[0].minute);
        assert!(matches!(out, Outcome::Switched(_)), "{out:?}");
        assert!(sp.state().night);
        assert!(store.load_clock().unwrap().missed.is_empty());
    }

    #[test]
    fn skipping_a_miss_forgets_it_and_writes_nothing() {
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        sp.fail_reads(true);
        apply_due(&sp, &store, at(21, 0), T);
        sp.fail_reads(false);
        let w = &missed(&store, at(21, 40), T)[0];
        skip(&store, w.at, w.minute).unwrap();
        assert!(store.load_clock().unwrap().missed.is_empty());
        assert!(sp.writes().is_empty());
        // skipping one that is gone is fine
        skip(&store, w.at, w.minute).unwrap();
    }

    #[test]
    fn a_miss_whose_time_is_over_is_not_applied_even_when_asked() {
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        sp.fail_reads(true);
        apply_due(&sp, &store, at(21, 0), T);
        sp.fail_reads(false);
        let w = &missed(&store, at(23, 30), T + 3600)[0];
        assert!(!w.due_now);
        let out = apply_missed(&sp, &store, at(23, 30), T + 3600, w.at, w.minute);
        assert_eq!(out, Outcome::Past);
        assert!(sp.writes().is_empty());
        assert!(store.load_clock().unwrap().missed.is_empty(), "it is forgotten");
        assert_eq!(apply_missed(&sp, &store, at(23, 30), T, w.at, w.minute), Outcome::Nothing, "gone already");
    }

    #[test]
    fn a_miss_applied_while_still_out_of_reach_stays_a_miss() {
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        sp.fail_reads(true);
        apply_due(&sp, &store, at(21, 0), T);
        let w = &missed(&store, at(21, 40), T)[0];
        let out = apply_missed(&sp, &store, at(21, 40), T + 100, w.at, w.minute);
        assert!(matches!(out, Outcome::Away(_)), "{out:?}");
        assert_eq!(store.load_clock().unwrap().missed.len(), 1, "kept again, for the next try");
    }

    #[test]
    fn old_misses_are_not_listed() {
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        sp.fail_reads(true);
        apply_due(&sp, &store, at(21, 0), T);
        assert!(missed(&store, at(21, 30), T + 25 * 3600).is_empty());
        assert_eq!(missed(&store, at(21, 30), T + 3600).len(), 1);
    }

    #[test]
    fn a_speaker_that_is_not_ours_is_a_miss_without_a_speaker() {
        let (_, store) = rig(&["any 21:00-23:00 late"]);
        assert!(matches!(away(&store, at(21, 0), T), Outcome::Away(_)));
        assert_eq!(store.load_clock().unwrap().missed.len(), 1);
        assert!(matches!(away(&store, at(12, 0), T), Outcome::Away(_)));
        assert_eq!(store.load_clock().unwrap().missed.len(), 1, "no rule was due at noon");
    }

    #[test]
    fn a_miss_or_a_switch_that_cannot_be_kept_says_so() {
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        store.fail_clock_saves.store(true, std::sync::atomic::Ordering::SeqCst);
        sp.fail_reads(true);
        let out = apply_due(&sp, &store, at(21, 0), T);
        assert!(matches!(&out, Outcome::Away(m) if m.contains("couldn't keep a note")), "{out:?}");
        sp.fail_reads(false);
        let out = apply_due(&sp, &store, at(21, 0), now());
        assert!(matches!(&out, Outcome::Switched(m) if m.contains("couldn't keep a note")), "{out:?}");
        assert!(sp.state().night, "the switch itself stands, and its note is kept");
        assert!(store.note_text(&room(&sp)).is_some());
    }

    #[test]
    fn a_minute_that_is_not_a_time_of_day_is_a_message_in_every_language_and_says_what_to_do() {
        let said = bad_minute();
        assert!(said.contains("not a time of day") && said.contains("try again"), "{said}");
        crate::i18n::tests::in_language("xx", || assert!(bad_minute().starts_with("xx: ")));
    }
}
