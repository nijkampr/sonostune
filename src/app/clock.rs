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
fn record(store: &dyn Store, file: &mut ClockFile, rule: Option<&Rule>, minute: u16, now: u64, why: Why) -> Option<String> {
    let rule = rule?;
    file.miss(Miss { at: now, minute, rule: rule.clone(), why });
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
/// * No rule is in charge, and one of ours is on the speaker: the sound is put back, except what the person changed.
/// * The room's lock is taken first. Another sonostune holding it, or a speaker out of reach, is a miss.
pub fn apply_due(sp: &dyn Speaker, store: &dyn Store, minute: u16, now: u64) -> Outcome {
    let rules = match store.load_auto() {
        Ok(f) => f.rules,
        Err(e) => return Outcome::Problem(e.to_string()),
    };
    let due = clock::due(&rules, minute).cloned();
    let mut file = match store.load_clock() {
        Ok(f) => f,
        Err(e) => return Outcome::Problem(msg!("clock-cant-read", why = e.to_string())),
    };
    let uuid = sp.player().uuid.clone();
    let held = file.holding.clone().filter(|h| h.room == uuid);
    if due.is_none() && held.is_none() {
        return Outcome::Nothing;
    }
    let _lock = match store.lock_auto(&uuid) {
        Ok(LockOutcome::Got(lock)) => lock,
        Ok(_) => {
            let warn = record(store, &mut file, due.as_ref(), minute, now, Why::Busy);
            return Outcome::Busy(said(msg!("clock-busy"), warn));
        }
        Err(e) => return Outcome::Problem(e.to_string()),
    };
    if sp.read().is_err() {
        let warn = record(store, &mut file, due.as_ref(), minute, now, Why::Away);
        return Outcome::Away(said(unreachable_now(), warn));
    }
    let note = store.load_note(&uuid);
    match due {
        Some(rule) => {
            if held.as_ref().is_some_and(|h| h.rule == rule) && matches!(note, Ok(Some(_))) {
                return Outcome::Nothing;
            }
            // our own earlier switch, young enough to trust: carry on from its "before"
            let resumed = match (&held, &note) {
                (Some(_), Ok(Some(n))) if n.age(now).is_ok_and(|a| a <= STALE_AFTER) => Auto::resume(n),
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
                Err(e) => return Outcome::Problem(said(told.unwrap_or_default(), Some(e.to_string())).trim().to_string()),
            };
            file.holding = Some(Held { room: uuid, rule });
            let warn = store.save_clock(&file).err().map(|e| msg!("clock-cant-keep", why = e.to_string()));
            Outcome::Switched(said(told.map(|t| format!("{t} {switched}")).unwrap_or(switched), warn))
        }
        None => {
            let back = match recover::recover_locked(sp, store) {
                Recovery::Pending(m) => return Outcome::Problem(m),
                Recovery::Done(Some(m)) => m,
                Recovery::Done(None) | Recovery::Nothing => msg!("auto-put-back-done"),
            };
            file.holding = None;
            let warn = store.save_clock(&file).err().map(|e| msg!("clock-cant-keep", why = e.to_string()));
            Outcome::PutBack(said(back, warn))
        }
    }
}

fn unreachable_now() -> String {
    msg!("clock-away")
}

/// The speaker could not be asked at all (not found, or not the speaker we remember): the rule due is kept as a miss.
pub fn away(store: &dyn Store, minute: u16, now: u64) -> Outcome {
    let rules = match store.load_auto() {
        Ok(f) => f.rules,
        Err(e) => return Outcome::Problem(e.to_string()),
    };
    let mut file = match store.load_clock() {
        Ok(f) => f,
        Err(e) => return Outcome::Problem(msg!("clock-cant-read", why = e.to_string())),
    };
    let warn = record(store, &mut file, clock::due(&rules, minute), minute, now, Why::Away);
    Outcome::Away(said(unreachable_now(), warn))
}

/// Is a clock rule's profile on this room right now, so that opening the window must not put it back?
/// True while the rule's time is on and the note it needs is still there.
pub fn holds(store: &dyn Store, room: &str, minute: u16) -> bool {
    let Ok(file) = store.load_clock() else { return false };
    let Some(h) = file.holding.filter(|h| h.room == room) else { return false };
    h.rule.window.is_some_and(|w| w.contains(minute)) && matches!(store.load_note(room), Ok(Some(_)))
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
    file.missed.iter().map(|m| Waiting { at: m.at, minute: m.minute, text: m.says(), due_now: in_charge == Some(&m.rule) }).collect()
}

/// Forget a miss without applying it.
pub fn skip(store: &dyn Store, at: u64, minute: u16) -> crate::R<String> {
    let mut file = store.load_clock().map_err(|e| msg!("clock-cant-read", why = e.to_string()))?;
    file.missed.retain(|m| !(m.at == at && m.minute == minute));
    store.save_clock(&file)?;
    Ok(msg!("clock-skipped"))
}

/// The person said "apply now" to a miss. It is forgotten either way; the rule goes on only if it is still in charge.
pub fn apply_missed(sp: &dyn Speaker, store: &dyn Store, minute: u16, now: u64, at: u64, missed_minute: u16) -> Outcome {
    let (mut file, rules) = match (store.load_clock(), store.load_auto()) {
        (Ok(f), Ok(a)) => (f, a.rules),
        (Err(e), _) | (_, Err(e)) => return Outcome::Problem(msg!("clock-cant-read", why = e.to_string())),
    };
    let Some(found) = file.missed.iter().find(|m| m.at == at && m.minute == missed_minute).cloned() else { return Outcome::Nothing };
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
        assert_eq!(store.load_clock().unwrap().holding.unwrap().rule.profile, "late");
        assert_ne!(sp.state().sound(), before);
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
        assert_eq!(store.load_clock().unwrap().holding.unwrap().rule.profile, "film");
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
    fn an_end_out_of_reach_keeps_no_miss_and_the_note_stays_for_the_next_open() {
        let (sp, store) = rig(&["any 21:00-23:00 late"]);
        apply_due(&sp, &store, at(21, 0), now());
        sp.fail_reads(true);
        let out = apply_due(&sp, &store, at(23, 0), now());
        assert!(matches!(out, Outcome::Away(_)), "{out:?}");
        assert!(store.load_clock().unwrap().missed.is_empty());
        assert!(store.note_text(&room(&sp)).is_some(), "the note is how the next open puts it back");
        assert!(!holds(&store, &room(&sp), at(23, 30)), "its time is over: opening the window may put it back");
        sp.fail_reads(false);
        assert!(matches!(recover::recover(&sp, &store), recover::Looked::Said(_)));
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
}
