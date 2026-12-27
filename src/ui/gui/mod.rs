//! The window (egui). It never waits on the network: finding the speaker,
//! reading it and every change happen on worker threads.
//!
//! It opens on whatever it can find: the speaker from last time, the only
//! one on the network, a list of rooms to pick from, or a page that says what
//! to check and lets you type the speaker's address.

mod alarms;
mod announce;
mod back;
#[cfg(feature = "measure")]
mod blind;
mod check;
mod desktop;
mod expert;
mod favourites;
mod history;
mod icon;
mod field;
#[cfg(any(target_os = "android", test))]
mod ime;
mod incoming;
mod keys;
mod modes;
mod music;
mod panel;
mod scenes;
mod phone;
mod motion;
mod transitions;
mod phone_chrome;
mod phone_backup;
mod phone_more;
mod phone_playing;
mod phone_rooms;
mod phone_widgets;
#[cfg(feature = "tray")]
mod remote_keys;
#[cfg(feature = "tray")]
mod remote_login;
mod profile_remove;
mod queue;
#[cfg(feature = "measure")]
mod plot;
#[cfg(feature = "measure")]
mod room;
#[cfg(feature = "measure")]
mod seats;
mod shell;
mod shown;
mod strip;
mod theme;
mod version;
#[cfg(test)]
mod fit;

/// What the window decides to draw for what a speaker says: the box at the top, its word, and the TV's card. Made public so a
/// test can walk from a fake speaker's answer to what the window shows without drawing it; the window uses the same functions.
#[doc(hidden)]
pub mod decisions {
    pub use super::panel::{build_card, hud_wanted, hud_words, on_tv_input};
}

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
#[cfg(target_os = "android")]
use std::sync::atomic::AtomicUsize;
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
pub use phone::{set_animations, set_text_scale};
pub use shell::set_insets;
use theme::{prose, prose_sized, big, mono, primary, toggle, ACCENT, INK, INK_2, LINE, PAPER};

pub fn run(room: Option<String>) -> R<()> {
    run_with(room, native_options())
}

pub fn run_demo() -> R<()> {
    crate::adapters::demo::enter();
    run_with(None, native_options())
}

/// How the window finds rooms: on the network, or in the demo, the one made-up room with no search.
pub(super) fn network() -> &'static dyn crate::app::ports::Network {
    if crate::adapters::demo::active() {
        &crate::adapters::demo::DemoNetwork
    } else {
        &UpnpNetwork
    }
}

/// What the window keeps between steps: the settings folder, or in the demo a memory that is gone when the window closes.
pub(super) fn store() -> Arc<dyn crate::app::ports::Store> {
    if crate::adapters::demo::active() {
        crate::adapters::demo::shared_store()
    } else {
        Arc::new(FileStore::open())
    }
}

/// The phone's volume key was pressed (the activity calls this from its own thread): positive for up, negative
/// for down. True when the window took it and the phone's own volume must stay as it is.
pub fn volume_key(direction: i32) -> bool {
    keys::press(direction)
}

/// The phone's Back was pressed (the activity calls this from its own thread). True when the window took it and went one
/// screen back; false when there is no screen to go back to, and the activity does what Back does anywhere else.
pub fn back_key() -> bool {
    back::press()
}

/// Set when the phone was given what a search was missing (the person allowed the home network in the settings and came back).
static LOOK_AGAIN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Ask the window to look for speakers again, when it is showing that it found none. Called from the activity's thread.
pub fn look_again() {
    LOOK_AGAIN.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// True once for each `look_again`.
fn take_look_again() -> bool {
    LOOK_AGAIN.swap(false, std::sync::atomic::Ordering::SeqCst)
}

/// How many activities the system has destroyed in this process. The Java side adds one in `onDestroy`.
#[cfg(target_os = "android")]
static ACTIVITIES_DESTROYED: AtomicUsize = AtomicUsize::new(0);
/// The count above when the newest activity was created. Java sets it in `onCreate`, before the Rust side
/// starts, so a destroy that comes before `run_android` has read anything still counts as this window's.
#[cfg(target_os = "android")]
static STARTED_AT: AtomicUsize = AtomicUsize::new(0);

/// The phone's own folder for temporary files (`android_main` points TMPDIR at it): what an earlier, killed window left there goes.
#[cfg(target_os = "android")]
pub fn clear_temporary_leftovers(base: &std::path::Path) {
    announce::clear_leftovers(base);
}

/// The activity is being created (called from Java, before the Rust side starts).
#[cfg(target_os = "android")]
pub fn activity_created() {
    STARTED_AT.store(ACTIVITIES_DESTROYED.load(Ordering::SeqCst), Ordering::SeqCst);
}

/// The activity is going away (called from Java, before the system tells the event loop). winit does not pass
/// this on, and a loop that does not know keeps calling into the dead activity (#102).
#[cfg(target_os = "android")]
pub fn activity_destroyed() {
    ACTIVITIES_DESTROYED.fetch_add(1, Ordering::SeqCst);
}

/// What the Android window does after each turn of its event loop.
#[cfg(any(target_os = "android", test))]
#[derive(Debug, PartialEq, Eq)]
enum Turn {
    /// Nothing to do: wait for the next event.
    Carry,
    /// The activity was destroyed: put the speaker back, then stop. The loop's own exit would stop on a
    /// missing window before it puts anything back.
    PutBackAndStop,
    /// The loop ended by itself. Its own exit puts the speaker back, but that can panic on a dead window, so
    /// it is done here too (once a call has returned, later ones do nothing).
    Done,
}

/// `seen` is the destroyed count when this window was created, `now` is the count after the turn. A destroy
/// that came before this window was created belongs to an earlier window and does not count; one that came
/// after, even before the loop started, does.
#[cfg(any(target_os = "android", test))]
fn after_turn(ended: bool, seen: usize, now: usize) -> Turn {
    match (ended, now != seen) {
        (true, _) => Turn::Done,
        (false, true) => Turn::PutBackAndStop,
        (false, false) => Turn::Carry,
    }
}

/// Runs the window's loop one turn at a time until it ends or the activity is destroyed, and puts the speaker
/// back on the way out (once, however it ended). `pump` turns the loop once and says whether it ended; a pump
/// that panics (eframe's own exit on a window that is already gone) counts as ended.
#[cfg(any(target_os = "android", test))]
fn drive_loop(seen: usize, mut pump: impl FnMut() -> bool, now: impl Fn() -> usize, mut put_back: impl FnMut()) {
    loop {
        // checked before the first turn too: the activity may be gone before the loop starts
        let step = match after_turn(false, seen, now()) {
            Turn::Carry => after_turn(std::panic::catch_unwind(std::panic::AssertUnwindSafe(&mut pump)).unwrap_or(true), seen, now()),
            gone => gone,
        };
        if step != Turn::Carry {
            put_back();
            return;
        }
    }
}

/// Lets a put-back happen once, however many ways out ask for it (the window's own exit, the loop's).
#[derive(Default)]
struct Once {
    done: bool,
}

impl Once {
    /// `done` is set only after `f` returns: if `f` panics partway (eframe's exit on a dead window), the next
    /// way out tries again. That is safe, a put-back only restores what it saved.
    fn run(&mut self, f: impl FnOnce()) {
        if !self.done {
            f();
            self.done = true;
        }
    }
}

/// The window on Android: the activity hands us its `AndroidApp`, and the system decides the size.
/// eframe's own `run_native` would never return after the activity is destroyed (winit ignores that
/// event, so its loop spins and logs an error each turn), so the loop is turned here, one step at a time.
/// Returns when the window is closed or the activity is destroyed. The caller must then end the process:
/// winit builds one event loop per process, so a second window can only open in a new one.
#[cfg(target_os = "android")]
pub fn run_android(app: android_activity::AndroidApp) -> R<()> {
    use std::cell::RefCell;
    use std::rc::Rc;
    use winit::platform::android::EventLoopBuilderExtAndroid as _;

    let cant_open = |e: winit::error::EventLoopError| msg!("window-cant-open", why = e.to_string());
    let seen = STARTED_AT.load(Ordering::SeqCst);
    let mut builder = winit::event_loop::EventLoop::<eframe::UserEvent>::with_user_event();
    // The keyboard for a message; each box asks for its own when it takes the focus (see `ime`). Enter and Done are not in the buffer:
    // MainActivity turns them into the Enter key.
    ime::Keyboard::ask_for(&app, field::Kind::Text);
    let android_app = app.clone();
    builder.with_android_app(app);
    let mut event_loop = builder.build().map_err(cant_open)?;
    // the loop keeps one handle on the window's state, so it can put the speaker back without a window
    let state: Rc<RefCell<Option<Rc<RefCell<App>>>>> = Rc::default();
    let keep = state.clone();
    let creator: eframe::AppCreator<'_> = Box::new(move |cc| {
        let app = Rc::new(RefCell::new(App::new(cc, None)));
        *keep.borrow_mut() = Some(app.clone());
        Ok(Box::new(Shared(app, ime::Keyboard::new(android_app))))
    });
    let options = eframe::NativeOptions { renderer: eframe::Renderer::Glow, ..native_options() };
    let mut winit_app = eframe::create_native("sonostune", options, creator, &event_loop);
    drive_loop(
        seen,
        || !matches!(winit_app.pump_eframe_app(&mut event_loop, None), eframe::EframePumpStatus::Continue(_)),
        || ACTIVITIES_DESTROYED.load(Ordering::SeqCst),
        || {
            eprintln!("sonostune: the window is over, putting the speaker back");
            if let Some(app) = state.borrow().as_ref() {
                app.borrow_mut().put_back();
            }
        },
    );
    // no teardown of a window that is already gone; the process ends next
    std::mem::forget(winit_app);
    std::mem::forget(event_loop);
    Ok(())
}

/// The window's state, shared with the Android loop (see `run_android`).
#[cfg(target_os = "android")]
struct Shared(std::rc::Rc<std::cell::RefCell<App>>, ime::Keyboard);

#[cfg(target_os = "android")]
impl eframe::App for Shared {
    /// What the phone's keyboard typed, which winit does not pass on (see `ime`).
    fn raw_input_hook(&mut self, ctx: &egui::Context, _raw_input: &mut egui::RawInput) {
        self.1.feed(ctx)
    }
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        eframe::App::logic(&mut *self.0.borrow_mut(), ctx, frame)
    }
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        eframe::App::ui(&mut *self.0.borrow_mut(), ui, frame);
        // egui-winit has no clipboard on Android: what the window asked to copy goes to the phone's (never logged)
        if let Some(phone) = crate::app::phone_text::phone() {
            for text in ui.ctx().output(|o| o.commands.iter().filter_map(|c| if let egui::OutputCommand::CopyText(t) = c { Some(t.clone()) } else { None }).collect::<Vec<_>>()) {
                let _ = phone.copy(&text);
            }
        }
    }
    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        eframe::App::on_exit(&mut *self.0.borrow_mut(), gl)
    }
}

/// The window's size and its smallest size, from `SONOSTUNE_SIZE` (like `480x1200`). The window opens 640 by 860 when it is not set: wide enough
/// for the whole column, since a window narrower than `phone::PHONE_MAX_WIDTH` shows the phone layout. It can't be made narrower than
/// 400 points, except for a picture (`SONOSTUNE_SHOT`), which may be as narrow as the small phones are, 360.
fn window_size(asked: Option<&str>, picture: bool, touch: bool) -> ([f32; 2], [f32; 2]) {
    // (a picture of a touch screen, `SONOSTUNE_TOUCH`, may be a phone held sideways: short)
    let smallest = [if picture { 360.0 } else { 400.0 }, if picture && touch { 320.0 } else { 560.0 }];
    let size = asked.and_then(|s| s.split_once('x').and_then(|(w, h)| Some([w.parse::<f32>().ok()?, h.parse::<f32>().ok()?]))).unwrap_or([640.0, 860.0]);
    // a size that is not a size (not a number, or under the smallest) is the smallest the window may be, which is what it would get anyway
    let fit = |v: f32, least: f32| if v.is_finite() { v.max(least) } else { least };
    ([fit(size[0], smallest[0]), fit(size[1], smallest[1])], smallest)
}

fn native_options() -> eframe::NativeOptions {
    // SONOSTUNE_SIZE=480x1200 for a tall screenshot; SONOSTUNE_TEXT_SIZE=2 (0.8 to 2, as the phone's setting) for large text. Both
    // only for a picture, which is also what `SONOSTUNE_SHOT` is for.
    let picture = std::env::var_os("SONOSTUNE_SHOT").is_some();
    if let Some(scale) = picture.then(|| phone::text_size_asked(std::env::var("SONOSTUNE_TEXT_SIZE").ok().as_deref())).flatten() {
        phone::set_text_scale(scale);
    }
    // SONOSTUNE_INSETS=49,24 (status bar, gesture bar, in dp): the phone's own bars, for a picture
    if let Some((top, bottom)) = picture.then(|| std::env::var("SONOSTUNE_INSETS").ok()).flatten().and_then(|v| v.split_once(',').and_then(|(a, b)| Some((a.trim().parse::<f32>().ok()?, b.trim().parse::<f32>().ok()?)))) {
        shell::set_insets(0.0, top, 0.0, bottom, 0.0);
    }
    if picture && std::env::var("SONOSTUNE_LOOK").is_ok_and(|v| v.split(',').any(|w| w.trim() == "plain")) {
        phone::set_plain(true);
    }
    // SONOSTUNE_TOUCH=1: the window behaves as on an Android device (the shorter side decides the layout), for a picture of a phone held sideways
    let touch = picture && std::env::var_os("SONOSTUNE_TOUCH").is_some();
    phone::set_touch_picture(touch);
    let (size, smallest) = window_size(std::env::var("SONOSTUNE_SIZE").ok().as_deref(), picture, touch);
    let viewport = egui::ViewportBuilder::default().with_inner_size(size).with_min_inner_size(smallest).with_title("sonostune");
    #[cfg(not(target_os = "android"))]
    let viewport = match icon::window_icon() {
        Some(icon_data) => viewport.with_icon(icon_data),
        None => viewport,
    };
    eframe::NativeOptions { viewport, ..Default::default() }
}

fn run_with(room: Option<String>, options: eframe::NativeOptions) -> R<()> {
    // while the window is open it holds a lock, so the small remote in the menu bar can tell and does not start a second one;
    // when the lock is taken or can't be read, the window opens all the same
    crate::app::tray::while_open(&*store(), || -> R<()> {
        eframe::run_native("sonostune", options, Box::new(move |cc| Ok(Box::new(App::new(cc, room)))))
            .map_err(|e| msg!("window-cant-open", why = e.to_string()))?;
        Ok(())
    })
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
    /// The checklist for a search that found nothing, kept apart from `why` so the window can fold it away.
    pub details: Option<String>,
}

impl Trouble {
    pub(super) fn of(e: &(dyn std::error::Error + 'static)) -> Trouble {
        match e.downcast_ref::<crate::app::coded::Searched>() {
            Some(s) => Trouble { why: s.short.clone(), upnp_off: false, not_found: true, details: s.details.clone() },
            None => Trouble { why: e.to_string(), upnp_off: is_off(e), not_found: code_of(e) == Code::NoSpeaker, details: None },
        }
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
    /// The rooms kept from last time, shown while the search runs so one can be used at once.
    kept: Vec<Player>,
    /// A kept room that was tapped and is being checked: its id and what the check says (the room as it answers, or none).
    checking: Option<(String, Receiver<Option<Player>>)>,
    /// What to tell about the last kept room that did not answer.
    kept_notice: Option<String>,
    shot: Shot,
    /// The zoom now in use for the phone's text size setting (1.0 until Java says otherwise).
    zoom_applied: f32,
    /// The put-back runs once, however many ways out ask for it.
    put_back_once: Once,
    /// What another app shared that couldn't be used, until a room is open to say it in.
    incoming_notice: Option<String>,
}

/// Look for the speaker in the background. `list_all` shows every room even
/// when there's only one (for "switch room").
fn search(ctx: &egui::Context, wanted: Option<String>, list_all: bool) -> Phase {
    let (tx, rx) = channel();
    let ctx = ctx.clone();
    thread::spawn(move || {
        let store = store();
        let several = |v: Vec<Player>| {
            let (list, warning) = rooms::list(&*store, v);
            Found::Several(list, warning)
        };
        let found: R<Found> = if crate::adapters::demo::active() {
            // the demo has the one made-up room, and no search
            let p = crate::adapters::demo::player();
            Ok(if list_all { Found::Several(rooms::list(&*store, vec![p]).0, None) } else { Found::One(p) })
        } else if list_all {
            UpnpNetwork.find().and_then(|v| if v.is_empty() { Err(not_found()) } else { Ok(several(v)) })
        } else {
            connect(&UpnpNetwork, &*store, wanted.as_deref()).map(|c| match c {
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
        let phase = if crate::adapters::demo::active() { Phase::Ready(Box::new(Session::start(&cc.egui_ctx, crate::adapters::demo::player()))) } else { search(&cc.egui_ctx, room, false) };
        App::in_phase(signal, phase, kept_rooms())
    }

    fn in_phase(signal: Arc<AtomicBool>, phase: Phase, kept: Vec<Player>) -> Self {
        App { signal, leftover_waiting: false, leftover_quit_asked: false, phase, address: String::new(), kept, checking: None, kept_notice: None, shot: Shot::from_env(), zoom_applied: 1.0, put_back_once: Once::default(), incoming_notice: None }
    }

    /// The window as the tests draw it: in this phase, with nothing kept and no signal handler. The switch "Expert settings" is on, so the
    /// tests of the parts behind it see them; a test of the switch turns it where it wants it (`pretend_expert`), and the start state of a
    /// session is tested on a session that did not come through here.
    #[cfg(test)]
    fn for_test(phase: Phase) -> Self {
        let mut phase = phase;
        if let Phase::Ready(session) = &mut phase {
            session.pretend_expert(true);
        }
        let mut app = App::in_phase(Arc::new(AtomicBool::new(false)), phase, Vec::new());
        app.zoom_applied = phone::wanted_scale();
        app
    }
}

impl App {
    fn put_back(&mut self) {
        let (phase, once) = (&mut self.phase, &mut self.put_back_once);
        once.run(|| {
            if let Phase::Ready(s) = phase {
                s.shut_down();
            }
            // also the loop of a room we switched away from
            panel::wait_last_loop(crate::app::auto::PUT_BACK_WAIT);
        });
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
        self.draw(ui);
    }
}

impl App {
    /// One frame of the window, whatever it shows. The tests draw through this, so what they see is what the app does.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        // Back and the phone's bars wake this window from their own threads: it is known from the first frame, on every screen
        back::register(&ctx);
        // the phone's text size, and room for a finger on every screen of a narrow window
        phone::follow_text_size(&ctx, &mut self.zoom_applied);
        // the phone's bars and keyboard as numbers, and no bar at the bottom until a room says it has one
        shell::follow_insets(&ctx);
        shell::set_chrome(&ctx, shell::Chrome { bar: false, mini: false });
        if phone::shell_in(&ctx) == phone::Shell::Phone {
            phone::touch_spacing(ui.spacing_mut());
            // the controls move only on the phone and only when it allows it: a narrow window on a computer gets the layout, not the movement
            motion::follow(&ctx);
        }
        // a tapped kept room has been checked: start with it, or drop it and carry on with the search
        if !matches!(self.phase, Phase::Searching(_)) {
            self.checking = None;
        }
        let checked = self.checking.as_ref().map(|(id, rx)| (id.clone(), rx.try_recv()));
        match checked {
            Some((_, Ok(Some(p)))) => {
                self.checking = None;
                self.phase = Phase::Ready(Box::new(Session::start(&ctx, pick(&*store(), p))));
            }
            Some((id, Ok(None))) | Some((id, Err(std::sync::mpsc::TryRecvError::Disconnected))) => {
                self.checking = None;
                self.kept_notice = self.kept.iter().find(|k| k.uuid == id).map(|k| msg!("window-kept-gone", room = k.room.as_str()));
                self.kept.retain(|k| k.uuid != id);
            }
            _ => {}
        }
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
            // a command on other rooms that failed after its room was left: there is no status line to say it in
            for said in panel::left_said() {
                ui.label(RichText::new(said).color(ACCENT));
            }
            if self.leftover_quit_asked {
                let waiting = panel::left_waiting();
                match panel::quit_dialog(ui, waiting) {
                    Some(true) => panel::close_anyway(&ctx, waiting),
                    Some(false) => self.leftover_quit_asked = false,
                    None => {}
                }
            }
        }
        // something shared that can't be played (a page, a text with no link) says so, in the open room or on the screen that shows
        if let Some(n) = crate::app::incoming::take_notice() {
            self.incoming_notice = Some(n);
        }
        if let Phase::Ready(s) = &mut self.phase {
            if let Some(n) = self.incoming_notice.take() {
                s.tell(n);
            }
            // a command on other rooms that failed after its room was left
            let said = panel::take_left_said();
            if !said.is_empty() {
                s.tell(said.join("\n"));
            }
        }
        // the person allowed the home network while the window said it found nothing: look again, as the button does
        let mut next = if take_look_again() && matches!(self.phase, Phase::Problem(_)) { Some(search(&ctx, None, false)) } else { None };
        let mut open_check = false;
        let mut start_demo = false;
        let mut chosen: Option<Player> = None;
        // the bar at the bottom reaches the edges of the window: it goes in before the page, which is what is left
        if let Phase::Ready(s) = &mut self.phase {
            s.chrome(ui);
        }
        // the computer's window with a speaker open has no margin of its own: the player and the tabs reach its edges, and the demo's line and
        // what another app shared are a line at the top
        let bleed = matches!(self.phase, Phase::Ready(_)) && phone::shell_in(&ctx) != phone::Shell::Phone;
        page_with(ui, bleed, |ui| {
            if bleed {
                if crate::adapters::demo::active() || self.incoming_notice.is_some() {
                    egui::Panel::top("desk-lines").frame(egui::Frame::new().fill(INK).inner_margin(egui::Margin { left: 24, right: 24, top: 10, bottom: 0 })).show_separator_line(false).show(ui, |ui| {
                        if crate::adapters::demo::active() {
                            demo_banner(ui);
                        }
                        if let Some(n) = &self.incoming_notice {
                            ui.label(RichText::new(n).color(PAPER));
                            ui.add_space(8.0);
                        }
                    });
                }
            } else {
                if crate::adapters::demo::active() {
                    demo_banner(ui);
                }
                if let Some(n) = &self.incoming_notice {
                    ui.label(RichText::new(n).color(PAPER));
                    ui.add_space(8.0);
                }
            }
            match &mut self.phase {
            Phase::Searching(_) => {
                let waiting_for = self.checking.as_ref().map(|(id, _)| id.as_str());
                if let Some(p) = searching(ui, &self.kept, waiting_for, self.kept_notice.as_deref()) {
                    // not yet: is the same speaker still there? (the check runs in the background; the search goes on)
                    let (tx, rx) = channel();
                    let (uuid, ctx2, kept) = (p.uuid.clone(), ctx.clone(), p);
                    thread::spawn(move || {
                        let _ = tx.send(crate::app::connect::confirm_kept(network(), &kept, std::time::Duration::from_secs(3)));
                        ctx2.request_repaint();
                    });
                    self.checking = Some((uuid, rx));
                    self.kept_notice = None;
                }
            }
            Phase::Check(page) => {
                if page.ui(ui) {
                    next = Some(search(&ctx, None, false));
                }
            }
            Phase::Pick(list, notice) => {
                if let Some(choice) = pick_screen(ui, list, notice, &mut open_check) {
                    next = Some(match choice {
                        Some(p) => Phase::Ready(Box::new(Session::start(&ctx, pick(&*store(), p)))),
                        None => search(&ctx, None, true),
                    });
                }
            }
            Phase::Problem(trouble) => {
                if let Some(wanted) = problem_screen(ui, trouble, &mut self.address, &mut open_check, &mut start_demo) {
                    next = Some(search(&ctx, wanted, false));
                }
            }
            Phase::Ready(s) => {
                let (search_again, picked) = after_leave(s.ui(ui));
                if search_again {
                    next = Some(search(&ctx, None, true));
                }
                chosen = picked;
            }
            }
        });
        if start_demo {
            // Only the problem screen can get here, so no real session, search or loop exists that this could cut off:
            // keep it that way. Entering the demo with a real room open would leave that room's loop and listeners running
            // against a speaker the demo has just closed the doors on.
            // from here on nothing opens a network connection, and the speaker is made up
            crate::adapters::demo::enter();
            next = Some(Phase::Ready(Box::new(Session::start(&ctx, crate::adapters::demo::player()))));
        }
        if open_check {
            next = Some(Phase::Check(check::Page::start(&ctx, None, None)));
        }
        // a room picked on the Rooms page: the room we leave is let go of first (its volume keys, its loops), then the new one starts
        if let Some(p) = chosen {
            let (_tx, rx) = channel();
            drop(std::mem::replace(&mut self.phase, Phase::Searching(rx)));
            next = Some(Phase::Ready(Box::new(Session::start(&ctx, pick(&*store(), p)))));
        }
        if let Some(n) = next {
            // "look again" reads the kept rooms again: one that did not answer a moment ago may be back
            if matches!(n, Phase::Searching(_)) {
                self.kept = kept_rooms();
                self.kept_notice = None;
            }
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

/// What the window does when a room's page asks to leave: whether to search for rooms again, and the room to control instead.
pub(crate) fn after_leave(leave: Option<Leave>) -> (bool, Option<Player>) {
    match leave {
        Some(Leave::SwitchRoom) => (true, None),
        Some(Leave::Room(p)) => (false, Some(p)),
        None => (false, None),
    }
}

fn title(ui: &mut egui::Ui) {
    ui.label(big("sonostune", 18.0));
    ui.add_space(18.0);
}

/// The rooms from last time, in the order the person set (pinned first).
fn kept_rooms() -> Vec<Player> {
    let store = store();
    rooms::ordered(&*store, crate::app::ports::Store::remembered_house(&*store))
}

/// The search is running. The rooms kept from last time are shown at once with their addresses: tapping one asks
/// whether that speaker is still there, and starts with it when it is. `checking` is the id of the one being asked.
fn searching(ui: &mut egui::Ui, kept: &[Player], checking: Option<&str>, notice: Option<&str>) -> Option<Player> {
    title(ui);
    // wraps: the sentence is longer than a phone's width
    ui.horizontal_wrapped(|ui| {
        ui.spinner();
        ui.label(RichText::new(msg!("window-searching")).color(PAPER));
    });
    if let Some(n) = notice {
        ui.add_space(8.0);
        ui.label(RichText::new(n).color(PAPER));
    }
    let mut chosen = None;
    if !kept.is_empty() {
        ui.add_space(14.0);
        ui.label(RichText::new(msg!("window-searching-kept")).color(PAPER));
        ui.add_space(8.0);
        for p in kept {
            let mut job = egui::text::LayoutJob::default();
            job.append(&p.room, 0.0, egui::TextFormat { font_id: egui::FontId::proportional(16.0), color: PAPER, ..Default::default() });
            let line = if checking == Some(p.uuid.as_str()) { msg!("window-kept-checking") } else { p.address.clone() };
            job.append(&format!("\n{line}"), 0.0, egui::TextFormat { font_id: egui::FontId::proportional(12.0), color: ACCENT, ..Default::default() });
            let b = egui::Button::new(job).fill(INK_2).stroke(egui::Stroke::new(1.0, LINE)).corner_radius(2).wrap();
            if ui.add_enabled(checking.is_none(), b).clicked() {
                chosen = Some(p.clone());
            }
        }
    }
    chosen
}

/// The page every screen of the window is drawn on: the colour of the window all the way to its edges. A frame is only as big
/// as what is in it, and a short screen (the list of rooms) left a strip on the right and below in another colour.
#[cfg(test)]
fn page<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<R> {
    page_with(ui, false, add)
}

/// `page`, and with `bleed` with no margin of its own: the computer's window draws its player and its tabs up to the edges of the window
/// (what a phone keeps for itself is still kept clear).
fn page_with<R>(ui: &mut egui::Ui, bleed: bool, add: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<R> {
    // keep clear of what the phone keeps for itself: the status bar and the camera hole, the sides in landscape, and the gesture bar or the
    // keyboard at the bottom (when the bar of the window is there, it is what stands under the page)
    let insets = shell::insets(ui.ctx());
    let below = if shell::chrome_of(ui.ctx()).bar { 0.0 } else { insets.bottom.max(insets.keyboard) };
    let margin = |base: f32, inset: f32| (base + inset).clamp(0.0, 127.0) as i8;
    let (side, edge) = if bleed { (0.0, 0.0) } else { (22.0, 18.0) };
    // a phone held sideways is short: the status bar's own inset is all the room the top keeps (the controls of Playing stand whole above the bar)
    let top = if phone::sideways(ui.ctx()) { 0.0 } else { edge };
    let margin = egui::Margin { left: margin(side, insets.left), right: margin(side, insets.right), top: margin(top, insets.top), bottom: margin(edge, below) };
    // a margin is at most 127 points: a keyboard is taller, and the rest is taken off the page's height
    let more = (edge + below - 127.0).max(0.0);
    // egui names a widget by the order its ui was made in (the count of the uis made before it in the same parent): a text box must keep its
    // name, and so its focus and the keyboard with it, when the keyboard comes, the bar goes or the small player does. So the page has a
    // name of its own whatever was drawn before it (a salt does not do that: the count is still in the name, a scope id is not), and
    // what is in it is the same whatever the insets are: the room for the keyboard is always there, and is nothing when there is no keyboard
    ui.scope_builder(egui::UiBuilder::new().scope_id(egui::Id::unique("sonostune-page")), |ui| {
        egui::Frame::new().fill(INK).inner_margin(margin).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            egui::Panel::bottom("keyboard-room").exact_size(more).frame(egui::Frame::new()).show_separator_line(false).show(ui, |_| {});
            add(ui)
        })
    })
    .inner
}

/// `Some(Some(p))`: that room. `Some(None)`: look again. The pin next to a room moves it to the top (or back down)
/// at once, so the list is changed in place.
fn pick_screen(ui: &mut egui::Ui, list: &mut Vec<Listed>, notice: &mut Option<String>, open_check: &mut bool) -> Option<Option<Player>> {
    title(ui);
    ui.label(mono(msg!("window-pick-title")).color(ACCENT));
    ui.add_space(4.0);
    ui.label(RichText::new(msg!("window-pick-hint")).color(PAPER));
    ui.add_space(10.0);
    incoming::pick_banner(ui);
    let mut chosen = None;
    let mut pin = None;
    for l in list.iter() {
        let p = &l.player;
        // the pin goes under the room's name when there is no room for it beside the name
        ui.horizontal_wrapped(|ui| {
            let text = RichText::new(&p.room).size(16.0).color(PAPER);
            let b = egui::Button::new(text).fill(INK_2).stroke(egui::Stroke::new(1.0, LINE)).corner_radius(2).truncate();
            let pin_text = if l.pinned { msg!("window-pinned") } else { msg!("window-pin") };
            let beside = ui.available_width() - theme::button_room(ui, &pin_text);
            let room_width = if beside >= 80.0 { beside } else { ui.available_width() };
            if ui.add_sized([room_width, ui.spacing().interact_size.y.max(40.0)], b).on_hover_text(&p.address).clicked() {
                chosen = Some(Some(p.clone()));
            }
            let r = toggle(ui, &pin_text, l.pinned)
                .on_hover_text(if l.pinned { msg!("window-pinned-tip") } else { msg!("window-pin-tip") });
            if r.clicked() {
                pin = Some(p.clone());
            }
        });
    }
    if let Some(p) = pin {
        let store = store();
        match rooms::toggle(&*store, &p) {
            Ok(_) => {
                *notice = None;
                let all = std::mem::take(list).into_iter().map(|l| l.player).collect();
                let (sorted, warning) = rooms::list(&*store, all);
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
    ui.horizontal_wrapped(|ui| {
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
fn problem_screen(ui: &mut egui::Ui, trouble: &Trouble, address: &mut String, open_check: &mut bool, start_demo: &mut bool) -> Option<Option<String>> {
    title(ui);
    ui.label(mono(trouble.heading()).color(ACCENT));
    ui.add_space(4.0);
    ui.label(RichText::new(&trouble.why).color(PAPER));
    // the checklist (with its commands) stays folded away until someone asks for it
    if let Some(d) = &trouble.details {
        egui::CollapsingHeader::new(msg!("window-details")).id_salt("none-found-details").show(ui, |ui| {
            ui.label(RichText::new(d).color(PAPER));
        });
    }
    ui.add_space(14.0);
    ui.label(prose(msg!("window-address-prompt")));
    let mut go = None;
    // the button goes under the box when the screen has no room for both
    ui.horizontal_wrapped(|ui| {
        let field = ui.add(
            theme::line_edit(address).kind(field::Kind::Address).hint_text("192.168.1.20").desired_width(phone::field_width(ui.available_width(), theme::button_room(ui, &msg!("window-connect")))),
        );
        let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (primary(ui, &msg!("window-connect"), true).clicked() || entered) && !address.trim().is_empty() {
            go = Some(Some(address.trim().to_string()));
        }
    });
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        if toggle(ui, &msg!("window-look-again"), false).clicked() {
            go = Some(None);
        }
        // when nothing answered, this is where to go next, so it is lit; otherwise it is still there
        if toggle(ui, &msg!("window-check-open"), trouble.not_found).on_hover_text(msg!("window-check-open-tip")).clicked() {
            *open_check = true;
        }
    });
    ui.add_space(14.0);
    ui.label(prose(msg!("window-try-demo-intro")));
    if toggle(ui, &msg!("window-try-demo"), false).on_hover_text(msg!("window-try-demo-tip")).clicked() {
        *start_demo = true;
    }
    go
}

/// On every screen of the demo, so nobody takes the made-up speaker for theirs (or a screenshot of it for a real one).
fn demo_banner(ui: &mut egui::Ui) {
    // a picture of the phone's screens without the banner (SONOSTUNE_LOOK=plain, only with SONOSTUNE_SHOT), to see them as they are on a real speaker
    if phone::plain() {
        return;
    }
    // blue only means that something plays: the demo line is one muted line
    ui.label(RichText::new(msg!("window-demo-banner")).color(theme::MUTED).strong());
    ui.add_space(10.0);
}

/// `SONOSTUNE_SHOT=/path.bmp`: draw a few frames, save a screenshot, close.
/// For checking the layout without a person at the screen.
struct Shot {
    path: Option<PathBuf>,
    frames: u32,
    sent: bool,
    /// When the window was first ready: a question that fades in is drawn whole by the time the picture is taken.
    ready_since: Option<std::time::Instant>,
}

impl Shot {
    fn from_env() -> Shot {
        Shot { path: std::env::var_os("SONOSTUNE_SHOT").map(PathBuf::from), frames: 0, sent: false, ready_since: None }
    }

    fn tick(&mut self, ctx: &egui::Context, ready: bool) {
        let Some(path) = self.path.clone() else { return };
        if ready && !self.sent {
            self.frames += 1;
            let since = *self.ready_since.get_or_insert_with(std::time::Instant::now);
            if self.frames >= 4 && since.elapsed() >= std::time::Duration::from_millis(800) {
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
    status_line_sized(ui, status, 12.0, None)
}

/// The line that says what the last action did. The Rooms page makes it as big as its notes and in the normal text colour: it is what the person looks for.
fn status_line_sized(ui: &mut egui::Ui, status: &Option<Status>, size: f32, ink: Option<egui::Color32>) {
    match status.as_ref().map(|s| &s.result) {
        Some(Ok(m)) => {
            let text = prose_sized(m, size);
            ui.label(if let Some(c) = ink { text.color(c) } else { text });
        }
        Some(Err(e)) => {
            ui.label(RichText::new(e).color(PAPER));
        }
        None => {}
    }
}

#[cfg(test)]
mod tests {
    /// Counts the times the window is asked to draw again.
    fn wakes_of(ctx: &egui::Context) -> Arc<AtomicUsize> {
        let n = Arc::new(AtomicUsize::new(0));
        let seen = n.clone();
        // the observer hears every request, also one for a window that is already waiting to draw (a spinner asks every frame)
        ctx.set_repaint_observer(move |_| {
            seen.fetch_add(1, Ordering::SeqCst);
        });
        n
    }

    #[test]
    fn a_change_of_the_phones_insets_wakes_the_window_on_every_screen_before_a_room_is_open() {
        use crate::ui::gui::phone::narrow;
        let _one_at_a_time = back::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let trouble = || Trouble { why: "no speaker".into(), upnp_off: false, not_found: true, details: None };
        let (_tx, rx) = channel();
        let mut bottom = 10.0;
        for (what, phase) in [("the search", Phase::Searching(rx)), ("the list of rooms", Phase::Pick(Vec::new(), None)), ("the problem screen", Phase::Problem(trouble()))] {
            let window = narrow::Window::new();
            let woken = wakes_of(window.context());
            let mut app = App::for_test(phase);
            for _ in 0..3 {
                window.frame(vec![], &mut |ui| app.draw(ui));
            }
            // the keyboard comes up: Java says so from its own thread, and no input comes to make the window draw
            woken.store(0, Ordering::SeqCst);
            bottom += 1.0;
            shell::set_insets(0.0, 24.0, 0.0, bottom, 300.0);
            assert!(woken.load(Ordering::SeqCst) >= 1, "{what}: the window was not woken by the keyboard");
            // and it draws with them
            window.frame(vec![], &mut |ui| app.draw(ui));
            assert_eq!(shell::insets(window.context()).keyboard, 300.0, "{what}");
            shell::set_insets(0.0, 0.0, 0.0, 0.0, 0.0);
        }
    }

    #[test]
    fn a_short_screen_still_has_the_colour_of_the_window_to_the_right_and_below() {
        use crate::ui::gui::phone::narrow;
        let mut rect = None;
        narrow::Window::new().frame(vec![], &mut |ui| {
            let screen = ui.max_rect();
            rect = Some((page(ui, |ui| ui.label("short")).response.rect, screen));
        });
        let (page, screen) = rect.unwrap();
        assert_eq!(page.max, screen.max, "the page reaches the right edge and the bottom, not just its own text");
    }

    use super::*;
    use crate::i18n::tests::in_language;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn a_picture_can_be_as_narrow_as_a_small_phone_and_a_window_cannot() {
        assert_eq!(window_size(Some("360x800"), true, false), ([360.0, 800.0], [360.0, 560.0]));
        assert_eq!(window_size(Some("360x800"), false, false), ([400.0, 800.0], [400.0, 560.0]), "without a picture the window is never under 400");
        assert_eq!(window_size(Some("300x800"), true, false).0, [360.0, 800.0], "and not under 360 for a picture either");
        assert_eq!(window_size(Some("480x1200"), true, false).0, [480.0, 1200.0]);
        assert_eq!(window_size(None, false, false), ([640.0, 860.0], [400.0, 560.0]));
        assert_eq!(window_size(Some("wide"), true, false).0, [640.0, 860.0], "something that is not a size is the usual one");
        assert_eq!(window_size(Some("nanx800"), true, false).0, [360.0, 800.0]);
        assert_eq!(window_size(Some("800x360"), true, true), ([800.0, 360.0], [360.0, 320.0]), "a picture of a phone held sideways may be short");
        assert_eq!(window_size(Some("800x360"), true, false).0, [800.0, 560.0], "but only when it is made as a touch screen");
        assert_eq!(window_size(Some("800x360"), false, true).0, [800.0, 560.0], "and only for a picture");
    }

    #[test]
    fn a_look_again_from_the_phone_counts_once() {
        assert!(!take_look_again(), "nothing asked yet");
        look_again();
        look_again();
        assert!(take_look_again());
        assert!(!take_look_again(), "once for each ask, however many came");
    }

    #[test]
    fn a_destroyed_activity_puts_the_speaker_back_and_stops_the_loop() {
        // nothing happened: carry on
        assert_eq!(after_turn(false, 0, 0), Turn::Carry);
        assert_eq!(after_turn(false, 3, 3), Turn::Carry);
        // the activity was destroyed since this window was created: put back, then stop
        assert_eq!(after_turn(false, 0, 1), Turn::PutBackAndStop);
        assert_eq!(after_turn(false, 2, 4), Turn::PutBackAndStop);
        // an earlier window's destroy (already counted when this one was created) is not this window's
        assert_eq!(after_turn(false, 1, 1), Turn::Carry);
        // a loop that ended on its own is done, and still puts back
        assert_eq!(after_turn(true, 0, 0), Turn::Done);
        assert_eq!(after_turn(true, 0, 1), Turn::Done);
    }

    /// Runs `drive_loop` with a fake loop: `turns` is how many turns go by before the loop ends by itself
    /// (`None`: never), `destroy_at` the turn after which the activity is destroyed. Returns the turns taken and
    /// the put-backs.
    fn drive(seen: usize, count: usize, turns: Option<usize>, destroy_at: Option<usize>) -> (usize, usize) {
        use std::cell::Cell;
        let (taken, puts, now) = (Cell::new(0), Cell::new(0), Cell::new(count));
        drive_loop(
            seen,
            || {
                taken.set(taken.get() + 1);
                if destroy_at == Some(taken.get()) {
                    now.set(now.get() + 1);
                }
                turns == Some(taken.get())
            },
            || now.get(),
            || puts.set(puts.get() + 1),
        );
        (taken.get(), puts.get())
    }

    #[test]
    fn the_loop_puts_the_speaker_back_on_every_way_out() {
        // destroyed after the third turn: three turns, one put-back
        assert_eq!(drive(0, 0, None, Some(3)), (3, 1));
        // the loop ended by itself on turn two: one put-back, however eframe's own exit went
        assert_eq!(drive(0, 0, Some(2), None), (2, 1));
        // both at once: still one
        assert_eq!(drive(0, 0, Some(2), Some(2)), (2, 1));
        // destroyed before the loop started (the count moved after the window was created): no turn at all, one put-back
        assert_eq!(drive(0, 1, None, None), (0, 1));
        // a destroy from an earlier window does not stop this one
        assert_eq!(drive(1, 1, Some(4), None), (4, 1));
    }

    #[test]
    fn a_pump_that_panics_ends_the_loop_and_puts_back_once() {
        use std::cell::Cell;
        let puts = Cell::new(0);
        drive_loop(0, || panic!("eframe's exit on a dead window"), || 0, || puts.set(puts.get() + 1));
        assert_eq!(puts.get(), 1);
    }

    #[test]
    fn a_put_back_that_panics_partway_is_tried_again_and_then_runs_once() {
        let mut once = Once::default();
        let mut finished = 0;
        let first = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| once.run(|| panic!("halfway"))));
        assert!(first.is_err());
        once.run(|| finished += 1);
        once.run(|| finished += 1);
        assert_eq!(finished, 1);
    }

    #[test]
    fn a_put_back_runs_once_however_many_ways_out_ask() {
        let mut once = Once::default();
        let mut calls = 0;
        for _ in 0..3 {
            once.run(|| calls += 1);
        }
        assert_eq!(calls, 1);
    }

    #[test]
    fn a_search_that_found_nothing_shows_a_short_sentence_and_folds_the_checklist_away() {
        let none = crate::app::connect::not_found();
        let t = Trouble::of(&*none);
        assert!(t.not_found && !t.upnp_off);
        assert!(!t.why.contains("ufw") && !t.why.contains('\n'), "{}", t.why);
        assert!(t.details.as_deref().is_some_and(|d| d.contains("ufw")));
        // a typed address nobody answered at is a different failure: its text stays whole
        let typed: Box<dyn std::error::Error + Send + Sync> = Box::new(crate::app::coded::Coded(Code::NoSpeaker, "Nobody answered at 192.0.2.9.".into()));
        let t = Trouble::of(&*typed);
        assert!(t.not_found && t.details.is_none());
        assert_eq!(t.why, "Nobody answered at 192.0.2.9.");
    }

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

#[cfg(test)]
mod window_lock {
    /// The window can't be opened in a test, so this reads the source: `run_with` must run the window inside `while_open`, which
    /// holds the lock the small remote looks at. (`app::tray` tests what `while_open` does.)
    #[test]
    fn the_window_runs_inside_the_lock_that_says_it_is_open() {
        let source = include_str!("mod.rs");
        let body = source.split("fn run_with(").nth(1).and_then(|r| r.split("\n}\n").next()).expect("run_with");
        let lock = body.find("while_open(").expect("run_with takes the window's lock");
        let window = body.find("run_native(").expect("run_with opens the window");
        assert!(lock < window, "the lock is taken before the window opens");
    }
}
