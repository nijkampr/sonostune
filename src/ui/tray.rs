//! `sonostune tray`: the icon in the Mac menu bar and the Windows and Linux tray. This only draws the menu that `app::tray` makes
//! and passes the clicks back. Everything that talks to a speaker runs on a thread of its own, so the menu opens while a
//! speaker is silent.
//!
//! Mac and Windows need an event loop on the main thread for the icon (winit's). Linux does not: the icon talks to the desktop's
//! StatusNotifier service on its own thread, so the main thread only waits for messages.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tray_icon::menu::{CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use crate::adapters::demo;
use crate::adapters::fileserver::LocalServer;
use crate::adapters::launch;
use crate::adapters::now_playing;
use crate::adapters::store::FileStore;
use crate::adapters::upnp::{UpnpEvents, UpnpNetwork, UpnpSpeaker};
use crate::app::live::Live;
use crate::app::playback::RoomsCache;
use crate::app::ports::{Events, MediaHost, Network, Speaker, Store};
use crate::app::media_keys::{self, Keys, Press, Status};
use crate::app::tray::{self as remote, Action, Around, Entry, Worker, EVERY};
use crate::domain::Player;
use crate::i18n::msg;
use crate::R;

/// How long the window waits for the icon to show after it started it.
const SHOW_WAIT: Duration = Duration::from_secs(8);

/// What the icon's main thread is told.
enum Ev {
    /// A click in the menu.
    Menu(MenuEvent),
    /// A new menu to show.
    Entries(Vec<Entry>),
    /// The media keys were switched on or off (the settings folder says so).
    Keys(bool),
    /// What the system's "now playing" place should show.
    Display(media_keys::Display),
    /// Close the icon (Ctrl-C, or the menu).
    Quit,
    /// The Mac was asked to open the app (the Dock, Finder, `open`): show the window.
    #[cfg(target_os = "macos")]
    Reopen,
}

/// What the thread that talks to the speaker is told.
enum Msg {
    Act(Action),
    /// A media key was pressed (from whichever thread the system calls us on).
    /// A media key, and when it was pressed.
    Key(Press, Instant),
    /// The system gave us the media keys (None), or refused, and why.
    KeysStatus(Option<String>),
    /// The speaker said something changed.
    Poke,
    Stop,
}

/// How the other threads reach the main thread, whichever loop it runs.
type Tell = Arc<dyn Fn(Ev) + Send + Sync>;

/// Start the icon and keep it until it is closed. `demo` shows a made-up speaker and sends nothing anywhere. `at_sign_in` is
/// set by the login item: it has no terminal, and the desktop's tray may appear a while after it started.
pub fn run(demo: bool, at_sign_in: bool) -> R<()> {
    let store: Arc<dyn Store> = if demo { demo::shared_store() } else { Arc::new(FileStore::open()) };
    if at_sign_in {
        leave_console();
    }
    // a tray that is not there yet is waited for before the icon's lock is taken, so a window that is asked for the icon in the
    // meantime does not think one is on
    if !remote::tray_ready(at_sign_in, desktop_shows_tray, std::thread::sleep) {
        return Err(Box::new(crate::app::ports::SaidNo(msg!("tray-no-tray", command = remote::RUN))));
    }
    // one icon at a time: a second start (the window's button, a login item) ends quietly
    let Some(lock) = remote::take_lock(&*store)? else {
        println!("{}", msg!("tray-already-running"));
        return Ok(());
    };
    let (to_worker, inbox) = channel::<Msg>();
    let stop = Arc::new(AtomicBool::new(false));
    let thread = Arc::new(Mutex::new(None));
    let start = {
        let (stop, thread, store) = (stop.clone(), thread.clone(), store.clone());
        move |tell: Tell, poke: Sender<Msg>| {
            let (watch_store, watch_tell, watch_stop) = (store.clone(), tell.clone(), stop.clone());
            std::thread::spawn(move || watch_keys(&*watch_store, &watch_tell, &watch_stop));
            let handle = std::thread::spawn(move || work(demo, store, tell, inbox, poke, stop));
            *thread.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle);
        }
    };
    let result = run_loop(store.clone(), to_worker.clone(), start);
    // the icon is gone: its lock goes at once, then the worker lets go of the speaker (its notices) before the process ends
    remote::end(lock, || {
        stop.store(true, Ordering::SeqCst);
        let _ = to_worker.send(Msg::Stop);
        if let Some(handle) = thread.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = handle.join();
        }
    });
    result
}

/// Windows: the program is a console program, so a sign-in item that starts it gets a console window that would stay as long as the
/// icon does. It lets go of it.
#[cfg(windows)]
fn leave_console() {
    // SAFETY: a plain call with no arguments; with no console it does nothing
    unsafe {
        windows_sys::Win32::System::Console::FreeConsole();
    }
}

#[cfg(not(windows))]
fn leave_console() {}

/// The window's button: start the icon as a program of its own, unless one runs already (the icon refuses a second one too).
/// `say` is called with what to show: at once "starting", then, from a thread of its own (the window's drawing never waits),
/// whether the icon really shows. The icon shows when it holds the lock it takes once its icon is on the screen; a program that
/// only runs does not count.
pub fn start_remote(say: impl Fn(Result<String, String>) + Send + 'static) {
    say(Ok(msg!("window-more-remote-starting")));
    std::thread::spawn(move || say(remote_started()));
}

fn remote_started() -> Result<String, String> {
    let demo = demo::active();
    // in the demo the icon has a memory of its own, so there is no lock to look at: it is taken for on once it runs
    let store: Arc<dyn Store> = if demo { demo::shared_store() } else { Arc::new(FileStore::open()) };
    remote_started_with(demo, &*store, &desktop_shows_tray, &launch::start, SHOW_WAIT)
}

/// What is said when the icon shows. Windows may put a new icon behind the little arrow of the tray, so it says so.
fn started_said(windows: bool) -> String {
    if windows {
        msg!("window-more-remote-started-windows")
    } else {
        msg!("window-more-remote-started")
    }
}

/// How long the demo waits to see that its icon program still runs: it has no lock to look at.
const DEMO_SETTLE: Duration = if cfg!(test) { Duration::from_millis(10) } else { Duration::from_secs(1) };

/// `remote_started` with what it needs handed in: the settings folder, the look for a tray, the start of a program and how long to wait.
fn remote_started_with(demo: bool, store: &dyn Store, tray_there: &dyn Fn() -> bool, start: &dyn Fn(&[&str]) -> R<launch::Started>, wait: Duration) -> Result<String, String> {
    if !demo && remote::running(store) {
        return Ok(msg!("window-more-remote-already"));
    }
    if !tray_there() {
        return Err(msg!("window-more-remote-no-tray"));
    }
    let args: &[&str] = if demo { &["--demo", "tray"] } else { &["tray"] };
    let child = start(args).map_err(|e| msg!("window-more-remote-failed", why = e.to_string(), command = remote::RUN))?;
    if demo {
        std::thread::sleep(DEMO_SETTLE);
        return if child.running() { Ok(started_said(cfg!(windows))) } else { Err(msg!("window-more-remote-ended", command = remote::RUN)) };
    }
    let until = Instant::now() + wait;
    loop {
        if remote::shown(store) {
            return Ok(started_said(cfg!(windows)));
        }
        if !child.running() {
            // it may have shown and been closed at once, or ended with its reason: either way there is no icon now
            return Err(msg!("window-more-remote-ended", command = remote::RUN));
        }
        if Instant::now() >= until {
            return Err(msg!("window-more-remote-slow"));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The thread that reads the speaker and carries out clicks. It never touches the icon: it sends finished menus.
fn work(demo: bool, store: Arc<dyn Store>, tell: Tell, inbox: Receiver<Msg>, poke: Sender<Msg>, stop: Arc<AtomicBool>) {
    let net: &dyn Network = if demo { &demo::DemoNetwork } else { &UpnpNetwork };
    let cache = RoomsCache::new();
    let ours = |sp: &dyn Speaker| if demo { None } else { LocalServer.url_prefix(&sp.player().address) };
    let rooms = || cache.get(Instant::now(), || net.find().unwrap_or_default());
    let open_other = |p: Player| -> Box<dyn Speaker> { Box::new(UpnpSpeaker::new(p)) };
    let open = |p: Player| -> Arc<dyn Speaker> { if demo { demo::shared_speaker() } else { Arc::new(UpnpSpeaker::new(p)) } };
    let around = Around { ours: &ours, rooms: &rooms, open: &open_other, now: &crate::app::recover::unix_now };
    let mut worker = worker_for(demo, net, &*store, around, &open);
    let mut live: Option<(Live, Player)> = None;
    let mut window: Option<launch::Started> = None;
    let mut last: Option<Vec<Entry>> = None;
    let mut clicks: Vec<Action> = Vec::new();
    let mut presses: Vec<(Press, Instant)> = Vec::new();
    let mut shown_last: Option<media_keys::Display> = None;
    // the icon is there at once with "looking", then the read (which may include a search of several seconds) follows
    worker.start(Instant::now(), |entries| show(&mut last, &tell, entries));
    while !stop.load(Ordering::SeqCst) {
        // the notices follow the room that is controlled now
        let room = worker.room();
        if live.as_ref().map(|(_, p)| p) != room.as_ref() {
            live = room.map(|p| (follow(&p, demo, &poke), p));
        }
        let wait = remote::next_read(worker.answering(), || match &live {
            Some((l, _)) => l.pace().every(EVERY),
            None => EVERY,
        });
        match inbox.recv_timeout(wait) {
            Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => break,
            Ok(m) => collect(m, &mut clicks, &mut presses, &mut worker),
            Err(RecvTimeoutError::Timeout) => {}
        }
        // a burst of clicks and notices is one round, and no click is lost
        while let Ok(more) = inbox.try_recv() {
            if matches!(more, Msg::Stop) {
                return;
            }
            collect(more, &mut clicks, &mut presses, &mut worker);
        }
        give_clicks(&mut clicks, Instant::now, |action, now| {
            if action == Action::OpenWindow {
                match open_window(&mut window, demo, &*store, &launch::start) {
                    Ok(true) => {}
                    Ok(false) => worker.say_window_open(now),
                    Err(e) => worker.say_failed(&e.to_string(), now),
                }
            } else {
                worker.click(&action, now);
            }
        });
        give_presses(&mut presses, Instant::now, |press| worker.key(press, Instant::now()));
        show(&mut last, &tell, worker.refresh(Instant::now()));
        if let Some(d) = worker.display().filter(|d| shown_last.as_ref() != Some(d)) {
            tell(Ev::Display(d.clone()));
            shown_last = Some(d);
        }
    }
}

/// Take in one message of a round.
fn collect(m: Msg, clicks: &mut Vec<Action>, presses: &mut Vec<(Press, Instant)>, worker: &mut Worker) {
    match m {
        Msg::Act(a) => clicks.push(a),
        Msg::Key(p, at) => presses.push((p, at)),
        Msg::KeysStatus(why) => worker.set_keys_refused(why),
        Msg::Poke | Msg::Stop => {}
    }
}

/// Hand on the waiting clicks in the order they came. `clock` is read for each click just before it is handed on: the one before it
/// may have taken long, and what a click says stays for a while from its own time.
fn give_clicks(clicks: &mut Vec<Action>, mut clock: impl FnMut() -> Instant, mut give: impl FnMut(Action, Instant)) {
    for action in clicks.drain(..) {
        give(action, clock());
    }
}

/// The worker for the icon. The demo has one made-up room: nothing to pause everywhere, and nothing that may look for other speakers.
fn worker_for<'a>(demo: bool, net: &'a dyn Network, store: &'a dyn Store, around: Around<'a>, open: &'a dyn Fn(Player) -> Arc<dyn Speaker>) -> Worker<'a> {
    let worker = Worker::new(net, store, around, open);
    if demo { worker.without_everywhere() } else { worker }
}

/// How long after the press a media key still does something. A speaker that does not answer keeps the icon busy for seconds;
/// the presses that wait meanwhile are dropped, so the music does not start or skip long after somebody gave up pressing.
const KEY_LASTS: Duration = Duration::from_secs(3);

fn still_meant(pressed: Instant, now: Instant) -> bool {
    now.saturating_duration_since(pressed) <= KEY_LASTS
}

/// Hand on the waiting presses in the order they came, each one only if it is still meant. `clock` is read for each press just before
/// it is handed on, so a press that waited for the one before it (a speaker that doesn't answer) is dropped when it is too old by then.
/// A press that is dropped is dropped without a word: it is older than `KEY_LASTS`.
fn give_presses(presses: &mut Vec<(Press, Instant)>, mut clock: impl FnMut() -> Instant, mut give: impl FnMut(Press)) {
    for (press, at) in presses.drain(..) {
        if still_meant(at, clock()) {
            give(press);
        }
    }
}

/// How often the settings folder is looked at for the media keys switch. A change from the window or the command line is picked up
/// within this long, with no restart.
const KEYS_LOOK: Duration = Duration::from_millis(500);

/// Tell the main thread when the media keys switch changes, and once at the start. Ends with the icon.
fn watch_keys(store: &dyn Store, tell: &Tell, stop: &AtomicBool) {
    let mut last = None;
    while !stop.load(Ordering::SeqCst) {
        let now = store.load_media_keys();
        if last != Some(now) {
            last = Some(now);
            tell(Ev::Keys(now));
        }
        std::thread::sleep(KEYS_LOOK);
    }
}

/// Send a menu to the icon unless it is the one it has.
fn show(last: &mut Option<Vec<Entry>>, tell: &Tell, entries: Vec<Entry>) {
    if last.as_ref() != Some(&entries) {
        tell(Ev::Entries(entries.clone()));
        *last = Some(entries);
    }
}

/// Subscribe to the room's notices. The icon reads again at once when one comes.
fn follow(room: &Player, demo: bool, poke: &Sender<Msg>) -> Live {
    let events: Arc<dyn Events> = if demo { Arc::new(demo::DemoEvents) } else { Arc::new(UpnpEvents::new(&room.address)) };
    let live = Live::start(events);
    let (tx, rx) = channel::<()>();
    live.wake_on(tx);
    let poke = poke.clone();
    std::thread::spawn(move || {
        while rx.recv().is_ok() {
            if poke.send(Msg::Poke).is_err() {
                break;
            }
        }
    });
    live
}

/// Start the window, unless one is open.
/// True when one is open already (the one this icon started, or any that holds the window's lock): nothing is started then.
fn open_window(started: &mut Option<launch::Started>, demo: bool, store: &dyn Store, start: &dyn Fn(&[&str]) -> R<launch::Started>) -> R<bool> {
    if started.as_ref().is_some_and(|w| w.running()) || remote::window_open(store) {
        return Ok(false);
    }
    let args: &[&str] = if demo { &["--demo", "window"] } else { &["window"] };
    match start(args) {
        Ok(window) => {
            *started = Some(window);
            Ok(true)
        }
        Err(e) => Err(msg!("tray-window-failed", why = e.to_string(), command = "sonostune window").into()),
    }
}

/// The icon: the app icon's five bars, drawn here so there is no file to ship. On the Mac it is black and see-through, which the
/// menu bar recolours for light and dark; elsewhere it is one mid blue that reads on both.
fn picture() -> R<Icon> {
    const SIZE: u32 = 36;
    // (left edge, half the height) of each bar, around the middle line
    let bars = [(1, 5), (8, 9), (15, 13), (22, 7), (29, 3)];
    let colour: [u8; 3] = if cfg!(target_os = "macos") { [0, 0, 0] } else { [0x2B, 0x9C, 0xCB] };
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let on = bars.iter().any(|&(left, half)| x >= left && x < left + 4 && y + half >= SIZE / 2 && y < SIZE / 2 + half);
            rgba.extend([colour[0], colour[1], colour[2], if on { 255 } else { 0 }]);
        }
    }
    Icon::from_rgba(rgba, SIZE, SIZE).map_err(|e| msg!("tray-cant-show", why = e.to_string(), command = remote::RUN).into())
}

/// One line of the menu as it goes to the tray library: its text is already escaped.
#[derive(Debug, PartialEq, Eq)]
enum Plan {
    Item { id: String, text: String, enabled: bool },
    Sub { text: String, items: Vec<Plan> },
    Check { id: String, text: String, on: bool },
    Rule,
}

/// A text for the tray library. It reads a single `&` as the mark for a keyboard letter (it drops it and underlines or marks the
/// next letter), and `&&` as a real `&`. A title like "Simon & Garfunkel" must come out as it is.
fn escape(text: &str) -> String {
    text.replace('&', "&&")
}

/// The menu, ready for the library: every text escaped, and an id for each line. The id of a line with an action says what it does
/// (`Action::key`), so a click on a menu that was open while newer ones were set still does what it said. A line with no action gets
/// an id of its own that no action reads.
fn plan(entries: &[Entry], next: &mut usize) -> Vec<Plan> {
    entries
        .iter()
        .map(|e| match e {
            Entry::Rule => Plan::Rule,
            Entry::Item { text, action } => {
                *next += 1;
                let id = match action {
                    Some(a) => a.key(),
                    None => format!("-{next}"),
                };
                Plan::Item { id, text: escape(text), enabled: action.is_some() }
            }
            Entry::Sub { text, items } => Plan::Sub { text: escape(text), items: plan(items, next) },
            Entry::Check { text, on, action } => Plan::Check { id: action.key(), text: escape(text), on: *on },
        })
        .collect()
}

/// The library's menu for a plan.
fn build(lines: &[Plan]) -> R<Menu> {
    let menu = Menu::new();
    for item in items(lines)? {
        menu.append(&*item).map_err(|e| e.to_string())?;
    }
    Ok(menu)
}

fn items(lines: &[Plan]) -> R<Vec<Box<dyn IsMenuItem>>> {
    let mut out: Vec<Box<dyn IsMenuItem>> = Vec::new();
    for line in lines {
        match line {
            Plan::Rule => out.push(Box::new(PredefinedMenuItem::separator())),
            Plan::Item { id, text, enabled } => out.push(Box::new(MenuItem::with_id(id.as_str(), text, *enabled, None))),
            Plan::Check { id, text, on } => out.push(Box::new(CheckMenuItem::with_id(id.as_str(), text, true, *on, None))),
            Plan::Sub { text, items: inner } => {
                let sub = Submenu::new(text, true);
                for child in items(inner)? {
                    sub.append(&*child).map_err(|e| e.to_string())?;
                }
                out.push(Box::new(sub));
            }
        }
    }
    Ok(out)
}

/// Menus that were replaced, kept alive for a while. A menu that is open on the screen when a new one is set must not be destroyed
/// under the person's mouse: on Windows the library destroys a menu's native handle when the last copy of it goes, and the open
/// menu uses that handle. Nothing says when a menu closes, so a replaced one is let go of after `HOLD`.
struct Retired<T> {
    kept: Vec<(Instant, T)>,
}

/// How long a replaced menu is kept: far longer than anyone keeps a menu open.
const HOLD: Duration = Duration::from_secs(300);

impl<T> Retired<T> {
    fn new() -> Retired<T> {
        Retired { kept: Vec::new() }
    }

    /// Keep `menu`, and let go of those kept for `HOLD` or more.
    fn keep(&mut self, menu: T, now: Instant) {
        self.kept.retain(|(at, _)| now.saturating_duration_since(*at) < HOLD);
        self.kept.push((now, menu));
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.kept.len()
    }
}

/// What puts the menu on the screen: the tray library, or a stand-in in a test.
trait Drawer {
    /// Show a menu. True when this call made the icon: it shows from now on.
    fn draw(&mut self, entries: &[Entry]) -> R<bool>;
    /// The handle of the icon's own window, once there is one. Windows needs it for the media keys.
    fn window(&self) -> Option<isize> {
        None
    }
}

/// The tray library's icon, with the menus it replaced.
struct Library {
    tray: Option<TrayIcon>,
    retired: Retired<Menu>,
}

impl Drawer for Library {
    #[cfg(windows)]
    fn window(&self) -> Option<isize> {
        self.tray.as_ref().map(|t| t.window_handle() as isize)
    }

    fn draw(&mut self, entries: &[Entry]) -> R<bool> {
        let menu = build(&plan(entries, &mut 0))?;
        match &self.tray {
            Some(t) => {
                // the library lets go of its copy of the old menu; ours keeps it alive
                t.set_menu(Some(Box::new(menu.clone())));
                self.retired.keep(menu, Instant::now());
                Ok(false)
            }
            None => {
                let builder = TrayIconBuilder::new().with_menu(Box::new(menu.clone())).with_tooltip("sonostune");
                #[cfg(target_os = "macos")]
                let builder = builder.with_icon_templated(picture()?);
                #[cfg(not(target_os = "macos"))]
                let builder = builder.with_icon(picture()?);
                self.tray = Some(builder.build().map_err(|e| msg!("tray-cant-show", why = e.to_string(), command = remote::RUN))?);
                self.retired.keep(menu, Instant::now());
                Ok(true)
            }
        }
    }
}

/// The icon and what its menu items do.
struct Face {
    drawer: Box<dyn Drawer>,
    to_worker: Sender<Msg>,
    store: Arc<dyn Store>,
    /// Held once the icon shows, for as long as it does: the window that started the icon looks at it.
    _shown: Option<Box<dyn Send>>,
    /// The keyboard's media keys: the system's "now playing" place, taken only while they are switched on.
    keys: Keys,
    /// Are the keys switched on? They are taken once the icon shows (Windows needs the icon's window for them).
    want_keys: bool,
    made: bool,
    /// What the worker was last told about the keys (it starts out knowing there is no refusal), so it is told again only when it changes.
    told: Option<Option<String>>,
}

impl Face {
    fn new(to_worker: Sender<Msg>, store: Arc<dyn Store>) -> Face {
        let keys = Keys::new(Box::new(now_playing::System::default()), Arc::new({
            let to_worker = to_worker.clone();
            move |p| {
                let _ = to_worker.send(Msg::Key(p, Instant::now()));
            }
        }));
        Face::with(Box::new(Library { tray: None, retired: Retired::new() }), keys, to_worker, store)
    }

    fn with(drawer: Box<dyn Drawer>, keys: Keys, to_worker: Sender<Msg>, store: Arc<dyn Store>) -> Face {
        Face { drawer, to_worker, store, _shown: None, keys, want_keys: false, made: false, told: Some(None) }
    }

    /// Take or give back the media keys to match the switch, and tell the worker when the answer changed (the menu says why not).
    fn apply_keys(&mut self) {
        if !self.made {
            return;
        }
        let window = self.drawer.window();
        self.keys.set(self.want_keys, window);
        self.tell_keys();
    }

    /// Tell the worker how the keys stand, when that changed. A place that was lost while showing turns up here too.
    fn tell_keys(&mut self) {
        let said = match self.keys.status() {
            Status::Refused(why) => Some(why.clone()),
            _ => None,
        };
        if self.told.as_ref() != Some(&said) {
            self.told = Some(said.clone());
            let _ = self.to_worker.send(Msg::KeysStatus(said));
        }
    }

    /// Show a menu: the first one makes the icon.
    fn show(&mut self, entries: &[Entry]) -> R<()> {
        if self.drawer.draw(entries)? {
            // only now does the icon show: the window that started it is told
            self._shown = remote::hold_shown(&*self.store);
            self.made = true;
            self.apply_keys();
        }
        Ok(())
    }

    /// Handle one message. True when the icon is to close.
    fn on(&mut self, ev: Ev) -> R<bool> {
        match ev {
            Ev::Quit => return Ok(true),
            #[cfg(target_os = "macos")]
            Ev::Reopen => {
                let _ = self.to_worker.send(Msg::Act(Action::OpenWindow));
            }
            Ev::Entries(entries) => self.show(&entries)?,
            Ev::Keys(want) => {
                self.want_keys = want;
                self.apply_keys();
            }
            Ev::Display(d) => {
                self.keys.show(d);
                self.tell_keys();
            }
            Ev::Menu(click) => match Action::from_key(click.id().as_ref()) {
                Some(Action::Quit) => return Ok(true),
                Some(a) => {
                    let _ = self.to_worker.send(Msg::Act(a));
                }
                None => {}
            },
        }
        Ok(false)
    }
}

/// Say the icon was asked to close from Ctrl-C too.
fn on_ctrl_c(tell: &Tell) {
    let tell = tell.clone();
    // a second Ctrl-C while closing must not be an error: the handler can be set once
    if ctrlc::set_handler(move || tell(Ev::Quit)).is_err() {
        // the icon still closes from its menu
    }
}

/// Mac: this program is the app as far as the system knows (its file is inside sonostune.app), so opening sonostune from the Dock
/// or Finder while only the icon runs would find "the app" running, and only bring it to the front, with no window. The system
/// tells a running app with `applicationShouldHandleReopen:hasVisibleWindows:`; winit's delegate has no such method, so it is
/// added to it here, and it opens the window.
#[cfg(target_os = "macos")]
mod reopen {
    use std::sync::OnceLock;

    use objc2::ffi::class_addMethod;
    use objc2::runtime::{AnyClass, AnyObject, Bool, Sel};
    use objc2::{class, msg_send, sel, Encode};

    static ON_REOPEN: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

    extern "C" fn should_handle_reopen(_this: &AnyObject, _sel: Sel, _app: *mut AnyObject, _visible: Bool) -> Bool {
        if let Some(f) = ON_REOPEN.get() {
            f();
        }
        // no more to do: the window (or the one that is open) is the answer
        Bool::NO
    }

    /// Call `f` (on the main thread) when the app is asked to open. Call it after the event loop exists, as its delegate must be set.
    pub fn on_reopen(f: impl Fn() + Send + Sync + 'static) {
        if ON_REOPEN.set(Box::new(f)).is_err() {
            return;
        }
        // SAFETY: plain Objective-C calls on the main thread with the types the methods have; the method added has the signature
        // `BOOL applicationShouldHandleReopen:(NSApplication *) hasVisibleWindows:(BOOL)`.
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            if app.is_null() {
                return;
            }
            let delegate: *mut AnyObject = msg_send![app, delegate];
            if delegate.is_null() {
                return;
            }
            let class: &AnyClass = (*delegate).class();
            let types = format!("{}@:@{}\0", Bool::ENCODING, Bool::ENCODING);
            let imp: unsafe extern "C" fn() = std::mem::transmute(should_handle_reopen as extern "C" fn(&AnyObject, Sel, *mut AnyObject, Bool) -> Bool);
            let added = class_addMethod(class as *const AnyClass as *mut _, sel!(applicationShouldHandleReopen:hasVisibleWindows:).as_ptr() as *const _, Some(imp), types.as_ptr().cast());
            if !Bool::from_raw(added).as_bool() {
                eprintln!("{}", crate::i18n::msg!("tray-reopen-failed"));
            }
        }
    }
}

/// Is there something on this desktop that shows tray icons? Only Linux can lack one (GNOME without its extension).
#[cfg(target_os = "linux")]
fn desktop_shows_tray() -> bool {
    // busctl says an error when nothing owns the name; a computer without busctl says nothing and the icon is tried anyway
    std::process::Command::new("busctl")
        .args(["--user", "status", "org.kde.StatusNotifierWatcher"])
        .stdin(std::process::Stdio::null())
        .output()
        .map(|o| o.status.success())
        .unwrap_or(true)
}

#[cfg(not(target_os = "linux"))]
fn desktop_shows_tray() -> bool {
    true
}

/// Linux: no event loop. The main thread waits for what the other threads send.
#[cfg(target_os = "linux")]
fn run_loop(store: Arc<dyn Store>, to_worker: Sender<Msg>, start: impl FnOnce(Tell, Sender<Msg>)) -> R<()> {
    let (tx, rx) = channel::<Ev>();
    let tell: Tell = {
        let tx = std::sync::Mutex::new(tx);
        Arc::new(move |ev| {
            let _ = tx.lock().map(|t| t.send(ev));
        })
    };
    let click = tell.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |e| click(Ev::Menu(e)))));
    on_ctrl_c(&tell);
    let mut face = Face::new(to_worker.clone(), store);
    start(tell, to_worker);
    let outcome = loop {
        match rx.recv() {
            Ok(ev) => match face.on(ev) {
                Ok(false) => {}
                Ok(true) => break Ok(()),
                Err(e) => break Err(e),
            },
            Err(_) => break Ok(()),
        }
    };
    drop(face);
    outcome
}

/// Mac and Windows: winit's event loop on the main thread. The icon is made inside it, as both systems want.
#[cfg(not(target_os = "linux"))]
fn run_loop(store: Arc<dyn Store>, to_worker: Sender<Msg>, start: impl FnOnce(Tell, Sender<Msg>)) -> R<()> {
    use winit::application::ApplicationHandler;
    use winit::event::{StartCause, WindowEvent};
    use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
    use winit::window::WindowId;
    #[cfg(target_os = "macos")]
    use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};

    struct App {
        face: Face,
        error: Option<Box<dyn std::error::Error + Send + Sync>>,
    }

    impl ApplicationHandler<Ev> for App {
        fn resumed(&mut self, _: &ActiveEventLoop) {}
        fn new_events(&mut self, _: &ActiveEventLoop, _: StartCause) {}
        fn user_event(&mut self, el: &ActiveEventLoop, ev: Ev) {
            match self.face.on(ev) {
                Ok(false) => {}
                Ok(true) => el.exit(),
                Err(e) => {
                    self.error = Some(e);
                    el.exit();
                }
            }
        }
        fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
    }

    let mut builder = EventLoop::<Ev>::with_user_event();
    // a menu bar icon only: no Dock icon, no menu of its own, and it never takes the front from another program
    #[cfg(target_os = "macos")]
    builder.with_activation_policy(ActivationPolicy::Accessory).with_activate_ignoring_other_apps(false).with_default_menu(false);
    let event_loop = builder.build().map_err(|e| msg!("tray-cant-show", why = e.to_string(), command = remote::RUN))?;
    // nothing to do until a message comes
    event_loop.set_control_flow(ControlFlow::Wait);
    let proxy = event_loop.create_proxy();
    let tell: Tell = Arc::new(move |ev| {
        let _ = proxy.send_event(ev);
    });
    let click = tell.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |e| click(Ev::Menu(e)))));
    on_ctrl_c(&tell);
    #[cfg(target_os = "macos")]
    {
        let reopen = tell.clone();
        reopen::on_reopen(move || reopen(Ev::Reopen));
    }
    start(tell, to_worker.clone());
    let mut app = App { face: Face::new(to_worker, store), error: None };
    event_loop.run_app(&mut app).map_err(|e| msg!("tray-cant-show", why = e.to_string(), command = remote::RUN))?;
    // the icon goes before the process ends, or the Mac keeps a gap in the menu bar for a moment
    drop(app.face);
    match app.error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::MemStore;
    use tray_icon::menu::MenuId;
    use crate::app::ports::QueueSpeaker;

    #[test]
    fn a_media_key_that_waited_too_long_for_a_speaker_does_nothing() {
        let pressed = Instant::now();
        assert!(still_meant(pressed, pressed));
        assert!(still_meant(pressed, pressed + KEY_LASTS));
        assert!(!still_meant(pressed, pressed + KEY_LASTS + Duration::from_millis(1)));
        // a clock that reads a moment earlier is no reason to drop a key
        assert!(still_meant(pressed + Duration::from_millis(5), pressed));
    }

    #[test]
    fn only_the_presses_that_are_still_meant_reach_the_worker_in_order() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let now = at(10_000);
        let mut waiting = vec![
            (Press::Next, now - Duration::from_secs(4)),
            (Press::Play, now - Duration::from_secs(1)),
            (Press::Pause, now - KEY_LASTS),
            (Press::Previous, now - KEY_LASTS - Duration::from_millis(1)),
            (Press::Stop, now),
        ];
        let mut given = Vec::new();
        give_presses(&mut waiting, || now, |p| given.push(p));
        assert_eq!(given, [Press::Play, Press::Pause, Press::Stop]);
        assert!(waiting.is_empty(), "every press is taken, dropped or not");
        assert_eq!(KEY_LASTS, Duration::from_secs(3));
    }

    #[test]
    fn the_clock_is_read_again_for_each_press_so_a_slow_one_costs_the_ones_behind_it() {
        let t0 = Instant::now();
        let mut waiting = vec![(Press::Play, t0), (Press::Next, t0 + Duration::from_secs(1))];
        // the first is fine, and handing it on takes 4 seconds: by the time the second is looked at it is too old
        let now = std::cell::Cell::new(t0 + Duration::from_secs(1));
        let mut given = Vec::new();
        give_presses(&mut waiting, || now.get(), |p| {
            given.push(p);
            now.set(now.get() + Duration::from_secs(4));
        });
        assert_eq!(given, [Press::Play]);
    }

    #[test]
    fn each_click_gets_the_time_it_is_handed_on_and_not_the_time_of_the_first() {
        let t0 = Instant::now();
        let now = std::cell::Cell::new(t0);
        let mut waiting = vec![Action::PauseAll, Action::PauseAll, Action::Louder];
        let mut given = Vec::new();
        give_clicks(&mut waiting, || now.get(), |a, at| {
            given.push((a, at));
            now.set(now.get() + Duration::from_secs(30));
        });
        assert_eq!(given, [(Action::PauseAll, t0), (Action::PauseAll, t0 + Duration::from_secs(30)), (Action::Louder, t0 + Duration::from_secs(60))]);
        assert!(waiting.is_empty());
    }

    #[test]
    fn the_icons_worker_offers_pause_everywhere_and_the_demos_does_not() {
        struct Two;
        impl Network for Two {
            fn find(&self) -> R<Vec<Player>> {
                Ok(["A", "B"].iter().map(|u| Player { address: "192.0.2.1".into(), uuid: u.to_string(), room: u.to_string() }).collect())
            }
            fn resolve(&self, _: &str) -> R<Player> {
                Err("no speaker".into())
            }
        }
        for demo in [false, true] {
            let store = MemStore::default();
            let (ours, rooms) = (|_: &dyn Speaker| None, Vec::new);
            let open_other = |_: Player| -> Box<dyn Speaker> { panic!("no room is opened to make a menu") };
            let open = |_: Player| -> Arc<dyn Speaker> { panic!("two rooms and none picked: nothing to open") };
            let around = Around { ours: &ours, rooms: &rooms, open: &open_other, now: &|| 1_000_000 };
            let menu = worker_for(demo, &Two, &store, around, &open).refresh(Instant::now());
            let offered = menu.iter().any(|e| matches!(e, Entry::Item { action: Some(Action::PauseAll), .. }));
            assert_eq!(offered, !demo, "demo: {demo}, {menu:?}");
        }
    }

    /// The loop itself, not only its helper: a press that waited too long is dropped on its way to the speaker, and the one behind it
    /// still goes (it is the sign that the round was done). Runs on the made-up room; nothing leaves this computer.
    #[test]
    fn the_worker_loop_drops_a_media_key_that_waited_too_long() {
        // the made-up speaker is one for the whole process, so this runs in a copy of the test program: no other test touches it there
        const CHILD: &str = "SONOSTUNE_TRAY_TEST_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let name = format!("{}::the_worker_loop_drops_a_media_key_that_waited_too_long", module_path!().split_once("::").unwrap().1);
            let out = std::process::Command::new(std::env::current_exe().unwrap()).args([name.as_str(), "--exact", "--nocapture"]).env(CHILD, "1").env("SONOSTUNE_NO_NETWORK", "1").output().unwrap();
            let said = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success() && said.contains("1 passed"), "{said}");
            return;
        }
        let sp = demo::shared_speaker();
        sp.play().unwrap();
        let before = sp.current_track().unwrap();
        let (tx, inbox) = channel::<Msg>();
        let (poke, _poked) = channel::<Msg>();
        let stop = Arc::new(AtomicBool::new(false));
        let tell: Tell = Arc::new(|_| {});
        let store: Arc<dyn Store> = Arc::new(MemStore::default());
        let handle = { let stop = stop.clone(); std::thread::spawn(move || work(true, store, tell, inbox, poke, stop)) };
        // the room is found first; the keys wait in the inbox until the loop looks
        std::thread::sleep(Duration::from_millis(300));
        let old = Instant::now().checked_sub(KEY_LASTS + Duration::from_secs(5)).unwrap();
        tx.send(Msg::Key(Press::Pause, old)).unwrap();
        // a slow machine may take longer than a press lasts, so the fresh press is given again until it lands
        let until = Instant::now() + Duration::from_secs(20);
        let mut moved = false;
        while !moved && Instant::now() < until {
            tx.send(Msg::Key(Press::Next, Instant::now())).unwrap();
            let look = Instant::now() + Duration::from_secs(1);
            while !moved && Instant::now() < look {
                std::thread::sleep(Duration::from_millis(20));
                moved = sp.current_track().unwrap() != before;
            }
        }
        stop.store(true, Ordering::SeqCst);
        let _ = tx.send(Msg::Stop);
        handle.join().unwrap();
        assert!(moved, "the fresh press went through");
        assert_eq!(sp.now_playing().unwrap().state, crate::domain::now::Play::Playing, "the old pause was dropped");
    }

    /// Keys whose place does nothing at all.
    fn still_keys() -> Keys {
        struct Still;
        impl media_keys::Place for Still {
            fn take(&mut self, _: Box<dyn Fn(Press) + Send>, _: Option<isize>) -> Result<(), String> {
                Ok(())
            }
            fn show(&mut self, _: &media_keys::Display) -> Result<(), media_keys::ShowFailed> {
                Ok(())
            }
            fn give_back(&mut self) {}
        }
        Keys::new(Box::new(Still), Arc::new(|_| {}))
    }

    fn face() -> (Face, Receiver<Msg>) {
        let (to_worker, inbox) = channel();
        (Face::new(to_worker, Arc::new(MemStore::default())), inbox)
    }

    fn click(key: &str) -> Ev {
        Ev::Menu(MenuEvent { id: MenuId::new(key) })
    }

    #[test]
    fn quit_in_the_menu_closes_the_icon_and_the_other_lines_go_to_the_worker() {
        let (mut face, inbox) = face();
        assert!(face.on(click(&Action::Quit.key())).unwrap(), "Quit closes the icon");
        assert!(inbox.try_recv().is_err(), "and tells the worker nothing");
        assert!(!face.on(click(&Action::Louder.key())).unwrap());
        assert!(matches!(inbox.try_recv(), Ok(Msg::Act(Action::Louder))));
        assert!(!face.on(click("-3")).unwrap(), "a dimmed line does nothing");
        assert!(inbox.try_recv().is_err());
        assert!(face.on(Ev::Quit).unwrap(), "Ctrl-C closes it too");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn opening_the_app_from_the_dock_asks_the_worker_for_the_window() {
        let (mut face, inbox) = face();
        assert!(!face.on(Ev::Reopen).unwrap());
        assert!(matches!(inbox.try_recv(), Ok(Msg::Act(Action::OpenWindow))));
    }

    #[test]
    fn a_replaced_menu_is_kept_for_a_while_and_then_let_go() {
        let t0 = Instant::now();
        let mut r = Retired::new();
        r.keep(1, t0);
        r.keep(2, t0 + Duration::from_secs(60));
        assert_eq!(r.len(), 2, "the menu that may still be open is kept");
        r.keep(3, t0 + HOLD + Duration::from_secs(1));
        assert_eq!(r.len(), 2, "the first is let go, the others are kept");
        r.keep(4, t0 + HOLD * 3);
        assert_eq!(r.len(), 1, "only the newest is left once the rest are old");
    }

    fn item(text: &str, action: Option<Action>) -> Entry {
        Entry::Item { text: text.into(), action }
    }

    #[test]
    fn an_ampersand_is_doubled_so_the_library_shows_it() {
        assert_eq!(escape("Simon & Garfunkel"), "Simon && Garfunkel");
        assert_eq!(escape("A && B"), "A &&&& B");
        assert_eq!(escape("no marks"), "no marks");
        assert_eq!(escape("&"), "&&");
    }

    #[test]
    fn every_text_of_the_menu_is_escaped_rooms_profiles_titles_notes_and_submenus() {
        let entries = vec![
            item("Rock & Roll", None),
            item("Room & Board", Some(Action::Room("RINCON_A".into()))),
            Entry::Sub { text: "Profiles & more".into(), items: vec![item("Late & quiet", Some(Action::Profile("Late & quiet".into())))] },
            Entry::Rule,
            item("That didn't work: R&D", None),
            Entry::Check { text: "Keys & more".into(), on: true, action: Action::Keys(false) },
        ];
        let lines = plan(&entries, &mut 0);
        let mut seen = Vec::new();
        fn walk(lines: &[Plan], seen: &mut Vec<String>) {
            for l in lines {
                match l {
                    Plan::Item { text, .. } | Plan::Check { text, .. } => seen.push(text.clone()),
                    Plan::Sub { text, items } => {
                        seen.push(text.clone());
                        walk(items, seen);
                    }
                    Plan::Rule => {}
                }
            }
        }
        walk(&lines, &mut seen);
        assert_eq!(seen, ["Rock && Roll", "Room && Board", "Profiles && more", "Late && quiet", "That didn't work: R&&D", "Keys && more"]);
    }

    fn ids(lines: &[Plan], out: &mut Vec<(String, bool)>) {
        for l in lines {
            match l {
                Plan::Item { id, enabled, .. } => out.push((id.clone(), *enabled)),
                Plan::Check { id, .. } => out.push((id.clone(), true)),
                Plan::Sub { items, .. } => ids(items, out),
                Plan::Rule => {}
            }
        }
    }

    #[test]
    fn the_lines_for_every_room_and_what_a_report_names_go_to_the_library_escaped_and_with_their_ids() {
        use crate::app::tray::{menu_with, EverywhereLines, KeysLine, Note, View};
        let rooms = vec![Player { address: "192.0.2.1".into(), uuid: "A".into(), room: "Simon & Co".into() }, Player { address: "192.0.2.2".into(), uuid: "B".into(), room: "Den".into() }];
        let m = menu_with(&View::Pick(rooms), Some(&Note::Report("Paused Simon & Co.\nCouldn't reach Den.".into())), &KeysLine::default(), &EverywhereLines { allowed: true, resume: true });
        let lines = plan(&m, &mut 0);
        assert!(matches!(&lines[0], Plan::Item { text, enabled: false, .. } if text == "Paused Simon && Co."), "{:?}", lines[0]);
        let mut ids = Vec::new();
        super::tests::ids(&lines, &mut ids);
        assert!(ids.contains(&("pause-all".to_string(), true)) && ids.contains(&("resume-all".to_string(), true)), "{ids:?}");
        assert!(matches!(Action::from_key("pause-all"), Some(Action::PauseAll)) && matches!(Action::from_key("resume-all"), Some(Action::ResumeAll)));
    }

    #[test]
    fn a_click_on_a_menu_that_is_three_menus_old_still_does_what_it_said() {
        let odd = "Late: film & quiet  night";
        let old = vec![item("Quit", Some(Action::Quit)), Entry::Sub { text: "Profiles".into(), items: vec![item(odd, Some(Action::Profile(odd.into())))] }, item("Kitchen", Some(Action::Room("RINCON_B".into())))];
        let mut old_ids = Vec::new();
        ids(&plan(&old, &mut 0), &mut old_ids);
        // three newer menus come and go with other lines in other places
        for n in 0..3 {
            let newer = vec![item(&format!("Song {n}"), None), item("Louder", Some(Action::Louder)), Entry::Rule, item("Quit", Some(Action::Quit))];
            ids(&plan(&newer, &mut 0), &mut Vec::new());
        }
        let said: Vec<Option<Action>> = old_ids.iter().map(|(id, _)| Action::from_key(id)).collect();
        assert_eq!(said, [Some(Action::Quit), Some(Action::Profile(odd.into())), Some(Action::Room("RINCON_B".into()))]);
    }

    #[test]
    fn ids_are_unique_in_a_menu_and_a_dimmed_line_has_no_action() {
        let entries = vec![item("Looking", None), item("Song", None), item("Louder", Some(Action::Louder)), item("Quit", Some(Action::Quit))];
        let mut got = Vec::new();
        ids(&plan(&entries, &mut 0), &mut got);
        let mut names: Vec<&String> = got.iter().map(|(i, _)| i).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), got.len());
        for (id, enabled) in &got {
            assert_eq!(Action::from_key(id).is_some(), *enabled, "{id}");
        }
    }

    /// A stand-in for the library: it makes the icon on the first menu, and keeps every menu it was given.
    struct Fake {
        shown: Arc<Mutex<Vec<usize>>>,
        made: bool,
        fail: bool,
    }

    impl Drawer for Fake {
        fn draw(&mut self, entries: &[Entry]) -> R<bool> {
            if self.fail {
                return Err("no display".into());
            }
            self.shown.lock().unwrap().push(entries.len());
            Ok(!std::mem::replace(&mut self.made, true))
        }
    }

    fn face_with(store: Arc<MemStore>, fail: bool) -> (Face, Arc<Mutex<Vec<usize>>>) {
        let (to_worker, _inbox) = channel();
        let shown = Arc::new(Mutex::new(Vec::new()));
        (Face::with(Box::new(Fake { shown: shown.clone(), made: false, fail }), still_keys(), to_worker, store), shown)
    }

    #[test]
    fn the_icon_says_it_shows_only_once_it_does_and_for_as_long_as_it_does() {
        let store = Arc::new(MemStore::default());
        let (mut face, shown) = face_with(store.clone(), false);
        assert!(!remote::shown(&*store), "nothing shows before the first menu");
        face.show(&[Entry::Rule]).unwrap();
        assert!(remote::shown(&*store), "the first menu makes the icon, and the window is told");
        face.show(&[Entry::Rule, Entry::Rule]).unwrap();
        assert!(remote::shown(&*store));
        assert_eq!(*shown.lock().unwrap(), [1, 2]);
        drop(face);
        assert!(!remote::shown(&*store), "it goes with the icon");
    }

    #[test]
    fn an_icon_that_could_not_be_made_does_not_say_it_shows() {
        let store = Arc::new(MemStore::default());
        let (mut face, _) = face_with(store.clone(), true);
        assert!(face.show(&[Entry::Rule]).is_err());
        assert!(!remote::shown(&*store));
    }

    fn starting(seen: &Mutex<Vec<String>>, running: bool) -> impl Fn(&[&str]) -> R<launch::Started> + '_ {
        move |args: &[&str]| {
            seen.lock().unwrap().push(args.join(" "));
            Ok(launch::Started::pretend(running))
        }
    }

    #[test]
    fn the_window_is_started_only_when_none_is_open_and_the_lock_is_what_says_so() {
        let store = MemStore::default();
        let seen = Mutex::new(Vec::new());
        let mut mine = None;
        // a window of another program holds its lock: nothing is started
        store.foreign.lock().unwrap().push(remote::WINDOW_LOCK.to_string());
        assert!(!open_window(&mut mine, false, &store, &starting(&seen, true)).unwrap());
        assert!(seen.lock().unwrap().is_empty() && mine.is_none(), "{:?}", seen.lock().unwrap());
        // no window is open: it starts one, with the right words
        store.foreign.lock().unwrap().clear();
        assert!(open_window(&mut mine, false, &store, &starting(&seen, true)).unwrap());
        assert_eq!(*seen.lock().unwrap(), ["window"]);
        // the one it started runs: no second one, even before that window has taken its lock
        assert!(!open_window(&mut mine, false, &store, &starting(&seen, true)).unwrap());
        assert_eq!(seen.lock().unwrap().len(), 1);
        // that window ended: a new one starts
        let mut ended = Some(launch::Started::pretend(false));
        assert!(open_window(&mut ended, true, &store, &starting(&seen, true)).unwrap());
        assert_eq!(seen.lock().unwrap().last().unwrap(), "--demo window");
    }

    #[test]
    fn a_window_that_cannot_start_says_why_and_what_to_type() {
        let mut mine = None;
        let no = |_: &[&str]| -> R<launch::Started> { Err("no such file".into()) };
        let e = open_window(&mut mine, false, &MemStore::default(), &no).unwrap_err().to_string();
        assert!(e.contains("no such file") && e.contains("sonostune window"), "{e}");
        assert!(mine.is_none());
    }

    const FAST: Duration = Duration::from_millis(250);

    #[test]
    fn a_running_icon_is_not_started_again_and_nothing_is_looked_at_first() {
        let store = Arc::new(MemStore::default());
        let _icon = remote::take_lock(&*store).unwrap().unwrap();
        let seen = Mutex::new(Vec::new());
        let said = remote_started_with(false, &*store, &|| panic!("a running icon needs no look at the tray"), &starting(&seen, true), FAST);
        assert_eq!(said, Ok(msg!("window-more-remote-already")));
        assert!(seen.lock().unwrap().is_empty());
    }

    #[test]
    fn a_desktop_with_no_tray_starts_nothing_and_says_so() {
        let seen = Mutex::new(Vec::new());
        let said = remote_started_with(false, &MemStore::default(), &|| false, &starting(&seen, true), FAST);
        assert_eq!(said, Err(msg!("window-more-remote-no-tray")));
        assert!(seen.lock().unwrap().is_empty(), "no program was started");
    }

    #[test]
    fn the_icon_counts_as_on_when_it_takes_its_lock_and_not_before() {
        let store = Arc::new(MemStore::default());
        let seen = Mutex::new(Vec::new());
        let later = store.clone();
        let shows = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(60));
            remote::hold_shown(&*later)
        });
        let said = remote_started_with(false, &*store, &|| true, &starting(&seen, true), Duration::from_secs(5));
        assert_eq!(said, Ok(started_said(cfg!(windows))));
        assert_eq!(*seen.lock().unwrap(), ["tray"]);
        let _lock = shows.join().unwrap();
        // a program that runs but never shows is slow, not on
        let slow = remote_started_with(false, &MemStore::default(), &|| true, &starting(&Mutex::new(Vec::new()), true), FAST);
        assert_eq!(slow, Err(msg!("window-more-remote-slow")));
        // one that ended before it showed
        let ended = remote_started_with(false, &MemStore::default(), &|| true, &starting(&Mutex::new(Vec::new()), false), FAST);
        assert_eq!(ended, Err(msg!("window-more-remote-ended", command = "sonostune tray")));
    }

    #[test]
    fn a_program_that_cannot_start_says_why_and_what_to_type() {
        let no = |_: &[&str]| -> R<launch::Started> { Err("no such file".into()) };
        let said = remote_started_with(false, &MemStore::default(), &|| true, &no, FAST).unwrap_err();
        assert!(said.contains("no such file") && said.contains("sonostune tray"), "{said}");
    }

    #[test]
    fn the_demo_starts_its_own_icon_and_has_no_lock_to_look_at() {
        let seen = Mutex::new(Vec::new());
        assert_eq!(remote_started_with(true, &MemStore::default(), &|| true, &starting(&seen, true), FAST), Ok(started_said(cfg!(windows))));
        assert_eq!(*seen.lock().unwrap(), ["--demo tray"]);
        let ended = remote_started_with(true, &MemStore::default(), &|| true, &starting(&Mutex::new(Vec::new()), false), FAST);
        assert!(ended.is_err());
    }

    #[test]
    fn only_windows_is_told_to_look_behind_the_little_arrow() {
        assert_eq!(started_said(false), msg!("window-more-remote-started"));
        assert_eq!(started_said(true), msg!("window-more-remote-started-windows"));
        assert!(started_said(true).contains("arrow") && !started_said(false).contains("arrow"));
    }

    /// A place that writes down what it was asked.
    struct Noted(Arc<Mutex<Vec<String>>>, Option<&'static str>, Option<&'static str>);

    impl media_keys::Place for Noted {
        fn take(&mut self, _: Box<dyn Fn(Press) + Send>, window: Option<isize>) -> Result<(), String> {
            self.0.lock().unwrap().push(format!("take {window:?}"));
            self.1.map_or(Ok(()), |why| Err(why.to_string()))
        }
        fn show(&mut self, d: &media_keys::Display) -> Result<(), media_keys::ShowFailed> {
            self.0.lock().unwrap().push(format!("show {}", d.title));
            self.2.map_or(Ok(()), |why| Err(media_keys::ShowFailed::Gone(why.to_string())))
        }
        fn give_back(&mut self) {
            self.0.lock().unwrap().push("give back".into());
        }
    }

    fn face_keys(refuse: Option<&'static str>) -> (Face, Arc<Mutex<Vec<String>>>, Receiver<Msg>) {
        face_keys_gone(refuse, None)
    }

    /// `gone`: the place takes the keys but every write to it says the place is gone.
    fn face_keys_gone(refuse: Option<&'static str>, gone: Option<&'static str>) -> (Face, Arc<Mutex<Vec<String>>>, Receiver<Msg>) {
        let (to_worker, inbox) = channel();
        let log = Arc::new(Mutex::new(Vec::new()));
        let shown = Arc::new(Mutex::new(Vec::new()));
        let keys = Keys::new(Box::new(Noted(log.clone(), refuse, gone)), Arc::new(|_| {}));
        (Face::with(Box::new(Fake { shown, made: false, fail: false }), keys, to_worker, Arc::new(MemStore::default())), log, inbox)
    }

    fn song() -> media_keys::Display {
        media_keys::Display { title: "Song".into(), artist: String::new(), album: String::new(), shown: media_keys::Shown::Playing }
    }

    #[test]
    fn the_keys_are_taken_once_the_icon_shows_and_not_before() {
        let (mut face, log, _) = face_keys(None);
        face.on(Ev::Keys(true)).unwrap();
        assert!(log.lock().unwrap().is_empty(), "no icon yet, so no window to take them with");
        face.on(Ev::Entries(vec![Entry::Rule])).unwrap();
        assert_eq!(*log.lock().unwrap(), ["take None"]);
    }

    #[test]
    fn switching_off_gives_the_place_back_at_once_and_closing_the_icon_gives_it_back_too() {
        let (mut face, log, _) = face_keys(None);
        face.on(Ev::Entries(vec![Entry::Rule])).unwrap();
        face.on(Ev::Keys(true)).unwrap();
        face.on(Ev::Display(song())).unwrap();
        assert_eq!(*log.lock().unwrap(), ["take None", "show Song"]);
        face.on(Ev::Keys(false)).unwrap();
        assert_eq!(log.lock().unwrap().last().unwrap(), "give back");
        face.on(Ev::Keys(true)).unwrap();
        assert!(face.on(Ev::Quit).unwrap());
        drop(face);
        assert_eq!(log.lock().unwrap().last().unwrap(), "give back", "closing the icon gives the place back");
    }

    #[test]
    fn with_the_keys_off_nothing_of_the_system_is_touched_whatever_plays() {
        let (mut face, log, _) = face_keys(None);
        face.on(Ev::Entries(vec![Entry::Rule])).unwrap();
        face.on(Ev::Display(song())).unwrap();
        face.on(Ev::Keys(false)).unwrap();
        drop(face);
        assert!(log.lock().unwrap().is_empty());
    }

    #[test]
    fn a_refusal_goes_to_the_worker_once_and_the_icon_goes_on() {
        let (mut face, _, inbox) = face_keys(Some("no session bus"));
        face.on(Ev::Entries(vec![Entry::Rule])).unwrap();
        assert!(!face.on(Ev::Keys(true)).unwrap(), "the icon stays");
        assert!(matches!(inbox.try_recv(), Ok(Msg::KeysStatus(Some(why))) if why == "no session bus"));
        face.on(Ev::Keys(true)).unwrap();
        assert!(inbox.try_recv().is_err(), "said once");
        face.on(Ev::Keys(false)).unwrap();
        assert!(matches!(inbox.try_recv(), Ok(Msg::KeysStatus(None))), "the line goes away when it is switched off");
    }

    #[test]
    fn a_place_that_is_lost_while_showing_reaches_the_worker_so_the_menu_says_why() {
        let (mut face, _, inbox) = face_keys_gone(None, Some("the place closed"));
        face.on(Ev::Entries(vec![Entry::Rule])).unwrap();
        face.on(Ev::Keys(true)).unwrap();
        assert!(inbox.try_recv().is_err(), "taken, so nothing to say yet");
        assert!(!face.on(Ev::Display(song())).unwrap(), "the icon stays");
        assert!(matches!(inbox.try_recv(), Ok(Msg::KeysStatus(Some(why))) if why == "the place closed"));
        face.on(Ev::Keys(false)).unwrap();
        assert!(matches!(inbox.try_recv(), Ok(Msg::KeysStatus(None))));
    }

    #[test]
    fn the_switch_in_the_settings_folder_reaches_the_icon_within_a_moment() {
        let store = Arc::new(MemStore::default());
        let told: Arc<Mutex<Vec<bool>>> = Arc::new(Mutex::new(Vec::new()));
        let tell: Tell = { let told = told.clone(); Arc::new(move |ev| if let Ev::Keys(on) = ev { told.lock().unwrap().push(on) }) };
        let stop = Arc::new(AtomicBool::new(false));
        let watcher = { let (store, tell, stop) = (store.clone(), tell, stop.clone()); std::thread::spawn(move || watch_keys(&*store, &tell, &stop)) };
        let wait = |want: Vec<bool>| {
            let until = Instant::now() + Duration::from_secs(5);
            while *told.lock().unwrap() != want {
                assert!(Instant::now() < until, "told {:?}, wanted {want:?}", told.lock().unwrap());
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        wait(vec![false]);
        store.save_media_keys(true).unwrap();
        wait(vec![false, true]);
        store.save_media_keys(false).unwrap();
        wait(vec![false, true, false]);
        stop.store(true, Ordering::SeqCst);
        watcher.join().unwrap();
    }

    #[test]
    fn a_check_line_goes_to_the_library_with_the_id_of_what_a_click_asks() {
        let lines = plan(&[Entry::Check { text: "Media keys".into(), on: true, action: Action::Keys(false) }], &mut 0);
        assert_eq!(lines, [Plan::Check { id: "keys:off".into(), text: "Media keys".into(), on: true }]);
        assert!(matches!(Action::from_key("keys:off"), Some(Action::Keys(false))));
    }
}
