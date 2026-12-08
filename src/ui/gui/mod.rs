//! The window (egui). It never waits on the network: finding the speaker,
//! reading it and every change happen on worker threads.
//!
//! It opens on whatever it can find: the speaker from last time, the only
//! one on the network, a list of rooms to pick from, or a page that says what
//! to check and lets you type the speaker's address.

mod alarms;
mod check;
mod favourites;
mod music;
mod panel;
mod queue;
#[cfg(feature = "measure")]
mod plot;
#[cfg(feature = "measure")]
mod room;
mod strip;
mod theme;

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::thread;

use eframe::egui::{self, RichText};

use crate::adapters::store::FileStore;
use crate::adapters::upnp::UpnpNetwork;
use crate::app::connect::{connect, not_found, pick, Connected};
use crate::app::coded::{code_of, Code};
use crate::app::upnp_off::is_off;
use crate::i18n::msg;
use crate::app::ports::Network;
use crate::app::rooms::{self, Listed};
use crate::domain::strip::Status;
use crate::domain::Player;
use crate::R;
use panel::{Leave, Session};
use theme::{big, mono, mono_sized, primary, toggle, ACCENT, INK, INK_2, LINE, PAPER};

pub fn run(room: Option<String>) -> R<()> {
    run_with(room, native_options())
}

/// The window on Android: the activity hands us its `AndroidApp`, and the
/// system decides the size.
#[cfg(target_os = "android")]
pub fn run_android(app: android_activity::AndroidApp) -> R<()> {
    let options = eframe::NativeOptions { android_app: Some(app), renderer: eframe::Renderer::Glow, ..native_options() };
    run_with(None, options)
}

fn native_options() -> eframe::NativeOptions {
    // SONOSTUNE_SIZE=480x1200 for a tall screenshot; otherwise a phone-ish column
    let size = std::env::var("SONOSTUNE_SIZE")
        .ok()
        .and_then(|s| s.split_once('x').and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?])))
        .unwrap_or([480.0, 860.0]);
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(size)
            .with_min_inner_size([400.0, 560.0])
            .with_title("sonostune"),
        ..Default::default()
    }
}

fn run_with(room: Option<String>, options: eframe::NativeOptions) -> R<()> {
    eframe::run_native("sonostune", options, Box::new(move |cc| Ok(Box::new(App::new(cc, room)))))
        .map_err(|e| msg!("window-cant-open", why = e.to_string()))?;
    Ok(())
}

/// What closing does about a room we switched away from, which may still be putting its sound back.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Leftover {
    /// Nothing to wait for (or the person said to close anyway): closing goes through.
    Go,
    /// Closing was asked: hold it, say the sound is going back, and close when it is.
    Hold,
    /// Holding already, nothing asked now.
    Keep,
    /// Closing was asked again: ask whether to close anyway.
    Ask,
    /// Held earlier and it is over (back, or taken over by the window that opened since): close now.
    CloseNow,
}

fn leftover(asked: bool, pending: bool, waiting: bool, quit_anyway: bool) -> Leftover {
    if quit_anyway {
        return Leftover::Go;
    }
    match (pending, waiting, asked) {
        (false, true, _) => Leftover::CloseNow,
        (false, false, _) | (true, false, false) => Leftover::Go,
        (true, false, true) => Leftover::Hold,
        (true, true, true) => Leftover::Ask,
        (true, true, false) => Leftover::Keep,
    }
}

/// What a stop signal means for the window.
#[derive(Debug, PartialEq, Eq)]
enum Signal {
    /// The first one: close the window the proper way, which puts the speaker back.
    Closing,
    /// Another while that is going on.
    Waiting,
    /// Too impatient: leave without putting anything back.
    Quit,
}

/// A stop signal arrived: raise the flag first (it is what matters), then say what comes next.
fn signal_arrived(flag: &AtomicBool, presses: &AtomicU8) -> Signal {
    flag.store(true, Ordering::SeqCst);
    match presses.fetch_add(1, Ordering::SeqCst) {
        0 => Signal::Closing,
        1 => Signal::Waiting,
        _ => Signal::Quit,
    }
}

/// Ctrl-C, SIGTERM and SIGHUP (the terminal closed) end the window the way its close button does.
fn stop_on_signal(flag: &Arc<AtomicBool>, ctx: &egui::Context) -> Result<(), ctrlc::Error> {
    let (flag, ctx, presses) = (flag.clone(), ctx.clone(), AtomicU8::new(0));
    ctrlc::set_handler(move || {
        let what = signal_arrived(&flag, &presses);
        ctx.request_repaint();
        // the terminal may be gone (SIGHUP): a failed write must not panic this thread, or no signal would work again
        let mut err = std::io::stderr();
        match what {
            Signal::Closing => {
                let _ = writeln!(err, "\n{}", msg!("window-signal-closing"));
            }
            Signal::Waiting => {
                let _ = writeln!(err, "\n{}", msg!("window-signal-waiting"));
            }
            Signal::Quit => {
                let _ = writeln!(err, "\n{}", msg!("window-signal-quit"));
                std::process::exit(130);
            }
        }
    })
}

/// Why the speaker couldn't be found or read. Whether its UPnP switch is off is decided by the kind of
/// error when it happens, never by what the error says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Trouble {
    /// What the error said.
    pub why: String,
    /// The speaker was found and answers, but its UPnP switch is off.
    pub upnp_off: bool,
    /// Nothing answered the search: the check shows what we tried.
    pub not_found: bool,
}

impl Trouble {
    pub(super) fn of(e: &(dyn std::error::Error + 'static)) -> Trouble {
        Trouble { why: e.to_string(), upnp_off: is_off(e), not_found: code_of(e) == Code::NoSpeaker }
    }

    /// What the window says when it can't read the speaker. A speaker with its UPnP switch off is found
    /// and answering, so it gets its own words, not "can't reach".
    pub(super) fn lost_text(&self) -> String {
        if self.upnp_off {
            self.why.clone()
        } else {
            msg!("window-lost")
        }
    }

    /// The small heading over a problem: the speaker is not "missing" when it is found and UPnP is off.
    fn heading(&self) -> String {
        if self.upnp_off {
            msg!("window-problem-heading-upnp-off")
        } else {
            msg!("window-problem-heading-missing")
        }
    }
}

/// Said when a thread behind a part of the window ended on its own: it crashed (the window keeps the other end of its jobs).
pub(super) fn worker_gone() -> String {
    msg!("window-worker-gone")
}

/// Everything a worker has sent, and whether the worker is gone for good.
pub(super) fn take_all<T>(rx: &Receiver<T>) -> (Vec<T>, bool) {
    let mut got = Vec::new();
    loop {
        match rx.try_recv() {
            Ok(m) => got.push(m),
            Err(std::sync::mpsc::TryRecvError::Empty) => return (got, false),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => return (got, true),
        }
    }
}

enum Found {
    One(Player),
    /// The rooms in the order to show them, and a sentence when the pinned rooms couldn't be read.
    Several(Vec<Listed>, Option<String>),
}

enum Phase {
    /// "Check my system": the report, and the button that copies it.
    Check(check::Page),
    Searching(Receiver<Result<Found, Trouble>>),
    /// The rooms to pick from, and a sentence about the last pin that didn't work.
    Pick(Vec<Listed>, Option<String>),
    Problem(Trouble),
    Ready(Box<Session>),
}

struct App {
    /// Set when the program is told to stop (Ctrl-C, SIGTERM, the terminal closing): handled in `logic`.
    signal: Arc<AtomicBool>,
    /// Closing was asked while a room we left was still putting its sound back: the window waits, then closes.
    leftover_waiting: bool,
    /// Closing was asked a second time meanwhile: the window asks whether to close anyway.
    leftover_quit_asked: bool,
    phase: Phase,
    /// What someone typed on the problem page.
    address: String,
    shot: Shot,
}

/// Look for the speaker in the background. `list_all` shows every room even
/// when there's only one (for "switch room").
fn search(ctx: &egui::Context, wanted: Option<String>, list_all: bool) -> Phase {
    let (tx, rx) = channel();
    let ctx = ctx.clone();
    thread::spawn(move || {
        let store = FileStore::open();
        let several = |v: Vec<Player>| {
            let (list, warning) = rooms::list(&store, v);
            Found::Several(list, warning)
        };
        let found: R<Found> = if list_all {
            UpnpNetwork.find().and_then(|v| if v.is_empty() { Err(not_found()) } else { Ok(several(v)) })
        } else {
            connect(&UpnpNetwork, &store, wanted.as_deref()).map(|c| match c {
                Connected::Ready(p) => Found::One(p),
                Connected::Pick(list) => several(list),
            })
        };
        let _ = tx.send(found.map_err(|e| Trouble::of(&*e)));
        ctx.request_repaint();
    });
    Phase::Searching(rx)
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, room: Option<String>) -> Self {
        theme::install(&cc.egui_ctx);
        let signal = Arc::new(AtomicBool::new(false));
        if let Err(e) = stop_on_signal(&signal, &cc.egui_ctx) {
            // the window still works; only a signal can't put the speaker back
            let _ = writeln!(std::io::stderr(), "{}", msg!("window-ctrlc-failed", why = e.to_string()));
        }
        App { signal, leftover_waiting: false, leftover_quit_asked: false, phase: search(&cc.egui_ctx, room, false), address: String::new(), shot: Shot::from_env() }
    }
}

impl App {
    fn put_back(&mut self) {
        if let Phase::Ready(s) = &mut self.phase {
            s.shut_down();
        }
        // also the loop of a room we switched away from
        panel::wait_last_loop(crate::app::auto::PUT_BACK_WAIT);
    }
}

impl eframe::App for App {
    /// Closing is decided here and not in `ui`: while the window is hidden eframe runs only this, and a close
    /// (or a signal) that got past it would leave a measurement or an automatic switch half done.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let signalled = self.signal.swap(false, Ordering::SeqCst);
        let asked = ctx.input(|i| i.viewport().close_requested());
        let wants_out = asked || signalled;
        let mut hold = match &mut self.phase {
            Phase::Ready(s) => {
                s.logic(ctx);
                wants_out && s.close_requested(ctx)
            }
            _ => false,
        };
        // a room we left may still be putting its sound back, whatever the window shows now
        let step = if hold { Leftover::Go } else { leftover(wants_out, panel::last_loop_pending(), self.leftover_waiting, panel::quit_anyway()) };
        match step {
            Leftover::Go => self.leftover_waiting = false,
            Leftover::Hold | Leftover::Keep | Leftover::Ask => {
                self.leftover_waiting = true;
                hold |= step != Leftover::Keep;
                self.leftover_quit_asked = step == Leftover::Ask || (self.leftover_quit_asked && step == Leftover::Keep);
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
            Leftover::CloseNow => {
                (self.leftover_waiting, self.leftover_quit_asked) = (false, false);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if hold && asked {
            // stop what changes the speaker and put it back, then the window closes by itself
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        } else if signalled && !hold {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// Cmd-Q on a Mac ends the program without a close request (winit closes the windows and eframe calls
    /// this on the way out), so this is where the speaker is put back in that case.
    #[cfg(not(target_os = "android"))]
    fn on_exit(&mut self) {
        self.put_back();
    }

    /// The same on Android, where eframe draws with glow and hands over its context.
    #[cfg(target_os = "android")]
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.put_back();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if let Phase::Searching(rx) = &self.phase {
            if let Ok(found) = rx.try_recv() {
                self.phase = match found {
                    Ok(Found::One(p)) => Phase::Ready(Box::new(Session::start(&ctx, p))),
                    Ok(Found::Several(list, warning)) => Phase::Pick(list, warning),
                    Err(e) => Phase::Problem(e),
                };
            }
        }
        if self.leftover_waiting {
            ui.label(RichText::new(panel::closing()).color(ACCENT));
            if self.leftover_quit_asked {
                match panel::quit_dialog(ui, false) {
                    Some(true) => panel::close_anyway(&ctx, false),
                    Some(false) => self.leftover_quit_asked = false,
                    None => {}
                }
            }
        }
        let mut next = None;
        let mut open_check = false;
        egui::Frame::new().fill(INK).inner_margin(egui::Margin::symmetric(22, 18)).show(ui, |ui| match &mut self.phase {
            Phase::Searching(_) => searching(ui),
            Phase::Check(page) => {
                if page.ui(ui) {
                    next = Some(search(&ctx, None, false));
                }
            }
            Phase::Pick(list, notice) => {
                if let Some(choice) = pick_screen(ui, list, notice, &mut open_check) {
                    next = Some(match choice {
                        Some(p) => Phase::Ready(Box::new(Session::start(&ctx, pick(&FileStore::open(), p)))),
                        None => search(&ctx, None, true),
                    });
                }
            }
            Phase::Problem(trouble) => {
                if let Some(wanted) = problem_screen(ui, trouble, &mut self.address, &mut open_check) {
                    next = Some(search(&ctx, wanted, false));
                }
            }
            Phase::Ready(s) => {
                if let Some(Leave::SwitchRoom) = s.ui(ui) {
                    next = Some(search(&ctx, None, true));
                }
            }
        });
        if open_check {
            next = Some(Phase::Check(check::Page::start(&ctx)));
        }
        if let Some(n) = next {
            self.phase = n;
        }

        let ready = match &mut self.phase {
            Phase::Check(p) => p.is_done(),
            Phase::Ready(s) => s.has_read(),
            Phase::Pick(..) | Phase::Problem(_) => true,
            Phase::Searching(_) => false,
        };
        self.shot.tick(&ctx, ready);
    }
}

fn title(ui: &mut egui::Ui) {
    ui.label(big("sonostune", 18.0));
    ui.add_space(18.0);
}

fn searching(ui: &mut egui::Ui) {
    title(ui);
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label(RichText::new(msg!("window-searching")).color(PAPER));
    });
}

/// `Some(Some(p))`: that room. `Some(None)`: look again. The pin next to a room moves it to the top (or back down)
/// at once, so the list is changed in place.
fn pick_screen(ui: &mut egui::Ui, list: &mut Vec<Listed>, notice: &mut Option<String>, open_check: &mut bool) -> Option<Option<Player>> {
    title(ui);
    ui.label(mono(msg!("window-pick-title")).color(ACCENT));
    ui.add_space(4.0);
    ui.label(RichText::new(msg!("window-pick-hint")).color(PAPER));
    ui.add_space(10.0);
    let mut chosen = None;
    let mut pin = None;
    for l in list.iter() {
        let p = &l.player;
        ui.horizontal(|ui| {
            let text = RichText::new(&p.room).size(16.0).color(PAPER);
            let b = egui::Button::new(text).fill(INK_2).stroke(egui::Stroke::new(1.0, LINE)).corner_radius(2);
            let room_width = (ui.available_width() - 84.0).max(120.0);
            if ui.add_sized([room_width, 40.0], b).on_hover_text(&p.address).clicked() {
                chosen = Some(Some(p.clone()));
            }
            let r = toggle(ui, &if l.pinned { msg!("window-pinned") } else { msg!("window-pin") }, l.pinned)
                .on_hover_text(if l.pinned { msg!("window-pinned-tip") } else { msg!("window-pin-tip") });
            if r.clicked() {
                pin = Some(p.clone());
            }
        });
    }
    if let Some(p) = pin {
        let store = FileStore::open();
        match rooms::toggle(&store, &p) {
            Ok(_) => {
                *notice = None;
                let all = std::mem::take(list).into_iter().map(|l| l.player).collect();
                let (sorted, warning) = rooms::list(&store, all);
                *list = sorted;
                *notice = warning;
            }
            Err(e) => *notice = Some(e.to_string()),
        }
    }
    if let Some(n) = notice.as_deref() {
        ui.add_space(6.0);
        ui.label(RichText::new(n).color(PAPER));
    }
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if toggle(ui, &msg!("window-look-again"), false).clicked() {
            chosen = Some(None);
        }
        if toggle(ui, &msg!("window-check-open"), false).on_hover_text(msg!("window-check-open-tip")).clicked() {
            *open_check = true;
        }
    });
    chosen
}

/// What to try next: `Some(None)` searches again, `Some(Some(x))` tries that room or address.
fn problem_screen(ui: &mut egui::Ui, trouble: &Trouble, address: &mut String, open_check: &mut bool) -> Option<Option<String>> {
    title(ui);
    ui.label(mono(trouble.heading()).color(ACCENT));
    ui.add_space(4.0);
    ui.label(RichText::new(&trouble.why).color(PAPER));
    ui.add_space(14.0);
    ui.label(mono(msg!("window-address-prompt")));
    let mut go = None;
    ui.horizontal(|ui| {
        let field = ui.add(
            egui::TextEdit::singleline(address).hint_text("192.168.1.20").desired_width((ui.available_width() - 110.0).max(120.0)),
        );
        let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (primary(ui, &msg!("window-connect"), true).clicked() || entered) && !address.trim().is_empty() {
            go = Some(Some(address.trim().to_string()));
        }
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if toggle(ui, &msg!("window-look-again"), false).clicked() {
            go = Some(None);
        }
        // when nothing answered, this is where to go next, so it is lit; otherwise it is still there
        if toggle(ui, &msg!("window-check-open"), trouble.not_found).on_hover_text(msg!("window-check-open-tip")).clicked() {
            *open_check = true;
        }
    });
    go
}

/// `SONOSTUNE_SHOT=/path.bmp`: draw a few frames, save a screenshot, close.
/// For checking the layout without a person at the screen.
struct Shot {
    path: Option<PathBuf>,
    frames: u32,
    sent: bool,
}

impl Shot {
    fn from_env() -> Shot {
        Shot { path: std::env::var_os("SONOSTUNE_SHOT").map(PathBuf::from), frames: 0, sent: false }
    }

    fn tick(&mut self, ctx: &egui::Context, ready: bool) {
        let Some(path) = self.path.clone() else { return };
        if ready && !self.sent {
            self.frames += 1;
            if self.frames >= 4 {
                self.sent = true;
                let c2 = ctx.clone();
                ctx.request_screenshot(move |img| {
                    match write_bmp(&path, &img) {
                        Ok(()) => eprintln!("{}", msg!("window-shot-saved", path = path.display().to_string(), width = (img.width() as i64), height = (img.height() as i64))),
                        Err(e) => eprintln!("{}", msg!("window-shot-failed", why = e.to_string())),
                    }
                    c2.send_viewport_cmd(egui::ViewportCommand::Close);
                    c2.request_repaint();
                });
            }
        }
        ctx.request_repaint();
    }
}

/// An egui screenshot as a 24-bit BMP (std only; `sips` turns it into a PNG).
fn write_bmp(path: &std::path::Path, img: &egui::ColorImage) -> std::io::Result<()> {
    let (w, h) = (img.width(), img.height());
    let row = (w * 3 + 3) & !3;
    let size = 54 + row * h;
    let mut b = Vec::with_capacity(size);
    b.extend_from_slice(b"BM");
    b.extend_from_slice(&(size as u32).to_le_bytes());
    b.extend_from_slice(&[0; 4]);
    b.extend_from_slice(&54u32.to_le_bytes());
    b.extend_from_slice(&40u32.to_le_bytes());
    b.extend_from_slice(&(w as i32).to_le_bytes());
    b.extend_from_slice(&(h as i32).to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&24u16.to_le_bytes());
    b.extend_from_slice(&[0; 24]);
    let px = img.pixels();
    for y in (0..h).rev() {
        for x in 0..w {
            let c = px[y * w + x];
            b.extend_from_slice(&[c.b(), c.g(), c.r()]);
        }
        b.resize(b.len() + (row - w * 3), 0);
    }
    std::fs::write(path, b)
}

/// Small text under the controls; problems in full white.
fn status_line(ui: &mut egui::Ui, status: &Option<Status>) {
    match status.as_ref().map(|s| &s.result) {
        Some(Ok(m)) => {
            ui.label(mono_sized(m, 10.5));
        }
        Some(Err(e)) => {
            ui.label(RichText::new(e).color(PAPER));
        }
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::tests::in_language;

    #[test]
    fn a_speaker_with_upnp_off_is_not_called_unreachable_or_missing() {
                // the kind of error decides, not what it says
        let off: Box<dyn std::error::Error + Send + Sync> = Box::new(crate::app::upnp_off::UpnpOff);
        let off = Trouble::of(&*off);
        assert!(off.upnp_off);
        assert_eq!(off.lost_text(), crate::app::upnp_off::text());
        assert_eq!(off.heading(), "speaker found, UPnP is off");
        let other: Box<dyn std::error::Error + Send + Sync> = "GetVolume failed (HTTP 500)".into();
        let other = Trouble::of(&*other);
        assert!(!other.upnp_off);
        assert!(other.lost_text().contains("can't reach"));
        assert_eq!(other.heading(), "no speaker yet");
        // words that look like the UPnP text do not make it so
        let lookalike: Box<dyn std::error::Error + Send + Sync> = crate::app::upnp_off::text().into();
        assert!(!Trouble::of(&*lookalike).upnp_off);
        // and the same texts come out in another language
        in_language("xx", || {
            assert_eq!(off.heading(), "xx: speaker found, UPnP is off");
            assert_eq!(other.heading(), "xx: no speaker yet");
            assert!(other.lost_text().starts_with("xx: We can't reach"));
            let again: Box<dyn std::error::Error + Send + Sync> = Box::new(crate::app::upnp_off::UpnpOff);
            assert!(Trouble::of(&*again).lost_text().starts_with("xx: The speaker was found, but its UPnP setting"), "the UPnP sentence comes from the language file");
            assert_eq!(worker_gone(), "xx: Part of sonostune stopped working. Close this window and open it again.");
            assert_eq!(msg!("window-signal-closing"), "xx: closing sonostune and putting the speaker back, one moment");
        });
    }

    #[test]
    fn a_worker_that_crashed_is_told_from_one_that_is_quiet() {
        let (tx, rx) = channel();
        assert_eq!(take_all::<u8>(&rx), (vec![], false), "quiet, not gone");
        tx.send(1).unwrap();
        tx.send(2).unwrap();
        assert_eq!(take_all(&rx), (vec![1, 2], false));
        tx.send(3).unwrap();
        drop(tx);
        assert_eq!(take_all(&rx), (vec![3], true), "what it said before it went is kept");
    }

    #[test]
    fn closing_after_switching_room_waits_for_the_old_loop_and_then_closes() {
        // switch room: the old loop is still putting the sound back; nobody asked to close yet
        assert_eq!(leftover(false, true, false, false), Leftover::Go);
        // close: held
        assert_eq!(leftover(true, true, false, false), Leftover::Hold);
        // nothing asked meanwhile (the discovery runs, the loop works): keep waiting
        assert_eq!(leftover(false, true, true, false), Leftover::Keep);
        // the loop is done, or the new window took it over (discovery finished): close, whatever screen is showing
        assert_eq!(leftover(false, false, true, false), Leftover::CloseNow);
        assert_eq!(leftover(true, false, true, false), Leftover::CloseNow);
        // nothing held, nothing pending: closing just goes through
        assert_eq!(leftover(true, false, false, false), Leftover::Go);
    }

    #[test]
    fn closing_a_second_time_asks_and_close_anyway_stops_all_waiting() {
        assert_eq!(leftover(true, true, true, false), Leftover::Ask);
        assert_eq!(leftover(true, true, true, true), Leftover::Go, "chosen: close now, and on_exit does not wait either");
        assert_eq!(leftover(false, true, true, true), Leftover::Go);
    }

    #[test]
    fn a_stop_signal_raises_the_flag_at_once_and_the_third_press_quits() {
        let (flag, presses) = (AtomicBool::new(false), AtomicU8::new(0));
        assert_eq!(signal_arrived(&flag, &presses), Signal::Closing);
        assert!(flag.load(Ordering::SeqCst), "the window closes the proper way, which puts the speaker back");
        assert_eq!(signal_arrived(&flag, &presses), Signal::Waiting);
        assert_eq!(signal_arrived(&flag, &presses), Signal::Quit);
    }
}
