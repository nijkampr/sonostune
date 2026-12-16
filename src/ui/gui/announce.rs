//! Say something or play a sound in the rooms: a text box with "say it", a button for a sound file, this room or
//! every room, and the announcement's own volume. It runs on its own worker thread and shows a stop button while it
//! plays. What happens to the speaker is all in `app::announce` (the same put-back as `sonostune say`); this file
//! only asks, shows what it runs and presses stop. Closing the window presses stop too and waits for the put-back.

// the phone can't speak a message yet: the section is not shown there
#![cfg_attr(target_os = "android", allow(dead_code))]

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui;

use super::panel::direct;
use super::theme::{prose, prose_sized, mono_sized, section, toggle, MUTED, PAPER};
use crate::adapters::fileserver::LocalServer;
use crate::adapters::upnp::discovery::rooms as rooms_on_network;
use crate::adapters::upnp::UpnpSpeaker;
use crate::adapters::voice::{PhoneSpeech, SystemVoice};
use crate::app::announce::{self, Report, LONGEST_MESSAGE};
use crate::app::phone_voice::PhoneVoice;
use crate::app::ports::{Device, MediaHost, QueueSpeaker, Store, Voice};
use crate::i18n::msg;

/// Can this device turn a message into a sound? A phone asks its text to speech engine; a computer looks for a voice program. With
/// none, the page says so and nothing is played or changed.
fn can_speak() -> bool {
    can_speak_with(crate::app::phone_voice::phone().map(|p| &**p))
}

/// `phone` is the phone's voice when this runs on a phone.
fn can_speak_with(phone: Option<&dyn PhoneVoice>) -> bool {
    use crate::adapters::voice::{ways, Os};
    match phone {
        Some(phone) => phone.engine(),
        None => !ways(Os::here(), std::path::Path::new("message.txt"), std::path::Path::new(".")).is_empty(),
    }
}

/// The lowest volume the slider starts at, so an announcement can't be silent by accident.
const MIN_OWN_VOLUME: i64 = 5;

/// What is played.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum What {
    Words(String),
    File(PathBuf),
}

/// One announcement, as the person asked for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Request {
    pub what: What,
    pub everywhere: bool,
    /// The announcement's own volume. None: each room's own volume. A room's ceiling caps it either way.
    pub volume: Option<i64>,
    /// The person agreed to interrupt a session from another app, which can't be put back.
    pub anyway: bool,
}

/// How a run ended.
pub(super) enum Outcome {
    /// A room plays a session from another app: this is the question, and nothing has changed.
    Asked(String),
    Done(Report),
    Failed(String),
}

/// Does the work for a request. Stopped from outside through the flag. The real one talks to the speakers; a test's doesn't.
type Job = Arc<dyn Fn(&Request, &AtomicBool) -> Outcome + Send + Sync>;

/// Why the buttons are grey: something else holds the speaker's volume or the window is busy with it.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(super) enum Wait {
    /// A restore is open or running.
    Restoring,
    /// A profile is held for a while and puts the sound back when it ends.
    Held,
    /// A fade is changing the volume.
    Fading,
    /// The window is closing: nothing new starts, and no hint is needed.
    Closing,
}

impl Wait {
    /// The cause that is told, when several hold: the window closing first, then a restore, a held profile, a fade.
    pub(super) fn of(closing: bool, restoring: bool, held: bool, fading: bool) -> Option<Wait> {
        if closing {
            Some(Wait::Closing)
        } else if restoring {
            Some(Wait::Restoring)
        } else if held {
            Some(Wait::Held)
        } else if fading {
            Some(Wait::Fading)
        } else {
            None
        }
    }

    fn hint(self) -> Option<String> {
        match self {
            Wait::Restoring => Some(msg!("window-announce-wait-restore")),
            Wait::Held => Some(msg!("window-announce-wait-held")),
            Wait::Fading => Some(msg!("window-announce-wait-fade")),
            Wait::Closing => None,
        }
    }
}

/// Where the own-volume slider starts: the room's volume now, or its ceiling when that is lower, and never silent.
pub(super) fn own_volume_start(room: i64, ceiling: Option<i64>) -> i64 {
    room.min(ceiling.unwrap_or(100)).max(MIN_OWN_VOLUME)
}

/// What the section is doing, for the buttons.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(super) enum State {
    Idle,
    Running,
    /// Stop was pressed and the speaker is being put back.
    Stopping,
}

struct Run {
    stop: Arc<AtomicBool>,
    /// Set when the worker has ended, also when it crashed: only then is everything back.
    over: Arc<AtomicBool>,
    rx: Receiver<Outcome>,
}

/// Sets the flag when dropped, so a worker that panics still counts as ended.
struct Over(Arc<AtomicBool>);

impl Drop for Over {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

pub(super) struct Announcer {
    ctx: egui::Context,
    job: Job,
    text: String,
    /// Only for a picture (SONOSTUNE_LOOK `saying`): the running announcement is made up.
    picture_run: bool,
    /// Can this device turn a message into a sound? A test puts its own answer here.
    voice: fn() -> bool,
    everywhere: bool,
    volume: Option<i64>,
    run: Option<Run>,
    /// The last request, to run again once the person has agreed to interrupt another app's session.
    last: Option<Request>,
    /// The question about a session from another app, until the window has taken it.
    ask: Option<String>,
    said: Vec<Result<String, String>>,
}

impl Announcer {
    /// Announce in the real rooms, starting from the room `sp` shows.
    pub(super) fn start(ctx: &egui::Context, sp: Arc<dyn Device>) -> Announcer {
        Announcer::with_job(ctx, Arc::new(move |req, stop| real(&sp, req, stop)))
    }

    pub(super) fn with_job(ctx: &egui::Context, job: Job) -> Announcer {
        Announcer { ctx: ctx.clone(), job, text: String::new(), picture_run: false, voice: can_speak, everywhere: false, volume: None, run: None, last: None, ask: None, said: Vec::new() }
    }

    pub(super) fn state(&self) -> State {
        match &self.run {
            Some(r) if r.stop.load(Ordering::SeqCst) => State::Stopping,
            Some(_) => State::Running,
            None => State::Idle,
        }
    }

    /// Is the speaker still changed by us (or being put back)? True until the worker has ended. The window waits for
    /// this before it closes.
    pub(super) fn running(&self) -> bool {
        self.run.as_ref().is_some_and(|r| !r.over.load(Ordering::SeqCst))
    }

    /// Does an announcement hold the room's volume? True from the start until everything is put back, so the volume
    /// slider, the fades and the profiles stay grey for that time (#223). The same moment the window waits for on close.
    pub(super) fn holds_room(&self) -> bool {
        self.running()
    }

    /// Only for a picture (SONOSTUNE_LOOK with SONOSTUNE_SHOT): `saying` shows the page while an announcement runs.
    pub(super) fn for_a_picture(&mut self, looks: &[String]) {
        let saying = looks.iter().any(|l| l == "saying");
        if saying && self.run.is_none() {
            self.pretend_running(true);
            self.picture_run = true;
        } else if !saying && std::mem::take(&mut self.picture_run) {
            self.pretend_running(false);
        }
    }

    /// The words typed in the box (tests).
    #[cfg(test)]
    pub(super) fn pretend_text(&mut self, text: &str) {
        self.text = text.to_string();
    }

    /// Make the announcement hold the room, as one that is running does, without starting one (tests of the window around it). The channel
    /// is left open on purpose: a worker that has ended would end the hold at the next draw.
    pub(super) fn pretend_running(&mut self, on: bool) {
        self.run = on.then(|| {
            let (tx, rx) = channel();
            std::mem::forget(tx);
            Run { stop: Arc::new(AtomicBool::new(false)), over: Arc::new(AtomicBool::new(false)), rx }
        });
    }

    /// Start a request. Nothing starts while another announcement runs.
    pub(super) fn begin(&mut self, req: Request) {
        if self.run.is_some() {
            return;
        }
        let (stop, over, (tx, rx)) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)), channel());
        self.run = Some(Run { stop: stop.clone(), over: over.clone(), rx });
        self.last = Some(req.clone());
        let (job, ctx) = (self.job.clone(), self.ctx.clone());
        thread::spawn(move || {
            let _over = Over(over);
            let outcome = job(&req, &stop);
            let _ = tx.send(outcome);
            ctx.request_repaint();
        });
    }

    /// The stop button, and closing the window: the announcement ends and everything is put back.
    pub(super) fn stop(&self) {
        if let Some(r) = &self.run {
            r.stop.store(true, Ordering::SeqCst);
        }
    }

    /// Stop and wait, for a while at most, until everything is back (Cmd-Q).
    pub(super) fn stop_and_wait(&self, wait: Duration) {
        self.stop();
        let until = Instant::now() + wait;
        while self.running() && Instant::now() < until {
            thread::sleep(Duration::from_millis(50));
        }
    }

    /// The person said go on to the question about another app's session: run the same request again. A new request
    /// can't start while that dialog is open: the section shows only the stop button while a run exists, and the
    /// question comes only after the run that asked it has ended.
    pub(super) fn go_on(&mut self) {
        if let Some(r) = self.last.clone() {
            self.begin(Request { anyway: true, ..r });
        }
    }

    /// The question about a session from another app, once. The window shows it with its own dialog.
    pub(super) fn take_ask(&mut self) -> Option<String> {
        self.ask.take()
    }

    /// What the run said since last time, to show as a line under the window. Also lets go of a run that ended.
    pub(super) fn drain(&mut self) -> Vec<Result<String, String>> {
        if let Some(r) = &self.run {
            match r.rx.try_recv() {
                Ok(Outcome::Asked(q)) => {
                    self.run = None;
                    self.ask = Some(q);
                }
                Ok(Outcome::Done(report)) => {
                    self.run = None;
                    self.said.push(told(&report));
                }
                Ok(Outcome::Failed(e)) => {
                    self.run = None;
                    self.said.push(Err(e));
                }
                Err(TryRecvError::Empty) => {}
                // the worker ended without an answer: it crashed
                Err(TryRecvError::Disconnected) => {
                    self.run = None;
                    self.said.push(Err(msg!("window-announce-crashed")));
                }
            }
        }
        std::mem::take(&mut self.said)
    }

    /// Draw the section. `wait` says why the buttons are grey while something else owns the speaker's volume.
    /// `room_volume` and `ceiling` of the shown room decide where the own-volume slider starts.
    pub(super) fn ui(&mut self, ui: &mut egui::Ui, wait: Option<Wait>, room_volume: i64, ceiling: Option<i64>) {
        let can = wait.is_none();
        if cfg!(target_os = "android") {
            return;
        }
        section(ui, &msg!("window-section-announce"), None);
        match self.state() {
            State::Running | State::Stopping => {
                let stopping = self.state() == State::Stopping;
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(prose(if stopping { msg!("window-announce-stopping") } else { msg!("window-announce-working") }).color(PAPER));
                    if ui.add_enabled(!stopping, egui::Button::new(mono_sized(msg!("window-announce-stop"), 11.5).color(PAPER))).clicked() {
                        self.stop();
                    }
                });
                return;
            }
            State::Idle => {}
        }
        ui.label(prose_sized(msg!("window-announce-hint"), 12.0).color(MUTED));
        ui.add(super::theme::line_edit(&mut self.text).hint_text(msg!("window-announce-text-hint")).char_limit(LONGEST_MESSAGE).desired_width(f32::INFINITY));
        ui.horizontal(|ui| {
            if toggle(ui, &msg!("window-announce-here"), !self.everywhere).clicked() {
                self.everywhere = false;
            }
            if toggle(ui, &msg!("window-announce-everywhere"), self.everywhere).clicked() {
                self.everywhere = true;
            }
        });
        ui.horizontal(|ui| {
            let own = self.volume.is_some();
            if toggle(ui, &msg!("window-announce-own-volume"), own).on_hover_text(msg!("window-announce-volume-tip")).clicked() {
                self.volume = if own { None } else { Some(own_volume_start(room_volume, ceiling)) };
            }
            if let Some(v) = &mut self.volume {
                ui.add(egui::Slider::new(v, 0..=100));
            } else {
                ui.label(mono_sized(msg!("window-announce-room-volume"), 10.0).color(MUTED));
            }
        });
        ui.horizontal(|ui| {
            let words = self.text.trim().to_string();
            let say = ui.add_enabled(can && !words.is_empty(), egui::Button::new(mono_sized(msg!("window-announce-say"), 11.5)));
            let say = if can && words.is_empty() { say.on_disabled_hover_text(msg!("window-announce-say-tip")) } else { say };
            if say.clicked() {
                self.begin(self.request(What::Words(words)));
            }
            #[cfg(not(target_os = "android"))]
            if ui.add_enabled(can, egui::Button::new(mono_sized(msg!("window-announce-sound"), 11.5))).on_hover_text(msg!("window-announce-sound-tip")).clicked() {
                if let Some(path) = rfd::FileDialog::new().add_filter(msg!("window-audio-files"), crate::domain::tracklist::AUDIO_EXTENSIONS).pick_file() {
                    self.begin(self.request(What::File(path)));
                }
            }
        });
        if let Some(hint) = wait.and_then(Wait::hint) {
            ui.label(prose_sized(hint, 12.0).color(MUTED));
        }
    }

    /// The page on the phone, under the heading the window keeps at the top. It says first that this plays out loud and where, and nothing
    /// starts until "say it" is pressed. A phone has no sound file to pick, and a device with no voice says so up front.
    pub(super) fn phone_ui(&mut self, ui: &mut egui::Ui, wait: Option<Wait>, held_back: bool, room: &str, room_volume: i64, ceiling: Option<i64>) {
        use super::phone_widgets as w;
        match self.state() {
            State::Running | State::Stopping => {
                let stopping = self.state() == State::Stopping;
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.add(egui::Label::new(prose(if stopping { msg!("window-announce-stopping") } else { msg!("window-announce-working") }).color(PAPER)).wrap());
                });
                ui.add_space(8.0);
                // the stop button is the first thing on the page while it plays, never under anything
                if ui.add_enabled_ui(!stopping, |ui| w::button(ui, &msg!("window-announce-stop"))).inner.clicked() {
                    self.stop();
                }
                return;
            }
            State::Idle => {}
        }
        let loud = if self.everywhere { msg!("window-phone-say-loud-everywhere") } else { msg!("window-phone-say-loud-here", room = room) };
        ui.add(egui::Label::new(prose(loud).color(PAPER)).wrap());
        ui.add_space(4.0);
        ui.label(prose_sized(msg!("window-phone-say-hint"), 12.0).color(MUTED));
        ui.add_space(12.0);
        let wide = ui.available_width();
        ui.add(super::theme::line_edit(&mut self.text).hint_text(msg!("window-announce-text-hint")).char_limit(LONGEST_MESSAGE).desired_width(wide).min_size(egui::vec2(wide, super::phone::TOUCH)));
        ui.add_space(8.0);
        let places = [msg!("window-announce-here"), msg!("window-announce-everywhere")];
        if let Some(i) = w::choices(ui, &msg!("window-phone-say-where"), &places, usize::from(self.everywhere)) {
            self.everywhere = i == 1;
        }
        ui.add_space(4.0);
        let own = self.volume.is_some();
        if w::switch(ui, &msg!("window-announce-own-volume"), own).on_hover_text(msg!("window-announce-volume-tip")).clicked() {
            self.volume = if own { None } else { Some(own_volume_start(room_volume, ceiling)) };
        }
        match &mut self.volume {
            Some(v) => {
                w::slider(ui, &msg!("window-section-volume"), v, 0, 100, &|v| v.to_string());
            }
            None => {
                ui.label(prose_sized(msg!("window-announce-room-volume"), 12.0).color(MUTED));
            }
        }
        ui.add_space(12.0);
        // held back (a measurement runs, the speaker is gone): the button that starts one is dimmed, Stop above is never
        let can = wait.is_none() && !held_back;
        let speaks = (self.voice)();
        let words = self.text.trim().to_string();
        let say = ui.add_enabled_ui(can && speaks && !words.is_empty(), |ui| w::button(ui, &msg!("window-announce-say"))).inner;
        let say = if can && speaks && words.is_empty() { say.on_disabled_hover_text(msg!("window-announce-say-tip")) } else { say };
        if say.clicked() {
            self.begin(self.request(What::Words(words)));
        }
        if !speaks {
            ui.add_space(6.0);
            ui.label(prose_sized(msg!("window-phone-say-no-voice"), 12.0).color(MUTED));
        } else if let Some(hint) = wait.and_then(Wait::hint) {
            ui.add_space(6.0);
            ui.label(prose_sized(hint, 12.0).color(MUTED));
        }
    }

    fn request(&self, what: What) -> Request {
        Request { what, everywhere: self.everywhere, volume: self.volume, anyway: false }
    }
}

/// What a finished run says, in a line for the window. A failure to play, or something not put back, is an error.
fn told(report: &Report) -> Result<String, String> {
    if report.declined {
        return Ok(msg!("window-announce-declined"));
    }
    let mut lines = vec![report.text()];
    if report.stopped {
        lines.push(msg!("window-announce-stopped"));
    }
    let text = lines.into_iter().filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n");
    if report.any_failed() {
        Err(text)
    } else {
        Ok(text)
    }
}

/// The real thing: find the rooms (this one through the room that leads its group, or every room) and announce.
fn real(sp: &Arc<dyn Device>, req: &Request, stop: &AtomicBool) -> Outcome {
    let speakers: Vec<Arc<dyn Device>> = if req.everywhere {
        match rooms_on_network(&sp.player().address) {
            Ok(list) => list.into_iter().map(|p| Arc::new(UpnpSpeaker::new(p)) as Arc<dyn Device>).collect(),
            Err(_) => return Outcome::Failed(msg!("window-cant-see-rooms")),
        }
    } else {
        match direct(sp) {
            Ok((lead, _)) => vec![lead],
            Err(e) => return Outcome::Failed(e.to_string()),
        }
    };
    let rooms: Vec<&dyn QueueSpeaker> = speakers.iter().map(|s| &**s as &dyn QueueSpeaker).collect();
    perform_with(crate::app::phone_voice::phone().map(|p| &**p), &rooms, &LocalServer, &*super::store(), req, stop)
}

/// Pick the voice: on a phone its own, and the phone kept awake until everything is back; on a computer the system's voice.
fn perform_with(phone: Option<&dyn PhoneVoice>, rooms: &[&dyn QueueSpeaker], host: &dyn MediaHost, store: &dyn Store, req: &Request, stop: &AtomicBool) -> Outcome {
    match phone {
        Some(phone) => {
            let _awake = crate::app::phone_voice::Awake::hold(phone);
            perform(rooms, host, store, &PhoneSpeech::new(phone), req, stop)
        }
        None => perform(rooms, host, store, &SystemVoice, req, stop),
    }
}

/// Ask about a session from another app first, then say or play it. The same use cases as `sonostune say` and
/// `sonostune announce`, so the same put-back on every way out.
fn perform(rooms: &[&dyn QueueSpeaker], host: &dyn MediaHost, store: &dyn Store, voice: &dyn Voice, req: &Request, stop: &AtomicBool) -> Outcome {
    // before the voice is made or anything plays: a session from another app can't be put back
    let found = announce::cant_put_back(rooms);
    if !found.is_empty() && !req.anyway {
        return Outcome::Asked(found.iter().map(|c| c.question()).collect::<Vec<_>>().join(" "));
    }
    let o = announce::Options { anyway: req.anyway || !found.is_empty(), ..announce::Options::new(req.volume, stop) };
    match &req.what {
        What::File(file) => Outcome::Done(announce::announce(rooms, host, store, file, &o)),
        What::Words(words) => match Scratch::new() {
            // the folder for the sound file goes when we leave, whichever way
            Ok(tmp) => match announce::say(voice, &tmp.0, words, rooms, host, store, &o) {
                Ok(report) => Outcome::Done(report),
                Err(e) => Outcome::Failed(e.to_string()),
            },
            Err(e) => Outcome::Failed(e.to_string()),
        },
    }
}

/// A fresh private folder for the spoken file, removed again however we leave.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> crate::R<Scratch> {
        let base = std::env::temp_dir();
        for n in 0..100u32 {
            let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
            let dir = base.join(format!("sonostune-{}-{nanos:x}-{n}", std::process::id()));
            // create_dir fails if anything, including a planted link, is already there
            #[allow(unused_mut)] // only changed where there are file modes
            let mut make = std::fs::DirBuilder::new();
            // only this person may look in it
            #[cfg(unix)]
            std::os::unix::fs::DirBuilderExt::mode(&mut make, 0o700);
            if make.create(&dir).is_ok() {
                return Ok(Scratch(dir));
            }
        }
        Err(msg!("cli-no-temp-folder").into())
    }
}

/// On the phone, take away what an earlier run of the window left in `base` (its process was killed in the middle of a spoken message, so the
/// folder's drop never ran). The window's process is the only one that makes these folders, and this runs before it makes any.
#[cfg(any(target_os = "android", test))]
pub fn clear_leftovers(base: &std::path::Path) {
    let Ok(list) = std::fs::read_dir(base) else { return };
    for entry in list.flatten() {
        if entry.file_name().to_string_lossy().starts_with("sonostune-") {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::ports::Speaker;
    use crate::app::fakes::{FakeHost, FakeSpeaker, FakeVoice, MemStore};
    use crate::domain::{NowPlaying, Play, Source};
    use crate::i18n::tests::in_language;
    use std::sync::atomic::AtomicUsize;

    fn words(text: &str) -> Request {
        Request { what: What::Words(text.into()), everywhere: false, volume: None, anyway: false }
    }

    /// Wait, for a few seconds at most, until `done` holds.
    fn until(mut done: impl FnMut() -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end {
            if done() {
                return true;
            }
            thread::sleep(Duration::from_millis(5));
        }
        done()
    }

    /// A job that plays until stop is pressed, then says it was stopped and heard in Kitchen.
    fn plays_until_stopped(started: Arc<AtomicUsize>) -> Job {
        Arc::new(move |_, stop| {
            started.fetch_add(1, Ordering::SeqCst);
            while !stop.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(2));
            }
            Outcome::Done(Report { heard: vec!["Kitchen".into()], stopped: true, ..Report::default() })
        })
    }

    #[test]
    fn without_a_voice_the_say_button_does_nothing_and_the_page_says_why() {
        use crate::ui::gui::phone::narrow;
        for (voice, starts) in [(true, 1), (false, 0)] {
            let started = Arc::new(AtomicUsize::new(0));
            let mut a = Announcer::with_job(&egui::Context::default(), plays_until_stopped(started.clone()));
            a.voice = if voice { || true } else { || false };
            a.pretend_text("Dinner is ready");
            let window = narrow::Window::new();
            let draw = |a: &mut Announcer, ui: &mut egui::Ui| a.phone_ui(ui, None, false, "Den", 20, None);
            let frame = window.frame(vec![], &mut |ui| draw(&mut a, ui));
            assert_eq!(frame.text.contains("no voice"), !voice, "{}", frame.text);
            let say = frame.words.iter().find(|(_, t)| t.eq_ignore_ascii_case("say it")).expect("the say button").0.center();
            window.tap(say, &mut |ui| draw(&mut a, ui));
            assert!(until(|| started.load(Ordering::SeqCst) == starts || voice));
            thread::sleep(Duration::from_millis(100));
            assert_eq!(started.load(Ordering::SeqCst), starts, "voice {voice}");
            a.pretend_running(false);
        }
    }

    fn drained(a: &mut Announcer) -> Vec<Result<String, String>> {
        let mut said = Vec::new();
        until(|| {
            said.extend(a.drain());
            !said.is_empty()
        });
        said
    }

    #[test]
    fn while_it_runs_the_state_is_running_and_after_a_stop_it_ends_and_says_so() {
        let started = Arc::new(AtomicUsize::new(0));
        let mut a = Announcer::with_job(&egui::Context::default(), plays_until_stopped(started.clone()));
        assert_eq!((a.state(), a.running()), (State::Idle, false));
        a.begin(words("dinner is ready"));
        assert_eq!((a.state(), a.running()), (State::Running, true), "the stop button shows");
        // a second press of say it, or a second file, does not start another one
        a.begin(words("again"));
        assert!(until(|| started.load(Ordering::SeqCst) == 1));
        thread::sleep(Duration::from_millis(30));
        assert_eq!(started.load(Ordering::SeqCst), 1);
        a.stop();
        assert_eq!(a.state(), State::Stopping, "stop was pressed and the room is being put back");
        let said = drained(&mut a);
        assert_eq!((a.state(), a.running()), (State::Idle, false));
        assert_eq!(said.len(), 1);
        let line = said[0].clone().expect("a stop is not a failure");
        assert!(line.contains("Announced in Kitchen") && line.contains("Everything is back as it was") && line.contains("Stopped"), "{line}");
    }

    #[test]
    fn the_window_waits_until_the_put_back_is_done_before_it_closes() {
        let a = {
            let job: Job = Arc::new(|_, stop| {
                while !stop.load(Ordering::SeqCst) {
                    thread::sleep(Duration::from_millis(2));
                }
                // the put-back takes a moment after the stop
                thread::sleep(Duration::from_millis(150));
                Outcome::Done(Report::default())
            });
            let mut a = Announcer::with_job(&egui::Context::default(), job);
            a.begin(words("hello"));
            a
        };
        assert!(a.running());
        // closing presses stop once, and the window stays open while it is not back
        a.stop();
        assert!(a.running(), "stopped is not the same as back");
        assert_eq!(super::super::panel::close_plan(false, false, a.running(), false, false, false), super::super::panel::Close::WaitForSound);
        a.stop_and_wait(Duration::from_secs(5));
        assert!(!a.running());
        assert_eq!(super::super::panel::close_plan(false, false, a.running(), false, false, false), super::super::panel::Close::Now);
    }

    #[test]
    fn the_buttons_say_why_they_are_grey_and_the_slider_starts_sensibly() {
        assert_eq!(Wait::of(false, false, false, false), None);
        assert_eq!(Wait::of(false, false, true, true), Some(Wait::Held), "a held profile before a fade");
        assert_eq!(Wait::of(false, true, true, true), Some(Wait::Restoring));
        assert_eq!(Wait::of(true, true, true, true), Some(Wait::Closing));
        assert_eq!(Wait::Closing.hint(), None, "a closing window needs no hint");
        for w in [Wait::Restoring, Wait::Held, Wait::Fading] {
            assert!(w.hint().is_some_and(|h| !h.is_empty()));
        }
        in_language("xx", || assert!(Wait::Fading.hint().unwrap().starts_with("xx: ")));
        assert_eq!(own_volume_start(33, None), 33, "the room's own volume");
        assert_eq!(own_volume_start(33, Some(25)), 25, "or the ceiling when it is lower");
        assert_eq!(own_volume_start(0, None), MIN_OWN_VOLUME, "never silent");
        assert_eq!(own_volume_start(80, Some(3)), MIN_OWN_VOLUME);
    }

    #[test]
    fn the_volume_and_the_fades_are_held_from_the_start_until_everything_is_put_back() {
        let job: Job = Arc::new(|_, stop| {
            while !stop.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(2));
            }
            thread::sleep(Duration::from_millis(100));
            Outcome::Done(Report::default())
        });
        let mut a = Announcer::with_job(&egui::Context::default(), job);
        assert!(!a.holds_room(), "nothing runs, nothing is held");
        a.begin(words("hello"));
        assert!(a.holds_room(), "held as soon as it starts");
        a.stop();
        assert!(a.holds_room(), "and still held while the room is put back");
        assert!(until(|| !a.holds_room()), "free once everything is back");
        a.drain();
        assert!(!a.holds_room());
    }

    #[test]
    fn a_crashed_announcement_does_not_hold_the_volume_for_ever() {
        let mut a = Announcer::with_job(&egui::Context::default(), Arc::new(|_, _| panic!("crash")));
        a.begin(words("hi"));
        assert!(until(|| !a.holds_room()));
        drained(&mut a);
        assert!(!a.holds_room());
    }

    #[test]
    fn a_stop_with_nothing_running_does_nothing() {
        let a = Announcer::with_job(&egui::Context::default(), plays_until_stopped(Arc::default()));
        a.stop();
        a.stop_and_wait(Duration::from_millis(10));
        assert_eq!(a.state(), State::Idle);
    }

    #[test]
    fn a_session_from_another_app_is_asked_about_and_only_then_interrupted() {
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let job: Job = {
            let seen = seen.clone();
            Arc::new(move |req, _| {
                seen.lock().unwrap().push(req.anyway);
                if req.anyway {
                    Outcome::Done(Report { heard: vec!["Kitchen".into()], ..Report::default() })
                } else {
                    Outcome::Asked("Spotify is playing in Kitchen. sonostune can't put it back.".into())
                }
            })
        };
        let mut a = Announcer::with_job(&egui::Context::default(), job);
        a.begin(Request { volume: Some(30), everywhere: true, ..words("hi") });
        assert!(until(|| !a.running()));
        assert!(a.drain().is_empty(), "a question is not a line to show");
        assert_eq!(a.state(), State::Idle, "nothing runs while the question is open");
        assert!(a.take_ask().unwrap().contains("Spotify"));
        assert!(a.take_ask().is_none());
        a.go_on();
        let said = drained(&mut a);
        assert!(said[0].is_ok());
        assert_eq!(*seen.lock().unwrap(), [false, true], "the same request, asked again with the yes");
    }

    #[test]
    fn a_worker_that_crashes_says_so_and_counts_as_ended() {
        let mut a = Announcer::with_job(&egui::Context::default(), Arc::new(|_, _| panic!("the announcement crashed")));
        a.begin(words("hi"));
        let said = drained(&mut a);
        assert!(said[0].as_ref().unwrap_err().contains("went wrong"), "{said:?}");
        assert!(!a.running());
        assert_eq!(a.state(), State::Idle, "and it can be started again");
    }

    #[test]
    fn what_a_run_says() {
        let stopped = Report { heard: vec!["Kitchen".into()], stopped: true, ..Report::default() };
        assert!(told(&stopped).unwrap().ends_with("Stopped."));
        assert_eq!(told(&Report { declined: true, ..Report::default() }), Ok("Nothing was changed.".into()));
        let failed = Report { failed: vec!["Kitchen wouldn't play it. Try again.".into()], ..Report::default() };
        assert_eq!(told(&failed), Err("Kitchen wouldn't play it. Try again.".into()));
        let not_back = Report { heard: vec!["Kitchen".into()], problems: vec!["The volume in Kitchen is 40, not 20. Set it in the Sonos app.".into()], ..Report::default() };
        assert!(told(&not_back).is_err(), "something not put back is an error, and never says everything is back");
        assert!(!told(&not_back).unwrap_err().contains("Everything is back"));
        in_language("xx", || assert!(told(&stopped).unwrap().contains("xx: ")));
    }

    fn queue_room() -> Arc<FakeSpeaker> {
        let sp = Arc::new(FakeSpeaker::new());
        sp.fill_queue(5);
        sp.play_from_queue_at(3);
        sp.edit(|s| {
            s.volume = 20;
            s.transport = "PLAYING".into();
        });
        sp.set_now(NowPlaying { uri: "x-file-cifs://nas/old/2.mp3".into(), state: Play::Playing, position: Some(Duration::from_secs(95)), duration: Some(Duration::from_secs(200)), ..Default::default() }.with_source(Source::Queue));
        sp
    }

    #[test]
    fn a_stop_in_the_middle_of_a_spoken_message_puts_the_room_back() {
        let (sp, store, voice) = (queue_room(), Arc::new(MemStore::default()), FakeVoice::default());
        let before = sp.media().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let worker = {
            let (sp, store, stop) = (sp.clone(), store.clone(), stop.clone());
            thread::spawn(move || {
                let rooms: [&dyn QueueSpeaker; 1] = [&*sp];
                perform(&rooms, &FakeHost::default(), &*store, &voice, &Request { volume: Some(60), ..words("dinner is ready") }, &stop)
            })
        };
        // it plays at its own volume, with a note kept in case this program is killed
        assert!(until(|| sp.state().volume == 60 && store.note_count() == 1), "the announcement never started");
        stop.store(true, Ordering::SeqCst);
        let Outcome::Done(r) = worker.join().unwrap() else { panic!("not done") };
        assert!(r.stopped && !r.any_failed(), "{}", r.text());
        assert_eq!(sp.state().volume, 20, "the volume is back");
        assert_eq!(sp.media().unwrap(), before, "and so is the music");
        assert_eq!(store.note_count(), 0, "nothing is left to put back");
    }

    #[test]
    fn a_sound_file_plays_through_the_same_use_case_and_a_stop_puts_the_room_back() {
        let (sp, store) = (queue_room(), Arc::new(MemStore::default()));
        let file = std::env::temp_dir().join(format!("sonostune-gui-announce-{}.mp3", std::process::id()));
        std::fs::write(&file, b"ID3").unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let worker = {
            let (sp, store, stop, file) = (sp.clone(), store.clone(), stop.clone(), file.clone());
            thread::spawn(move || {
                let rooms: [&dyn QueueSpeaker; 1] = [&*sp];
                perform(&rooms, &FakeHost::default(), &*store, &FakeVoice::default(), &Request { what: What::File(file), volume: Some(55), ..words("") }, &stop)
            })
        };
        assert!(until(|| sp.state().volume == 55));
        stop.store(true, Ordering::SeqCst);
        let Outcome::Done(r) = worker.join().unwrap() else { panic!("not done") };
        let _ = std::fs::remove_file(&file);
        assert!(r.stopped && !r.any_failed(), "{}", r.text());
        assert_eq!((sp.state().volume, store.note_count()), (20, 0));
    }

    #[test]
    fn a_room_with_a_ceiling_stays_under_it_in_the_window_too() {
        let (sp, store) = (queue_room(), Arc::new(MemStore::default()));
        store.save_ceilings(&[crate::domain::ceiling::Ceiling { uuid: sp.player().uuid.clone(), room: "Fake Room".into(), level: 35 }]).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let worker = {
            let (sp, store, stop) = (sp.clone(), store.clone(), stop.clone());
            thread::spawn(move || {
                let rooms: [&dyn QueueSpeaker; 1] = [&*sp];
                perform(&rooms, &FakeHost::default(), &*store, &FakeVoice::default(), &Request { volume: Some(90), ..words("hello") }, &stop)
            })
        };
        assert!(until(|| sp.state().volume == 35), "it played at {}", sp.state().volume);
        thread::sleep(Duration::from_millis(100));
        assert_eq!(sp.state().volume, 35, "never above the limit");
        stop.store(true, Ordering::SeqCst);
        let Outcome::Done(r) = worker.join().unwrap() else { panic!("not done") };
        assert!(r.notes.iter().any(|n| n.contains("35")), "{}", r.text());
        assert_eq!(sp.state().volume, 20);
    }

    #[test]
    fn a_session_from_another_app_is_asked_about_before_the_voice_is_made() {
        let sp = Arc::new(FakeSpeaker::new());
        sp.edit(|s| s.volume = 20);
        sp.plays_session("x-sonos-vli:RINCON_FAKE01400:2,spotify:6f3a9c");
        sp.set_now(NowPlaying { uri: "x-sonos-vli:RINCON_FAKE01400:2,spotify:6f3a9c".into(), state: Play::Playing, ..Default::default() });
        let (store, voice, stop) = (MemStore::default(), FakeVoice::default(), AtomicBool::new(false));
        let rooms: [&dyn QueueSpeaker; 1] = [&*sp];
        let Outcome::Asked(q) = perform(&rooms, &FakeHost::default(), &store, &voice, &words("hello"), &stop) else { panic!("not asked") };
        assert!(q.contains("Spotify") && !q.contains("6f3a9c"), "{q}");
        assert!(voice.said().is_empty() && sp.writes().is_empty() && sp.actions().is_empty() && store.note_count() == 0, "nothing changed");
    }

    #[test]
    fn a_computer_with_no_voice_says_what_to_do_and_changes_nothing() {
        let (sp, store, stop) = (queue_room(), MemStore::default(), AtomicBool::new(false));
        let rooms: [&dyn QueueSpeaker; 1] = [&*sp];
        let Outcome::Failed(why) = perform(&rooms, &FakeHost::default(), &store, &FakeVoice::failing(), &words("hello"), &stop) else { panic!("not failed") };
        assert!(why.contains("No voice here"), "{why}");
        assert!(sp.writes().is_empty() && sp.actions().is_empty() && store.note_count() == 0);
    }

    use crate::adapters::voice::PhoneSpeech;
    use crate::app::phone_voice::{fake::FakePhoneVoice, Progress};

    /// The phone's voice, in the folder `perform` made: where the file went, and whether that folder is gone after.
    fn phone_says(phone: &FakePhoneVoice, sp: &Arc<FakeSpeaker>, store: &MemStore, req: &Request, stop: &AtomicBool) -> Outcome {
        let rooms: [&dyn QueueSpeaker; 1] = [&**sp];
        perform(&rooms, &FakeHost::default(), store, &PhoneSpeech { phone, language: "en".into(), longest: Duration::from_secs(5) }, req, stop)
    }

    #[test]
    fn the_phones_voice_plays_through_the_same_use_case_and_a_stop_puts_the_room_back_and_the_file_goes() {
        let (sp, store, phone) = (queue_room(), Arc::new(MemStore::default()), Arc::new(FakePhoneVoice::new(&[Progress::Ready])));
        let before = sp.media().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let worker = {
            let (sp, store, stop, phone) = (sp.clone(), store.clone(), stop.clone(), phone.clone());
            thread::spawn(move || phone_says(&phone, &sp, &store, &Request { volume: Some(60), ..words("dinner is ready") }, &stop))
        };
        assert!(until(|| sp.state().volume == 60 && store.note_count() == 1), "the announcement never started");
        stop.store(true, Ordering::SeqCst);
        let Outcome::Done(r) = worker.join().unwrap() else { panic!("not done") };
        assert!(r.stopped && !r.any_failed(), "{}", r.text());
        assert_eq!((sp.state().volume, sp.media().unwrap(), store.note_count()), (20, before, 0), "volume, music and note are back");
        let file = phone.file.lock().unwrap().clone().expect("the phone was asked for a file");
        assert!(file.ends_with("speech.wav") && !file.parent().unwrap().exists(), "the temporary folder is removed: {file:?}");
        assert_eq!(phone.begun.lock().unwrap()[0].0, "dinner is ready");
    }

    #[test]
    fn a_stop_while_the_phones_engine_is_still_working_changes_nothing_and_leaves_no_file() {
        let (sp, store) = (queue_room(), MemStore::default());
        let phone = FakePhoneVoice::new(&[Progress::Working]);
        let Outcome::Done(r) = phone_says(&phone, &sp, &store, &words("hello"), &AtomicBool::new(true)) else { panic!("not done") };
        assert!(r.stopped && !r.any_failed(), "{}", r.text());
        assert!(sp.writes().is_empty() && sp.actions().is_empty() && store.note_count() == 0, "the speaker was never touched");
        assert_eq!(*phone.cancelled.lock().unwrap(), 1);
        assert!(!phone.file.lock().unwrap().clone().unwrap().parent().unwrap().exists());
    }

    #[test]
    fn a_phone_whose_engine_fails_says_what_to_do_and_changes_nothing() {
        for script in [vec![Progress::Failed], vec![Progress::NoVoiceData]] {
            let (sp, store) = (queue_room(), MemStore::default());
            let phone = FakePhoneVoice::new(&script);
            let Outcome::Failed(why) = phone_says(&phone, &sp, &store, &words("hello"), &AtomicBool::new(false)) else { panic!("not failed") };
            assert!(why.contains("text to speech") && why.contains("Nothing was played"), "{why}");
            assert!(sp.writes().is_empty() && sp.actions().is_empty() && store.note_count() == 0);
            assert!(!phone.file.lock().unwrap().clone().unwrap().parent().unwrap().exists(), "the folder is removed on a failure too");
        }
    }

    #[test]
    fn a_phone_with_no_engine_starts_no_folder_and_changes_nothing() {
        let (sp, store) = (queue_room(), MemStore::default());
        let phone = FakePhoneVoice { engine: false, ..FakePhoneVoice::new(&[Progress::Ready]) };
        let Outcome::Failed(why) = phone_says(&phone, &sp, &store, &words("hello"), &AtomicBool::new(false)) else { panic!("not failed") };
        assert!(why.contains("app store"), "{why}");
        assert!(sp.writes().is_empty() && sp.actions().is_empty() && store.note_count() == 0 && phone.file.lock().unwrap().is_none());
    }

    #[test]
    fn a_phone_can_speak_when_it_has_a_voice_and_not_when_it_has_none() {
        assert!(can_speak_with(Some(&FakePhoneVoice::new(&[Progress::Ready]))));
        assert!(!can_speak_with(Some(&FakePhoneVoice { engine: false, ..FakePhoneVoice::new(&[Progress::Ready]) })));
    }

    #[test]
    fn on_a_phone_the_phones_voice_is_used_and_the_phone_is_held_awake_until_the_room_is_back() {
        let (sp, store) = (queue_room(), MemStore::default());
        let phone = FakePhoneVoice::new(&[Progress::Ready]);
        let rooms: [&dyn QueueSpeaker; 1] = [&*sp];
        // stopped at once: the phone's voice was asked and cut off
        let Outcome::Done(_) = perform_with(Some(&phone), &rooms, &FakeHost::default(), &store, &words("hello"), &AtomicBool::new(true)) else { panic!("not done") };
        assert_eq!(phone.begun.lock().unwrap().len(), 1, "the phone's voice was asked, not the computer's");
        assert_eq!(*phone.awake_calls.lock().unwrap(), [true, false], "held awake for the whole run, and let go");
        let phone = FakePhoneVoice { engine: false, ..FakePhoneVoice::new(&[Progress::Ready]) };
        let Outcome::Failed(_) = perform_with(Some(&phone), &rooms, &FakeHost::default(), &store, &words("hello"), &AtomicBool::new(false)) else { panic!("not failed") };
        assert_eq!(*phone.awake_calls.lock().unwrap(), [true, false], "let go after a failure too");
    }

    #[test]
    fn what_a_killed_run_left_in_the_phones_folder_is_cleared_and_nothing_else() {
        let base = std::env::temp_dir().join(format!("sonostune-leftovers-{}", std::process::id()));
        let old = base.join("sonostune-1234-abc-0");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("speech.wav"), b"RIFF").unwrap();
        std::fs::write(base.join("keep.txt"), b"mine").unwrap();
        clear_leftovers(&base);
        assert!(!old.exists() && base.join("keep.txt").exists());
        clear_leftovers(&base.join("not-there"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_message_that_is_too_long_is_refused_before_anything_changes() {
        let (sp, store, stop) = (queue_room(), MemStore::default(), AtomicBool::new(false));
        let rooms: [&dyn QueueSpeaker; 1] = [&*sp];
        let long = "a".repeat(LONGEST_MESSAGE + 1);
        let Outcome::Failed(why) = perform(&rooms, &FakeHost::default(), &store, &FakeVoice::default(), &words(&long), &stop) else { panic!("not failed") };
        assert!(why.contains("too long"), "{why}");
        assert!(sp.writes().is_empty() && sp.actions().is_empty());
    }
}
