//! `sonostune tray`: the icon in the Mac menu bar and the Windows and Linux tray. This only draws the menu that `app::tray` makes
//! and passes the clicks back. Everything that talks to a speaker runs on a thread of its own, so the menu opens while a
//! speaker is silent.
//!
//! Mac and Windows need an event loop on the main thread for the icon (winit's). Linux does not: the icon talks to the desktop's
//! StatusNotifier service on its own thread, so the main thread only waits for messages.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tray_icon::menu::{IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use crate::adapters::demo;
use crate::adapters::fileserver::LocalServer;
use crate::adapters::launch;
use crate::adapters::store::FileStore;
use crate::adapters::upnp::{UpnpEvents, UpnpNetwork, UpnpSpeaker};
use crate::app::live::Live;
use crate::app::playback::RoomsCache;
use crate::app::ports::{Events, MediaHost, Network, Speaker, Store};
use crate::app::tray::{self as remote, Action, Around, Entry, Worker};
use crate::domain::Player;
use crate::i18n::msg;
use crate::R;

/// How often the room is read while nothing tells us it changed (a notice from the speaker wakes it at once).
const EVERY: Duration = Duration::from_secs(4);
/// How often a room that does not answer is tried again.
const EVERY_WHEN_OUT: Duration = Duration::from_secs(10);

/// What the icon's main thread is told.
enum Ev {
    /// A click in the menu.
    Menu(MenuEvent),
    /// A new menu to show.
    Entries(Vec<Entry>),
    /// Close the icon (Ctrl-C, or the menu).
    Quit,
    /// The Mac was asked to open the app (the Dock, Finder, `open`): show the window.
    Reopen,
}

/// What the thread that talks to the speaker is told.
enum Msg {
    Act(Action),
    /// The speaker said something changed.
    Poke,
    Stop,
}

/// How the other threads reach the main thread, whichever loop it runs.
type Tell = Arc<dyn Fn(Ev) + Send + Sync>;

/// Start the icon and keep it until it is closed. `demo` shows a made-up speaker and sends nothing anywhere.
pub fn run(demo: bool) -> R<()> {
    let store: Arc<dyn Store> = if demo { demo::shared_store() } else { Arc::new(FileStore::open()) };
    // one icon at a time: a second start (the window's button, a login item) ends quietly
    let Some(lock) = remote::take_lock(&*store)? else {
        println!("{}", msg!("tray-already-running"));
        return Ok(());
    };
    check_desktop()?;
    let (to_worker, inbox) = channel::<Msg>();
    let stop = Arc::new(AtomicBool::new(false));
    let thread = Arc::new(Mutex::new(None));
    let start = {
        let (stop, thread) = (stop.clone(), thread.clone());
        move |tell: Tell, poke: Sender<Msg>| {
            let handle = std::thread::spawn(move || work(demo, store, tell, inbox, poke, stop));
            *thread.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle);
        }
    };
    let result = run_loop(to_worker.clone(), start);
    // the worker lets go of the speaker (its notices) before the process ends
    stop.store(true, Ordering::SeqCst);
    let _ = to_worker.send(Msg::Stop);
    if let Some(handle) = thread.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = handle.join();
    }
    drop(lock);
    result
}

/// The window's button: start the icon as a program of its own, unless one runs already (the icon refuses a second one too).
pub fn start_remote() -> Result<String, String> {
    let demo = demo::active();
    if !demo && remote::running(&FileStore::open()) {
        return Ok(msg!("window-more-remote-already"));
    }
    let args: &[&str] = if demo { &["--demo", "tray"] } else { &["tray"] };
    match launch::start(args) {
        Ok(_) => Ok(msg!("window-more-remote-started")),
        Err(e) => Err(msg!("window-more-remote-failed", why = e.to_string(), command = remote::RUN)),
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
    let around = Around { ours: &ours, rooms: &rooms, open: &open_other };
    let mut worker = Worker::new(net, &*store, around, &open);
    let mut live: Option<(Live, Player)> = None;
    let mut window: Option<launch::Started> = None;
    let mut last: Option<Vec<Entry>> = None;
    let mut clicks: Vec<Action> = Vec::new();
    // the icon is there at once with "looking", then the read (which may include a search of several seconds) follows
    worker.start(Instant::now(), |entries| show(&mut last, &tell, entries));
    while !stop.load(Ordering::SeqCst) {
        // the notices follow the room that is controlled now
        let room = worker.room();
        if live.as_ref().map(|(_, p)| p) != room.as_ref() {
            live = room.map(|p| (follow(&p, demo, &poke), p));
        }
        let wait = match (&live, worker.answering()) {
            (_, false) => EVERY_WHEN_OUT,
            (Some((l, _)), true) => l.pace().every(EVERY),
            (None, true) => EVERY,
        };
        match inbox.recv_timeout(wait) {
            Ok(Msg::Act(a)) => clicks.push(a),
            Ok(Msg::Poke) | Err(RecvTimeoutError::Timeout) => {}
            Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => break,
        }
        // a burst of clicks and notices is one round, and no click is lost
        while let Ok(more) = inbox.try_recv() {
            match more {
                Msg::Act(a) => clicks.push(a),
                Msg::Poke => {}
                Msg::Stop => return,
            }
        }
        let now = Instant::now();
        for action in clicks.drain(..) {
            if action == Action::OpenWindow {
                if let Err(e) = open_window(&mut window, demo) {
                    worker.say_failed(&e.to_string(), now);
                }
            } else {
                worker.click(&action, now);
            }
        }
        show(&mut last, &tell, worker.refresh(now));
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

/// Start the window, unless the one this icon started is still open. A window someone started in another way is not seen.
fn open_window(started: &mut Option<launch::Started>, demo: bool) -> R<()> {
    if started.as_ref().is_some_and(|w| w.running()) {
        return Ok(());
    }
    let args: &[&str] = if demo { &["--demo", "window"] } else { &["window"] };
    match launch::start(args) {
        Ok(window) => {
            *started = Some(window);
            Ok(())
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
    Rule,
}

/// A text for the tray library. It reads a single `&` as the mark for a keyboard letter (it drops it and underlines or marks the
/// next letter), and `&&` as a real `&`. A title like "Simon & Garfunkel" must come out as it is.
fn escape(text: &str) -> String {
    text.replace('&', "&&")
}

/// The menu, ready for the library: every text escaped, and an id for each line that has an action. The id starts with the number
/// of this menu, so a click on a menu that was open while a new one was set is not taken for a click on the new one.
fn plan(entries: &[Entry], generation: u64, actions: &mut HashMap<String, Action>, next: &mut usize) -> Vec<Plan> {
    entries
        .iter()
        .map(|e| match e {
            Entry::Rule => Plan::Rule,
            Entry::Item { text, action } => {
                let id = format!("{generation}.{next}");
                *next += 1;
                if let Some(a) = action {
                    actions.insert(id.clone(), a.clone());
                }
                Plan::Item { id, text: escape(text), enabled: action.is_some() }
            }
            Entry::Sub { text, items } => Plan::Sub { text: escape(text), items: plan(items, generation, actions, next) },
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

/// The icon and what its menu items do.
struct Face {
    tray: Option<TrayIcon>,
    /// What the lines of the menu in the icon do, and of the one before it: that one may still be open on the screen, and the
    /// library does not close an open menu when a new one is set.
    actions: HashMap<String, Action>,
    older: HashMap<String, Action>,
    generation: u64,
    to_worker: Sender<Msg>,
}

impl Face {
    fn new(to_worker: Sender<Msg>) -> Face {
        Face { tray: None, actions: HashMap::new(), older: HashMap::new(), generation: 0, to_worker }
    }

    /// Show a menu: the first one makes the icon.
    fn show(&mut self, entries: &[Entry]) -> R<()> {
        self.generation += 1;
        let mut actions = HashMap::new();
        let menu = build(&plan(entries, self.generation, &mut actions, &mut 0))?;
        self.older = std::mem::replace(&mut self.actions, actions);
        match &self.tray {
            Some(t) => t.set_menu(Some(Box::new(menu))),
            None => {
                let builder = TrayIconBuilder::new().with_menu(Box::new(menu)).with_tooltip("sonostune");
                #[cfg(target_os = "macos")]
                let builder = builder.with_icon_templated(picture()?);
                #[cfg(not(target_os = "macos"))]
                let builder = builder.with_icon(picture()?);
                self.tray = Some(builder.build().map_err(|e| msg!("tray-cant-show", why = e.to_string(), command = remote::RUN))?);
            }
        }
        Ok(())
    }

    /// Handle one message. True when the icon is to close.
    fn on(&mut self, ev: Ev) -> R<bool> {
        match ev {
            Ev::Quit => return Ok(true),
            Ev::Reopen => {
                let _ = self.to_worker.send(Msg::Act(Action::OpenWindow));
            }
            Ev::Entries(entries) => self.show(&entries)?,
            Ev::Menu(click) => match self.actions.get(click.id().as_ref()).or_else(|| self.older.get(click.id().as_ref())) {
                Some(Action::Quit) => return Ok(true),
                Some(a) => {
                    let _ = self.to_worker.send(Msg::Act(a.clone()));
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
            class_addMethod(class as *const AnyClass as *mut _, sel!(applicationShouldHandleReopen:hasVisibleWindows:).as_ptr() as *const _, Some(imp), types.as_ptr().cast());
        }
    }
}

/// Is there something on this desktop that shows tray icons? Only Linux can lack one (GNOME without its extension).
#[cfg(target_os = "linux")]
fn check_desktop() -> R<()> {
    // busctl says an error when nothing owns the name; a computer without busctl says nothing and the icon is tried anyway
    let missing = std::process::Command::new("busctl")
        .args(["--user", "status", "org.kde.StatusNotifierWatcher"])
        .stdin(std::process::Stdio::null())
        .output()
        .map(|o| !o.status.success())
        .unwrap_or(false);
    if missing {
        return Err(Box::new(crate::app::ports::SaidNo(msg!("tray-no-tray", command = remote::RUN))));
    }
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn check_desktop() -> R<()> {
    Ok(())
}

/// Linux: no event loop. The main thread waits for what the other threads send.
#[cfg(target_os = "linux")]
fn run_loop(to_worker: Sender<Msg>, start: impl FnOnce(Tell, Sender<Msg>)) -> R<()> {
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
    let mut face = Face::new(to_worker.clone());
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
fn run_loop(to_worker: Sender<Msg>, start: impl FnOnce(Tell, Sender<Msg>)) -> R<()> {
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
    let mut app = App { face: Face::new(to_worker), error: None };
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
        ];
        let mut actions = HashMap::new();
        let lines = plan(&entries, 1, &mut actions, &mut 0);
        let mut seen = Vec::new();
        fn walk(lines: &[Plan], seen: &mut Vec<String>) {
            for l in lines {
                match l {
                    Plan::Item { text, .. } => seen.push(text.clone()),
                    Plan::Sub { text, items } => {
                        seen.push(text.clone());
                        walk(items, seen);
                    }
                    Plan::Rule => {}
                }
            }
        }
        walk(&lines, &mut seen);
        assert_eq!(seen, ["Rock && Roll", "Room && Board", "Profiles && more", "Late && quiet", "That didn't work: R&&D"]);
        // what a click does still names the real room or profile, not the escaped text
        assert_eq!(actions.get("1.2"), Some(&Action::Profile("Late & quiet".into())));
    }

    #[test]
    fn a_line_with_no_action_is_dimmed_and_ids_differ_between_menus() {
        let entries = vec![item("Looking", None), item("Quit", Some(Action::Quit))];
        let (mut a, mut b) = (HashMap::new(), HashMap::new());
        let first = plan(&entries, 1, &mut a, &mut 0);
        let second = plan(&entries, 2, &mut b, &mut 0);
        let Plan::Item { enabled, .. } = &first[0] else { panic!() };
        assert!(!enabled);
        let (Plan::Item { id: x, .. }, Plan::Item { id: y, .. }) = (&first[1], &second[1]) else { panic!() };
        assert_ne!(x, y, "a click on an open old menu must not be taken for a click on the new one");
        assert!(a.contains_key(x) && !a.contains_key(y));
    }
}
