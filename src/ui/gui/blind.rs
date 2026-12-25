//! The blind listening test in the window: pick a setting and two values, press A and B while your music plays, say
//! which you like, and only at the end see which was which. The test itself is `app::blind`, the same one the command
//! line runs: this file is the person at the other end of it (its `Judge`), on buttons instead of a keyboard.
//!
//! It plays nothing and starts nothing, but it switches a setting under the person's music, so it asks first and the
//! setting goes back on every way out: finished, stopped, a failed write, the window closing, a thread that is gone.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{self, RichText};

use super::room::{chosen_setting, default_pair, picks};
use super::store;
use super::theme::{prose, mono, primary, toggle, ACCENT, ACCENT_DEEP, INK_2, PAPER};
use crate::app::blind::{self, Judge, Opts, Outcome};
use crate::app::ports::{Device, Speaker, Store};
use crate::domain::blind::{Answer, Label, DEFAULT_ROUNDS, MAX_ROUNDS, MIN_ROUNDS};
use crate::domain::{Change, Kind, Setting, State, Value};
use crate::i18n::msg;
use crate::R;

/// What the test says to the window.
pub(super) enum Say {
    /// A new round: nothing has been heard in it yet.
    Round { round: usize, rounds: usize },
    /// The setting is on this letter now.
    Heard(Label),
    /// The music stopped: the test waits for the person.
    Silent,
    /// The test is over and waits to hear whether to keep the winner.
    Finish(Box<Outcome>),
    /// A short line about the room (a note from an old run that was dealt with).
    Log(String),
    /// How it ended. The setting is back (or the error says what to do) before this is sent.
    Done(Result<Box<Outcome>, String>),
}

/// What the window says to the test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reply {
    Hear(Label),
    Answer(Answer),
    /// The music plays again.
    Resume,
    Stop,
    /// Keep the winner (true) or put the setting back.
    Keep(bool),
}

/// The person at the other end, on a pair of channels. Every wait looks at `cancel` and at the channel, so a stop, a
/// closing window or a window that is gone ends it, and the use case then puts the setting back.
struct Buttons {
    say: Sender<Say>,
    replies: Receiver<Reply>,
    cancel: Arc<AtomicBool>,
    ctx: Option<egui::Context>,
    /// A and B heard in this round.
    heard: [bool; 2],
}

impl Buttons {
    fn tell(&self, s: Say) {
        let _ = self.say.send(s);
        if let Some(c) = &self.ctx {
            c.request_repaint();
        }
    }

    /// The next thing the person did that `wanted` takes; None when the test is cancelled or the window is gone.
    fn wait_for(&self, wanted: impl Fn(&Reply) -> bool) -> Option<Reply> {
        loop {
            if self.cancel.load(Ordering::SeqCst) {
                return None;
            }
            match self.replies.recv_timeout(Duration::from_millis(100)) {
                Ok(r) if wanted(&r) => return Some(r),
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return None,
            }
        }
    }
}

fn index(l: Label) -> usize {
    match l {
        Label::A => 0,
        Label::B => 1,
    }
}

impl Judge for Buttons {
    fn judge(&mut self, round: usize, rounds: usize, hear: &mut dyn FnMut(Label) -> R<()>) -> R<Option<Answer>> {
        self.heard = [false; 2];
        self.tell(Say::Round { round, rounds });
        loop {
            // an answer before both letters were heard is not taken: the buttons are off then, and this holds if they are not
            let both = self.heard == [true, true];
            match self.wait_for(|r| !matches!(r, Reply::Answer(_)) || both) {
                None | Some(Reply::Stop) => return Ok(None),
                Some(Reply::Hear(l)) => {
                    hear(l)?;
                    self.heard[index(l)] = true;
                    self.tell(Say::Heard(l));
                }
                Some(Reply::Answer(a)) => return Ok(Some(a)),
                Some(_) => {}
            }
        }
    }

    fn start(&mut self, _change: &Change, _was: Value, _room: &str, _rounds: usize) {}

    fn silent(&mut self, _round: usize) -> R<bool> {
        self.tell(Say::Silent);
        Ok(matches!(self.wait_for(|r| matches!(r, Reply::Resume | Reply::Stop)), Some(Reply::Resume)))
    }

    fn finish(&mut self, outcome: &Outcome) -> R<bool> {
        self.tell(Say::Finish(Box::new(outcome.clone())));
        Ok(matches!(self.wait_for(|r| matches!(r, Reply::Keep(_) | Reply::Stop)), Some(Reply::Keep(true))))
    }
}

/// The whole test on this thread: the use case with the buttons as its judge. `ctx` is asked to repaint on every word.
pub(super) fn run_test(sp: &dyn Speaker, store: &dyn Store, o: &Opts, cancel: &Arc<AtomicBool>, say: Sender<Say>, replies: Receiver<Reply>, ctx: Option<egui::Context>) {
    let mut judge = Buttons { say: say.clone(), replies, cancel: cancel.clone(), ctx: ctx.clone(), heard: [false; 2] };
    let log_to = say.clone();
    let result = blind::blind(sp, store, o, cancel, &mut judge, &mut |m| {
        let _ = log_to.send(Say::Log(m.to_string()));
    });
    let _ = say.send(Say::Done(result.map(Box::new).map_err(|e| e.to_string())));
    if let Some(c) = ctx {
        c.request_repaint();
    }
}

/// Where the test is, as the window shows it. Only the words from the test move it.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Stage {
    /// Waiting for the first round, or between two.
    Between,
    Round { round: usize, rounds: usize, now: Option<Label>, heard: [bool; 2] },
    /// The music stopped.
    Silent,
    /// The reveal is up, and the question about keeping the winner.
    Asking(Box<Outcome>),
    /// Stopping, and putting the setting back.
    Ending,
}

impl Stage {
    pub(super) fn after(self, said: &Say) -> Stage {
        match (self, said) {
            (Stage::Ending, _) => Stage::Ending,
            (_, Say::Round { round, rounds }) => Stage::Round { round: *round, rounds: *rounds, now: None, heard: [false; 2] },
            (Stage::Round { round, rounds, mut heard, .. }, Say::Heard(l)) => {
                heard[index(*l)] = true;
                Stage::Round { round, rounds, now: Some(*l), heard }
            }
            (_, Say::Silent) => Stage::Silent,
            (_, Say::Finish(out)) => Stage::Asking(out.clone()),
            (stage, _) => stage,
        }
    }

    /// Which buttons work now.
    pub(super) fn buttons(&self) -> Pressable {
        match self {
            Stage::Round { now, heard, .. } => {
                let both = *heard == [true, true];
                Pressable { listen: true, answer: both && now.is_some(), same: both, resume: false, stop: true, keep: false }
            }
            Stage::Silent => Pressable { resume: true, stop: true, ..Pressable::default() },
            Stage::Asking(_) => Pressable { keep: true, stop: true, ..Pressable::default() },
            Stage::Between => Pressable { stop: true, ..Pressable::default() },
            Stage::Ending => Pressable::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Pressable {
    /// A and B.
    pub listen: bool,
    /// "I like this one": only when both were heard and one is on.
    pub answer: bool,
    /// "no difference": when both were heard.
    pub same: bool,
    pub resume: bool,
    pub stop: bool,
    /// The question about keeping the winner.
    pub keep: bool,
}

/// A test that is going.
struct Going {
    rx: Receiver<Say>,
    tx: Sender<Reply>,
    cancel: Arc<AtomicBool>,
    stage: Stage,
    log: String,
    /// A press of A or B was sent and not answered yet: the setting is being switched.
    switching: bool,
}

/// What a finished test leaves on screen: the reveal, and where the setting ended up.
struct Result_ {
    lines: Vec<String>,
    closing: String,
}

#[derive(Default)]
pub struct Blind {
    /// Only for a picture (SONOSTUNE_LOOK `blind`, `blindround`): the demo has no test, so the page shows one that is set up or going.
    picture: bool,
    pick: Option<Setting>,
    levels: (i64, i64),
    seeded: Option<Setting>,
    rounds: usize,
    confirm: bool,
    chosen: Option<Change>,
    /// "start the test" was pressed: the window stops its own automatic loop, then calls `start`.
    wanted: bool,
    going: Option<Going>,
    /// The last test's reveal, until it is closed or another starts.
    result: Option<Result_>,
    close_after: bool,
}

/// Is the test offered at all? Not in the demo: the test keeps a note of the setting in the settings folder, and the demo must
/// not write into the person's real one (the sub helper is left out of the demo for its microphone).
fn offered(demo: bool) -> bool {
    !demo
}

/// The test ended: the window may close once the setting is back. When it failed the window stays open, so the person reads
/// what to do.
fn closes_after(asked: bool, failed: bool) -> bool {
    asked && !failed
}

/// The thread ended without a word: it crashed. The setting may still be switched.
fn lost() -> String {
    msg!("window-blind-lost")
}

impl Blind {
    pub fn running(&self) -> bool {
        self.going.is_some()
    }

    /// A test that the caller holds both ends of (tests).
    #[cfg(test)]
    pub(super) fn pretend_run(&mut self, rx: Receiver<Say>, tx: Sender<Reply>, cancel: Arc<AtomicBool>) {
        self.going = Some(Going { rx, tx, cancel, stage: Stage::Between, log: String::new(), switching: false });
    }

    /// Stop early; the setting is put back. With `close`, the window closes once that is done.
    pub fn stop(&mut self, close: bool) {
        self.close_after |= close;
        if let Some(g) = &mut self.going {
            g.cancel.store(true, Ordering::SeqCst);
            let _ = g.tx.send(Reply::Stop);
            g.stage = Stage::Ending;
        }
    }

    /// The room is being left: tell a running test to stop and give back a receiver that gets a word when it is over and the
    /// setting is back. Never waits, so the window stays free. None when nothing runs.
    pub fn hand_over(&mut self) -> Option<Receiver<()>> {
        let g = self.going.take()?;
        g.cancel.store(true, Ordering::SeqCst);
        let _ = g.tx.send(Reply::Stop);
        let (tx, done) = channel();
        thread::spawn(move || {
            // the answers channel stays open until the test is over
            let _keep = &g.tx;
            while let Ok(said) = g.rx.recv() {
                if matches!(said, Say::Done(_)) {
                    break;
                }
            }
            let _ = tx.send(());
        });
        Some(done)
    }

    /// Was it told to stop, and has not finished putting the setting back yet?
    pub fn stopping(&self) -> bool {
        self.going.as_ref().is_some_and(|g| g.cancel.load(Ordering::SeqCst))
    }

    /// The last chance to stop (the process is on its way out): cancel, then wait up to `wait` for the test to say the
    /// setting is back, or to end.
    pub fn stop_and_wait(&mut self, wait: Duration) {
        let Some(g) = &self.going else { return };
        g.cancel.store(true, Ordering::SeqCst);
        let _ = g.tx.send(Reply::Stop);
        let end = Instant::now() + wait;
        loop {
            match g.rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
                Ok(Say::Done(_)) | Err(_) => break,
                Ok(_) => {}
            }
        }
    }

    /// True once, after "start the test" was pressed.
    pub fn take_wanted(&mut self) -> bool {
        std::mem::take(&mut self.wanted)
    }

    /// Pick up what the test said; returns a line for the status when it ends.
    pub fn drain(&mut self, ctx: &egui::Context) -> Option<Result<String, String>> {
        let g = self.going.as_mut()?;
        let mut done = None;
        loop {
            match g.rx.try_recv() {
                Ok(Say::Done(r)) => done = Some(r),
                Ok(Say::Log(l)) => g.log = l,
                Ok(said) => {
                    g.switching &= !matches!(said, Say::Heard(_) | Say::Round { .. });
                    g.stage = std::mem::replace(&mut g.stage, Stage::Between).after(&said);
                }
                Err(TryRecvError::Empty) => break,
                // the thread ended without saying how: it crashed. Without this the window could never be closed.
                Err(TryRecvError::Disconnected) => {
                    done.get_or_insert(Err(lost()));
                    break;
                }
            }
        }
        let done = done?;
        self.going = None;
        let close = closes_after(self.close_after, done.is_err());
        self.close_after = false;
        if close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        Some(done.map(|out| {
            let closing = closing(&out);
            self.result = (!out.rounds.is_empty()).then(|| Result_ { lines: blind::reveal(&out), closing: closing.clone() });
            closing
        }))
    }

    /// Start the test. `loop_end`: the window's own automatic loop, already told to stop; the thread waits for it to put the
    /// sound back before the test takes the room's lock (the test takes it itself, so it must not be held here).
    pub fn start(&mut self, ctx: &egui::Context, sp: &Arc<dyn Device>, loop_end: Option<Receiver<()>>) {
        let Some(change) = self.chosen else { return };
        let (say_tx, say_rx) = channel();
        let (reply_tx, reply_rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        // a person leaving the screen on a phone stops it from outside the window (see app::leave); registered before the thread starts
        let running = crate::app::leave::global().register(&cancel);
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
        let o = Opts { change, rounds: self.rounds.clamp(MIN_ROUNDS, MAX_ROUNDS), seed };
        self.going = Some(Going { rx: say_rx, tx: reply_tx, cancel: cancel.clone(), stage: Stage::Between, log: msg!("window-blind-starting"), switching: false });
        self.result = None;
        self.confirm = false;
        let (sp, ctx) = (sp.clone(), ctx.clone());
        thread::spawn(move || {
            crate::app::auto::wait_loop_end(loop_end);
            run_test(&*sp, &*store(), &o, &cancel, say_tx, reply_rx, Some(ctx));
            drop(running);
        });
    }

    /// The computer's page while a test goes: the test itself (its round, its answers and its Stop), with no heading over it.
    pub fn running_ui(&mut self, ui: &mut egui::Ui, sp: &Arc<dyn Device>, st: &State) {
        self.body(ui, sp, st, false);
    }

    /// The phone's page under its heading: what the test is for, then its body, always open. The demo says it has none.
    /// Only for a picture (SONOSTUNE_LOOK with SONOSTUNE_SHOT): `blind` opens the question before a test, `blindround` is a test in its second
    /// round, with made-up data.
    pub fn for_a_picture(&mut self, looks: &[String]) {
        let has = |word: &str| looks.iter().any(|l| l == word);
        let stage = if has("blindask") {
            let change = Change::parse(Setting::Loudness, None).expect("a change for a picture");
            let (on, off) = (Value::On(true), Value::On(false));
            // five rounds that all went to "on", worked out the way a real test does it, so the picture says what the app would say
            let rounds: Vec<crate::domain::blind::Round> = (0..5).map(|i| {
                let (a, b, liked) = if i % 2 == 0 { (on, off, Label::A) } else { (off, on, Label::B) };
                crate::domain::blind::Round { a, b, answer: Answer::Prefer(liked) }
            }).collect();
            let tally = crate::domain::blind::Tally::of(&rounds, change.first);
            let leading = tally.winner().map(|w| if w == crate::domain::blind::Which::First { change.first } else { change.second });
            let could_be_luck = leading.is_some() && tally.could_be_luck();
            let out = Outcome { change, was: off, rounds, tally, leading, could_be_luck, winner: leading.filter(|_| !could_be_luck), stopped: false, kept: false };
            Some(Stage::Asking(Box::new(out)))
        } else if has("blindsilent") {
            Some(Stage::Silent)
        } else if has("blindround") {
            Some(Stage::Round { round: 2, rounds: 5, now: Some(Label::A), heard: [true, true] })
        } else {
            None
        };
        if stage.is_none() && !has("blind") {
            // the look is over (the pictures of the tests go one after the other): the page is its own again
            if std::mem::take(&mut self.picture) {
                self.going = None;
                self.confirm = false;
            }
            return;
        }
        self.picture = true;
        match stage {
            Some(stage) => {
                if self.going.is_none() {
                    // both ends the test would hold stay open, so the window does not take the test for a crashed one
                    let (tx, replies) = channel();
                    let (said, rx) = channel();
                    std::mem::forget((replies, said));
                    self.going = Some(Going { rx, tx, cancel: Arc::new(AtomicBool::new(false)), stage, log: String::new(), switching: false });
                }
            }
            None => self.confirm = true,
        }
    }

    pub fn phone_ui(&mut self, ui: &mut egui::Ui, sp: &Arc<dyn Device>, st: &State, busy: bool) {
        if !offered(crate::adapters::demo::active()) && !self.picture {
            ui.label(prose(msg!("window-phone-demo-no-measuring")));
            return;
        }
        ui.label(super::theme::prose_sized(msg!("window-blind-what"), 12.0).color(super::theme::MUTED));
        ui.add_space(6.0);
        self.body(ui, sp, st, busy);
    }

    fn body(&mut self, ui: &mut egui::Ui, sp: &Arc<dyn Device>, st: &State, busy: bool) {
        if self.going.is_some() {
            self.going_ui(ui, false);
            return;
        }
        if let Some(r) = &self.result {
            for l in &r.lines {
                ui.add(egui::Label::new(prose(l).color(PAPER)).wrap());
            }
            ui.add_space(4.0);
            ui.add(egui::Label::new(RichText::new(&r.closing).color(PAPER)).wrap());
            ui.add_space(4.0);
            if toggle(ui, &msg!("window-blind-close"), false).clicked() {
                self.result = None;
            }
            ui.add_space(4.0);
        }
        if !self.confirm {
            if primary(ui, &msg!("window-blind-open"), false).clicked() {
                self.confirm = true;
                self.result = None;
            }
            return;
        }
        self.choose_ui(ui, sp, st, busy);
    }

    /// The question before anything changes: what is compared, how, and what it will do to the sound.
    fn choose_ui(&mut self, ui: &mut egui::Ui, sp: &Arc<dyn Device>, st: &State, busy: bool) {
        let options = picks(st);
        let setting = chosen_setting(self.pick, &options);
        if self.seeded != Some(setting) {
            self.seeded = Some(setting);
            if let (Kind::Level { min, max }, Some(Value::Level(was))) = (setting.kind(), st.value(setting)) {
                self.levels = default_pair(was, min, max);
            }
        }
        if self.rounds == 0 {
            self.rounds = DEFAULT_ROUNDS;
        }
        let change = match setting.kind() {
            Kind::Level { .. } => Change::levels(setting, self.levels.0, self.levels.1),
            _ if setting == Setting::Trueplay => Ok(Change::trueplay()),
            _ => Change::parse(setting, None),
        };
        self.chosen = change.as_ref().ok().copied();
        // the same checks the command makes before it touches anything: the setting exists, is readable, the room isn't muted, music plays
        let blocked = match &change {
            Ok(c) => blind::preflight(st, &sp.player().room, c).err().map(|e| e.to_string()),
            Err(why) => Some(why.clone()),
        };
        let was = st.value(setting).map(|v| setting.shown(v)).unwrap_or_default();
        egui::Frame::new().fill(INK_2).stroke(egui::Stroke::new(1.0, ACCENT_DEEP)).corner_radius(2).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(prose(msg!("window-blind-title")).color(ACCENT));
            ui.add(egui::Label::new(RichText::new(msg!("window-blind-explain", name = setting.name(), rounds = (self.rounds as i64), was = was.as_str())).color(PAPER)).wrap());
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(mono(msg!("window-blind-pick")));
                for s in &options {
                    if toggle(ui, &s.name(), setting == *s).clicked() {
                        self.pick = Some(*s);
                    }
                }
            });
            if let (Kind::Level { min, max }, false) = (setting.kind(), setting == Setting::Trueplay) {
                ui.horizontal(|ui| {
                    ui.label(mono(msg!("window-measure-pick-first")));
                    ui.add(egui::DragValue::new(&mut self.levels.0).range(min..=max));
                    ui.label(mono(msg!("window-measure-pick-second")));
                    ui.add(egui::DragValue::new(&mut self.levels.1).range(min..=max));
                });
            }
            ui.horizontal(|ui| {
                ui.label(mono(msg!("window-blind-rounds")));
                ui.add(egui::DragValue::new(&mut self.rounds).range(MIN_ROUNDS..=MAX_ROUNDS));
            });
            if let Some(why) = &blocked {
                ui.add_space(4.0);
                ui.add(egui::Label::new(RichText::new(why).color(PAPER)).wrap());
            }
            if busy {
                ui.add_space(4.0);
                ui.add(egui::Label::new(RichText::new(msg!("window-blind-busy")).color(PAPER)).wrap());
            }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let go = blocked.is_none() && !busy;
                if ui.add_enabled_ui(go, |ui| primary(ui, &msg!("window-blind-start"), true)).inner.clicked() {
                    self.wanted = true;
                }
                if toggle(ui, &msg!("window-cancel"), false).clicked() {
                    self.confirm = false;
                }
            });
        });
    }

    /// While the test goes: the letters, the answer, and what to do when the music stops or the reveal is up.
    /// A test that runs, on the phone: the page is only the test. Its heading, then the round and the buttons, each as wide as it can be.
    pub fn phone_running_ui(&mut self, ui: &mut egui::Ui) {
        // no way back while it runs: Back is the phone's own and leaving stops the test (see app::leave), so no arrow is drawn
        super::phone_chrome::set_back(ui.ctx(), None);
        super::phone_chrome::screen_title(ui, &msg!("window-section-blind"));
        ui.add_space(8.0);
        self.going_ui(ui, true);
    }

    fn going_ui(&mut self, ui: &mut egui::Ui, phone: bool) {
        let Some(g) = &mut self.going else { return };
        let can = g.stage.buttons();
        let mut send = None;
        match &g.stage {
            Stage::Between => {
                ui.add(egui::Label::new(mono(&g.log).color(ACCENT)).wrap());
            }
            Stage::Round { round, rounds, now, .. } if phone => {
                use super::phone_widgets as w;
                let said = msg!("window-phone-blind-round", round = (*round as i64), rounds = (*rounds as i64));
                ui.add(egui::Label::new(prose(said).color(PAPER)).wrap());
                ui.add_space(8.0);
                // A and B side by side, each half the width: a letter never breaks
                ui.columns(2, |cols| {
                    for (col, label) in cols.iter_mut().zip([Label::A, Label::B]) {
                        let name = if label == Label::A { msg!("window-blind-a") } else { msg!("window-blind-b") };
                        let playing = *now == Some(label);
                        let pressed = col.add_enabled_ui(can.listen && !g.switching, |ui| if playing { w::button_filled(ui, &name) } else { w::button(ui, &name) }).inner.clicked();
                        if pressed && !playing {
                            send = Some(Reply::Hear(label));
                        }
                    }
                });
                ui.add_space(8.0);
                if ui.add_enabled_ui(can.answer && !g.switching, |ui| w::button(ui, &msg!("window-blind-like"))).inner.clicked() {
                    send = now.map(|l| Reply::Answer(Answer::Prefer(l)));
                }
                ui.add_space(4.0);
                if ui.add_enabled_ui(can.same && !g.switching, |ui| w::button(ui, &msg!("window-blind-same"))).inner.clicked() {
                    send = Some(Reply::Answer(Answer::Same));
                }
            }
            Stage::Round { round, rounds, now, heard } => {
                let said = if *heard == [true, true] { msg!("window-blind-round-pick", round = (*round as i64), rounds = (*rounds as i64)) } else { msg!("window-blind-round-listen", round = (*round as i64), rounds = (*rounds as i64)) };
                ui.add(egui::Label::new(RichText::new(said).color(PAPER)).wrap());
                ui.add_space(4.0);
                // on a narrow screen each button has its own line: a button that wraps in the room left on a line cuts its word in two
                let narrow = ui.available_width() < 420.0;
                // (a wrapped line, not a layout that takes the rest of the page's height and centres the buttons in it: the Stop follows right under)
                let layout = if narrow { egui::Layout::top_down(egui::Align::Min) } else { egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true) };
                let body = |ui: &mut egui::Ui| {
                    for label in [Label::A, Label::B] {
                        let name = if label == Label::A { msg!("window-blind-a") } else { msg!("window-blind-b") };
                        if ui.add_enabled_ui(can.listen && !g.switching, |ui| toggle(ui, &name, *now == Some(label))).inner.clicked() && *now != Some(label) {
                            send = Some(Reply::Hear(label));
                        }
                    }
                    if ui.add_enabled_ui(can.answer && !g.switching, |ui| primary(ui, &msg!("window-blind-like"), true)).inner.clicked() {
                        send = now.map(|l| Reply::Answer(Answer::Prefer(l)));
                    }
                    if ui.add_enabled_ui(can.same && !g.switching, |ui| toggle(ui, &msg!("window-blind-same"), false)).inner.clicked() {
                        send = Some(Reply::Answer(Answer::Same));
                    }
                };
                if narrow {
                    ui.with_layout(layout, body);
                } else {
                    ui.horizontal_wrapped(body);
                }
            }
            Stage::Silent => {
                ui.add(egui::Label::new(RichText::new(msg!("window-blind-silent")).color(PAPER)).wrap());
                if phone {
                    ui.add_space(8.0);
                }
                let resume = ui.add_enabled_ui(can.resume, |ui| if phone { super::phone_widgets::button_filled(ui, &msg!("window-blind-resume")) } else { primary(ui, &msg!("window-blind-resume"), true) }).inner;
                if resume.clicked() {
                    send = Some(Reply::Resume);
                }
            }
            Stage::Asking(out) if phone => {
                use super::phone_widgets as w;
                // with large text the results can fill the screen and push the answers out of sight: say where they are
                if super::phone::text_zoom_now() >= super::phone::LARGE_TEXT {
                    ui.add(egui::Label::new(prose(msg!("window-blind-answers-below")).color(ACCENT)).wrap());
                    ui.add_space(4.0);
                }
                for l in blind::reveal(out) {
                    ui.add(egui::Label::new(prose(l).color(PAPER)).wrap());
                }
                ui.add_space(8.0);
                let s = out.change.setting;
                match out.winner {
                    // the safe answer, putting it back, is the filled one and comes first
                    Some(win) => {
                        if ui.add_enabled_ui(can.keep, |ui| w::button_filled(ui, &msg!("window-blind-putback", was = s.shown(out.was)))).inner.clicked() {
                            send = Some(Reply::Keep(false));
                        }
                        ui.add_space(4.0);
                        if ui.add_enabled_ui(can.keep, |ui| w::button(ui, &msg!("window-blind-keep", value = s.shown(win)))).inner.clicked() {
                            send = Some(Reply::Keep(true));
                        }
                    }
                    None => {
                        if ui.add_enabled_ui(can.keep, |ui| w::button_filled(ui, &msg!("window-blind-ok"))).inner.clicked() {
                            send = Some(Reply::Keep(false));
                        }
                    }
                }
            }
            Stage::Asking(out) => {
                for l in blind::reveal(out) {
                    ui.add(egui::Label::new(prose(l).color(PAPER)).wrap());
                }
                ui.add_space(4.0);
                let s = out.change.setting;
                ui.horizontal_wrapped(|ui| match out.winner {
                    Some(w) => {
                        if ui.add_enabled_ui(can.keep, |ui| primary(ui, &msg!("window-blind-keep", value = s.shown(w)), true)).inner.clicked() {
                            send = Some(Reply::Keep(true));
                        }
                        if ui.add_enabled_ui(can.keep, |ui| toggle(ui, &msg!("window-blind-putback", was = s.shown(out.was)), false)).inner.clicked() {
                            send = Some(Reply::Keep(false));
                        }
                    }
                    None => {
                        if ui.add_enabled_ui(can.keep, |ui| primary(ui, &msg!("window-blind-ok"), true)).inner.clicked() {
                            send = Some(Reply::Keep(false));
                        }
                    }
                });
            }
            Stage::Ending => {
                ui.add(egui::Label::new(prose(msg!("window-blind-ending")).color(ACCENT)).wrap());
            }
        }
        if let Some(r) = send {
            g.switching = matches!(r, Reply::Hear(_));
            if matches!(r, Reply::Answer(_) | Reply::Keep(_) | Reply::Resume) {
                g.stage = Stage::Between;
            }
            let _ = g.tx.send(r);
        }
        let mut stop = false;
        if can.stop && !matches!(g.stage, Stage::Asking(_)) {
            ui.add_space(4.0);
            stop = if phone { super::phone_widgets::button(ui, &msg!("window-blind-stop")).clicked() } else { toggle(ui, &msg!("window-blind-stop"), false).clicked() };
        }
        if stop {
            self.stop(false);
        }
        ui.ctx().request_repaint_after(Duration::from_millis(250));
    }
}

/// Where the setting ended up: kept, with how to go back in the window's words, or back where it was.
fn closing(out: &Outcome) -> String {
    let s = out.change.setting;
    if out.kept {
        msg!("window-blind-kept", name = s.name(), value = out.winner.map(|w| s.shown(w)).unwrap_or_default(), was = s.shown(out.was))
    } else {
        msg!("blind-is-back", name = s.name(), was = s.shown(out.was))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeSpeaker, MemStore};
    use crate::domain::blind::DEFAULT_ROUNDS as FIVE;

    fn playing() -> FakeSpeaker {
        let sp = FakeSpeaker::new();
        sp.edit(|s| {
            s.now = "Some Song".into();
            s.now_is_tv = false;
        });
        sp
    }

    fn loudness() -> Change {
        Change::parse(Setting::Loudness, None).unwrap()
    }

    /// The test on a thread of its own, and a person on this one: `reply` is what they press on each word from the test (the
    /// first word, then the next, until it ends). Returns how it ended. The reply channel is dropped when `reply` says so.
    fn drive(sp: &FakeSpeaker, store: &MemStore, rounds: usize, cancel: &Arc<AtomicBool>, mut reply: impl FnMut(&Say) -> Option<Vec<Reply>>) -> (Result<Box<Outcome>, String>, Vec<String>) {
        let (say_tx, say_rx) = channel();
        let (reply_tx, reply_rx) = channel();
        let o = Opts { change: loudness(), rounds, seed: 7 };
        let mut tx = Some(reply_tx);
        let mut seen = Vec::new();
        thread::scope(|s| {
            s.spawn(|| run_test(sp, store, &o, cancel, say_tx, reply_rx, None));
            loop {
                match say_rx.recv_timeout(Duration::from_secs(20)).expect("the test says something or ends") {
                    Say::Done(r) => return (r, seen),
                    word => {
                        seen.push(match &word {
                            Say::Round { round, .. } => format!("round {round}"),
                            Say::Heard(l) => format!("heard {l:?}"),
                            Say::Silent => "silent".into(),
                            Say::Finish(_) => "finish".into(),
                            Say::Log(l) => format!("log {l}"),
                            Say::Done(_) => unreachable!(),
                        });
                        match reply(&word) {
                            Some(list) => list.into_iter().for_each(|r| {
                                if let Some(t) = &tx {
                                    let _ = t.send(r);
                                }
                            }),
                            // the window is gone
                            None => tx = None,
                        }
                    }
                }
            }
        })
    }

    /// Hear A, hear B, like what plays (A), in every round.
    fn like_a(word: &Say) -> Option<Vec<Reply>> {
        Some(match word {
            Say::Round { .. } => vec![Reply::Hear(Label::A), Reply::Hear(Label::B), Reply::Hear(Label::A), Reply::Answer(Answer::Prefer(Label::A))],
            _ => vec![],
        })
    }

    /// Always prefers the first value, whichever letter it is behind in that round: five of five is more than luck.
    fn like_the_first(word: &Say) -> Option<Vec<Reply>> {
        let plan = crate::domain::blind::plan(5, 7);
        Some(match word {
            Say::Round { round, .. } => {
                let label = if plan[round - 1] { Label::B } else { Label::A };
                vec![Reply::Hear(Label::A), Reply::Hear(Label::B), Reply::Hear(label), Reply::Answer(Answer::Prefer(label))]
            }
            _ => vec![],
        })
    }

    fn assert_back(sp: &FakeSpeaker, store: &MemStore, was: bool) {
        assert_eq!(sp.state().loudness, was, "the setting is back");
        assert_eq!(store.note_count(), 0, "no note is left behind");
        assert!(sp.actions().is_empty(), "nothing was played, stopped or switched: {:?}", sp.actions());
    }

    #[test]
    fn a_finished_test_asks_and_keeping_the_winner_leaves_it_on_the_speaker() {
        let (sp, store) = (playing(), MemStore::default());
        let was = sp.state().loudness;
        let (done, seen) = drive(&sp, &store, 5, &Arc::default(), |w| match w {
            Say::Finish(out) => {
                assert!(out.winner.is_some() && !out.could_be_luck, "five of five for one value is more than luck");
                Some(vec![Reply::Keep(true)])
            }
            w => like_the_first(w),
        });
        let out = done.unwrap();
        assert!(out.kept && !out.stopped && out.rounds.len() == 5, "{out:?}");
        assert_eq!(Some(Value::On(sp.state().loudness)), out.winner, "the winner stays");
        assert_eq!(store.note_count(), 0);
        assert_eq!(seen.iter().filter(|s| s.starts_with("round")).count(), 5);
        assert_eq!(seen.last().map(String::as_str), Some("finish"));
        // the words the person gets say where it is, in the window's words: no command named
        let words = closing(&out);
        assert!(words.contains("undo") && !words.contains("sonostune"), "{words}");
        let _ = was;
    }

    #[test]
    fn a_finished_test_that_is_not_kept_puts_the_setting_back() {
        let (sp, store) = (playing(), MemStore::default());
        let was = sp.state().loudness;
        let (done, _) = drive(&sp, &store, 5, &Arc::default(), |w| match w {
            Say::Finish(_) => Some(vec![Reply::Keep(false)]),
            w => like_the_first(w),
        });
        let out = done.unwrap();
        assert!(!out.kept && !out.stopped && out.winner.is_some());
        assert_back(&sp, &store, was);
        assert!(closing(&out).contains("back to"), "{}", closing(&out));
    }

    #[test]
    fn stop_in_the_middle_of_a_round_puts_it_back_and_reveals_no_winner() {
        let (sp, store) = (playing(), MemStore::default());
        let was = sp.state().loudness;
        let (done, seen) = drive(&sp, &store, 5, &Arc::default(), |w| match w {
            Say::Round { .. } => Some(vec![Reply::Hear(Label::A), Reply::Stop]),
            _ => Some(vec![]),
        });
        let out = done.unwrap();
        assert!(out.stopped && out.winner.is_none() && !out.kept && out.rounds.is_empty());
        assert!(!seen.contains(&"finish".to_string()), "a stopped test asks nothing");
        assert_back(&sp, &store, was);
    }

    #[test]
    fn the_window_closing_cancels_and_the_setting_goes_back() {
        let (sp, store) = (playing(), MemStore::default());
        let was = sp.state().loudness;
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        // the person presses nothing more: the window asks the test to stop, from outside
        let (done, _) = drive(&sp, &store, 5, &cancel, |w| match w {
            Say::Round { .. } => {
                flag.store(true, Ordering::SeqCst);
                Some(vec![Reply::Hear(Label::B)])
            }
            _ => Some(vec![]),
        });
        assert!(done.unwrap().stopped);
        assert_back(&sp, &store, was);
    }

    #[test]
    fn a_window_that_is_gone_ends_the_test_and_the_setting_goes_back() {
        let (sp, store) = (playing(), MemStore::default());
        let was = sp.state().loudness;
        let (done, _) = drive(&sp, &store, 5, &Arc::default(), |w| match w {
            Say::Round { .. } => None,
            _ => Some(vec![]),
        });
        // the first letter may or may not have been heard before the channel closed: either way it is back
        assert!(done.unwrap().stopped);
        assert_back(&sp, &store, was);
    }

    #[test]
    fn a_write_that_fails_ends_the_test_with_the_reason_and_the_setting_goes_back() {
        let (sp, store) = (playing(), MemStore::default());
        let was = sp.state().loudness;
        sp.fail_after_writing(Setting::Loudness);
        let (done, _) = drive(&sp, &store, 3, &Arc::default(), |w| match w {
            Say::Round { .. } => Some(vec![Reply::Hear(Label::A), Reply::Hear(Label::B)]),
            _ => Some(vec![]),
        });
        let said = done.unwrap_err();
        assert!(!said.is_empty());
        assert_back(&sp, &store, was);
    }

    #[test]
    fn music_that_stops_pauses_the_test_and_a_stop_there_puts_it_back() {
        let (sp, store) = (playing(), MemStore::default());
        let was = sp.state().loudness;
        let (done, seen) = drive(&sp, &store, 5, &Arc::default(), |w| match w {
            Say::Round { round: 1, .. } => {
                sp.edit(|s| s.transport = "STOPPED".into());
                Some(vec![Reply::Hear(Label::A), Reply::Hear(Label::B), Reply::Answer(Answer::Same)])
            }
            Say::Silent => Some(vec![Reply::Stop]),
            // stopped at the pause: the reveal of the one round is still shown, and there is no winner to keep
            Say::Finish(out) => {
                assert!(out.stopped && out.winner.is_none());
                Some(vec![Reply::Keep(false)])
            }
            _ => Some(vec![]),
        });
        let out = done.unwrap();
        assert!(seen.contains(&"silent".to_string()));
        assert!(out.stopped && out.rounds.len() == 1, "no round ran in silence: {out:?}");
        assert_back(&sp, &store, was);
    }

    #[test]
    fn music_that_comes_back_lets_the_test_carry_on() {
        let (sp, store) = (playing(), MemStore::default());
        let (done, seen) = drive(&sp, &store, 5, &Arc::default(), |w| match w {
            Say::Round { round: 1, .. } => {
                sp.edit(|s| s.transport = "STOPPED".into());
                Some(vec![Reply::Hear(Label::A), Reply::Hear(Label::B), Reply::Answer(Answer::Same)])
            }
            Say::Silent => {
                sp.edit(|s| s.transport = "PLAYING".into());
                Some(vec![Reply::Resume])
            }
            Say::Finish(_) => Some(vec![Reply::Keep(false)]),
            w => like_a(w),
        });
        assert_eq!(done.unwrap().rounds.len(), 5);
        assert_eq!(seen.iter().filter(|s| *s == "silent").count(), 1);
    }

    #[test]
    fn an_answer_before_both_letters_were_heard_is_not_taken() {
        let (sp, store) = (playing(), MemStore::default());
        let was = sp.state().loudness;
        let (done, _) = drive(&sp, &store, 5, &Arc::default(), |w| match w {
            // an answer first, then A only, then an answer: neither counts; then stop
            Say::Round { .. } => Some(vec![Reply::Answer(Answer::Same), Reply::Hear(Label::A), Reply::Answer(Answer::Prefer(Label::A)), Reply::Stop]),
            _ => Some(vec![]),
        });
        let out = done.unwrap();
        assert!(out.rounds.is_empty() && out.stopped, "{out:?}");
        assert_back(&sp, &store, was);
    }

    #[test]
    fn nothing_playing_is_refused_before_the_setting_is_touched() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let was = sp.state().loudness;
        sp.edit(|s| s.transport = "STOPPED".into());
        let (done, seen) = drive(&sp, &store, 3, &Arc::default(), |_| Some(vec![]));
        assert!(done.is_err());
        assert!(!seen.iter().any(|s| s.starts_with("round")));
        assert_eq!(sp.state().loudness, was);
        assert!(sp.writes().is_empty());
    }

    #[test]
    fn the_stage_follows_the_words_and_the_buttons_follow_the_stage() {
        let none = Stage::Between;
        assert_eq!(none.buttons(), Pressable { stop: true, ..Pressable::default() });
        let round = none.after(&Say::Round { round: 1, rounds: 5 });
        // nothing heard: only the letters
        assert_eq!(round.buttons(), Pressable { listen: true, stop: true, ..Pressable::default() });
        // A heard: still can't answer
        let a = round.after(&Say::Heard(Label::A));
        assert!(!a.buttons().answer && !a.buttons().same && a.buttons().listen);
        // both heard and B plays now: the answer and "no difference" work
        let b = a.after(&Say::Heard(Label::B));
        assert_eq!(b, Stage::Round { round: 1, rounds: 5, now: Some(Label::B), heard: [true, true] });
        assert!(b.buttons().answer && b.buttons().same);
        // back to A: both are still heard
        assert!(b.clone().after(&Say::Heard(Label::A)).buttons().answer);
        // the next round starts fresh
        assert_eq!(b.clone().after(&Say::Round { round: 2, rounds: 5 }), Stage::Round { round: 2, rounds: 5, now: None, heard: [false; 2] });
        // the music stopped: only "carry on" and stop
        let quiet = b.clone().after(&Say::Silent);
        assert_eq!(quiet.buttons(), Pressable { resume: true, stop: true, ..Pressable::default() });
        // the reveal: the question about keeping
        let out = Outcome { change: loudness(), was: Value::On(true), rounds: vec![], tally: Default::default(), leading: None, could_be_luck: false, winner: None, stopped: false, kept: false };
        let asking = b.after(&Say::Finish(Box::new(out)));
        assert!(asking.buttons().keep && !asking.buttons().listen);
        // once it is ending, nothing moves it and nothing can be pressed
        assert_eq!(Stage::Ending.after(&Say::Round { round: 1, rounds: 5 }), Stage::Ending);
        assert_eq!(Stage::Ending.buttons(), Pressable::default());
    }

    fn going(rx: Receiver<Say>, cancel: Arc<AtomicBool>) -> (Blind, Receiver<Reply>) {
        let (tx, replies) = channel();
        (Blind { going: Some(Going { rx, tx, cancel, stage: Stage::Between, log: String::new(), switching: false }), ..Default::default() }, replies)
    }

    fn outcome(kept: bool) -> Outcome {
        Outcome { change: loudness(), was: Value::On(true), rounds: vec![], tally: Default::default(), leading: Some(Value::On(false)), could_be_luck: false, winner: Some(Value::On(false)), stopped: false, kept }
    }

    #[test]
    fn a_test_that_ends_shows_its_result_and_may_close_the_window() {
        let (say, rx) = channel();
        let (mut b, _replies) = going(rx, Arc::default());
        b.close_after = true;
        let mut out = outcome(false);
        out.rounds = vec![crate::domain::blind::Round { a: Value::On(true), b: Value::On(false), answer: Answer::Prefer(Label::B) }];
        say.send(Say::Round { round: 1, rounds: 3 }).unwrap();
        say.send(Say::Done(Ok(Box::new(out)))).unwrap();
        let said = b.drain(&egui::Context::default()).expect("it ended");
        assert!(said.unwrap().contains("back to"));
        assert!(!b.running() && !b.close_after);
        assert_eq!(b.result.as_ref().map(|r| r.lines.len() > 1), Some(true), "the reveal stays on screen");
        assert!(closes_after(true, false) && !closes_after(true, true) && !closes_after(false, false));
    }

    #[test]
    fn a_failed_test_stays_open_with_what_to_do() {
        let (say, rx) = channel();
        let (mut b, _replies) = going(rx, Arc::default());
        b.close_after = true;
        say.send(Say::Done(Err("Loudness is on and should be off. Set it back in the Sonos app.".into()))).unwrap();
        let said = b.drain(&egui::Context::default());
        assert_eq!(said, Some(Err("Loudness is on and should be off. Set it back in the Sonos app.".into())));
        assert!(!b.running() && b.result.is_none());
    }

    #[test]
    fn a_test_thread_that_crashed_does_not_leave_the_window_stuck() {
        let (say, rx) = channel();
        let (mut b, _replies) = going(rx, Arc::default());
        say.send(Say::Round { round: 1, rounds: 3 }).unwrap();
        drop(say);
        assert_eq!(b.drain(&egui::Context::default()), Some(Err(lost())));
        assert!(!b.running());
        assert!(lost().contains("by hand"));
    }

    #[test]
    fn a_test_that_is_still_going_is_left_alone() {
        let (say, rx) = channel();
        let (mut b, _replies) = going(rx, Arc::default());
        say.send(Say::Log("a line".into())).unwrap();
        say.send(Say::Round { round: 2, rounds: 3 }).unwrap();
        assert!(b.drain(&egui::Context::default()).is_none());
        assert!(b.running() && !b.stopping());
        assert_eq!(b.going.as_ref().unwrap().stage, Stage::Round { round: 2, rounds: 3, now: None, heard: [false; 2] });
        drop(say);
    }

    #[test]
    fn stop_cancels_tells_the_test_and_waits_for_the_setting_to_be_back() {
        let (say, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let (mut b, replies) = going(rx, cancel.clone());
        b.stop(true);
        assert!(cancel.load(Ordering::SeqCst) && b.stopping() && b.close_after);
        assert_eq!(replies.try_recv(), Ok(Reply::Stop));
        assert_eq!(b.going.as_ref().unwrap().stage, Stage::Ending);
        // the last chance (the process is on its way out) waits for the end of the test, not for the limit
        let t = thread::spawn(move || {
            thread::sleep(Duration::from_millis(100));
            let _ = say.send(Say::Done(Ok(Box::new(outcome(false)))));
        });
        let t0 = Instant::now();
        b.stop_and_wait(Duration::from_secs(10));
        assert!(t0.elapsed() >= Duration::from_millis(100) && t0.elapsed() < Duration::from_secs(5));
        t.join().unwrap();
        // and it gives up at the limit when nothing comes, and does nothing when no test runs
        let (_say, rx) = channel::<Say>();
        let (mut b, _r) = going(rx, Arc::default());
        let t0 = Instant::now();
        b.stop_and_wait(Duration::from_millis(150));
        assert!(t0.elapsed() >= Duration::from_millis(150) && t0.elapsed() < Duration::from_secs(5));
        let t0 = Instant::now();
        Blind::default().stop_and_wait(Duration::from_secs(30));
        assert!(t0.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn the_demo_has_no_blind_test_so_nothing_reaches_the_real_notes() {
        // the demo is a process-wide switch, so the choice is tested on its own; the blind page says so at once when it is not offered
        assert!(!offered(true) && offered(false));
    }

    #[test]
    fn the_box_draws_in_every_state_without_starting_anything() {
        use crate::app::ports::Device;
        let sp: Arc<dyn Device> = Arc::new(playing());
        let st = playing().state();
        let ctx = egui::Context::default();
        let draw = |b: &mut Blind, busy: bool| {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| b.phone_ui(ui, &sp, &st, busy));
            out.textures_delta.clear();
        };
        let mut b = Blind::default();
        draw(&mut b, false);
        assert!(!b.confirm && !b.take_wanted(), "closed: nothing is asked and nothing starts");
        b.confirm = true;
        draw(&mut b, false);
        assert_eq!(b.rounds, FIVE, "the usual number of rounds is offered");
        assert!(b.chosen.is_some(), "a test that makes sense is ready, but not started");
        assert!(!b.take_wanted(), "drawing never starts it");
        draw(&mut b, true);
        let (say, rx) = channel();
        let (mut going_box, _r) = going(rx, Arc::default());
        for said in [Say::Round { round: 1, rounds: 5 }, Say::Heard(Label::A), Say::Heard(Label::B), Say::Silent, Say::Finish(Box::new(outcome(false)))] {
            going_box.going.as_mut().unwrap().stage = std::mem::replace(&mut going_box.going.as_mut().unwrap().stage, Stage::Between).after(&said);
            draw(&mut going_box, false);
        }
        going_box.stop(false);
        draw(&mut going_box, false);
        drop(say);
    }

    #[test]
    fn the_blind_words_come_out_in_the_chosen_language_and_never_name_a_command() {
        crate::i18n::tests::in_language("xx", || {
            assert!(msg!("window-blind-like").starts_with("xx"));
            assert!(msg!("window-blind-silent").starts_with("xx"));
            assert!(lost().starts_with("xx"));
        });
        for said in [msg!("window-blind-explain", name = "loudness", rounds = 5_i64, was = "on"), msg!("window-blind-silent"), msg!("window-blind-lost"), msg!("window-blind-kept", name = "loudness", value = "off", was = "on")] {
            // the product's name is fine; a command to type is not
            assert!(!said.contains("--") && !["sonostune undo", "sonostune blind", "sonostune sub", "sonostune recover"].iter().any(|c| said.contains(c)), "{said}");
        }
    }
}
