//! The measurement section: what Trueplay changed, as a chart, and the
//! button that measures it again. The one control in the app that makes
//! noise, so it asks first and can always be stopped.

use super::store;
use crate::app::ports::Device;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{self, RichText};

use super::plot;
use super::theme::{prose, prose_sized, mono, mono_sized, primary, section, toggle, ACCENT, ACCENT_DEEP, INK_2, LINE, MUTED, PAPER};
use crate::adapters::fileserver::LocalServer;
use crate::adapters::mic::CpalMic;
use crate::app::measure::{measure_staged, preflight, Stage};
use crate::app::subfit::{self, Plan};
use crate::app::ports::{CurveStore, Microphone, Speaker};
use crate::app::compare::compare_curves;
use crate::domain::compare::{wobble_lines, Comparison, Which};
use crate::domain::change::measurable_settings;
use crate::domain::measurement::{measurement_volume, noise_seconds, Curve, Opts};
use crate::domain::suggest::{judge, Suggestion, Verdict};
use crate::domain::now::clean_text;
use crate::domain::{Change, Kind, Player, Setting, State, Value};
use crate::i18n::msg;
use crate::R;

/// A hover text on a button that is off, only when the blind test is the reason: a button off for another reason says nothing.
trait BlindHint {
    fn pipe_hint(self, blind: bool, why: &str) -> Self;
}

impl BlindHint for egui::Response {
    fn pipe_hint(self, blind: bool, why: &str) -> Self {
        if blind {
            self.on_disabled_hover_text(why)
        } else {
            self
        }
    }
}

/// What the box measures: the room with one change, or the sub at several levels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Job {
    #[default]
    Measure,
    SubHelper,
}

/// What the sub helper found, ready to show. Made once when the run ends, so drawing it costs nothing.
#[derive(Debug, PartialEq)]
struct FitView {
    /// The sub's level when the helper started.
    was: i64,
    /// The bands of the zone, and for each level tried its name, its shape in those bands, and whether it is where the sub was.
    hz: Vec<f64>,
    lines: Vec<(String, Vec<f64>, bool)>,
    verdict: String,
    /// The level to offer, only when one is clearly the flattest and the sub is not at it already.
    offer: Option<i64>,
}

fn fit_view(o: &subfit::Outcome) -> FitView {
    let level = |l: i64| Setting::Sub.shown(Value::Level(l));
    FitView {
        was: o.was,
        hz: o.report.hz.clone(),
        lines: o.report.rows.iter().map(|r| (if r.now { msg!("subfit-column-now", level = level(r.level)) } else { msg!("subfit-column", level = level(r.level)) }, r.shape_db.clone(), r.now)).collect(),
        verdict: o.window_verdict(),
        offer: o.better_level(),
    }
}

/// The seat name as it will be kept: empty for none, cleaned for one, and the reason in the window's words when it won't do.
fn seat_name(raw: &str) -> Result<String, String> {
    if raw.trim().is_empty() {
        return Ok(String::new());
    }
    crate::domain::seats::clean_name(raw).map_err(|_| msg!("window-measure-seat-bad", max = (crate::domain::seats::MAX_SEAT_CHARS as i64)))
}

/// The levels the sub helper would try, when the room has a sub (and a microphone to hear it with: the demo has none). None: the
/// window offers no helper. An error says why the sub can't be stepped from where it is.
fn sub_levels(st: &State, demo: bool) -> Option<Result<Vec<i64>, String>> {
    (st.supports(Setting::Sub) && !demo).then(|| subfit::levels(st.sub, subfit::DEFAULT_RANGE, subfit::DEFAULT_STEP))
}

/// How the sub helper measures: the same as `sonostune sub-helper` with nothing added.
fn helper_opts(force: bool, ungroup: bool, anyway: bool) -> Opts {
    Opts { secs: subfit::DEFAULT_SECS, pairs: subfit::DEFAULT_PAIRS, force, ungroup, anyway, ..Opts::default() }
}

// one of these is sent per measurement, so the size of the curve in the last variant costs nothing
#[allow(clippy::large_enum_variant)]
pub(super) enum Progress {
    Log(String),
    /// What a test without a change found, sent just before it ends.
    Report(String),
    /// What the sub helper found, sent just before it ends.
    Fitted(Box<subfit::Outcome>),
    /// How it ended, and whether the speaker is not back the way it was (the window then stays open to say so).
    Done(Result<(), String>, bool),
    /// Nothing was changed: what plays can't be put back. The box asks, and nothing else says it.
    Asked(crate::app::session::CantPutBack),
}

/// The window was asked to close during the measurement: it does once the speaker is back, and not before.
/// When something is not back, it stays open so the person reads what to do.
fn closes_after(asked: bool, not_back: bool) -> bool {
    asked && !not_back
}

/// The measuring thread ended without a word: it crashed. The speaker may be changed.
fn lost() -> String {
    msg!("window-lost-measurement")
}

/// The thread that sets the sub ended without a word.
fn lost_sub() -> String {
    msg!("window-subfit-lost")
}

#[derive(Default)]
pub struct Room {
    /// Only for a picture (SONOSTUNE_LOOK `phone`): the page says what the phone's page says.
    phone_look: bool,
    /// Newest first.
    curves: Vec<Curve>,
    sel: usize,
    /// An older run to hold against the newest one (index into `curves`).
    against: Option<usize>,
    room_only: bool,
    /// The comparison on screen, with what it was made from (choice, newest, older), so it is made once.
    shown: Option<((usize, bool, u64, u64), Comparison)>,
    confirm: bool,
    /// The setting to switch; none until a person picks one (Trueplay when the room has it).
    pick: Option<Setting>,
    /// The two values for a level, and the setting they were made for.
    levels: (i64, i64),
    seeded: Option<Setting>,
    /// What the box on screen would measure, when its values make sense. Read when "play the noise" is pressed.
    chosen: Option<Change>,
    force: bool,
    ungroup: bool,
    /// What plays in the room can't be put back (the Spotify app, AirPlay): found when the box opened, or none.
    session: Option<crate::app::session::CantPutBack>,
    /// The look at what plays is on its way, or was made for this box.
    session_rx: Option<Receiver<Option<crate::app::session::CantPutBack>>>,
    session_looked: bool,
    /// The person ticked "go on anyway" for that.
    anyway: bool,
    /// The speaker's software changed since the last measurement (#125): asked once per window, in the background.
    updates: UpdateState,
    /// The phone's microphone as last read: when, whether it may be used, and its name.
    mic_cache: Option<(Instant, crate::app::phone_mic::Access, String)>,
    /// "test without a change" was pressed instead of "play the noise".
    null_run: bool,
    /// What the box measures when "play the noise" or "find the best sub level" is pressed.
    job: Job,
    /// The name of the seat being measured, as typed. Empty: an ordinary measurement.
    seat: String,
    /// How many levels the sub helper will try, worked out from the sub's level when its button was pressed.
    steps: usize,
    /// What the last sub helper found, until it is used or left. It stays after the run, with its buttons.
    fitted: Option<FitView>,
    /// "use this level" was pressed: the answer of the thread that sets the sub.
    set_rx: Option<Receiver<Result<String, String>>>,
    /// What the test without a change found, until the run is over.
    report: Option<String>,
    /// What saving the picture said (where it went, or why it did not), until another run is picked.
    picture_note: Option<String>,
    running: Option<(Instant, f64)>,
    rx: Option<Receiver<Progress>>,
    cancel: Option<Arc<AtomicBool>>,
    close_after: bool,
    /// "play the noise" was pressed: the window stops its own automatic loop, then calls `start`.
    wanted: bool,
    log: String,
    tz: i64,
    /// A newer measurement file than the newest readable one could not be read.
    unread: bool,
    /// "try it" was pressed under a suggestion: for the window to hand on once.
    try_wanted: Option<Suggestion>,
}

/// The software update line of one room (#125): what the last look found, why "ignore this update" could not be
/// kept, and the look in flight. It belongs to the room it was made for, and is dropped for any other.
#[derive(Default)]
struct UpdateState {
    /// The unit id of the room this is for.
    room: String,
    update: Option<crate::app::update_notice::Update>,
    failed: Option<String>,
    checked: Option<Instant>,
    rx: Option<Receiver<(String, Option<crate::app::update_notice::Update>)>>,
    /// A measurement was running at the last look.
    was_running: bool,
}

impl UpdateState {
    /// Start from nothing when the room is not the one this was made for (the person switched speakers).
    fn for_room(&mut self, room: &str) {
        if self.room != room {
            *self = UpdateState { room: room.to_string(), ..Default::default() };
        }
    }

    /// An answer from a look in the background. One for another room is dropped, and a reason that "ignore" could
    /// not be kept goes with the update it was about: when the update goes away or changes, so does the reason.
    fn found(&mut self, room: &str, found: Option<crate::app::update_notice::Update>) {
        if room == self.room {
            if self.update != found {
                self.failed = None;
            }
            self.update = found;
        }
    }

    /// Told on every draw whether a measurement is running. When one has just ended the line is stale (it may have
    /// saved a measurement that ends the update): drop it and look again at once, not at the next minute.
    fn running(&mut self, now: bool) {
        if self.was_running && !now {
            *self = UpdateState { room: std::mem::take(&mut self.room), ..Default::default() };
        }
        self.was_running = now;
    }

    fn poll(&mut self) {
        let Some(rx) = &self.rx else { return };
        match rx.try_recv() {
            Ok((room, found)) => {
                self.rx = None;
                self.found(&room, found);
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => self.rx = None,
        }
    }

    /// "Ignore this update" was pressed; `said` is why it could not be kept, if it could not.
    fn dismissed(&mut self, said: Option<String>) {
        match said {
            Some(why) => self.failed = Some(why),
            None => {
                self.update = None;
                self.failed = None;
            }
        }
    }
}

/// What the window says while a measurement runs: where it is, with no decibels or hertz.
fn stage_words(s: Stage) -> String {
    match s {
        Stage::Quiet => msg!("window-measure-stage-quiet"),
        Stage::Noise { n, total } => msg!("window-measure-stage-noise", n = n, total = total),
        Stage::Analysing => msg!("window-measure-stage-analysing"),
        Stage::PuttingBack => msg!("window-measure-stage-putting-back"),
    }
}

/// The demo's measurement: nothing plays and nothing listens. It waits a moment, like a real one would, and then
/// shows the made-up result.
fn made_up(sp: &dyn Speaker, change: Change, cancel: &AtomicBool, log: &mut dyn FnMut(&str)) -> R<crate::domain::measurement::Curve> {
    log(&msg!("demo-measure-working"));
    for _ in 0..10 {
        if cancel.load(Ordering::SeqCst) {
            return Err(msg!("demo-measure-stopped").into());
        }
        thread::sleep(Duration::from_millis(150));
    }
    crate::app::demo::measure(sp, change)
}

/// The settings folder, which also keeps the measurements.
fn store_with_curves() -> crate::adapters::store::FileStore {
    crate::adapters::store::FileStore::open()
}

impl Room {
    /// Only for a picture (SONOSTUNE_LOOK with SONOSTUNE_SHOT).
    pub(super) fn for_a_picture(&mut self, looks: &[String]) {
        self.phone_look = looks.iter().any(|l| l == "phone");
        // `measuring`: the page of a measurement that runs, with no sound (it is for looking at the window around it)
        if looks.iter().any(|l| l == "measuring") && self.running.is_none() {
            self.running = Some((Instant::now(), 60.0));
        }
    }

    pub fn load() -> Room {
        let (curves, unread) = if crate::adapters::demo::active() {
            (Vec::new(), false)
        } else {
            let store = crate::adapters::store::FileStore::open();
            // a newer file that can't be read stops the suggestion, the same as on the command line
            (store.curves(6), !store.recent(1).1.is_empty())
        };
        Room { curves, unread, tz: crate::adapters::clock::local_offset(), ..Default::default() }
    }

    pub fn running(&self) -> bool {
        self.running.is_some()
    }

    /// Make the room measure, as one that is running does, without playing anything (tests of the window around it).
    #[cfg(test)]
    pub(super) fn pretend_running(&mut self, on: bool) {
        self.running = on.then(|| (Instant::now(), 60.0));
    }

    /// A run that the test holds both ends of: it stops when the flag is set, and says so on the channel (tests).
    #[cfg(test)]
    pub(super) fn pretend_run(&mut self, rx: Receiver<Progress>, cancel: Arc<AtomicBool>) {
        self.rx = Some(rx);
        self.cancel = Some(cancel);
        self.pretend_running(true);
    }

    /// Is the sub being written ("use this level")? The blind test waits for that too, so the two never write at once.
    pub fn setting_sub(&self) -> bool {
        self.set_rx.is_some()
    }

    /// Stop early; everything is still put back. With `close`, the window
    /// closes once that's done.
    pub fn stop(&mut self, close: bool) {
        if let Some(c) = &self.cancel {
            c.store(true, Ordering::SeqCst);
        }
        self.close_after |= close;
        self.log = msg!("window-measure-stopping");
    }

    /// The room is being left: tell a running measurement to stop and give back a receiver that gets a word when it is over
    /// and the speaker is back. Never waits, so the window stays free. None when nothing runs.
    pub fn hand_over(&mut self) -> Option<Receiver<()>> {
        self.running?;
        let rx = self.rx.take()?;
        if let Some(c) = &self.cancel {
            c.store(true, Ordering::SeqCst);
        }
        let (tx, done) = channel();
        thread::spawn(move || {
            while let Ok(p) = rx.recv() {
                if matches!(p, Progress::Done(..) | Progress::Asked(_)) {
                    break;
                }
            }
            let _ = tx.send(());
        });
        Some(done)
    }

    /// Was it told to stop, and has not finished putting things back yet?
    pub fn stopping(&self) -> bool {
        self.running.is_some() && self.cancel.as_ref().is_some_and(|c| c.load(Ordering::SeqCst))
    }

    /// The last chance to stop (the process is on its way out): cancel, then wait up to `wait` for the
    /// measurement to say the speaker is back, or to end.
    pub fn stop_and_wait(&mut self, wait: Duration) {
        let Some(rx) = &self.rx else { return };
        if let Some(c) = &self.cancel {
            c.store(true, Ordering::SeqCst);
        }
        let end = Instant::now() + wait;
        loop {
            match rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
                Ok(Progress::Done(..) | Progress::Asked(_)) | Err(_) => break,
                Ok(Progress::Log(_) | Progress::Report(_) | Progress::Fitted(_)) => {}
            }
        }
    }

    /// Pick up progress; returns a status line when a run ends.
    pub fn drain(&mut self, ctx: &egui::Context) -> Option<Result<String, String>> {
        self.drain_with(ctx, Room::load)
    }

    /// `drain`, with the way to start over once a run has ended.
    fn drain_with(&mut self, ctx: &egui::Context, fresh: impl FnOnce() -> Room) -> Option<Result<String, String>> {
        // "use this level" was answered: the sub is set, or the reason it is not
        if let Some(rx) = &self.set_rx {
            match rx.try_recv() {
                Ok(said) => {
                    self.set_rx = None;
                    self.fitted = None;
                    return Some(said);
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.set_rx = None;
                    return Some(Err(lost_sub()));
                }
            }
        }
        let rx = self.rx.as_ref()?;
        let mut done = None;
        let mut asked = None;
        loop {
            match rx.try_recv() {
                Ok(Progress::Asked(c)) => asked = Some(c),
                Ok(Progress::Log(l)) => self.log = l,
                Ok(Progress::Report(r)) => self.report = Some(r),
                Ok(Progress::Fitted(o)) => self.fitted = Some(fit_view(&o)),
                Ok(Progress::Done(r, not_back)) => done = Some((r, not_back)),
                Err(TryRecvError::Empty) => break,
                // the thread ended without saying how: it crashed. Without this the window could never be closed.
                Err(TryRecvError::Disconnected) => {
                    done.get_or_insert((Err(lost()), true));
                    break;
                }
            }
        }
        // the run stopped before it changed anything: back to the box, with the question in it and nothing ticked
        if let Some(c) = asked {
            self.session = Some(c);
            self.session_rx = None;
            self.session_looked = true;
            self.anyway = false;
            (self.running, self.rx, self.cancel, self.confirm) = (None, None, None, true);
            self.log.clear();
            return None;
        }
        let (r, not_back) = done?;
        // a speaker that is not back the way it was keeps the window open, so the person reads what to do
        let close = closes_after(self.close_after, not_back);
        let report = self.report.take();
        // what the sub helper found stays on screen, with its buttons
        // a run that ended in an error (a stop is one) leaves no result to use
        let (fitted, job) = (self.fitted.take().filter(|_| r.is_ok()), self.job);
        *self = Room { tz: self.tz, fitted, ..fresh() };
        if close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        Some(match r {
            Ok(()) if job == Job::SubHelper => Ok(match &self.fitted {
                Some(f) => msg!("window-subfit-done", was = Setting::Sub.shown(Value::Level(f.was))),
                None => msg!("window-measure-done"),
            }),
            Ok(()) => Ok(match report {
                Some(found) => format!("{} {found}", msg!("window-measure-done")),
                None => msg!("window-measure-done"),
            }),
            Err(e) => Err(e),
        })
    }

    /// True once, after "play the noise" was pressed.
    pub fn take_wanted(&mut self) -> bool {
        std::mem::take(&mut self.wanted)
    }

    /// The suggestion to try, once, after "try it" was pressed. The window hands it to the speaker's own worker, which
    /// reads the dials again first and refuses when one has moved.
    pub fn take_try(&mut self) -> Option<Suggestion> {
        self.try_wanted.take()
    }

    /// The newest measurement made in this room (the unit id in its file). One from another room, or from before the room
    /// was kept, says nothing about this one.
    fn ours(&self, here: &Player) -> Option<&Curve> {
        self.curves.iter().find(|c| !c.room.is_empty() && c.room == here.uuid)
    }

    /// What the newest measurement of this room says for the speaker as it is now. Nothing while a measurement runs.
    fn verdict(&self, st: &State, here: &Player) -> Option<Verdict> {
        if self.running.is_some() {
            return None;
        }
        self.ours(here).map(|newest| judge(newest, st))
    }

    /// Why there is no suggestion before the maths even starts, in the window's words: a newer file that could not be
    /// read, or no measurement made in this room. Nothing while a measurement runs or when none are saved.
    fn refusal(&self, here: &Player) -> Option<String> {
        use crate::domain::suggest::{measure_again, Surface};
        if self.running.is_some() || self.curves.is_empty() {
            return None;
        }
        if self.unread {
            return Some(format!("{} {}", msg!("suggest-skipped", skips = ""), measure_again(Surface::Window)));
        }
        self.ours(here).is_none().then(|| format!("{} {}", msg!("suggest-other-room", room = clean_text(&here.room)), measure_again(Surface::Window)))
    }

    /// The suggestion to show under the chart, when there is one.
    #[cfg(test)]
    fn offered(&self, st: &State, here: &Player) -> Option<Suggestion> {
        match self.verdict(st, here)? {
            Verdict::Try(s) => Some(s),
            _ => None,
        }
    }

    /// The suggestion line, its confidence and its button; when there is none, one quiet line says why. After a try the
    /// speaker's dials have moved, so the same measurement is not offered again by itself.
    fn suggestion(&mut self, ui: &mut egui::Ui, st: &State, here: &Player) {
        if let Some(said) = self.refusal(here) {
            ui.add(egui::Label::new(prose_sized(said, 12.0)).wrap());
            return;
        }
        match self.verdict(st, here) {
            Some(Verdict::Try(s)) => {
                ui.add_space(4.0);
                ui.add(egui::Label::new(RichText::new(s.sentence()).color(PAPER)).wrap());
                ui.add(egui::Label::new(prose_sized(s.confidence(), 12.0)).wrap());
                if toggle(ui, &msg!("window-suggest-try"), false).clicked() {
                    self.try_wanted = Some(s);
                }
            }
            // flat or too noisy: a short line, not the long explanation
            Some(Verdict::Flat | Verdict::Noisy) => {
                ui.add(egui::Label::new(prose_sized(msg!("window-suggest-none"), 12.0)).wrap());
            }
            Some(other) => {
                ui.add(egui::Label::new(prose_sized(other.say_window(), 12.0)).wrap());
            }
            None => {}
        }
        // the short Flat and Noisy line does not ask to measure again, every other line is judged by age_note_for
        let verdict = self.verdict(st, here);
        let note = self.ours(here).filter(|c| c.when > 0).and_then(|c| {
            use crate::domain::suggest::{age_days, age_note_for, age_note_from_days, Surface};
            let days = age_days(c.when, crate::app::recover::unix_now());
            match &verdict {
                Some(Verdict::Flat | Verdict::Noisy) | None => age_note_from_days(days, Surface::Window),
                Some(v) => age_note_for(v, days, Surface::Window),
            }
        });
        if let Some(old) = note {
            ui.add(egui::Label::new(prose_sized(old, 12.0)).wrap());
        }
    }

    /// A box that opens looks at what plays again, and the old answer to "go on anyway" does not carry over.
    fn forget_session(&mut self) {
        self.session = None;
        self.session_rx = None;
        self.session_looked = false;
        self.anyway = false;
    }

    /// Look once per box, in the background, at whether what plays can be put back. True when the answer is in and
    /// the noise may go ahead: nothing is wrong, or the person ticked go on.
    fn session_settled(&mut self, ctx: &egui::Context, sp: &Arc<dyn Device>) -> bool {
        if !self.session_looked {
            self.session_looked = true;
            let (tx, rx) = channel();
            self.session_rx = Some(rx);
            let (sp, ctx) = (sp.clone(), ctx.clone());
            thread::spawn(move || {
                let _ = tx.send(crate::app::session::looking(&*sp));
                ctx.request_repaint();
            });
        }
        if let Some(rx) = &self.session_rx {
            match rx.try_recv() {
                Ok(found) => {
                    self.session = found;
                    self.session_rx = None;
                }
                Err(TryRecvError::Empty) => {}
                // the look ended without an answer: the use case looks again before anything changes
                Err(TryRecvError::Disconnected) => self.session_rx = None,
            }
        }
        self.session_rx.is_none() && (self.session.is_none() || self.anyway)
    }

    /// Start the measurement. `loop_end`: the window's own automatic loop, already told to stop; the
    /// thread waits for it to put the sound back, then takes the room's lock for the whole run.
    pub fn start(&mut self, ctx: &egui::Context, sp: &Arc<dyn Device>, loop_end: Option<Receiver<()>>) {
        let job = self.job;
        let change = self.chosen.unwrap_or_else(Change::trueplay);
        // the name of a seat is kept only with a Trueplay measurement that makes a result
        let seat = if change.is_trueplay() && !self.null_run && job == Job::Measure { seat_name(&self.seat).unwrap_or_default() } else { String::new() };
        let o = match job {
            Job::Measure => Opts { force: self.force, ungroup: self.ungroup, anyway: self.anyway, null: self.null_run, change, seat, ..Opts::default() },
            Job::SubHelper => helper_opts(self.force, self.ungroup, self.anyway),
        };
        // the sub helper measures once for every level it tries (counted when the button was pressed: reading the speaker here would wait on the network)
        let steps = if job == Job::SubHelper { self.steps.max(1) } else { 1 };
        self.fitted = None;
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.rx = Some(rx);
        self.cancel = Some(cancel.clone());
        // a person leaving the screen on a phone stops it from outside the window (see app::leave); registered before the thread starts
        let running = crate::app::leave::global().register(&cancel);
        self.running = Some((Instant::now(), steps as f64 * (o.secs + noise_seconds(&o) + 4.0)));
        self.confirm = false;
        self.log = if loop_end.is_some() { msg!("window-putting-back-before-measuring") } else { msg!("window-measure-starting") };
        let (sp, ctx) = (sp.clone(), ctx.clone());
        thread::spawn(move || {
            let uuid = sp.player().uuid.clone();
            let guard = match crate::app::auto::measure_exclusive(&*store(), &uuid, &clean_text(&sp.player().room), loop_end) {
                Ok(g) => g,
                Err(e) => {
                    let _ = tx.send(Progress::Done(Err(e.to_string()), false));
                    ctx.request_repaint();
                    return;
                }
            };
            let (tx2, c2) = (tx.clone(), ctx.clone());
            let mut log = move |m: &str| {
                let _ = tx2.send(Progress::Log(m.to_string()));
                c2.request_repaint();
            };
            let r: R<Option<Curve>> = if crate::adapters::demo::active() && (o.null || job == Job::SubHelper) {
                Err(if job == Job::SubHelper { msg!("window-subfit-demo") } else { msg!("demo-no-null-test") }.into())
            } else if crate::adapters::demo::active() {
                made_up(&*sp, o.change, &cancel, &mut log).map(Some)
            } else {
                // on a phone the microphone has the name the phone gives it now (a headset may have been plugged in)
                let mut open = || -> R<Box<dyn Microphone>> {
                    let name = crate::app::phone_mic::phone().map(|p| crate::app::phone_mic::input_name(p.input().as_deref()));
                    Ok(Box::new(CpalMic::open_named(name)?))
                };
                // the window shows where the run is in plain words; the numbers stay in the command line
                let (tx3, c3) = (tx.clone(), ctx.clone());
                let stage = move |s: Stage, before: &str| {
                    let _ = tx3.send(Progress::Log(if before.is_empty() { stage_words(s) } else { format!("{before} {}", stage_words(s)) }));
                    c3.request_repaint();
                };
                if job == Job::SubHelper {
                    // each step says where it is in plain words, after the line that says which level it is at
                    let round = std::cell::RefCell::new(String::new());
                    let plan = Plan { opts: o.clone(), range: subfit::DEFAULT_RANGE, step: subfit::DEFAULT_STEP };
                    let (tx4, c4) = (tx.clone(), ctx.clone());
                    let mut said_round = |m: &str| {
                        *round.borrow_mut() = m.to_string();
                        let _ = tx4.send(Progress::Log(m.to_string()));
                        c4.request_repaint();
                    };
                    let mut stage = |s: Stage| stage(s, &round.borrow());
                    subfit::fit_staged(&*sp, &LocalServer, &store_with_curves(), &mut open, &plan, &cancel, &mut said_round, &mut stage).map(|out| {
                        let _ = tx.send(Progress::Fitted(Box::new(out)));
                        None
                    })
                } else {
                    measure_staged(&*sp, &LocalServer, &store_with_curves(), &mut open, &o, &cancel, &mut |_| {}, &mut |s| stage(s, "")).map(Some)
                }
            };
            // what plays can't be put back, and the person has not said to go on: nothing changed, so the box asks (never the
            // command line's words)
            if let Some(c) = r.as_ref().err().and_then(|e| e.downcast_ref::<crate::app::session::CantPutBack>()) {
                let _ = tx.send(Progress::Asked(c.clone()));
                drop(running);
                drop(guard);
                ctx.request_repaint();
                return;
            }
            // the speaker is back (or as back as it gets) by now: a window that is waiting to leave may go
            drop(running);
            if let (true, Ok(Some(c))) = (o.null, &r) {
                let _ = tx.send(Progress::Report(crate::app::measure::null_verdict(c)));
            }
            // the room is free again before the window hears we are done, so its loop can start
            drop(guard);
            let room = clean_text(&sp.player().room);
            let not_back = r.as_ref().err().is_some_and(|e| e.downcast_ref::<crate::app::measure::NotPutBack>().is_some());
            let said = r.map_err(|e| match e.downcast_ref::<crate::app::measure::StillGrouped>() {
                // it joined a group after the question was asked: the box is the answer
                Some(_) => msg!("window-measure-grouped-now", room = room.as_str()),
                None => e.to_string(),
            });
            let _ = tx.send(Progress::Done(said.map(|_| ()), not_back));
            ctx.request_repaint();
        });
    }

    /// The progress of a measurement and its Stop: a line that fills, what is going on, and the button.
    fn running_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if let Some((t0, total)) = self.running {
            let el = t0.elapsed().as_secs_f64();
            let frac = (el / total).clamp(0.0, 1.0) as f32;
            let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 2.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 0, LINE);
            ui.painter().rect_filled(egui::Rect::from_min_size(rect.min, egui::vec2(rect.width() * frac, 2.0)), 0, ACCENT);
            ui.add(
                egui::Label::new(mono(msg!("window-measuring", elapsed = format!("{:.0}", el.min(total)), total = format!("{total:.0}"), log = self.log.as_str())).color(ACCENT))
                    .wrap(),
            );
            let stopping = self.cancel.as_ref().is_some_and(|c| c.load(Ordering::SeqCst));
            if !stopping && toggle(ui, &msg!("window-measure-stop"), false).on_hover_text(msg!("window-measure-stop-tip")).clicked() {
                self.stop(false);
            }
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    /// `blind`: a blind test has the room. Nothing that measures or sets the sub can start then, and each button says why.
    /// `titled`: the section starts with its heading. The phone's page has that heading already, as its title, so says only what it is for.
    pub fn ui(&mut self, ui: &mut egui::Ui, sp: &Arc<dyn Device>, st: &State, blind: bool, titled: bool) {
        let ctx = ui.ctx().clone();
        // on the computer's page (titled) what runs comes first: its progress and its Stop are in view whatever the window's height
        if titled && self.running.is_some() {
            self.running_ui(ui, &ctx);
            ui.add_space(8.0);
        }
        if titled {
            section(ui, &msg!("window-section-measure"), Some(prose(msg!("window-measure-what-changed"))));
        } else {
            ui.label(prose(msg!("window-measure-what-changed")));
        }
        self.chart(ui);
        self.suggestion(ui, st, sp.player());
        ui.add_space(6.0);
        self.update_line(ui, sp, st);
        self.fit_panel(ui, sp, st, blind);

        if self.running.is_some() {
            if !titled {
                self.running_ui(ui, &ctx);
            }
            return;
        }

        if !self.confirm {
            // on the phone, said before the first tap: what it does to the room, and for how long (the same numbers as the box that comes after
            // the tap, which has the default options too: the phone has no way to change them first)
            if crate::app::phone_mic::phone().is_some() || self.phone_look {
                let o = Opts::default();
                let total = o.secs + noise_seconds(&o);
                ui.add(egui::Label::new(RichText::new(msg!("window-measure-before-start", room = clean_text(&sp.player().room), seconds = format!("{total:.0}"))).color(PAPER)).wrap());
                ui.add_space(4.0);
            }
            if primary(ui, &msg!("window-measure-start"), false).clicked() {
                self.confirm = true;
                self.null_run = false;
                self.force = false;
                self.ungroup = false;
                self.forget_session();
            }
            return;
        }

        let o = Opts::default();
        let helper = helper_opts(self.force, self.ungroup, self.anyway);
        let options = picks(st);
        let setting = chosen_setting(self.pick, &options);
        if self.seeded != Some(setting) {
            self.seeded = Some(setting);
            if let (Kind::Level { min, max }, Some(Value::Level(was))) = (setting.kind(), st.value(setting)) {
                self.levels = default_pair(was, min, max);
            }
        }
        let change = match setting.kind() {
            _ if setting == Setting::Trueplay => Ok(Change::trueplay()),
            Kind::Level { .. } => Change::levels(setting, self.levels.0, self.levels.1),
            _ => Change::parse(setting, None),
        };
        self.chosen = change.as_ref().ok().copied();
        let seat = seat_name(&self.seat);
        // the sub helper: which levels, if the sub can be stepped at all (the demo has no microphone, so it has no helper)
        let sub_tried = sub_levels(st, crate::adapters::demo::active());
        let blocked = match &change {
            Ok(c) => preflight(st, &sp.player().room, self.force, self.ungroup, c).err(),
            Err(why) => Some(crate::app::measure::Blocked { why: why.clone(), can_force: false, can_ungroup: false }),
        };
        let vol = measurement_volume(None, st.volume);
        // on a phone the microphone needs the person's yes first, and is named before anything plays
        let phone = crate::app::phone_mic::phone();
        // asked at most every 300 ms: each ask crosses into Java, and the window draws far more often than that
        let (access, mic_name) = self.mic_now(phone);
        let mic_step = phone.map(|_| crate::app::phone_mic::next(access));
        // nothing is switched in a test without a change, so a room that was never tuned may run it
        let blocked_null = crate::app::measure::preflight_null(st, &sp.player().room, self.force, self.ungroup).err();
        // the same checks as a measurement of the sub, so a refusal is said before any noise
        let blocked_sub = match &sub_tried {
            Some(Ok(tried)) => preflight(st, &sp.player().room, self.force, self.ungroup, &Change { setting: Setting::Sub, first: Value::Level(st.sub), second: Value::Level(tried[0]) }).err().map(|b| b.why),
            Some(Err(why)) => Some(why.clone()),
            None => None,
        };
        let mic_ready = mic_step.as_ref().is_none_or(|n| *n == crate::app::phone_mic::Next::Ready);
        if !mic_ready {
            // the answer comes from the phone's own screen: look again soon
            ctx.request_repaint_after(Duration::from_millis(300));
        }
        egui::Frame::new()
            .fill(INK_2)
            .stroke(egui::Stroke::new(1.0, ACCENT_DEEP))
            .corner_radius(2)
            .inner_margin(egui::Margin::same(14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(mono(msg!("window-measure-noise-title")).color(ACCENT));
                ui.add(
                    egui::Label::new(
                        RichText::new(if phone.is_some() {
                            msg!("window-measure-explain-phone", quiet = format!("{:.0}", o.secs), noise = format!("{:.0}", noise_seconds(&o)), volume = vol)
                        } else {
                            msg!("window-measure-explain", quiet = format!("{:.0}", o.secs), noise = format!("{:.0}", noise_seconds(&o)), volume = vol)
                        })
                        .color(PAPER),
                    )
                    .wrap(),
                );
                if phone.is_some() {
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(RichText::new(msg!("window-measure-mic", name = mic_name.as_str())).color(PAPER)).wrap());
                }
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(mono(msg!("window-measure-pick")));
                    for s in &options {
                        if toggle(ui, &s.name(), setting == *s).clicked() {
                            self.pick = Some(*s);
                        }
                    }
                });
                if let Kind::Level { min, max } = setting.kind() {
                    if setting != Setting::Trueplay {
                        ui.horizontal(|ui| {
                            ui.label(mono(msg!("window-measure-pick-first")));
                            ui.add(egui::DragValue::new(&mut self.levels.0).range(min..=max));
                            ui.label(mono(msg!("window-measure-pick-second")));
                            ui.add(egui::DragValue::new(&mut self.levels.1).range(min..=max));
                        });
                    }
                }
                // a seat is a place you measure at with Trueplay: its name is kept with the result, to compare the seats later
                if setting == Setting::Trueplay {
                    ui.horizontal(|ui| {
                        ui.label(mono(msg!("window-measure-seat")));
                        ui.add(super::theme::line_edit(&mut self.seat).hint_text(msg!("window-measure-seat-hint")).desired_width(140.0_f32.max(super::theme::hint_room(ui, &msg!("window-measure-seat-hint"))))).on_hover_text(msg!("window-measure-seat-tip"));
                    });
                    if let Err(why) = &seat {
                        ui.add(egui::Label::new(RichText::new(why).color(PAPER)).wrap());
                    }
                }
                if !st.grouped_with.is_empty() {
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(msg!("window-measure-group-ask", room = clean_text(&sp.player().room), others = crate::app::grouping::names(&st.grouped_with))).color(PAPER),
                        )
                        .wrap(),
                    );
                    ui.checkbox(&mut self.ungroup, super::theme::checkbox_text(msg!("window-measure-ungroup-box")));
                }
                let session_ok = self.session_settled(&ctx, sp);
                if let Some(c) = self.session.clone() {
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(RichText::new(msg!("window-measure-session", what = c.what(), room = c.room.as_str())).color(PAPER)).wrap());
                    ui.checkbox(&mut self.anyway, super::theme::checkbox_text(msg!("window-measure-session-box")));
                }
                if let Some(b) = blocked.as_ref().filter(|b| !b.can_ungroup) {
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(RichText::new(&b.why).color(PAPER)).wrap());
                    if b.can_force {
                        ui.checkbox(&mut self.force, super::theme::checkbox_text(msg!("window-measure-force-box")));
                    }
                }
                ui.add_space(4.0);
                match (&mic_step, phone) {
                    (Some(crate::app::phone_mic::Next::Wait(text)), _) => {
                        ui.add(egui::Label::new(RichText::new(text).color(PAPER)).wrap());
                    }
                    (Some(crate::app::phone_mic::Next::Ask { text, button }), Some(p)) => {
                        ui.add(egui::Label::new(RichText::new(text).color(PAPER)).wrap());
                        if primary(ui, button, false).clicked() {
                            p.ask();
                        }
                    }
                    (Some(crate::app::phone_mic::Next::Settings { text, button }), Some(p)) => {
                        ui.add(egui::Label::new(RichText::new(text).color(PAPER)).wrap());
                        if primary(ui, button, false).clicked() {
                            p.open_settings();
                        }
                    }
                    _ => {}
                }
                let why_blind = msg!("window-measure-blind-busy");
                ui.horizontal_wrapped(|ui| {
                    let go = blocked.is_none() && mic_ready && session_ok && (seat.is_ok() || setting != Setting::Trueplay) && !blind;
                    if ui.add_enabled_ui(go, |ui| primary(ui, &msg!("window-measure-play"), true)).inner.pipe_hint(blind, &why_blind).clicked() {
                        self.null_run = false;
                        self.job = Job::Measure;
                        self.wanted = true;
                    }
                    // the demo plays and listens to nothing, so there is nothing to compare with itself
                    let go_null = blocked_null.is_none() && mic_ready && session_ok && !crate::adapters::demo::active() && !blind;
                    if ui.add_enabled_ui(go_null, |ui| toggle(ui, &msg!("window-measure-null"), false).on_hover_text(msg!("window-measure-null-tip"))).inner.pipe_hint(blind, &why_blind).clicked() {
                        self.null_run = true;
                        self.job = Job::Measure;
                        self.wanted = true;
                    }
                    if toggle(ui, &msg!("window-cancel"), false).clicked() {
                        self.confirm = false;
                    }
                });
                // the sub helper: it plays the same noise at each of a few sub levels, so it says what it will do before the button
                if let Some(tried) = &sub_tried {
                    ui.add_space(8.0);
                    let tried_levels = tried.as_ref().ok();
                    let words = match tried {
                        Ok(levels) => subfit::intro(&clean_text(&sp.player().room), st.sub, levels, levels.len() as f64 * noise_seconds(&helper), vol),
                        Err(why) => why.clone(),
                    };
                    ui.add(egui::Label::new(RichText::new(words).color(PAPER)).wrap());
                    if let Some(why) = blocked_sub.as_ref().filter(|w| tried.is_ok() && blocked.as_ref().is_none_or(|b| b.why != **w)) {
                        ui.add(egui::Label::new(RichText::new(why).color(PAPER)).wrap());
                    }
                    let go_sub = blocked_sub.is_none() && mic_ready && session_ok && !blind;
                    if ui.add_enabled_ui(go_sub, |ui| primary(ui, &msg!("window-subfit-button"), true).on_hover_text(msg!("window-subfit-tip"))).inner.pipe_hint(blind, &why_blind).clicked() {
                        self.null_run = false;
                        self.job = Job::SubHelper;
                        self.steps = tried_levels.map_or(1, |l| l.len());
                        self.wanted = true;
                    }
                }
            });
    }

    /// What the sub helper found: the levels it tried as lines, what they say, and the buttons to use the best one or leave
    /// the sub as it is. Nothing here changes the speaker until "use this level" is pressed.
    fn fit_panel(&mut self, ui: &mut egui::Ui, sp: &Arc<dyn Device>, st: &State, blind: bool) {
        let Some(f) = &self.fitted else { return };
        if self.running.is_some() {
            return;
        }
        ui.add_space(6.0);
        ui.label(mono(msg!("window-subfit-title")));
        let lines: Vec<plot::Line> = f.lines.iter().map(|(name, db, now)| plot::Line { name: name.clone(), db, bold: *now }).collect();
        if !f.hz.is_empty() && !lines.is_empty() {
            plot::lines(ui, &f.hz, &lines, 130.0);
            plot::legend_for(ui, &lines);
            ui.add(egui::Label::new(prose(msg!("window-subfit-chart")).color(MUTED)).wrap());
        }
        ui.add(egui::Label::new(RichText::new(&f.verdict).color(PAPER)).wrap());
        // the result is about the sub as it was: if it was moved since, it no longer fits
        let moved = st.sub != f.was;
        if moved {
            ui.add(egui::Label::new(RichText::new(msg!("window-subfit-moved", was = Setting::Sub.shown(Value::Level(f.was)), now = Setting::Sub.shown(Value::Level(st.sub)))).color(PAPER)).wrap());
        }
        let setting = self.set_rx.is_some();
        let mut leave = false;
        let mut set = None;
        ui.horizontal_wrapped(|ui| {
            if let (Some(level), false) = (f.offer, moved) {
                if ui.add_enabled_ui(!setting && !blind, |ui| primary(ui, &msg!("window-subfit-use", level = Setting::Sub.shown(Value::Level(level))), false)).inner.pipe_hint(blind, &msg!("window-measure-blind-busy")).clicked() {
                    set = Some(level);
                }
            }
            if ui.add_enabled_ui(!setting, |ui| toggle(ui, &msg!("window-subfit-leave"), false)).inner.clicked() {
                leave = true;
            }
        });
        if leave {
            self.fitted = None;
        }
        if let Some(level) = set {
            self.set_level(ui.ctx(), sp, store(), level);
        }
    }

    /// "use this level": set the sub on a thread of its own (it is a call to the speaker), and say how it went through `drain`.
    /// The answer is in the window's words: it names no command.
    fn set_level(&mut self, ctx: &egui::Context, sp: &Arc<dyn Device>, notes: Arc<dyn crate::app::ports::Store>, level: i64) {
        let (tx, rx) = channel();
        self.set_rx = Some(rx);
        let (sp, ctx) = (sp.clone(), ctx.clone());
        thread::spawn(move || {
            let _ = tx.send(subfit::set(&*sp, &*notes, level).map_err(|why| msg!("window-subfit-set-failed", level = Setting::Sub.shown(Value::Level(level)), why = why)));
            ctx.request_repaint();
        });
    }

    /// One line after a software update, with a way to measure again. Reading the version is a network call, so it
    /// is done on a thread, again about every minute while the window is open, so an update that lands while it is
    /// open (or a measurement made elsewhere) is picked up. Showing the line and its buttons never starts the noise:
    /// "measure again" only opens the box that asks first, and the line is back if that box is cancelled.
    fn update_line(&mut self, ui: &mut egui::Ui, sp: &Arc<dyn Device>, st: &State) {
        const AGAIN: Duration = Duration::from_secs(60);
        // the state belongs to the room it was made for: another room starts from nothing
        let room = sp.player().uuid.clone();
        self.updates.for_room(&room);
        self.updates.running(self.running.is_some());
        self.updates.poll();
        let due = self.updates.checked.is_none_or(|at| at.elapsed() >= AGAIN);
        // the demo has no software, and a room without Trueplay has nothing to measure again
        if due && self.updates.rx.is_none() && self.running.is_none() && !crate::adapters::demo::active() && st.supports(Setting::Trueplay) && st.value(Setting::Trueplay).is_some() {
            self.updates.checked = Some(Instant::now());
            let (tx, rx) = channel();
            self.updates.rx = Some(rx);
            let (sp, ctx) = (sp.clone(), ui.ctx().clone());
            thread::spawn(move || {
                let kept = store_with_curves();
                let _ = tx.send((room, crate::app::update_notice::check(&*sp, &kept, &kept)));
                ctx.request_repaint();
            });
        }
        ui.ctx().request_repaint_after(AGAIN);
        // not while measuring, and not once the box is open: the person is already on their way
        if self.running.is_some() || self.confirm {
            return;
        }
        let Some(update) = self.updates.update.clone() else { return };
        ui.add(egui::Label::new(RichText::new(update.window_text()).color(PAPER)).wrap());
        if let Some(why) = &self.updates.failed {
            ui.add(egui::Label::new(RichText::new(why).color(PAPER)).wrap());
        }
        ui.horizontal_wrapped(|ui| {
            if primary(ui, &msg!("window-update-measure"), false).clicked() {
                // the line stays: it goes when a measurement is saved, or with "ignore this update"
                self.confirm = true;
                self.null_run = false;
                self.force = false;
                self.ungroup = false;
                self.forget_session();
                // the update is about Trueplay: the box opens on it, not on what was picked last time
                self.pick = Some(Setting::Trueplay);
                self.seeded = None;
            }
            if ui.button(mono_sized(msg!("window-update-dismiss"), 11.5).color(PAPER)).clicked() {
                let said = crate::app::update_notice::dismiss_said(&store_with_curves(), &self.updates.room, &update);
                self.updates.dismissed(said);
            }
        });
        ui.add_space(6.0);
    }

    /// What the phone says about the microphone, and its name, read again only when 300 ms old.
    fn mic_now(&mut self, phone: Option<&std::sync::Arc<dyn crate::app::phone_mic::PhoneMic>>) -> (crate::app::phone_mic::Access, String) {
        let Some(p) = phone else { return (crate::app::phone_mic::Access::Granted, String::new()) };
        if let Some((at, access, name)) = &self.mic_cache {
            if at.elapsed() < Duration::from_millis(300) {
                return (*access, name.clone());
            }
        }
        let (access, name) = (p.access(), crate::app::phone_mic::input_name(p.input().as_deref()));
        self.mic_cache = Some((Instant::now(), access, name.clone()));
        (access, name)
    }

    /// Pick an older run to draw next to the newest one. Reads what is already loaded: nothing plays.
    fn compare(&mut self, ui: &mut egui::Ui) {
        // the maths compares Trueplay on with Trueplay off: another setting is looked at on its own
        if !self.curves[0].change.is_trueplay() {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(mono(msg!("window-compare-title")));
            ui.add_space(4.0);
            if toggle(ui, &msg!("window-compare-none"), self.against.is_none()).clicked() {
                self.against = None;
            }
            for i in (1..self.curves.len()).filter(|&i| self.curves[i].change.is_trueplay()) {
                let label = plot::when_label(self.curves[i].when, self.tz);
                if toggle(ui, &label, self.against == Some(i)).clicked() {
                    self.against = Some(i);
                }
            }
        });
        // the list is rebuilt after every measurement (which also resets this), but never trust an index
        if self.against.is_some_and(|i| i == 0 || i >= self.curves.len() || !self.curves[i].change.is_trueplay()) {
            self.against = None;
        }
        let Some(old) = self.against.and_then(|i| self.curves.get(i)) else { return };
        ui.checkbox(&mut self.room_only, super::theme::checkbox_text(msg!("window-compare-room-only")));
        let which = if self.room_only { Which::RoomOnly } else { Which::TrueplayOn };
        let key = (self.against.unwrap_or(0), self.room_only, self.curves[0].when, old.when);
        if self.shown.as_ref().is_none_or(|(k, _)| *k != key) {
            self.shown = Some((key, compare_curves(old.clone(), self.curves[0].clone(), which).result));
        }
        let Some((_, cmp)) = &self.shown else { return };
        plot::compare(ui, cmp, 170.0);
        ui.add(egui::Label::new(RichText::new(cmp.summary()).color(PAPER)).wrap());
        if let Some(note) = crate::domain::compare::software_note(old, &self.curves[0]) {
            ui.add(egui::Label::new(RichText::new(note).color(PAPER)).wrap());
        }
        if let Some(note) = cmp.overall_note() {
            ui.add(egui::Label::new(prose_sized(note, 12.0)).wrap());
        }
        for line in wobble_lines() {
            ui.add(egui::Label::new(prose_sized(line, 12.0)).wrap());
        }
    }

    fn chart(&mut self, ui: &mut egui::Ui) {
        let Some(c) = self.curves.get(self.sel) else {
            ui.label(
                RichText::new(room_intro(cfg!(target_os = "android") || self.phone_look)).color(PAPER),
            );
            return;
        };
        let ghosts: Vec<&Curve> = self.curves.iter().enumerate().filter(|(i, other)| *i != self.sel && other.change == c.change).map(|(_, c)| c).take(3).collect();
        plot::curve(ui, c, &ghosts, 210.0);
        ui.label(prose_sized(chart_summary(c), 12.0));
        if let Some(line) = extremes_line(plot::extremes(c)) {
            ui.label(RichText::new(line).color(PAPER));
        }
        // no file picker on a phone; the picture is made from the saved measurement, so nothing plays
        #[cfg(not(target_os = "android"))]
        {
            let (tz, which) = (self.tz, self.sel);
            if toggle(ui, &msg!("window-measure-picture"), false).on_hover_text(msg!("window-measure-picture-tip")).clicked() {
                let c = self.curves[which].clone();
                let picked = rfd::FileDialog::new().add_filter("PNG", &["png"]).set_file_name(crate::ui::picture::file_name(&c, tz)).save_file();
                if let Some(path) = picked {
                    self.picture_note = Some(match crate::ui::picture::save(&c, tz, &path, true) {
                        Ok(()) => msg!("picture-saved", file = path.display().to_string()),
                        Err(e) => e.to_string(),
                    });
                }
            }
            if let Some(note) = &self.picture_note {
                ui.label(prose_sized(note.clone(), 12.0));
            }
        }
        if self.curves.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                ui.label(mono(msg!("window-chart-runs")));
                ui.add_space(4.0);
                for i in 0..self.curves.len() {
                    let label = plot::when_label(self.curves[i].when, self.tz);
                    if toggle(ui, &label, i == self.sel).clicked() {
                        self.sel = i;
                        self.picture_note = None;
                    }
                }
            });
            self.compare(ui);
        }
    }
}

/// What the picker offers: any setting a measurement can switch that this speaker has and tells us the value of.
/// New settings with a level or a switch show up here without a change.
pub(super) fn picks(st: &State) -> Vec<Setting> {
    // Trueplay first: it is the default
    let mut all: Vec<Setting> = measurable_settings().into_iter().filter(|&s| st.supports(s) && st.value(s).is_some()).collect();
    all.sort_by_key(|&s| s != Setting::Trueplay);
    all
}

/// The picked setting if the speaker still offers it; else Trueplay when the room has it, else the first one.
pub(super) fn chosen_setting(pick: Option<Setting>, options: &[Setting]) -> Setting {
    pick.filter(|s| options.contains(s)).or_else(|| options.contains(&Setting::Trueplay).then_some(Setting::Trueplay)).or_else(|| options.first().copied()).unwrap_or(Setting::Trueplay)
}

/// Two values to start from for a level: where it is now, and four steps up (down when that is past the top).
pub(super) fn default_pair(was: i64, min: i64, max: i64) -> (i64, i64) {
    let other = if was + 4 <= max { was + 4 } else { (was - 4).max(min) };
    (was, other)
}

/// How many bands really changed in this run, and how it was measured.
fn chart_summary(c: &Curve) -> String {
    crate::ui::picture::summary(c)
}

/// The deepest cut and the biggest lift, in one sentence; nothing when there is neither.
fn extremes_line((cut, lift): (Option<plot::Point>, Option<plot::Point>)) -> Option<String> {
    let said = |(f, db): plot::Point| (format!("{db:+.1}"), plot::hz_label(f));
    Some(match (cut.map(said), lift.map(said)) {
        (Some((cut, cut_hz)), Some((lift, lift_hz))) => msg!("window-chart-extremes-both", cut = cut, cut_hz = cut_hz, lift = lift, lift_hz = lift_hz),
        (Some((cut, cut_hz)), None) => msg!("window-chart-extremes-cut", cut = cut, cut_hz = cut_hz),
        (None, Some((lift, lift_hz))) => msg!("window-chart-extremes-lift", lift = lift, lift_hz = lift_hz),
        (None, None) => return None,
    })
}

/// What the measure part says before there is a chart. The microphone is the phone's on a phone, and the computer's on a computer.
fn room_intro(on_phone: bool) -> String {
    if on_phone {
        msg!("window-room-intro-phone")
    } else {
        msg!("window-room-intro")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::update_notice::Update;

    fn update(after: &str) -> Update {
        Update { before: "98.1".into(), after: after.into() }
    }

    #[test]
    fn the_update_line_is_dropped_when_the_room_changes_and_late_answers_for_another_room_are_ignored() {
        let mut u = UpdateState::default();
        u.for_room("RINCON_A");
        u.found("RINCON_A", Some(update("99.9")));
        u.dismissed(Some("could not keep it".into()));
        assert!(u.update.is_some() && u.failed.is_some());
        u.for_room("RINCON_A");
        assert!(u.update.is_some(), "the same room keeps its line");
        u.for_room("RINCON_B");
        assert!(u.update.is_none() && u.failed.is_none() && u.checked.is_none(), "another room starts from nothing");
        // a look that was started for room A answers after the switch to B
        u.found("RINCON_A", Some(update("99.9")));
        assert!(u.update.is_none(), "so \"ignore\" can never be kept under the wrong room");
        assert_eq!(u.room, "RINCON_B");
    }

    #[test]
    fn when_a_measurement_ends_the_line_is_dropped_and_looked_at_again_at_once() {
        let mut u = UpdateState::default();
        u.for_room("RINCON_A");
        u.running(false);
        u.found("RINCON_A", Some(update("99.9")));
        u.dismissed(Some("could not keep it".into()));
        u.checked = Some(Instant::now());
        u.running(true);
        assert!(u.update.is_some(), "kept while it runs");
        u.running(true);
        u.running(false);
        assert!(u.update.is_none() && u.failed.is_none(), "the stale line is gone");
        assert!(u.checked.is_none() && u.rx.is_none(), "so the next draw looks again");
        assert_eq!(u.room, "RINCON_A", "it is still that room's");
    }

    #[test]
    fn a_reason_goes_when_the_update_goes_or_changes_and_stays_while_it_is_the_same() {
        let mut u = UpdateState::default();
        u.for_room("RINCON_A");
        u.found("RINCON_A", Some(update("99.9")));
        u.dismissed(Some("could not keep it".into()));
        u.found("RINCON_A", Some(update("99.9")));
        assert!(u.failed.is_some(), "the same update, looked at again");
        u.found("RINCON_A", Some(update("100.2")));
        assert!(u.failed.is_none(), "a newer update is a new question");
        u.dismissed(Some("again".into()));
        u.found("RINCON_A", None);
        assert!(u.update.is_none() && u.failed.is_none(), "a measurement was made elsewhere");
        u.found("RINCON_A", Some(update("100.2")));
        u.dismissed(None);
        assert!(u.update.is_none() && u.failed.is_none());
    }
    use crate::app::fakes::MemStore;
    use crate::i18n::tests::in_language;

    fn running_room(rx: Receiver<Progress>, cancel: Arc<AtomicBool>) -> Room {
        Room { rx: Some(rx), cancel: Some(cancel), running: Some((Instant::now(), 10.0)), ..Default::default() }
    }

    #[test]
    fn a_run_that_stopped_at_a_session_it_cant_put_back_goes_back_to_the_box_with_the_question() {
        use crate::app::session::CantPutBack;
        let (tx, rx) = channel();
        let c = CantPutBack { room: "Den".into(), session: crate::domain::Session::SpotifyApp, moving: false };
        tx.send(Progress::Log("starting".into())).unwrap();
        tx.send(Progress::Asked(c.clone())).unwrap();
        let mut room = running_room(rx, Arc::default());
        room.anyway = true;
        // no status line, no error text: the box is where the question is
        assert_eq!(room.drain_with(&egui::Context::default(), Room::default), None);
        assert!(!room.running() && room.rx.is_none() && room.confirm, "the box is open again, the run is over");
        assert_eq!(room.session, Some(c));
        assert!(!room.anyway, "the old yes does not carry over");
        // and it never shows the command line's flag
        let said = in_language("en", || crate::i18n::msg!("window-measure-session", what = "Spotify", room = "Den"));
        assert!(!said.contains("--anyway"), "{said}");
    }

    #[test]
    fn a_measuring_thread_that_crashed_does_not_leave_the_window_stuck() {
        let (tx, rx) = channel();
        tx.send(Progress::Log("pass 1/6".into())).unwrap();
        drop(tx); // the thread died without a Done
        let mut room = running_room(rx, Arc::default());
        room.close_after = true;
        let said = room.drain_with(&egui::Context::default(), Room::default).expect("it ends the run");
        assert_eq!(said, Err(lost()));
        assert!(!room.running(), "the window can be closed again");
        assert!(lost().contains("Sonos app") && lost().contains("try again"));
    }

    #[test]
    fn a_run_that_is_still_going_is_left_alone() {
        let (tx, rx) = channel();
        tx.send(Progress::Log("pass 1/6".into())).unwrap();
        let mut room = running_room(rx, Arc::default());
        assert!(room.drain_with(&egui::Context::default(), Room::default).is_none());
        assert!(room.running() && room.log == "pass 1/6");
        drop(tx);
    }

    #[test]
    fn a_finished_run_says_it_is_back_but_a_failed_put_back_says_what_to_do() {
        let (tx, rx) = channel();
        tx.send(Progress::Done(Err("The volume is 40, and it was 30. Set it back to 30.".into()), true)).unwrap();
        let mut room = running_room(rx, Arc::default());
        room.close_after = true;
        let said = room.drain_with(&egui::Context::default(), Room::default);
        assert_eq!(said, Some(Err("The volume is 40, and it was 30. Set it back to 30.".into())));
        assert!(!closes_after(true, true), "the window stays open for the person to read it");
        assert!(closes_after(true, false) && !closes_after(false, false));
        let (tx, rx) = channel();
        tx.send(Progress::Done(Err("stopped".into()), false)).unwrap();
        let mut room = running_room(rx, Arc::default());
        assert_eq!(room.drain_with(&egui::Context::default(), Room::default), Some(Err("stopped".into())));
    }

    #[test]
    fn the_last_chance_stops_the_measurement_and_waits_until_it_is_back() {
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let t = thread::spawn(move || {
            while !flag.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(5));
            }
            thread::sleep(Duration::from_millis(100)); // putting things back takes a moment
            let _ = tx.send(Progress::Done(Err("stopped".into()), false));
        });
        let mut room = running_room(rx, cancel.clone());
        let t0 = Instant::now();
        room.stop_and_wait(Duration::from_secs(10));
        assert!(cancel.load(Ordering::SeqCst), "the measurement was told to stop");
        assert!(t0.elapsed() >= Duration::from_millis(100) && t0.elapsed() < Duration::from_secs(5), "it waited for the put back, not for the limit");
        t.join().unwrap();
    }

    #[test]
    fn the_last_chance_gives_up_at_the_limit_and_does_nothing_when_nothing_runs() {
        let (_tx, rx) = channel::<Progress>();
        let mut room = running_room(rx, Arc::default());
        let t0 = Instant::now();
        room.stop_and_wait(Duration::from_millis(150));
        assert!(t0.elapsed() >= Duration::from_millis(150) && t0.elapsed() < Duration::from_secs(5));
        let t0 = Instant::now();
        Room::default().stop_and_wait(Duration::from_secs(30));
        assert!(t0.elapsed() < Duration::from_secs(1));
    }

    fn curve(bands: usize, real: usize, pairs: usize) -> Curve {
        use crate::domain::measurement::Band;
        // a band is real when it differs by more than its interval
        let band = |i: usize| Band { hz: 100.0 * (i + 1) as f64, on_db: 0.0, off_db: 0.0, diff_db: if i < real { 6.0 } else { 0.0 }, null_db: 0.5, ci_db: 0.5, snr_db: 20.0 };
        Curve { bands: (0..bands).map(band).collect(), offset_db: 0.0, pairs, secs: 6.0, vol: 25, mic: String::new(), mic_sr: 48_000, when: 0, change: Change::trueplay(), software: String::new(), room: String::new(), dials: Vec::new(), seat: String::new(), file: None }
    }

    #[test]
    fn the_summary_under_the_chart_is_whole_sentences_with_plurals() {
        assert_eq!(chart_summary(&curve(12, 3, 4)), "3 of 12 bands changed for real. Measurement noise is ±0.5 dB. 4 pairs of 6 s at volume 25.");
        // one pair is "1 pair", which used to read "1 pairs"
        assert_eq!(chart_summary(&curve(12, 3, 1)), "3 of 12 bands changed for real. Measurement noise is ±0.5 dB. 1 pair of 6 s at volume 25.");
        in_language("xx", || {
            assert_eq!(chart_summary(&curve(12, 3, 4)), "xx: 3 of 12 bands changed for real. Measurement noise is ±0.5 dB. xx: 4 pairs of 6 s at volume 25.");
            assert_eq!(chart_summary(&curve(1, 0, 1)), "xx: 0 of 1 band changed for real. Measurement noise is ±0.5 dB. xx: 1 pair of 6 s at volume 25.");
        });
    }

    #[test]
    fn the_deepest_cut_and_biggest_lift_are_whole_sentences() {
        let both = extremes_line((Some((120.0, -3.24)), Some((6349.6, 2.0)))).unwrap();
        assert_eq!(both, "Deepest cut -3.2 dB at 120 Hz, biggest lift +2.0 dB at 6.3 kHz.");
        assert_eq!(extremes_line((Some((120.0, -3.24)), None)).unwrap(), "Deepest cut -3.2 dB at 120 Hz.");
        // alone, it starts with a capital like any sentence
        assert_eq!(extremes_line((None, Some((6349.6, 2.0)))).unwrap(), "Biggest lift +2.0 dB at 6.3 kHz.");
        assert_eq!(extremes_line((None, None)), None);
        in_language("xx", || {
            assert_eq!(extremes_line((None, Some((99.0, 1.0)))).unwrap(), "xx: Biggest lift +1.0 dB at xx: 99 Hz.");
            assert_eq!(extremes_line((Some((99.0, -1.0)), None)).unwrap(), "xx: Deepest cut -1.0 dB at xx: 99 Hz.");
        });
    }

    #[test]
    fn a_running_measurement_says_where_it_is_in_plain_words() {
        assert_eq!(stage_words(Stage::Quiet), "listening to the quiet room");
        assert_eq!(stage_words(Stage::Noise { n: 2, total: 6 }), "playing noise, 2 of 6");
        assert_eq!(stage_words(Stage::Analysing), "working out the result");
        assert_eq!(stage_words(Stage::PuttingBack), "putting your settings back");
        in_language("xx", || {
            assert_eq!(stage_words(Stage::Quiet), "xx: listening to the quiet room");
            assert_eq!(stage_words(Stage::Noise { n: 2, total: 6 }), "xx: playing noise, 2 of 6");
        });
        assert_eq!(msg!("window-section-measure"), "measure");
        assert_eq!(msg!("window-measure-what-changed"), "what Trueplay and the settings change");
    }

    #[test]
    fn the_rooms_words_come_out_in_the_chosen_language() {
        in_language("xx", || {
            assert_eq!(lost(), "xx: The measurement stopped unexpectedly. Check the volume and the sound settings in the Sonos app and put them back if they changed. Then try again.");
            assert_eq!(msg!("window-measuring", elapsed = "4", total = "60", log = "pass 1/6"), "xx: measuring, 4 of about 60 s: pass 1/6");
            assert_eq!(msg!("window-measure-grouped-now", room = "Den"), "xx: Den is in a group now. Tick the box to take it out of the group for the measurement, then try again.");
            assert!(msg!("window-measure-explain", quiet = "6", noise = "30", volume = 25).starts_with("xx: First 6 seconds"));
        });
    }
    #[test]
    fn a_phone_is_told_about_its_own_microphone_and_a_computer_about_its_own() {
        let (computer, phone) = (room_intro(false), room_intro(true));
        assert!(computer.contains("this computer's microphone") && !computer.contains("this phone"), "{computer}");
        assert!(phone.contains("this phone's microphone") && !phone.contains("computer"), "{phone}");
        in_language("nl", || {
            assert!(room_intro(false).contains("deze computer") && !room_intro(false).contains("deze telefoon"));
            assert!(room_intro(true).contains("deze telefoon") && !room_intro(true).contains("computer"));
        });
    }

    #[test]
    fn the_picker_offers_what_the_speaker_has_and_a_new_level_or_switch_without_a_change() {
        use crate::domain::{Capabilities, Trueplay};
        let bar = State { caps: Capabilities { sub: false, surrounds: false, height: false, tv: true, line_in: true, fixed_volume: false }, trueplay: Trueplay::NotTuned, ..State::default() };
        let keys = |st: &State| picks(st).iter().map(|s| s.key()).collect::<Vec<_>>();
        assert_eq!(keys(&bar), ["bass", "treble", "loudness", "night"], "no sub, no height, and a room never tuned has no Trueplay to pick");
        let full = State { trueplay: Trueplay::On, ..State::default() };
        assert_eq!(keys(&full), ["trueplay", "bass", "treble", "loudness", "sub", "surround", "height", "night"]);
        assert_eq!(chosen_setting(None, &picks(&full)), Setting::Trueplay);
        assert_eq!(chosen_setting(Some(Setting::Sub), &picks(&full)), Setting::Sub);
        assert_eq!(chosen_setting(Some(Setting::Sub), &picks(&bar)), Setting::Bass, "a pick the speaker lost falls back to what it has");
        assert_eq!(chosen_setting(None, &[]), Setting::Trueplay);
    }

    /// The newest measurement of a speaker with a bump in the bass (or none).
    fn bass_curve(bass_db: f64, when: u64) -> Curve {
        use crate::domain::measurement::{band_centres, Band};
        let bands = band_centres(48_000)
            .into_iter()
            .map(|hz| {
                let raw = (if hz < 90.0 { bass_db } else { 0.0 }) - 10.0 * (hz / 1000.0).log10();
                Band { hz, on_db: raw, off_db: raw, diff_db: 0.0, null_db: 0.2, ci_db: 0.5, snr_db: 20.0 }
            })
            .collect();
        Curve { bands, offset_db: 0.0, pairs: 4, secs: 10.0, vol: 12, mic: String::new(), mic_sr: 48_000, when, change: Change::trueplay(), dials: crate::domain::measurement::dials_of(&tuned()), software: String::new(), room: here().uuid, seat: String::new(), file: None }
    }

    fn here() -> Player {
        Player::new("192.0.2.49", "RINCON_HERE01400", "Den")
    }

    fn tuned() -> State {
        State { trueplay: crate::domain::Trueplay::On, sub: 2, ..State::default() }
    }

    #[test]
    fn a_suggestion_is_offered_for_a_clear_bump_only_and_trying_it_asks_for_one_change() {
        let st = tuned();
        let mut room = Room { curves: vec![bass_curve(6.0, 9)], ..Default::default() };
        let s = room.offered(&st, &here()).expect("a clear bump gives a suggestion");
        assert_eq!((s.setting, s.to), (Setting::Sub, 0));
        assert_eq!(room.take_try(), None, "offering changes nothing");
        // flat, noisy or no measurement: nothing is shown
        assert!(Room { curves: vec![bass_curve(0.0, 9)], ..Default::default() }.offered(&st, &here()).is_none());
        assert!(Room::default().offered(&st, &here()).is_none());
        let mut noisy = bass_curve(6.0, 9);
        noisy.bands.iter_mut().for_each(|b| b.ci_db = 8.0);
        assert!(Room { curves: vec![noisy], ..Default::default() }.offered(&st, &here()).is_none());
        // not while a measurement runs
        room.running = Some((Instant::now(), 10.0));
        assert!(room.offered(&st, &here()).is_none());
        room.running = None;
        // pressing the button is the same as the person asking: it leaves one change for the window to send, once
        room.try_wanted = Some(s.clone());
        assert_eq!(room.take_try(), Some(s));
        assert_eq!(room.take_try(), None);
        // once the speaker's sub has moved (the try worked), the same measurement is not offered again
        assert!(room.offered(&State { sub: 0, ..tuned() }, &here()).is_none(), "the same measurement does not suggest a second step");
        assert!(matches!(room.verdict(&State { sub: 0, ..tuned() }, &here()), Some(Verdict::Changed(Setting::Sub))));
        room.curves.insert(0, Curve { dials: crate::domain::measurement::dials_of(&State { sub: 0, ..tuned() }), ..bass_curve(6.0, 10) });
        assert!(room.offered(&State { sub: 0, ..tuned() }, &here()).is_some(), "a new measurement does");
        // another room's measurement, or one with no room in its file, is not this room's
        let elsewhere = Curve { room: "RINCON_OTHER01400".into(), ..bass_curve(6.0, 11) };
        let unnamed = Curve { room: String::new(), ..bass_curve(6.0, 12) };
        let mixed = Room { curves: vec![elsewhere.clone(), unnamed.clone()], ..Default::default() };
        assert!(mixed.ours(&here()).is_none() && mixed.offered(&st, &here()).is_none() && mixed.verdict(&st, &here()).is_none());
        let mixed = Room { curves: vec![elsewhere, unnamed, bass_curve(6.0, 9)], ..Default::default() };
        assert_eq!(mixed.ours(&here()).map(|c| c.when), Some(9), "the newest of this room, past newer ones from elsewhere");
        // flat and noisy say it in one short line, which is a message of its own
        assert!(matches!(Room { curves: vec![bass_curve(0.0, 9)], ..Default::default() }.verdict(&st, &here()), Some(Verdict::Flat)));
        assert!(matches!(Room { curves: vec![Curve { dials: Vec::new(), ..bass_curve(6.0, 9) }], ..Default::default() }.verdict(&st, &here()), Some(Verdict::Old)));
    }

    #[test]
    fn the_window_says_why_there_is_none_in_its_own_words_and_never_names_a_command() {
        let st = tuned();
        let ours = bass_curve(6.0, 9);
        // a newer file that could not be read stops it, like the command line
        let room = Room { curves: vec![ours.clone()], unread: true, ..Default::default() };
        let said = room.refusal(&here()).expect("refused");
        assert!(said.contains("could not be read") && said.contains("measure the room") && !said.contains("sonostune measure"), "{said}");
        // another room's, or an old file with no room
        let room = Room { curves: vec![Curve { room: "RINCON_OTHER01400".into(), ..ours.clone() }], ..Default::default() };
        let said = room.refusal(&here()).expect("refused");
        assert!(said.contains("Den") && said.contains("measure the room") && !said.contains("sonostune measure"), "{said}");
        // nothing saved, one of ours, or a measurement running: nothing to say here
        assert!(Room::default().refusal(&here()).is_none());
        assert!(Room { curves: vec![ours.clone()], ..Default::default() }.refusal(&here()).is_none());
        assert!(Room { curves: vec![Curve { room: "RINCON_OTHER01400".into(), ..ours.clone() }], running: Some((Instant::now(), 1.0)), ..Default::default() }.refusal(&here()).is_none());
        // the other reasons are said without a command too
        for v in [Verdict::Noisy, Verdict::Old, Verdict::Changed(Setting::Sub)] {
            let said = v.say_window();
            assert!(said.contains("measure the room") && !said.contains("sonostune measure"), "{said}");
        }
        let _ = st;
    }

    #[test]
    fn the_suggestion_words_come_out_in_the_chosen_language() {
        in_language("xx", || {
            assert!(msg!("window-suggest-try").starts_with("xx: ") && msg!("window-suggest-tried", change = "sub -> 0").starts_with("xx: ") && msg!("window-suggest-none").starts_with("xx: ") && msg!("suggest-measure-again-window", button = "b").starts_with("xx: "));
        });
    }

    #[test]
    fn two_levels_to_start_from_stay_inside_the_range() {
        assert_eq!(default_pair(2, -15, 15), (2, 6));
        assert_eq!(default_pair(13, -15, 15), (13, 9));
        assert_eq!(default_pair(-14, -15, 15), (-14, -10));
        assert_eq!(default_pair(2, 0, 3), (2, 0), "never outside a short range");
        for was in -10..=10 {
            let (a, b) = default_pair(was, -10, 10);
            assert!(Change::levels(Setting::Bass, a, b).is_ok(), "{was}");
        }
    }

    use crate::domain::subfit::{Report, Row as FitRow, Verdict as FitVerdict};

    fn fit_row(level: i64, now: bool, shape: &[f64]) -> FitRow {
        FitRow { level, now, shape_db: shape.to_vec(), wobble_db: vec![0.3; shape.len()], uneven_db: 1.0, wobble: 0.3 }
    }

    fn found(verdict: FitVerdict) -> subfit::Outcome {
        subfit::Outcome { was: 3, report: Report { hz: vec![60.0, 80.0, 100.0], rows: vec![fit_row(1, false, &[2.0, -1.0, 0.0]), fit_row(3, true, &[1.0, 0.0, -1.0]), fit_row(5, false, &[0.1, 0.0, -0.1])], verdict } }
    }

    #[test]
    fn a_seat_name_is_cleaned_or_refused_in_the_windows_words() {
        assert_eq!(seat_name(""), Ok(String::new()));
        assert_eq!(seat_name("   "), Ok(String::new()), "blank is no seat");
        assert_eq!(seat_name("  Left   sofa "), Ok("Left sofa".to_string()));
        let too_long = seat_name(&"x".repeat(crate::domain::seats::MAX_SEAT_CHARS + 1)).unwrap_err();
        assert!(too_long.contains("sofa") && !too_long.contains("sonostune") && !too_long.contains("--"), "{too_long}");
        assert!(seat_name(&"x".repeat(crate::domain::seats::MAX_SEAT_CHARS)).is_ok(), "the longest name that fits");
    }

    #[test]
    fn the_sub_helper_is_offered_only_for_a_room_with_a_sub_and_a_microphone() {
        use crate::domain::Capabilities;
        let with_sub = State { sub: 3, ..State::default() };
        assert_eq!(sub_levels(&with_sub, false), Some(Ok(vec![-1, 1, 5, 7])));
        let without = State { caps: Capabilities { sub: false, ..State::default().caps }, ..State::default() };
        assert_eq!(sub_levels(&without, false), None, "no sub, no helper");
        assert_eq!(sub_levels(&with_sub, true), None, "the demo has no microphone");
        // a sub at the top steps down only
        assert_eq!(sub_levels(&State { sub: 15, ..State::default() }, false), Some(Ok(vec![11, 13])));
    }

    #[test]
    fn what_the_helper_found_is_a_line_per_level_and_the_flattest_is_offered_only_when_clear() {
        let clear = fit_view(&found(FitVerdict::Clear { index: 2, better_db: 1.5 }));
        assert_eq!((clear.was, clear.offer), (3, Some(5)));
        assert_eq!(clear.lines.len(), 3);
        assert_eq!(clear.lines.iter().map(|l| l.2).collect::<Vec<_>>(), [false, true, false], "the level the sub is at is the thick line");
        assert!(clear.lines[1].0.contains("now") && clear.lines.iter().all(|l| l.1.len() == clear.hz.len()));
        assert!(clear.verdict.contains("+5") && clear.verdict.contains("flattest"), "{}", clear.verdict);
        // the best level is where the sub is already: nothing to offer
        let same = fit_view(&found(FitVerdict::Clear { index: 1, better_db: 1.5 }));
        assert_eq!(same.offer, None);
        assert!(same.verdict.contains("already"), "{}", same.verdict);
        // no clear winner, or too little heard: nothing to offer, and the words name no option to type
        for v in [FitVerdict::NoClear, FitVerdict::TooFew] {
            let view = fit_view(&found(v));
            assert_eq!(view.offer, None);
            assert!(!view.verdict.contains("--") && !view.verdict.contains("sonostune"), "{}", view.verdict);
        }
        // the command line still names its options
        assert!(found(FitVerdict::NoClear).verdict_text().contains("--pairs") && found(FitVerdict::TooFew).verdict_text().contains("--volume"));
    }

    #[test]
    fn the_window_and_the_command_give_the_same_answer_when_a_level_wins() {
        let o = found(FitVerdict::Clear { index: 2, better_db: 1.5 });
        assert_eq!(o.window_verdict(), o.verdict_text());
    }

    #[test]
    fn the_result_of_a_helper_run_stays_on_screen_after_the_run_ends_and_a_new_run_clears_it() {
        let (tx, rx) = channel();
        tx.send(Progress::Fitted(Box::new(found(FitVerdict::Clear { index: 2, better_db: 1.5 })))).unwrap();
        tx.send(Progress::Done(Ok(()), false)).unwrap();
        let mut room = running_room(rx, Arc::default());
        room.job = Job::SubHelper;
        let said = room.drain_with(&egui::Context::default(), Room::default).expect("it ended").unwrap();
        assert!(said.contains("+3") && said.contains("Nothing is changed until"), "{said}");
        assert!(!room.running());
        assert_eq!(room.fitted.as_ref().and_then(|f| f.offer), Some(5), "the result and its button survive the reset");
        // a helper that failed leaves no result behind
        let (tx, rx) = channel();
        tx.send(Progress::Done(Err("The microphone is busy.".into()), false)).unwrap();
        let mut room = running_room(rx, Arc::default());
        room.job = Job::SubHelper;
        assert_eq!(room.drain_with(&egui::Context::default(), Room::default), Some(Err("The microphone is busy.".into())));
        assert!(room.fitted.is_none());
    }

    /// Run the thread that sets the sub to its end and say what the window would show.
    fn set_and_wait(sp: &Arc<dyn Device>, notes: Arc<MemStore>, level: i64) -> (Room, Result<String, String>) {
        let mut room = Room { fitted: Some(fit_view(&found(FitVerdict::Clear { index: 2, better_db: 1.5 }))), ..Default::default() };
        let ctx = egui::Context::default();
        room.set_level(&ctx, sp, notes, level);
        let t0 = Instant::now();
        loop {
            if let Some(said) = room.drain_with(&ctx, Room::default) {
                return (room, said);
            }
            assert!(t0.elapsed() < Duration::from_secs(10), "the sub was never set");
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn use_this_level_sets_the_sub_keeps_an_undo_step_and_clears_the_result() {
        let fake = Arc::new(crate::app::fakes::FakeSpeaker::new());
        fake.edit(|s| s.sub = 3);
        let sp: Arc<dyn Device> = fake.clone();
        let notes = Arc::new(MemStore::default());
        let (room, said) = set_and_wait(&sp, notes.clone(), 5);
        assert_eq!(said, Ok("The sub is now at +5.".to_string()));
        assert_eq!(fake.state().sub, 5);
        assert!(room.fitted.is_none() && room.set_rx.is_none());
        assert!(crate::app::ports::Store::load_undo(&*notes, &fake.player().uuid).unwrap().is_some(), "the undo button brings the old level back");
    }

    #[test]
    fn a_sub_that_will_not_be_set_says_what_to_do_in_the_windows_words() {
        let fake = Arc::new(crate::app::fakes::FakeSpeaker::new());
        fake.edit(|s| s.sub = 3);
        fake.fail_writes_of(Setting::Sub);
        let sp: Arc<dyn Device> = fake.clone();
        let (_, said) = set_and_wait(&sp, Arc::new(MemStore::default()), 5);
        let said = said.unwrap_err();
        assert!(said.contains("+5") && said.contains("slider") && said.contains("The reason:"), "{said}");
        assert!(!said.contains("sonostune sub"), "no command: {said}");
        assert_eq!(fake.state().sub, 3, "nothing changed");
    }

    #[test]
    fn a_sub_write_in_flight_counts_as_busy_for_the_blind_test_until_it_answers() {
        let (tx, rx) = channel::<Result<String, String>>();
        let mut room = Room { set_rx: Some(rx), ..Default::default() };
        assert!(room.setting_sub() && !room.running());
        assert_eq!(room.drain_with(&egui::Context::default(), Room::default), None);
        assert!(room.setting_sub(), "still waiting for the answer");
        tx.send(Ok("The sub is now at +5.".into())).unwrap();
        assert!(room.drain_with(&egui::Context::default(), Room::default).is_some());
        assert!(!room.setting_sub());
    }

    #[test]
    fn a_setting_thread_that_died_is_said_not_waited_for() {
        let (tx, rx) = channel::<Result<String, String>>();
        drop(tx);
        let mut room = Room { set_rx: Some(rx), fitted: Some(fit_view(&found(FitVerdict::NoClear))), ..Default::default() };
        assert_eq!(room.drain_with(&egui::Context::default(), Room::default), Some(Err(lost_sub())));
        assert!(room.set_rx.is_none());
        assert!(lost_sub().contains("by hand"));
    }

    #[test]
    fn a_helper_run_stopped_in_the_window_leaves_no_result_and_says_it_stopped() {
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let mut room = running_room(rx, cancel.clone());
        room.job = Job::SubHelper;
        room.fitted = Some(fit_view(&found(FitVerdict::NoClear)));
        room.stop(false);
        assert!(cancel.load(Ordering::SeqCst) && room.stopping());
        tx.send(Progress::Done(Err(crate::app::measure::stopped_text()), false)).unwrap();
        let said = room.drain_with(&egui::Context::default(), Room::default);
        assert_eq!(said, Some(Err(crate::app::measure::stopped_text())));
        assert!(room.fitted.is_none() && !room.running(), "a stopped run has no result to use");
    }

    #[test]
    fn the_result_panel_draws_with_and_without_an_offer_and_when_the_sub_moved() {
        let sp: Arc<dyn Device> = Arc::new(crate::app::fakes::FakeSpeaker::new());
        let ctx = egui::Context::default();
        for (verdict, sub_now) in [(FitVerdict::Clear { index: 2, better_db: 1.5 }, 3), (FitVerdict::Clear { index: 2, better_db: 1.5 }, 7), (FitVerdict::NoClear, 3), (FitVerdict::TooFew, 3)] {
            let mut room = Room { fitted: Some(fit_view(&found(verdict))), ..Default::default() };
            let st = State { sub: sub_now, ..State::default() };
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| room.fit_panel(ui, &sp, &st, false));
            out.textures_delta.clear();
            assert!(room.fitted.is_some() && room.set_rx.is_none(), "drawing changes nothing and sets nothing");
        }
        // while a run is going the old result is not drawn over it
        let mut room = Room { fitted: Some(fit_view(&found(FitVerdict::NoClear))), running: Some((Instant::now(), 10.0)), ..Default::default() };
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| room.fit_panel(ui, &sp, &State::default(), false));
        out.textures_delta.clear();
    }

    #[test]
    fn the_helper_and_seat_words_come_out_in_the_chosen_language() {
        in_language("xx", || {
            assert!(found(FitVerdict::NoClear).window_verdict().starts_with("xx"));
            assert!(seat_name(&"x".repeat(99)).unwrap_err().starts_with("xx"));
            assert!(lost_sub().starts_with("xx"));
            assert!(fit_view(&found(FitVerdict::NoClear)).lines[1].0.starts_with("xx"));
        });
    }
}
