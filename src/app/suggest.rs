//! A suggestion from the newest saved measurement. It reads saved files and the speaker's settings and never plays
//! anything. Trying the suggestion is a separate call that a person asks for, and it keeps an undo step.

use super::control;
use super::ports::{CurveStore, Speaker, Store};
use crate::domain::suggest::{age_days, judge, measure_again, Suggestion, Surface, Verdict};
use crate::domain::{Player, State, Value};
use crate::i18n::msg;
use crate::R;

pub struct Suggested {
    /// When the measurement was made (seconds since 1970), as the file says.
    pub when: u64,
    /// How many whole days ago that was. None for a file with no date (the demo).
    pub age_days: Option<u64>,
    pub verdict: Verdict,
}

/// What the newest saved measurement of this room says to try, for the speaker in this state. Only a measurement made
/// in this room counts (its unit id is in the file): one from another room says nothing about this one, and a file from
/// before the room was kept cannot say, so neither is used. Any setting measured counts, Trueplay or another. When a
/// newer file could not be read it refuses to use an older one, which may no longer describe the room.
pub fn suggest_saved(store: &dyn CurveStore, st: &State, here: &Player, now: u64) -> R<Suggested> {
    let (found, skipped) = store.recent(1);
    if !skipped.is_empty() {
        let skips: String = skipped.iter().map(|s| format!("{s}\n")).collect();
        return Err(format!("{} {}", msg!("suggest-skipped", skips = skips), measure_again(Surface::Command)).into());
    }
    if found.is_empty() {
        return Err(msg!("suggest-none-saved", command = "sonostune measure").into());
    }
    let Some(curve) = store.newest_where(&|c| !c.room.is_empty() && c.room == here.uuid) else {
        return Err(format!("{} {}", msg!("suggest-other-room", room = here.room.as_str()), measure_again(Surface::Command)).into());
    };
    Ok(Suggested { when: curve.when, age_days: (curve.when > 0).then(|| age_days(curve.when, now)), verdict: judge(&curve, st) })
}

/// Try the suggestion: the setting goes to the suggested level, and the sound from before is kept so that undo puts it
/// back. Refused, with nothing changed, when the setting is no longer where the suggestion started from.
pub fn try_it(sp: &dyn Speaker, store: &dyn Store, s: &Suggestion) -> R<String> {
    let now = sp.read()?;
    if now.value(s.setting) != Some(Value::Level(s.from)) {
        return Err(msg!("suggest-moved", name = s.setting.name()).into());
    }
    control::change(sp, store, s.setting, s.value(), true)
}

/// What was asked for and what was done: the verdict, and what trying it changed (only when it was asked for and there was
/// something to try).
pub struct Outcome {
    pub suggested: Suggested,
    pub tried: Option<String>,
}

/// The suggestion for this speaker, and with `try_now` the step itself. Asking only reads; trying keeps an undo step.
pub fn run<S: Store + CurveStore>(sp: &dyn Speaker, store: &S, try_now: bool) -> R<Outcome> {
    let suggested = suggest_saved(store, &sp.read()?, sp.player(), super::recover::unix_now())?;
    let tried = match (&suggested.verdict, try_now) {
        (Verdict::Try(s), true) => Some(try_it(sp, store, s)?),
        _ => None,
    };
    Ok(Outcome { suggested, tried })
}

/// What to say after the suggestion was tried: what changed, and how to take it back.
pub fn tried_text(changed: &str) -> String {
    msg!("suggest-tried", change = changed, command = "sonostune undo")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeSpeaker, MemStore};
    use crate::domain::measurement::{Band, Curve};
    use crate::domain::{Change, Setting};

    /// A saved measurement of the tuned speaker as it is, with a bump (or none) in the bass.
    fn saved(store: &MemStore, when: u64, bass_db: f64, wobble: f64) {
        saved_with(store, when, bass_db, wobble, crate::domain::measurement::dials_of(&tuned().read().unwrap()));
    }

    fn saved_with(store: &MemStore, when: u64, bass_db: f64, wobble: f64, dials: Vec<(Setting, i64)>) {
        let band = |hz: f64| {
            let level = if hz < 90.0 { bass_db } else { 0.0 };
            let raw = level - 10.0 * (hz / 1000.0).log10();
            Band { hz, on_db: raw, off_db: raw, diff_db: 0.0, null_db: wobble / 2.0, ci_db: wobble, snr_db: 20.0 }
        };
        let bands = crate::domain::measurement::band_centres(48_000).into_iter().map(band).collect();
        let c = Curve { bands, offset_db: 0.0, pairs: 4, secs: 10.0, vol: 12, mic: "Fake Mic".into(), mic_sr: 48_000, when, change: Change::trueplay(), dials, software: String::new(), room: here().uuid, seat: String::new(), file: None };
        store.save_curve(&c).unwrap();
    }

    /// The day the made-up measurements were made (their `when` is small, so "now" is made to match).
    const NOW: u64 = 5;

    fn here() -> crate::domain::Player {
        tuned().player().clone()
    }

    fn tuned() -> FakeSpeaker {
        let sp = FakeSpeaker::new();
        sp.edit(|s| {
            s.trueplay = crate::domain::Trueplay::On;
            s.sub = 2;
        });
        sp
    }

    #[test]
    fn a_clear_bump_in_the_newest_measurement_is_one_suggestion_and_nothing_is_changed() {
        let (store, sp) = (MemStore::default(), tuned());
        saved(&store, 1, 0.0, 0.5);
        saved(&store, 2, 6.0, 0.5);
        let before = sp.read().unwrap();
        let got = suggest_saved(&store, &before, &here(), NOW).unwrap();
        assert_eq!(got.when, 2, "the newest one");
        let Verdict::Try(s) = got.verdict else { panic!("{:?}", got.verdict) };
        assert_eq!((s.setting, s.from, s.to), (Setting::Sub, 2, 0));
        assert!(sp.writes().is_empty(), "reading a suggestion changes nothing");
        assert_eq!(sp.read().unwrap().sub, 2);
    }

    #[test]
    fn a_flat_or_noisy_measurement_gives_no_suggestion() {
        let (store, sp) = (MemStore::default(), tuned());
        saved(&store, 1, 0.0, 0.5);
        assert_eq!(suggest_saved(&store, &sp.read().unwrap(), &here(), NOW).unwrap().verdict, Verdict::Flat);
        saved(&store, 2, 6.0, 8.0);
        assert_eq!(suggest_saved(&store, &sp.read().unwrap(), &here(), NOW).unwrap().verdict, Verdict::Noisy);
    }

    #[test]
    fn without_a_saved_measurement_it_says_how_to_make_one() {
        let e = suggest_saved(&MemStore::default(), &tuned().read().unwrap(), &here(), NOW).err().expect("none saved").to_string();
        assert!(e.contains("no saved measurement") && e.contains("sonostune measure"), "{e}");
    }

    #[test]
    fn an_old_measurement_still_works_and_says_how_old_it_is() {
        let (store, sp) = (MemStore::default(), tuned());
        saved(&store, 1_000, 6.0, 0.5);
        let day = 86_400;
        let young = suggest_saved(&store, &sp.read().unwrap(), sp.player(), 1_000 + 29 * day).unwrap();
        assert_eq!(young.age_days, Some(29));
        assert!(matches!(young.verdict, Verdict::Try(_)));
        let old = suggest_saved(&store, &sp.read().unwrap(), sp.player(), 1_000 + 45 * day).unwrap();
        assert_eq!(old.age_days, Some(45));
        assert!(matches!(old.verdict, Verdict::Try(_)), "still a suggestion");
        assert!(crate::domain::suggest::age_note(old.when, 1_000 + 45 * day, Surface::Command).unwrap().contains("45 days old"));
    }

    #[test]
    fn only_a_measurement_of_this_room_is_used() {
        let (store, sp) = (MemStore::default(), tuned());
        saved(&store, 1, 6.0, 0.5);
        // a newer one from another room, and a newer one from before the room was kept
        let dials = crate::domain::measurement::dials_of(&sp.read().unwrap());
        for (when, room) in [(2, "RINCON_OTHER01400"), (3, "")] {
            let c = Curve { bands: Vec::new(), offset_db: 0.0, pairs: 4, secs: 10.0, vol: 12, mic: String::new(), mic_sr: 48_000, when, change: Change::trueplay(), dials: dials.clone(), software: String::new(), room: room.into(), seat: String::new(), file: None };
            store.save_curve(&c).unwrap();
        }
        let got = suggest_saved(&store, &sp.read().unwrap(), sp.player(), NOW).unwrap();
        assert_eq!(got.when, 1, "the newest of this room, not the newest saved");
        assert!(matches!(got.verdict, Verdict::Try(_)));
        // nothing from this room: another room's does not stand in for it, and the message says to measure this room
        let other = MemStore::default();
        let c = Curve { bands: Vec::new(), offset_db: 0.0, pairs: 4, secs: 10.0, vol: 12, mic: String::new(), mic_sr: 48_000, when: 5, change: Change::trueplay(), dials, software: String::new(), room: String::new(), seat: String::new(), file: None };
        other.save_curve(&c).unwrap();
        other.save_curve(&Curve { when: 6, room: "RINCON_OTHER01400".into(), ..c }).unwrap();
        let e = suggest_saved(&other, &sp.read().unwrap(), sp.player(), NOW).err().expect("refused").to_string();
        assert!(e.contains(&sp.player().room) && e.contains("Measure") && e.contains("sonostune measure") && !e.contains("no saved measurement"), "{e}");
        assert!(sp.writes().is_empty());
    }

    #[test]
    fn a_newer_file_that_cannot_be_read_stops_an_older_one_from_being_used() {
        let store = MemStore::default();
        saved(&store, 1, 6.0, 0.5);
        store.unreadable.lock().unwrap().push("Skipped trueplay-9.csv: broken.".into());
        let e = suggest_saved(&store, &tuned().read().unwrap(), &here(), NOW).err().expect("refused").to_string();
        assert!(e.contains("Skipped trueplay-9.csv") && e.contains("could not be read") && e.contains("sonostune measure"), "{e}");
    }

    #[test]
    fn a_dial_that_moved_since_the_measurement_is_not_suggested_from() {
        let (store, sp) = (MemStore::default(), tuned());
        saved(&store, 1, 6.0, 0.5);
        sp.edit(|s| s.trueplay = crate::domain::Trueplay::Off);
        let got = suggest_saved(&store, &sp.read().unwrap(), &here(), NOW).unwrap();
        assert_eq!(got.verdict, Verdict::Changed(Setting::Trueplay));
    }

    #[test]
    fn trying_it_changes_one_setting_and_undo_takes_it_back() {
        let (store, sp, mem) = (MemStore::default(), tuned(), MemStore::default());
        saved(&store, 1, 6.0, 0.5);
        let Verdict::Try(s) = suggest_saved(&store, &sp.read().unwrap(), &here(), NOW).unwrap().verdict else { panic!("a suggestion") };
        let said = try_it(&sp, &mem, &s).unwrap();
        assert!(said.contains("sub"), "{said}");
        assert_eq!(sp.writes(), vec![Setting::Sub], "only the one setting");
        assert_eq!(sp.read().unwrap().sub, 0);
        control::undo(&sp, &mem).unwrap();
        assert_eq!(sp.read().unwrap().sub, 2, "undo puts it back");
        let text = tried_text(&said);
        assert!(text.contains("sonostune undo") && text.contains("Measure again"), "{text}");
    }

    #[test]
    fn run_only_tries_when_asked_and_only_when_there_is_something_to_try() {
        let (store, sp) = (MemStore::default(), tuned());
        saved(&store, 1, 6.0, 0.5);
        let asked = run(&sp, &store, false).unwrap();
        assert!(matches!(asked.suggested.verdict, Verdict::Try(_)) && asked.tried.is_none());
        assert!(sp.writes().is_empty(), "asking never writes");
        let flat = MemStore::default();
        saved(&flat, 1, 0.0, 0.5);
        let o = run(&sp, &flat, true).unwrap();
        assert!(o.tried.is_none() && o.suggested.verdict == Verdict::Flat, "nothing to try, so nothing is changed");
        assert!(sp.writes().is_empty());
        let o = run(&sp, &store, true).unwrap();
        assert!(o.tried.is_some());
        assert_eq!(sp.writes(), vec![Setting::Sub]);
    }

    #[test]
    fn trying_twice_is_refused_so_undo_always_reaches_the_original() {
        let (store, sp, mem) = (MemStore::default(), tuned(), MemStore::default());
        saved(&store, 1, 6.0, 0.5);
        let first = run(&sp, &store, true).unwrap();
        assert!(first.tried.is_some() && sp.read().unwrap().sub == 0);
        // the measurement no longer describes the speaker: no second step, and nothing written
        let second = run(&sp, &store, true).unwrap();
        assert_eq!(second.suggested.verdict, Verdict::Changed(Setting::Sub));
        assert!(second.tried.is_none());
        assert_eq!(sp.writes(), vec![Setting::Sub], "one write in all");
        // a stale Suggestion handed to try_it directly is refused too
        let Verdict::Try(s) = first.suggested.verdict else { panic!("a suggestion") };
        assert!(try_it(&sp, &mem, &s).is_err());
        control::undo(&sp, &mem).ok();
    }

    #[test]
    fn a_measurement_made_with_other_dials_than_the_speaker_has_now_is_not_used() {
        let (store, sp) = (MemStore::default(), tuned());
        saved(&store, 1, 6.0, 0.5);
        for edit in [|s: &mut State| s.bass = 3, |s: &mut State| s.treble = -2, |s: &mut State| s.sub = 7] {
            let fresh = tuned();
            fresh.edit(edit);
            let said = suggest_saved(&store, &fresh.read().unwrap(), &here(), NOW).unwrap().verdict;
            assert!(matches!(said, Verdict::Changed(_)), "{said:?}");
        }
        assert!(matches!(suggest_saved(&store, &sp.read().unwrap(), &here(), NOW).unwrap().verdict, Verdict::Try(_)));
    }

    #[test]
    fn it_refuses_when_the_dial_is_no_longer_where_the_suggestion_started() {
        let (store, sp, mem) = (MemStore::default(), tuned(), MemStore::default());
        saved(&store, 1, 6.0, 0.5);
        let Verdict::Try(s) = suggest_saved(&store, &sp.read().unwrap(), &here(), NOW).unwrap().verdict else { panic!("a suggestion") };
        sp.edit(|st| st.sub = 5);
        let e = try_it(&sp, &mem, &s).expect_err("refused").to_string();
        assert!(e.contains("sub") && e.contains("nothing was changed"), "{e}");
        assert!(sp.writes().is_empty());
        assert_eq!(sp.read().unwrap().sub, 5);
    }

    #[test]
    fn a_speaker_without_a_sub_is_told_to_use_the_bass_dial() {
        let (store, sp) = (MemStore::default(), FakeSpeaker::new().without_surrounds_or_sub());
        sp.edit(|s| {
            s.trueplay = crate::domain::Trueplay::On;
            s.bass = 1;
        });
        saved_with(&store, 1, 6.0, 0.5, crate::domain::measurement::dials_of(&sp.read().unwrap()));
        let Verdict::Try(s) = suggest_saved(&store, &sp.read().unwrap(), &here(), NOW).unwrap().verdict else { panic!("a suggestion") };
        assert_eq!((s.setting, s.to), (Setting::Bass, -1));
    }
}
