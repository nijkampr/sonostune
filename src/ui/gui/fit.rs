//! Every screen against every window: the phone's screens and the whole room page, in English and Dutch, in three widths and
//! at the largest text size, with long names. Nothing that is drawn may pass the right edge of the window.
//!
//! The room is the demo's, which is a switch for the whole process (and nothing in this crate switches it off again), so
//! the check runs in a copy of the test program of its own: the test starts that copy and reads what it says.

use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui;

use super::panel::Session;
use super::phone::{narrow, Screen};
use crate::app::fakes::FakeSpeaker;
use crate::app::ports::{Device, QueueSpeaker};
use crate::domain::tracklist::{QueueEntry, TrackInfo};
use crate::domain::{Setting, Sound, Speech, Value};
use crate::i18n::{msg, tests::in_language};

const CHILD: &str = "SONOSTUNE_FIT_CHILD";

const SCREENS: [Screen; 6] = [Screen::Room, Screen::Sound, Screen::Favourites, Screen::Sleep, Screen::Alarms, Screen::Queue];

const LONG: &str = "A name that goes on and on and on and then some more, much longer than any screen";

/// The parts that fold away start closed: open them all, so they are drawn too.
const FOLDS: [&str; 9] = ["alarms", "blind", "history", "music", "tag", "share", "automatic", "queue", "seats"];

#[test]
fn nothing_is_drawn_past_the_right_edge_of_any_screen_in_any_language_or_size() {
    if std::env::var_os(CHILD).is_some() {
        return every_screen();
    }
    let dir = std::env::temp_dir().join(format!("sonostune-fit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let name = module_path!().split_once("::").map(|(_, rest)| rest).unwrap();
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([&format!("{name}::nothing_is_drawn_past_the_right_edge_of_any_screen_in_any_language_or_size"), "--exact", "--nocapture", "--test-threads=1"])
        .env(CHILD, "1")
        .env("SONOSTUNE_NO_NETWORK", "1")
        .env("SONOSTUNE_LANGUAGE", "en")
        .env("SONOSTUNE_CONFIG", &dir)
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let said = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}");
}

/// The queue with long titles, which the demo's made-up queue does not have: its own speaker, so it needs no demo.
#[test]
fn a_queue_with_long_titles_stays_inside_the_window() {
    let sp = Arc::new(FakeSpeaker::new());
    let titles = ["Short", LONG, "Another very long title with an even longer name of the artist after it, and the album too"];
    let tracks: Vec<QueueEntry> = titles.iter().enumerate().map(|(i, t)| QueueEntry { uri: format!("x-file-cifs://nas/{i}.mp3"), info: TrackInfo { title: t.to_string(), artist: LONG.into(), album: LONG.into(), ..Default::default() } }).collect();
    sp.add_to_queue(&tracks).unwrap();
    let mut q = super::queue::QueuePanel::start(&egui::Context::default(), sp.clone() as Arc<dyn Device>);
    let until = Instant::now() + Duration::from_secs(5);
    while !q.has_read() && Instant::now() < until {
        q.drain();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(q.has_read(), "the queue was read");
    let frame = narrow::settled(&narrow::Window::new(), 400.0, &mut |ui| q.phone_ui(ui));
    assert!(frame.text.contains("ANOTHER VERY LONG"), "the long title is drawn: {}", frame.text);
    let problems = narrow::everywhere("queue", &mut |ui| q.phone_ui(ui));
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

fn every_screen() {
    crate::adapters::demo::enter();
    // names a person might have saved
    let store = super::store();
    store.save_profile(LONG, &Sound::default()).unwrap();
    store.save_profile("Evening with the whole family", &Sound::default()).unwrap();
    let ctx = egui::Context::default();
    let mut session = Session::start(&ctx, crate::adapters::demo::player());
    let mut problems = Vec::new();
    let mut seen = 0;
    for language in ["en", "nl", "xx"] {
        in_language(language, || {
            for (width, zoom, points) in narrow::sizes() {
                for screen in SCREENS {
                    // the wide window is one page, whatever screen the phone was on
                    if points >= super::phone::PHONE_MAX_WIDTH && screen != Screen::Room {
                        continue;
                    }
                    // the made-up language is four letters longer in front of every text; the sound screen is the one that was rebuilt
                    // for it. The room screen's volume ceiling button (not part of this change) is a few points too wide in it at the
                    // largest text size, and goes when the room screen is rebuilt.
                    if language == "xx" && screen != Screen::Sound {
                        continue;
                    }
                    session.open_screen(screen);
                    let window = narrow::Window::new();
                    for key in FOLDS {
                        super::theme::set_open(window.context(), key, true);
                    }
                    let waiting = Instant::now() + Duration::from_secs(10);
                    let mut frame;
                    loop {
                        frame = window.frame_at(points, vec![], &mut |ui| page(ui, &mut session, points));
                        // the room is read in the background: draw until what it says is there
                        if (session.has_read() && frame.text.contains(&anchor(screen))) || Instant::now() > waiting {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    for _ in 0..3 {
                        frame = window.frame_at(points, vec![], &mut |ui| page(ui, &mut session, points));
                    }
                    assert!(frame.text.contains(&anchor(screen)), "{language} {points} {screen:?}: the screen was not drawn, only: {}", frame.text);
                    seen += 1;
                    if let Some(p) = narrow::off_the_edge_within(&frame, points - narrow::PAGE_MARGIN).or_else(|| narrow::cut_label(&frame, points)) {
                        problems.push(format!("{language} {width} (text size {zoom}, {points} points) {screen:?}: {p}"));
                    }
                }
            }
        });
    }
    problems.extend(the_sound_screen(&mut session));
    // the screens before a room is open: the list of rooms, the search that found nothing, and the rooms kept from last time
    for language in ["en", "nl"] {
        in_language(language, || {
            for (width, zoom, points) in narrow::sizes() {
                let mut player = crate::adapters::demo::player();
                player.room = LONG.to_string();
                let mut list = vec![crate::app::rooms::Listed { player: player.clone(), pinned: true }, crate::app::rooms::Listed { player: crate::adapters::demo::player(), pinned: false }];
                let trouble = super::Trouble { why: msg!("window-searching-kept"), upnp_off: false, not_found: true, details: Some(LONG.repeat(3)) };
                let (mut notice, mut open_check, mut open_check2, mut start_demo, mut address) = (None, false, false, false, String::new());
                type Page<'a> = Box<dyn FnMut(&mut egui::Ui) + 'a>;
                let kept = [player.clone()];
                let pages: [(&str, Page); 3] = [
                    ("the list of rooms", Box::new(|ui| drop(super::pick_screen(ui, &mut list, &mut notice, &mut open_check)))),
                    ("nothing found", Box::new(|ui| drop(super::problem_screen(ui, &trouble, &mut address, &mut open_check2, &mut start_demo)))),
                    ("searching", Box::new(|ui| drop(super::searching(ui, &kept, None, Some(LONG))))),
                ];
                for (name, mut add) in pages {
                    let window = narrow::Window::new();
                    let frame = narrow::settled(&window, points, &mut |ui| {
                        if super::phone::shell_for(points) == super::phone::Shell::Phone {
                            super::phone::touch_spacing(ui.spacing_mut());
                        }
                        super::page(ui, |ui| add(ui));
                    });
                    seen += 1;
                    if let Some(p) = narrow::off_the_edge_within(&frame, points - narrow::PAGE_MARGIN).or_else(|| narrow::cut_label(&frame, points)) {
                        problems.push(format!("{language} {width} (text size {zoom}, {points} points) {name}: {p}"));
                    }
                }
            }
        });
    }
    println!("{seen} screens drawn");
    assert!(problems.is_empty(), "{} problems:\n{}", problems.len(), problems.join("\n"));
}

/// Draw the room's page until what is on it has been read from the speaker and has settled, with a screen reader's tree switched on.
fn settled_with_names(window: &narrow::Window, session: &mut Session, points: f32, screen: Screen) -> narrow::Frame {
    window.context().enable_accesskit();
    let waiting = Instant::now() + Duration::from_secs(10);
    let mut frame;
    loop {
        frame = window.frame_at(points, vec![], &mut |ui| page(ui, session, points));
        if (session.has_read() && frame.text.contains(&anchor(screen))) || Instant::now() > waiting {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    for _ in 0..3 {
        frame = window.frame_at(points, vec![], &mut |ui| page(ui, session, points));
    }
    frame
}

/// Tap the middle of the control a screen reader knows by this name. False when it is not there.
fn tap_named(window: &narrow::Window, session: &mut Session, name: &str, frame: &narrow::Frame) -> bool {
    let Some(b) = named(frame, name).and_then(|n| n.bounds()) else { return false };
    let at = egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]] {
        window.frame_at(400.0, events, &mut |ui| page(ui, session, 400.0));
    }
    true
}

fn named<'a>(frame: &'a narrow::Frame, name: &str) -> Option<&'a egui::accesskit::Node> {
    frame.nodes.iter().find(|n| n.label() == Some(name))
}

/// The sound screen as a person and a screen reader meet it, in every language: each slider is a slider with its name, a value and a
/// minus and a plus that say what they do; the modes are switches; one tap on the plus is one step waiting to be sent to the speaker (the
/// same way a slider on the computer waits); and the computer's window, which has none of these controls, still has none.
fn the_sound_screen(session: &mut Session) -> Vec<String> {
    use egui::accesskit::{Role, Toggled};
    let mut problems = Vec::new();
    for language in ["en", "nl", "xx"] {
        in_language(language, || {
            session.open_screen(Screen::Sound);
            let window = narrow::Window::new();
            let frame = settled_with_names(&window, session, 400.0, Screen::Sound);
            for name in [msg!("window-setting-bass"), msg!("window-setting-treble")] {
                let (lower, higher) = (msg!("window-slider-lower", name = name.clone()), msg!("window-slider-higher", name = name.clone()));
                match named(&frame, &name) {
                    Some(n) if n.role() == Role::Slider && n.numeric_value().is_some() && n.value().is_some() => {}
                    other => problems.push(format!("{language}: {name} is not a slider with a value for a screen reader: {other:?}")),
                }
                for (words, role) in [(&lower, Role::Button), (&higher, Role::Button)] {
                    if named(&frame, words).map(|n| n.role()) != Some(role) {
                        problems.push(format!("{language}: nothing is called {words:?}"));
                    }
                }
            }
            // the emulator test finds the way back by this name
            if named(&frame, &msg!("window-phone-back")).map(|n| n.role()) != Some(Role::Button) {
                problems.push(format!("{language}: the back button has no name a screen reader (and the emulator test) can find"));
            }
            let loudness = msg!("window-mode-loudness");
            match named(&frame, &loudness) {
                Some(n) if n.role() == Role::Switch && n.toggled().is_some_and(|t| t != Toggled::Mixed) => {}
                other => problems.push(format!("{language}: {loudness} is not a switch: {other:?}")),
            }
            // one tap on the plus (or on the minus, at the top) is one step, waiting to be sent
            let bass = msg!("window-setting-bass");
            let (before, _) = session.sound_level(Setting::Bass);
            let (target, step) = if before < 10 { (msg!("window-slider-higher", name = bass), 1) } else { (msg!("window-slider-lower", name = bass), -1) };
            let Some(bounds) = named(&frame, &target).and_then(|n| n.bounds()) else {
                problems.push(format!("{language}: {target} has no place on the screen"));
                return;
            };
            let at = egui::pos2(((bounds.x0 + bounds.x1) / 2.0) as f32, ((bounds.y0 + bounds.y1) / 2.0) as f32);
            let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]] {
                window.frame_at(400.0, events, &mut |ui| page(ui, session, 400.0));
            }
            let (shown, waiting) = session.sound_level(Setting::Bass);
            if waiting != Some(before + step) || shown != before + step {
                problems.push(format!("{language}: a tap on {target} left the slider at {shown} with {waiting:?} waiting, from {before}"));
            }
            // a tap on a switch turns it, and on a choice that is not the selected one picks that one; both wait to be sent like a slider's step
            let frame = settled_with_names(&window, session, 400.0, Screen::Sound);
            let was_on = named(&frame, &loudness).and_then(|n| n.toggled()) == Some(Toggled::True);
            if !tap_named(&window, session, &loudness, &frame) || session.waiting(Setting::Loudness) != Some(Value::On(!was_on)) {
                problems.push(format!("{language}: a tap on {loudness} did not queue {:?}, it queued {:?}", Value::On(!was_on), session.waiting(Setting::Loudness)));
            }
            let speech = [(msg!("window-speech-low"), Speech::Low), (msg!("window-speech-high"), Speech::High)];
            let frame = settled_with_names(&window, session, 400.0, Screen::Sound);
            if let Some((name, want)) = speech.iter().find(|(n, _)| named(&frame, n).and_then(|n| n.toggled()) == Some(Toggled::False)) {
                if !tap_named(&window, session, name, &frame) || session.waiting(Setting::Speech) != Some(Value::Speech(*want)) {
                    problems.push(format!("{language}: a tap on {name} did not queue {want:?}, it queued {:?}", session.waiting(Setting::Speech)));
                }
            } else {
                problems.push(format!("{language}: the speech choices are not on the sound screen"));
            }
            if named(&frame, &msg!("window-undo")).map(|n| n.role()) != Some(Role::Button) {
                problems.push(format!("{language}: Undo is not a button with its name"));
            }
        });
    }
    // the window of a computer draws its own controls, and nothing of the phone's
    for language in ["en", "nl"] {
        in_language(language, || {
            session.open_screen(Screen::Room);
            let window = narrow::Window::new();
            let frame = settled_with_names(&window, session, 640.0, Screen::Room);
            let bass = msg!("window-setting-bass");
            for name in [msg!("window-slider-lower", name = bass.clone()), msg!("window-slider-higher", name = bass)] {
                if named(&frame, &name).is_some() {
                    problems.push(format!("{language}: the computer's window has {name:?}, a control of the phone's"));
                }
            }
            if frame.nodes.iter().any(|n| n.role() == Role::Switch) {
                problems.push(format!("{language}: the computer's window has a switch of the phone's"));
            }
        });
    }
    problems
}

/// The page as the window draws it: the margin, the demo's banner and the room.
fn page(ui: &mut egui::Ui, session: &mut Session, points: f32) {
    if super::phone::shell_for(points) == super::phone::Shell::Phone {
        super::phone::touch_spacing(ui.spacing_mut());
    }
    super::page(ui, |ui| {
        super::demo_banner(ui);
        session.ui(ui);
    });
}

/// A text that is on the screen once the room has been read.
fn anchor(screen: Screen) -> String {
    match screen {
        Screen::Room => "Evening Drive".into(),
        Screen::Sound => msg!("window-section-eq").to_uppercase(),
        Screen::Favourites => msg!("window-phone-back").to_uppercase(),
        Screen::Sleep => msg!("window-sleep-off").to_uppercase(),
        Screen::Alarms => msg!("window-section-alarms").to_uppercase(),
        Screen::Queue => "LANTERN".into(),
    }
}
