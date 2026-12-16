//! The sub helper: step the sub through a few levels, measure each against where it is now, and say which is flattest
//! where the sub and the bar meet. Each step is an ordinary measurement (see measure.rs), so every step puts the sub, the
//! volume and the source back by itself, on every way out. The helper never writes the sub except when the person
//! picks a result.

use std::sync::atomic::{AtomicBool, Ordering};

use super::measure::{measure, measure_staged, stopped_text, MeasureStore, Stage};
use super::ports::{MediaHost, Microphone, Speaker, Store};
use super::recover::{self, Recovery};
use crate::domain::measurement::{Curve, Opts};
use crate::domain::now::clean_text;
use crate::domain::subfit::{judge, Report, Verdict, FROM_HZ, TO_HZ};
use crate::domain::{Change, Kind, Setting, State, Value};
use crate::i18n::{list_comma, msg};
use crate::R;

/// How far from the sub's level to go, and how big a step is. The sub takes -15 to 15.
pub const MAX_RANGE: i64 = 8;
pub const MAX_STEP: i64 = 4;
/// What the command line and the window use when nothing else is asked for.
pub const DEFAULT_SECS: f64 = 8.0;
pub const DEFAULT_PAIRS: usize = 3;
pub const DEFAULT_RANGE: i64 = 4;
pub const DEFAULT_STEP: i64 = 2;

/// What to try: the measurement settings of each step, and which levels.
#[derive(Clone, Debug)]
pub struct Plan {
    /// The settings of every step. Its `change` is ignored: each step makes its own.
    pub opts: Opts,
    /// How far either side of the current level to go.
    pub range: i64,
    pub step: i64,
}

/// What the helper found. Nothing about it has been written to the speaker.
#[derive(Debug)]
pub struct Outcome {
    /// The sub level when we started, and where it is again.
    pub was: i64,
    pub report: Report,
}

fn shown(level: i64) -> String {
    Setting::Sub.shown(Value::Level(level))
}

/// The levels to try besides the current one, lowest first. Refused before the speaker is touched.
pub fn levels(was: i64, range: i64, step: i64) -> Result<Vec<i64>, String> {
    if !(1..=MAX_RANGE).contains(&range) || !(1..=MAX_STEP.min(range)).contains(&step) {
        return Err(msg!("subfit-bad-range", max_range = MAX_RANGE, max_step = MAX_STEP));
    }
    let Kind::Level { min, max } = Setting::Sub.kind() else { return Err(msg!("subfit-bad-range", max_range = MAX_RANGE, max_step = MAX_STEP)) };
    let found: Vec<i64> = (-(range / step)..=range / step).filter(|k| *k != 0).map(|k| was + k * step).filter(|l| (min..=max).contains(l)).collect();
    if found.is_empty() {
        return Err(msg!("subfit-nothing-to-try", now = shown(was)));
    }
    Ok(found)
}

/// The sentence before the noise: what will be tried and for how long.
pub fn intro(room: &str, was: i64, tried: &[i64], noise_secs: f64, vol: i64) -> String {
    let list: Vec<String> = tried.iter().map(|l| shown(*l)).collect();
    msg!("subfit-intro", room = room, now = shown(was), levels = list_comma(&list), noise = format!("{noise_secs:.0}"), vol = vol)
}

/// Total seconds of noise for the plan, for the intro.
pub fn noise_seconds(plan: &Plan, steps: usize) -> f64 {
    steps as f64 * crate::domain::measurement::noise_seconds(&plan.opts)
}

/// A note from a run that died comes first: the sub it left at a stepped level is put back before anything reads what it was.
fn recover_first(sp: &dyn Speaker, notes: &dyn Store, log: &mut dyn FnMut(&str)) -> R<()> {
    match recover::recover_locked(sp, notes) {
        Recovery::Nothing | Recovery::Done(None) => Ok(()),
        Recovery::Done(Some(said)) => {
            log(&said);
            Ok(())
        }
        Recovery::Pending(said) => Err(msg!("measure-pending", said = said).into()),
    }
}

/// Where the helper starts: the speaker as it is after any old note was dealt with, and the levels to try.
/// The person is told these before any noise, so they must come after the recovery, never before it.
pub struct Start {
    pub state: State,
    pub tried: Vec<i64>,
}

/// Recover, then read the speaker, then work out the levels. Refuses a room without a sub.
pub fn start(sp: &dyn Speaker, store: &dyn Store, range: i64, step: i64, log: &mut dyn FnMut(&str)) -> R<Start> {
    recover_first(sp, store, log)?;
    let state = sp.read()?;
    if !state.supports(Setting::Sub) {
        return Err(msg!("subfit-no-sub", room = clean_text(&sp.player().room)).into());
    }
    let tried = levels(state.sub, range, step)?;
    Ok(Start { state, tried })
}

/// The whole helper with real measurements. The caller holds the room's lock and has the person's yes for the noise.
#[allow(clippy::too_many_arguments)]
pub fn fit(
    sp: &dyn Speaker,
    host: &dyn MediaHost,
    store: &dyn MeasureStore,
    open_mic: &mut dyn FnMut() -> R<Box<dyn Microphone>>,
    plan: &Plan,
    cancel: &AtomicBool,
    log: &mut dyn FnMut(&str),
) -> R<Outcome> {
    recover_first(sp, store, log)?;
    fit_with(sp, plan, cancel, log, &mut |change, log| {
        let o = Opts { change, ..plan.opts.clone() };
        measure(sp, host, store, open_mic, &o, cancel, log)
    })
}

/// `fit` for the window: each step says where it is in plain words through `stage` instead of in numbers through `log`.
/// `log` only gets the helper's own lines (which level is next).
#[allow(clippy::too_many_arguments)]
pub fn fit_staged(
    sp: &dyn Speaker,
    host: &dyn MediaHost,
    store: &dyn MeasureStore,
    open_mic: &mut dyn FnMut() -> R<Box<dyn Microphone>>,
    plan: &Plan,
    cancel: &AtomicBool,
    log: &mut dyn FnMut(&str),
    stage: &mut dyn FnMut(Stage),
) -> R<Outcome> {
    recover_first(sp, store, log)?;
    fit_with(sp, plan, cancel, log, &mut |change, _| {
        let o = Opts { change, ..plan.opts.clone() };
        measure_staged(sp, host, store, open_mic, &o, cancel, &mut |_| {}, stage)
    })
}

/// One measurement of a step, for the helper to ask for: the change to make, and where to say what happens.
type Step<'a> = &'a mut dyn FnMut(Change, &mut dyn FnMut(&str)) -> R<Curve>;

/// The helper with the measuring left to `run`, so the verdict can be tested on made-up curves.
pub(super) fn fit_with(
    sp: &dyn Speaker,
    plan: &Plan,
    cancel: &AtomicBool,
    log: &mut dyn FnMut(&str),
    run: Step,
) -> R<Outcome> {
    let st = sp.read()?;
    if !st.supports(Setting::Sub) {
        return Err(msg!("subfit-no-sub", room = clean_text(&sp.player().room)).into());
    }
    let was = st.sub;
    let tried = levels(was, plan.range, plan.step)?;
    let mut curves: Vec<(i64, Curve)> = Vec::new();
    for (i, level) in tried.iter().enumerate() {
        // a stop between two steps ends it before the next noise starts
        if cancel.load(Ordering::SeqCst) {
            return Err(stopped_text().into());
        }
        log(&msg!("subfit-round", n = ((i + 1) as i64), total = (tried.len() as i64), level = shown(*level), now = shown(was)));
        let change = Change { setting: Setting::Sub, first: Value::Level(was), second: Value::Level(*level) };
        // any error ends it: a step that did not put everything back must not be followed by more noise
        curves.push((*level, run(change, log)?));
    }
    Ok(Outcome { was, report: judge(was, &curves) })
}

impl Outcome {
    /// The level to offer: only when one is clearly flattest and it is not where the sub already is.
    pub fn better_level(&self) -> Option<i64> {
        match self.report.verdict {
            Verdict::Clear { index, .. } => Some(self.report.rows[index].level).filter(|l| *l != self.was),
            _ => None,
        }
    }

    /// The curves side by side, then what they say.
    pub fn text(&self) -> String {
        let r = &self.report;
        let mut out = vec![msg!("subfit-heading", from = format!("{FROM_HZ:.0}"), to = format!("{TO_HZ:.0}"))];
        if !r.rows.is_empty() && !r.hz.is_empty() {
            let heads: Vec<String> = r.rows.iter().map(|x| if x.now { msg!("subfit-column-now", level = shown(x.level)) } else { msg!("subfit-column", level = shown(x.level)) }).collect();
            let numbers: Vec<Vec<String>> = (0..r.hz.len()).map(|i| r.rows.iter().map(|x| format!("{:+.1} \u{b1}{:.1}", x.shape_db[i], x.wobble_db[i])).collect()).collect();
            let uneven: Vec<String> = r.rows.iter().map(|x| format!("{:.1}", x.uneven_db)).collect();
            // each column is as wide as its widest text (counted in characters, so a translation fits), and two apart
            let widths: Vec<usize> = (0..heads.len())
                .map(|c| 2 + std::iter::once(&heads[c]).chain(numbers.iter().map(|n| &n[c])).chain(std::iter::once(&uneven[c])).map(|s| s.chars().count()).max().unwrap_or(0))
                .collect();
            let uneven_label = msg!("subfit-uneven-label");
            let label_w = 2 + [format!("{:.0} Hz", r.hz.iter().cloned().fold(0.0, f64::max)), uneven_label.clone()].iter().map(|s| s.chars().count()).max().unwrap_or(0);
            let row = |label: String, cells: &[String]| {
                let pad = |s: &str, w: usize| format!("{}{s}", " ".repeat(w.saturating_sub(s.chars().count())));
                format!("  {}{}", pad(&label, label_w), cells.iter().zip(&widths).map(|(s, w)| pad(s, *w)).collect::<String>())
            };
            out.push(row(String::new(), &heads));
            for (i, hz) in r.hz.iter().enumerate() {
                out.push(row(format!("{hz:.0} Hz"), &numbers[i]));
            }
            out.push(row(uneven_label, &uneven));
        }
        out.push(String::new());
        out.push(self.verdict_text());
        out.join("\n")
    }

    /// What the result says, for the command line: the same answer as `window_verdict`, with the options to try.
    pub fn verdict_text(&self) -> String {
        match &self.report.verdict {
            Verdict::NoClear => msg!("subfit-no-winner", flag = "--pairs"),
            Verdict::Mic { .. } => self.mic_text(),
            Verdict::TooFew => msg!("subfit-too-few", from = format!("{FROM_HZ:.0}"), to = format!("{TO_HZ:.0}"), flag = "--volume"),
            _ => self.found_text(),
        }
    }

    /// What the result says, for the window: the same answer, with no options to type.
    pub fn window_verdict(&self) -> String {
        match &self.report.verdict {
            Verdict::NoClear => msg!("window-subfit-no-winner"),
            Verdict::Mic { .. } => self.mic_text(),
            Verdict::TooFew => msg!("window-subfit-too-few"),
            _ => self.found_text(),
        }
    }

    /// The flattest level moves with the microphone's roll-off: the levels it lies between, and that the microphone may explain it.
    fn mic_text(&self) -> String {
        match &self.report.verdict {
            Verdict::Mic { from, to } => msg!("subfit-mic-may-explain", low = shown(self.report.rows[*from].level), high = shown(self.report.rows[*to].level)),
            _ => String::new(),
        }
    }

    /// The sentences both share: a level that is clearly flattest, or the one the sub is at already.
    fn found_text(&self) -> String {
        let r = &self.report;
        match &r.verdict {
            Verdict::Clear { index, .. } if r.rows[*index].level == self.was => msg!("subfit-winner-now", level = shown(self.was)),
            Verdict::Clear { index, better_db } => msg!("subfit-winner", level = shown(r.rows[*index].level), from = format!("{FROM_HZ:.0}"), to = format!("{TO_HZ:.0}"), better = format!("{better_db:.1}")),
            _ => String::new(),
        }
    }
}

/// Set the sub to the level the person picked, and read it back. Only ever called for a pick. The sub as it was is kept
/// as the room's undo step first, so `undo` brings it back, like any other change of the sound.
pub fn pick(sp: &dyn Speaker, store: &dyn Store, level: i64) -> R<String> {
    set(sp, store, level).map_err(|why| msg!("subfit-set-failed", level = shown(level), command = format!("sonostune sub {level}"), why = why).into())
}

/// `pick`, with the reason alone when it fails, for a caller that says what to do in its own words.
pub fn set(sp: &dyn Speaker, store: &dyn Store, level: i64) -> Result<String, String> {
    super::control::keep_undo(store, &sp.player().uuid, sp.read().ok().map(|st| st.sound()).as_ref());
    sp.write(Setting::Sub, Value::Level(level)).map_err(|e| e.to_string())?;
    match sp.read() {
        Ok(st) if st.sub == level => Ok(msg!("subfit-set", level = shown(level))),
        Ok(st) => Err(msg!("subfit-set-reads-other", now = shown(st.sub))),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeHost, FakeMic, FakeSpeaker, MemStore};
    use crate::app::ports::Store;
    use crate::domain::measurement::Band;
    use crate::domain::note::{Job, Measure, Note};
    use crate::domain::{AudioFormat, Trueplay};

    fn plan() -> Plan {
        Plan { opts: Opts { secs: 3.0, pairs: 2, settle: 0.0, lead: 0.0, ..Opts::default() }, range: 2, step: 2 }
    }

    fn bar() -> FakeSpeaker {
        let sp = FakeSpeaker::new();
        sp.edit(|s| {
            s.volume = 30;
            s.sub = 3;
            s.format = AudioFormat(0);
            s.transport = "STOPPED".into();
        });
        sp
    }

    fn mic() -> R<Box<dyn Microphone>> {
        Ok(Box::new(FakeMic::default()))
    }

    /// Everything the helper may touch is as it was: the sub, the volume, Trueplay, the source, and no note.
    fn assert_untouched(sp: &FakeSpeaker, store: &MemStore) {
        let st = sp.state();
        assert_eq!((st.sub, st.volume, st.trueplay), (3, 30, Trueplay::On));
        assert_eq!(sp.media().unwrap().uri, sp.player().tv_uri(), "back on the TV input");
        assert_eq!(store.note_count(), 0, "no note is left behind");
    }

    #[test]
    fn the_levels_are_stepped_around_the_current_one_and_stay_inside_the_sub_range() {
        assert_eq!(levels(3, 4, 2), Ok(vec![-1, 1, 5, 7]));
        assert_eq!(levels(3, 2, 2), Ok(vec![1, 5]));
        assert_eq!(levels(3, 3, 1), Ok(vec![0, 1, 2, 4, 5, 6]));
        assert_eq!(levels(14, 4, 2), Ok(vec![10, 12]), "nothing above +15");
        assert_eq!(levels(-15, 2, 2), Ok(vec![-13]), "nothing below -15");
        // a step bigger than the range, a range of nothing, and a range past the limit are refused before anything happens
        for (range, step) in [(1, 2), (0, 1), (MAX_RANGE + 1, 1), (4, 0), (8, MAX_STEP + 1), (-2, 1)] {
            assert!(levels(0, range, step).is_err(), "{range} {step}");
        }
    }

    #[test]
    fn a_full_run_leaves_everything_as_it_was_and_picks_nothing() {
        let (sp, store, host) = (bar(), MemStore::default(), FakeHost::default());
        let mut said = Vec::new();
        let out = fit(&sp, &host, &store, &mut mic, &plan(), &AtomicBool::new(false), &mut |l| said.push(l.to_string())).unwrap();
        assert_untouched(&sp, &store);
        assert_eq!(out.was, 3);
        assert_eq!(store.curve_count(), 2, "one saved measurement per step");
        assert_eq!(sp.values_written(Setting::Sub).last(), Some(&Value::Level(3)), "the last thing written to the sub is where it was: {:?}", sp.values_written(Setting::Sub));
        assert!(said.iter().any(|l| l.starts_with("Round 1 of 2") && l.contains("+1") && l.contains("+3")), "{said:?}");
    }

    #[test]
    fn noise_that_does_not_depend_on_the_sub_never_gives_a_winner() {
        // the fake microphone hears the same noise whatever the sub does: any winner would be made up
        let (sp, store, host) = (bar(), MemStore::default(), FakeHost::default());
        let out = fit(&sp, &host, &store, &mut mic, &plan(), &AtomicBool::new(false), &mut |_| {}).unwrap();
        assert!(!matches!(out.report.verdict, Verdict::Clear { .. }), "{:?}", out.report.verdict);
        assert_eq!(out.better_level(), None);
    }

    #[test]
    fn stopping_halfway_puts_everything_back() {
        let (sp, store, host) = (bar(), MemStore::default(), FakeHost::default());
        let cancel = AtomicBool::new(false);
        let mut rounds = 0;
        let e = fit(&sp, &host, &store, &mut mic, &plan(), &cancel, &mut |l| {
            if l.starts_with("pass 1/") && l.ends_with("listening") {
                rounds += 1;
                if rounds == 2 {
                    cancel.store(true, Ordering::SeqCst); // Ctrl-C in the first pass of step two
                }
            }
        })
        .unwrap_err();
        assert_eq!(e.to_string(), stopped_text());
        assert_eq!(rounds, 2, "it got into the second step");
        assert_untouched(&sp, &store);
        assert_eq!(store.curve_count(), 1, "only the step that finished is kept");
    }

    #[test]
    fn the_staged_helper_stops_halfway_like_the_plain_one_and_puts_everything_back() {
        let (sp, store, host) = (bar(), MemStore::default(), FakeHost::default());
        let cancel = AtomicBool::new(false);
        let mut quiet = 0;
        let mut said = Vec::new();
        let e = fit_staged(&sp, &host, &store, &mut mic, &plan(), &cancel, &mut |l| said.push(l.to_string()), &mut |s| {
            if s == Stage::Quiet {
                quiet += 1;
                if quiet == 2 {
                    cancel.store(true, Ordering::SeqCst); // stopped in the window during step two
                }
            }
        })
        .unwrap_err();
        assert_eq!(e.to_string(), stopped_text());
        assert_eq!(quiet, 2, "it got into the second step");
        assert_untouched(&sp, &store);
        assert_eq!(said.len(), 2, "its own lines only: which level is next, never the measurement's numbers: {said:?}");
        assert_eq!(store.curve_count(), 1, "only the step that finished is kept");
    }

    #[test]
    fn the_staged_helper_finishes_with_an_outcome_and_the_same_stages_for_every_step() {
        let (sp, store, host) = (bar(), MemStore::default(), FakeHost::default());
        let mut stages = Vec::new();
        let out = fit_staged(&sp, &host, &store, &mut mic, &plan(), &AtomicBool::new(false), &mut |_| {}, &mut |s| stages.push(s)).unwrap();
        assert_eq!(out.was, 3);
        assert_eq!(stages.iter().filter(|s| **s == Stage::PuttingBack).count(), 2, "each of the two steps puts back");
        assert_untouched(&sp, &store);
    }

    #[test]
    fn a_stop_between_two_steps_starts_no_more_noise() {
        let (sp, store, host) = (bar(), MemStore::default(), FakeHost::default());
        let cancel = AtomicBool::new(false);
        let mut plays = 0;
        let e = fit(&sp, &host, &store, &mut mic, &plan(), &cancel, &mut |l| {
            if l.starts_with("put back:") {
                plays += 1;
                cancel.store(true, Ordering::SeqCst); // the first step is over
            }
        })
        .unwrap_err();
        assert_eq!(e.to_string(), stopped_text());
        assert_eq!(plays, 1, "the second step never began");
        assert_untouched(&sp, &store);
    }

    /// A host that serves the noise the first time and refuses the second: step two fails after it switched the sub.
    struct RefusesSecond(FakeHost, std::sync::atomic::AtomicUsize);

    impl MediaHost for RefusesSecond {
        fn serve_list(&self, files: &[std::path::PathBuf], speaker: &str) -> R<Box<dyn crate::app::ports::ServedList>> {
            self.0.serve_list(files, speaker)
        }
        fn serve_file(&self, file: &std::path::Path, speaker: &str) -> R<Box<dyn crate::app::ports::Served>> {
            self.0.serve_file(file, speaker)
        }
        fn serve_bytes(&self, name: &str, bytes: Vec<u8>, speaker: &str) -> R<Box<dyn crate::app::ports::Served>> {
            if self.1.fetch_add(1, Ordering::SeqCst) >= 1 {
                return Err("couldn't serve the file: no free port".into());
            }
            self.0.serve_bytes(name, bytes, speaker)
        }
        fn url_prefix(&self, speaker: &str) -> Option<String> {
            self.0.url_prefix(speaker)
        }
    }

    #[test]
    fn a_failure_halfway_puts_everything_back() {
        let (sp, store) = (bar(), MemStore::default());
        let host = RefusesSecond(FakeHost::default(), Default::default());
        let e = fit(&sp, &host, &store, &mut mic, &plan(), &AtomicBool::new(false), &mut |_| {}).unwrap_err();
        assert!(e.to_string().contains("serve"), "{e}");
        assert!(sp.values_written(Setting::Sub).contains(&Value::Level(5)), "step two had switched the sub: {:?}", sp.values_written(Setting::Sub));
        assert_untouched(&sp, &store);
        assert_eq!(store.curve_count(), 1, "only the step that finished is kept");
    }

    #[test]
    fn a_crash_inside_puts_everything_back() {
        let (sp, store, host) = (bar(), MemStore::default(), FakeHost::default());
        let mut armed = false;
        let e = fit(&sp, &host, &store, &mut mic, &plan(), &AtomicBool::new(false), &mut |l| {
            if l.starts_with("Round 2") {
                armed = true;
            }
            if armed && l.starts_with("pass 1/") {
                armed = false;
                sp.panic_after_writing(Setting::Sub);
            }
        })
        .unwrap_err();
        assert!(e.to_string().contains("internal error"), "{e}");
        assert_untouched(&sp, &store);
    }

    #[test]
    fn a_step_that_could_not_put_the_sub_back_stops_everything() {
        let (sp, store, host) = (bar(), MemStore::default(), FakeHost::default());
        let mut rounds = 0;
        let e = fit(&sp, &host, &store, &mut mic, &plan(), &AtomicBool::new(false), &mut |l| {
            if l.starts_with("Round ") {
                rounds += 1;
            }
            if l.starts_with("pass 2/") {
                sp.fail_writes_of(Setting::Sub); // the speaker stops taking the sub, so it cannot be put back either
            }
        })
        .unwrap_err();
        assert_eq!(rounds, 1, "no second round of noise after a step that did not put everything back");
        assert!(!e.to_string().is_empty());
    }

    #[test]
    fn a_run_killed_in_a_step_is_put_back_when_the_helper_starts_again() {
        let (sp, store, host) = (bar(), MemStore::default(), FakeHost::default());
        // the earlier run died with the sub at +5 and left its note: the sub was +3
        sp.edit(|s| s.sub = 5);
        let m = Measure {
            volume: 30,
            set_volume: 30,
            change: Change { setting: Setting::Sub, first: Value::Level(3), second: Value::Level(5) },
            was: Value::Level(3),
            null: false,
            media: None,
            named: None,
            open_setting: false,
            only_setting: false,
            fallback: sp.player().tv_uri(),
            ours: None,
            group: None,
        };
        store.save_note(&Note { room: sp.player().uuid.clone(), name: "Fake Room".into(), since: crate::app::recover::unix_now(), job: Job::Measure(Box::new(m)) }).unwrap();
        let out = fit(&sp, &host, &store, &mut mic, &plan(), &AtomicBool::new(false), &mut |_| {}).unwrap();
        assert_eq!(out.was, 3, "what the sub was is read after the old note is dealt with, never the stepped level");
        assert_untouched(&sp, &store);
    }

    #[test]
    fn a_source_that_cannot_be_read_stops_the_helper_before_any_noise() {
        let (sp, store, host) = (bar(), MemStore::default(), FakeHost::default());
        sp.fail_media(true);
        let e = fit(&sp, &host, &store, &mut mic, &plan(), &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string();
        assert!(e.contains("can't read what") && e.contains("try again"), "{e}");
        assert!(sp.writes().is_empty() && sp.actions().is_empty(), "{:?}", sp.actions());
        assert_eq!(store.curve_count() + store.note_count(), 0);
    }

    #[test]
    fn a_room_without_a_sub_is_refused_before_anything_is_written_or_played() {
        let (sp, store, host) = (FakeSpeaker::new().without_surrounds_or_sub(), MemStore::default(), FakeHost::default());
        let e = fit(&sp, &host, &store, &mut mic, &plan(), &AtomicBool::new(false), &mut |_| panic!("said something")).unwrap_err().to_string();
        assert!(e.contains("no Sonos Sub") && e.contains("try again"), "{e}");
        assert!(sp.writes().is_empty());
        assert_eq!(store.curve_count() + store.note_count(), 0);
    }

    #[test]
    fn a_pick_is_the_only_thing_that_writes_the_sub_and_it_is_read_back() {
        let sp = bar();
        let store = MemStore::default();
        assert_eq!(pick(&sp, &store, 5).unwrap(), "The sub is now at +5.");
        assert_eq!(sp.state().sub, 5);
        sp.fail_writes_of(Setting::Sub);
        let e = pick(&sp, &store, 1).unwrap_err().to_string();
        assert!(e.contains("Could not set the sub to +1") && e.contains("sonostune sub 1"), "{e}");
        assert_eq!(sp.state().sub, 5);
    }

    #[test]
    fn a_pick_keeps_the_sub_as_it_was_for_undo() {
        let (sp, store) = (bar(), MemStore::default());
        pick(&sp, &store, 5).unwrap();
        assert_eq!(sp.state().sub, 5);
        let undo = store.load_undo(&sp.player().uuid).unwrap().expect("a step to undo to");
        assert!(undo.contains(&(Setting::Sub, Value::Level(3))), "{undo:?}");
        // the undo puts it back
        crate::app::control::undo(&sp, &store).unwrap();
        assert_eq!(sp.state().sub, 3);
        // a speaker that can't be read leaves no older step behind: it would undo an earlier change
        pick(&sp, &store, 5).unwrap();
        sp.fail_reads(true);
        let _ = pick(&sp, &store, 1);
        assert!(store.load_undo(&sp.player().uuid).unwrap().is_none());
    }

    /// Curves made up so the maths decides: the sub at +3 booms below 90 Hz, +1 takes it down 4 dB.
    fn made_up(diff: f64, ci: f64) -> Curve {
        let bands = crate::domain::measurement::band_centres(48_000)
            .into_iter()
            .filter(|hz| *hz < 400.0)
            .map(|hz| {
                let flat = -10.0 * (hz / 1000.0).log10();
                let low = hz < 90.0;
                Band { hz, on_db: flat, off_db: flat + if low { 4.0 } else { 0.0 }, diff_db: if low { diff } else { 0.0 }, null_db: 0.2, ci_db: ci, snr_db: 20.0 }
            })
            .collect();
        Curve { bands, offset_db: 0.0, pairs: 3, secs: 8.0, vol: 20, mic: "Fake Mic".into(), mic_sr: 48_000, when: 1, change: Change::trueplay(), software: String::new(), room: String::new(), seat: String::new(), dials: Vec::new(), file: None }
    }

    fn run_with(ci: f64) -> Outcome {
        let sp = bar();
        fit_with(&sp, &plan(), &AtomicBool::new(false), &mut |_| {}, &mut |change, _| {
            Ok(made_up(if change.second == Value::Level(1) { -4.0 } else { 3.0 }, ci))
        })
        .unwrap()
    }

    #[test]
    fn a_clear_winner_is_named_and_offered_but_not_set() {
        let out = run_with(0.3);
        assert_eq!(out.better_level(), Some(1));
        let said = out.text();
        assert!(said.contains("The sub at +1 is the flattest between 50 and 150 Hz"), "{said}");
        assert!(said.contains("sub +1") && said.contains("sub +3 (now)") && said.contains("sub +5") && said.contains("\u{b1}0.3"), "{said}");
    }

    #[test]
    fn a_winner_that_moves_with_the_microphone_says_so_and_names_the_levels_and_does_not_ask_for_more_rounds() {
        let row = |level| crate::domain::subfit::Row { level, now: false, shape_db: vec![], wobble_db: vec![], uneven_db: 1.0, wobble: 0.2 };
        let report = crate::domain::subfit::Report { hz: vec![], rows: vec![row(-8), row(-4), row(0)], verdict: Verdict::Mic { from: 0, to: 1 } };
        let out = Outcome { was: 0, report };
        for said in [out.verdict_text(), out.window_verdict()] {
            assert!(said.starts_with("No clear winner") && said.contains("microphone") && said.contains("between -8 and -4"), "{said}");
            assert!(!said.contains("--pairs") && said.contains("will not change"), "{said}");
        }
        assert_eq!(out.better_level(), None);
        crate::i18n::tests::in_language("xx", || assert!(out.verdict_text().starts_with("xx: ")));
    }

    #[test]
    fn a_wobble_bigger_than_the_gap_says_no_clear_winner() {
        let out = run_with(6.0);
        assert_eq!(out.better_level(), None);
        assert!(out.text().contains("No clear winner") && out.text().contains("--pairs"), "{}", out.text());
    }

    #[test]
    fn a_sub_already_at_the_flattest_level_is_left_alone() {
        let sp = bar();
        let out = fit_with(&sp, &plan(), &AtomicBool::new(false), &mut |_| {}, &mut |change, _| Ok(made_up(if change.second == Value::Level(1) { 4.0 } else { 6.0 }, 0.2))).unwrap();
        // both other levels make the bump bigger: +3 stays flattest
        assert_eq!(out.better_level(), None);
        assert!(out.text().contains("already at the flattest level, +3"), "{}", out.text());
    }

    #[test]
    fn a_microphone_that_heard_too_little_says_so() {
        let sp = bar();
        let out = fit_with(&sp, &plan(), &AtomicBool::new(false), &mut |_| {}, &mut |_, _| {
            let mut c = made_up(-4.0, 0.3);
            c.bands.iter_mut().for_each(|b| b.snr_db = 1.0);
            Ok(c)
        })
        .unwrap();
        assert_eq!(out.better_level(), None);
        assert!(out.text().contains("did not hear enough of 50 to 150 Hz"), "{}", out.text());
    }

    #[test]
    fn it_says_the_noise_in_all_and_the_levels_before_anything_plays() {
        let said = intro("Living Room", 3, &[1, 5], 130.0, 20);
        assert!(said.contains("Living Room") && said.contains("+3") && said.contains("+1, +5") && said.contains("130 seconds"), "{said}");
    }
    #[test]
    fn the_sub_helper_says_everything_in_the_language() {
        use crate::i18n::tests::in_language;
        let marked = |s: &str| s.starts_with("xx: ") || s.contains("xx: ");
        in_language("xx", || {
            let sp = bar();
            let none = FakeSpeaker::new().without_surrounds_or_sub();
            let refused = fit(&none, &FakeHost::default(), &MemStore::default(), &mut mic, &plan(), &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string();
            let range = levels(0, 9, 1).unwrap_err();
            let edge = levels(15, 1, 1).map(|_| String::new()).unwrap_or_default();
            let mut said = Vec::new();
            let out = fit_with(&sp, &plan(), &AtomicBool::new(false), &mut |l| said.push(l.to_string()), &mut |change, _| Ok(made_up(if change.second == Value::Level(1) { -4.0 } else { 3.0 }, 0.3))).unwrap();
            let wobbly = fit_with(&sp, &plan(), &AtomicBool::new(false), &mut |_| {}, &mut |change, _| Ok(made_up(if change.second == Value::Level(1) { -4.0 } else { 3.0 }, 6.0))).unwrap();
            let same = fit_with(&sp, &plan(), &AtomicBool::new(false), &mut |_| {}, &mut |change, _| Ok(made_up(if change.second == Value::Level(1) { 4.0 } else { 6.0 }, 0.2))).unwrap();
            let quiet = fit_with(&sp, &plan(), &AtomicBool::new(false), &mut |_| {}, &mut |_, _| {
                let mut c = made_up(-4.0, 0.3);
                c.bands.iter_mut().for_each(|b| b.snr_db = 1.0);
                Ok(c)
            })
            .unwrap();
            let set = pick(&sp, &MemStore::default(), 5).unwrap();
            sp.fail_writes_of(Setting::Sub);
            let failed = pick(&sp, &MemStore::default(), 1).unwrap_err().to_string();
            let all = [refused, range, edge, intro("Room", 3, &[1, 5], 60.0, 20), out.text(), wobbly.text(), same.text(), quiet.text(), set, failed];
            for text in all.iter().filter(|t| !t.is_empty()) {
                assert!(marked(text), "{text}");
            }
            assert!(said.iter().all(|l| marked(l)), "{said:?}");
        });
    }
    #[test]
    fn the_levels_come_after_a_killed_run_is_put_back() {
        let (sp, store) = (bar(), MemStore::default());
        sp.edit(|s| s.sub = 5);
        let m = Measure {
            volume: 30,
            set_volume: 30,
            change: Change { setting: Setting::Sub, first: Value::Level(3), second: Value::Level(5) },
            was: Value::Level(3),
            null: false,
            media: None,
            named: None,
            open_setting: false,
            only_setting: false,
            fallback: sp.player().tv_uri(),
            ours: None,
            group: None,
        };
        store.save_note(&Note { room: sp.player().uuid.clone(), name: "Fake Room".into(), since: crate::app::recover::unix_now(), job: Job::Measure(Box::new(m)) }).unwrap();
        let mut said = Vec::new();
        let s = start(&sp, &store, 2, 2, &mut |l| said.push(l.to_string())).unwrap();
        assert_eq!((s.state.sub, s.tried.clone()), (3, vec![1, 5]), "read after the recovery, never the stepped +5");
        let told = intro("Fake Room", s.state.sub, &s.tried, 60.0, 20);
        assert!(told.contains("is at +3") && told.contains("+1, +5"), "{told}");
        assert!(!said.is_empty(), "the recovery is said");
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_room_without_a_sub_is_refused_at_the_start_too() {
        let sp = FakeSpeaker::new().without_surrounds_or_sub();
        let e = start(&sp, &MemStore::default(), 2, 2, &mut |_| {}).err().unwrap().to_string();
        assert!(e.contains("no Sonos Sub"), "{e}");
        assert!(sp.writes().is_empty());
    }

    #[test]
    fn the_columns_are_as_wide_as_their_text_in_any_language() {
        let sp = bar();
        let out = fit_with(&sp, &plan(), &AtomicBool::new(false), &mut |_| {}, &mut |change, _| Ok(made_up(if change.second == Value::Level(1) { -4.0 } else { 3.0 }, 0.3))).unwrap();
        let widths = |text: String| -> Vec<usize> { text.lines().filter(|l| l.starts_with("  ")).map(|l| l.chars().count()).collect() };
        let en = widths(out.text());
        assert!(en.len() > 5 && en.windows(2).all(|w| w[0] == w[1]), "every row of the table is as wide as its header: {en:?}");
        let xx = crate::i18n::tests::in_language("xx", || out.text());
        let xx = widths(xx);
        assert!(xx.windows(2).all(|w| w[0] == w[1]), "{xx:?}");
        assert!(xx[0] > en[0], "the longer heading widens its column");
    }
}
