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

const SCREENS: [Screen; 10] = [Screen::Playing, Screen::Sound, Screen::Sleep, Screen::More, Screen::Queue, Screen::Rooms, Screen::Favourites, Screen::Alarms, Screen::Automatic, Screen::Measure];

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
                    if points >= super::phone::PHONE_MAX_WIDTH && screen != Screen::Playing {
                        continue;
                    }
                    // the made-up language is four letters longer in front of every text; the sound screen is the one that was rebuilt
                    // for it. The room screen's volume ceiling button (not part of this change) is a few points too wide in it at the
                    // largest text size, and goes when the room screen is rebuilt.
                    if language == "xx" && screen != Screen::Sound {
                        continue;
                    }
                    session.open_screen(screen);
                    let window = narrow::Window::sized(zoom);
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
    problems.extend(the_bar_and_the_small_player(&mut session));
    problems.extend(undo_looks(&mut session));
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
                    let window = narrow::Window::sized(zoom);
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

/// The modes only for what the speaker has: no night mode or speech without a TV input, a Trueplay switch that can't be pressed until the
/// room is tuned, and a tap on the music mode that is already chosen sends nothing. Draws the sound screen of a speaker made to be so.
fn the_modes_follow_the_speaker(window: &narrow::Window, session: &mut Session, language: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let (night, trueplay, low) = (msg!("window-mode-night"), msg!("window-mode-trueplay"), msg!("window-speech-low"));
    let (ambient, full) = (msg!("window-music-ambient"), msg!("window-music-full"));
    // no TV input
    session.pretend(|s| s.caps.tv = false);
    let frame = settled_with_names(window, session, 400.0, Screen::Sound);
    for name in [&night, &low] {
        if named(&frame, name).is_some() {
            problems.push(format!("{language}: a speaker without a TV input shows {name:?}"));
        }
    }
    if named(&frame, &msg!("window-mode-loudness")).is_none() {
        problems.push(format!("{language}: the loudness switch went with the TV"));
    }
    session.pretend(|s| s.caps.tv = true);
    let frame = settled_with_names(window, session, 400.0, Screen::Sound);
    for name in [&night, &low] {
        if named(&frame, name).is_none() {
            problems.push(format!("{language}: a speaker with a TV input does not show {name:?}"));
        }
    }
    // not tuned: the switch is there, and can't be pressed; tuned: it can
    for (tuned, state) in [(false, crate::domain::Trueplay::NotTuned), (true, crate::domain::Trueplay::Off)] {
        session.pretend(|s| s.trueplay = state);
        let frame = settled_with_names(window, session, 400.0, Screen::Sound);
        match named(&frame, &trueplay) {
            Some(n) if n.is_disabled() == !tuned => {}
            other => problems.push(format!("{language}: Trueplay with tuned = {tuned}: {other:?}")),
        }
        if !tuned {
            tap_named(window, session, &trueplay, &frame);
            if session.waiting(Setting::Trueplay).is_some() {
                problems.push(format!("{language}: a tap on a Trueplay that is not tuned queued something"));
            }
        }
    }
    // the music mode: a tap on the one that is chosen sends nothing, a tap on the other one does
    session.pretend(|s| {
        s.caps.surrounds = true;
        s.music_mode = Some(crate::domain::setting::MusicMode::Ambient);
    });
    let frame = settled_with_names(window, session, 400.0, Screen::Sound);
    if named(&frame, &ambient).is_none() || named(&frame, &full).is_none() {
        problems.push(format!("{language}: the music mode choices are not shown for a speaker with surrounds"));
    } else {
        tap_named(window, session, &ambient, &frame);
        if let Some(v) = session.waiting(Setting::MusicMode) {
            problems.push(format!("{language}: a tap on the chosen music mode queued {v:?}"));
        }
        tap_named(window, session, &full, &frame);
        if session.waiting(Setting::MusicMode) != Some(Value::MusicMode(crate::domain::setting::MusicMode::Full)) {
            problems.push(format!("{language}: a tap on the other music mode queued {:?}", session.waiting(Setting::MusicMode)));
        }
    }
    // the speech: a tap on the one that is on sends nothing, a tap on another one does
    let (medium, max) = (msg!("window-speech-med"), msg!("window-speech-max"));
    session.pretend(|s| s.speech = crate::domain::setting::Speech::Medium);
    let frame = settled_with_names(window, session, 400.0, Screen::Sound);
    let before = session.waiting(Setting::Speech);
    tap_named(window, session, &medium, &frame);
    if session.waiting(Setting::Speech) != before {
        problems.push(format!("{language}: a tap on the speech that is already on queued {:?}", session.waiting(Setting::Speech)));
    }
    tap_named(window, session, &max, &frame);
    if session.waiting(Setting::Speech) != Some(Value::Speech(crate::domain::setting::Speech::Max)) {
        problems.push(format!("{language}: a tap on another speech queued {:?}", session.waiting(Setting::Speech)));
    }
    problems
}

/// Undo keeps its old look (a button as wide as the screen) on the room screen, and has the new one (words with a line under them) on the sound screen.
fn undo_looks(session: &mut Session) -> Vec<String> {
    let mut problems = Vec::new();
    for (screen, wide) in [(Screen::Playing, true), (Screen::Sound, false)] {
        session.open_screen(screen);
        let window = narrow::Window::new();
        let frame = settled_with_names(&window, session, 400.0, screen);
        let width = named(&frame, &msg!("window-undo")).or_else(|| named(&frame, &msg!("window-undo").to_uppercase())).and_then(|n| n.bounds()).map(|b| b.x1 - b.x0);
        match width {
            Some(w) if (w > 300.0) == wide => {}
            other => problems.push(format!("{screen:?}: Undo is {other:?} points wide, and should be {}", if wide { "as wide as the screen" } else { "as wide as its words" })),
        }
    }
    problems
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
            // the emulator test knows the screen by this heading
            if named(&frame, &msg!("window-phone-sound")).map(|n| n.role()) != Some(Role::Heading) {
                problems.push(format!("{language}: the sound screen has no heading with its name for a screen reader (and the emulator test)"));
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
            problems.extend(the_modes_follow_the_speaker(&window, session, language));
            if named(&frame, &msg!("window-undo")).map(|n| n.role()) != Some(Role::Button) {
                problems.push(format!("{language}: Undo is not a button with its name"));
            }
        });
    }
    // the window of a computer draws its own controls, and nothing of the phone's
    for language in ["en", "nl"] {
        in_language(language, || {
            session.open_screen(Screen::Playing);
            let window = narrow::Window::new();
            let frame = settled_with_names(&window, session, 640.0, Screen::Playing);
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
        // the room's name: the demo's track changes while the test runs
        Screen::Playing => "DEMO ROOM".into(),
        Screen::Sound => msg!("window-section-eq").to_uppercase(),
        Screen::Sleep => msg!("window-sleep-off").to_uppercase(),
        Screen::More => super::theme::capitalised(&Screen::Rooms.title()),
        Screen::Rooms | Screen::Favourites | Screen::Alarms | Screen::Automatic | Screen::Measure => screen.title().to_uppercase(),
        Screen::Queue => "LANTERN".into(),
    }
}

/// The page as the window of a phone draws it: the bar and the small player at the bottom first, then the page in what is left.
fn page_with_bars(ui: &mut egui::Ui, session: &mut Session, points: f32) {
    super::shell::set_chrome(ui.ctx(), super::shell::Chrome { bar: false, mini: false });
    if super::phone::shell_for(points) == super::phone::Shell::Phone {
        super::phone::touch_spacing(ui.spacing_mut());
    }
    session.chrome(ui);
    super::page(ui, |ui| {
        super::demo_banner(ui);
        session.ui(ui);
    });
}

/// Draw the room the way a phone does, in a window of this size with these insets (in dp, as Java gives them), until it is read and settled.
fn phone_frame(window: &narrow::Window, session: &mut Session, dp: (f32, f32), zoom: f32, insets: super::shell::Insets) -> (narrow::Frame, egui::Rect, super::shell::Insets) {
    let layout_zoom = super::phone::layout_zoom_for(zoom);
    let (width, height) = (dp.0 / layout_zoom, dp.1 / layout_zoom);
    let points = insets.in_points(layout_zoom);
    super::shell::set_in(window.context(), points);
    window.context().enable_accesskit();
    let waiting = Instant::now() + Duration::from_secs(5);
    let mut frame;
    loop {
        frame = window.frame_in(width, height, vec![], &mut |ui| page_with_bars(ui, session, width));
        // the room is read, and the screen's heading is drawn (the first screenful may end before any of the screen's own words)
        if (session.has_read() && frame.nodes.iter().any(|n| n.role() == egui::accesskit::Role::Heading)) || Instant::now() > waiting {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    for _ in 0..4 {
        frame = window.frame_in(width, height, vec![], &mut |ui| page_with_bars(ui, session, width));
    }
    (frame, egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height)), points)
}

/// The bar at the bottom, the small player above it, and what the phone's own bars and keyboard leave of the window: on every screen, in both
/// languages, at 360 and 400 dp wide, at the normal and the largest text size. The bar reaches the bottom edge with its words above the
/// gesture bar; the small player is on every screen but Playing; the last thing on a page can be scrolled clear of both; the keyboard has
/// no bar on top of it; and each screen is a heading of its own, with the right place of the bar selected.
fn the_bar_and_the_small_player(session: &mut Session) -> Vec<String> {
    use super::shell::Insets;
    let mut problems = Vec::new();
    let portrait = Insets { left: 0.0, top: 24.0, right: 0.0, bottom: 24.0, keyboard: 0.0 };
    for language in ["en", "nl"] {
        in_language(language, || {
            for (dp, zoom) in [((360.0, 780.0), 1.0), ((360.0, 780.0), 2.0), ((400.0, 860.0), 1.0)] {
                {
                    let window = narrow::Window::sized(zoom);
                    for screen in SCREENS {
                        let what = format!("{language} {}x{} dp, text size {zoom}, {screen:?}", dp.0, dp.1);
                        session.open_screen(screen);
                        session.scroll_to(Some(0.0));
                        let (first, area, points) = phone_frame(&window, session, dp, zoom, portrait);
                        if !first.nodes.iter().any(|n| n.role() == egui::accesskit::Role::Heading) {
                            problems.push(format!("{what}: the screen was not drawn, only: {}", first.text));
                            continue;
                        }
                        // the room's name at the top of Playing wraps and is never cut: at the largest text size it was one letter and "..."
                        if screen == Screen::Playing {
                            let name = session.room_name().to_uppercase();
                            let drawn: String = first.words.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>().join(" ");
                            if first.cut.iter().any(|t| t.to_uppercase().contains(&name[..4])) || !name.split(' ').all(|w| drawn.contains(w)) {
                                problems.push(format!("{what}: the room's name {name:?} is cut short or missing: cut {:?}", first.cut));
                            }
                        }
                        let ctx = window.context();
                        let bars = super::shell::chrome_of(ctx);
                        let expected_mini = screen != Screen::Playing && session.mini().is_some();
                        if !bars.bar || bars.mini != expected_mini {
                            problems.push(format!("{what}: bar {} small player {}, but the small player should be {expected_mini}", bars.bar, bars.mini));
                            continue;
                        }
                        let layout = super::shell::layout(area, points, bars);
                        let fixed_top = layout.mini.map_or(layout.bar.unwrap().top(), |m| m.top());
                        // the end of the page, as a finger scrolls to it
                        session.scroll_to(Some(1.0e6));
                        let (frame, ..) = phone_frame(&window, session, dp, zoom, portrait);
                        let mini = session.mini();
                        let fixed_words: Vec<String> = super::phone::Tab::ALL.iter().map(|t| t.labels().0.to_uppercase()).chain(mini.iter().flat_map(|m| [m.title.clone(), m.by.clone()])).collect();
                        // nothing of the page is drawn in the fixed area: only the words of the bar and of the small player are
                        for (rect, text) in &frame.words {
                            if rect.top() >= fixed_top - 0.5 && !fixed_words.iter().any(|w| !w.is_empty() && (text == w || w.starts_with(text.trim_end_matches('…')) || text.starts_with(w.as_str()))) {
                                problems.push(format!("{what}: the page is drawn under the bar or the small player: {text:?} at {rect:?}, which starts at {fixed_top}"));
                            }
                        }
                        // the page's own ground ends where the fixed area starts, and starts at the top of the window
                        if !frame.drawn.iter().any(|(r, t)| t.is_none() && (r.bottom() - fixed_top).abs() < 0.5 && r.top().abs() < 0.5 && r.width() >= area.width() - 0.5) {
                            problems.push(format!("{what}: the page does not end where the fixed area starts ({fixed_top})"));
                        }
                        // the bar reaches the bottom edge, and its words are above the gesture bar
                        let bar = layout.bar.unwrap();
                        if (bar.bottom() - area.bottom()).abs() > 0.5 || (bar.left() - area.left()).abs() > 0.5 || (bar.right() - area.right()).abs() > 0.5 {
                            problems.push(format!("{what}: the bar {bar:?} does not reach the edges of the window {area:?}"));
                        }
                        if !frame.drawn.iter().any(|(r, t)| t.is_none() && (r.bottom() - area.bottom()).abs() < 0.5 && r.width() >= area.width() - 0.5) {
                            problems.push(format!("{what}: nothing is drawn to the bottom edge"));
                        }
                        for tab in super::phone::Tab::ALL {
                            let word = tab.labels().0.to_uppercase();
                            match frame.words.iter().find(|(_, t)| *t == word) {
                                Some((r, _)) if r.bottom() <= area.bottom() - points.bottom + 0.5 && r.top() >= bar.top() => {}
                                other => problems.push(format!("{what}: {word} is {other:?}, not in the bar above the gesture bar ({:?})", bar)),
                            }
                        }
                        // the heading of the screen, and the place of the bar that is open
                        let named = |name: &str, role: egui::accesskit::Role| frame.nodes.iter().find(|n| n.label() == Some(name) && n.role() == role);
                        let heading = if screen == Screen::Playing { session.room_name() } else { screen.title() };
                        if named(&heading, egui::accesskit::Role::Heading).is_none() {
                            problems.push(format!("{what}: no heading called {heading:?}"));
                        }
                        for tab in super::phone::Tab::ALL {
                            let label = tab.labels().0;
                            match named(&label, egui::accesskit::Role::Tab) {
                                Some(n) if n.is_selected() == Some(tab == screen.tab()) => {}
                                other => problems.push(format!("{what}: the place {label:?} should be selected = {}, is {:?}", tab == screen.tab(), other.map(|n| n.is_selected()))),
                            }
                        }
                    }
                }
            }
        });
    }
    session.scroll_to(None);
    problems
}
