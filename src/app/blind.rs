//! A blind listening test as a use case: switch a setting between two values at random while the person's own music
//! plays, ask which they prefer, and only at the end say which was which. It plays nothing and starts nothing. The
//! setting goes back to what it was on every way out (finished, stopped, failed, panicked, and a kill, through the
//! same note automatic profiles use), unless the person keeps the winner.

use std::sync::atomic::{AtomicBool, Ordering};

use super::coded::{Code, Coded};
use super::ports::{LockOutcome, Speaker, Store};
use super::recover::{self, Recovery};
use super::retry::retry;
use crate::domain::blind::{plan, Answer, Label, Round, Tally, Which, DEFAULT_ROUNDS, MAX_ROUNDS, MIN_ROUNDS};
use crate::domain::change::measurable_settings;
use crate::domain::note::{Job, Note};
use crate::domain::now::clean_text;
use crate::domain::{Change, Family, Kind, Setting, State, Trueplay, Value};
use crate::i18n::{list_comma, msg};
use crate::R;

/// What the person asked for.
#[derive(Clone, Copy, Debug)]
pub struct Opts {
    /// The setting and its two values: the first and the second.
    pub change: Change,
    pub rounds: usize,
    /// Decides which value is A in each round. The same seed gives the same test.
    pub seed: u64,
}

impl Opts {
    pub fn new(change: Change, seed: u64) -> Opts {
        Opts { change, rounds: DEFAULT_ROUNDS, seed }
    }
}

/// The person at the other end: a keyboard in the terminal, a script in a test.
pub trait Judge {
    /// One round. Call `hear` with A, then B (as often as the person wants), then say what they preferred.
    /// None: they want to stop.
    fn judge(&mut self, round: usize, rounds: usize, hear: &mut dyn FnMut(Label) -> R<()>) -> R<Option<Answer>>;
    /// The test begins: nothing has been changed yet. Say what it will do. `was` is what the setting is now, and where it goes back to.
    fn start(&mut self, change: &Change, was: Value, room: &str, rounds: usize);
    /// The music stopped before this round. Say so and wait. True once it plays again, false to stop the test.
    fn silent(&mut self, round: usize) -> R<bool>;
    /// The test is over and the setting is still on the last value heard. Show the reveal and, when there is a winner,
    /// say whether to keep it. Always false when they stopped early.
    fn finish(&mut self, outcome: &Outcome) -> R<bool>;
}

/// What a test found.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub change: Change,
    /// What the setting was when we started: where it goes back to.
    pub was: Value,
    pub rounds: Vec<Round>,
    pub tally: Tally,
    /// The value with more votes, even when that could be luck. None for a tie, for no difference heard, and for a test that
    /// was stopped.
    pub leading: Option<Value>,
    /// The lead is small enough for luck to give it (see `Tally::could_be_luck`): no preference is named.
    pub could_be_luck: bool,
    /// The value that was preferred, more than luck would give. The only one that is offered to keep.
    pub winner: Option<Value>,
    pub stopped: bool,
    /// The winner stays on the speaker. False: the setting is back to `was`.
    pub kept: bool,
}

/// The rounds asked for are checked before the speaker is touched.
pub fn check_rounds(rounds: usize) -> Result<(), String> {
    if (MIN_ROUNDS..=MAX_ROUNDS).contains(&rounds) {
        Ok(())
    } else if rounds < MIN_ROUNDS {
        Err(msg!("blind-too-few-rounds", rounds = (rounds as i64), min = (MIN_ROUNDS as i64), max = (MAX_ROUNDS as i64)))
    } else {
        Err(msg!("blind-bad-rounds", min = (MIN_ROUNDS as i64), max = (MAX_ROUNDS as i64)))
    }
}

/// The setting a person named, with the two values to compare: none for a switch, two numbers for a level. Refused
/// before the speaker is asked anything, with what to type instead.
pub fn parse(setting: Setting, values: &[String]) -> Result<Change, String> {
    let name = setting.name();
    let names: Vec<String> = measurable_settings().iter().map(|s| s.name()).collect();
    let not_able = || msg!("blind-not-able", name = name.as_str(), list = list_comma(&names), command = "sonostune blind loudness", help = "sonostune blind --help");
    let command = |a: &str, b: &str| format!("sonostune blind {} {a} {b}", setting.key());
    match setting.kind() {
        _ if !crate::domain::change::measurable(setting) => Err(not_able()),
        Kind::Switch if !values.is_empty() => Err(msg!("blind-values-for-switch", name = name.as_str())),
        Kind::Switch => Ok(Change { setting, first: Value::On(false), second: Value::On(true) }),
        Kind::Level { min, max } => {
            let example = if min <= 0 && max >= 4 { command("0", "4") } else { command(&min.to_string(), &max.to_string()) };
            if values.is_empty() {
                return Err(msg!("blind-values-needed", name = name.as_str(), min = min, max = max, command = example));
            }
            let numbers: Vec<Option<i64>> = values.iter().map(|t| t.trim().parse::<i64>().ok()).collect();
            match numbers[..] {
                [Some(a), Some(b)] => Change::levels(setting, a, b),
                _ => Err(msg!("blind-values-two", raw = values.join(" "), command = example)),
            }
        }
        _ => Err(not_able()),
    }
}

/// Is something playing that the person can hear? Music from anything but the TV input, or sound from the TV.
fn is_playing(st: &State) -> bool {
    let tv_sound = st.caps.tv && !matches!(st.format.family(), Family::Silent);
    let music = st.transport == "PLAYING" && !(st.now_is_tv || st.now.is_empty());
    tv_sound || music
}

/// Why the test can't start: the speaker lacks the setting, can't say what it is now, is muted, or plays nothing.
/// Checked before anything is written.
pub fn preflight(st: &State, room: &str, change: &Change) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let name = change.setting.name();
    if change.setting == Setting::Trueplay && st.trueplay == Trueplay::NotTuned {
        return Err(crate::domain::setting::not_tuned().into());
    }
    if let Some(why) = st.missing(change.setting) {
        return Err(msg!("blind-setting-missing", name = name, why = why).into());
    }
    if st.value(change.setting).is_none() {
        return Err(msg!("blind-cant-read", name = name).into());
    }
    if st.mute {
        return Err(if cfg!(target_os = "android") { msg!("blind-muted-phone") } else { msg!("blind-muted", command = "sonostune unmute") }.into());
    }
    if !is_playing(st) {
        return Err(Coded::boxed(Code::NothingPlaying, msg!("blind-nothing-playing", room = clean_text(room))));
    }
    Ok(())
}

/// The value behind a letter in a round: A is the second value when the plan says so, and B is the other.
fn value_of(change: &Change, a_is_second: bool, label: Label) -> Value {
    match (label, a_is_second) {
        (Label::A, true) | (Label::B, false) => change.second,
        _ => change.first,
    }
}

/// Run the test. `log` gets short lines about the room, never a value before the reveal.
pub fn blind(sp: &dyn Speaker, store: &dyn Store, o: &Opts, cancel: &AtomicBool, judge: &mut dyn Judge, log: &mut dyn FnMut(&str)) -> R<Outcome> {
    check_rounds(o.rounds)?;
    run_rounds(sp, store, o, cancel, judge, log)
}

/// The test itself, for any number of rounds: the minimum is a rule of `blind`, which says it before anything is touched.
fn run_rounds(sp: &dyn Speaker, store: &dyn Store, o: &Opts, cancel: &AtomicBool, judge: &mut dyn Judge, log: &mut dyn FnMut(&str)) -> R<Outcome> {
    if let Some(why) = o.change.problem() {
        return Err(why.into());
    }
    let uuid = sp.player().uuid.clone();
    let room = clean_text(&sp.player().room);
    // one thing at a time in a room: a measurement or automatic profiles would move the same settings
    let _lock = match super::service::lock_for_job(store, &uuid)? {
        LockOutcome::Got(l) => l,
        LockOutcome::HeldHere => return Err(msg!("blind-busy-here").into()),
        LockOutcome::HeldElsewhere => return Err(msg!("blind-busy-elsewhere", room = room.as_str()).into()),
    };
    // a clock rule's profile that is on stays on: this would have to put it back first
    if let Some(said) = recover::held_by_clock(sp, store) {
        return Err(said.into());
    }
    // a note from a run that died comes first: its setting is put back before we look at it again
    match recover::recover_locked(sp, store) {
        Recovery::Nothing | Recovery::Done(None) => {}
        Recovery::Done(Some(said)) => log(&said),
        Recovery::Pending(said) => return Err(msg!("blind-pending", said = said).into()),
    }
    let before = sp.read()?;
    preflight(&before, &room, &o.change)?;
    let setting = o.change.setting;
    let Some(was) = before.value(setting) else { return Err(msg!("blind-cant-read", name = setting.name()).into()) };
    if cancel.load(Ordering::SeqCst) {
        return Err(msg!("blind-stopped-early").into());
    }
    // written before the first change and taken away once the setting is back: a kill in between is put right at the next start
    let note = Note {
        room: uuid.clone(),
        name: room.clone(),
        since: recover::unix_now(),
        job: Job::Auto { before: vec![(setting, was)], wrote: vec![(setting, o.change.first), (setting, o.change.second)], group: None, played: None },
    };
    // without the note a kill could leave the setting switched, so nothing is changed
    if let Err(e) = store.save_note(&note) {
        return Err(msg!("blind-no-note", why = e.to_string()).into());
    }
    judge.start(&o.change, was, &room, o.rounds);

    let order = plan(o.rounds, o.seed);
    let mut done: Vec<Round> = Vec::new();
    let mut stopped = false;
    let mut kept = false;
    let mut outcome: Option<Outcome> = None;
    // whatever happens inside, including a bug that panics, we get here and put the setting back
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> R<()> {
        'rounds: for (i, &a_second) in order.iter().enumerate() {
            // never a round in silence: if the music stopped, wait for the person
            loop {
                if cancel.load(Ordering::SeqCst) {
                    stopped = true;
                    break 'rounds;
                }
                if is_playing(&sp.read()?) {
                    break;
                }
                if !judge.silent(i + 1)? {
                    stopped = true;
                    break 'rounds;
                }
            }
            let said = judge.judge(i + 1, o.rounds, &mut |label| sp.write(setting, value_of(&o.change, a_second, label)))?;
            match said {
                Some(answer) => done.push(Round { a: value_of(&o.change, a_second, Label::A), b: value_of(&o.change, a_second, Label::B), answer }),
                None => {
                    stopped = true;
                    break;
                }
            }
        }
        // a Ctrl-C after the last answer still stops the test: no reveal, no winner, nothing kept
        stopped |= cancel.load(Ordering::SeqCst);
        let tally = Tally::of(&done, o.change.first);
        let leading = if stopped { None } else { tally.winner().map(|w| if w == Which::First { o.change.first } else { o.change.second }) };
        let could_be_luck = leading.is_some() && tally.could_be_luck();
        let winner = leading.filter(|_| !could_be_luck);
        let mut out = Outcome { change: o.change, was, rounds: done.clone(), tally, leading, could_be_luck, winner, stopped, kept: false };
        // a Ctrl-C leaves the reveal to whoever called us: they are not at the keyboard to answer
        if !done.is_empty() && !cancel.load(Ordering::SeqCst) {
            kept = judge.finish(&out)? && winner.is_some() && !stopped;
            // a Ctrl-C while the question was open stops the test: the winner is not kept
            if cancel.load(Ordering::SeqCst) {
                (kept, out.stopped, out.leading, out.could_be_luck, out.winner) = (false, true, None, false, None);
            }
        }
        outcome = Some(out);
        Ok(())
    }))
    .unwrap_or_else(|_| Err(msg!("blind-internal").into()));

    // the setting last: the winner when it was kept, otherwise what it was
    let target = match (&outcome, kept) {
        (Some(Outcome { winner: Some(w), .. }), true) => *w,
        _ => was,
    };
    if target != was {
        // so that undo goes back to what it was
        let _ = store.save_undo(&uuid, &before.sound());
    }
    let _ = retry(|| sp.write(setting, target));
    // read it back rather than trust the write
    let not_back = match sp.read().ok().and_then(|s| s.value(setting)) {
        Some(v) if v == target => None,
        Some(v) => Some(msg!("blind-not-back", name = setting.name(), got = setting.shown(v), want = setting.shown(target))),
        None => Some(msg!("blind-not-verified", name = setting.name(), want = setting.shown(target))),
    };
    if not_back.is_none() {
        if let Err(e) = store.clear_note(&uuid) {
            log(&msg!("blind-note-stays", why = e.to_string()));
        }
    }
    match (run, not_back) {
        (Ok(()), None) => Ok(Outcome { kept: target != was, ..outcome.expect("a finished run has an outcome") }),
        (Ok(()), Some(problem)) => Err(problem.into()),
        (Err(e), None) => Err(e),
        (Err(e), Some(problem)) => Err(format!("{} {problem}", crate::i18n::sentence(&e.to_string())).into()),
    }
}

/// The reveal, one line each: what every round was, the votes, and the verdict.
pub fn reveal(out: &Outcome) -> Vec<String> {
    let s = out.change.setting;
    let mut lines: Vec<String> = out
        .rounds
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let pick = match r.answer {
                Answer::Prefer(Label::A) => "a",
                Answer::Prefer(Label::B) => "b",
                Answer::Same => "same",
            };
            msg!("blind-round", round = (i as i64 + 1), pick = pick, a = s.shown(r.a), b = s.shown(r.b))
        })
        .collect();
    lines.push(msg!(
        "blind-tally",
        first = s.shown(out.change.first),
        first_votes = (out.tally.first as i64),
        second = s.shown(out.change.second),
        second_votes = (out.tally.second as i64),
        same = (out.tally.same as i64)
    ));
    lines.push(match (out.winner, out.stopped) {
        (Some(w), _) => msg!("blind-winner", name = s.name(), value = s.shown(w)),
        (None, true) => msg!("blind-no-winner-stopped"),
        (None, false) => match out.leading {
            Some(v) if out.could_be_luck => msg!("blind-no-preference", votes = (out.tally.first.max(out.tally.second) as i64), of = (out.tally.votes() as i64), value = s.shown(v)),
            _ => msg!("blind-no-winner-tie"),
        },
    });
    lines
}

/// Where the setting ended up, with how to go back when the winner was kept.
pub fn closing(out: &Outcome) -> String {
    let s = out.change.setting;
    if out.kept {
        let now = out.winner.map(|w| s.shown(w)).unwrap_or_default();
        msg!("blind-is-kept", name = s.name(), value = now, was = s.shown(out.was), command = "sonostune undo")
    } else {
        msg!("blind-is-back", name = s.name(), was = s.shown(out.was))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeSpeaker, MemStore};
    use crate::app::coded::code_of;
    use std::collections::VecDeque;

    /// A person who prefers one value (or says what is scripted), and who checks that A and B really are what the plan says.
    struct Script {
        seed: u64,
        rounds: usize,
        change: Change,
        sp: std::sync::Arc<FakeSpeaker>,
        /// Prefer this value in every round; None: no difference.
        likes: Option<Value>,
        keep: bool,
        /// Answers to give instead of `likes`; None in the list stops.
        scripted: Option<VecDeque<Option<Answer>>>,
        panic_in_round: Option<usize>,
        cancel_in_round: Option<(usize, std::sync::Arc<AtomicBool>)>,
        break_writes_at_finish: bool,
        finished: Option<Outcome>,
        heard: Vec<(usize, Label, Value)>,
        started: Option<(Value, String, usize)>,
        /// The music stops after this round's answer.
        stop_music_after: Option<usize>,
        /// What the person does when told the music stopped: start it again (true) or stop the test.
        resume_music: bool,
        silent_calls: Vec<usize>,
        /// Ctrl-C comes right after this round's answer.
        cancel_after_round: Option<(usize, std::sync::Arc<AtomicBool>)>,
        /// Ctrl-C comes while the question about keeping is open.
        cancel_in_finish: Option<std::sync::Arc<AtomicBool>>,
    }

    fn script(sp: &std::sync::Arc<FakeSpeaker>, change: Change, seed: u64, rounds: usize) -> Script {
        Script { seed, rounds, change, sp: sp.clone(), likes: None, keep: false, scripted: None, panic_in_round: None, cancel_in_round: None, break_writes_at_finish: false, finished: None, heard: vec![], started: None, stop_music_after: None, resume_music: true, silent_calls: vec![], cancel_after_round: None, cancel_in_finish: None }
    }

    impl Judge for Script {
        fn judge(&mut self, round: usize, rounds: usize, hear: &mut dyn FnMut(Label) -> R<()>) -> R<Option<Answer>> {
            assert_eq!(rounds, self.rounds);
            let a_second = plan(self.rounds, self.seed)[round - 1];
            hear(Label::A)?;
            let a_now = self.sp.state().value(self.change.setting).unwrap();
            assert_eq!(a_now, value_of(&self.change, a_second, Label::A));
            self.heard.push((round, Label::A, a_now));
            hear(Label::B)?;
            let b_now = self.sp.state().value(self.change.setting).unwrap();
            assert_ne!(a_now, b_now, "A and B are two different values");
            self.heard.push((round, Label::B, b_now));
            if self.panic_in_round == Some(round) {
                panic!("a bug in the judge");
            }
            if let Some((r, flag)) = &self.cancel_in_round {
                if *r == round {
                    flag.store(true, Ordering::SeqCst);
                    return Ok(None);
                }
            }
            if self.stop_music_after == Some(round) {
                self.sp.edit(|s| s.transport = "STOPPED".into());
            }
            if let Some((r, flag)) = &self.cancel_after_round {
                if *r == round {
                    flag.store(true, Ordering::SeqCst);
                }
            }
            if let Some(list) = &mut self.scripted {
                return Ok(list.pop_front().flatten());
            }
            Ok(Some(match self.likes {
                Some(v) if v == a_now => Answer::Prefer(Label::A),
                Some(_) => Answer::Prefer(Label::B),
                None => Answer::Same,
            }))
        }
        fn start(&mut self, _change: &Change, was: Value, room: &str, rounds: usize) {
            self.started = Some((was, room.to_string(), rounds));
        }
        fn silent(&mut self, round: usize) -> R<bool> {
            self.silent_calls.push(round);
            if self.resume_music {
                self.sp.edit(|s| s.transport = "PLAYING".into());
            }
            Ok(self.resume_music)
        }
        fn finish(&mut self, outcome: &Outcome) -> R<bool> {
            self.finished = Some(outcome.clone());
            if let Some(flag) = &self.cancel_in_finish {
                flag.store(true, Ordering::SeqCst);
            }
            if self.break_writes_at_finish {
                self.sp.fail_all_writes(true);
            }
            Ok(self.keep)
        }
    }

    fn playing() -> std::sync::Arc<FakeSpeaker> {
        let sp = std::sync::Arc::new(FakeSpeaker::new());
        sp.edit(|s| {
            s.now = "Some Song".into();
            s.now_is_tv = false;
        });
        sp
    }

    fn loudness() -> Change {
        Change::parse(Setting::Loudness, None).unwrap()
    }

    fn run(sp: &FakeSpeaker, store: &MemStore, o: &Opts, j: &mut Script) -> R<Outcome> {
        let cancel = AtomicBool::new(false);
        // few rounds are refused by `blind` (tested below); these tests are about what the rounds do, so they may be three
        run_rounds(sp, store, o, &cancel, j, &mut |_| {})
    }

    fn opts(change: Change, rounds: usize, seed: u64) -> Opts {
        Opts { change, rounds, seed }
    }

    #[test]
    fn a_finished_test_puts_the_setting_back_and_reveals_which_was_which() {
        let (sp, store) = (playing(), MemStore::default());
        let c = loudness();
        let was = sp.state().loudness;
        assert!(was, "the fake starts with loudness on");
        let mut j = script(&sp, c, 7, 5);
        j.likes = Some(Value::On(false));
        let out = run(&sp, &store, &opts(c, 5, 7), &mut j).unwrap();
        assert_eq!(out.rounds.len(), 5);
        assert_eq!(out.tally.first, 5);
        assert_eq!(out.winner, Some(Value::On(false)));
        assert!(!out.kept && !out.stopped);
        assert_eq!(sp.state().loudness, was);
        assert_eq!(store.note_count(), 0, "the note is gone once everything is back");
        // it only changed the setting: nothing was played, stopped or switched
        assert!(sp.actions().is_empty(), "{:?}", sp.actions());
        assert!(sp.writes().iter().all(|s| *s == Setting::Loudness));
        // every round shows one of each value behind A and B
        assert!(out.rounds.iter().all(|r| r.a != r.b));
        let text = reveal(&out).join("\n");
        assert!(text.contains("Round 1") && text.contains("Votes for off: 5") && text.contains("You preferred loudness at off"), "{text}");
        assert_eq!(closing(&out), "loudness is back to on.");
        assert_eq!(j.started, Some((Value::On(true), "Fake Room".to_string(), 5)), "told what it will do before the first change");
    }

    #[test]
    fn the_same_seed_gives_the_same_test_and_the_values_are_not_named_before_the_reveal() {
        let c = parse(Setting::Sub, &["0".to_string(), "4".to_string()]).unwrap();
        let mut seen = Vec::new();
        for _ in 0..2 {
            let (sp, store) = (playing(), MemStore::default());
            let mut j = script(&sp, c, 99, 6);
            j.likes = Some(Value::Level(4));
            let mut lines = Vec::new();
            let cancel = AtomicBool::new(false);
            let out = blind(&*sp, &store, &opts(c, 6, 99), &cancel, &mut j, &mut |l| lines.push(l.to_string())).unwrap();
            assert!(lines.iter().all(|l| !l.contains("+4") && !l.contains("+0")), "{lines:?}");
            seen.push((j.heard.clone(), out.rounds.clone()));
        }
        assert_eq!(seen[0], seen[1]);
        // half the rounds have the second value as A
        let a_is_four = seen[0].1.iter().filter(|r| r.a == Value::Level(4)).count();
        assert_eq!(a_is_four, 3);
    }

    #[test]
    fn keeping_the_winner_leaves_it_on_the_speaker_with_an_undo_step() {
        let (sp, store) = (playing(), MemStore::default());
        let c = Change::levels(Setting::Bass, -2, 3).unwrap();
        let was = sp.state().bass;
        let mut j = script(&sp, c, 3, 5);
        j.likes = Some(Value::Level(3));
        j.keep = true;
        let out = run(&sp, &store, &opts(c, 5, 3), &mut j).unwrap();
        assert!(out.kept);
        assert_eq!(out.winner, Some(Value::Level(3)));
        assert_eq!(sp.state().bass, 3);
        assert_eq!(store.note_count(), 0);
        let undo = store.load_undo(&sp.player().uuid).unwrap().expect("an undo step");
        assert!(undo.contains(&(Setting::Bass, Value::Level(was))));
        assert_eq!(closing(&out), format!("bass stays at +3. To go back to {was:+}, run sonostune undo."));
    }

    #[test]
    fn a_lead_that_luck_can_give_is_no_preference_and_is_not_offered_to_keep() {
        let c = Change::levels(Setting::Bass, -2, 3).unwrap();
        for (first_votes, lucky) in [(3, true), (4, true), (5, false)] {
            let (sp, store) = (playing(), MemStore::default());
            let was = sp.state().bass;
            let mut j = script(&sp, c, 7, 5);
            // the first value gets `first_votes` of the 5 votes, whichever letter it is behind
            let answers: VecDeque<Option<Answer>> = plan(5, 7)
                .iter()
                .enumerate()
                .map(|(i, &a_second)| {
                    let first_letter = if a_second { Label::B } else { Label::A };
                    let other = if first_letter == Label::A { Label::B } else { Label::A };
                    Some(Answer::Prefer(if i < first_votes { first_letter } else { other }))
                })
                .collect();
            j.scripted = Some(answers);
            j.keep = true;
            let out = run(&sp, &store, &opts(c, 5, 7), &mut j).unwrap();
            assert_eq!((out.tally.first, out.tally.second), (first_votes, 5 - first_votes));
            assert_eq!(out.could_be_luck, lucky, "{first_votes} of 5");
            assert_eq!(out.leading, Some(Value::Level(-2)), "the lead is still said");
            assert_eq!(out.winner.is_some(), !lucky);
            assert_eq!(out.kept, !lucky, "a lead that could be luck is never kept, even with --keep");
            assert_eq!(sp.state().bass, if lucky { was } else { -2 });
            let text = reveal(&out).join("\n");
            if lucky {
                assert!(text.contains("No clear preference") && text.contains(&format!("{first_votes} of 5 votes")) && !text.contains("You preferred"), "{text}");
                assert!(text.contains(&format!("Votes for {}: {first_votes}", Setting::Bass.shown(Value::Level(-2)))), "the votes are shown: {text}");
            } else {
                assert!(text.contains("You preferred"), "{text}");
            }
        }
    }

    #[test]
    fn one_vote_among_rounds_with_no_difference_reads_in_the_singular() {
        let c = Change::levels(Setting::Bass, -2, 3).unwrap();
        let (sp, store) = (playing(), MemStore::default());
        let mut j = script(&sp, c, 7, 5);
        let first_letter = if plan(5, 7)[0] { Label::B } else { Label::A };
        let mut answers: VecDeque<Option<Answer>> = VecDeque::new();
        answers.push_back(Some(Answer::Prefer(first_letter)));
        answers.extend((0..4).map(|_| Some(Answer::Same)));
        j.scripted = Some(answers);
        let out = run(&sp, &store, &opts(c, 5, 7), &mut j).unwrap();
        assert_eq!((out.tally.first, out.tally.second, out.tally.same), (1, 0, 4));
        let text = reveal(&out).join("\n");
        assert!(text.contains("1 of 1 vote went to") && !text.contains("1 of 1 votes"), "{text}");
        assert!(text.contains("Run the test again, or trust your ears.") && !text.contains("more rounds"), "{text}");
    }

    #[test]
    fn a_tie_has_no_winner_to_keep_and_the_setting_goes_back() {
        let (sp, store) = (playing(), MemStore::default());
        let c = loudness();
        let mut j = script(&sp, c, 1, 4);
        j.scripted = Some(VecDeque::from([Some(Answer::Prefer(Label::A)), Some(Answer::Prefer(Label::B)), Some(Answer::Same), Some(Answer::Same)]));
        j.keep = true;
        let out = run(&sp, &store, &opts(c, 4, 1), &mut j).unwrap();
        assert_eq!(out.winner, None);
        assert!(!out.kept);
        assert_eq!(out.tally.same, 2);
        assert!(sp.state().loudness);
        assert!(reveal(&out).last().unwrap().contains("tie"));
    }

    #[test]
    fn stopping_with_the_stop_answer_puts_it_back_and_never_keeps() {
        let (sp, store) = (playing(), MemStore::default());
        let c = loudness();
        let mut j = script(&sp, c, 2, 5);
        j.scripted = Some(VecDeque::from([Some(Answer::Prefer(Label::A)), None]));
        j.keep = true;
        let out = run(&sp, &store, &opts(c, 5, 2), &mut j).unwrap();
        assert!(out.stopped && !out.kept);
        assert_eq!(out.rounds.len(), 1);
        assert_eq!(out.winner, None);
        assert!(sp.state().loudness);
        assert_eq!(store.note_count(), 0);
        assert!(reveal(&out).last().unwrap().contains("stopped early"));
    }

    #[test]
    fn a_stop_from_ctrl_c_puts_it_back() {
        let (sp, store) = (playing(), MemStore::default());
        let c = loudness();
        let flag = std::sync::Arc::new(AtomicBool::new(false));
        let mut j = script(&sp, c, 2, 5);
        j.cancel_in_round = Some((2, flag.clone()));
        let out = blind(&*sp, &store, &opts(c, 5, 2), &flag, &mut j, &mut |_| {}).unwrap();
        assert!(out.stopped && !out.kept);
        assert!(j.finished.is_none(), "nobody is asked anything after a Ctrl-C");
        assert!(sp.state().loudness);
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_stop_before_the_first_change_changes_nothing() {
        let (sp, store) = (playing(), MemStore::default());
        let c = loudness();
        let flag = AtomicBool::new(true);
        let mut j = script(&sp, c, 2, 5);
        let e = blind(&*sp, &store, &opts(c, 5, 2), &flag, &mut j, &mut |_| {}).unwrap_err().to_string();
        assert!(e.contains("Nothing was changed"), "{e}");
        assert!(sp.writes().is_empty());
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn music_that_stops_pauses_the_test_and_never_runs_a_round_in_silence() {
        let (sp, store) = (playing(), MemStore::default());
        let c = loudness();
        let mut j = script(&sp, c, 4, 3);
        j.stop_music_after = Some(1);
        let out = run(&sp, &store, &opts(c, 3, 4), &mut j).unwrap();
        assert_eq!(j.silent_calls, vec![2], "asked once, before round 2");
        assert_eq!(out.rounds.len(), 3, "carried on once the music was back");
        assert!(sp.state().loudness);
        assert_eq!(store.note_count(), 0);
        // the person would rather stop than start the music again
        let (sp, store) = (playing(), MemStore::default());
        let mut j = script(&sp, c, 4, 3);
        j.stop_music_after = Some(1);
        j.resume_music = false;
        j.keep = true;
        let out = run(&sp, &store, &opts(c, 3, 4), &mut j).unwrap();
        assert!(out.stopped && !out.kept);
        assert_eq!(out.rounds.len(), 1);
        assert!(j.heard.iter().all(|(r, _, _)| *r == 1), "nothing was played for round 2");
        assert!(sp.state().loudness);
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_clock_rules_profile_that_is_on_is_not_put_back_by_a_blind_test() {
        let (sp, store) = (playing(), MemStore::default());
        store.hold_by_clock(&sp.player().uuid);
        let c = loudness();
        let mut j = script(&sp, c, 1, 3);
        let e = run(&sp, &store, &opts(c, 3, 1), &mut j).unwrap_err().to_string();
        assert!(e.contains("A profile from a clock rule is on") && e.contains("nothing was changed"), "{e}");
        assert!(sp.writes().is_empty());
        assert!(j.started.is_none() && j.heard.is_empty());
        assert_eq!(store.note_count(), 1);
    }

    #[test]
    fn without_a_note_the_test_does_not_start() {
        let (sp, store) = (playing(), MemStore::default());
        store.fail_note_saves.store(true, Ordering::SeqCst);
        let c = loudness();
        let mut j = script(&sp, c, 1, 3);
        let e = run(&sp, &store, &opts(c, 3, 1), &mut j).unwrap_err().to_string();
        assert!(e.contains("nothing was changed") && e.contains("try again"), "{e}");
        assert!(sp.writes().is_empty());
        assert!(j.started.is_none() && j.heard.is_empty());
    }

    #[test]
    fn a_ctrl_c_after_the_last_answer_is_a_stop_and_keeps_nothing() {
        let (sp, store) = (playing(), MemStore::default());
        let c = loudness();
        let flag = std::sync::Arc::new(AtomicBool::new(false));
        let mut j = script(&sp, c, 6, 5);
        j.likes = Some(Value::On(false));
        j.keep = true;
        j.cancel_after_round = Some((5, flag.clone()));
        let out = blind(&*sp, &store, &opts(c, 5, 6), &flag, &mut j, &mut |_| {}).unwrap();
        assert!(out.stopped && !out.kept);
        assert_eq!(out.winner, None);
        assert_eq!(out.rounds.len(), 5);
        assert!(j.finished.is_none(), "no question after a Ctrl-C");
        assert!(sp.state().loudness, "put back");
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_ctrl_c_while_the_keep_question_is_open_keeps_nothing() {
        let (sp, store) = (playing(), MemStore::default());
        let c = loudness();
        let flag = std::sync::Arc::new(AtomicBool::new(false));
        let mut j = script(&sp, c, 6, 5);
        j.likes = Some(Value::On(false));
        j.keep = true;
        j.cancel_in_finish = Some(flag.clone());
        let out = blind(&*sp, &store, &opts(c, 5, 6), &flag, &mut j, &mut |_| {}).unwrap();
        assert!(out.stopped && !out.kept && out.winner.is_none());
        assert!(sp.state().loudness);
        assert_eq!(store.note_count(), 0);
        assert!(store.load_undo(&sp.player().uuid).unwrap().is_none(), "nothing was kept, so no undo step");
    }

    #[test]
    fn a_failed_write_halfway_puts_it_back_and_says_what_failed() {
        let (sp, store) = (playing(), MemStore::default());
        let c = loudness();
        // the first change takes effect and then answers with an error
        sp.fail_after_writing(Setting::Loudness);
        let mut j = script(&sp, c, 5, 3);
        let e = run(&sp, &store, &opts(c, 3, 5), &mut j).unwrap_err().to_string();
        assert!(e.contains("failed"), "{e}");
        assert!(sp.state().loudness, "back to what it was");
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_panic_in_the_middle_puts_it_back() {
        let (sp, store) = (playing(), MemStore::default());
        let c = loudness();
        let mut j = script(&sp, c, 5, 4);
        j.panic_in_round = Some(2);
        let e = run(&sp, &store, &opts(c, 4, 5), &mut j).unwrap_err().to_string();
        assert!(e.contains("internal error"), "{e}");
        assert!(sp.state().loudness);
        assert_eq!(store.note_count(), 0);
        // and a bug right after a change was written
        let sp = playing();
        sp.panic_after_writing(Setting::Loudness);
        let mut j = script(&sp, c, 5, 4);
        let e = run(&sp, &store, &opts(c, 4, 5), &mut j).unwrap_err().to_string();
        assert!(e.contains("internal error"), "{e}");
        assert!(sp.state().loudness);
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_setting_that_will_not_go_back_is_said_and_the_note_puts_it_right_at_the_next_start() {
        let (sp, store) = (playing(), MemStore::default());
        let c = loudness();
        let mut j = script(&sp, c, 5, 3);
        // after the last answer the speaker stops taking writes: the same as a process killed before it could put back
        j.break_writes_at_finish = true;
        j.likes = Some(Value::On(false));
        let e = run(&sp, &store, &opts(c, 3, 5), &mut j).unwrap_err().to_string();
        assert!(e.contains("Set it back in the Sonos app"), "{e}");
        assert_eq!(store.note_count(), 1, "the note stays");
        let left = sp.state().loudness;
        sp.clear_write_failures();
        sp.edit(|s| s.loudness = left);
        let said = recover::recover_locked(&*sp, &store);
        assert!(matches!(said, Recovery::Done(Some(_))), "{said:?}");
        assert!(sp.state().loudness, "recovery put it back");
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_value_the_person_changed_since_is_theirs_after_a_kill() {
        let (sp, store) = (playing(), MemStore::default());
        let c = Change::levels(Setting::Bass, 0, 5).unwrap();
        let mut j = script(&sp, c, 5, 3);
        j.break_writes_at_finish = true;
        let _ = run(&sp, &store, &opts(c, 3, 5), &mut j);
        sp.clear_write_failures();
        sp.edit(|s| s.bass = -7);
        let _ = recover::recover_locked(&*sp, &store);
        assert_eq!(sp.state().bass, -7);
    }

    #[test]
    fn nothing_playing_is_refused_before_anything_is_written() {
        let (sp, store) = (std::sync::Arc::new(FakeSpeaker::new().stopped()), MemStore::default());
        let c = loudness();
        let mut j = script(&sp, c, 1, 3);
        let e = run(&sp, &store, &opts(c, 3, 1), &mut j).unwrap_err();
        assert_eq!(code_of(&*e), Code::NothingPlaying);
        assert!(e.to_string().contains("Start some music first"), "{e}");
        assert!(sp.writes().is_empty() && sp.actions().is_empty());
        assert_eq!(store.note_count(), 0);
        // playing but on the TV input with no sound coming: nothing to hear either
        let idle = std::sync::Arc::new(FakeSpeaker::new());
        let e = run(&idle, &store, &opts(c, 3, 1), &mut script(&idle, c, 1, 3)).unwrap_err();
        assert_eq!(code_of(&*e), Code::NothingPlaying);
    }

    #[test]
    fn sound_from_the_tv_counts_as_playing() {
        let sp = std::sync::Arc::new(FakeSpeaker::new());
        sp.edit(|s| {
            s.caps.tv = true;
            s.format = crate::domain::AudioFormat(0);
        });
        assert!(preflight(&sp.state(), "Den", &loudness()).is_err(), "a TV that sends nothing is not playing");
        sp.edit(|s| s.format = crate::domain::AudioFormat(2));
        assert!(preflight(&sp.state(), "Den", &loudness()).is_ok());
    }

    #[test]
    fn a_speaker_without_the_setting_or_muted_or_untuned_is_refused_and_untouched() {
        let c = Change::levels(Setting::Sub, 0, 4).unwrap();
        let sp = std::sync::Arc::new(FakeSpeaker::new().without_surrounds_or_sub());
        sp.edit(|s| {
            s.now = "Some Song".into();
            s.now_is_tv = false;
        });
        let store = MemStore::default();
        let e = run(&sp, &store, &opts(c, 3, 1), &mut script(&sp, c, 1, 3)).unwrap_err().to_string();
        assert!(e.contains("Can't compare sub") && e.contains("try again"), "{e}");
        assert!(sp.writes().is_empty());
        let sp = playing();
        sp.edit(|s| s.mute = true);
        let e = run(&sp, &store, &opts(loudness(), 3, 1), &mut script(&sp, loudness(), 1, 3)).unwrap_err().to_string();
        assert!(e.contains("muted"), "{e}");
        let sp = playing();
        sp.edit(|s| s.trueplay = Trueplay::NotTuned);
        let t = Change::trueplay();
        assert!(run(&sp, &store, &opts(t, 3, 1), &mut script(&sp, t, 1, 3)).is_err());
        assert!(sp.writes().is_empty());
    }

    #[test]
    fn the_rounds_and_the_values_are_checked_before_the_speaker_is_asked() {
        let (sp, store) = (playing(), MemStore::default());
        let c = loudness();
        for bad in [0, 1, 2, 11, 100] {
            let e = blind(&*sp, &store, &opts(c, bad, 1), &AtomicBool::new(false), &mut script(&sp, c, 1, bad), &mut |_| {}).unwrap_err().to_string();
            assert!(e.contains("5 to 10") && e.contains("try again"), "{bad}: {e}");
            assert_eq!(e.contains("by luck"), bad < 5, "only a number too low says why: {bad}: {e}");
        }
        let one = check_rounds(1).unwrap_err();
        assert!(one.starts_with("1 round is too few") && !one.contains("1 rounds"), "{one}");
        assert!(check_rounds(2).unwrap_err().starts_with("2 rounds are too few"));
        assert!(check_rounds(5).is_ok() && check_rounds(4).is_err() && check_rounds(3).is_err() && check_rounds(10).is_ok());
        assert_eq!(sp.reads(), 0, "the speaker was never read");
        let same = Change { setting: Setting::Loudness, first: Value::On(true), second: Value::On(true) };
        assert!(run(&sp, &store, &opts(same, 3, 1), &mut script(&sp, same, 1, 3)).is_err());
        assert!(sp.writes().is_empty());
    }

    #[test]
    fn the_setting_and_its_values_are_read_with_what_to_type_when_wrong() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(parse(Setting::Loudness, &[]).unwrap(), loudness());
        assert_eq!(parse(Setting::Sub, &v(&["0", "4"])).unwrap().second, Value::Level(4));
        assert_eq!(parse(Setting::Sub, &v(&["-3", "2"])).unwrap().first, Value::Level(-3));
        let e = parse(Setting::Volume, &[]).unwrap_err();
        assert!(e.contains("can't be compared") && e.contains("loudness") && e.contains("try again"), "{e}");
        assert!(e.contains("sonostune blind loudness") && e.contains("sonostune blind --help"), "the way to type it is in the message: {e}");
        let e = parse(Setting::Loudness, &v(&["0", "4"])).unwrap_err();
        assert!(e.contains("on or off") && e.contains("Leave them out"), "{e}");
        let e = parse(Setting::Sub, &[]).unwrap_err();
        assert!(e.contains("sonostune blind sub 0 4") && e.contains("-15 to 15"), "{e}");
        for bad in [v(&["4"]), v(&["0", "4", "8"]), v(&["a", "b"])] {
            let e = parse(Setting::Sub, &bad).unwrap_err();
            assert!(e.contains("two numbers") && e.contains("sonostune blind sub 0 4"), "{bad:?}: {e}");
        }
        assert!(parse(Setting::Sub, &v(&["0", "16"])).is_err());
        assert!(parse(Setting::Sub, &v(&["3", "3"])).is_err());
        // a setting with a smaller range gets an example inside it
        assert!(parse(Setting::Bass, &[]).unwrap_err().contains("sonostune blind bass 0 4"));
    }

    #[test]
    fn a_room_that_something_else_is_using_is_left_alone() {
        let (sp, store) = (playing(), MemStore::default());
        let c = loudness();
        let _held = store.lock_auto(&sp.player().uuid).unwrap().got().unwrap();
        let e = run(&sp, &store, &opts(c, 3, 1), &mut script(&sp, c, 1, 3)).unwrap_err().to_string();
        assert!(e.contains("Something else in sonostune"), "{e}");
        assert!(sp.writes().is_empty());
        // and the lock is let go afterwards
        drop(_held);
        let mut j = script(&sp, c, 1, 3);
        assert!(run(&sp, &store, &opts(c, 3, 1), &mut j).is_ok());
        assert!(store.lock_auto(&sp.player().uuid).unwrap().got().is_some());
    }

    #[test]
    fn the_background_service_is_asked_for_the_room_and_gets_it_back() {
        let (sp, store) = (playing(), MemStore::default());
        let c = loudness();
        let uuid = sp.player().uuid.clone();
        let (done, seen) = crate::app::service::with_service_standing_in(&store, &[uuid.as_str()], || run(&sp, &store, &opts(c, 3, 1), &mut script(&sp, c, 1, 3)));
        assert!(done.is_ok(), "{:?}", done.err().map(|e| e.to_string()));
        assert!(seen.asked && seen.took_back, "asked: {}, took the room back: {}", seen.asked, seen.took_back);
    }

    #[test]
    fn the_test_works_for_on_off_and_for_two_levels() {
        for (setting, values) in [(Setting::Trueplay, vec![]), (Setting::Night, vec![]), (Setting::Loudness, vec![]), (Setting::Treble, vec!["-2".to_string(), "3".to_string()])] {
            let (sp, store) = (playing(), MemStore::default());
            let c = parse(setting, &values).unwrap();
            let was = sp.state().value(setting).unwrap();
            let mut j = script(&sp, c, 11, 3);
            run(&sp, &store, &opts(c, 3, 11), &mut j).unwrap();
            assert_eq!(sp.state().value(setting), Some(was), "{}", setting.key());
        }
    }
}
