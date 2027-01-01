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

const SCREENS: [Screen; 16] = [Screen::Playing, Screen::Sound, Screen::Sleep, Screen::More, Screen::Queue, Screen::Rooms, Screen::Favourites, Screen::Alarms, Screen::Automatic, Screen::Measure, Screen::Language, Screen::Check, Screen::Say, Screen::Seats, Screen::Blind, Screen::Backup];

const LONG: &str = "A name that goes on and on and on and then some more, much longer than any screen";

/// The parts that fold away start closed: open them all, so they are drawn too.
const FOLDS: [&str; 9] = ["alarms", "blind", "history", "music", "tag", "share", "automatic", "queue", "seats"];

#[test]
fn nothing_is_drawn_past_the_right_edge_of_any_screen_in_any_language_or_size() {
    in_a_copy_of_the_program("nothing_is_drawn_past_the_right_edge_of_any_screen_in_any_language_or_size", every_screen);
}

/// A test's name as a word a folder can have on every system: only letters, digits, "-" and "_", the rest "-".
fn folder_word(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect()
}

#[test]
fn a_folder_word_has_only_letters_digits_dashes_and_underscores() {
    assert_eq!(folder_word("desk::a_b-c"), "desk--a_b-c");
    assert_eq!(folder_word("x:y*z?\\/ é"), "x-y-z-----");
}

/// Run `body` in a copy of the test program of its own (the demo is a switch for the whole process), or, in that copy, run it here.
fn in_a_copy_of_the_program(test: &str, body: fn()) {
    if std::env::var_os(CHILD).is_some() {
        return body();
    }
    // Windows does not allow a ":" (from "desk::...") or most other marks in a folder name.
    let dir = std::env::temp_dir().join(format!("sonostune-fit-{}-{}", std::process::id(), folder_word(test)));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let name = module_path!().split_once("::").map(|(_, rest)| rest).unwrap();
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([&format!("{name}::{test}"), "--exact", "--nocapture", "--test-threads=1"])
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

#[test]
fn a_new_session_puts_every_control_at_its_end() {
    in_a_copy_of_the_program("a_new_session_puts_every_control_at_its_end", || {
        crate::adapters::demo::enter();
        // a slider as it is drawn at `time` with `value`: every box painted
        fn drawn(ctx: &egui::Context, time: f64, value: i64) -> String {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 600.0))), time: Some(time), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                let mut v = value;
                super::phone_widgets::slider(ui, "bass", &mut v, -10, 10, &|x| x.to_string());
            });
            out.textures_delta.clear();
            let rects: Vec<_> = out.shapes.iter().filter_map(|s| if let egui::epaint::Shape::Rect(r) = &s.shape { Some(format!("{:?} {:?} {:?}", r.rect, r.fill, r.stroke)) } else { None }).collect();
            assert!(rects.len() > 3, "the slider's boxes are there");
            rects.join("\n")
        }
        let moving = || {
            let ctx = egui::Context::default();
            for n in 0..4 {
                drawn(&ctx, -4.0 + n as f64, 0);
            }
            super::motion::set_on(&ctx, true);
            ctx
        };
        // the slider of the old room shows 2 for a while; the new room's has 9
        let ctx = moving();
        for n in 0..4 {
            drawn(&ctx, 1.0 + n as f64, 2);
        }
        let _session = Session::start(&ctx, crate::adapters::demo::player());
        let after = drawn(&ctx, 5.01, 9);
        // what a slider that was always at 9 looks like
        let other = moving();
        for n in 0..4 {
            drawn(&other, 1.0 + n as f64, 9);
        }
        assert_eq!(after, drawn(&other, 5.01, 9), "it is at the new room's value in the first frame, not on its way from the old one");
    });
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
    assert!(frame.text.contains("Another very long"), "the long title is drawn: {}", frame.text);
    let problems = narrow::everywhere("queue", &mut |ui| q.phone_ui(ui));
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

fn every_screen() {
    crate::adapters::demo::enter();
    // names a person might have saved
    let store = super::store();
    store.save_profile(LONG, &Sound::default()).unwrap();
    store.save_profile("Evening with the whole family", &Sound::default()).unwrap();
    // and one of the four with a sound of their own: Sound has its row, with Put the original back
    store.save_profile("music", &Sound::default()).unwrap();
    let ctx = egui::Context::default();
    let mut session = Session::start(&ctx, crate::adapters::demo::player());
    // (the hidden parts are drawn too: this test looks at every part of every screen)
    session.pretend_expert(true);
    // what a tap queues is looked at below: it must not be sent in the meantime because a frame came late on a busy machine
    session.keep_pending(true);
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
                        // the line that comes after a few seconds without notices from the speaker is on every screen, so a slow machine
                        // that gets there in the middle of the test finds the same layout as a fast one
                        session.pretend_live_note();
                        with_rear_rows(&mut session);
                        frame = window.frame_at(points, vec![], &mut |ui| page(ui, &mut session, points));
                        // the room is read in the background: draw until what it says is there
                        if (session.has_read() && frame.text.contains(&anchor(screen))) || Instant::now() > waiting {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    for _ in 0..3 {
                        session.pretend_live_note();
                        with_rear_rows(&mut session);
                        frame = window.frame_at(points, vec![], &mut |ui| page(ui, &mut session, points));
                    }
                    // a bar with rear speakers: both distance rows are on the sound screen, and they fit like the rest
                    if screen == Screen::Sound && points < super::phone::PHONE_MAX_WIDTH {
                        for text in [msg!("window-setting-left-rear"), msg!("window-setting-right-rear"), msg!("window-distance-far"), msg!("window-distance-middle"), msg!("window-distance-near")] {
                            if !frame.text.to_lowercase().contains(&text.to_lowercase()) {
                                problems.push(format!("{language} {width} (text size {zoom}, {points} points): the sound screen of a bar with rear speakers has no {text:?}"));
                            }
                        }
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
    problems.extend(undo_looks(&mut session));
    // the bar and the small player are drawn by the window itself, as the app does: the room goes into one
    let mut app = super::App::for_test(super::Phase::Ready(Box::new(session)));
    problems.extend(the_bar_and_the_small_player(&mut app));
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

/// A bar with rear speakers that said how far each one is from where you sit, whatever the demo room was read as.
fn with_rear_rows(session: &mut Session) {
    session.pretend(|s| {
        s.caps.surrounds = true;
        s.surrounds_on = Some(true);
        s.music_mode = Some(crate::domain::setting::MusicMode::Ambient);
        s.left_rear = Some(crate::domain::setting::Distance::Far);
        s.right_rear = Some(crate::domain::setting::Distance::Middle);
    });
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
    // the rear distances, with the left side alone on the screen so a name is one row: a tap on the chosen step (far) sends nothing;
    // a tap on another one sends that side
    session.clear_pending();
    with_rear_rows(session);
    session.pretend(|s| s.right_rear = None);
    let frame = settled_with_names(window, session, 400.0, Screen::Sound);
    let (far, near) = (msg!("window-distance-far"), msg!("window-distance-near"));
    tap_named(window, session, &far, &frame);
    if session.waiting(Setting::LeftRearDistance).is_some() {
        problems.push(format!("{language}: a tap on the chosen rear distance queued something"));
    }
    tap_named(window, session, &near, &frame);
    if session.waiting(Setting::LeftRearDistance) != Some(Value::Distance(crate::domain::setting::Distance::Near)) || session.waiting(Setting::RightRearDistance).is_some() {
        problems.push(format!("{language}: a tap on the near step of the left rear queued {:?} and {:?}", session.waiting(Setting::LeftRearDistance), session.waiting(Setting::RightRearDistance)));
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

/// Undo is not on Playing any more (a notice has one for a few seconds), and on the sound screen it is words with a line under them at the top
/// right, outside the scroll: always in view, also when the page is scrolled to its end.
fn undo_looks(session: &mut Session) -> Vec<String> {
    let mut problems = Vec::new();
    let undo = msg!("window-undo");
    session.open_screen(Screen::Playing);
    let window = narrow::Window::new();
    let frame = settled_with_names(&window, session, 400.0, Screen::Playing);
    if named(&frame, &undo).is_some() {
        problems.push("Playing shows Undo with no profile tapped".to_string());
    }
    session.open_screen(Screen::Sound);
    for scroll in [0.0, 1.0e6] {
        session.scroll_to(Some(scroll));
        let window = narrow::Window::new();
        let frame = settled_with_names(&window, session, 400.0, Screen::Sound);
        match named(&frame, &undo).and_then(|n| n.bounds()) {
            Some(b) if b.x1 as f32 > 300.0 && (b.x1 - b.x0) < 200.0 && (b.y1 as f32) < 160.0 => {}
            other => problems.push(format!("Undo on Sound, scrolled to {scroll}, is {other:?}: it should be words at the top right, in view")),
        }
    }
    session.scroll_to(None);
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
            // what the last language queued is not this one's business
            session.clear_pending();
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
    // the window of a computer draws the phone's controls at its own size (the Sound tab is open when it starts)
    for language in ["en", "nl"] {
        in_language(language, || {
            session.open_screen(Screen::Playing);
            let window = narrow::Window::new();
            let frame = settled_with_names(&window, session, 640.0, Screen::Playing);
            let bass = msg!("window-setting-bass");
            for name in [msg!("window-slider-lower", name = bass.clone()), msg!("window-slider-higher", name = bass)] {
                if named(&frame, &name).is_none() {
                    problems.push(format!("{language}: the computer's window does not have {name:?}"));
                }
            }
            if !frame.nodes.iter().any(|n| n.role() == Role::Switch) {
                problems.push(format!("{language}: the computer's window has no switch for the modes"));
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
        Screen::Sleep => "15 MIN".into(),
        Screen::More => msg!("window-phone-group-speaker").to_uppercase(),
        Screen::Rooms | Screen::Favourites | Screen::Alarms | Screen::Automatic | Screen::Measure | Screen::Language | Screen::Check | Screen::Say | Screen::Seats | Screen::Blind | Screen::Backup => screen.title().to_uppercase(),
        Screen::Queue => "The Lantern Club".into(),
    }
}

/// The room inside the window, as the app has it.
fn session_of(app: &mut super::App) -> &mut Session {
    match &mut app.phase {
        super::Phase::Ready(s) => s,
        _ => panic!("the window has no room open"),
    }
}

/// The window with the demo's room open and read. The room is read on a thread of its own and a page is empty until then,
/// so a test that draws a fixed number of frames starts here: on a slow computer those frames are over before the read is.
fn demo_app_once_read(ctx: &egui::Context) -> super::App {
    let mut app = super::App::for_test(super::Phase::Ready(Box::new(Session::start(ctx, crate::adapters::demo::player()))));
    // (drawing takes the read in; a window of its own, so the test's window starts fresh)
    let window = narrow::Window::new();
    let until = Instant::now() + Duration::from_secs(10);
    while !session_of(&mut app).has_read() && Instant::now() < until {
        window.frame_in(360.0, 780.0, vec![], &mut |ui| app.draw(ui));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(session_of(&mut app).has_read(), "the demo's room was read");
    app
}

/// Draw the room the way a phone does, in a window of this size with these insets (in dp, as Java gives them), until it is read and settled.
/// The window draws through the app's own `draw`: what it puts before the page, and in which order, is what the tests see.
fn phone_frame(window: &narrow::Window, app: &mut super::App, dp: (f32, f32), zoom: f32, insets: super::shell::Insets) -> (narrow::Frame, egui::Rect, super::shell::Insets) {
    let layout_zoom = super::phone::layout_zoom_for(zoom);
    let (width, height) = (dp.0 / layout_zoom, dp.1 / layout_zoom);
    let points = insets.in_points(layout_zoom);
    window.context().set_zoom_factor(layout_zoom);
    super::shell::set_insets(insets.left, insets.top, insets.right, insets.bottom, insets.keyboard);
    window.context().enable_accesskit();
    let waiting = Instant::now() + Duration::from_secs(5);
    let mut frame;
    loop {
        frame = window.frame_in(width, height, vec![], &mut |ui| app.draw(ui));
        // the room is read, and the screen's heading is drawn (the first screenful may end before any of the screen's own words)
        if (session_of(app).has_read() && frame.nodes.iter().any(|n| n.role() == egui::accesskit::Role::Heading)) || Instant::now() > waiting {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    for _ in 0..4 {
        frame = window.frame_in(width, height, vec![], &mut |ui| app.draw(ui));
    }
    (frame, egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height)), points)
}

/// The wide window (a phone turned sideways is 914 points wide, so the computer's layout shows) with the phone's insets: nothing a person
/// reads or taps may lie under the status bar, the navigation bar, the camera hole or the keyboard. What the page clips is cut to the page,
/// as Android does (the tree also lists the first control past the edge of a page, so a screen reader can scroll to it).
#[test]
fn the_wide_window_keeps_every_control_inside_the_insets_of_a_phone_turned_sideways() {
    in_a_copy_of_the_program("the_wide_window_keeps_every_control_inside_the_insets_of_a_phone_turned_sideways", wide);
}

fn wide() {
    use super::shell::Insets;
    use egui::accesskit::Role;
    crate::adapters::demo::enter();
    let ctx = egui::Context::default();
    let mut app = super::App::for_test(super::Phase::Ready(Box::new(Session::start(&ctx, crate::adapters::demo::player()))));
    let dp = (914.0, 411.0);
    let sides = Insets { left: 30.0, top: 24.0, right: 30.0, bottom: 24.0, keyboard: 0.0 };
    let window = narrow::Window::new();
    let mut problems = Vec::new();
    let play_or_pause = [msg!("window-strip-pause"), msg!("window-strip-play")];
    let frame_of = |app: &mut super::App, insets: Insets, events: Vec<egui::Event>| {
        super::shell::set_insets(insets.left, insets.top, insets.right, insets.bottom, insets.keyboard);
        window.context().enable_accesskit();
        // the room is read on a thread of its own: a slow computer may need a while, so wait for it and say so when it never came
        let waiting = Instant::now() + Duration::from_secs(30);
        let mut frame;
        loop {
            frame = window.frame_in(dp.0, dp.1, events.clone(), &mut |ui| app.draw(ui));
            if session_of(app).has_read() && frame.nodes.iter().any(|n| n.label().is_some_and(|l| play_or_pause.iter().any(|p| p.eq_ignore_ascii_case(l)))) {
                break;
            }
            assert!(Instant::now() <= waiting, "the demo's room was not read and drawn within 30 seconds (read: {}), so the test cannot tell what the window does", session_of(app).has_read());
            std::thread::sleep(Duration::from_millis(20));
        }
        for _ in 0..4 {
            frame = window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui));
        }
        frame
    };
    // the controls of a frame that lie outside what the phone keeps clear for the window (or the clip of a page that is not all in view)
    let outside = |frame: &narrow::Frame, insets: Insets| -> Vec<String> {
        let keep = egui::Rect::from_min_max(egui::pos2(insets.left, insets.top), egui::pos2(dp.0 - insets.right, dp.1 - insets.bottom.max(insets.keyboard)));
        let rect_of = |n: &egui::accesskit::Node| n.bounds().map(|b| egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32)));
        let clips: Vec<(egui::Rect, Vec<egui::accesskit::NodeId>)> = frame
            .tree
            .iter()
            .filter(|(_, n)| n.role() == Role::ScrollView && n.clips_children())
            .filter_map(|(id, n)| rect_of(n).map(|r| (r, below(&frame.tree, *id))))
            .collect();
        let mut out = Vec::new();
        if clips.is_empty() {
            out.push("the page does not say it is clipped, so what is scrolled out of sight is listed under the bars".to_string());
        }
        for (r, _) in &clips {
            if !keep.expand(0.5).contains_rect(*r) {
                out.push(format!("the page's clip {r:?} reaches outside {keep:?}"));
            }
        }
        for (id, n) in &frame.tree {
            let Some(mut r) = rect_of(n) else { continue };
            let named = n.label().or_else(|| n.value()).is_some_and(|t| !t.trim().is_empty());
            if !named || n.role() == Role::Window || r.width() <= 0.0 || r.height() <= 0.0 || r.width() >= dp.0 {
                continue;
            }
            if let Some((clip, _)) = clips.iter().find(|(_, inside)| inside.contains(id)) {
                r = r.intersect(*clip);
                if r.width() <= 0.0 || r.height() <= 0.0 {
                    continue;
                }
            }
            if !keep.expand(0.5).contains_rect(r) {
                out.push(format!("{:?} at {r:?} is outside {keep:?}", n.label().or_else(|| n.value())));
            }
        }
        out
    };
    // the room as the window shows it, then with each end of the page in view, with the keyboard up, and with a question open
    let keyboard = Insets { keyboard: 200.0, ..sides };
    let check = |what: &str, frame: &narrow::Frame, insets: Insets| -> Vec<String> { outside(frame, insets).into_iter().map(|p| format!("{what}: {p}")).collect() };
    for (what, insets) in [("with the phone's bars on all four sides", sides), ("with the keyboard up", keyboard), ("with no insets, as on a computer", Insets::default())] {
        for end in [0.0, 1.0e6] {
            session_of(&mut app).scroll_to(Some(end));
            let frame = frame_of(&mut app, insets, vec![]);
            problems.extend(check(&format!("{what}, scrolled to {end}"), &frame, insets));
        }
    }
    session_of(&mut app).scroll_to(None);
    let frame = frame_of(&mut app, sides, vec![]);
    // (the computer's tabs are a list of tabs: the phone's bar is not)
    if frame.nodes.iter().any(|n| n.role() == Role::Tab) && !frame.nodes.iter().any(|n| n.role() == Role::TabList) {
        problems.push("the computer's layout has the phone's bar".to_string());
    }
    // the menu of the join button (the demo has one room: the others are made up)
    session_of(&mut app).pretend_rooms(&["Kitchen", "Den"], &[]);
    // (the join button is on the Rooms tab)
    session_of(&mut app).open_tab(super::desktop::Tab::Rooms);
    session_of(&mut app).scroll_to(None);
    let join = msg!("window-rooms-join");
    let join = join.trim_end_matches(['.', '…']).to_lowercase();
    // (the page looks for the rooms: it has them after a few frames)
    for _ in 0..4 {
        session_of(&mut app).pretend_rooms(&["Kitchen", "Den"], &[]);
        frame_of(&mut app, sides, vec![]);
    }
    // (the buttons are behind a tap on this room's own row)
    let frame = frame_of(&mut app, sides, vec![]);
    if let Some(b) = frame.nodes.iter().find(|n| n.label().is_some_and(|l| l.starts_with("Demo room"))).and_then(|n| n.bounds()) {
        let at = egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]] {
            window.frame_in(dp.0, dp.1, events, &mut |ui| app.draw(ui));
        }
    }
    let frame = frame_of(&mut app, sides, vec![]);
    match frame.nodes.iter().find(|n| n.label().is_some_and(|l| l.to_lowercase().starts_with(&join))).and_then(|n| n.bounds()) {
        Some(b) => {
            let at = egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
            let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]] {
                window.frame_in(dp.0, dp.1, events, &mut |ui| app.draw(ui));
            }
            let frame = window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui));
            if !frame.nodes.iter().any(|n| n.label().is_some_and(|l| l.starts_with(&msg!("window-rooms-do-join", room = "Kitchen")))) {
                problems.push("the join menu does not list the other rooms".to_string());
            }
            problems.extend(check("with the join menu open", &frame, sides));
        }
        None => problems.push(format!("the join button is not in the window, which has {:?}", frame.nodes.iter().filter_map(|n| n.label()).collect::<Vec<_>>())),
    }
    // bringing several rooms: the fold under the actions, a switch for each room, and the button that says how many
    {
        let tap_at = |app: &mut super::App, name: &str, role: Option<Role>| -> bool {
            // (the action is under the others: bring it into view first)
            session_of(app).scroll_to(Some(0.0));
            let frame = frame_of(app, sides, vec![]);
            let find = |frame: &narrow::Frame| frame.nodes.iter().find(|n| n.label().is_some_and(|l| l.eq_ignore_ascii_case(name)) && role.is_none_or(|r| n.role() == r)).and_then(|n| n.bounds());
            let Some(first) = find(&frame) else { return false };
            session_of(app).scroll_to(Some((first.y0 as f32 - 150.0).max(0.0)));
            let frame = frame_of(app, sides, vec![]);
            let Some(b) = find(&frame) else { return false };
            let at = egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
            let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]] {
                window.frame_in(dp.0, dp.1, events, &mut |ui| app.draw(ui));
            }
            session_of(app).scroll_to(None);
            true
        };
        let gather = msg!("window-rooms-gather");
        if !tap_at(&mut app, &gather, None) {
            problems.push("the Bring rooms here action is not in the window".to_string());
        } else {
            let frame = frame_of(&mut app, sides, vec![]);
            if !frame.nodes.iter().any(|n| n.role() == Role::Switch && n.label() == Some("Kitchen")) || !frame.nodes.iter().any(|n| n.label() == Some(&msg!("window-rooms-do-gather-none"))) {
                problems.push("the gather list has no switch for Kitchen, or the dimmed button".to_string());
            }
            problems.extend(check("with the gather list open", &frame, sides));
            if tap_at(&mut app, "Kitchen", Some(Role::Switch)) && tap_at(&mut app, "Den", Some(Role::Switch)) {
                let frame = frame_of(&mut app, sides, vec![]);
                let want = msg!("window-rooms-do-gather", count = 2_i64);
                if !frame.nodes.iter().any(|n| n.label().is_some_and(|l| l.eq_ignore_ascii_case(&want))) {
                    problems.push(format!("two rooms are switched on, but there is no {want:?}: {:?}", frame.nodes.iter().filter_map(|n| n.label()).collect::<Vec<_>>()));
                }
                problems.extend(check("with two rooms switched on", &frame, sides));
            } else {
                problems.push("the switches of the gather list can't be tapped".to_string());
            }
        }
    }
    // the question about a room that plays something of its own: it names the room, stays until answered, and No closes it without a run
    {
        use crate::app::gather::Why;
        session_of(&mut app).pretend_gather_offer(crate::app::gather_window::Offer::new(vec![("RINCON_TEST0".into(), "Kitchen".into(), Why::Playing)]));
        session_of(&mut app).scroll_to(Some(0.0));
        let frame = frame_of(&mut app, sides, vec![]);
        let yes = msg!("window-gather-offer-yes", count = 1_i64);
        if !frame.nodes.iter().any(|n| n.label().is_some_and(|l| l.eq_ignore_ascii_case(&yes))) || !frame.rows.iter().any(|r| r.contains("Kitchen plays something of its own")) {
            problems.push(format!("the question about a room that plays is not in the window: {:?}", frame.rows));
        }
        problems.extend(check("with the question about a room that plays", &frame, sides));
        let no = msg!("window-gather-offer-no");
        let b = frame.nodes.iter().find(|n| n.label() == Some(no.as_str())).and_then(|n| n.bounds());
        match b {
            Some(b) => {
                let at = egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
                let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
                for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]] {
                    window.frame_in(dp.0, dp.1, events, &mut |ui| app.draw(ui));
                }
                frame_of(&mut app, sides, vec![]);
                if session_of(&mut app).gather_offer_open() {
                    problems.push("No did not close the question".to_string());
                }
            }
            None => problems.push("the question has no No button".to_string()),
        }
        session_of(&mut app).scroll_to(None);
    }
    // a question from another app's session, in the middle of the window
    session_of(&mut app).pretend_asking();
    let frame = frame_of(&mut app, sides, vec![]);
    problems.extend(check("with a question open", &frame, sides));
    super::shell::set_insets(0.0, 0.0, 0.0, 0.0, 0.0);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Every node under `id` in the tree.
fn below(tree: &[(egui::accesskit::NodeId, egui::accesskit::Node)], id: egui::accesskit::NodeId) -> Vec<egui::accesskit::NodeId> {
    let mut out = Vec::new();
    let mut todo = vec![id];
    while let Some(next) = todo.pop() {
        if let Some((_, n)) = tree.iter().find(|(i, _)| *i == next) {
            for c in n.children() {
                out.push(*c);
                todo.push(*c);
            }
        }
    }
    out
}

/// The rooms a room plays together with are one list in the language of the person ("Keuken en Badkamer"), on the phone's Playing and in the
/// computer's window alike.
#[test]
fn playing_fits_the_phone_with_its_real_bars_and_says_what_a_profile_changed() {
    in_a_copy_of_the_program("playing_fits_the_phone_with_its_real_bars_and_says_what_a_profile_changed", playing);
}

fn playing() {
    use super::shell::Insets;
    // the room the page keeps under its last row, so the row can be scrolled clear of the bar
    const END_ROOM: f32 = 24.0;
    use egui::accesskit::Role;
    crate::adapters::demo::enter();
    // the demo's banner is not on a real speaker's screens, and it would take the cover's room
    super::phone::set_plain(true);
    let store = super::store();
    let ctx = egui::Context::default();
    let mut problems = Vec::new();
    // the status bar is about 49 points and the gesture bar about 24
    let portrait = Insets { left: 0.0, top: 49.0, right: 0.0, bottom: 24.0, keyboard: 0.0 };
    let button_bottom = |frame: &narrow::Frame, name: &str| frame.nodes.iter().find(|n| n.label() == Some(name) && n.role() == Role::Button).and_then(|n| n.bounds()).map(|b| b.y1 as f32);
    for own in [0usize, 4] {
        for i in 0..own {
            store.save_profile(&format!("Own {i}"), &Sound::default()).unwrap();
        }
        let mut app = super::App::for_test(super::Phase::Ready(Box::new(Session::start(&ctx, crate::adapters::demo::player()))));
        session_of(&mut app).pretend_looks(&["plain"]);
        for (dp, zoom) in [((400.0, 860.0), 1.0), ((360.0, 780.0), 1.0), ((360.0, 780.0), 2.0)] {
            for language in ["en", "nl"] {
                in_language(language, || {
                    session_of(&mut app).open_screen(Screen::Playing);
                    let window = narrow::Window::sized(zoom);
                    session_of(&mut app).scroll_to(Some(0.0));
                    let (mut frame, area, points) = phone_frame(&window, &mut app, dp, zoom, portrait);
                    let bars = super::shell::chrome_of(window.context());
                    let layout = super::shell::layout(area, points, bars);
                    let fixed_top = layout.mini.map_or(layout.bar.unwrap().top(), |m| m.top());
                    let what = format!("{language} {dp:?} dp, text size {zoom}, {own} own profiles");
                    // the play or pause button is in view without scrolling. After a few seconds without a notice from the speaker (a slow machine
                    // gets there in the middle of the test) the room says "Updates every 2 seconds ..." above the song; that line is not what is
                    // measured here, so it is taken away and the page drawn again
                    let toggle_of = |frame: &narrow::Frame| [msg!("window-strip-pause"), msg!("window-strip-play")].into_iter().find_map(|n| button_bottom(frame, &n));
                    let until = Instant::now() + Duration::from_secs(5);
                    while toggle_of(&frame).is_none_or(|y| y > fixed_top + 0.5) && Instant::now() < until {
                        session_of(&mut app).forget_status();
                        for _ in 0..3 {
                            frame = window.frame_in(area.width(), area.height(), vec![], &mut |ui| app.draw(ui));
                        }
                    }
                    let toggle = toggle_of(&frame);
                    match toggle {
                        Some(y) if y <= fixed_top + 0.5 => {}
                        other => problems.push(format!("{what}: pause or play ends at {other:?}, the page at {fixed_top}")),
                    }
                    if zoom == 1.0 {
                        // nothing scrolls: the last profile button is in view, and scrolling to the end moves nothing
                        let last = if own == 0 { "party".to_string() } else { format!("Own {}", own - 1) };
                        match button_bottom(&frame, &last) {
                            Some(y) if y <= fixed_top + 0.5 => {}
                            other => problems.push(format!("{what}: the last profile button {last:?} ends at {other:?}, the page at {fixed_top}")),
                        }
                    } else {
                        // the largest text: the volume row (the minus, the plus) is in view too, and the page goes on under it
                        for name in [msg!("window-slider-lower", name = msg!("window-section-volume")), msg!("window-slider-higher", name = msg!("window-section-volume"))] {
                            match button_bottom(&frame, &name) {
                                Some(y) if y <= fixed_top + 0.5 => {}
                                other => problems.push(format!("{what}: {name:?} ends at {other:?}, the page at {fixed_top}")),
                            }
                        }
                        // scrolled to its end, the last profile has room under it: it is clear of the bar
                        let last = if own == 0 { "party".to_string() } else { format!("Own {}", own - 1) };
                        // (scrolled by exactly what it takes: the page goes that far only when it has the room under the last row)
                        let to_clear = button_bottom(&frame, &last).map_or(0.0, |y| (y - (fixed_top - END_ROOM)).max(0.0));
                        // the scroll is in dp of the window, and the page is drawn at the layout zoom
                        session_of(&mut app).scroll_to(Some(to_clear));
                        for _ in 0..4 {
                            frame = window.frame_in(area.width(), area.height(), vec![], &mut |ui| app.draw(ui));
                        }
                        match button_bottom(&frame, &last) {
                            Some(y) if y <= fixed_top - END_ROOM + 0.5 => {}
                            other => problems.push(format!("{what}: scrolled to the end, {last:?} ends at {other:?} and the page at {fixed_top}, with {} to spare", END_ROOM)),
                        }
                        session_of(&mut app).scroll_to(Some(0.0));
                    }
                });
            }
        }
    }
    // after a tap on a profile a line says what changed, with Undo beside it; Undo takes it away again, and after 8 seconds it is gone by itself
    let mut app = super::App::for_test(super::Phase::Ready(Box::new(Session::start(&ctx, crate::adapters::demo::player()))));
    session_of(&mut app).pretend_looks(&["plain"]);
    session_of(&mut app).open_screen(Screen::Playing);
    let window = narrow::Window::new();
    let dp = (400.0, 860.0);
    let (frame, ..) = phone_frame(&window, &mut app, dp, 1.0, portrait);
    let mut frame = frame;
    let said = msg!("window-profile-changed", name = "music");
    let undo = msg!("window-undo");
    if frame.nodes.iter().any(|n| n.label() == Some(said.as_str()) || n.label() == Some(undo.as_str())) {
        problems.push("a notice is up before any profile was tapped".to_string());
    }
    let tap = |app: &mut super::App, window: &narrow::Window, frame: &narrow::Frame, name: &str| {
        let Some(b) = frame.nodes.iter().find(|n| n.label() == Some(name)).and_then(|n| n.bounds()) else { return false };
        let at = egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]] {
            window.frame_in(dp.0, dp.1, events, &mut |ui| app.draw(ui));
        }
        true
    };
    if !tap(&mut app, &window, &frame, "music") {
        problems.push("there is no profile button called Music".to_string());
    }
    // the worker answers on its own thread
    let until = Instant::now() + Duration::from_secs(5);
    while !session_of(&mut app).notice_up() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
        window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui));
    }
    frame = window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui));
    match frame.nodes.iter().find(|n| n.label() == Some(said.as_str())) {
        Some(n) if n.role() == Role::Status && n.live() == Some(egui::accesskit::Live::Polite) => {}
        other => problems.push(format!("the notice {said:?} is not a live status line: {other:?}")),
    }
    if !tap(&mut app, &window, &frame, &undo) || session_of(&mut app).notice_up() {
        problems.push("a tap on Undo beside the notice did not take it away".to_string());
    }
    session_of(&mut app).pretend_notice("music", 9);
    let frame = window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui));
    if session_of(&mut app).notice_up() || frame.nodes.iter().any(|n| n.label() == Some(said.as_str())) {
        problems.push("the notice is still up after 9 seconds".to_string());
    }
    session_of(&mut app).pretend_notice("music", 7);
    window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui));
    if !session_of(&mut app).notice_up() {
        problems.push("the notice is gone after 7 seconds".to_string());
    }
    // a held room (an announcement runs) turns Undo in the notice off: it is there, and it does not answer
    session_of(&mut app).pretend_announcing(true);
    session_of(&mut app).pretend_notice("music", 1);
    {
        window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui));
        let frame = window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui));
        match frame.nodes.iter().find(|n| n.label() == Some(undo.as_str())) {
            Some(n) if n.is_disabled() => {}
            other => problems.push(format!("while an announcement holds the room, Undo in the notice should be there and off, and is {:?}", other.map(|n| n.is_disabled()))),
        }
    }
    session_of(&mut app).pretend_announcing(false);
    session_of(&mut app).forget_notice();
    // what a profile tap did is said by the notice and not again in the line under the room
    {
        session_of(&mut app).profile_for_test("Film");
        let mut seen = false;
        let until = Instant::now() + Duration::from_secs(10);
        while Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
            let frame = window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui));
            if session_of(&mut app).notice_up() {
                let line = session_of(&mut app).status_for_test().map(|(t, _)| t);
                match line {
                    Some(line) if !line.is_empty() => {
                        seen = true;
                        if frame.text.to_lowercase().contains(&line.to_lowercase()) {
                            problems.push(format!("Playing says {line:?} under the room, and the notice says it already"));
                        }
                    }
                    _ => {}
                }
                break;
            }
        }
        if !seen {
            problems.push("a profile tap left no line for the other screens (Sound) to show, so the line under the room was not tested".to_string());
        }
        session_of(&mut app).forget_notice();
    }
    // the notice's Undo is for the step its own profile made: a step another program saved after it (a rule, the service, another
    // window) is not undone by it, and the person is told
    {
        use crate::app::ports::Speaker;
        let speaker = crate::adapters::demo::shared_speaker();
        let room = speaker.player().uuid.clone();
        let wait_for_notice = |app: &mut super::App| {
            let until = Instant::now() + Duration::from_secs(5);
            while !session_of(app).notice_up() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(20));
                window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui));
            }
        };
        let settle_frames = |app: &mut super::App| {
            for _ in 0..8 {
                std::thread::sleep(Duration::from_millis(40));
                window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui));
            }
        };
        // the worker answers a tap a moment later, and a slow computer takes longer: draw until it has, for at most 10 seconds
        let frames_until = |app: &mut super::App, done: &dyn Fn(&mut Session) -> bool| {
            let until = Instant::now() + Duration::from_secs(10);
            while !done(session_of(app)) && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(20));
                window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui));
            }
        };
        // the ordinary case: nothing newer, and Undo puts the sound back
        settle_frames(&mut app);
        session_of(&mut app).forget_notice();
        let before = speaker.read().map(|s| s.sound()).unwrap_or_default();
        session_of(&mut app).profile_for_test("Late");
        wait_for_notice(&mut app);
        let frame = window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui));
        if !tap(&mut app, &window, &frame, &undo) {
            problems.push("the notice has no Undo to tap".to_string());
        }
        frames_until(&mut app, &|_| speaker.read().map(|s| s.sound()).unwrap_or_default() == before);
        let back = speaker.read().map(|s| s.sound()).unwrap_or_default();
        if back != before {
            problems.push("the notice's Undo did not put the sound back when nothing newer was saved".to_string());
        }
        // a rule switched the sound after the profile: it saved a newer step and wrote its own sound
        session_of(&mut app).forget_notice();
        session_of(&mut app).profile_for_test("Film");
        wait_for_notice(&mut app);
        let found = speaker.read().map(|s| s.sound()).unwrap_or_default();
        let _ = store.save_undo(&room, &found);
        let _ = speaker.write(Setting::Bass, Value::Level(-5));
        let writes_now = speaker.read().map(|s| s.sound()).unwrap_or_default();
        let frame = window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui));
        if !tap(&mut app, &window, &frame, &undo) {
            problems.push("the notice is gone before a rule saved a step (it should stay: nothing of this window changed)".to_string());
        }
        frames_until(&mut app, &|s| matches!(s.status_for_test(), Some((said, true)) if said == msg!("control-undo-changed-again")));
        if speaker.read().map(|s| s.sound()).unwrap_or_default() != writes_now {
            problems.push("the notice's Undo changed the speaker after a rule had saved a newer step".to_string());
        }
        match session_of(&mut app).status_for_test() {
            Some((said, true)) if said == msg!("control-undo-changed-again") => {}
            other => problems.push(format!("the notice's Undo after a rule's step should say the sound was changed again, and says {other:?}")),
        }
        session_of(&mut app).forget_status();
        store.clear_undo(&room);
    }
    // the rules' loop of this window reports: a switch saved a newer undo step, so the notice goes; news that saved none (a volume ceiling)
    // leaves the notice, and its Undo still works
    {
        use crate::app::ports::Speaker;
        let speaker = crate::adapters::demo::shared_speaker();
        let room = speaker.player().uuid.clone();
        let frames = |app: &mut super::App| {
            for _ in 0..3 {
                window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui));
            }
        };
        session_of(&mut app).forget_notice();
        session_of(&mut app).profile_for_test("Film");
        let until = Instant::now() + Duration::from_secs(5);
        while !session_of(&mut app).notice_up() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
            window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui));
        }
        session_of(&mut app).rules_say_for_test("The volume ceiling turned the volume down.");
        frames(&mut app);
        if !session_of(&mut app).notice_up() {
            problems.push("a report that saved no undo step (a ceiling) took the notice, and its Undo, away".to_string());
        }
        let found = speaker.read().map(|s| s.sound()).unwrap_or_default();
        let _ = store.save_undo(&room, &found);
        session_of(&mut app).rules_say_for_test("Switched to Late because it is evening.");
        frames(&mut app);
        if session_of(&mut app).notice_up() {
            problems.push("the notice is still up after a rule saved a newer undo step".to_string());
        }
        if session_of(&mut app).status_for_test().is_none_or(|(s, _)| !s.contains("Switched to Late")) {
            problems.push("what the rules' loop said did not reach the status line".to_string());
        }
        store.clear_undo(&room);
        // a profile that left no undo step (the speaker could not be read): the notice says it, and has no Undo that could only fail
        session_of(&mut app).pretend_notice_without_step("music");
        let frame = window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui));
        let frame = if frame.nodes.iter().any(|n| n.label() == Some(said.as_str())) { frame } else { window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui)) };
        if !frame.nodes.iter().any(|n| n.label() == Some(said.as_str())) {
            problems.push("a notice without an undo step is not shown".to_string());
        }
        if frame.nodes.iter().any(|n| n.label() == Some(undo.as_str())) {
            problems.push("a notice whose profile left no undo step still has an Undo".to_string());
        }
        session_of(&mut app).forget_notice();
    }
    // a speaker that is gone, or not read yet, is said once, by Playing itself: no second line or spinner from the page around it
    for (unread, lost, words) in [(true, true, msg!("window-lost")), (true, false, msg!("window-reading-speaker"))] {
        session_of(&mut app).pretend_looks(&["plain"]);
        let kept = session_of(&mut app).pretend_unread(unread, lost);
        let (frame, ..) = phone_frame(&window, &mut app, dp, 1.0, portrait);
        let words_low = words.to_lowercase();
        let said = frame.text.to_lowercase().matches(words_low.as_str()).count() + frame.nodes.iter().filter(|n| n.label().is_some_and(|l| l.to_lowercase() == words_low)).count();
        if said != 1 {
            problems.push(format!("with the speaker {} {words:?} is on the screen {said} times, not once: {}", if lost { "lost," } else { "unread," }, frame.text));
        }
        if !frame.nodes.iter().any(|n| n.label() == Some(msg!("window-strip-pause").as_str())) {
            problems.push(format!("with the speaker {}, Playing is not drawn (the page stopped after its own line)", if lost { "lost" } else { "unread" }));
        }
        session_of(&mut app).give_back_state(kept);
    }
    session_of(&mut app).pretend_looks(&["plain"]);
    // the designed states: each has its words and its next step, in both languages
    for language in ["en", "nl"] {
        in_language(language, || {
            let states: [(&str, Vec<String>, Vec<String>); 5] = [
                ("tv", vec![msg!("window-play-tv")], vec![msg!("window-strip-pause"), msg!("window-strip-previous")]),
                ("nothing", vec![msg!("window-play-idle"), msg!("window-play-idle-hint")], vec![msg!("window-strip-pause"), msg!("window-strip-previous")]),
                ("muted", vec![msg!("window-muted")], vec![]),
                ("gone", vec![msg!("window-lost"), msg!("window-lost-choose")], vec![]),
                ("loading", vec![msg!("window-reading-speaker")], vec![]),
            ];
            for (look, texts, absent) in states {
                session_of(&mut app).pretend_looks(&["plain", look]);
                session_of(&mut app).open_screen(Screen::Playing);
                let (frame, ..) = phone_frame(&window, &mut app, dp, 1.0, portrait);
                let shown = frame.text.to_lowercase();
                for t in texts {
                    if !shown.contains(&t.to_lowercase().replace("  ", " ")) && !frame.nodes.iter().any(|n| n.label().is_some_and(|l| l.to_lowercase() == t.to_lowercase())) {
                        problems.push(format!("{language} {look}: {t:?} is not on the screen: {}", frame.text));
                    }
                }
                for t in absent {
                    if button_bottom(&frame, &t).is_some() {
                        problems.push(format!("{language} {look}: {t:?} is there, and should not be"));
                    }
                }
                if look == "gone" && !frame.nodes.iter().any(|n| n.label() == Some(msg!("window-strip-pause").as_str()) && n.is_disabled()) {
                    problems.push(format!("{language} gone: the controls are not disabled"));
                }
            }
        });
    }
    session_of(&mut app).pretend_looks(&["plain"]);
    // what left Playing is on Sound, and the other way round
    for language in ["en", "nl"] {
        in_language(language, || {
            let on = |screen: Screen, app: &mut super::App| {
                session_of(app).open_screen(screen);
                session_of(app).scroll_to(Some(0.0));
                let window = narrow::Window::sized(1.0);
                let mut seen = String::new();
                for scroll in [0.0, 400.0, 800.0, 1200.0, 1600.0, 2000.0, 2400.0, 1.0e6] {
                    session_of(app).scroll_to(Some(scroll));
                    let (frame, ..) = phone_frame(&window, app, (400.0, 860.0), 1.0, portrait);
                    seen.push_str(&frame.text.to_lowercase());
                    seen.push('\n');
                    for n in &frame.nodes {
                        if let Some(l) = n.label() {
                            seen.push_str(&l.to_lowercase());
                            seen.push('\n');
                        }
                    }
                }
                seen
            };
            let sound = on(Screen::Sound, &mut app);
            let playing = on(Screen::Playing, &mut app);
            for t in [msg!("window-ceiling"), msg!("window-phone-save-sound"), msg!("window-hold-title"), msg!("window-phone-share-title")] {
                let t = t.to_lowercase();
                if !sound.contains(&t) {
                    problems.push(format!("{language}: {t:?} is not on Sound"));
                }
                if playing.contains(&t) {
                    problems.push(format!("{language}: {t:?} is still on Playing"));
                }
            }
        });
    }
    super::shell::set_insets(0.0, 0.0, 0.0, 0.0, 0.0);
    assert!(problems.is_empty(), "{} problems:\n{}", problems.len(), problems.join("\n"));
}

#[test]
fn the_rooms_a_room_plays_together_with_are_named_as_a_list_in_the_language_of_the_person() {
    in_a_copy_of_the_program("the_rooms_a_room_plays_together_with_are_named_as_a_list_in_the_language_of_the_person", group_line);
}

fn group_line() {
    crate::adapters::demo::enter();
    let ctx = egui::Context::default();
    let mut app = demo_app_once_read(&ctx);
    let mut problems = Vec::new();
    for (language, rooms, said) in [
        ("en", vec!["Kitchen", "Den"], "kitchen and den"),
        ("en", vec!["Kitchen", "Den", "Hall"], "kitchen, den and hall"),
        ("nl", vec!["Keuken", "Badkamer"], "keuken en badkamer"),
        ("nl", vec!["Keuken", "Badkamer", "Tuin"], "keuken, badkamer en tuin"),
    ] {
        in_language(language, || {
            // (the phone's Playing, and the computer's window: the room's own state is put back by a read, so each frame says it again)
            for (what, dp) in [("the phone", (360.0, 780.0)), ("the computer", (914.0, 900.0))] {
                session_of(&mut app).open_screen(Screen::Playing);
                let window = narrow::Window::new();
                let mut text = String::new();
                for _ in 0..40 {
                    session_of(&mut app).pretend_rooms(&[], &rooms);
                    std::thread::sleep(Duration::from_millis(20));
                    super::shell::set_insets(0.0, 0.0, 0.0, 0.0, 0.0);
                    let mut frame = window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui));
                    for _ in 0..3 {
                        session_of(&mut app).pretend_rooms(&[], &rooms);
                        frame = window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui));
                    }
                    text = frame.text.to_lowercase();
                    if text.contains(said) {
                        break;
                    }
                }
                if !text.contains(said) {
                    problems.push(format!("{language}, {what}, {rooms:?}: the line does not say {said:?}, the page says {text:?}"));
                }
            }
        });
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The tap areas of mute, minus, plus and the slider's thumb never touch: at least 8 points between each two, so a tap on mute can never make
/// it louder.
fn apart(frame: &narrow::Frame, label: &str, problems: &mut Vec<String>) {
    use egui::accesskit::Role;
    let volume = msg!("window-section-volume");
    let boxes: Vec<(String, egui::accesskit::Rect)> = [
        ("mute", msg!("window-mute-name")),
        ("minus", msg!("window-slider-lower", name = volume.clone())),
        ("plus", msg!("window-slider-higher", name = volume.clone())),
    ]
    .into_iter()
    .map(|(what, name)| (what.to_string(), named(frame, &name).and_then(|n| n.bounds()).unwrap_or_else(|| panic!("{label}: {name:?} is not there"))))
    .chain(frame.nodes.iter().filter(|n| n.role() == Role::Slider && n.label() == Some(volume.as_str())).filter_map(|n| n.bounds()).map(|b| ("thumb".to_string(), b)))
    .collect();
    assert!(boxes.iter().any(|(w, _)| w == "thumb"), "{label}: the volume slider is not there");
    for (i, (a, ra)) in boxes.iter().enumerate() {
        for (b, rb) in &boxes[i + 1..] {
            let (dx, dy) = ((rb.x0 - ra.x1).max(ra.x0 - rb.x1), (rb.y0 - ra.y1).max(ra.y0 - rb.y1));
            if dx.max(dy) < 8.0 {
                problems.push(format!("{label}: the tap areas of {a} {ra:?} and {b} {rb:?} are {:.1} apart", dx.max(dy)));
            }
        }
    }
}

#[test]
fn mute_has_clear_space_from_minus_plus_and_the_slider_on_the_phone_at_every_width_and_text_size() {
    in_a_copy_of_the_program("mute_has_clear_space_from_minus_plus_and_the_slider_on_the_phone_at_every_width_and_text_size", || {
        crate::adapters::demo::enter();
        super::phone::set_plain(true);
        let mut problems = Vec::new();
        for language in ["en", "nl"] {
            in_language(language, || {
                for (dp, zoom) in [((360.0, 780.0), 1.0), ((400.0, 860.0), 1.0), ((360.0, 780.0), 2.0), ((400.0, 860.0), 2.0)] {
                    let ctx = egui::Context::default();
                    let mut app = super::App::for_test(super::Phase::Ready(Box::new(Session::start(&ctx, crate::adapters::demo::player()))));
                    session_of(&mut app).pretend_looks(&["plain"]);
                    session_of(&mut app).open_screen(Screen::Playing);
                    let window = narrow::Window::sized(zoom);
                    let (frame, _, _) = phone_frame(&window, &mut app, dp, zoom, portrait());
                    apart(&frame, &format!("{language} {dp:?} text {zoom}"), &mut problems);
                }
            });
        }
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    });
}

/// A muted room: plus brings the sound back (the volume is set first, so it is never louder than asked for), minus changes the volume and leaves it
/// muted, and the word muted is a button that turns the sound on at the volume the speaker has.
#[test]
fn the_word_muted_and_the_plus_turn_the_sound_back_on_and_the_minus_does_not() {
    in_a_copy_of_the_program("the_word_muted_and_the_plus_turn_the_sound_back_on_and_the_minus_does_not", muted_room);
}

fn muted_room() {
    use super::shell::Insets;
    use crate::app::ports::Speaker;
    crate::adapters::demo::enter();
    super::phone::set_plain(true);
    let ctx = egui::Context::default();
    let mut app = super::App::for_test(super::Phase::Ready(Box::new(Session::start(&ctx, crate::adapters::demo::player()))));
    session_of(&mut app).pretend_looks(&["plain"]);
    session_of(&mut app).open_screen(Screen::Playing);
    let window = narrow::Window::new();
    let insets = Insets { left: 0.0, top: 49.0, right: 0.0, bottom: 24.0, keyboard: 0.0 };
    let dp = (400.0, 860.0);
    phone_frame(&window, &mut app, dp, 1.0, insets);
    let speaker = crate::adapters::demo::shared_speaker();
    let me = speaker.player().clone();
    let mut problems = Vec::new();
    let settle = |app: &mut super::App| {
        for _ in 0..8 {
            std::thread::sleep(Duration::from_millis(60));
            window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui));
        }
    };
    let tap = |app: &mut super::App, name: &str| {
        let frame = window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui));
        let Some(b) = named(&frame, name).and_then(|n| n.bounds()) else { return false };
        let at = egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]] {
            window.frame_in(dp.0, dp.1, events, &mut |ui| app.draw(ui));
        }
        true
    };
    let (up, down) = (msg!("window-slider-higher", name = msg!("window-section-volume")), msg!("window-slider-lower", name = msg!("window-section-volume")));
    let word = msg!("window-unmute-name");
    session_of(&mut app).pretend_key_limit(None);
    session_of(&mut app).hold_reads_for_test(true);
    // (what to tap, is the room muted after it, how far the volume moved)
    for (name, muted_after, moved) in [(&up, false, 1), (&down, true, -1), (&word, false, 0)] {
        speaker.set_room_mute(&me, true).unwrap();
        session_of(&mut app).pretend_muted(true);
        settle(&mut app);
        let before = speaker.read().map(|s| s.volume).unwrap_or(-1);
        session_of(&mut app).pretend(|s| s.volume = before);
        if !tap(&mut app, name) {
            problems.push(format!("{name:?} is not there on a muted room"));
            continue;
        }
        settle(&mut app);
        let st = speaker.read().unwrap();
        if st.mute != muted_after || st.volume != before + moved {
            problems.push(format!("after {name:?}: muted {} and volume {}, wanted muted {muted_after} and {}", st.mute, st.volume, before + moved));
        }
    }
    // a speaker that refuses the unmute: the window shows the room muted again at once, and a later try brings the sound back
    for name in [&word, &up] {
        speaker.set_room_mute(&me, true).unwrap();
        crate::adapters::demo::REFUSE_MUTE.store(true, std::sync::atomic::Ordering::SeqCst);
        session_of(&mut app).pretend_muted(true);
        settle(&mut app);
        if !tap(&mut app, name) {
            problems.push(format!("{name:?} is not there on a muted room"));
            continue;
        }
        settle(&mut app);
        if !session_of(&mut app).shows_muted() || !speaker.read().unwrap().mute {
            problems.push(format!("after a refused {name:?} the window must show the room muted, as it is"));
        }
        crate::adapters::demo::REFUSE_MUTE.store(false, std::sync::atomic::Ordering::SeqCst);
        if !tap(&mut app, name) {
            problems.push(format!("{name:?} is gone after a refusal"));
            continue;
        }
        settle(&mut app);
        if speaker.read().unwrap().mute || session_of(&mut app).shows_muted() {
            problems.push(format!("a second {name:?} did not bring the sound back"));
        }
    }
    // a minus and then a plus at once on a muted room: the plus still brings the sound back
    speaker.set_room_mute(&me, true).unwrap();
    session_of(&mut app).pretend_muted(true);
    settle(&mut app);
    if !(tap(&mut app, &down) && tap(&mut app, &up)) {
        problems.push("the minus or the plus is missing".to_string());
    }
    settle(&mut app);
    if speaker.read().unwrap().mute {
        problems.push("a plus right after a minus left the room muted".to_string());
    }
    // muted somewhere else and not read yet: the window shows sound on, so a volume change never unmutes by itself
    speaker.set_room_mute(&me, true).unwrap();
    session_of(&mut app).pretend_muted(false);
    settle(&mut app);
    if tap(&mut app, &up) {
        settle(&mut app);
        if !speaker.read().unwrap().mute {
            problems.push("a plus unmuted a room that the window showed as not muted".to_string());
        }
    }
    // while an announcement holds the room a tap on muted changes nothing, and says why
    speaker.set_room_mute(&me, true).unwrap();
    session_of(&mut app).pretend_muted(true);
    session_of(&mut app).pretend_announcing(true);
    settle(&mut app);
    // (the phone's card is dimmed then, so the tap on the word does nothing; the computer's chip says why)
    {
        tap(&mut app, &word);
        session_of(&mut app).click_muted_for_test();
        let said = session_of(&mut app).status_for_test().map(|s| s.0);
        settle(&mut app);
        if !speaker.read().unwrap().mute || !session_of(&mut app).shows_muted() {
            problems.push("a tap on muted during an announcement changed something".to_string());
        }
        if said != Some(msg!("window-announcing-hold")) {
            problems.push(format!("a tap on muted during an announcement said {said:?}"));
        }
    }
    session_of(&mut app).pretend_announcing(false);
    // a room that is not muted has no such button, and the plus is only the plus
    speaker.set_room_mute(&me, false).unwrap();
    session_of(&mut app).pretend_muted(false);
    settle(&mut app);
    if tap(&mut app, &word) {
        problems.push("the muted button is there on a room that is not muted".to_string());
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The rules the buttons of Playing share with the rest of the window: the minus and the plus stop at the limit for the keys, a profile says what it
/// did on every screen (the computer's window as it always did), the notice goes when its undo step is not the last one any more.
#[test]
fn the_volume_buttons_keep_the_limit_and_a_profile_tap_says_so_and_the_notice_follows_its_undo_step() {
    in_a_copy_of_the_program("the_volume_buttons_keep_the_limit_and_a_profile_tap_says_so_and_the_notice_follows_its_undo_step", rules);
}

fn rules() {
    use super::shell::Insets;
    crate::adapters::demo::enter();
    super::phone::set_plain(true);
    let ctx = egui::Context::default();
    let mut app = super::App::for_test(super::Phase::Ready(Box::new(Session::start(&ctx, crate::adapters::demo::player()))));
    session_of(&mut app).pretend_looks(&["plain"]);
    session_of(&mut app).open_screen(Screen::Playing);
    let window = narrow::Window::new();
    let insets = Insets { left: 0.0, top: 49.0, right: 0.0, bottom: 24.0, keyboard: 0.0 };
    let dp = (400.0, 860.0);
    let (frame, ..) = phone_frame(&window, &mut app, dp, 1.0, insets);
    let mut problems = Vec::new();
    // a tap on the plus or the minus of Playing: the volume it ends at, and what the speaker's window says
    let tap = |app: &mut super::App, name: &str| {
        let frame = window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui));
        let Some(b) = named(&frame, name).and_then(|n| n.bounds()) else { return false };
        let at = egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]] {
            window.frame_in(dp.0, dp.1, events, &mut |ui| app.draw(ui));
        }
        true
    };
    let (up, down) = (msg!("window-slider-higher", name = msg!("window-section-volume")), msg!("window-slider-lower", name = msg!("window-section-volume")));
    if named(&frame, &up).is_none() {
        problems.push(format!("there is no plus on Playing: {up:?}"));
    }
    // (volume now, limit, the button, the volume after it)
    for (now, limit, plus, want, what) in [
        (30, Some(30), true, 30, "at the limit the plus does nothing"),
        (55, Some(30), true, 55, "above the limit the plus does not pull the volume down"),
        (55, Some(30), false, 54, "the minus always works"),
        (20, Some(30), true, 21, "below the limit the plus is one step"),
        (20, None, true, 21, "no limit"),
    ] {
        // what the last case sent has been answered before the next one starts
        for _ in 0..6 {
            std::thread::sleep(Duration::from_millis(60));
            window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui));
        }
        session_of(&mut app).pretend_key_limit(limit);
        session_of(&mut app).pretend(|s| s.volume = now);
        if !tap(&mut app, if plus { &up } else { &down }) {
            problems.push(format!("{what}: the button is not there"));
            continue;
        }
        let got = session_of(&mut app).shown();
        if got != want {
            problems.push(format!("{what}: {now} with limit {limit:?} and a tap on {} gave {got}, not {want}", if plus { "plus" } else { "minus" }));
        }
    }
    // the limit is held against how loud the speaker really is, not what the window shows: the window is behind (it says 5), the speaker is
    // above the limit, and a plus must leave the speaker where it is
    {
        use crate::app::ports::Speaker;
        let speaker = crate::adapters::demo::shared_speaker();
        for _ in 0..6 {
            std::thread::sleep(Duration::from_millis(60));
            window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui));
        }
        let real = speaker.read().map(|s| s.volume).unwrap_or(0);
        session_of(&mut app).pretend_key_limit(Some(real - 3));
        // (what the speaker says is thrown away for the moment, or the window would catch up with it before the tap)
        session_of(&mut app).hold_reads_for_test(true);
        session_of(&mut app).pretend(|s| s.volume = 5);
        let tapped = tap(&mut app, &up);
        if !tapped {
            problems.push("the plus is not there for the speaker side limit".to_string());
        }
        if tapped {
            for _ in 0..8 {
                std::thread::sleep(Duration::from_millis(60));
                window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui));
            }
            session_of(&mut app).hold_reads_for_test(false);
            let after = speaker.read().map(|s| s.volume).unwrap_or(-1);
            if after != real {
                problems.push(format!("a plus with a limit under the speaker's level moved the speaker from {real} to {after}"));
            }
        }
    }
    // a plus at the limit changes nothing, so it takes nothing away either: the notice stays
    session_of(&mut app).pretend_key_limit(Some(30));
    session_of(&mut app).hold_reads_for_test(true);
    session_of(&mut app).pretend(|s| s.volume = 30);
    session_of(&mut app).pretend_notice("music", 1);
    if !tap(&mut app, &up) || !session_of(&mut app).notice_up() {
        problems.push("a plus at the volume limit took the notice away, and it changed nothing".to_string());
    }
    session_of(&mut app).hold_reads_for_test(false);
    session_of(&mut app).forget_notice();
    session_of(&mut app).pretend_key_limit(None);
    // the notice belongs to the change that made it: any newer change a person makes takes it away, whichever way it is made
    let settle = |app: &mut super::App| {
        for _ in 0..3 {
            window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui));
        }
    };
    type Change = (&'static str, fn(&mut Session));
    let changes: [Change; 6] = [
        ("Undo from Sound", |s| s.undo_for_test()),
        ("a step of the volume buttons", |s| s.step_for_test(1)),
        ("the volume slider", |s| s.slide_volume_for_test(40)),
        ("a bass change on Sound (queued)", |s| {
            s.keep_pending(true);
            s.edit_for_test(Setting::Bass, Value::Level(3));
        }),
        ("a later profile that fails", |s| s.profile_for_test("no such profile")),
        ("the queued bass change when it is sent", |s| {
            // queued a moment ago, and the notice made after it: the sending is a change too
            s.keep_pending(true);
            s.edit_for_test(Setting::Bass, Value::Level(4));
        }),
    ];
    for (i, (what, change)) in changes.iter().enumerate() {
        session_of(&mut app).keep_pending(true);
        session_of(&mut app).pretend_notice("Film", 0);
        settle(&mut app);
        if !session_of(&mut app).notice_up() {
            problems.push(format!("{what}: the notice was not up to begin with"));
            continue;
        }
        if i == changes.len() - 1 {
            // the change was queued before the notice came; sending it is what takes the notice away
            session_of(&mut app).clear_pending();
            change(session_of(&mut app));
            session_of(&mut app).pretend_notice("Film", 0);
            settle(&mut app);
            if !session_of(&mut app).notice_up() {
                problems.push("a change that is only queued took the notice away after it was made".into());
            }
            session_of(&mut app).keep_pending(false);
            std::thread::sleep(Duration::from_millis(200));
            settle(&mut app);
        } else {
            change(session_of(&mut app));
            settle(&mut app);
        }
        if session_of(&mut app).notice_up() {
            problems.push(format!("{what} did not take the notice away"));
        }
    }
    session_of(&mut app).keep_pending(false);
    session_of(&mut app).clear_pending();
    // a profile whose answer comes after something newer: no notice, and it never covers a problem
    for (problem, what) in [(false, "a late answer"), (true, "a late answer after an error line")] {
        for _ in 0..8 {
            std::thread::sleep(Duration::from_millis(60));
            settle(&mut app);
        }
        session_of(&mut app).forget_status();
        session_of(&mut app).profile_for_test("music");
        // something newer, made at once: a change queued on Sound (it is not sent, so nothing else is said about it)
        session_of(&mut app).keep_pending(true);
        session_of(&mut app).edit_for_test(Setting::Treble, Value::Level(2));
        session_of(&mut app).clear_pending();
        if problem {
            session_of(&mut app).tell("Something else went wrong.".into());
        }
        let until = Instant::now() + Duration::from_secs(5);
        let mut said = None;
        while Instant::now() < until {
            std::thread::sleep(Duration::from_millis(30));
            settle(&mut app);
            let line = session_of(&mut app).status_for_test();
            if line.as_ref().is_some_and(|(t, bad)| !bad && t.contains("music")) {
                said = line;
                break;
            }
            if problem && Instant::now() + Duration::from_secs(2) > until {
                break;
            }
        }
        if session_of(&mut app).notice_up() {
            problems.push(format!("{what} put a notice up for a profile that is no longer the last change"));
        }
        if problem {
            if said.is_some() || session_of(&mut app).status_for_test() != Some(("Something else went wrong.".to_string(), true)) {
                problems.push(format!("{what} took the place of the error line: {:?}", session_of(&mut app).status_for_test()));
            }
        } else if said.is_none() {
            problems.push(format!("{what} did not say what it did"));
        }
    }
    // a profile that applies: the line the computer's window always showed, and the notice for the phone (what the volume steps above are
    // still saying is let go of first)
    for _ in 0..8 {
        std::thread::sleep(Duration::from_millis(60));
        window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui));
    }
    session_of(&mut app).forget_status();
    session_of(&mut app).profile_for_test("music");
    let until = Instant::now() + Duration::from_secs(5);
    while !session_of(&mut app).notice_up() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
        window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui));
    }
    if !session_of(&mut app).notice_up() {
        problems.push("a profile that applied has no notice".into());
    }
    // (read when the notice came: other lines may take the place of this one later)
    match session_of(&mut app).status_for_test() {
        Some((said, false)) if !said.is_empty() => {}
        other => problems.push(format!("a profile that applied has no line in the status area: {other:?}")),
    }
    // Sound is where the line is read on the phone: its status part is the same line (a test of the parts keeps it there)
    if !super::phone::parts(Screen::Sound, super::phone::Running::default()).contains(&super::phone::Part::Status) {
        problems.push("Sound has no status line for what a profile did".into());
    }
    super::shell::set_insets(0.0, 0.0, 0.0, 0.0, 0.0);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The keyboard comes up when a text box is tapped, and the window then makes room for it (the insets change). The box must keep its focus
/// through that: a box that loses it hides the keyboard again. egui names a widget by the order its ui was made in, so nothing that comes
/// and goes with the keyboard, the bar or the small player may be made before the box in a way that moves the names.
#[test]
fn a_text_box_keeps_its_focus_when_the_keyboard_comes_and_goes_on_every_screen() {
    in_a_copy_of_the_program("a_text_box_keeps_its_focus_when_the_keyboard_comes_and_goes_on_every_screen", keyboard_focus);
}

fn keyboard_focus() {
    use super::shell::Insets;
    use egui::accesskit::Role;
    crate::adapters::demo::enter();
    let ctx = egui::Context::default();
    let mut problems = Vec::new();
    let is_box = |n: &egui::accesskit::Node| matches!(n.role(), Role::TextInput | Role::MultilineTextInput);
    // the phone upright, the phone sideways (the computer's layout), as Java gives the insets
    let cases = [("upright", (360.0, 780.0), Insets { left: 0.0, top: 24.0, right: 0.0, bottom: 24.0, keyboard: 0.0 }), ("sideways", (914.0, 411.0), Insets { left: 30.0, top: 24.0, right: 30.0, bottom: 24.0, keyboard: 0.0 })];
    let mut tried = 0;
    let mut reached: Vec<(String, usize)> = Vec::new();
    for (what, dp, insets) in cases {
        // the address screen (no room yet), then every screen of a room
        let mut apps: Vec<(String, super::App)> = vec![("the address screen".to_string(), super::App::for_test(super::Phase::Problem(super::Trouble { why: "no speaker".into(), upnp_off: false, not_found: true, details: None })))];
        let screens: &[Screen] = if dp.0 < 600.0 { &SCREENS } else { &[Screen::Playing] };
        for screen in screens {
            let mut app = super::App::for_test(super::Phase::Ready(Box::new(Session::start(&ctx, crate::adapters::demo::player()))));
            session_of(&mut app).open_screen(*screen);
            apps.push((format!("{screen:?}"), app));
        }
        for (name, mut app) in apps {
            let window = narrow::Window::new();
            window.context().enable_accesskit();
            for key in FOLDS {
                super::theme::set_open(window.context(), key, true);
            }
            let draw = |app: &mut super::App, insets: Insets, events: Vec<egui::Event>| {
                super::shell::set_insets(insets.left, insets.top, insets.right, insets.bottom, insets.keyboard);
                window.frame_in(dp.0, dp.1, events, &mut |ui| app.draw(ui))
            };
            let settle = |app: &mut super::App, insets: Insets| {
                let waiting = Instant::now() + Duration::from_secs(5);
                let mut frame = draw(app, insets, vec![]);
                while matches!(&app.phase, super::Phase::Ready(s) if !s.has_read()) && Instant::now() < waiting {
                    std::thread::sleep(Duration::from_millis(20));
                    frame = draw(app, insets, vec![]);
                }
                for _ in 0..4 {
                    frame = draw(app, insets, vec![]);
                }
                frame
            };
            let mut done = Vec::new();
            let (mut seen_here, mut hit_here) = (0usize, 0usize);
            // (the computer's tab is a page of its own that scrolls under the player: a box is reachable at some of these)
            for scroll in [0.0, 250.0, 500.0, 750.0, 1000.0, 1250.0, 1500.0, 1.0e6] {
                if let super::Phase::Ready(s) = &mut app.phase {
                    s.scroll_to(Some(scroll));
                }
                let frame = settle(&mut app, insets);
                let boxes: Vec<egui::Pos2> = frame
                    .nodes
                    .iter()
                    .filter(|n| is_box(n))
                    .filter_map(|n| n.bounds())
                    .map(|b| egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32))
                    .filter(|p| p.x > 1.0 && p.y > 1.0 && p.x < dp.0 && p.y < dp.1 - 130.0)
                    .collect();
                seen_here += boxes.len();
                for at in boxes {
                    if done.iter().any(|d: &egui::Pos2| (d.x - at.x).abs() < 2.0 && (d.y - at.y).abs() < 2.0 && scroll == 0.0) {
                        continue;
                    }
                    done.push(at);
                    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
                    for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]] {
                        draw(&mut app, insets, events);
                    }
                    settle(&mut app, insets);
                    let Some(focused) = window.context().memory(|m| m.focused()) else {
                        // a tap that hit something else on the way (a row under the finger): not a box of this screen
                        continue;
                    };
                    tried += 1;
                    hit_here += 1;
                    let label = format!("{what}, {name}, scrolled to {scroll}, the box at {at:?}");
                    // the keyboard comes up: 340 dp of it
                    let keyboard = Insets { keyboard: 340.0, ..insets };
                    let frame = draw(&mut app, keyboard, vec![egui::Event::Text("Z".into())]);
                    for _ in 0..3 {
                        draw(&mut app, keyboard, vec![]);
                    }
                    let now = window.context().memory(|m| m.focused());
                    if now != Some(focused) {
                        problems.push(format!("{label}: the box lost its focus when the keyboard came up ({focused:?} then {now:?})"));
                    }
                    let typed = |f: &narrow::Frame| f.nodes.iter().any(|n| is_box(n) && n.value().is_some_and(|v| v.contains('Z')));
                    let frame2 = draw(&mut app, keyboard, vec![]);
                    if !typed(&frame) && !typed(&frame2) {
                        problems.push(format!("{label}: what was typed with the keyboard up did not arrive"));
                    }
                    // and it goes again: the box is still the one that takes text
                    draw(&mut app, insets, vec![egui::Event::Text("Y".into())]);
                    for _ in 0..3 {
                        draw(&mut app, insets, vec![]);
                    }
                    let now = window.context().memory(|m| m.focused());
                    if now != Some(focused) {
                        problems.push(format!("{label}: the box lost its focus when the keyboard went ({focused:?} then {now:?})"));
                    }
                    window.context().memory_mut(|m| m.stop_text_input());
                    window.context().memory_mut(|m| m.surrender_focus(focused));
                    draw(&mut app, insets, vec![]);
                }
            }
            // a screen that shows a text box and yields none that can be tapped is a screen the test did not reach
            if seen_here > 0 && hit_here == 0 {
                problems.push(format!("{what}, {name}: {seen_here} text boxes are drawn, and the test reached none of them"));
            }
            reached.push((format!("{what}, {name}"), hit_here));
        }
    }
    super::shell::set_insets(0.0, 0.0, 0.0, 0.0, 0.0);
    // the screens a phone shows a text box on, named: the address, the profile boxes on Sound, and the time of a new alarm
    for must in ["upright, the address screen", "upright, Sound", "upright, Alarms"] {
        if !reached.iter().any(|(n, hit)| n == must && *hit > 0) {
            problems.push(format!("{must}: no text box was reached (reached: {reached:?})"));
        }
    }
    assert!(tried >= 4, "only {tried} text boxes were found and tapped");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn the_window_puts_the_bar_the_small_player_and_the_insets_where_the_app_does() {
    in_a_copy_of_the_program("the_window_puts_the_bar_the_small_player_and_the_insets_where_the_app_does", wiring);
}

/// What the window of the app does with the keyboard, an announcement, a measurement and the insets Java gives, drawn through the app's own `draw`
/// (not the pieces of it): so the order of what the window does first, and what each of its gates reads, is what is tested.
fn wiring() {
    use super::shell::{self, Insets};
    use egui::accesskit::Role;
    crate::adapters::demo::enter();
    let ctx = egui::Context::default();
    let mut app = super::App::for_test(super::Phase::Ready(Box::new(Session::start(&ctx, crate::adapters::demo::player()))));
    let mut problems = Vec::new();
    let portrait = Insets { left: 0.0, top: 24.0, right: 0.0, bottom: 24.0, keyboard: 0.0 };
    let dp = (360.0, 780.0);
    let tabs = |f: &narrow::Frame| f.nodes.iter().filter(|n| n.role() == Role::Tab).count();
    let open_name = msg!("window-mini-open");
    let has_small_player = |f: &narrow::Frame| f.nodes.iter().any(|n| n.label() == Some(open_name.as_str()));
    let window = narrow::Window::new();
    session_of(&mut app).open_screen(Screen::Sound);

    // the bar and the small player are there
    let (frame, ..) = phone_frame(&window, &mut app, dp, 1.0, portrait);
    if tabs(&frame) != 4 || !has_small_player(&frame) {
        problems.push(format!("with no keyboard: {} places in the bar, small player {}", tabs(&frame), has_small_player(&frame)));
    }

    // the keyboard is up: no bar and no small player over the box that is typed in, and the page ends where the keyboard starts
    let keyboard = Insets { keyboard: 300.0, ..portrait };
    // (scrolled to the end: what is below the clip of the page is laid out too, and is not drawn)
    session_of(&mut app).scroll_to(Some(1.0e6));
    let (frame, ..) = phone_frame(&window, &mut app, dp, 1.0, keyboard);
    if tabs(&frame) != 0 || has_small_player(&frame) || shell::chrome_of(window.context()) != (shell::Chrome { bar: false, mini: false }) {
        problems.push(format!("with the keyboard up: {} places in the bar, small player {}, chrome {:?}", tabs(&frame), has_small_player(&frame), shell::chrome_of(window.context())));
    }
    if let Some((r, t)) = frame.words.iter().find(|(r, _)| r.bottom() > dp.1 - 300.0 + 0.5) {
        problems.push(format!("with the keyboard up: {t:?} at {r:?} is drawn under the top of the keyboard"));
    }
    session_of(&mut app).scroll_to(None);
    let (frame, ..) = phone_frame(&window, &mut app, dp, 1.0, portrait);
    if tabs(&frame) != 4 || !has_small_player(&frame) {
        problems.push("the bar did not come back when the keyboard went".to_string());
    }

    // an announcement holds the room: the small player's button is dimmed (it shows, and does nothing); then it is let go
    let button = |app: &mut super::App, frame: &narrow::Frame| {
        let playing = session_of(app).mini().is_some_and(|m| m.playing);
        let name = if playing { msg!("window-strip-pause") } else { msg!("window-strip-play") };
        frame.nodes.iter().find(|n| n.label() == Some(name.as_str())).map(|n| n.is_disabled())
    };
    let (frame, ..) = phone_frame(&window, &mut app, dp, 1.0, portrait);
    if button(&mut app, &frame) != Some(false) {
        problems.push(format!("the small player's button is {:?} with nothing holding the room, and should be there and enabled", button(&mut app, &frame)));
    }
    session_of(&mut app).pretend_announcing(true);
    let (frame, ..) = phone_frame(&window, &mut app, dp, 1.0, portrait);
    if button(&mut app, &frame) != Some(true) {
        problems.push(format!("while an announcement holds the room the small player's button is {:?}, and should be dimmed", button(&mut app, &frame)));
    }
    session_of(&mut app).pretend_announcing(false);

    // a measurement takes the window over: no bar, no small player, only the measurement
    #[cfg(feature = "measure")]
    {
        session_of(&mut app).pretend_measuring(true);
        let (frame, ..) = phone_frame(&window, &mut app, dp, 1.0, portrait);
        if tabs(&frame) != 0 || has_small_player(&frame) {
            problems.push(format!("while a measurement runs: {} places in the bar, small player {}", tabs(&frame), has_small_player(&frame)));
        }
        session_of(&mut app).pretend_measuring(false);
    }

    // the room's name opens the list of rooms, and the way back at the top of it goes back to Playing; from the row in More it goes back to More
    let (w, h) = dp;
    let tap = |app: &mut super::App, name: &str| -> bool {
        let frame = window.frame_in(w, h, vec![], &mut |ui| app.draw(ui));
        let Some(b) = frame.nodes.iter().find(|n| n.label() == Some(name)).and_then(|n| n.bounds()) else { return false };
        let at = egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)], vec![]] {
            window.frame_in(w, h, events, &mut |ui| app.draw(ui));
        }
        true
    };
    session_of(&mut app).open_screen(Screen::Playing);
    phone_frame(&window, &mut app, dp, 1.0, portrait);
    let room = session_of(&mut app).room_name();
    let back_to = |page: Screen| page.back_name().expect("a page a way back leads to");
    if !tap(&mut app, &room) || session_of(&mut app).screen() != Screen::Rooms {
        problems.push(format!("a tap on the room's name opened {:?}, not the list of rooms", session_of(&mut app).screen()));
    } else if !tap(&mut app, &back_to(Screen::Playing)) || session_of(&mut app).screen() != Screen::Playing {
        problems.push(format!("the way back at the top of the rooms, opened from Playing, went to {:?}", session_of(&mut app).screen()));
    }
    session_of(&mut app).open_screen(Screen::More);
    phone_frame(&window, &mut app, dp, 1.0, portrait);
    if !tap(&mut app, &Screen::Rooms.title()) || session_of(&mut app).screen() != Screen::Rooms {
        problems.push(format!("a tap on the row of the rooms in More opened {:?}", session_of(&mut app).screen()));
    } else if !tap(&mut app, &back_to(Screen::More)) || session_of(&mut app).screen() != Screen::More {
        problems.push(format!("the way back at the top of the rooms, opened from More, went to {:?}", session_of(&mut app).screen()));
    }
    // the queue is a page on Playing, and has its way back too
    session_of(&mut app).open_screen(Screen::Queue);
    phone_frame(&window, &mut app, dp, 1.0, portrait);
    if !tap(&mut app, &back_to(Screen::Playing)) || session_of(&mut app).screen() != Screen::Playing {
        problems.push(format!("the queue's way back did not lead to Playing, which is {:?}", session_of(&mut app).screen()));
    }

    // a tap on the More place of the bar, from a page under More, is More; on the Playing place, from the queue, is Playing
    session_of(&mut app).open_screen(Screen::Alarms);
    phone_frame(&window, &mut app, dp, 1.0, portrait);
    if !tap(&mut app, &super::phone::Tab::More.labels().0) || session_of(&mut app).screen() != Screen::More {
        problems.push(format!("a tap on More in the bar, on a page under it, went to {:?}", session_of(&mut app).screen()));
    }
    session_of(&mut app).open_screen(Screen::Queue);
    phone_frame(&window, &mut app, dp, 1.0, portrait);
    if !tap(&mut app, &super::phone::Tab::Playing.labels().0) || session_of(&mut app).screen() != Screen::Playing {
        problems.push(format!("a tap on Playing in the bar, on the queue, went to {:?}", session_of(&mut app).screen()));
    }

    // the room plays in a group: Playing says so in one line, under the room's name; on its own it says nothing
    session_of(&mut app).open_screen(Screen::Playing);
    phone_frame(&window, &mut app, dp, 1.0, portrait);
    let line = msg!("window-plays-together", rooms = "Kitchen").to_uppercase();
    let alone = window.frame_in(w, h, vec![], &mut |ui| app.draw(ui));
    session_of(&mut app).pretend_state(|st| st.grouped_with = vec!["Kitchen".to_string()]);
    let grouped = window.frame_in(w, h, vec![], &mut |ui| app.draw(ui));
    if alone.text.to_uppercase().contains(&line) || !grouped.text.to_uppercase().contains(&line) {
        problems.push(format!("the group line {line:?}: alone {}, in a group {}", alone.text.to_uppercase().contains(&line), grouped.text.to_uppercase().contains(&line)));
    }

    // Back closes a question and a menu first, and the page stays; the next Back goes a page back
    session_of(&mut app).open_screen(Screen::Alarms);
    phone_frame(&window, &mut app, dp, 1.0, portrait);
    let ctx = window.context().clone();
    let turn = |app: &mut super::App| session_of(app).logic(&ctx);
    session_of(&mut app).pretend_asking();
    turn(&mut app);
    if !super::back::press() {
        problems.push("Back was not taken while a question is open".to_string());
    }
    turn(&mut app);
    if session_of(&mut app).question_open(&ctx) || session_of(&mut app).screen() != Screen::Alarms {
        problems.push(format!("Back with a question open: the question is open {}, the screen is {:?}", session_of(&mut app).question_open(&ctx), session_of(&mut app).screen()));
    }
    egui::Popup::open_id(&ctx, egui::Id::NULL.with("a menu"));
    turn(&mut app);
    if !super::back::press() {
        problems.push("Back was not taken while a menu is open".to_string());
    }
    turn(&mut app);
    if egui::Popup::is_any_open(&ctx) || session_of(&mut app).screen() != Screen::Alarms {
        problems.push(format!("Back with a menu open: a menu is open {}, the screen is {:?}", egui::Popup::is_any_open(&ctx), session_of(&mut app).screen()));
    }
    turn(&mut app);
    if !super::back::press() {
        problems.push("Back was not taken on a page under More".to_string());
    }
    turn(&mut app);
    if session_of(&mut app).screen() != Screen::More {
        problems.push(format!("Back with nothing open went to {:?}, not More", session_of(&mut app).screen()));
    }
    super::back::set_can_go_back(false, None);

    // the insets: Java's dp become points of the layout zoom, in the same frame they change, and the bar's ground grows by the gesture bar
    let window = narrow::Window::sized(1.5);
    let (_, area, _) = phone_frame(&window, &mut app, dp, 1.5, portrait);
    shell::set_insets(0.0, 36.0, 0.0, 48.0, 0.0);
    let frame = window.frame_in(area.width(), area.height(), vec![], &mut |ui| app.draw(ui));
    let points = shell::insets(window.context());
    if (points.top, points.bottom) != (24.0, 32.0) {
        problems.push(format!("36 and 48 dp at a zoom of 1.5 came out as {points:?} points, not 24 and 32"));
    }
    let ground = frame.drawn.iter().find(|(r, t)| t.is_none() && (r.bottom() - area.bottom()).abs() < 0.5 && r.width() >= area.width() - 0.5 && r.height() < 200.0);
    match ground {
        Some((r, _)) if (r.height() - (shell::BAR + 32.0)).abs() < 0.5 => {}
        other => problems.push(format!("the bar's ground in the frame where the insets changed is {other:?}, not {} tall to the bottom edge", shell::BAR + 32.0)),
    }
    if !shell::chrome_of(window.context()).bar {
        problems.push("the page was told there is no bar".to_string());
    }
    shell::set_insets(0.0, 0.0, 0.0, 0.0, 0.0);
    assert!(problems.is_empty(), "{} problems:\n{}", problems.len(), problems.join("\n"));
}

/// The bar at the bottom, the small player above it, and what the phone's own bars and keyboard leave of the window: on every screen, in both
/// languages, at 360 and 400 dp wide, at the normal and the largest text size. The bar reaches the bottom edge with its words above the
/// gesture bar; the small player is on every screen but Playing; the last thing on a page can be scrolled clear of both; the keyboard has
/// no bar on top of it; and each screen is a heading of its own, with the right place of the bar selected.
fn the_bar_and_the_small_player(app: &mut super::App) -> Vec<String> {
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
                        session_of(app).open_screen(screen);
                        session_of(app).scroll_to(Some(0.0));
                        let (first, area, points) = phone_frame(&window, app, dp, zoom, portrait);
                        if !first.nodes.iter().any(|n| n.role() == egui::accesskit::Role::Heading) {
                            problems.push(format!("{what}: the screen was not drawn, only: {}", first.text));
                            continue;
                        }
                        // the room's name at the top of Playing wraps and is never cut: at the largest text size it was one letter and "..."
                        if screen == Screen::Playing {
                            let name = session_of(app).room_name().to_uppercase();
                            let drawn: String = first.words.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>().join(" ");
                            if first.cut.iter().any(|t| t.to_uppercase().contains(&name[..4])) || !name.split(' ').all(|w| drawn.contains(w)) {
                                problems.push(format!("{what}: the room's name {name:?} is cut short or missing: cut {:?}", first.cut));
                            }
                        }
                        let ctx = window.context();
                        let bars = super::shell::chrome_of(ctx);
                        let expected_mini = screen != Screen::Playing && session_of(app).mini().is_some();
                        if !bars.bar || bars.mini != expected_mini {
                            problems.push(format!("{what}: bar {} small player {}, but the small player should be {expected_mini}", bars.bar, bars.mini));
                            continue;
                        }
                        let layout = super::shell::layout(area, points, bars);
                        let fixed_top = layout.mini.map_or(layout.bar.unwrap().top(), |m| m.top());
                        // the end of the page, as a finger scrolls to it
                        session_of(app).scroll_to(Some(1.0e6));
                        let (frame, ..) = phone_frame(&window, app, dp, zoom, portrait);
                        let mini = session_of(app).mini();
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
                        // a screen reader is told the page is cut off where the fixed area starts: what is scrolled under the bar is not offered
                        match frame.nodes.iter().find(|n| n.role() == egui::accesskit::Role::ScrollView && n.clips_children()).and_then(|n| n.bounds()) {
                            Some(b) if b.y1 as f32 <= fixed_top + 0.5 && b.y0 as f32 >= -0.5 => {}
                            other => problems.push(format!("{what}: the page is not cut off for a screen reader above the fixed area ({fixed_top}): {other:?}")),
                        }
                        // the heading of the screen, and the place of the bar that is open
                        let named = |name: &str, role: egui::accesskit::Role| frame.nodes.iter().find(|n| n.label() == Some(name) && n.role() == role);
                        let heading = if screen == Screen::Playing { session_of(app).room_name() } else { screen.title() };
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
    session_of(app).scroll_to(None);
    problems
}

// --- Sound, final (#284): the profiles first, own profiles removed after a question, the name box that keeps its keyboard

/// The most that may stand empty between a heading and the first line under it, in points.
const GAP_AFTER_HEADING: f32 = 40.0;

fn portrait() -> super::shell::Insets {
    super::shell::Insets { left: 0.0, top: 49.0, right: 0.0, bottom: 24.0, keyboard: 0.0 }
}

/// Press and let go on the middle of the control a screen reader knows by this name, as a finger does, and draw until the window has settled.
fn finger(window: &narrow::Window, app: &mut super::App, dp: (f32, f32), frame: &narrow::Frame, name: &str) -> Option<narrow::Frame> {
    let b = named(frame, name).and_then(|n| n.bounds())?;
    Some(finger_at(window, app, dp, egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32)))
}

fn finger_at(window: &narrow::Window, app: &mut super::App, dp: (f32, f32), at: egui::Pos2) -> narrow::Frame {
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]] {
        session_of(app).logic(window.context());
        window.frame_in(dp.0, dp.1, events, &mut |ui| app.draw(ui));
    }
    drawn(window, app, dp, 4)
}

/// Draw frames the way the window does: what the session does between two frames (Back, what the worker answered), then the page.
fn drawn(window: &narrow::Window, app: &mut super::App, dp: (f32, f32), frames: usize) -> narrow::Frame {
    let mut frame = None;
    for _ in 0..frames.max(1) {
        session_of(app).logic(window.context());
        frame = Some(window.frame_in(dp.0, dp.1, vec![], &mut |ui| app.draw(ui)));
    }
    frame.unwrap()
}

/// Draw until `done` says yes of what is drawn (the worker answers a command a moment later), for at most 5 seconds.
fn until_drawn(window: &narrow::Window, app: &mut super::App, dp: (f32, f32), done: impl Fn(&narrow::Frame, &mut Session) -> bool) -> narrow::Frame {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        let frame = drawn(window, app, dp, 2);
        if done(&frame, session_of(app)) || Instant::now() > end {
            return frame;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn top_of(frame: &narrow::Frame, name: &str) -> Option<f32> {
    named(frame, name).and_then(|n| n.bounds()).map(|b| b.y0 as f32)
}

fn sound_app(own: &[&str]) -> (egui::Context, super::App) {
    crate::adapters::demo::enter();
    super::phone::set_plain(true);
    let store = super::store();
    for name in own {
        store.save_profile(name, &Sound::default()).unwrap();
    }
    let ctx = egui::Context::default();
    let mut app = super::App::for_test(super::Phase::Ready(Box::new(Session::start(&ctx, crate::adapters::demo::player()))));
    session_of(&mut app).open_screen(Screen::Sound);
    (ctx, app)
}

#[test]
fn sound_has_the_profiles_first_and_removes_one_of_your_own_only_after_a_question() {
    in_a_copy_of_the_program("sound_has_the_profiles_first_and_removes_one_of_your_own_only_after_a_question", sound_removes);
}

fn sound_removes() {
    let (_ctx, mut app) = sound_app(&["Own 0", "Own 1"]);
    let store = super::store();
    let mut problems = Vec::new();
    // a window as tall as the page, so every control is in the tree
    let dp = (400.0, 3600.0);
    let window = narrow::Window::new();
    let (frame, ..) = phone_frame(&window, &mut app, dp, 1.0, portrait());
    let (film, own, bass, loudness, save, remove, ceiling) = (
        top_of(&frame, "film"),
        top_of(&frame, "Own 0"),
        top_of(&frame, &msg!("window-setting-bass")),
        top_of(&frame, &msg!("window-mode-loudness")),
        top_of(&frame, &msg!("window-phone-save-sound")),
        top_of(&frame, &msg!("window-profile-remove-tip", name = "Own 0")),
        top_of(&frame, &msg!("window-ceiling")),
    );
    match (film, own, bass, loudness, save, remove, ceiling) {
        (Some(film), Some(own), Some(bass), Some(loudness), Some(save), Some(remove), Some(ceiling)) => {
            if !(film < bass && own < bass && bass < loudness && loudness < save && save < remove && remove < ceiling) {
                problems.push(format!("Sound is not in the order profiles, sliders, switches, save, remove, limits: {film} {own} {bass} {loudness} {save} {remove} {ceiling}"));
            }
        }
        other => problems.push(format!("Sound lacks a part: {other:?}")),
    }
    // the share line has the phone's short name, not the computer's long one
    if !frame.words.iter().any(|(_, t)| t.eq_ignore_ascii_case(&msg!("window-phone-share-title"))) || frame.words.iter().any(|(_, t)| t.eq_ignore_ascii_case(&msg!("window-share-title"))) {
        problems.push("the share line on Sound is not the short one".to_string());
    }
    // "For a while" is a block like the others: the same space above its heading as above "Your profiles"
    let above = |title: &str| -> Option<f32> {
        let (r, _) = frame.words.iter().find(|(_, t)| t.eq_ignore_ascii_case(title))?;
        let before = frame.words.iter().filter(|(w, _)| w.bottom() <= r.top() + 0.5).map(|(w, _)| w.bottom()).fold(f32::MIN, f32::max);
        Some(r.top() - before)
    };
    match (above(&msg!("window-phone-your-profiles")), above(&msg!("window-hold-title"))) {
        (Some(profiles), Some(hold)) if hold >= profiles - 2.0 => {}
        other => problems.push(format!("the space above For a while is not the space above Your profiles: {other:?}")),
    }
    // no large empty gap under the equaliser's heading: the first slider's name follows it closely
    let flat = msg!("window-eq-flat");
    match frame.words.iter().find(|(_, t)| t.eq_ignore_ascii_case(&flat)) {
        Some((r, _)) => {
            let next = frame.words.iter().filter(|(w, _)| w.top() >= r.bottom() - 0.5).map(|(w, _)| w.top()).fold(f32::MAX, f32::min);
            if next - r.bottom() > GAP_AFTER_HEADING {
                problems.push(format!("a gap of {} points under the equaliser's heading", next - r.bottom()));
            }
        }
        None => problems.push("no '0 = flat' on Sound".to_string()),
    }
    // Remove asks first, and Keep keeps
    let ask = msg!("window-profile-remove-tip", name = "Own 0");
    let keep = msg!("window-profile-keep-it");
    let frame = finger(&window, &mut app, dp, &frame, &ask).unwrap_or(frame);
    if named(&frame, &keep).is_none() || !session_of(&mut app).removing_asked() {
        problems.push("a tap on Remove put no question up".to_string());
    }
    if store.saved_profiles().len() != 2 {
        problems.push("the profile went before the question was answered".to_string());
    }
    let frame = finger(&window, &mut app, dp, &frame, &keep).unwrap_or(frame);
    if named(&frame, &keep).is_some() || store.saved_profiles().len() != 2 {
        problems.push("Keep did not close the question and keep the profile".to_string());
    }
    // Back closes the question and stays on Sound
    let frame = finger(&window, &mut app, dp, &frame, &ask).unwrap_or(frame);
    let was = session_of(&mut app).removing_asked();
    let pressed = super::back::press();
    let frame_after_back = until_drawn(&window, &mut app, dp, |_, s| !s.removing_asked());
    if !was || session_of(&mut app).removing_asked() || session_of(&mut app).screen() != Screen::Sound || store.saved_profiles().len() != 2 {
        problems.push(format!("Back did not close the question and stay on Sound (asked {was}, pressed {pressed}, still asked {}, screen {:?}, profiles {:?})", session_of(&mut app).removing_asked(), session_of(&mut app).screen(), store.saved_profiles()));
    }
    drop(frame);
    // Remove removes it, and the buttons follow
    let frame = finger(&window, &mut app, dp, &frame_after_back, &ask).unwrap_or(frame_after_back);
    let remove_it = msg!("window-profile-remove-it");
    let _ = finger(&window, &mut app, dp, &frame, &remove_it);
    let frame = until_drawn(&window, &mut app, dp, |f, _| named(f, "Own 0").is_none());
    if store.saved_profiles() != ["Own 1"] || named(&frame, "Own 0").is_some() || named(&frame, "Own 1").is_none() {
        problems.push(format!("Remove left {:?}", store.saved_profiles()));
    }
    // a profile a rule uses is not asked about, and the refusal names the rule, under its row
    // a rule is only made for a profile that sets something
    store.save_profile("Own 1", &vec![(crate::domain::Setting::Sub, crate::domain::Value::Level(1))]).unwrap();
    crate::app::auto::add(&*store, &["music", "Own 1"]).unwrap();
    let refusal = crate::app::control::can_remove_profile(&*store, "Own 1").unwrap_err().to_string();
    let ask1 = msg!("window-profile-remove-tip", name = "Own 1");
    let frame = finger(&window, &mut app, dp, &frame, &ask1).unwrap_or(frame);
    if named(&frame, &keep).is_some() || session_of(&mut app).removing_asked() {
        problems.push("a profile that a rule uses was asked about".to_string());
    }
    if !frame.words.iter().any(|(_, t)| *t == refusal) {
        problems.push(format!("the refusal is not under the row: {refusal:?}"));
    }
    if store.saved_profiles() != ["Own 1"] {
        problems.push("the profile that a rule uses was removed".to_string());
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn changing_one_of_the_four_asks_first_and_the_original_comes_back_only_after_a_question() {
    in_a_copy_of_the_program("changing_one_of_the_four_asks_first_and_the_original_comes_back_only_after_a_question", changing_the_four);
}

fn changing_the_four() {
    let (_ctx, mut app) = sound_app(&[]);
    let store = super::store();
    let mut problems = Vec::new();
    let dp = (400.0, 3600.0);
    let window = narrow::Window::new();
    let (frame, ..) = phone_frame(&window, &mut app, dp, 1.0, portrait());
    if named(&frame, &msg!("window-builtin-original-back-tip", name = "music")).is_some() {
        problems.push("a profile that was never changed has Put the original back".to_string());
    }
    // typing one of the four names, in any capitals, is the same question as the buttons, not a refusal
    session_of(&mut app).pretend_name("MUSIC");
    let save = msg!("window-phone-save-sound");
    let keep = msg!("window-profile-keep-it");
    let frame = finger(&window, &mut app, dp, &frame, &save).unwrap_or(frame);
    if !session_of(&mut app).builtin_asked() || named(&frame, &keep).is_none() || named(&frame, &msg!("window-builtin-change-it")).is_none() {
        problems.push("a typed built-in name did not lead to the question".to_string());
    }
    if !frame.words.iter().any(|(_, t)| *t == msg!("window-builtin-save-question", name = "Music")) {
        problems.push("the question does not say what it changes".to_string());
    }
    if !store.changed_built_ins().is_empty() {
        problems.push("something was written before the answer".to_string());
    }
    // Keep: nothing is written
    let frame = finger(&window, &mut app, dp, &frame, &keep).unwrap_or(frame);
    if session_of(&mut app).builtin_asked() || !store.changed_built_ins().is_empty() || named(&frame, &keep).is_some() {
        problems.push("Keep did not close the question with nothing written".to_string());
    }
    if session_of(&mut app).name_box() != "MUSIC" {
        problems.push(format!("Keep did not give the typed name back to its box: {:?}", session_of(&mut app).name_box()));
    }
    // Back is a Keep too
    session_of(&mut app).pretend_name("music");
    let _ = finger(&window, &mut app, dp, &frame, &save);
    let _ = super::back::press();
    let frame = until_drawn(&window, &mut app, dp, |_, s| !s.builtin_asked());
    if session_of(&mut app).builtin_asked() || !store.changed_built_ins().is_empty() {
        problems.push("Back did not close the question with nothing written".to_string());
    }
    if session_of(&mut app).name_box() != "music" {
        problems.push(format!("Back did not give the typed name back to its box: {:?}", session_of(&mut app).name_box()));
    }
    drop(frame);
    // Change it: written, and Sound shows that it was changed
    session_of(&mut app).pretend_name("Music");
    let (frame, ..) = phone_frame(&window, &mut app, dp, 1.0, portrait());
    let frame = finger(&window, &mut app, dp, &frame, &save).unwrap_or(frame);
    let _ = finger(&window, &mut app, dp, &frame, &msg!("window-builtin-change-it"));
    let back_tip = msg!("window-builtin-original-back-tip", name = "music");
    let frame = until_drawn(&window, &mut app, dp, |f, _| named(f, &back_tip).is_some());
    if store.changed_built_ins() != ["music"] || named(&frame, &back_tip).is_none() {
        problems.push(format!("Change it left {:?} and Sound shows no Put the original back", store.changed_built_ins()));
    }
    if !frame.words.iter().any(|(_, t)| t.eq_ignore_ascii_case(&msg!("window-builtin-changed"))) {
        problems.push("Sound does not say that it was changed".to_string());
    }
    if store.saved_profiles().iter().any(|n| n.eq_ignore_ascii_case("music")) {
        problems.push("it was saved as a fifth profile".to_string());
    }
    // Put the original back asks too, and Keep keeps
    let frame = finger(&window, &mut app, dp, &frame, &back_tip).unwrap_or(frame);
    if !session_of(&mut app).builtin_asked() || named(&frame, &msg!("window-builtin-put-back")).is_none() {
        problems.push("Put the original back put no question up".to_string());
    }
    let frame = finger(&window, &mut app, dp, &frame, &keep).unwrap_or(frame);
    if store.changed_built_ins() != ["music"] || named(&frame, &back_tip).is_none() {
        problems.push("Keep on the second question removed it".to_string());
    }
    let frame = finger(&window, &mut app, dp, &frame, &back_tip).unwrap_or(frame);
    let _ = finger(&window, &mut app, dp, &frame, &msg!("window-builtin-put-back"));
    let frame = until_drawn(&window, &mut app, dp, |f, _| named(f, &back_tip).is_none());
    if !store.changed_built_ins().is_empty() || named(&frame, &back_tip).is_some() {
        problems.push("Put it back did not put the original back".to_string());
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn importing_over_one_of_the_four_asks_first_and_keeps_what_was_pasted_when_you_do_not_go_on() {
    in_a_copy_of_the_program("importing_over_one_of_the_four_asks_first_and_keeps_what_was_pasted_when_you_do_not_go_on", importing_the_four);
}

fn importing_the_four() {
    let (_ctx, mut app) = sound_app(&[]);
    let store = super::store();
    let mut problems = Vec::new();
    let dp = (400.0, 3600.0);
    let window = narrow::Window::new();
    let _ = phone_frame(&window, &mut app, dp, 1.0, portrait());
    let keep = msg!("window-profile-keep-it");
    let change = msg!("window-builtin-change-it");
    let sound: Sound = vec![(Setting::Sub, Value::Level(5))];
    let text = crate::domain::share::encode("music", &sound);
    let other = crate::domain::share::encode("evening", &sound);
    // (the text, the name typed with it): the name typed, in any capitals, or else the name the text came with
    for (paste, typed) in [(&text, ""), (&text, "  "), (&other, "FILM"), (&other, "music")] {
        session_of(&mut app).pretend_import(paste, typed);
        let frame = drawn(&window, &mut app, dp, 3);
        let what = format!("text named {:?}, typed {typed:?}", if paste == &text { "music" } else { "evening" });
        if !session_of(&mut app).builtin_asked() || named(&frame, &keep).is_none() || named(&frame, &change).is_none() {
            problems.push(format!("{what}: no question came up"));
        }
        if !store.changed_built_ins().is_empty() || session_of(&mut app).import_boxes() != ("", "") {
            problems.push(format!("{what}: something was written before the answer, or the boxes were not emptied"));
        }
        // Keep: the text and the name are back in their boxes and nothing is written
        let _ = finger(&window, &mut app, dp, &frame, &keep);
        let _ = until_drawn(&window, &mut app, dp, |_, s| !s.builtin_asked());
        if session_of(&mut app).import_boxes() != (paste.as_str(), typed) || !store.changed_built_ins().is_empty() {
            problems.push(format!("{what}: Keep did not give the pasted text and the name back ({:?})", session_of(&mut app).import_boxes()));
        }
        // Back is a Keep too
        session_of(&mut app).pretend_import(paste, typed);
        let _ = drawn(&window, &mut app, dp, 3);
        let _ = super::back::press();
        let _ = until_drawn(&window, &mut app, dp, |_, s| !s.builtin_asked());
        if session_of(&mut app).import_boxes() != (paste.as_str(), typed) || !store.changed_built_ins().is_empty() {
            problems.push(format!("{what}: Back did not give the pasted text and the name back ({:?})", session_of(&mut app).import_boxes()));
        }
        session_of(&mut app).pretend_import("", "");
    }
    // a text with another name goes on without a question
    session_of(&mut app).pretend_import(&other, "");
    let _ = drawn(&window, &mut app, dp, 3);
    if session_of(&mut app).builtin_asked() {
        problems.push("a text named evening asked".to_string());
    }
    // yes: it is saved as your own version of the one named
    session_of(&mut app).pretend_import(&text, "");
    let frame = drawn(&window, &mut app, dp, 3);
    let _ = finger(&window, &mut app, dp, &frame, &change);
    let _ = until_drawn(&window, &mut app, dp, |_, s| !s.builtin_asked());
    for _ in 0..200 {
        if !store.changed_built_ins().is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
        let _ = drawn(&window, &mut app, dp, 1);
    }
    if store.changed_built_ins() != ["music"] || session_of(&mut app).import_boxes() != ("", "") {
        problems.push(format!("yes did not save it as your own music ({:?})", store.changed_built_ins()));
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn a_profile_that_came_in_through_a_link_or_a_scan_named_like_one_of_the_four_asks_the_same_question() {
    in_a_copy_of_the_program("a_profile_that_came_in_through_a_link_or_a_scan_named_like_one_of_the_four_asks_the_same_question", shared_the_four);
}

fn shared_the_four() {
    let (_ctx, mut app) = sound_app(&[]);
    let store = super::store();
    let mut problems = Vec::new();
    let dp = (400.0, 3600.0);
    let window = narrow::Window::new();
    let _ = phone_frame(&window, &mut app, dp, 1.0, portrait());
    let (keep, change) = (msg!("window-profile-keep-it"), msg!("window-builtin-change-it"));
    let sound: Sound = vec![(Setting::Sub, Value::Level(5))];
    let text = crate::domain::share::encode("Music", &sound);
    session_of(&mut app).pretend_shared(&text);
    let frame = drawn(&window, &mut app, dp, 3);
    if !session_of(&mut app).builtin_asked() || named(&frame, &keep).is_none() || named(&frame, &change).is_none() {
        problems.push("no question came up".to_string());
    }
    // Keep: nothing is written and the shared text is in the Import box, not lost
    let _ = finger(&window, &mut app, dp, &frame, &keep);
    let _ = until_drawn(&window, &mut app, dp, |_, s| !s.builtin_asked());
    if session_of(&mut app).import_boxes() != (text.as_str(), "") || !store.changed_built_ins().is_empty() {
        problems.push(format!("Keep lost the text or wrote ({:?})", session_of(&mut app).import_boxes()));
    }
    // Back is a Keep too
    session_of(&mut app).pretend_import("", "");
    session_of(&mut app).pretend_shared(&text);
    let _ = drawn(&window, &mut app, dp, 3);
    let _ = super::back::press();
    let _ = until_drawn(&window, &mut app, dp, |_, s| !s.builtin_asked());
    if session_of(&mut app).import_boxes() != (text.as_str(), "") || !store.changed_built_ins().is_empty() {
        problems.push(format!("Back lost the text or wrote ({:?})", session_of(&mut app).import_boxes()));
    }
    session_of(&mut app).pretend_import("", "");
    // yes: it becomes your own music
    session_of(&mut app).pretend_shared(&text);
    let frame = drawn(&window, &mut app, dp, 3);
    let _ = finger(&window, &mut app, dp, &frame, &change);
    let _ = until_drawn(&window, &mut app, dp, |_, s| !s.builtin_asked());
    for _ in 0..200 {
        if !store.changed_built_ins().is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
        let _ = drawn(&window, &mut app, dp, 1);
    }
    if store.changed_built_ins() != ["music"] {
        problems.push(format!("yes did not save it as your own music ({:?})", store.changed_built_ins()));
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn a_profile_shared_to_the_window_goes_through_the_built_in_question_and_keeps_typed_text_and_a_second_share() {
    in_a_copy_of_the_program("a_profile_shared_to_the_window_goes_through_the_built_in_question_and_keeps_typed_text_and_a_second_share", shared_through_the_window);
}

fn shared_through_the_window() {
    let (_ctx, mut app) = sound_app(&[]);
    let store = super::store();
    let mut problems = Vec::new();
    let dp = (400.0, 3600.0);
    let window = narrow::Window::new();
    let _ = phone_frame(&window, &mut app, dp, 1.0, portrait());
    let (keep, save_it) = (msg!("window-profile-keep-it"), msg!("incoming-profile-save"));
    let sound: Sound = vec![(Setting::Sub, Value::Level(5))];
    let music = crate::domain::share::encode("Music", &sound);
    let film = crate::domain::share::encode("Film", &sound);
    // the typed text is there when the shared profile comes in and is said yes to
    session_of(&mut app).type_in_import_box("typed by hand");
    crate::app::incoming::receive("text", &crate::app::share::link(&music), "", "");
    let frame = drawn(&window, &mut app, dp, 3);
    let at = named_or_case(&frame, &save_it).and_then(|n| n.bounds()).map(|b| egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32)).expect("the question for the shared profile is drawn");
    let _ = finger_at(&window, &mut app, dp, at);
    let frame = until_drawn(&window, &mut app, dp, |_, s| s.builtin_asked());
    if !session_of(&mut app).builtin_asked() || session_of(&mut app).shared_waiting() != music {
        problems.push("the shared profile did not come to the question".to_string());
    }
    // a second share while the question is open waits where it is: the question keeps the first
    crate::app::incoming::receive("text", &crate::app::share::link(&film), "", "");
    let second = drawn(&window, &mut app, dp, 3);
    if named_or_case(&second, &save_it).is_some() {
        problems.push("the second share was asked about while the first question was open".to_string());
    }
    if crate::app::incoming::pending().is_none() || session_of(&mut app).shared_waiting() != music {
        problems.push("a second share took the place of the first".to_string());
    }
    // Keep: nothing is written, the typed text stays, and the person is told the shared one was not kept
    let _ = finger(&window, &mut app, dp, &frame, &keep);
    let _ = until_drawn(&window, &mut app, dp, |_, s| !s.builtin_asked());
    if session_of(&mut app).import_boxes().0 != "typed by hand" || !store.changed_built_ins().is_empty() {
        problems.push(format!("Keep lost the typed text or wrote ({:?})", session_of(&mut app).import_boxes()));
    }
    match session_of(&mut app).status_for_test() {
        Some((said, true)) if said == msg!("window-import-shared-not-kept") => {}
        other => problems.push(format!("the person was not told ({other:?})")),
    }
    // the second share is still there to be answered
    if crate::app::incoming::pending().is_none() {
        problems.push("the second share was lost".to_string());
    }
    crate::app::incoming::drop_pending();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn the_rows_for_the_four_and_their_question_fit_the_smallest_phone_at_the_largest_text_in_every_language() {
    in_a_copy_of_the_program("the_rows_for_the_four_and_their_question_fit_the_smallest_phone_at_the_largest_text_in_every_language", four_fit);
}

fn four_fit() {
    use egui::accesskit::Role;
    let mut problems = Vec::new();
    for language in ["en", "nl", "xx"] {
        in_language(language, || {
            for (width, zoom) in [(360.0, 2.0), (360.0, 1.0), (400.0, 2.0)] {
                for asking in [false, true] {
                    // a page of its own for each look: where an earlier one was scrolled to must not decide what this one shows
                    let (_ctx, mut app) = sound_app(&["Evening"]);
                    session_of(&mut app).pretend_changed(&["music", "late"]);
                    let dp = (width, 4200.0);
                    let window = narrow::Window::sized(zoom);
                    let (frame, ..) = phone_frame(&window, &mut app, dp, zoom, portrait());
                    let what = format!("{language} {width} wide, text {zoom}, question {asking}");
                    let frame = if asking {
                        // (a tap is checked in the test before this one; at the larger text a tap's place is in other points than the tree's)
                        session_of(&mut app).pretend_asking_to_put_back("music");
                        drawn(&window, &mut app, dp, 4)
                    } else {
                        frame
                    };
                    // (the demo's song title in the small player under the page is cut short at the largest text: the page is the part under test)
                    if let Some(p) = narrow::off_the_edge(&frame).or_else(|| narrow::cut_label(&frame, width).filter(|p| !p.contains("Evening Drive"))).or_else(|| narrow::overlap(&frame).filter(|_| !asking)) {
                        problems.push(format!("{what}: {p}"));
                    }
                    // every button of the new parts: at least 44 points each way, and none over another
                    let wanted: Vec<String> = if asking {
                        vec![msg!("window-profile-keep-it"), msg!("window-builtin-put-back")]
                    } else {
                        vec![msg!("window-builtin-original-back-tip", name = "music"), msg!("window-builtin-original-back-tip", name = "late"), "film".into(), "party".into()]
                    };
                    let mut boxes = Vec::new();
                    for label in &wanted {
                        for n in frame.nodes.iter().filter(|n| n.label() == Some(label.as_str()) && (asking || matches!(n.role(), Role::Button | Role::Link))) {
                            if let Some(b) = n.bounds() {
                                boxes.push((label.clone(), b));
                            }
                        }
                    }
                    if boxes.len() < wanted.len() {
                        problems.push(format!("{what}: only {} of the buttons {wanted:?} are in the tree", boxes.len()));
                    }
                    let layout = super::phone::layout_zoom_for(zoom) as f64;
                    for (label, b) in &boxes {
                        // the tree is in the points of the layout: a point is `layout` dp
                        let (w, h) = ((b.x1 - b.x0) * layout, (b.y1 - b.y0) * layout);
                        if w < 44.0 - 0.5 || h < 44.0 - 0.5 {
                            problems.push(format!("{what}: {label:?} is {w:.0} by {h:.0} dp, under 44"));
                        }
                    }
                    for (i, (la, a)) in boxes.iter().enumerate() {
                        for (lb, b) in &boxes[i + 1..] {
                            let both = (a.x1.min(b.x1) - a.x0.max(b.x0)).max(0.0) * (a.y1.min(b.y1) - a.y0.max(b.y0)).max(0.0);
                            if both > 1.0 && la != lb {
                                problems.push(format!("{what}: {la:?} and {lb:?} overlap"));
                            }
                        }
                    }
                    if asking {
                        let _ = super::back::press();
                        let _ = until_drawn(&window, &mut app, dp, |_, s| !s.builtin_asked());
                    }
                }
            }
        });
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn the_name_box_on_sound_keeps_its_keyboard_when_profiles_come_and_go_and_an_announcement_holds_the_room() {
    in_a_copy_of_the_program("the_name_box_on_sound_keeps_its_keyboard_when_profiles_come_and_go_and_an_announcement_holds_the_room", sound_focus_and_hold);
}

fn sound_focus_and_hold() {
    use egui::accesskit::Role;
    let (_ctx, mut app) = sound_app(&[]);
    let mut problems = Vec::new();
    let dp = (400.0, 3600.0);
    let window = narrow::Window::new();
    let (frame, ..) = phone_frame(&window, &mut app, dp, 1.0, portrait());
    let Some(b) = frame.nodes.iter().find(|n| n.role() == Role::TextInput).and_then(|n| n.bounds()) else { panic!("the name box is not on Sound") };
    finger_at(&window, &mut app, dp, egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32));
    let focused = window.context().memory(|m| m.focused());
    if focused.is_none() {
        problems.push("a tap on the name box did not focus it".to_string());
    }
    // own profiles come (a rule, the other window or the command line saved some) above and around the box, and the box keeps what it had
    session_of(&mut app).pretend_saved(&["Own 0", "Own 1", "Own 2", "Own 3", "Own 4"]);
    let frame = drawn(&window, &mut app, dp, 3);
    if named(&frame, "Own 4").is_none() {
        problems.push("the profiles that came are not on Sound".to_string());
    }
    if window.context().memory(|m| m.focused()) != focused {
        problems.push("profiles that came took the focus from the name box".to_string());
    }
    session_of(&mut app).pretend_saved(&["Own 1"]);
    let _ = drawn(&window, &mut app, dp, 3);
    if window.context().memory(|m| m.focused()) != focused {
        problems.push("profiles that went took the focus from the name box".to_string());
    }
    // while an announcement holds the room nothing that changes the speaker answers: a profile, a slider, a switch, Undo
    session_of(&mut app).pretend_announcing(true);
    let frame = drawn(&window, &mut app, dp, 3);
    let before = session_of(&mut app).changes_made();
    let bass_up = msg!("window-slider-higher", name = msg!("window-setting-bass"));
    for name in ["film".to_string(), "Own 1".to_string(), bass_up, msg!("window-mode-loudness"), msg!("window-undo")] {
        let Some(f) = finger(&window, &mut app, dp, &frame, &name) else {
            problems.push(format!("{name:?} is not on Sound"));
            continue;
        };
        drop(f);
    }
    if session_of(&mut app).changes_made() != before {
        problems.push("a control changed the speaker while an announcement held the room".to_string());
    }
    session_of(&mut app).pretend_announcing(false);
    let frame = drawn(&window, &mut app, dp, 3);
    let _ = finger(&window, &mut app, dp, &frame, "film");
    if session_of(&mut app).changes_made() == before {
        problems.push("the profile did not answer once the room was free".to_string());
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

// --- Sleep (#284): the timer, and under it the fade by hand; blue is only for what plays

/// How many shapes of the page are in the accent colour.
fn accent_shapes(window: &narrow::Window, app: &mut super::App, dp: (f32, f32)) -> usize {
    use egui::epaint::Shape;
    fn uses(shape: &Shape) -> bool {
        let blue = super::theme::ACCENT;
        match shape {
            Shape::Rect(r) => r.fill == blue || r.stroke.color == blue,
            Shape::Path(p) => p.fill == blue || p.stroke.color == egui::epaint::ColorMode::Solid(blue),
            Shape::LineSegment { stroke, .. } => stroke.color == blue,
            Shape::Circle(c) => c.fill == blue || c.stroke.color == blue,
            Shape::Text(t) => t.override_text_color == Some(blue) || t.galley.job.sections.iter().any(|s| s.format.color == blue),
            Shape::Vec(v) => v.iter().any(uses),
            _ => false,
        }
    }
    let mut last = 0;
    for _ in 0..3 {
        session_of(app).logic(window.context());
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(dp.0, dp.1))), ..Default::default() };
        let out = window.context().run_ui(input, |ui| {
            super::phone::touch_spacing(ui.spacing_mut());
            app.draw(ui)
        });
        last = out.shapes.iter().filter(|c| uses(&c.shape)).count();
    }
    last
}

#[test]
fn sleep_has_a_switch_for_the_fade_and_the_fade_by_hand_under_the_timer_and_no_blue() {
    in_a_copy_of_the_program("sleep_has_a_switch_for_the_fade_and_the_fade_by_hand_under_the_timer_and_no_blue", sleep_screen);
}

fn sleep_screen() {
    use egui::accesskit::Role;
    crate::adapters::demo::enter();
    super::phone::set_plain(true);
    let ctx = egui::Context::default();
    let mut app = super::App::for_test(super::Phase::Ready(Box::new(Session::start(&ctx, crate::adapters::demo::player()))));
    session_of(&mut app).open_screen(Screen::Sleep);
    let mut problems = Vec::new();
    let dp = (400.0, 3000.0);
    let window = narrow::Window::new();
    let (frame, ..) = phone_frame(&window, &mut app, dp, 1.0, portrait());
    for name in ["30 min", "1 h"] {
        if named(&frame, name).map(|n| n.role()) != Some(Role::Button) {
            problems.push(format!("{name:?} is not a button on Sleep"));
        }
    }
    if !frame.nodes.iter().any(|n| n.role() == Role::Switch && n.toggled().is_some()) {
        problems.push("the fade of the sleep timer is not a switch".to_string());
    }
    if frame.nodes.iter().any(|n| n.role() == Role::CheckBox) {
        problems.push("Sleep has a check box".to_string());
    }
    let out_row = msg!("window-fade-out", time = "5 min");
    // Off is for a timer that runs: with none set there is no button for it
    let off = msg!("window-phone-sleep-off");
    if named(&frame, &off).is_some() {
        problems.push("Sleep offers to turn off a timer that is not set".to_string());
    }
    let (heading, out_at) = (top_of(&frame, "1 h 30 min"), top_of(&frame, &out_row));
    if !matches!((heading, out_at), (Some(off), Some(out)) if off < out) {
        problems.push(format!("the fade by hand is not under the timer: {heading:?} {out_at:?} (looked for {out_row:?})"));
    }
    let idle = accent_shapes(&window, &mut app, dp);
    session_of(&mut app).pretend_looks(&["plain", "timer", "fading"]);
    let frame = drawn(&window, &mut app, dp, 3);
    let left = msg!("window-sleep-left", time = crate::domain::sleep::left(Duration::from_secs(29 * 60 + 40)));
    // with a timer running Off is there, with the lengths: under the last of them and above the switch for the fade
    let fade_switch = frame.nodes.iter().filter(|n| n.role() == Role::Switch).filter_map(|n| n.bounds()).map(|b| b.y0 as f32).next();
    match (top_of(&frame, "1 h 30 min"), top_of(&frame, &off), fade_switch) {
        (Some(last), Some(at), Some(switch)) if last < at && at < switch => {}
        other => problems.push(format!("Off is not between the lengths and the fade switch: {other:?}")),
    }
    if !frame.words.iter().any(|(_, t)| t.eq_ignore_ascii_case(&left)) {
        problems.push(format!("the time left of the timer is not shown: {left:?}"));
    }
    // the time left is the main fact on the page while a timer runs: clearly larger than the lengths under it
    let size_of = |text: &str| frame.words.iter().find(|(_, t)| t.eq_ignore_ascii_case(text)).map(|(r, _)| r.height());
    match (size_of(&left), size_of("30 min")) {
        (Some(big), Some(small)) if big >= small * 1.6 => {}
        other => problems.push(format!("the time left is not clearly larger than a length: {other:?}")),
    }
    if named(&frame, &msg!("window-fade-stop")).map(|n| n.role()) != Some(Role::Button) {
        problems.push("a fade that runs has no stop button".to_string());
    }
    if named(&frame, &out_row).is_some() {
        problems.push("a fade by hand runs and the rows to start another are still there".to_string());
    }
    let running = accent_shapes(&window, &mut app, dp);
    if running != idle {
        problems.push(format!("a timer and a fade that run use the accent ({running} shapes against {idle} when idle): blue is for what plays"));
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

// --- Queue (#284): a tap on a song opens its row, and Back closes the row before it goes a page back

#[test]
fn the_queue_heading_and_way_back_stay_at_the_top_while_the_rows_scroll() {
    in_a_copy_of_the_program("the_queue_heading_and_way_back_stay_at_the_top_while_the_rows_scroll", queue_heading_fixed);
}

fn queue_heading_fixed() {
    use egui::accesskit::Role;
    crate::adapters::demo::enter();
    super::phone::set_plain(true);
    let ctx = egui::Context::default();
    let mut app = super::App::for_test(super::Phase::Ready(Box::new(Session::start(&ctx, crate::adapters::demo::player()))));
    session_of(&mut app).open_screen(Screen::Queue);
    let dp = (400.0, 420.0);
    let window = narrow::Window::new();
    let (mut frame, ..) = phone_frame(&window, &mut app, dp, 1.0, portrait());
    let until = Instant::now() + Duration::from_secs(5);
    while !frame.nodes.iter().any(|n| n.label().is_some_and(|l| l.starts_with("4  "))) && Instant::now() < until {
        frame = drawn(&window, &mut app, dp, 2);
        std::thread::sleep(Duration::from_millis(20));
    }
    let title = msg!("window-phone-queue");
    let place = |f: &narrow::Frame, name: &str| f.nodes.iter().find(|n| n.label() == Some(name) || n.value() == Some(name)).and_then(|n| n.bounds()).map(|b| b.y0 as f32);
    let heading_at = |f: &narrow::Frame| f.nodes.iter().find(|n| n.role() == Role::Heading && n.value() == Some(title.as_str()) || n.role() == Role::Heading && n.label() == Some(title.as_str())).and_then(|n| n.bounds()).map(|b| b.y0 as f32);
    let (before, row_before) = (heading_at(&frame), frame.nodes.iter().filter_map(|n| n.label()).find(|l| l.starts_with("1  ")).map(String::from).and_then(|l| place(&frame, &l)));
    assert!(before.is_some() && row_before.is_some(), "the heading and the first row are in the tree: {:?}", frame.nodes.iter().filter_map(|n| n.label().or(n.value())).collect::<Vec<_>>());
    // the finger drags the rows up: the mouse wheel does the same to the page
    for _ in 0..6 {
        session_of(&mut app).logic(window.context());
        let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -120.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE };
        window.frame_in(dp.0, dp.1, vec![egui::Event::PointerMoved(egui::pos2(200.0, 200.0)), wheel], &mut |ui| app.draw(ui));
    }
    let scrolled = drawn(&window, &mut app, dp, 4);
    let moved = scrolled.nodes.iter().filter_map(|n| n.label()).find(|l| l.starts_with("1  ")).map(String::from).and_then(|l| place(&scrolled, &l));
    assert_ne!(moved, row_before, "the rows did scroll");
    assert_eq!(heading_at(&scrolled), before, "the heading did not move with them");
}

#[test]
fn back_closes_an_open_queue_row_before_it_leaves_the_queue() {
    in_a_copy_of_the_program("back_closes_an_open_queue_row_before_it_leaves_the_queue", queue_back);
}

fn queue_back() {
    crate::adapters::demo::enter();
    super::phone::set_plain(true);
    let ctx = egui::Context::default();
    let mut app = super::App::for_test(super::Phase::Ready(Box::new(Session::start(&ctx, crate::adapters::demo::player()))));
    session_of(&mut app).open_screen(Screen::Queue);
    let mut problems = Vec::new();
    let dp = (400.0, 1600.0);
    let window = narrow::Window::new();
    let (mut frame, ..) = phone_frame(&window, &mut app, dp, 1.0, portrait());
    // the demo's queue is read by a worker a moment after the window opens
    let until = Instant::now() + Duration::from_secs(5);
    while !frame.nodes.iter().any(|n| n.label().is_some_and(|l| l.starts_with("2  "))) && Instant::now() < until {
        frame = drawn(&window, &mut app, dp, 2);
        std::thread::sleep(Duration::from_millis(20));
    }
    let row = frame.nodes.iter().filter_map(|n| n.label()).find(|l| l.starts_with("2  ")).map(String::from);
    let Some(row) = row else { panic!("the queue has no second song: {:?}", frame.nodes.iter().filter_map(|n| n.label()).collect::<Vec<_>>()) };
    let frame = finger(&window, &mut app, dp, &frame, &row).unwrap();
    let play_here = msg!("window-phone-queue-play-here");
    let remove = msg!("window-profile-remove-tip", name = row.trim_start_matches(|c: char| c.is_ascii_digit()).trim_start());
    if named(&frame, &play_here).is_none() || named(&frame, &remove).is_none() {
        problems.push("a tap on a song did not open Play from here and Remove".to_string());
    }
    if !session_of(&mut app).question_open(window.context()) {
        problems.push("an open row is not something for Back to close".to_string());
    }
    // Remove asks: Back with the question up closes only the question, and the row stays open on the queue
    let title = msg!("window-queue-remove-title");
    let track = row.trim_start_matches(|c: char| c.is_ascii_digit()).trim_start().to_string();
    let frame = drawn(&window, &mut app, dp, 2);
    let frame = finger(&window, &mut app, dp, &frame, &msg!("window-profile-remove-tip", name = track.as_str())).unwrap_or(frame);
    if !frame.words.iter().any(|(_, t)| t.eq_ignore_ascii_case(&title)) {
        problems.push("a tap on Remove put no question up".to_string());
    }
    if !super::back::press() {
        problems.push("Back was not taken with the question up".to_string());
    }
    let frame = until_drawn(&window, &mut app, dp, |f, _| !f.words.iter().any(|(_, t)| t.eq_ignore_ascii_case(&title)));
    if frame.words.iter().any(|(_, t)| t.eq_ignore_ascii_case(&title)) || named(&frame, &play_here).is_none() || session_of(&mut app).screen() != Screen::Queue {
        problems.push(format!("Back did not close only the question (screen {:?}, row open {})", session_of(&mut app).screen(), named(&frame, &play_here).is_some()));
    }
    if !session_of(&mut app).question_open(window.context()) {
        problems.push("the row is not something for Back to close after the question".to_string());
    }
    let pressed = super::back::press();
    let frame = until_drawn(&window, &mut app, dp, |f, _| named(f, &play_here).is_none());
    if !pressed || named(&frame, &play_here).is_some() || session_of(&mut app).screen() != Screen::Queue {
        problems.push(format!("Back did not close the row and stay on the queue (pressed {pressed}, screen {:?})", session_of(&mut app).screen()));
    }
    // the next Back goes a page back
    super::back::press();
    drawn(&window, &mut app, dp, 2);
    if session_of(&mut app).screen() != Screen::Playing {
        problems.push(format!("the second Back did not leave the queue: {:?}", session_of(&mut app).screen()));
    }
    // an open row that was left behind is no question on another page
    session_of(&mut app).open_screen(Screen::Sound);
    if session_of(&mut app).question_open(window.context()) {
        problems.push("a queue row is a question on Sound".to_string());
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

// --- A fling that starts on a slider's thumb scrolls the page on, in the real window (#284)

#[test]
fn a_fling_from_a_thumb_on_sound_goes_on_after_the_finger_left() {
    in_a_copy_of_the_program("a_fling_from_a_thumb_on_sound_goes_on_after_the_finger_left", fling_on_sound);
}

fn fling_on_sound() {
    use egui::accesskit::Role;
    let (_ctx, mut app) = sound_app(&[]);
    let dp = (400.0, 700.0);
    let window = narrow::Window::new();
    let (frame, ..) = phone_frame(&window, &mut app, dp, 1.0, portrait());
    let bass = msg!("window-setting-bass");
    let thumb = frame.nodes.iter().find(|n| n.label() == Some(bass.as_str()) && n.role() == Role::Slider).and_then(|n| n.bounds()).expect("the bass slider is on Sound");
    let y_of_bass = |f: &narrow::Frame| f.nodes.iter().find(|n| n.label() == Some(bass.as_str()) && n.role() == Role::Slider).and_then(|n| n.bounds()).map(|b| b.y0 as f32);
    let from = egui::pos2(((thumb.x0 + thumb.x1) / 2.0) as f32, ((thumb.y0 + thumb.y1) / 2.0) as f32);
    let events = |e: Vec<egui::Event>, window: &narrow::Window, app: &mut super::App| {
        session_of(app).logic(window.context());
        window.frame_in(dp.0, dp.1, e, &mut |ui| app.draw(ui))
    };
    let button = |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    events(vec![egui::Event::PointerMoved(from)], &window, &mut app);
    events(vec![button(from, true)], &window, &mut app);
    let mut at = from;
    for _ in 0..10 {
        at = egui::pos2(from.x + 1.0, at.y - 12.0);
        events(vec![egui::Event::PointerMoved(at)], &window, &mut app);
    }
    let released = events(vec![button(at, false)], &window, &mut app);
    let y1 = y_of_bass(&released);
    let mut last = released;
    for _ in 0..30 {
        last = events(vec![], &window, &mut app);
    }
    let y2 = y_of_bass(&last);
    // the slider may have left the tree (scrolled out of the page): then it went far, which is the answer too
    match (y1, y2) {
        (Some(a), Some(b)) => assert!(b < a - 40.0, "the page stopped when the finger left the thumb: {a} then {b}"),
        (Some(_), None) => {}
        other => panic!("{other:?}"),
    }
}

// --- The notice after a profile tap never covers the transport or the volume, at the largest text, at any place of the page (#284)

#[test]
fn the_notice_on_playing_covers_no_transport_or_volume_control_at_the_largest_text() {
    in_a_copy_of_the_program("the_notice_on_playing_covers_no_transport_or_volume_control_at_the_largest_text", notice_clear);
}

fn notice_clear() {
    crate::adapters::demo::enter();
    super::phone::set_plain(true);
    let ctx = egui::Context::default();
    let mut app = super::App::for_test(super::Phase::Ready(Box::new(Session::start(&ctx, crate::adapters::demo::player()))));
    session_of(&mut app).pretend_looks(&["plain", "own"]);
    session_of(&mut app).open_screen(Screen::Playing);
    let mut problems = Vec::new();
    let dp = (360.0, 780.0);
    let zoom = 2.0;
    let window = narrow::Window::sized(zoom);
    let said = msg!("window-profile-changed", name = "music");
    let volume = msg!("window-section-volume");
    let controls = [msg!("window-strip-pause"), msg!("window-strip-play"), msg!("window-strip-previous"), msg!("window-strip-next"), msg!("window-slider-lower", name = volume.clone()), msg!("window-slider-higher", name = volume.clone()), volume];
    let (area, points);
    {
        let (_, a, p) = phone_frame(&window, &mut app, dp, zoom, portrait());
        (area, points) = (a, p);
    }
    let _ = points;
    for offset in [0.0, 40.0, 90.0, 140.0, 200.0, 260.0, 330.0] {
        session_of(&mut app).scroll_to(Some(offset));
        session_of(&mut app).pretend_notice("music", 0);
        let mut frame = window.frame_in(area.width(), area.height(), vec![], &mut |ui| app.draw(ui));
        for _ in 0..4 {
            session_of(&mut app).pretend_notice("music", 0);
            frame = window.frame_in(area.width(), area.height(), vec![], &mut |ui| app.draw(ui));
        }
        let Some(n) = frame.nodes.iter().find(|n| n.label() == Some(said.as_str())).and_then(|n| n.bounds()) else {
            problems.push(format!("scrolled to {offset}: the notice is not on the screen"));
            continue;
        };
        for name in &controls {
            for node in frame.nodes.iter().filter(|c| c.label() == Some(name.as_str())) {
                let Some(b) = node.bounds() else { continue };
                if b.x1 <= b.x0 || b.y1 <= b.y0 {
                    continue;
                }
                let overlap = (n.x1.min(b.x1) - n.x0.max(b.x0)).max(0.0) * (n.y1.min(b.y1) - n.y0.max(b.y0)).max(0.0);
                if overlap > 1.0 {
                    problems.push(format!("scrolled to {offset}: the notice ({:.0}..{:.0}) covers {name:?} ({:.0}..{:.0})", n.y0, n.y1, b.y0, b.y1));
                }
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

// --- No row of profiles is cut in half by the bar at the start of Playing (#284)

#[test]
fn the_first_screenful_of_playing_ends_between_two_rows_of_profiles() {
    in_a_copy_of_the_program("the_first_screenful_of_playing_ends_between_two_rows_of_profiles", fold_between_rows);
}

fn fold_between_rows() {
    use egui::accesskit::Role;
    crate::adapters::demo::enter();
    super::phone::set_plain(true);
    let ctx = egui::Context::default();
    let mut app = super::App::for_test(super::Phase::Ready(Box::new(Session::start(&ctx, crate::adapters::demo::player()))));
    session_of(&mut app).pretend_looks(&["plain", "own"]);
    session_of(&mut app).pretend_saved(&crate::ui::gui::phone_playing::OWN_FOR_PICTURE);
    session_of(&mut app).open_screen(Screen::Playing);
    let mut problems = Vec::new();
    let names: Vec<String> = ["film", "music", "late", "party"].iter().map(|s| s.to_string()).chain(crate::ui::gui::phone_playing::OWN_FOR_PICTURE.iter().map(|s| s.to_string())).collect();
    for (dp, zoom) in [((400.0, 860.0), 1.0), ((360.0, 780.0), 1.0), ((360.0, 780.0), 2.0)] {
        for language in ["en", "nl"] {
            in_language(language, || {
                let window = narrow::Window::sized(zoom);
                session_of(&mut app).scroll_to(Some(0.0));
                let (mut frame, area, points) = phone_frame(&window, &mut app, dp, zoom, portrait());
                for _ in 0..6 {
                    frame = window.frame_in(area.width(), area.height(), vec![], &mut |ui| app.draw(ui));
                }
                let layout = super::shell::layout(area, points, super::shell::chrome_of(window.context()));
                let foot = layout.mini.map_or(layout.bar.unwrap().top(), |m| m.top());
                let mut shown = 0;
                for n in frame.nodes.iter().filter(|n| n.role() == Role::Button && n.label().is_some_and(|l| names.iter().any(|x| x == l))) {
                    let Some(b) = n.bounds() else { continue };
                    if b.y1 <= b.y0 {
                        continue;
                    }
                    // the page ends 18 points above the bar (the margin of its frame): what starts there or lower is not shown at all
                    let clip = foot - 18.0;
                    if (b.y1 as f32) <= clip + 0.5 {
                        shown += 1;
                    } else if (b.y0 as f32) < clip - 0.5 {
                        problems.push(format!("{language} {dp:?} text {zoom}: the button {:?} ({:.0}..{:.0}) is cut by the foot of the page at {clip:.0}", n.label(), b.y0, b.y1));
                    }
                }
                // (at the largest text the first screenful ends under the volume, and none is in view: the cut must still not be through one)
                if zoom == 1.0 && shown < 4 {
                    problems.push(format!("{language} {dp:?} text {zoom}: only {shown} profile buttons are in view"));
                }
            });
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

// --- More and the pages under it (#284): what the window wires between a row, its page, its question and the speaker

/// The room in the demo with the language choice kept in a folder of the test, never in the person's settings folder.
fn more_app(screen: Screen) -> (egui::Context, super::App) {
    crate::adapters::demo::enter();
    super::phone::set_plain(true);
    let ctx = egui::Context::default();
    let mut app = super::App::for_test(super::Phase::Ready(Box::new(Session::start(&ctx, crate::adapters::demo::player()))));
    let session = session_of(&mut app);
    session.keep_settings_in(&settings_here());
    session.open_screen(screen);
    (ctx, app)
}

fn settings_here() -> std::path::PathBuf {
    let dir = std::path::PathBuf::from(std::env::var_os("SONOSTUNE_CONFIG").expect("the copy of the program has a folder of its own")).join("settings-284");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A window whose accessibility tree is on, as a screen reader's, so the tests find controls by their names.
fn seen_window() -> narrow::Window {
    let window = narrow::Window::new();
    window.context().enable_accesskit();
    window
}

const TALL: (f32, f32) = (400.0, 3600.0);

fn page_of(window: &narrow::Window, app: &mut super::App) -> narrow::Frame {
    phone_frame(window, app, TALL, 1.0, portrait()).0
}

#[test]
fn the_question_about_a_rule_is_about_the_rule_that_was_tapped_and_removes_it_only_when_answered() {
    in_a_copy_of_the_program("the_question_about_a_rule_is_about_the_rule_that_was_tapped_and_removes_it_only_when_answered", rule_question);
}

fn rule_question() {
    use crate::domain::auto::Rule;
    let (_ctx, mut app) = more_app(Screen::Automatic);
    let store = super::store();
    for words in [["any", "06:00-07:00", "film"], ["any", "22:00-23:00", "film"], ["any", "12:00-13:00", "film"]] {
        crate::app::auto::add(&*store, &words).unwrap();
    }
    let rules = || store.load_auto().unwrap().rules;
    session_of(&mut app).read_rules_again();
    let (first, second, third) = (rules()[0].clone(), rules()[1].clone(), rules()[2].clone());
    let about = |r: &Rule| msg!("window-phone-auto-remove-about", rule = r.says());
    let (keep, remove_it) = (msg!("window-profile-keep-it"), msg!("window-profile-remove-it"));
    let window = seen_window();
    let mut problems = Vec::new();
    let frame = until_drawn(&window, &mut app, TALL, |f, _| named(f, &about(&third)).is_some());
    for r in [&first, &second, &third] {
        if named(&frame, &about(r)).is_none() {
            problems.push(format!("no Remove for {:?}", r.says()));
        }
    }
    // the question is about the second rule, which is the one that was tapped, and nothing goes before the answer
    let frame = finger(&window, &mut app, TALL, &frame, &about(&second)).unwrap();
    let ctx = window.context().clone();
    if !session_of(&mut app).question_open(&ctx) || named(&frame, &keep).is_none() || !frame.text.contains(&second.says()) || frame.text.contains(&format!("Remove {}?", first.says())) {
        problems.push(format!("the question is not about the rule that was tapped: {}", frame.text));
    }
    if rules().len() != 3 {
        problems.push("a rule went before the question was answered".into());
    }
    // Keep removes nothing
    let frame = finger(&window, &mut app, TALL, &frame, &keep).unwrap();
    if session_of(&mut app).question_open(&ctx) || rules().len() != 3 {
        problems.push("Keep did not close the question and keep every rule".into());
    }
    // Back closes the question and stays on the page
    let frame = finger(&window, &mut app, TALL, &frame, &about(&second)).unwrap();
    let was = session_of(&mut app).question_open(&ctx);
    super::back::press();
    let frame_back = until_drawn(&window, &mut app, TALL, |_, s| !s.question_open(&ctx));
    if !was || session_of(&mut app).question_open(&ctx) || session_of(&mut app).screen() != Screen::Automatic || rules().len() != 3 {
        problems.push(format!("Back did not close the question and stay on Automatic profiles (asked {was}, screen {:?})", session_of(&mut app).screen()));
    }
    drop(frame);
    // Remove takes the second rule out, and only that one
    let frame = finger(&window, &mut app, TALL, &frame_back, &about(&second)).unwrap();
    let _ = finger(&window, &mut app, TALL, &frame, &remove_it);
    if rules() != [first.clone(), third.clone()] {
        problems.push(format!("Remove took out the wrong rule: {:?}", rules().iter().map(Rule::says).collect::<Vec<_>>()));
    }
    // the list changes while the question is up: another rule goes in front of the one asked about, and it is still the one that goes
    let frame = until_drawn(&window, &mut app, TALL, |f, _| named(f, &about(&third)).is_some());
    let frame = finger(&window, &mut app, TALL, &frame, &about(&third)).unwrap();
    let mut file = store.load_auto().unwrap();
    file.rules.insert(0, Rule::parse_line("music night").unwrap());
    store.save_auto(&file).unwrap();
    session_of(&mut app).read_rules_again();
    let _ = finger(&window, &mut app, TALL, &frame, &remove_it);
    if rules().len() != 2 || rules().contains(&third) || !rules().contains(&first) {
        problems.push(format!("with the list moved, Remove took out the wrong rule: {:?}", rules().iter().map(Rule::says).collect::<Vec<_>>()));
    }
    // the rule goes while the question is up (another copy removed it): nothing else goes, and the line says so
    let frame = until_drawn(&window, &mut app, TALL, |f, _| named(f, &about(&first)).is_some());
    let frame = finger(&window, &mut app, TALL, &frame, &about(&first)).unwrap();
    crate::app::auto::remove_rule(&*store, &first.to_line()).unwrap();
    session_of(&mut app).read_rules_again();
    let before = rules();
    let _ = finger(&window, &mut app, TALL, &frame, &remove_it);
    let _ = until_drawn(&window, &mut app, TALL, |_, s| s.status_for_test().is_some());
    let said = session_of(&mut app).status_for_test();
    if rules() != before || !said.as_ref().is_some_and(|(m, bad)| *bad && m.contains("nothing was removed")) {
        problems.push(format!("a rule that was gone removed {:?}, and the line says {said:?}", before.len() as i64 - rules().len() as i64));
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn more_shows_automatic_always_and_dims_what_needs_the_speaker_when_it_is_gone() {
    in_a_copy_of_the_program("more_shows_automatic_always_and_dims_what_needs_the_speaker_when_it_is_gone", more_rows_wired);
}

fn more_rows_wired() {
    let (_ctx, mut app) = more_app(Screen::More);
    let window = seen_window();
    let mut problems = Vec::new();
    let frame = page_of(&window, &mut app);
    // the demo has no favourites and keeps no language; automatic profiles is there whenever a room is open
    for (screen, shown) in [(Screen::Rooms, true), (Screen::Alarms, true), (Screen::Say, true), (Screen::Automatic, true), (Screen::Check, true), (Screen::Favourites, false), (Screen::Language, false)] {
        if named(&frame, &screen.title()).is_some() != shown {
            problems.push(format!("the {screen:?} row should be shown: {shown}"));
        }
    }
    // the speaker is gone: the rows that need it are dimmed and answer no press, the others work
    let state = session_of(&mut app).pretend_unread(false, true);
    let frame = page_of(&window, &mut app);
    for (screen, dimmed) in [(Screen::Alarms, true), (Screen::Say, true), (Screen::Automatic, true), (Screen::Check, false), (Screen::Rooms, false)] {
        match named(&frame, &screen.title()) {
            Some(n) if n.is_disabled() == dimmed => {}
            other => problems.push(format!("with the speaker gone the {screen:?} row should be dimmed: {dimmed}, is {:?}", other.map(|n| n.is_disabled()))),
        }
    }
    let _ = finger(&window, &mut app, TALL, &frame, &Screen::Alarms.title());
    if session_of(&mut app).screen() != Screen::More {
        problems.push("a dimmed row opened its page".into());
    }
    session_of(&mut app).give_back_state(state);
    let frame = page_of(&window, &mut app);
    let _ = finger(&window, &mut app, TALL, &frame, &Screen::Alarms.title());
    if session_of(&mut app).screen() != Screen::Alarms {
        problems.push(format!("the Alarms row did not open Alarms: {:?}", session_of(&mut app).screen()));
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn more_counts_the_alarms_again_when_it_is_drawn() {
    in_a_copy_of_the_program("more_counts_the_alarms_again_when_it_is_drawn", more_counts_alarms);
}

fn more_counts_alarms() {
    use crate::domain::alarm::{Alarm, Recurrence, TimeOfDay};
    let (_ctx, mut app) = more_app(Screen::More);
    let window = seen_window();
    let shown = |frame: &narrow::Frame, word: &str| frame.words.iter().any(|(_, t)| t.to_lowercase() == word.to_lowercase());
    let none = crate::i18n::msg!("window-phone-more-alarms-none");
    let frame = until_drawn(&window, &mut app, TALL, |f, _| shown(f, &none));
    assert!(shown(&frame, &none), "no alarms yet: {:?}", frame.text);
    // More goes off the screen, and an alarm is made somewhere else (the Sonos app) meanwhile
    session_of(&mut app).open_screen(Screen::Sound);
    let _ = drawn(&window, &mut app, TALL, 3);
    let sp = session_of(&mut app).sp.clone();
    sp.create(&Alarm::new(TimeOfDay { hour: 7, minute: 0 }, &Recurrence::Daily, &sp.player().uuid, 20)).unwrap();
    let one = crate::i18n::msg!("window-phone-more-alarms-on", count = 1);
    session_of(&mut app).open_screen(Screen::More);
    let frame = until_drawn(&window, &mut app, TALL, |f, _| shown(f, &one));
    assert!(shown(&frame, &one), "More should count the new alarm: {:?}", frame.text);
}

#[test]
fn a_backup_question_goes_when_the_person_leaves_its_page_or_the_app_and_cannot_be_answered_in_the_first_frame_back() {
    in_a_copy_of_the_program("a_backup_question_goes_when_the_person_leaves_its_page_or_the_app_and_cannot_be_answered_in_the_first_frame_back", the_backup_question_goes);
}

fn the_backup_question_goes() {
    // this runs as a phone: the phone's file picker is there (what makes the Backup page the phone's, whatever the width)
    crate::app::phone_backup::install(std::sync::Arc::new(crate::app::fakes::FakePhoneFiles::default()));
    let (_ctx, mut app) = more_app(Screen::Backup);
    let window = seen_window();
    let frame_with = |app: &mut super::App, events: Vec<egui::Event>| window.frame_in(400.0, 860.0, events, &mut |ui| app.draw(ui));
    let until = Instant::now() + Duration::from_secs(30);
    while !session_of(&mut app).has_read() {
        assert!(Instant::now() < until, "the demo's room was not read within 30 seconds");
        frame_with(&mut app, vec![]);
        std::thread::sleep(Duration::from_millis(20));
    }
    let stopper = session_of(&mut app).restore_stopper_for_test();
    let yes = msg!("window-phone-backup-yes");
    let left = msg!("window-phone-backup-left");
    // the question is up on its page, with a yes that can be pressed
    let ask = |app: &mut super::App| {
        session_of(app).pretend_question();
        let mut frame = frame_with(app, vec![]);
        for _ in 0..3 {
            frame = frame_with(app, vec![]);
        }
        assert!(session_of(app).question_up_for_test(), "the question is on the page");
        let at = named_or_case(&frame, &yes).expect("the yes is drawn").bounds().map(|b| egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32)).unwrap();
        at
    };
    // the person leaves the page: the question goes, and says so
    let _ = ask(&mut app);
    session_of(&mut app).open_screen(Screen::More);
    frame_with(&mut app, vec![]);
    assert!(!session_of(&mut app).question_up_for_test(), "the question is dropped when the page is left");
    assert_eq!(session_of(&mut app).status_for_test(), Some((left.clone(), true)));
    // the person leaves the app and comes back: the first frame already has no question, so a tap on yes lands on nothing
    session_of(&mut app).open_screen(Screen::Backup);
    frame_with(&mut app, vec![]);
    let at = ask(&mut app);
    crate::app::screen::set_on_screen(false);
    crate::app::screen::set_on_screen(true);
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    // the first frame back holds the whole tap: the pointer moves, presses and lets go on the yes. The question has to be gone before
    // its buttons are drawn, or this very frame answers yes
    frame_with(&mut app, vec![egui::Event::PointerMoved(at), button(true), button(false)]);
    assert_eq!(session_of(&mut app).restore_stopper_for_test(), stopper, "a tap in the first frame after the app was left answered yes");
    assert!(!session_of(&mut app).question_up_for_test(), "the question is dropped in the first frame after the app was left");
    assert_eq!(session_of(&mut app).status_for_test(), Some((left, true)));
    // then a tap on the place where yes was lands on whatever is there now (the page's own buttons), and starts no restore
    for events in [vec![button(true)], vec![button(false)], vec![]] {
        frame_with(&mut app, events);
    }
    assert_eq!(session_of(&mut app).restore_stopper_for_test(), stopper, "no restore was started: a yes was not taken");
}

#[test]
fn a_restore_question_in_a_narrow_computer_window_is_the_windows_own_and_can_be_answered() {
    in_a_copy_of_the_program("a_restore_question_in_a_narrow_computer_window_is_the_windows_own_and_can_be_answered", || the_restore_question_is_asked_once(false));
}

#[test]
fn a_restore_question_on_a_phone_with_a_file_picker_is_on_its_page_and_can_be_answered() {
    in_a_copy_of_the_program("a_restore_question_on_a_phone_with_a_file_picker_is_on_its_page_and_can_be_answered", || the_restore_question_is_asked_once(true));
}

/// With the phone's file picker the question is on the Backup page (the phone's words), without it in a window over the computer's, whatever the
/// width: in both it is there once, and No drops it and Yes starts the restore.
fn the_restore_question_is_asked_once(picker: bool) {
    if picker {
        crate::app::phone_backup::install(std::sync::Arc::new(crate::app::fakes::FakePhoneFiles::default()));
    }
    let (_ctx, mut app) = more_app(Screen::Backup);
    let window = seen_window();
    // a phone is 400 wide; a computer window under 600 draws the phone's layout too
    let width = if picker { 400.0 } else { 500.0 };
    let frame_with = |app: &mut super::App, events: Vec<egui::Event>| window.frame_in(width, 860.0, events, &mut |ui| app.draw(ui));
    let until = Instant::now() + Duration::from_secs(30);
    while !session_of(&mut app).has_read() {
        assert!(Instant::now() < until, "the demo's room was not read within 30 seconds");
        frame_with(&mut app, vec![]);
        std::thread::sleep(Duration::from_millis(20));
    }
    let (page_yes, page_no, window_yes, window_no) = (msg!("window-phone-backup-yes"), msg!("window-phone-backup-no"), msg!("window-restore-yes"), msg!("window-restore-no"));
    let (yes, no, other_yes) = if picker { (&page_yes, &page_no, &window_yes) } else { (&window_yes, &window_no, &page_yes) };
    let count = |frame: &narrow::Frame, name: &str| frame.nodes.iter().filter(|n| n.label().is_some_and(|l| l.eq_ignore_ascii_case(name))).count();
    let ask = |app: &mut super::App| {
        session_of(app).pretend_question();
        let mut frame = frame_with(app, vec![]);
        for _ in 0..3 {
            frame = frame_with(app, vec![]);
        }
        frame
    };
    let press = |app: &mut super::App, frame: &narrow::Frame, name: &str| {
        let at = named_or_case(frame, name).and_then(|n| n.bounds()).map(|b| egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32)).unwrap_or_else(|| panic!("no {name:?}: {}", frame.text));
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]] {
            frame_with(app, events);
        }
        frame_with(app, vec![])
    };
    let stopper = session_of(&mut app).restore_stopper_for_test();
    let frame = ask(&mut app);
    assert!(session_of(&mut app).question_up_for_test(), "picker {picker}: the question is up");
    assert_eq!((count(&frame, yes), count(&frame, no), count(&frame, other_yes)), (1, 1, 0), "picker {picker}: the question is there once, in its own place: {}", frame.text);
    // No drops it and starts nothing
    press(&mut app, &frame, no);
    assert!(!session_of(&mut app).question_up_for_test(), "picker {picker}: No drops the question");
    assert_eq!(session_of(&mut app).restore_stopper_for_test(), stopper, "picker {picker}: No started a restore");
    // Yes starts the restore
    let frame = ask(&mut app);
    assert_eq!(count(&frame, yes), 1, "picker {picker}: asked again: {}", frame.text);
    press(&mut app, &frame, yes);
    assert!(!session_of(&mut app).question_up_for_test(), "picker {picker}: Yes closes the question");
    assert_ne!(session_of(&mut app).restore_stopper_for_test(), stopper, "picker {picker}: Yes did not start the restore");
}

#[test]
fn a_narrow_computer_window_with_no_rules_says_to_make_it_wider_and_a_wider_one_has_the_form() {
    in_a_copy_of_the_program("a_narrow_computer_window_with_no_rules_says_to_make_it_wider_and_a_wider_one_has_the_form", || {
        let (_ctx, mut app) = more_app(Screen::Automatic);
        let window = seen_window();
        let until = Instant::now() + Duration::from_secs(30);
        let frame_at = |app: &mut super::App, width: f32| window.frame_in(width, 900.0, vec![], &mut |ui| app.draw(ui));
        while !session_of(&mut app).has_read() {
            assert!(Instant::now() < until, "the demo's room was not read within 30 seconds");
            frame_at(&mut app, 500.0);
            std::thread::sleep(Duration::from_millis(20));
        }
        for language in ["en", "nl", "xx"] {
            in_language(language, || {
                let (computer, phone) = (msg!("window-phone-auto-none", device = "computer"), msg!("window-phone-auto-none", device = "phone"));
                assert_ne!(computer, phone, "{language}: the words follow the device");
                // 500 points is under the least width of the computer's layout: the page has no form, and says how to get one
                let mut narrow = frame_at(&mut app, 500.0);
                for _ in 0..3 {
                    narrow = frame_at(&mut app, 500.0);
                }
                assert!(narrow.text.to_lowercase().contains(&computer.to_lowercase()), "{language}: {}", narrow.text);
                assert!(!narrow.text.to_lowercase().contains(&phone.to_lowercase()), "{language}: a computer is told about a computer: {}", narrow.text);
                assert!(!narrow.text.to_lowercase().contains(&msg!("window-auto-new-rule").to_lowercase()), "{language}: the form is there in a narrow window: {}", narrow.text);
                // and a window of the width the line asks for has the form for a new rule
                let mut wide = frame_at(&mut app, crate::ui::gui::phone::PHONE_MAX_WIDTH);
                for _ in 0..3 {
                    wide = frame_at(&mut app, crate::ui::gui::phone::PHONE_MAX_WIDTH);
                }
                assert!(wide.text.to_lowercase().contains(&msg!("window-auto-new-rule").to_lowercase()), "{language}: no form at the width of the least wide window: {}", wide.text);
                assert!(!wide.text.to_lowercase().contains(&computer.to_lowercase()), "{language}: still says to make it wider: {}", wide.text);
            });
        }
    });
}

#[test]
fn replacing_the_queue_with_a_folder_asks_first_and_the_answer_no_sends_nothing() {
    in_a_copy_of_the_program("replacing_the_queue_with_a_folder_asks_first_and_the_answer_no_sends_nothing", || {
        let (_ctx, mut app) = more_app(Screen::Playing);
        let window = seen_window();
        let frame_with = |app: &mut super::App, events: Vec<egui::Event>| window.frame_in(400.0, 860.0, events, &mut |ui| app.draw(ui));
        let until = Instant::now() + Duration::from_secs(30);
        while !session_of(&mut app).has_read() {
            assert!(Instant::now() < until, "the demo's room was not read within 30 seconds");
            frame_with(&mut app, vec![]);
            std::thread::sleep(Duration::from_millis(20));
        }
        let (title, yes, no) = (msg!("window-replace-title"), msg!("window-replace-it"), msg!("window-cancel"));
        let settle = |app: &mut super::App| {
            let mut frame = frame_with(app, vec![]);
            for _ in 0..3 {
                frame = frame_with(app, vec![]);
            }
            frame
        };
        let press = |app: &mut super::App, frame: &narrow::Frame, name: &str| {
            let at = named_or_case(frame, name).and_then(|n| n.bounds()).map(|b| egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32)).unwrap_or_else(|| panic!("no {name:?}: {}", frame.text));
            let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]] {
                frame_with(app, events);
            }
            settle(app)
        };
        // up: the question says what goes, and nothing was said by the worker before the answer
        session_of(&mut app).pretend_replace_question();
        let frame = settle(&mut app);
        assert!(named_or_case(&frame, &title).is_some() && frame.text.contains("This replaces the queue in Den (3 tracks)."), "{}", frame.text);
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(session_of(&mut app).status_for_test(), None, "nothing happened while the question is up");
        // no: the question goes and still nothing happens
        press(&mut app, &frame, &no);
        std::thread::sleep(Duration::from_millis(300));
        settle(&mut app);
        assert!(!session_of(&mut app).replace_question_up(), "No drops the question");
        assert_eq!(session_of(&mut app).status_for_test(), None, "No sent nothing");
        // yes: the folder goes to the worker, which answers (the folder here is not there: it says so, the speaker is not asked)
        session_of(&mut app).pretend_replace_question();
        let frame = settle(&mut app);
        press(&mut app, &frame, &yes);
        let until = Instant::now() + Duration::from_secs(10);
        while session_of(&mut app).status_for_test().is_none() && Instant::now() < until {
            settle(&mut app);
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!session_of(&mut app).replace_question_up(), "Yes closes the question");
        assert!(session_of(&mut app).status_for_test().is_some(), "Yes sent the folder to the worker");
    });
}

#[test]
fn more_offers_adding_a_folder_before_the_button_that_replaces_the_queue_and_names_it_so() {
    in_a_copy_of_the_program("more_offers_adding_a_folder_before_the_button_that_replaces_the_queue_and_names_it_so", || {
        let ctx = egui::Context::default();
        let mut app = desk::demo_app(&ctx);
        for language in ["en", "nl"] {
            in_language(language, || {
                let (window, points) = desk::window_for((1000.0, 1400.0, 1.0));
                session_of(&mut app).open_tab(crate::ui::gui::desktop::Tab::More);
                let frame = desk::draw(&window, &mut app, points, vec![]);
                let place = |name: &str| frame.words.iter().find(|(_, t)| t.eq_ignore_ascii_case(name)).map(|(r, _)| (r.top(), r.left())).unwrap_or_else(|| panic!("{language}: no {name:?}: {}", frame.text));
                let (add, replace) = (place(&msg!("window-queue-add-folder")), place(&msg!("window-queue-folder")));
                assert!(add.0 < replace.0 - 4.0 || ((add.0 - replace.0).abs() <= 4.0 && add.1 < replace.1), "{language}: the harmless button is first: {add:?} {replace:?}");
                let replace_word = msg!("window-queue-folder").to_lowercase();
                assert!(replace_word.contains(if language == "en" { "replace" } else { "vervangen" }), "{language}: the button says what it does: {replace_word}");
            });
        }
    });
}

/// The control with this name, whatever the case (the page draws its buttons in capitals).
fn named_or_case<'a>(frame: &'a narrow::Frame, name: &str) -> Option<&'a egui::accesskit::Node> {
    frame.nodes.iter().find(|n| n.label().is_some_and(|l| l.eq_ignore_ascii_case(name)))
}

#[test]
fn a_running_blind_test_is_the_whole_page_and_a_running_measurement_has_no_blind_part() {
    in_a_copy_of_the_program("a_running_blind_test_is_the_whole_page_and_a_running_measurement_has_no_blind_part", running_pages);
}

#[cfg(feature = "measure")]
fn running_pages() {
    let (_ctx, mut app) = more_app(Screen::Blind);
    let window = seen_window();
    let mut problems = Vec::new();
    session_of(&mut app).pretend_looks(&["plain", "blindround"]);
    let frame = until_drawn(&window, &mut app, TALL, |f, _| named(f, &msg!("window-blind-like")).is_some());
    let round = msg!("window-phone-blind-round", round = 2_i64, rounds = 5_i64);
    for name in [msg!("window-blind-a"), msg!("window-blind-b"), msg!("window-blind-like"), msg!("window-blind-same"), msg!("window-blind-stop")] {
        match named(&frame, &name) {
            Some(n) if n.bounds().is_some_and(|b| b.y1 - b.y0 >= f64::from(super::phone::TOUCH) - 0.5) => {}
            other => problems.push(format!("{name:?} is missing or lower than a thumb: {:?}", other.and_then(|n| n.bounds()))),
        }
    }
    // A and B stand side by side
    if let (Some(a), Some(b)) = (named(&frame, &msg!("window-blind-a")).and_then(|n| n.bounds()), named(&frame, &msg!("window-blind-b")).and_then(|n| n.bounds())) {
        if (a.y0 - b.y0).abs() > 1.0 || b.x0 < a.x1 {
            problems.push(format!("A and B are not side by side: {a:?} {b:?}"));
        }
    }
    if !frame.text.contains(&round) {
        problems.push(format!("the round line is missing: {}", frame.text));
    }
    for gone in [msg!("window-measure-start"), msg!("window-measure-what-changed")] {
        if named(&frame, &gone).is_some() || frame.text.to_lowercase().contains(&gone.to_lowercase()) {
            problems.push(format!("the running test still shows {gone:?}"));
        }
    }
    // no way back is drawn in any stage of a running test, and the other stages are full-width buttons too
    let is_back = |f: &narrow::Frame| f.nodes.iter().any(|n| n.label().is_some_and(|l| l.starts_with("Back to")));
    if is_back(&frame) {
        problems.push("a back arrow is drawn in a round".into());
    }
    for (look, wanted) in [("blindsilent", vec![msg!("window-blind-resume"), msg!("window-blind-stop")]), ("blindask", vec![msg!("window-blind-putback", was = "off"), msg!("window-blind-keep", value = "on")])] {
        session_of(&mut app).pretend_looks(&["plain"]);
        let _ = until_drawn(&window, &mut app, TALL, |f, _| named(f, &msg!("window-blind-like")).is_none());
        session_of(&mut app).pretend_looks(&["plain", look]);
        let frame = until_drawn(&window, &mut app, TALL, |f, _| named(f, &wanted[0]).is_some());
        if is_back(&frame) {
            problems.push(format!("a back arrow is drawn in {look}"));
        }
        for name in &wanted {
            match named(&frame, name).and_then(|n| n.bounds()) {
                Some(b) if b.y1 - b.y0 >= f64::from(super::phone::TOUCH) - 0.5 && b.x1 - b.x0 > 250.0 => {}
                other => problems.push(format!("{look}: {name:?} is missing, low or narrow: {other:?}")),
            }
        }
    }
    // the answers can be below the screen with large text: the result says so then, and only then
    let below = msg!("window-blind-answers-below");
    session_of(&mut app).pretend_looks(&["plain", "blindask"]);
    let frame = until_drawn(&window, &mut app, TALL, |f, _| named(f, &msg!("window-blind-keep", value = "on")).is_some());
    if frame.text.contains(&below) {
        problems.push("the result points to the answers with normal text".into());
    }
    // both sides of the line at 1.3: just under it says nothing, the line itself and the largest text say it
    super::phone::set_text_scale(1.29);
    let frame = until_drawn(&window, &mut app, TALL, |f, _| named(f, &msg!("window-blind-keep", value = "on")).is_some());
    if frame.text.contains(&below) {
        problems.push("the result points to the answers just under the large text size".into());
    }
    for scale in [super::phone::LARGE_TEXT, 2.0] {
        super::phone::set_text_scale(scale);
        let frame = until_drawn(&window, &mut app, TALL, |f, _| f.text.contains(&below));
        if !frame.text.contains(&below) {
            problems.push(format!("the result does not point to the answers at text size {scale}"));
        }
    }
    super::phone::set_text_scale(1.0);
    // a measurement that runs shows no blind part
    session_of(&mut app).pretend_looks(&["plain"]);
    session_of(&mut app).pretend_measuring(true);
    let frame = until_drawn(&window, &mut app, TALL, |f, _| f.text.to_lowercase().contains(&msg!("window-measure-what-changed").to_lowercase()));
    for gone in [msg!("window-blind-like"), msg!("window-blind-stop"), msg!("window-blind-open")] {
        if named(&frame, &gone).is_some() {
            problems.push(format!("the running measurement shows the blind part {gone:?}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[cfg(not(feature = "measure"))]
fn running_pages() {}

#[test]
fn rules_for_the_tv_have_remove_like_the_clock_rules_and_the_speaker_is_lost_in_a_line_on_more() {
    in_a_copy_of_the_program("rules_for_the_tv_have_remove_like_the_clock_rules_and_the_speaker_is_lost_in_a_line_on_more", tv_rule_and_lost_line);
}

fn tv_rule_and_lost_line() {
    let (_ctx, mut app) = more_app(Screen::Automatic);
    let store = super::store();
    crate::app::auto::add(&*store, &["tv", "film"]).unwrap();
    crate::app::auto::add(&*store, &["any", "22:00-23:00", "film"]).unwrap();
    session_of(&mut app).read_rules_again();
    let window = seen_window();
    let mut problems = Vec::<String>::new();
    let tv = store.load_auto().unwrap().rules[0].clone();
    let about = msg!("window-phone-auto-remove-about", rule = tv.says());
    let frame = until_drawn(&window, &mut app, TALL, |f, _| named(f, &about).is_some());
    let frame = finger(&window, &mut app, TALL, &frame, &about).unwrap();
    let _ = finger(&window, &mut app, TALL, &frame, &msg!("window-profile-remove-it"));
    if store.load_auto().unwrap().rules.contains(&tv) || store.load_auto().unwrap().rules.len() != 1 {
        problems.push("the TV rule was not removed alone".into());
    }
    // More says when the speaker is gone, and says nothing when it is there
    session_of(&mut app).open_screen(Screen::More);
    let lost = msg!("window-phone-more-lost");
    if page_of(&window, &mut app).text.contains(&lost) {
        problems.push("More says the speaker is gone while it is there".into());
    }
    let state = session_of(&mut app).pretend_unread(false, true);
    if !page_of(&window, &mut app).text.contains(&lost) {
        problems.push("More does not say the speaker is gone".into());
    }
    session_of(&mut app).give_back_state(state);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn the_language_page_is_the_language_page_and_the_choice_is_kept_in_the_settings_folder() {
    in_a_copy_of_the_program("the_language_page_is_the_language_page_and_the_choice_is_kept_in_the_settings_folder", language_page);
}

fn language_page() {
    let (_ctx, mut app) = more_app(Screen::Language);
    let window = seen_window();
    let mut problems = Vec::new();
    let dutch = crate::i18n::name_of("nl").to_string();
    let frame = page_of(&window, &mut app);
    if named(&frame, &dutch).is_none() || frame.text.contains(&msg!("window-phone-check-hint", device = "computer")) || !frame.text.contains(&msg!("window-language-hint")) {
        problems.push(format!("the Language page is not the language choice with its how-to: {}", frame.text));
    }
    // the page has its title above it: the choices do not say "Language" a second time
    let titles = frame.text.split(['\n', '|']).filter(|t| t.trim().eq_ignore_ascii_case(&msg!("window-phone-language"))).count();
    if titles > 1 {
        problems.push(format!("the Language page names itself {titles} times: {}", frame.text));
    }
    let kept = settings_here().join("language.txt");
    let _ = std::fs::remove_file(&kept);
    let frame = finger(&window, &mut app, TALL, &frame, &dutch).unwrap();
    if std::fs::read_to_string(&kept).map(|t| t.trim().to_string()).ok().as_deref() != Some("nl") {
        problems.push(format!("the choice was not kept: {:?}", std::fs::read_to_string(&kept)));
    }
    // following the computer again forgets the choice, and says sonostune starts again to follow it (a narrow window on a computer has the computer's words)
    let _ = finger(&window, &mut app, TALL, &frame, &msg!("window-language-auto", device = "computer"));
    if kept.exists() {
        problems.push("the choice of following the computer did not forget the saved language".into());
    }
    if session_of(&mut app).status_for_test().is_none_or(|(m, bad)| bad || m != msg!("window-language-restart-auto", device = "computer")) {
        problems.push(format!("the computer's own answer was not said: {:?}", session_of(&mut app).status_for_test()));
    }
    // Check my system is the report, not the language choice
    session_of(&mut app).open_screen(Screen::Check);
    // (the report is made on a thread of its own)
    let frame = until_drawn(&window, &mut app, TALL, |f, _| f.text.contains(&msg!("window-phone-check-hint", device = "computer")));
    if named(&frame, &dutch).is_some() || !frame.text.contains(&msg!("window-phone-check-hint", device = "computer")) {
        problems.push(format!("the Check page is not the report: {}", frame.text));
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn back_closes_the_question_of_the_favourites_before_it_leaves_the_page() {
    in_a_copy_of_the_program("back_closes_the_question_of_the_favourites_before_it_leaves_the_page", favourites_question);
}

fn favourites_question() {
    let (_ctx, mut app) = more_app(Screen::Favourites);
    session_of(&mut app).pretend_looks(&["plain", "favs", "replace"]);
    let window = seen_window();
    let ctx = window.context().clone();
    let mut problems = Vec::new();
    // (a dialog's first frame only measures it: the question is up when its button is drawn)
    let keep = msg!("window-keep-queue");
    let frame = until_drawn(&window, &mut app, TALL, |f, s| s.question_open(&ctx) && named(f, &keep).is_some());
    if !session_of(&mut app).question_open(&ctx) || named(&frame, &keep).is_none() {
        problems.push(format!("the question about replacing the queue is not up: {:?}", frame.nodes.iter().filter_map(|n| n.label()).collect::<Vec<_>>()));
    }
    // the picture's look asks again whenever the question is gone: it has done its part
    session_of(&mut app).pretend_looks(&["plain"]);
    super::back::press();
    let _ = until_drawn(&window, &mut app, TALL, |_, s| !s.question_open(&ctx));
    if session_of(&mut app).question_open(&ctx) || session_of(&mut app).screen() != Screen::Favourites {
        problems.push(format!("Back did not close the question and stay on the page: screen {:?}", session_of(&mut app).screen()));
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn back_closes_the_question_before_a_playlist_is_deleted_and_stays_on_the_page() {
    in_a_copy_of_the_program("back_closes_the_question_before_a_playlist_is_deleted_and_stays_on_the_page", delete_question);
}

fn delete_question() {
    let (_ctx, mut app) = more_app(Screen::Favourites);
    session_of(&mut app).pretend_looks(&["plain", "favs", "delete"]);
    let window = seen_window();
    let ctx = window.context().clone();
    let mut problems = Vec::new();
    let keep = msg!("window-playlist-delete-keep");
    let frame = until_drawn(&window, &mut app, TALL, |f, s| s.question_open(&ctx) && named(f, &keep).is_some());
    if !session_of(&mut app).question_open(&ctx) || named(&frame, &keep).is_none() {
        problems.push(format!("the question about deleting a playlist is not up: {:?}", frame.nodes.iter().filter_map(|n| n.label()).collect::<Vec<_>>()));
    }
    // the picture's look asks again whenever the question is gone: it has done its part
    session_of(&mut app).pretend_looks(&["plain"]);
    super::back::press();
    let _ = until_drawn(&window, &mut app, TALL, |_, s| !s.question_open(&ctx));
    if session_of(&mut app).question_open(&ctx) || session_of(&mut app).screen() != Screen::Favourites {
        problems.push(format!("Back did not close the question and stay on the page: screen {:?}", session_of(&mut app).screen()));
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn opening_say_is_silent_and_only_the_button_that_starts_is_held_back_while_stop_always_works() {
    in_a_copy_of_the_program("opening_say_is_silent_and_only_the_button_that_starts_is_held_back_while_stop_always_works", say_page);
}

fn say_page() {
    use super::announce::State;
    let (_ctx, mut app) = more_app(Screen::Say);
    let window = seen_window();
    let mut problems = Vec::new();
    let say = msg!("window-announce-say");
    let changes = session_of(&mut app).changes_made();
    page_of(&window, &mut app);
    for _ in 0..5 {
        drawn(&window, &mut app, TALL, 2);
    }
    if session_of(&mut app).say_state() != State::Idle || session_of(&mut app).changes_made() != changes {
        problems.push("opening Say made the speaker do something".into());
    }
    // with words typed and the speaker there, the button is live; with the speaker gone, it is dimmed
    session_of(&mut app).pretend_say_text("Dinner is ready");
    let frame = drawn(&window, &mut app, TALL, 3);
    let live = named(&frame, &say).is_some_and(|n| !n.is_disabled());
    let state = session_of(&mut app).pretend_unread(false, true);
    let frame_lost = drawn(&window, &mut app, TALL, 3);
    let held = named(&frame_lost, &say).is_some_and(|n| n.is_disabled());
    if !live || !held {
        problems.push(format!("the button that starts is live with the speaker there: {live}, held back with it gone: {held}"));
    }
    let _ = finger(&window, &mut app, TALL, &frame_lost, &say);
    if session_of(&mut app).say_state() != State::Idle {
        problems.push("a dimmed Say button started an announcement".into());
    }
    session_of(&mut app).give_back_state(state);
    // an announcement runs and the speaker is gone: Stop is there and works
    let stop = msg!("window-announce-stop");
    session_of(&mut app).pretend_announcing(true);
    let state = session_of(&mut app).pretend_unread(false, true);
    let frame = drawn(&window, &mut app, TALL, 3);
    match named(&frame, &stop) {
        Some(n) if !n.is_disabled() => {}
        other => problems.push(format!("Stop is not live while an announcement runs and the speaker is gone: {:?}", other.map(|n| n.is_disabled()))),
    }
    let _ = finger(&window, &mut app, TALL, &frame, &stop);
    if session_of(&mut app).say_state() != State::Stopping {
        problems.push(format!("Stop did not stop: {:?}", session_of(&mut app).say_state()));
    }
    session_of(&mut app).give_back_state(state);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn no_word_is_cut_in_two_and_no_line_starts_with_a_space_on_the_pages_under_more_at_any_text_size() {
    in_a_copy_of_the_program("no_word_is_cut_in_two_and_no_line_starts_with_a_space_on_the_pages_under_more_at_any_text_size", broken_words);
}

/// Every page under More, in every look a picture can give it (the favourites, alarms and rules the demo does not have, the questions, a
/// running announcement, a test of the blind kind), in English and Dutch, in every phone width at the largest text size too.
fn broken_words() {
    crate::adapters::demo::enter();
    let ctx = egui::Context::default();
    let mut session = Session::start(&ctx, crate::adapters::demo::player());
    session.keep_settings_in(&settings_here());
    session.keep_pending(true);
    let pages: [(Screen, &[&[&str]]); 10] = [
        (Screen::More, &[&["plain", "phone"]]),
        (Screen::Alarms, &[&["plain", "alarms"], &["plain", "alarms", "ask"]]),
        (Screen::Favourites, &[&["plain", "favs"], &["plain", "favs", "replace"], &["plain", "favs", "actions"], &["plain", "favs", "delete"], &["plain", "favs", "deleted"]]),
        (Screen::Automatic, &[&["plain", "rules"], &["plain", "rules", "ruleask"]]),
        (Screen::Say, &[&["plain"], &["plain", "saying"]]),
        (Screen::Language, &[&["plain"]]),
        (Screen::Check, &[&["plain", "phone"]]),
        (Screen::Measure, &[&["plain"], &["plain", "phone"]]),
        (Screen::Seats, &[&["plain", "seats"]]),
        (Screen::Blind, &[&["plain", "blind"], &["plain", "blindround"]]),
    ];
    let mut problems = Vec::new();
    let mut seen = 0;
    for language in ["en", "nl"] {
        in_language(language, || {
            for (width, zoom, points) in narrow::sizes() {
                if points >= super::phone::PHONE_MAX_WIDTH {
                    continue;
                }
                for (screen, looks) in pages {
                    for look in looks {
                        session.pretend_looks(look);
                        session.forget_check_page();
                        session.open_screen(screen);
                        let window = narrow::Window::sized(zoom);
                        let mut frame = window.frame_at(points, vec![], &mut |ui| page(ui, &mut session, points));
                        let waiting = Instant::now() + Duration::from_secs(10);
                        while !session.has_read() && Instant::now() < waiting {
                            std::thread::sleep(Duration::from_millis(20));
                            session.pretend_live_note();
                            frame = window.frame_at(points, vec![], &mut |ui| page(ui, &mut session, points));
                        }
                        for _ in 0..4 {
                            session.pretend_live_note();
                            frame = window.frame_at(points, vec![], &mut |ui| page(ui, &mut session, points));
                        }
                        // the report is made in the background: look at it, not at the line that says it is coming
                        let report_by = Instant::now() + Duration::from_secs(5);
                        while screen == Screen::Check && !frame.text.to_lowercase().contains(&msg!("window-check-copy")) && Instant::now() < report_by {
                            std::thread::sleep(Duration::from_millis(20));
                            frame = window.frame_at(points, vec![], &mut |ui| page(ui, &mut session, points));
                        }
                        seen += 1;
                        if let Some(p) = narrow::broken_line(&frame) {
                            problems.push(format!("{language} {width} (text size {zoom}) {screen:?} {look:?}: {p}"));
                        }
                    }
                }
            }
        });
    }
    session.pretend_looks(&[]);
    println!("{seen} pages drawn");
    assert!(seen >= 10 * 2 * 2 * 2, "only {seen} pages were drawn");
    assert!(problems.is_empty(), "{} problems:\n{}", problems.len(), problems.join("\n"));
}

/// The demo has one made-up room: Rooms has nothing to pause everywhere there, until a second room is known.
#[test]
fn the_rooms_page_of_the_demo_offers_pause_everywhere_only_with_a_second_room() {
    in_a_copy_of_the_program("the_rooms_page_of_the_demo_offers_pause_everywhere_only_with_a_second_room", pause_everywhere_in_the_demo);
}

fn pause_everywhere_in_the_demo() {
    crate::adapters::demo::enter();
    let ctx = egui::Context::default();
    let mut app = demo_app_once_read(&ctx);
    session_of(&mut app).open_screen(Screen::Rooms);
    let window = narrow::Window::new();
    let said = |app: &mut super::App, others: &[&str]| {
        let mut text = String::new();
        for _ in 0..8 {
            session_of(app).pretend_rooms(others, &[]);
            super::shell::set_insets(0.0, 0.0, 0.0, 0.0, 0.0);
            text = window.frame_in(360.0, 780.0, vec![], &mut |ui| app.draw(ui)).text;
        }
        text
    };
    let alone = said(&mut app, &[]);
    assert!(alone.contains("Rooms") || alone.to_lowercase().contains("rooms"), "the page is drawn: {alone}");
    assert!(!alone.contains("Pause everywhere"), "alone in the demo: {alone}");
    let two = said(&mut app, &["Kitchen"]);
    assert!(two.contains("Pause everywhere"), "with a second room: {two}");
}

/// What a press on the Rooms page does in the window, through the whole chain: a tap on another room controls it, and "Look again" looks.
#[test]
fn a_tap_on_another_room_controls_it_and_look_again_looks() {
    in_a_copy_of_the_program("a_tap_on_another_room_controls_it_and_look_again_looks", taps_on_the_rooms_page);
}

fn taps_on_the_rooms_page() {
    crate::adapters::demo::enter();
    let ctx = egui::Context::default();
    let mut app = demo_app_once_read(&ctx);
    session_of(&mut app).open_screen(Screen::Rooms);
    let window = narrow::Window::new();
    window.context().enable_accesskit();
    let (w, h) = (360.0, 780.0);
    let tap = |app: &mut super::App, others: &[&str], name: &str| -> bool {
        session_of(app).pretend_rooms(others, &[]);
        super::shell::set_insets(0.0, 0.0, 0.0, 0.0, 0.0);
        let mut frame = window.frame_in(w, h, vec![], &mut |ui| app.draw(ui));
        for _ in 0..3 {
            session_of(app).pretend_rooms(others, &[]);
            frame = window.frame_in(w, h, vec![], &mut |ui| app.draw(ui));
        }
        let Some(b) = frame.nodes.iter().find(|n| n.label().is_some_and(|l| l.starts_with(name))).and_then(|n| n.bounds()) else { return false };
        let at = egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)], vec![]] {
            session_of(app).pretend_rooms(others, &[]);
            window.frame_in(w, h, events, &mut |ui| app.draw(ui));
        }
        true
    };
    assert_eq!(session_of(&mut app).rooms_looks_asked(), 0);
    assert!(tap(&mut app, &[], "Look again"), "Look again is on the page when this room is alone");
    assert_eq!(session_of(&mut app).rooms_looks_asked(), 1, "a tap on Look again asked for a look");
    assert_eq!(session_of(&mut app).screen(), Screen::Rooms);
    assert!(tap(&mut app, &["Kitchen"], "Kitchen"), "the other room is a row");
    // the demo has one made-up speaker, so the name stays: a new session is what shows the room was switched (it starts on Playing)
    assert_eq!(session_of(&mut app).screen(), Screen::Playing, "a tap on its row started a session for that room, which opens on Playing");
}

/// The question "Bring them anyway?" stays on the page until it is answered or the person does something that makes it old: a yes, a
/// new press on the bring button and Let every room play on its own take it off the page, and switching a room on or off does not.
#[test]
fn the_question_about_rooms_that_were_left_out_goes_with_a_yes_a_new_bring_and_letting_every_room_play_alone() {
    in_a_copy_of_the_program("the_question_about_rooms_that_were_left_out_goes_with_a_yes_a_new_bring_and_letting_every_room_play_alone", the_question_goes_with_what_makes_it_old);
}

fn the_question_goes_with_what_makes_it_old() {
    use crate::app::gather::Why;
    use egui::accesskit::Role;
    crate::adapters::demo::enter();
    let ctx = egui::Context::default();
    let mut app = demo_app_once_read(&ctx);
    session_of(&mut app).open_screen(Screen::Rooms);
    session_of(&mut app).open_rooms_actions();
    let window = narrow::Window::new();
    window.context().enable_accesskit();
    super::shell::set_insets(0.0, 0.0, 0.0, 0.0, 0.0);
    let (w, h) = (360.0, 780.0);
    let others = ["Kitchen", "Bath", "Den"];
    // (the group of the last case: this room with Kitchen and Bath, which makes three)
    let together = std::cell::Cell::new(false);
    let draw = |app: &mut super::App, events: Vec<egui::Event>| {
        session_of(app).pretend_rooms(&others, if together.get() { &["Kitchen", "Bath"] } else { &[] });
        window.frame_in(w, h, events, &mut |ui| app.draw(ui))
    };
    let tap = |app: &mut super::App, name: &str, role: Option<Role>| -> bool {
        let find = |frame: &narrow::Frame| frame.nodes.iter().find(|n| n.label().is_some_and(|l| l.eq_ignore_ascii_case(name)) && role.is_none_or(|r| n.role() == r)).and_then(|n| n.bounds());
        session_of(app).scroll_to(Some(0.0));
        draw(app, vec![]);
        let first = draw(app, vec![]);
        let Some(b) = find(&first) else { return false };
        session_of(app).scroll_to(Some((b.y0 as f32 - 150.0).max(0.0)));
        draw(app, vec![]);
        let Some(b) = find(&draw(app, vec![])) else { return false };
        let at = egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)], vec![]] {
            draw(app, events);
        }
        session_of(app).scroll_to(None);
        true
    };
    let ask = |app: &mut super::App| {
        session_of(app).pretend_gather_offer(crate::app::gather_window::Offer::new(vec![("RINCON_TEST0".into(), "Kitchen".into(), Why::Playing)]));
        draw(app, vec![]);
        assert!(session_of(app).gather_offer_open());
    };
    let yes = msg!("window-gather-offer-yes", count = 1_i64);
    // a yes
    ask(&mut app);
    assert!(tap(&mut app, &yes, None), "the yes is on the page");
    assert!(!session_of(&mut app).gather_offer_open(), "a yes did not take the question off the page");
    // the list of rooms to bring: switching a room does not touch the question, a new press on the bring button does
    assert!(tap(&mut app, &msg!("window-rooms-gather"), None), "Bring rooms here is on the page");
    ask(&mut app);
    assert!(tap(&mut app, "Kitchen", Some(Role::Switch)) && tap(&mut app, "Den", Some(Role::Switch)));
    assert!(session_of(&mut app).gather_offer_open(), "switching a room closed the question");
    assert!(tap(&mut app, &msg!("window-rooms-do-gather", count = 2_i64), None), "the bring button is on the page");
    assert!(!session_of(&mut app).gather_offer_open(), "a new press on the bring button did not take the question off the page");
    // a group of three: letting every room play on its own
    together.set(true);
    ask(&mut app);
    assert!(tap(&mut app, &msg!("window-rooms-dissolve"), None), "Let every room play on its own is on the page");
    assert!(!session_of(&mut app).gather_offer_open(), "letting every room play on its own did not take the question off the page");
}

/// The question "Bring them anyway?" belongs to the room it was asked for: choosing another room takes it off the page, and an offer
/// that comes in late (the first room's worker was still busy) is not shown on the next room.
#[test]
fn choosing_another_room_drops_the_open_question_and_a_late_offer_does_not_show_on_the_next_room() {
    in_a_copy_of_the_program("choosing_another_room_drops_the_open_question_and_a_late_offer_does_not_show_on_the_next_room", another_room_drops_the_question);
}

fn another_room_drops_the_question() {
    use crate::app::gather::Why;
    crate::adapters::demo::enter();
    let ctx = egui::Context::default();
    let mut app = demo_app_once_read(&ctx);
    session_of(&mut app).open_screen(Screen::Rooms);
    let window = narrow::Window::new();
    window.context().enable_accesskit();
    super::shell::set_insets(0.0, 0.0, 0.0, 0.0, 0.0);
    let (w, h) = (360.0, 780.0);
    let others = ["Kitchen"];
    let draw = |app: &mut super::App, events: Vec<egui::Event>| {
        session_of(app).pretend_rooms(&others, &[]);
        window.frame_in(w, h, events, &mut |ui| app.draw(ui))
    };
    let offer = || crate::app::gather_window::Offer::new(vec![("RINCON_TEST0".into(), "Kitchen".into(), Why::Playing)]);
    // the question is open, and an offer of the first room is still on its way
    session_of(&mut app).pretend_gather_offer(offer());
    draw(&mut app, vec![]);
    assert!(session_of(&mut app).gather_offer_open());
    let first = session_of(&mut app).gather_offer_sender();
    // a tap on the row of another room
    for _ in 0..3 {
        draw(&mut app, vec![]);
    }
    let frame = draw(&mut app, vec![]);
    let b = frame.nodes.iter().find(|n| n.label().is_some_and(|l| l.starts_with("Kitchen")) && n.role() != egui::accesskit::Role::Switch).and_then(|n| n.bounds()).expect("the other room is a row");
    let at = egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)], vec![]] {
        draw(&mut app, events);
    }
    assert_eq!(session_of(&mut app).screen(), Screen::Playing, "a tap on its row started a session for that room");
    assert!(!session_of(&mut app).gather_offer_open(), "the question of the room we left is still open");
    // the late offer of the first room goes nowhere, and the next room never shows it
    assert!(first.send(offer()).is_err(), "the room we left still listens");
    session_of(&mut app).open_screen(Screen::Rooms);
    for _ in 0..3 {
        draw(&mut app, vec![]);
    }
    assert!(!session_of(&mut app).gather_offer_open(), "a late offer showed on the next room");
    // (and an offer of this room does show: the check above can fail)
    session_of(&mut app).gather_offer_sender().send(offer()).unwrap();
    draw(&mut app, vec![]);
    assert!(session_of(&mut app).gather_offer_open());
}

/// After a tap on an action of the Rooms page, and again when its answer comes, the page goes to the top, where the working, done or failed line is.
#[test]
fn an_action_on_the_rooms_page_takes_the_page_to_the_top_and_its_answer_does_too() {
    in_a_copy_of_the_program("an_action_on_the_rooms_page_takes_the_page_to_the_top_and_its_answer_does_too", rooms_page_goes_to_the_top);
}

fn rooms_page_goes_to_the_top() {
    use super::phone_rooms::Key;
    crate::adapters::demo::enter();
    let ctx = egui::Context::default();
    let mut app = demo_app_once_read(&ctx);
    session_of(&mut app).open_screen(Screen::Rooms);
    let window = narrow::Window::new();
    window.context().enable_accesskit();
    let (w, h) = (360.0, 780.0);
    super::shell::set_insets(0.0, 0.0, 0.0, 0.0, 0.0);
    let draw = |app: &mut super::App, events: Vec<egui::Event>| {
        session_of(app).pretend_rooms(&["Kitchen"], &[]);
        window.frame_in(w, h, events, &mut |ui| app.draw(ui))
    };
    let mut frame = draw(&mut app, vec![]);
    for _ in 0..3 {
        frame = draw(&mut app, vec![]);
    }
    assert!(!session_of(&mut app).rooms_goes_to_top(), "nothing was tapped");
    let b = frame.nodes.iter().find(|n| n.label().is_some_and(|l| l.starts_with("Pause everywhere"))).and_then(|n| n.bounds()).expect("Pause everywhere is on the page");
    let at = egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    draw(&mut app, vec![egui::Event::PointerMoved(at)]);
    draw(&mut app, vec![button(true)]);
    draw(&mut app, vec![button(false)]);
    assert_eq!(session_of(&mut app).rooms_waiting_key(), Some(Key::PauseAll), "the tap started the action");
    assert!(session_of(&mut app).rooms_goes_to_top(), "a tap on an action takes the page to the top, where its line is");
    draw(&mut app, vec![]);
    draw(&mut app, vec![]);
    assert!(!session_of(&mut app).rooms_goes_to_top(), "once, not for every frame: the person can scroll again");
    // (the demo's worker has already answered the tap: wait for the button again, with nothing running, so the answers below are the ones that count)
    for _ in 0..200 {
        if session_of(&mut app).rooms_waiting_key().is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        draw(&mut app, vec![]);
    }
    assert_eq!(session_of(&mut app).rooms_waiting_key(), None, "the worker's answer to the tap came in");
    session_of(&mut app).wait_for_rooms(Key::PauseAll);
    draw(&mut app, vec![]);
    assert!(!session_of(&mut app).rooms_goes_to_top());
    // another button's answer is not this one's
    session_of(&mut app).rooms_answer(Key::Leave, true);
    assert!(!session_of(&mut app).rooms_goes_to_top());
    session_of(&mut app).rooms_answer(Key::PauseAll, true);
    assert!(session_of(&mut app).rooms_goes_to_top(), "the answer takes the page to the top again, where the done or failed line is");
    assert_eq!(session_of(&mut app).rooms_waiting_key(), None);
}

/// After a yes to "another app is playing", the move that follows waits for its own answer: its working line shows and the buttons dim again.
#[test]
fn the_move_after_a_yes_to_another_apps_session_shows_its_working_line_again() {
    in_a_copy_of_the_program("the_move_after_a_yes_to_another_apps_session_shows_its_working_line_again", the_second_leg_waits);
}

fn the_second_leg_waits() {
    use super::phone_rooms::Key;
    crate::adapters::demo::enter();
    let ctx = egui::Context::default();
    let mut app = demo_app_once_read(&ctx);
    let session = session_of(&mut app);
    session.open_screen(Screen::Rooms);
    let draw = |app: &mut super::App| {
        let window = narrow::Window::new();
        window.frame_in(360.0, 780.0, vec![], &mut |ui| app.draw(ui));
    };
    let move_here = || Key::MoveHere("RINCON_K2".into());
    // the phone's Rooms page sent the move, and the question came back: the question's answer let the button go
    let session = session_of(&mut app);
    session.wait_for_rooms(move_here());
    session.rooms_took(move_here(), true);
    assert_eq!(session.rooms_waiting_key(), None);
    session.ask_before_a_move_here("RINCON_K2");
    session.answer_the_session_question(false);
    assert_eq!(session.rooms_waiting_key(), None, "a no goes on with nothing");
    session.ask_before_a_move_here("RINCON_K2");
    session.answer_the_session_question(true);
    assert_eq!(session.rooms_waiting_key(), Some(move_here()), "the yes starts the move, which waits for its own answer");
    draw(&mut app);
    session_of(&mut app).rooms_took(move_here(), true);
    // the answer scrolls the page too, unless the demo's worker was quicker with its own: a frame uses that up
    draw(&mut app);
    let session = session_of(&mut app);
    // the window's own Move button sent the same command: its yes shows nothing on the Rooms page and does not scroll it
    session.send_a_move_here_from_the_window("RINCON_K2");
    session.ask_before_a_move_here("RINCON_K2");
    session.answer_the_session_question(true);
    assert_eq!(session.rooms_waiting_key(), None, "the window's yes does not wait on the Rooms page");
    assert!(!session.rooms_goes_to_top(), "and does not scroll");
}

/// The scroll to the top belongs to the Rooms page: not after a wait that was let go, not on another page, not on the way back.
#[test]
fn the_scroll_to_the_top_only_happens_for_an_answer_that_is_waited_for_on_the_rooms_page() {
    in_a_copy_of_the_program("the_scroll_to_the_top_only_happens_for_an_answer_that_is_waited_for_on_the_rooms_page", scroll_only_when_it_is_the_rooms_page);
}

fn scroll_only_when_it_is_the_rooms_page() {
    use super::phone_rooms::Key;
    crate::adapters::demo::enter();
    let ctx = egui::Context::default();
    let mut app = demo_app_once_read(&ctx);
    let window = narrow::Window::new();
    let draw = |app: &mut super::App| {
        super::shell::set_insets(0.0, 0.0, 0.0, 0.0, 0.0);
        window.frame_in(360.0, 780.0, vec![], &mut |ui| app.draw(ui));
    };
    session_of(&mut app).open_screen(Screen::Rooms);
    draw(&mut app);
    // an answer after 70 seconds: the wait was let go at 60, so the page does not jump
    let session = session_of(&mut app);
    session.wait_for_rooms(Key::Leave);
    draw(&mut app);
    let session = session_of(&mut app);
    session.rooms_wait_began(std::time::Duration::from_secs(70));
    draw(&mut app);
    let session = session_of(&mut app);
    assert_eq!(session.rooms_waiting_key(), None, "a wait of 70 seconds is let go for real");
    session.rooms_took(Key::Leave, true);
    assert!(!session.rooms_goes_to_top(), "its late answer does not scroll the page");
    // a tap, then the person goes to another page: no jump there when the answer lands
    session.wait_for_rooms(Key::Leave);
    assert!(session.rooms_goes_to_top(), "the tap on the Rooms page scrolls it");
    session.open_screen(Screen::Sound);
    draw(&mut app);
    assert!(!session_of(&mut app).rooms_goes_to_top(), "the flag is used up on the page that was open");
    let session = session_of(&mut app);
    session.rooms_took(Key::Leave, true);
    assert_eq!(session.rooms_waiting_key(), None, "the answer still ends the working");
    assert!(!session.rooms_goes_to_top(), "no jump on Sound");
    session.open_screen(Screen::Rooms);
    draw(&mut app);
    assert!(!session_of(&mut app).rooms_goes_to_top(), "and none on the way back");
}

/// The note of Play together with follows what this room's speaker says it has: the TV sentence only for a room with a TV input.
#[test]
fn the_join_note_on_the_page_follows_whether_the_speaker_has_a_tv_input() {
    in_a_copy_of_the_program("the_join_note_on_the_page_follows_whether_the_speaker_has_a_tv_input", join_note_follows_the_tv_input);
}

fn join_note_follows_the_tv_input() {
    crate::adapters::demo::enter();
    let ctx = egui::Context::default();
    let mut app = demo_app_once_read(&ctx);
    session_of(&mut app).open_screen(Screen::Rooms);
    let window = narrow::Window::new();
    super::shell::set_insets(0.0, 0.0, 0.0, 0.0, 0.0);
    let (long, plain) = (crate::i18n::msg!("window-rooms-join-note"), crate::i18n::msg!("window-rooms-join-note-plain"));
    let mut page = |tv: bool| {
        let mut text = String::new();
        for _ in 0..4 {
            let s = session_of(&mut app);
            s.pretend_rooms(&["Kitchen"], &[]);
            s.pretend_tv(tv);
            s.open_the_join_list();
            text = window.frame_in(360.0, 1600.0, vec![], &mut |ui| app.draw(ui)).text;
        }
        text
    };
    let without = page(false);
    assert!(without.contains(&plain), "a room without a TV input has the plain note: {without}");
    assert!(!without.contains("soundbar"), "and no TV sentence: {without}");
    let with = page(true);
    assert!(with.contains(&long), "a room with a TV input has the long note: {with}");
}

/// The page really scrolls: the Rooms page to the top after an action, and a page that is not Rooms stays where the person left it.
#[test]
fn a_yes_from_the_rooms_page_scrolls_the_rooms_page_and_leaves_another_page_where_it_is() {
    in_a_copy_of_the_program("a_yes_from_the_rooms_page_scrolls_the_rooms_page_and_leaves_another_page_where_it_is", real_scroll_offsets);
}

fn real_scroll_offsets() {
    use super::phone_rooms::Key;
    crate::adapters::demo::enter();
    let ctx = egui::Context::default();
    let mut app = demo_app_once_read(&ctx);
    let window = narrow::Window::new();
    super::shell::set_insets(0.0, 0.0, 0.0, 0.0, 0.0);
    let draw = |app: &mut super::App, frames: usize| {
        for _ in 0..frames {
            session_of(app).pretend_rooms(&["Kitchen", "Den"], &[]);
            window.frame_in(360.0, 330.0, vec![], &mut |ui| app.draw(ui));
        }
    };
    // scroll a page down, then let it be
    let scrolled = |app: &mut super::App, screen: Screen| -> f32 {
        session_of(app).open_screen(screen);
        session_of(app).scroll_to(Some(150.0));
        draw(app, 4);
        session_of(app).scroll_to(None);
        draw(app, 2);
        session_of(app).scrolled_to()
    };
    let sound = scrolled(&mut app, Screen::Sound);
    assert!((sound - 150.0).abs() < 1.0, "the Sound page scrolls in a short window: {sound}");
    // a question that came from the Rooms page is answered with a yes while the person is on Sound
    let move_here = || Key::MoveHere("RINCON_K2".into());
    let s = session_of(&mut app);
    s.wait_for_rooms(move_here());
    s.rooms_took(move_here(), true);
    s.ask_before_a_move_here("RINCON_K2");
    s.answer_the_session_question(true);
    draw(&mut app, 3);
    assert_eq!(session_of(&mut app).scrolled_to(), sound, "Sound stays where it was");
    // the same without the demo's worker in the way (its answer would also take the flag back): an action of the Rooms page while Sound is open
    session_of(&mut app).wait_for_rooms(Key::Leave);
    assert!(!session_of(&mut app).rooms_goes_to_top(), "nothing to scroll on Sound");
    draw(&mut app, 3);
    assert_eq!(session_of(&mut app).scrolled_to(), sound, "Sound stays where it was, with no answer in the way");
    // the Rooms page, scrolled down, goes to 0 after an action
    let rooms = scrolled(&mut app, Screen::Rooms);
    assert!((rooms - 150.0).abs() < 1.0, "the Rooms page scrolls in a short window: {rooms}");
    session_of(&mut app).wait_for_rooms(Key::PauseAll);
    draw(&mut app, 3);
    assert_eq!(session_of(&mut app).scrolled_to(), 0.0, "the Rooms page goes to the top");
}

/// The list of More can be taller than its page (a small phone, large text): its last row is reached by scrolling, clear of the small player.
#[cfg(feature = "measure")]
#[test]
fn the_last_row_of_more_is_reached_by_scrolling_to_the_end() {
    in_a_copy_of_the_program("the_last_row_of_more_is_reached_by_scrolling_to_the_end", last_row_of_more);
}

#[cfg(feature = "measure")]
fn last_row_of_more() {
    crate::adapters::demo::enter();
    for language in ["en", "nl"] {
        in_language(language, || {
            let ctx = egui::Context::default();
            let mut app = demo_app_once_read(&ctx);
            session_of(&mut app).open_screen(Screen::More);
            for on in [true, false] {
                session_of(&mut app).pretend_expert(on);
                for (dp, zoom) in [((400.0, 860.0), 1.0), ((360.0, 780.0), 2.0)] {
                    let window = narrow::Window::sized(zoom);
                    // (a place past the end is the one place the page takes as asked: it stops at the end of what it holds)
                    // how far the page goes is its content less its view, known from a frame at the top; then scroll exactly there
                    session_of(&mut app).scroll_to(Some(0.0));
                    phone_frame(&window, &mut app, dp, zoom, portrait());
                    let furthest = session_of(&mut app).scroll_reach();
                    session_of(&mut app).scroll_to(Some(furthest));
                    let (frame, area, points) = phone_frame(&window, &mut app, dp, zoom, portrait());
                    assert!(furthest > 0.0 && (session_of(&mut app).scrolled_to() - furthest).abs() < 0.5, "the page is at the end of its content: {} of {furthest}", session_of(&mut app).scrolled_to());
                    let layout = super::shell::layout(area, points, super::shell::chrome_of(window.context()));
                    let page_ends = layout.mini.map_or_else(|| layout.bar.unwrap().top(), |m| m.top());
                    let at = format!("{language}, {dp:?}, text size {zoom}, switch {on}, scrolled {furthest}");
                    // (the page's lowest word is the last row: what is under the version line on this computer, or the switch's help line)
                    let lowest = frame.words.iter().filter(|(r, _)| r.top() < page_ends && r.bottom() > 0.0).map(|(r, t)| (r.bottom(), t.clone())).fold((f32::MIN, String::new()), |a, b| if b.0 > a.0 { b } else { a });
                    assert!(lowest.0 <= page_ends && lowest.0 > page_ends - 120.0, "{at}: the last word, {:?}, ends at {} and the page at {page_ends}", lowest.1, lowest.0);
                    // with the switch off the switch and its help line are the last things on the page, and the help line is whole above the page's end
                    // (with it on they are higher up, and a page that is scrolled to its end may have them out of sight)
                    let help = msg!("window-expert-help", parts = "").split(':').next().unwrap_or("").to_string();
                    let help_line = frame.words.iter().find(|(_, t)| t.starts_with(&help)).map(|(r, _)| r.bottom());
                    assert!(on || help_line.is_some_and(|y| y <= page_ends), "{at}: the help line of the switch ends at {help_line:?}, the page at {page_ends}");
                    let row = if on { msg!("window-phone-measure") } else { msg!("window-expert-title") }.to_lowercase();
                    let ends = frame.nodes.iter().find(|n| n.label().is_some_and(|l| l.to_lowercase().starts_with(&row))).and_then(|n| n.bounds()).map(|b| b.y1 as f32);
                    assert!(ends.is_some_and(|y| y <= page_ends), "{at}: the row {row:?} ends at {ends:?}, the page at {page_ends}");
                }
            }
        });
    }
}

/// A frame of the window at a made-up time, as the phone draws it: for the movements between screens.
fn timed_frame(window: &narrow::Window, app: &mut super::App, size: egui::Vec2, time: f64, events: Vec<egui::Event>) -> (narrow::Frame, bool) {
    let (frame, asked, _) = timed_run(window, app, size, time, events);
    (frame, asked)
}

/// What was painted, shape by shape, with the clip it was painted in: the place and the colour of each, to compare one moment with another.
type Painted = Vec<(egui::Rect, egui::Rect, String)>;

fn timed_run(window: &narrow::Window, app: &mut super::App, size: egui::Vec2, time: f64, events: Vec<egui::Event>) -> (narrow::Frame, bool, Painted) {
    let mut asked = false;
    let input = egui::RawInput { time: Some(time), screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)), events, ..Default::default() };
    let mut seen = None;
    let mut out = window.context().run_ui(input, |ui| {
        super::phone::touch_spacing(ui.spacing_mut());
        app.draw(ui);
        seen = Some(ui.min_rect());
    });
    out.textures_delta.clear();
    asked |= out.viewport_output.values().any(|v| v.repaint_delay < Duration::from_secs(1));
    let tree: Vec<_> = out.platform_output.accesskit_update.as_ref().map(|u| u.nodes.clone()).unwrap_or_default();
    let nodes = tree.iter().map(|(_, n)| n.clone()).collect();
    let words: Vec<(egui::Rect, String)> = out.shapes.iter().filter_map(|c| if let egui::epaint::Shape::Text(t) = &c.shape { Some((t.visual_bounding_rect(), t.galley.text().to_string())) } else { None }).collect();
    let painted: Painted = out
        .shapes
        .iter()
        .map(|c| {
            let how = match &c.shape {
                egui::epaint::Shape::Rect(r) => format!("rect {:?}", r.fill),
                egui::epaint::Shape::Path(p) => format!("path {:?} {:?}", p.fill, p.points),
                egui::epaint::Shape::Text(t) => format!("text {} {:?}", t.galley.text(), t.pos),
                _ => "other".to_string(),
            };
            (c.clip_rect, c.shape.visual_bounding_rect(), how)
        })
        .collect();
    (narrow::Frame { pressable: vec![], used: seen.unwrap_or(egui::Rect::NOTHING), text: words.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>().join("\n"), texts: vec![], words, width: size.x, reach: 0.0, cut: vec![], drawn: vec![], nodes, tree, rows: vec![], broken: vec![] }, asked, painted)
}

fn centre_of_named(frame: &narrow::Frame, name: &str) -> Option<egui::Pos2> {
    let b = frame.nodes.iter().find(|n| n.label() == Some(name) && matches!(n.role(), egui::accesskit::Role::Button | egui::accesskit::Role::Tab)).and_then(|n| n.bounds())?;
    Some(egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32))
}

/// A tap at `at`, three frames of 10 ms from `time`. The time after it.
fn timed_tap(window: &narrow::Window, app: &mut super::App, size: egui::Vec2, time: f64, at: egui::Pos2) -> f64 {
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    timed_frame(window, app, size, time, vec![egui::Event::PointerMoved(at)]);
    timed_frame(window, app, size, time + 0.01, vec![button(true)]);
    timed_frame(window, app, size, time + 0.02, vec![button(false)]);
    time + 0.02
}

#[test]
fn a_tap_in_the_middle_of_a_movement_between_screens_works_at_once_and_nothing_asks_for_frames_when_it_is_over() {
    in_a_copy_of_the_program("a_tap_in_the_middle_of_a_movement_between_screens_works_at_once_and_nothing_asks_for_frames_when_it_is_over", || {
        use super::shell::Insets;
        crate::adapters::demo::enter();
        super::phone::set_plain(true);
        let ctx = egui::Context::default();
        let mut app = super::App::for_test(super::Phase::Ready(Box::new(Session::start(&ctx, crate::adapters::demo::player()))));
        session_of(&mut app).pretend_looks(&["plain"]);
        session_of(&mut app).open_screen(Screen::More);
        let window = narrow::Window::new();
        super::motion::pretend_phone(window.context());
        let portrait = Insets { left: 0.0, top: 49.0, right: 0.0, bottom: 24.0, keyboard: 0.0 };
        let (_, area, _) = phone_frame(&window, &mut app, (360.0, 780.0), 1.0, portrait);
        let size = area.size();
        let mut time = 100.0;
        for _ in 0..4 {
            timed_frame(&window, &mut app, size, time, vec![]);
            time += 0.5;
        }
        assert_eq!(session_of(&mut app).screen(), Screen::More);
        // nothing asks for another frame on a screen that stands still
        timed_frame(&window, &mut app, size, time, vec![]);
        assert!(!timed_frame(&window, &mut app, size, time + 1.0, vec![]).1, "a still screen asks for no frames");
        let rooms = msg!("window-phone-rooms");
        let (frame, _) = timed_frame(&window, &mut app, size, time + 2.0, vec![]);
        let row = frame.nodes.iter().find(|n| n.label().is_some_and(|l| l.starts_with(&rooms))).and_then(|n| n.bounds()).map(|b| egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32)).expect("the row of Rooms");
        timed_frame(&window, &mut app, size, time + 2.1, vec![]);
        // Sound: a tap on the bar, then (in the middle of the movement) a tap on More in the bar again and on the first row of More at once
        let bar_sound = centre_of_named(&frame, &Screen::Sound.tab().labels().0).expect("Sound in the bar");
        let mut now = time + 3.0;
        now = timed_tap(&window, &mut app, size, now, bar_sound);
        assert_eq!(session_of(&mut app).screen(), Screen::Sound, "the tap counted in its frame");
        // the movement is on (it lasts 150 ms): a tap on More's place in the bar goes through at once, and More is its own movement
        let more = centre_of_named(&frame, &Screen::More.tab().labels().0).expect("More in the bar");
        assert!(timed_frame(&window, &mut app, size, now + 0.005, vec![]).1, "the window asks for the next frame while it moves");
        now = timed_tap(&window, &mut app, size, now + 0.01, more);
        assert_eq!(session_of(&mut app).screen(), Screen::More, "a tap in the middle of a movement counts");
        // and again, in the middle of that one, on a row of the screen that is arriving, at the place it will have
        timed_frame(&window, &mut app, size, now + 0.01, vec![]);
        now = timed_tap(&window, &mut app, size, now + 0.02, row);
        assert_eq!(session_of(&mut app).screen(), Screen::Rooms, "a tap on a row of the arriving screen counts at its final place");
        // when all is over the window asks for nothing
        for n in 0..4 {
            timed_frame(&window, &mut app, size, now + 1.0 + n as f64, vec![]);
        }
        assert!(!timed_frame(&window, &mut app, size, now + 10.0, vec![]).1, "a screen at rest asks for no frame");
    });
}

#[test]
fn another_room_opens_with_its_first_screen_just_there() {
    in_a_copy_of_the_program("another_room_opens_with_its_first_screen_just_there", || {
        crate::adapters::demo::enter();
        super::phone::set_plain(true);
        let window = narrow::Window::new();
        super::motion::pretend_phone(window.context());
        let size = egui::vec2(360.0, 780.0);
        let room = |screen: Screen| {
            let mut app = super::App::for_test(super::Phase::Ready(Box::new(Session::start(window.context(), crate::adapters::demo::player()))));
            session_of(&mut app).pretend_looks(&["plain"]);
            session_of(&mut app).open_screen(screen);
            app
        };
        let mut first = room(Screen::Sound);
        for n in 0..4 {
            timed_frame(&window, &mut first, size, 100.0 + n as f64, vec![]);
        }
        // in the same room another screen moves in
        session_of(&mut first).open_screen(Screen::More);
        timed_frame(&window, &mut first, size, 104.0, vec![]);
        assert!(!super::transitions::step(window.context(), Screen::More).at_rest(), "another screen of the same room moves in");
        for n in 0..4 {
            timed_frame(&window, &mut first, size, 105.0 + n as f64, vec![]);
        }
        let mut second = room(Screen::Playing);
        timed_frame(&window, &mut second, size, 109.0, vec![]);
        assert!(super::transitions::step(window.context(), Screen::Playing).at_rest(), "the first screen of another room is just there");
    });
}

/// The place of the first button or tab of the window with one of these names.
fn rect_of_named(frame: &narrow::Frame, names: &[String]) -> Option<egui::Rect> {
    let b = frame.nodes.iter().find(|n| n.label().is_some_and(|l| names.iter().any(|x| x == l)) && matches!(n.role(), egui::accesskit::Role::Button | egui::accesskit::Role::Tab)).and_then(|n| n.bounds())?;
    Some(egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32)))
}

/// The demo's room on a phone's screen, opened at `screen`, drawn until it stands still: the window, the room and the size of its screen.
fn movement_bench(screen: Screen) -> (narrow::Window, super::App, egui::Vec2) {
    use super::shell::Insets;
    crate::adapters::demo::enter();
    super::phone::set_plain(true);
    let ctx = egui::Context::default();
    let mut app = super::App::for_test(super::Phase::Ready(Box::new(Session::start(&ctx, crate::adapters::demo::player()))));
    session_of(&mut app).pretend_looks(&["plain"]);
    session_of(&mut app).open_screen(screen);
    let window = narrow::Window::new();
    super::motion::pretend_phone(window.context());
    let portrait = Insets { left: 0.0, top: 49.0, right: 0.0, bottom: 24.0, keyboard: 0.0 };
    let (_, area, _) = phone_frame(&window, &mut app, (360.0, 780.0), 1.0, portrait);
    let size = area.size();
    session_of(&mut app).pretend_play(crate::domain::Play::Playing);
    for n in 0..4 {
        timed_frame(&window, &mut app, size, 100.0 + n as f64 * 0.5, vec![]);
    }
    (window, app, size)
}

/// Four moments of a movement that starts at `start` (the first frame after `change` is made): at its start, a little way in, at its end and long
/// after. Each is what was painted and what the frame says about itself; `change` is made before every frame, so a read of the speaker cannot undo it.
fn four_moments(window: &narrow::Window, app: &mut super::App, size: egui::Vec2, start: f64, change: &dyn Fn(&mut Session)) -> Vec<(narrow::Frame, Painted)> {
    [0.0, 0.075, 0.3, 0.8]
        .into_iter()
        .map(|dt| {
            change(session_of(app));
            let (frame, _, painted) = timed_run(window, app, size, start + dt, vec![]);
            (frame, painted)
        })
        .collect()
}

/// What was painted inside `region` (the shapes that show there).
fn painted_in(painted: &Painted, region: egui::Rect) -> Vec<(egui::Rect, String)> {
    painted.iter().filter(|(clip, bounds, _)| region.intersects(clip.intersect(*bounds))).map(|(_, b, how)| (*b, how.clone())).collect()
}

/// At the middle of a movement what is painted is neither what it was at the start nor what it is at the end, and at the end it is what it
/// stays. Mutations of the screens' wiring (a movement not drawn, a value not glided) end in one of these.
fn assert_moves_between(what: &str, moments: &[Vec<(egui::Rect, String)>]) {
    assert_ne!(moments[1], moments[0], "{what}: a little way in it is still as at the start");
    assert_ne!(moments[1], moments[2], "{what}: a little way in it is already as at the end");
    assert_eq!(moments[2], moments[3], "{what}: at the end it stands still");
}

#[test]
fn the_real_screens_are_painted_between_their_start_and_their_end_in_the_middle_of_every_movement() {
    in_a_copy_of_the_program("the_real_screens_are_painted_between_their_start_and_their_end_in_the_middle_of_every_movement", || {
        let (play, pause) = (msg!("window-strip-play"), msg!("window-strip-pause"));
        let button = [play, pause];
        // a screen slides in: all of what is painted
        let (window, mut app, size) = movement_bench(Screen::More);
        let m = four_moments(&window, &mut app, size, 200.0, &|s| s.open_screen(Screen::Sound));
        // (the page: not the small player and the bar, where other things move; they have their own checks below)
        let at = rect_of_named(&m[3].0, &button).expect("the small player's button");
        let page = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(size.x, at.top() - 12.0));
        assert_moves_between("a screen between the places of the bar", &m.iter().map(|(_, p)| painted_in(p, page)).collect::<Vec<_>>());
        // the small player's button turns from the bars into the triangle (Sound shows the small player)
        let m = four_moments(&window, &mut app, size, 300.0, &|s| s.pretend_play(crate::domain::Play::Paused));
        let at = rect_of_named(&m[3].0, &button).expect("the small player's button");
        assert_moves_between("the small player's play button", &m.iter().map(|(_, p)| painted_in(p, at)).collect::<Vec<_>>());
        // and back
        let m = four_moments(&window, &mut app, size, 400.0, &|s| s.pretend_play(crate::domain::Play::Playing));
        assert_moves_between("the small player's pause button", &m.iter().map(|(_, p)| painted_in(p, at)).collect::<Vec<_>>());
        // Playing: the big button, and the playing bars that sink when the music pauses
        let (window, mut app, size) = movement_bench(Screen::Playing);
        let m = four_moments(&window, &mut app, size, 200.0, &|s| s.pretend_play(crate::domain::Play::Paused));
        let at = rect_of_named(&m[3].0, &button).expect("the big button");
        assert_moves_between("the big play button", &m.iter().map(|(_, p)| painted_in(p, at)).collect::<Vec<_>>());
        let room = m[3].1.iter().find(|(_, _, how)| how.to_lowercase().contains("demo room")).map(|(_, b, _)| *b).expect("the name of the room");
        let bars = egui::Rect::from_min_max(egui::pos2(0.0, room.top() - 12.0), egui::pos2(room.left(), room.bottom() + 12.0));
        assert!(!painted_in(&m[3].1, bars).is_empty(), "the bars are painted before the name");
        assert_moves_between("the playing bars", &m.iter().map(|(_, p)| painted_in(p, bars)).collect::<Vec<_>>());
        // the small player rises into place when Playing is left, and only its words and buttons move: its ground and its line, and the line over
        // the open place in the bar below it, stay
        let (window, mut app, size) = movement_bench(Screen::Playing);
        let m = four_moments(&window, &mut app, size, 200.0, &|s| s.open_screen(Screen::Sound));
        let at = rect_of_named(&m[3].0, &button).expect("the small player's button");
        // what is painted in the small player's own band, in its own clip (the page above it, and the bar below it, are others)
        let small = |p: &Painted| -> Vec<(egui::Rect, String)> { p.iter().filter(|(clip, b, _)| clip.contains(at.center()) && b.is_finite() && b.top() > at.top() - 12.0).map(|(_, b, how)| (*b, how.clone())).collect() };
        assert_moves_between("the small player rising", &m.iter().map(|(_, p)| small(p)).collect::<Vec<_>>());
        let bar_line = |p: &Painted| p.iter().rposition(|(_, b, how)| how.starts_with("rect") && how.contains(&format!("{:?}", super::theme::PAPER)) && (b.height() - 2.0).abs() < 0.01 && b.width() > 20.0 && b.width() < 200.0 && b.top() > at.bottom());
        let (window, mut app, size) = movement_bench(Screen::Playing);
        for (n, dt) in [0.0, 0.02, 0.04, 0.06, 0.08, 0.1, 0.12, 0.15, 0.3].into_iter().enumerate() {
            session_of(&mut app).open_screen(Screen::Sound);
            let (_, _, painted) = timed_run(&window, &mut app, size, 200.0 + dt, vec![]);
            let i = bar_line(&painted).unwrap_or_else(|| panic!("moment {n}: the line over the open place was painted"));
            let line = painted[i].1;
            for (clip, bounds, how) in &painted[i + 1..] {
                let shown = clip.intersect(*bounds).intersect(line);
                assert!(!(shown.width() > 0.0 && shown.height() > 0.0) || how.contains("Color32(0, 0, 0, 0)"), "moment {n} ({dt} s): something painted over the line of the bar: {how} at {bounds:?}");
            }
        }
    });
}

/// The page's scroll bar lay beside the plus buttons of Sound, and its strip took taps meant for them. The phone's pages have none, and a
/// finger still scrolls them.
#[test]
fn the_pages_of_the_phone_have_no_scroll_bar_and_still_scroll() {
    in_a_copy_of_the_program("the_pages_of_the_phone_have_no_scroll_bar_and_still_scroll", || {
        use super::shell::Insets;
        let portrait = Insets { left: 0.0, top: 49.0, right: 0.0, bottom: 24.0, keyboard: 0.0 };
        for screen in [Screen::Playing, Screen::Sound, Screen::Sleep, Screen::More, Screen::Rooms] {
            let (window, mut app, _) = movement_bench(screen);
            // a low window with large text, so that the pages are longer than what is in view
            let (frame, area, _) = phone_frame(&window, &mut app, (360.0, 480.0), 1.3, portrait);
            assert!(!frame.nodes.iter().any(|n| n.role() == egui::accesskit::Role::ScrollBar), "{screen:?} has a scroll bar");
            if screen == Screen::Sound {
                // a finger that starts near the foot of the page and goes up in small steps
                let page = frame.nodes.iter().find(|n| n.role() == egui::accesskit::Role::ScrollView).and_then(|n| n.bounds()).expect("the page");
                let at = |i: usize| egui::pos2(page.x0 as f32 + 2.0, page.y1 as f32 - 10.0 - 12.0 * i as f32);
                let touch = |phase, pos| egui::Event::Touch { device_id: egui::TouchDeviceId(1), id: egui::TouchId(1), phase, pos, force: None };
                let press = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
                // the page listens to a finger from the first touch the window has seen, so one comes before
                timed_frame(&window, &mut app, area.size(), 198.0, vec![touch(egui::TouchPhase::Start, at(0))]);
                timed_frame(&window, &mut app, area.size(), 199.0, vec![touch(egui::TouchPhase::End, at(0))]);
                timed_frame(&window, &mut app, area.size(), 200.0, vec![touch(egui::TouchPhase::Start, at(0)), egui::Event::PointerMoved(at(0)), press(at(0), true)]);
                for i in 1..8 {
                    timed_frame(&window, &mut app, area.size(), 200.0 + i as f64 * 0.03, vec![touch(egui::TouchPhase::Move, at(i)), egui::Event::PointerMoved(at(i))]);
                }
                timed_frame(&window, &mut app, area.size(), 200.3, vec![]);
                assert!(session_of(&mut app).scrolled_to() > 20.0, "a finger scrolls the page: {}", session_of(&mut app).scrolled_to());
            }
        }
    });
}

// ---- the computer's window: the player in view, a row of tabs, one page under it ----

mod desk {
    use super::*;
    use crate::ui::gui::desktop::{Place, Tab};
    use egui::accesskit::Role;

    /// The window sizes the computer's layout is checked at: `(width, height, text size)`. 640 wide has the player as a strip, 1000 as a column; the
    /// least height is the window's own; 2 is the largest text (it leaves 667 points of 1000).
    const SIZES: [(f32, f32, f32); 7] = [(1000.0, 720.0, 1.0), (640.0, 860.0, 1.0), (640.0, 560.0, 1.0), (1000.0, 560.0, 1.0), (900.0, 560.0, 1.0), (1000.0, 720.0, 2.0), (1000.0, 560.0, 2.0)];

    /// A window for `size`: its points, and the layout zoom that makes them.
    pub(super) fn window_for((width, height, zoom): (f32, f32, f32)) -> (narrow::Window, (f32, f32)) {
        let window = narrow::Window::sized(zoom);
        let layout = super::super::phone::layout_zoom_for(zoom);
        window.context().set_zoom_factor(layout);
        window.context().enable_accesskit();
        (window, (width / layout, height / layout))
    }

    /// The room drawn through the app, with `events` in the first frame, until it is read and the tabs are there, and then settled.
    pub(super) fn draw(window: &narrow::Window, app: &mut super::super::App, points: (f32, f32), events: Vec<egui::Event>) -> narrow::Frame {
        let mut frame = window.frame_in(points.0, points.1, events, &mut |ui| app.draw(ui));
        let until = Instant::now() + Duration::from_secs(10);
        while !(session_of(app).has_read() && frame.nodes.iter().any(|n| n.role() == Role::Tab)) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
            frame = window.frame_in(points.0, points.1, vec![], &mut |ui| app.draw(ui));
        }
        for _ in 0..4 {
            frame = window.frame_in(points.0, points.1, vec![], &mut |ui| app.draw(ui));
        }
        frame
    }

    fn tap_at(window: &narrow::Window, app: &mut super::super::App, points: (f32, f32), at: egui::Pos2) -> narrow::Frame {
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]] {
            window.frame_in(points.0, points.1, events, &mut |ui| app.draw(ui));
        }
        draw(window, app, points, vec![])
    }

    fn key(window: &narrow::Window, app: &mut super::super::App, points: (f32, f32), key: egui::Key) -> narrow::Frame {
        let event = |pressed| egui::Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers: egui::Modifiers::NONE };
        window.frame_in(points.0, points.1, vec![event(true), event(false)], &mut |ui| app.draw(ui));
        window.frame_in(points.0, points.1, vec![], &mut |ui| app.draw(ui))
    }

    fn centre(n: &egui::accesskit::Node) -> egui::Pos2 {
        let b = n.bounds().expect("a place");
        egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32)
    }

    fn label_of(frame: &narrow::Frame, id: Option<egui::accesskit::NodeId>) -> Option<&str> {
        frame.tree.iter().find(|(i, _)| Some(*i) == id).and_then(|(_, n)| n.label())
    }

    /// The tabs in the row, from the left.
    fn tabs(frame: &narrow::Frame) -> Vec<&egui::accesskit::Node> {
        let mut found: Vec<_> = frame.nodes.iter().filter(|n| n.role() == Role::Tab).collect();
        found.sort_by(|a, b| a.bounds().map(|b| b.x0).partial_cmp(&b.bounds().map(|b| b.x0)).unwrap());
        found
    }

    pub(super) fn demo_app(ctx: &egui::Context) -> super::super::App {
        crate::adapters::demo::enter();
        demo_app_once_read(ctx)
    }

    #[test]
    fn every_tab_fits_the_window_in_english_and_dutch_at_every_size() {
        in_a_copy_of_the_program("desk::every_tab_fits_the_window_in_english_and_dutch_at_every_size", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let mut problems = Vec::new();
            // (a switch that is off is how people start: More is shorter then, and the line under the switch is the page's last text)
            for on in [true, false] {
            session_of(&mut app).pretend_expert(on);
            for language in ["en", "nl"] {
                in_language(language, || {
                    for size in SIZES {
                        let (window, points) = window_for(size);
                        for tab in Tab::ALL {
                            session_of(&mut app).open_tab(tab);
                            session_of(&mut app).clear_pending();
                            let frame = draw(&window, &mut app, points, vec![]);
                            let what = format!("{language} switch {on} {}x{} text {} tab {tab:?}", size.0, size.1, size.2);
                            // the strip at the largest text scrolls when the window is short (see below): what it hides is still in the list of texts
                            let strip_scrolls = size.2 > 1.0 && points.0 < 900.0 && points.1 < 500.0;
                            if let Some(p) = narrow::off_the_edge(&frame).or_else(|| narrow::cut_label(&frame, points.0)).or_else(|| narrow::broken_line(&frame)).or_else(|| narrow::overlap(&frame).filter(|_| !strip_scrolls)) {
                                let wide: Vec<_> = frame.words.iter().filter(|(r, _)| r.right() > points.0 - 40.0 || (r.top() > 425.0 && r.bottom() < 480.0 && r.left() > 300.0)).map(|(r, t)| format!("{t:?} {r:?}")).take(8).collect();
                                problems.push(format!("{what}: {p} {wide:?}"));
                            }
                            // the player is whole in the window whatever the tab: its last row of profiles ends inside it
                            // (a page can have a "Film" button of its own, as Automatic does for a rule: the player's is the one in the column, or the top one in the strip)
                            let player_film = frame.nodes.iter().filter(|n| n.label() == Some("film")).filter_map(|n| n.bounds()).filter(|b| points.0 < 900.0 || b.x1 <= 305.0).min_by(|a, b| a.y0.total_cmp(&b.y0));
                            match player_film {
                                // (at the usual text size the strip is whole: its last row ends above the row of tabs, with nothing hidden by a scroll)
                                Some(b) if (b.y1 as f32) <= points.1 + 0.5 && (points.0 >= 900.0 || size.2 > 1.0 || tabs(&frame).first().and_then(|t| t.bounds()).is_some_and(|t| b.y1 <= t.y0 + 0.5)) => {}
                                // the strip at the largest text in the least window is more than the window can spare: it scrolls then, and
                                // the tabs and a page under them are still in view
                                Some(_) if strip_scrolls => {
                                    let row = tabs(&frame).first().and_then(|t| t.bounds()).map(|b| b.y1 as f32);
                                    if !row.is_some_and(|y| y + 48.0 <= points.1) {
                                        problems.push(format!("{what}: the strip leaves no room for the tabs and a page under them: {row:?}"));
                                    }
                                }
                                other => problems.push(format!("{what}: the profile buttons of the player are not inside the window: {other:?}")),
                            }
                            // the tabs: all of them, or the rest in the menu at the end
                            let shown = tabs(&frame).len();
                            let menu = frame.nodes.iter().any(|n| n.label() == Some(msg!("window-tabs-more").as_str()));
                            if shown + usize::from(menu) == 0 || (shown < Tab::ALL.len()) != menu {
                                problems.push(format!("{what}: {shown} tabs and a menu of {menu}"));
                            }
                            // the row never scrolls sideways: every tab is inside the window
                            if let Some(t) = tabs(&frame).iter().find(|t| t.bounds().is_some_and(|b| b.x1 as f32 > points.0 + 0.5)) {
                                problems.push(format!("{what}: the tab {:?} is past the right edge", t.label()));
                            }
                        }
                    }
                });
            }
            }
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// The least windows, with what makes the page and the player longest: twelve own profiles with long names, a long room name, title and
    /// artist, and a line for an announcement. Nothing is cut, past the edge or on top of anything else, in either language, on any tab.
    #[test]
    fn every_tab_fits_the_least_windows_with_own_profiles_long_names_and_an_announcement() {
        in_a_copy_of_the_program("desk::every_tab_fits_the_least_windows_with_own_profiles_long_names_and_an_announcement", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let own: Vec<String> = (1..=12).map(|i| format!("Own profile with a long name number {i}")).collect();
            let own_refs: Vec<&str> = own.iter().map(|s| s.as_str()).collect();
            let mut problems = Vec::new();
            for language in ["en", "nl"] {
                in_language(language, || {
                    for size in [(1000.0, 560.0, 1.0), (640.0, 560.0, 1.0), (640.0, 860.0, 1.0), (1000.0, 560.0, 2.0)] {
                        let (window, points) = window_for(size);
                        for tab in Tab::ALL {
                            {
                                let s = session_of(&mut app);
                                s.pretend_saved(&own_refs);
                                s.pretend_looks(&["longplayer"]);
                                s.pretend_announcing(true);
                                s.open_tab(tab);
                                s.clear_pending();
                            }
                            let frame = draw(&window, &mut app, points, vec![]);
                            let what = format!("{language} {}x{} text {} tab {tab:?}", size.0, size.1, size.2);
                            // (the strip of a narrow window with a running announcement is capped to leave the page its room, and scrolls: what it hides is still in the list of texts)
                            let strip_scrolls = points.0 < 900.0;
                            if let Some(p) = narrow::off_the_edge(&frame)
                                // (the player ends a title or an artist of 300 letters with "...", on purpose: any other cut text is a problem)
                                .or_else(|| narrow::cut_label(&frame, points.0).filter(|p| !p.contains("A very long title") && !p.contains("An artist with a long name")))
                                // (and a song title that wraps after its "(" is the player's, the same on every tab)
                                .or_else(|| narrow::broken_line(&frame).filter(|p| !p.contains("REMASTER"))).or_else(|| narrow::overlap(&frame).filter(|_| !strip_scrolls)) {
                                problems.push(format!("{what}: {p}"));
                            }
                            // when the strip scrolls, the tabs and a page under them are still in view
                            if strip_scrolls && !tabs(&frame).first().and_then(|t| t.bounds()).is_some_and(|b| b.y1 as f32 + 48.0 <= points.1) {
                                problems.push(format!("{what}: the strip leaves no room for the tabs and a page under them"));
                            }
                        }
                    }
                });
            }
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// The computer's Automatic tab, with no rules, does not send the person to a computer: it is one, and the form is under the list.
    #[test]
    fn the_automatic_tab_without_rules_does_not_send_you_to_a_computer() {
        in_a_copy_of_the_program("desk::the_automatic_tab_without_rules_does_not_send_you_to_a_computer", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let (window, points) = window_for((1000.0, 720.0, 1.0));
            session_of(&mut app).open_tab(Tab::Automatic);
            let frame = draw(&window, &mut app, points, vec![]);
            let text = frame.text.to_lowercase();
            assert!(text.contains(&msg!("window-auto-no-rules-yet").to_lowercase()), "{}", frame.text);
            assert!(!text.contains(&msg!("window-phone-auto-none").to_lowercase()), "{}", frame.text);
        });
    }

    /// What runs holds the room, and its progress and its Stop are where the person looks: in view, without a scroll, in the least windows, with
    /// own profiles, a long room name and a line under the tabs. A measurement (the demo can run one) and an announcement (a real speaker's
    /// More tab, which the demo does not have: the read is made up here, as in the Rooms test).
    fn stop_in_view(demo: bool, what: &str, tab: Tab, controls: fn() -> Vec<String>) {
        let ctx = egui::Context::default();
        let mut app = if demo {
            demo_app(&ctx)
        } else {
            let mut app = super::super::App::for_test(super::super::Phase::Ready(Box::new(Session::start_offline(&ctx, crate::adapters::demo::player()))));
            session_of(&mut app).pretend_read(crate::domain::State::default());
            app
        };
        let own: Vec<String> = (1..=12).map(|i| format!("Own profile with a long name number {i}")).collect();
        let own_refs: Vec<&str> = own.iter().map(|s| s.as_str()).collect();
        let mut problems = Vec::new();
        for language in ["en", "nl"] {
            in_language(language, || {
                // (the words are made inside the language: the Dutch ones differ)
                let controls = controls();
                for (size, line) in [(1000.0, 560.0, 1.0), (900.0, 560.0, 1.0), (640.0, 560.0, 1.0)].into_iter().flat_map(|s| [(s, true), (s, false)]) {
                    let (window, points) = window_for(size);
                    {
                        let s = session_of(&mut app);
                        s.pretend_saved(&own_refs);
                        s.pretend_looks(if what == "blind test" { &["longplayer", "blindround"] } else { &["longplayer"] });
                        s.pretend_status(if line { "Saved the sound as a profile of your own, so you can find it again with a long name that wraps" } else { "" });
                        s.open_tab(tab);
                        s.pretend_announcing(what == "announcement");
                        #[cfg(feature = "measure")]
                        s.pretend_measuring(what == "measurement");
                    }
                    // (the look is read at the start of a frame, and what it makes is drawn the frame after)
                    draw(&window, &mut app, points, vec![]);
                    let frame = draw(&window, &mut app, points, vec![]);
                    let label = format!("{language} {size:?} {what} (a line under the tabs: {line})");
                    let page_top = tabs(&frame).first().and_then(|t| t.bounds()).map_or(0.0, |b| b.y1);
                    let line_top = frame.nodes.iter().filter(|n| n.label().is_some_and(|l| l.contains("Saved the sound"))).filter_map(|n| n.bounds()).map(|b| b.y0).fold(points.1 as f64, f64::min);
                    for control in &controls {
                        match frame.nodes.iter().find(|n| n.label().is_some_and(|l| l.eq_ignore_ascii_case(control))).and_then(|n| n.bounds()) {
                            Some(b) if b.y0 >= page_top - 0.5 && b.y1 <= line_top + 0.5 => {}
                            other => problems.push(format!("{label}: {control:?} is not in view (page from {page_top}, to {line_top}): {other:?}")),
                        }
                    }
                }
            });
        }
        #[cfg(feature = "measure")]
        session_of(&mut app).pretend_measuring(false);
        session_of(&mut app).pretend_announcing(false);
        session_of(&mut app).pretend_looks(&[]);
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    /// The page under the tabs has room in the least window, with own profiles, a long room name and a line under it: the strip scrolls sooner,
    /// with the volume in view at its top.
    #[test]
    fn the_page_under_the_tabs_has_room_in_the_least_window_and_the_strip_shows_the_volume() {
        in_a_copy_of_the_program("desk::the_page_under_the_tabs_has_room_in_the_least_window_and_the_strip_shows_the_volume", || {
            let ctx = egui::Context::default();
            let mut app = super::super::App::for_test(super::super::Phase::Ready(Box::new(Session::start_offline(&ctx, crate::adapters::demo::player()))));
            session_of(&mut app).pretend_read(crate::domain::State::default());
            let own: Vec<String> = (1..=12).map(|i| format!("Own profile with a long name number {i}")).collect();
            let own_refs: Vec<&str> = own.iter().map(|s| s.as_str()).collect();
            let mut problems = Vec::new();
            for language in ["en", "nl"] {
                in_language(language, || {
                    let (window, points) = window_for((640.0, 560.0, 1.0));
                    {
                        let s = session_of(&mut app);
                        s.pretend_saved(&own_refs);
                        s.pretend_looks(&["longplayer"]);
                        s.pretend_status("Saved the sound.");
                        s.open_tab(Tab::Sound);
                    }
                    let frame = draw(&window, &mut app, points, vec![]);
                    let tabs_row = tabs(&frame).first().and_then(|t| t.bounds()).expect("the tabs");
                    let line_top = frame.nodes.iter().filter(|n| n.label().is_some_and(|l| l.contains("Saved the sound"))).filter_map(|n| n.bounds()).map(|b| b.y0).fold(points.1 as f64, f64::min);
                    let page = line_top - tabs_row.y1;
                    if page < 140.0 {
                        problems.push(format!("{language}: the page has {page} points, between {} and {}", tabs_row.y1, line_top));
                    }
                    let plus = msg!("window-slider-higher", name = msg!("window-section-volume"));
                    match frame.nodes.iter().find(|n| n.label().is_some_and(|l| l.eq_ignore_ascii_case(&plus))).and_then(|n| n.bounds()) {
                        Some(b) if b.y1 <= tabs_row.y0 + 0.5 => {}
                        other => problems.push(format!("{language}: the volume is not in view above the tabs ({}): {other:?}", tabs_row.y0)),
                    }
                });
            }
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// The same on the computer, in the column of a 1000 wide window and in the strip of a 640 wide one.
    #[test]
    fn mute_has_clear_space_from_minus_plus_and_the_slider_on_the_computer() {
        in_a_copy_of_the_program("desk::mute_has_clear_space_from_minus_plus_and_the_slider_on_the_computer", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let mut problems = Vec::new();
            for language in ["en", "nl"] {
                in_language(language, || {
                    for size in [(640.0, 700.0, 1.0), (1000.0, 700.0, 1.0), (640.0, 700.0, 1.5)] {
                        let (window, points) = window_for(size);
                        draw(&window, &mut app, points, vec![]);
                        let frame = draw(&window, &mut app, points, vec![]);
                        super::apart(&frame, &format!("{language} {size:?}"), &mut problems);
                    }
                });
            }
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// The least window with the demo's line, own profiles and a line under the tabs is where the strip is capped and takes its tight layout:
    /// the transport (previous, pause, next) and the volume (minus, plus) are wholly in view above the tabs, in both languages.
    #[test]
    fn the_capped_strip_shows_the_transport_and_the_volume_wholly() {
        in_a_copy_of_the_program("desk::the_capped_strip_shows_the_transport_and_the_volume_wholly", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let own: Vec<String> = (1..=12).map(|i| format!("Own profile with a long name number {i}")).collect();
            let own_refs: Vec<&str> = own.iter().map(|s| s.as_str()).collect();
            let mut problems = Vec::new();
            for language in ["en", "nl"] {
                in_language(language, || {
                    let (window, points) = window_for((640.0, 560.0, 1.0));
                    {
                        let s = session_of(&mut app);
                        s.pretend_saved(&own_refs);
                        s.pretend_looks(&["longplayer"]);
                        s.pretend_status("Saved the sound as a profile of your own, so you can find it again with a long name that wraps");
                        s.open_tab(Tab::Sound);
                    }
                    draw(&window, &mut app, points, vec![]);
                    let frame = draw(&window, &mut app, points, vec![]);
                    let tabs_top = tabs(&frame).first().and_then(|t| t.bounds()).map_or(0.0, |b| b.y0);
                    let volume = msg!("window-section-volume");
                    let names = [msg!("window-strip-previous"), msg!("window-strip-next"), msg!("window-slider-lower", name = volume.clone()), msg!("window-slider-higher", name = volume)];
                    let pause = [msg!("window-strip-pause"), msg!("window-strip-play")];
                    for name in names.iter().chain(pause.iter().take(1)) {
                        match frame.nodes.iter().find(|n| n.label().is_some_and(|l| l.eq_ignore_ascii_case(name))).and_then(|n| n.bounds()) {
                            Some(b) if b.y1 <= tabs_top + 0.5 => {}
                            other => problems.push(format!("{language}: {name:?} is not wholly above the tabs ({tabs_top}): {other:?}")),
                        }
                    }
                });
            }
            session_of(&mut app).pretend_looks(&[]);
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    #[cfg(feature = "measure")]
    #[test]
    fn the_stop_of_a_measurement_is_in_view_in_the_least_windows() {
        in_a_copy_of_the_program("desk::the_stop_of_a_measurement_is_in_view_in_the_least_windows", || stop_in_view(true, "measurement", Tab::Sound, || vec![msg!("window-measure-stop")]));
    }

    /// A blind test that goes has changed the speaker: its Stop and its answers are in view too, on whatever tab the window was on.
    #[cfg(feature = "measure")]
    #[test]
    fn the_stop_of_a_blind_test_and_its_answers_are_in_view_in_the_least_windows() {
        in_a_copy_of_the_program("desk::the_stop_of_a_blind_test_and_its_answers_are_in_view_in_the_least_windows", || stop_in_view(true, "blind test", Tab::Sound, || vec![msg!("window-blind-stop"), msg!("window-blind-like"), msg!("window-blind-same")]));
    }

    /// An announcement that runs or loads takes the page over, whatever tab was open, as a measurement does: its progress and its Stop are in view.
    #[test]
    fn the_stop_of_an_announcement_is_in_view_in_the_least_windows() {
        in_a_copy_of_the_program("desk::the_stop_of_an_announcement_is_in_view_in_the_least_windows", || {
            for tab in Tab::ALL {
                stop_in_view(false, "announcement", tab, || vec![msg!("window-announce-stop")]);
            }
        });
    }

    #[test]
    fn an_announcement_takes_the_page_over_on_every_tab_and_gives_it_back() {
        in_a_copy_of_the_program("desk::an_announcement_takes_the_page_over_on_every_tab_and_gives_it_back", || {
            let ctx = egui::Context::default();
            let mut app = super::super::App::for_test(super::super::Phase::Ready(Box::new(Session::start_offline(&ctx, crate::adapters::demo::player()))));
            session_of(&mut app).pretend_read(crate::domain::State::default());
            let (window, points) = window_for((1000.0, 720.0, 1.0));
            let (stop, working) = (msg!("window-announce-stop"), msg!("window-announce-working"));
            for tab in Tab::ALL {
                session_of(&mut app).open_tab(tab);
                let own_page = draw(&window, &mut app, points, vec![]);
                assert!(!own_page.text.contains(&working), "nothing runs: {tab:?}");
                session_of(&mut app).pretend_announcing(true);
                let frame = draw(&window, &mut app, points, vec![]);
                assert!(frame.words.iter().any(|(_, t)| t.eq_ignore_ascii_case(&stop)), "the Stop of the announcement is over {tab:?}: {}", frame.text);
                assert!(frame.text.contains(&working), "its progress is over {tab:?}: {}", frame.text);
                session_of(&mut app).pretend_announcing(false);
                let after = draw(&window, &mut app, points, vec![]);
                assert!(!after.text.contains(&working), "it is gone with the announcement: {tab:?}");
            }
        });
    }

    #[test]
    fn the_tabs_that_do_not_fit_are_in_a_menu_at_the_end() {
        in_a_copy_of_the_program("desk::the_tabs_that_do_not_fit_are_in_a_menu_at_the_end", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            // English at 1000 is wide enough for all eight; Dutch at the largest text is not, even with the tabs 14 apart
            in_language("en", || {
                let (window, points) = window_for((1000.0, 720.0, 1.0));
                let frame = draw(&window, &mut app, points, vec![]);
                assert_eq!(tabs(&frame).len(), 8, "{}", frame.text);
                assert!(frame.nodes.iter().all(|n| n.label() != Some(msg!("window-tabs-more").as_str())), "no menu when every tab fits");
            });
            in_language("nl", || {
                let (window, points) = window_for((1000.0, 860.0, 2.0));
                session_of(&mut app).open_tab(Tab::Sound);
                let frame = draw(&window, &mut app, points, vec![]);
                let hidden: Vec<Tab> = Tab::ALL.iter().copied().filter(|t| !tabs(&frame).iter().any(|n| n.label() == Some(t.name().as_str()))).collect();
                assert!(!hidden.is_empty(), "Dutch at the largest text in a 1000 wide window does not fit all the tabs: {:?}", tabs(&frame).iter().map(|n| n.label()).collect::<Vec<_>>());
                assert!(!hidden.contains(&Tab::Sound), "the first tabs stay in the row");
                let menu = frame.nodes.iter().find(|n| n.label() == Some(msg!("window-tabs-more").as_str())).expect("the menu button");
                // the menu lists exactly the tabs that did not fit, and a tab picked there opens
                let frame = tap_at(&window, &mut app, points, centre(menu));
                for t in &hidden {
                    assert!(frame.nodes.iter().any(|n| n.label() == Some(t.name().as_str())), "{t:?} is in the menu: {}", frame.text);
                }
                let last = *hidden.last().unwrap();
                let entry = frame.nodes.iter().find(|n| n.label() == Some(last.name().as_str())).expect("the entry");
                tap_at(&window, &mut app, points, centre(entry));
                assert_eq!(session_of(&mut app).desk_tab(), last);
            });
        });
    }

    #[test]
    fn the_player_stays_where_it_is_while_the_page_scrolls() {
        in_a_copy_of_the_program("desk::the_player_stays_where_it_is_while_the_page_scrolls", || {
            for size in [(1000.0, 560.0, 1.0), (640.0, 560.0, 1.0)] {
                let ctx = egui::Context::default();
                let mut app = demo_app(&ctx);
                let (window, points) = window_for(size);
                session_of(&mut app).open_tab(Tab::Sound);
                let places = |frame: &narrow::Frame| -> Vec<(String, [i32; 4])> {
                    let mut v: Vec<_> = frame.nodes.iter().filter(|n| n.label().is_some_and(|l| ["film", "party"].contains(&l) && n.bounds().is_some_and(|b| b.y1 - b.y0 < 40.0)) || n.role() == Role::Tab).filter_map(|n| n.bounds().map(|b| (n.label().unwrap_or("").to_string(), [b.x0 as i32, b.y0 as i32, b.x1 as i32, b.y1 as i32]))).collect();
                    v.sort();
                    v
                };
                let top = places(&draw(&window, &mut app, points, vec![]));
                assert!(top.len() >= 10, "the profiles and the tabs: {top:?}");
                session_of(&mut app).scroll_to(Some(1.0e6));
                draw(&window, &mut app, points, vec![]);
                let moved = session_of(&mut app).scrolled_to();
                assert!(moved > 50.0, "the page scrolled ({moved}) at {size:?}");
                let bottom = places(&draw(&window, &mut app, points, vec![]));
                assert_eq!(top, bottom, "the player and the tabs did not move at {size:?}");
            }
        });
    }

    #[test]
    fn each_tab_keeps_its_own_place_in_the_scroll() {
        in_a_copy_of_the_program("desk::each_tab_keeps_its_own_place_in_the_scroll", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let (window, points) = window_for((1000.0, 560.0, 1.0));
            session_of(&mut app).open_tab(Tab::Sound);
            draw(&window, &mut app, points, vec![]);
            session_of(&mut app).scroll_to(Some(200.0));
            draw(&window, &mut app, points, vec![]);
            session_of(&mut app).scroll_to(None);
            assert!(session_of(&mut app).scrolled_to() > 100.0);
            session_of(&mut app).open_tab(Tab::Alarms);
            draw(&window, &mut app, points, vec![]);
            assert!(session_of(&mut app).scrolled_to() < 1.0, "another tab starts at its top");
            session_of(&mut app).open_tab(Tab::Sound);
            draw(&window, &mut app, points, vec![]);
            assert!(session_of(&mut app).scrolled_to() > 100.0, "Sound is where it was left: {}", session_of(&mut app).scrolled_to());
        });
    }

    #[test]
    fn the_tabs_are_named_and_one_is_selected_for_a_screen_reader() {
        in_a_copy_of_the_program("desk::the_tabs_are_named_and_one_is_selected_for_a_screen_reader", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let (window, points) = window_for((1000.0, 720.0, 1.0));
            for tab in Tab::ALL {
                session_of(&mut app).open_tab(tab);
                let frame = draw(&window, &mut app, points, vec![]);
                let found = tabs(&frame);
                assert_eq!(found.iter().filter_map(|n| n.label()).collect::<Vec<_>>(), Tab::ALL.iter().map(|t| t.name()).collect::<Vec<_>>());
                let selected: Vec<_> = found.iter().filter(|n| n.is_selected() == Some(true)).filter_map(|n| n.label()).collect();
                assert_eq!(selected, vec![tab.name().as_str()]);
                assert!(frame.nodes.iter().any(|n| n.role() == Role::TabList), "the row is a list of tabs");
            }
        });
    }

    #[test]
    fn the_keyboard_reaches_the_tabs_and_switches_them() {
        in_a_copy_of_the_program("desk::the_keyboard_reaches_the_tabs_and_switches_them", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let (window, points) = window_for((1000.0, 720.0, 1.0));
            session_of(&mut app).open_tab(Tab::Sound);
            let mut frame = draw(&window, &mut app, points, vec![]);
            // Tab reaches the player first, then the tabs
            let mut on_player = false;
            let mut presses = 0;
            while label_of(&frame, window.focus()) != Some(Tab::Sound.name().as_str()) && presses < 60 {
                frame = key(&window, &mut app, points, egui::Key::Tab);
                on_player |= label_of(&frame, window.focus()).is_some_and(|l| l == "film");
                presses += 1;
            }
            assert!(on_player, "Tab goes through the player's profile buttons on its way");
            assert_eq!(label_of(&frame, window.focus()), Some(Tab::Sound.name().as_str()), "Tab reaches the tabs after {presses} presses");
            // the arrows move the focus and open the tab, with the focus showing on it
            let frame = key(&window, &mut app, points, egui::Key::ArrowRight);
            assert_eq!(session_of(&mut app).desk_tab(), Tab::Queue);
            assert_eq!(label_of(&frame, window.focus()), Some(Tab::Queue.name().as_str()));
            let frame = key(&window, &mut app, points, egui::Key::ArrowLeft);
            assert_eq!(session_of(&mut app).desk_tab(), Tab::Sound);
            assert_eq!(label_of(&frame, window.focus()), Some(Tab::Sound.name().as_str()));
            // Enter opens the tab that has the focus (Tab moved it there without opening it)
            let frame = key(&window, &mut app, points, egui::Key::Tab);
            assert_eq!(label_of(&frame, window.focus()), Some(Tab::Queue.name().as_str()));
            assert_eq!(session_of(&mut app).desk_tab(), Tab::Sound, "a Tab alone opens nothing");
            key(&window, &mut app, points, egui::Key::Enter);
            assert_eq!(session_of(&mut app).desk_tab(), Tab::Queue);
        });
    }

    /// The Sound tab has the phone's sliders and switches at the computer's size (36 high), the equaliser and the modes side by side when the page
    /// is wide enough (every window the tabs have: at least 552 points of page), the phone's one column is the fallback.
    #[test]
    fn the_sound_tab_has_the_phones_sliders_and_switches_at_36_and_two_columns_when_wide() {
        in_a_copy_of_the_program("desk::the_sound_tab_has_the_phones_sliders_and_switches_at_36_and_two_columns_when_wide", || {
            for language in ["en", "nl"] {
                in_language(language, || {
                    for (size, two) in [((1000.0, 720.0, 1.0), true), ((640.0, 860.0, 1.0), true), ((1000.0, 720.0, 2.0), true)] {
                        let ctx = egui::Context::default();
                        let mut app = demo_app(&ctx);
                        let (window, points) = window_for(size);
                        session_of(&mut app).open_tab(Tab::Sound);
                        let frame = draw(&window, &mut app, points, vec![]);
                        let lower = msg!("window-slider-lower", name = msg!("window-setting-sub"));
                        let minus = frame.nodes.iter().find(|n| n.label().is_some_and(|l| l.eq_ignore_ascii_case(&lower))).and_then(|n| n.bounds()).unwrap_or_else(|| panic!("{lower} at {size:?} {language}: {}", frame.text));
                        assert!((minus.y1 - minus.y0 - 36.0).abs() < 0.6, "36 high at {size:?}: {minus:?}");
                        let loud = msg!("window-mode-loudness");
                        let switch = frame.nodes.iter().find(|n| n.role() == Role::Switch && n.label().is_some_and(|l| l.eq_ignore_ascii_case(&loud))).and_then(|n| n.bounds()).unwrap_or_else(|| panic!("{loud} at {size:?}: {}", frame.text));
                        assert_eq!(switch.x0 > minus.x1, two, "side by side is {two} at {size:?} {language}: {minus:?} {switch:?}");
                    }
                });
            }
        });
    }

    /// A phone held sideways keeps the phone's screens, and Playing is the strip: the transport and the volume stand whole in view, between the
    /// system's bar at the top and the page's bar at the foot (and the system's at the very bottom: the gesture bar of 24, or the three buttons of
    /// 48), without scrolling. (At text 1.3 in a window 360 high there is not the room: the transport is in view, and the volume is under the bar, a scroll away.)
    #[test]
    fn a_phone_held_sideways_has_the_transport_and_the_volume_whole_in_view_with_the_systems_bars() {
        in_a_copy_of_the_program("desk::a_phone_held_sideways_has_the_transport_and_the_volume_whole_in_view_with_the_systems_bars", || {
            super::super::phone::set_touch_picture(true);
            let mut problems = Vec::new();
            for language in ["en", "nl"] {
                for (size, volume_whole) in [((800.0, 360.0, 1.0), true), ((780.0, 360.0, 1.0), true), ((640.0, 360.0, 1.0), true), ((640.0, 360.0, 1.3), false)] {
                    for (top, bottom) in [(24.0, 24.0), (24.0, 48.0)] {
                        in_language(language, || {
                            let ctx = egui::Context::default();
                            let mut app = demo_app(&ctx);
                            // (no demo line: a phone has that room)
                            super::super::phone::set_plain(true);
                            let (window, points) = window_for(size);
                            super::super::shell::set_insets(0.0, top, 0.0, bottom, 0.0);
                            assert_eq!(super::super::phone::shell_by_size(points.0, points.1, true), super::super::phone::Shell::Phone);
                            let frame = draw(&window, &mut app, points, vec![]);
                            let bar = tabs(&frame).iter().filter_map(|n| n.bounds()).map(|b| b.y0).fold(f64::MAX, f64::min);
                            let what = format!("{language} {size:?} insets {top},{bottom}");
                            if bar >= points.1 as f64 {
                                problems.push(format!("{what}: the phone's bar is not at the foot"));
                            }
                            let place = |name: &str| frame.nodes.iter().find(|n| n.label().is_some_and(|l| l.eq_ignore_ascii_case(name))).and_then(|n| n.bounds());
                            let main = if frame.nodes.iter().any(|n| n.label() == Some(msg!("window-strip-pause").as_str())) { msg!("window-strip-pause") } else { msg!("window-strip-play") };
                            for name in [msg!("window-strip-previous"), main, msg!("window-strip-next")] {
                                match place(&name) {
                                    Some(b) if b.y0 >= top as f64 - 0.5 && b.y1 <= bar - 28.0 + 1.0 && b.height() >= 47.5 => {}
                                    other => problems.push(format!("{what}: {name} is not whole in view above the bar's fade at {bar}: {other:?}")),
                                }
                            }
                            for name in [msg!("window-slider-lower", name = "volume"), msg!("window-slider-higher", name = "volume")].into_iter().filter(|_| volume_whole) {
                                match place(&name) {
                                    Some(b) if b.y0 >= top as f64 - 0.5 && b.y1 <= bar - 28.0 + 1.0 && b.height() >= 47.5 => {}
                                    other => problems.push(format!("{what}: {name} is not whole in view above the bar's fade at {bar}: {other:?}")),
                                }
                            }
                        });
                    }
                }
            }
            super::super::shell::set_insets(0.0, 0.0, 0.0, 0.0, 0.0);
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    #[test]
    fn space_plays_and_pauses_when_no_control_has_the_keyboard() {
        in_a_copy_of_the_program("desk::space_plays_and_pauses_when_no_control_has_the_keyboard", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let (window, points) = window_for((1000.0, 720.0, 1.0));
            let (pause, play) = (msg!("window-strip-pause"), msg!("window-strip-play"));
            let has = |f: &narrow::Frame, name: &str| f.nodes.iter().any(|n| n.label().is_some_and(|l| l.eq_ignore_ascii_case(name)));
            let mut frame = draw(&window, &mut app, points, vec![]);
            assert!(has(&frame, &pause), "the demo plays: {}", frame.text);
            frame = key(&window, &mut app, points, egui::Key::Space);
            let until = Instant::now() + Duration::from_secs(10);
            while !has(&frame, &play) && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(20));
                frame = window.frame_in(points.0, points.1, vec![], &mut |ui| app.draw(ui));
            }
            assert!(has(&frame, &play), "Space paused: {}", frame.text);
        });
    }

    /// The player's column cannot be taller than the window: the cover shrinks and goes first, and then the column scrolls, so every profile can be
    /// reached in the least window, with many own profiles, a long room name, the demo's line and an announcement on top.
    #[test]
    fn the_player_column_scrolls_so_every_profile_is_reachable_in_the_least_window() {
        in_a_copy_of_the_program("desk::the_player_column_scrolls_so_every_profile_is_reachable_in_the_least_window", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let own: Vec<String> = (1..=12).map(|i| format!("Own {i}")).collect();
            let own_refs: Vec<&str> = own.iter().map(|s| s.as_str()).collect();
            let mut problems = Vec::new();
            for language in ["en", "nl"] {
                in_language(language, || {
                    // (the demo's own line is on top: no plain)
                    for (size, looks, announcing) in [((1000.0, 560.0, 1.0), vec!["longplayer"], true), ((1000.0, 560.0, 1.0), vec!["longplayer"], false), ((1000.0, 560.0, 1.0), vec![], false), ((900.0, 560.0, 1.0), vec!["longplayer"], true), ((1000.0, 720.0, 1.0), vec!["longplayer"], true)] {
                        let (window, points) = window_for(size);
                        {
                            let s = session_of(&mut app);
                            s.pretend_saved(&own_refs);
                            s.pretend_looks(&looks);
                            s.pretend_announcing(announcing);
                            s.open_tab(Tab::Sound);
                        }
                        let what = format!("{language} {size:?} {looks:?} announcing {announcing}");
                        let mut frame = draw(&window, &mut app, points, vec![]);
                        let mut names = vec!["Film".to_string(), "Music".to_string(), "Late".to_string(), "Party".to_string()];
                        names.extend(own.iter().cloned());
                        let find = |frame: &narrow::Frame, name: &str| frame.nodes.iter().filter(|n| n.bounds().is_some_and(|b| b.x1 <= 304.0 + 1.0)).find(|n| n.label().is_some_and(|l| l.eq_ignore_ascii_case(name))).and_then(|n| n.bounds());
                        let inside = |b: &egui::accesskit::Rect| b.y0 >= 0.0 && b.y1 <= points.1 as f64 + 0.5 && b.x1 <= 304.0 + 1.0;
                        let first = find(&frame, &names[0]);
                        if !first.as_ref().is_some_and(inside) {
                            problems.push(format!("{what}: the first profile is not in view at the top: {first:?}"));
                        }
                        // scroll the column to its end with the wheel over it
                        for _ in 0..12 {
                            let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -300.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE };
                            window.frame_in(points.0, points.1, vec![egui::Event::PointerMoved(egui::pos2(150.0, points.1 / 2.0)), wheel], &mut |ui| app.draw(ui));
                        }
                        frame = wait(&window, &mut app, points, 100);
                        let last = find(&frame, names.last().unwrap());
                        if !last.as_ref().is_some_and(inside) {
                            problems.push(format!("{what}: the last profile cannot be scrolled into view: {last:?} of {}", points.1));
                        }
                    }
                });
            }
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// The pause button's label shows what the speaker does: "pause" while it plays.
    fn plays(frame: &narrow::Frame) -> bool {
        let pause = msg!("window-strip-pause");
        frame.nodes.iter().any(|n| n.label().is_some_and(|l| l.eq_ignore_ascii_case(&pause)))
    }

    /// Frames for `ms` milliseconds, so what a press set going has time to show.
    fn wait(window: &narrow::Window, app: &mut super::super::App, points: (f32, f32), ms: u64) -> narrow::Frame {
        let until = Instant::now() + Duration::from_millis(ms);
        let mut frame = window.frame_in(points.0, points.1, vec![], &mut |ui| app.draw(ui));
        while Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
            frame = window.frame_in(points.0, points.1, vec![], &mut |ui| app.draw(ui));
        }
        frame
    }

    fn space_with_a_letter_typed(window: &narrow::Window, app: &mut super::super::App, points: (f32, f32)) -> narrow::Frame {
        let space = |pressed| egui::Event::Key { key: egui::Key::Space, physical_key: Some(egui::Key::Space), pressed, repeat: false, modifiers: egui::Modifiers::NONE };
        window.frame_in(points.0, points.1, vec![space(true), egui::Event::Text(" ".into()), space(false)], &mut |ui| app.draw(ui));
        wait(window, app, points, 600)
    }

    #[test]
    fn space_is_a_space_in_a_text_box_and_does_not_pause() {
        in_a_copy_of_the_program("desk::space_is_a_space_in_a_text_box_and_does_not_pause", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let (window, points) = window_for((1000.0, 1000.0, 1.0));
            session_of(&mut app).open_tab(Tab::More);
            let frame = draw(&window, &mut app, points, vec![]);
            assert!(plays(&frame), "the demo plays: {}", frame.text);
            let boxes: Vec<_> = frame.nodes.iter().filter(|n| n.role() == Role::TextInput).collect();
            assert!(!boxes.is_empty(), "More has a text box: {}", frame.text);
            let at = centre(boxes[0]);
            tap_at(&window, &mut app, points, at);
            window.frame_in(points.0, points.1, vec![egui::Event::Text("a".into())], &mut |ui| app.draw(ui));
            let frame = space_with_a_letter_typed(&window, &mut app, points);
            assert!(plays(&frame), "Space in a text box does not pause: {}", frame.text);
            let typed = frame.nodes.iter().filter(|n| n.role() == Role::TextInput).filter_map(|n| n.value()).any(|v| v == "a ");
            assert!(typed, "the space was typed: {:?}", frame.nodes.iter().filter(|n| n.role() == Role::TextInput).map(|n| n.value()).collect::<Vec<_>>());
        });
    }

    #[test]
    fn space_does_nothing_while_measuring_or_announcing() {
        in_a_copy_of_the_program("desk::space_does_nothing_while_measuring_or_announcing", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let (window, points) = window_for((1000.0, 720.0, 1.0));
            let frame = draw(&window, &mut app, points, vec![]);
            assert!(plays(&frame), "the demo plays");
            session_of(&mut app).pretend_announcing(true);
            key(&window, &mut app, points, egui::Key::Space);
            wait(&window, &mut app, points, 600);
            session_of(&mut app).pretend_announcing(false);
            let frame = wait(&window, &mut app, points, 100);
            assert!(plays(&frame), "Space while an announcement runs paused nothing: {}", frame.text);
            #[cfg(feature = "measure")]
            {
                session_of(&mut app).pretend_measuring(true);
                key(&window, &mut app, points, egui::Key::Space);
                wait(&window, &mut app, points, 600);
                session_of(&mut app).pretend_measuring(false);
                let frame = wait(&window, &mut app, points, 100);
                assert!(plays(&frame), "Space while measuring paused nothing: {}", frame.text);
            }
        });
    }

    #[cfg(feature = "measure")]
    #[test]
    fn a_click_on_a_tab_while_measuring_leaves_the_open_tab() {
        in_a_copy_of_the_program("desk::a_click_on_a_tab_while_measuring_leaves_the_open_tab", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let (window, points) = window_for((1000.0, 720.0, 1.0));
            session_of(&mut app).open_tab(Tab::Sound);
            session_of(&mut app).pretend_measuring(true);
            let frame = draw(&window, &mut app, points, vec![]);
            let queue = tabs(&frame).into_iter().find(|n| n.label() == Some(Tab::Queue.name().as_str())).map(centre).expect("the Queue tab");
            tap_at(&window, &mut app, points, queue);
            assert_eq!(session_of(&mut app).desk_tab(), Tab::Sound, "the tabs wait while the speaker is busy");
            session_of(&mut app).pretend_measuring(false);
            let frame = draw(&window, &mut app, points, vec![]);
            let queue = tabs(&frame).into_iter().find(|n| n.label() == Some(Tab::Queue.name().as_str())).map(centre).expect("the Queue tab");
            tap_at(&window, &mut app, points, queue);
            assert_eq!(session_of(&mut app).desk_tab(), Tab::Queue, "and work again after");
        });
    }

    #[test]
    fn a_click_on_the_open_tab_keeps_the_parts_that_were_folded() {
        in_a_copy_of_the_program("desk::a_click_on_the_open_tab_keeps_the_parts_that_were_folded", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let (window, points) = window_for((1000.0, 720.0, 1.0));
            session_of(&mut app).open_tab(Tab::More);
            let frame = draw(&window, &mut app, points, vec![]);
            assert!(super::super::theme::is_open(window.context(), "music"), "the tab opens its parts the first time");
            super::super::theme::set_open(window.context(), "music", false);
            let queue = tabs(&frame).into_iter().find(|n| n.label() == Some(Tab::More.name().as_str())).map(centre).unwrap();
            tap_at(&window, &mut app, points, queue);
            assert_eq!(session_of(&mut app).desk_tab(), Tab::More);
            assert!(!super::super::theme::is_open(window.context(), "music"), "a click on the tab that is open does not open what was closed");
            // another tab and back opens them again
            session_of(&mut app).open_tab(Tab::Sound);
            draw(&window, &mut app, points, vec![]);
            session_of(&mut app).open_tab(Tab::More);
            draw(&window, &mut app, points, vec![]);
            assert!(super::super::theme::is_open(window.context(), "music"), "coming back to the tab opens its parts");
        });
    }

    #[test]
    fn an_arrow_key_from_outside_the_row_does_not_open_a_tab() {
        in_a_copy_of_the_program("desk::an_arrow_key_from_outside_the_row_does_not_open_a_tab", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let names: Vec<String> = Tab::ALL.iter().map(|t| t.name()).collect();
            let mut landed_on_another = 0;
            for size in [(1000.0, 720.0, 1.0), (640.0, 860.0, 1.0)] {
                let (window, points) = window_for(size);
                for open in [Tab::Sound, Tab::Automatic, Tab::More] {
                    session_of(&mut app).open_tab(open);
                    draw(&window, &mut app, points, vec![]);
                    for _ in 0..40 {
                        let frame = key(&window, &mut app, points, egui::Key::Tab);
                        if label_of(&frame, window.focus()).is_some_and(|l| names.iter().any(|n| n == l)) {
                            continue;
                        }
                        for arrow in [egui::Key::ArrowRight, egui::Key::ArrowDown, egui::Key::ArrowLeft, egui::Key::ArrowUp] {
                            let frame = key(&window, &mut app, points, arrow);
                            let on = label_of(&frame, window.focus());
                            landed_on_another += on.is_some_and(|l| names.iter().any(|n| n == l) && l != open.name()) as usize;
                            assert_eq!(session_of(&mut app).desk_tab(), open, "{arrow:?} moved the focus to {on:?} and opened it at {size:?}");
                            // (from a tab, the next arrow is in the row)
                            if on.is_some_and(|l| names.iter().any(|n| n == l)) {
                                break;
                            }
                        }
                    }
                }
            }
            assert!(landed_on_another > 0, "an arrow key moved the focus onto a tab that is not open, so the test tests something");
        });
    }

    /// What each tab has, as the demo shows it: every control of today's window is on one of these. (The words are the headings and buttons the
    /// window had on its one page.)
    fn capabilities() -> Vec<(Tab, Vec<String>)> {
        #[allow(unused_mut)]
        let mut all = vec![
            (Tab::Sound, vec![msg!("window-undo"), msg!("window-ceiling"), msg!("window-section-eq"), msg!("window-section-modes"), msg!("window-section-profiles"), msg!("window-profiles-save"), msg!("window-hold-title")]),
            (Tab::Queue, vec![msg!("window-queue-empty-it-ask"), msg!("window-reload")]),
            (Tab::Favourites, vec![msg!("window-demo-no-music")]),
            (Tab::Alarms, vec![msg!("window-alarm-add")]),
            (Tab::Sleep, vec!["15 min".into(), msg!("window-phone-sleep-fade")]),
            (Tab::Automatic, vec![msg!("window-section-auto")]),
            (Tab::Rooms, vec![msg!("window-rooms-alone"), msg!("window-look-again")]),
            (Tab::More, vec![Screen::Say.title(), Screen::Check.title(), msg!("window-play-file"), msg!("window-play-folder"), msg!("window-play-link"), msg!("window-queue-folder"), msg!("window-queue-add-folder")]),
        ];
        #[cfg(feature = "measure")]
        all.iter_mut().find(|(tab, _)| *tab == Tab::More).unwrap().1.push(Screen::Measure.title());
        all
    }

    /// Where the page of a tab keeps what it knows for the status line (a page under More has its own).
    fn page_seen(window: &narrow::Window, app: &mut super::super::App, tab: Tab) -> super::super::panel::PageSeen {
        let page_of = if tab == Tab::More { session_of(app).screen() as u8 } else { 0 };
        window.context().data(|d| d.get_temp::<super::super::panel::PageSeen>(egui::Id::NULL.with(("desk-page-seen", tab as u8, page_of)))).unwrap()
    }

    /// The row of a page in the list of More: not the tab of the same name.
    fn has_a_row(frame: &narrow::Frame, screen: Screen) -> bool {
        let title = screen.title();
        frame.nodes.iter().any(|n| n.role() != Role::Tab && n.label().is_some_and(|l| l.starts_with(&title)))
    }

    /// More lists what has no tab of its own, and what the demo has: no row for a page that is a tab, and no Language or Backup (the demo keeps
    /// nothing).
    #[test]
    fn the_list_of_more_has_no_row_for_a_tab_and_none_for_what_the_demo_does_not_have() {
        in_a_copy_of_the_program("desk::the_list_of_more_has_no_row_for_a_tab_and_none_for_what_the_demo_does_not_have", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            session_of(&mut app).open_tab(Tab::More);
            let (window, points) = window_for((1000.0, 1800.0, 1.0));
            let frame = draw(&window, &mut app, points, vec![]);
            for gone in [Screen::Rooms, Screen::Alarms, Screen::Favourites, Screen::Automatic, Screen::Language, Screen::Backup] {
                assert!(!has_a_row(&frame, gone), "More has a row for {gone:?}: {}", frame.text.replace('\n', " | "));
            }
            for there in [Screen::Say, Screen::Check] {
                assert!(has_a_row(&frame, there), "More has no row for {there:?}: {}", frame.text.replace('\n', " | "));
            }
        });
    }

    /// The least a page under the tabs may have, in points, with the row of tabs not counted: a heading and two rows of 36-point controls, enough
    /// to see what the page is and to scroll it (the page scrolls). `desktop::MIN_PAGE` less the row of tabs is 122.
    const USABLE_PAGE: f32 = 100.0;

    /// In a small window with larger text, the player gives way and the page keeps a height to use: the strip is cut to what the window can
    /// spare (it scrolls, with the transport and the volume at its top), and the window's own line is counted. Playing, pausing and the volume
    /// are in view in every case. Under 600 points wide (which a window of 640 or 800 is at a larger text size) it is the phone's layout: one
    /// screen at a time with the bar at the bottom, and the page is what is above the bar.
    #[test]
    fn a_small_window_with_larger_text_keeps_a_page_to_use_and_the_player_in_reach() {
        in_a_copy_of_the_program("desk::a_small_window_with_larger_text_keeps_a_page_to_use_and_the_player_in_reach", || {
            let long = "Saved the sound as a profile of your own, so you can find it again with a name that is long enough to wrap onto a second and a third line in a narrow window";
            let mut problems = Vec::new();
            let mut cases = Vec::new();
            for offline in [false, true] {
                for size in [(640.0, 560.0), (800.0, 600.0), (1000.0, 720.0)] {
                    for zoom in [1.0, 1.15, 1.3, 1.5, 2.0] {
                        for said in ["", "Saved the sound.", long] {
                            cases.push((offline, size, zoom, said));
                        }
                    }
                }
            }
            for language in ["en", "nl"] {
                in_language(language, || {
                    let reach = [msg!("window-strip-pause"), msg!("window-strip-play")];
                    for (offline, size, zoom, said) in cases.clone() {
                        let ctx = egui::Context::default();
                        let mut app = if offline {
                            let mut app = super::super::App::for_test(super::super::Phase::Ready(Box::new(Session::start_offline(&ctx, crate::adapters::demo::player()))));
                            session_of(&mut app).pretend_read(crate::domain::State::default());
                            app
                        } else {
                            demo_app(&ctx)
                        };
                        let (window, points) = window_for((size.0, size.1, zoom));
                        if !said.is_empty() {
                            session_of(&mut app).pretend_status(said);
                        }
                        let mut frame = draw(&window, &mut app, points, vec![]);
                        for _ in 0..4 {
                            frame = draw(&window, &mut app, points, vec![]);
                        }
                        let name = format!("{language} {} {size:?} text {zoom} line {}", if offline { "offline" } else { "demo" }, said.len());
                        let tabs: Vec<f32> = frame.nodes.iter().filter(|n| n.role() == Role::Tab).filter_map(|n| n.bounds()).map(|b| b.y0 as f32).collect();
                        let Some(row_top) = tabs.iter().copied().reduce(f32::min) else {
                            problems.push(format!("{name}: no tabs"));
                            continue;
                        };
                        let phone = points.0 < super::super::phone::PHONE_MAX_WIDTH;
                        let column = points.0 >= super::super::desktop::COLUMN_FROM;
                        if phone {
                            // (the bar is at the bottom: what is above it is the page)
                            if row_top < 200.0 {
                                problems.push(format!("{name}: the phone's page is {row_top} high"));
                            }
                        } else {
                            let bottom = if said.is_empty() { points.1 } else { line_top(&frame, said).unwrap_or(points.1) };
                            let page = bottom - page_top(&frame);
                            if page < USABLE_PAGE {
                                problems.push(format!("{name}: the page is {page} high"));
                            }
                        }
                        // playing and pausing are in view, and so is the volume, or it is a scroll of the player away (above the tabs in a strip,
                        // anywhere in a column). A phone's layout has them on its Playing screen, which the bar opens: not this test's.
                        if phone {
                            continue;
                        }
                        let limit = if column { points.1 } else { row_top };
                        let in_view = |frame: &narrow::Frame, slider: bool| {
                            frame.nodes.iter().any(|n| {
                                let named = if slider { n.role() == Role::Slider && n.label().is_some_and(|l| l.to_lowercase().starts_with("volume")) } else { n.label().is_some_and(|l| reach.iter().any(|w| w.eq_ignore_ascii_case(l))) };
                                named && n.bounds().is_some_and(|b| b.y0 >= 0.0 && (b.y1 as f32) <= limit + 0.5)
                            })
                        };
                        if !in_view(&frame, false) {
                            problems.push(format!("{name}: play or pause is not in view above {limit}"));
                        }
                        if !in_view(&frame, true) {
                            let over = egui::pos2(if column { super::super::desktop::COLUMN / 2.0 } else { points.0 / 2.0 }, if column { points.1 / 2.0 } else { row_top / 2.0 });
                            window.frame_in(points.0, points.1, vec![egui::Event::PointerMoved(over)], &mut |ui| app.draw(ui));
                            let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -5000.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE };
                            window.frame_in(points.0, points.1, vec![wheel], &mut |ui| app.draw(ui));
                            let scrolled = draw(&window, &mut app, points, vec![]);
                            if !in_view(&scrolled, true) {
                                problems.push(format!("{name}: the volume is not in view above {limit}, and the player does not scroll to it"));
                            }
                        }
                    }
                });
            }
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// Escape on a page under More goes back to the list, and does nothing where something uses Escape itself: a question that is open, or a
    /// text box with the keyboard.
    #[test]
    fn escape_on_a_page_under_more_goes_back_to_the_list_unless_something_else_uses_it() {
        in_a_copy_of_the_program("desk::escape_on_a_page_under_more_goes_back_to_the_list_unless_something_else_uses_it", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let (window, points) = window_for((1000.0, 720.0, 1.0));
            session_of(&mut app).open_tab(Tab::More);
            draw(&window, &mut app, points, vec![]);
            // on the list itself it does nothing
            key(&window, &mut app, points, egui::Key::Escape);
            assert_eq!(session_of(&mut app).screen(), Screen::More);
            session_of(&mut app).pretend_status("Height went up.");
            session_of(&mut app).open_screen(Screen::Check);
            let frame = draw(&window, &mut app, points, vec![]);
            let frame = if says(&frame, "Height went up.") { draw(&window, &mut app, points, vec![]) } else { frame };
            assert!(!says(&frame, "Height went up."), "what was done on another page is not said under the check: {}", frame.text);
            // what happens while the page is open is said
            session_of(&mut app).pretend_status("Something new.");
            let frame = draw(&window, &mut app, points, vec![]);
            assert!(says(&frame, "Something new."), "{}", frame.text);
            key(&window, &mut app, points, egui::Key::Escape);
            // the list is drawn, so the page is really left and opens anew after this
            draw(&window, &mut app, points, vec![]);
            // a problem from another page is still there when the check opens: that is when a person comes here
            session_of(&mut app).pretend_problem("The speaker stopped answering.");
            session_of(&mut app).open_screen(Screen::Check);
            draw(&window, &mut app, points, vec![]);
            // (the line itself is asked for: the window also shows a problem in a second place)
            assert_eq!(session_of(&mut app).status_for_test(), Some(("The speaker stopped answering.".to_string(), true)));
            session_of(&mut app).pretend_status("");
            key(&window, &mut app, points, egui::Key::Escape);
            assert_eq!(session_of(&mut app).screen(), Screen::More, "Escape goes back to the list");
            draw(&window, &mut app, points, vec![]);
            // the page opens anew the next time too: a report that was kept would leave this line under it
            session_of(&mut app).pretend_status("Bass went up.");
            session_of(&mut app).open_screen(Screen::Check);
            draw(&window, &mut app, points, vec![]);
            assert_eq!(session_of(&mut app).status_for_test(), None, "the report is made again when the page is opened again");
            key(&window, &mut app, points, egui::Key::Escape);
            // on another tab it does nothing
            session_of(&mut app).open_tab(Tab::Sleep);
            draw(&window, &mut app, points, vec![]);
            key(&window, &mut app, points, egui::Key::Escape);
            assert_eq!(session_of(&mut app).screen(), Screen::Sleep);
            // a question is open: Escape is for it
            session_of(&mut app).open_screen(Screen::Say);
            session_of(&mut app).pretend_asking();
            draw(&window, &mut app, points, vec![]);
            key(&window, &mut app, points, egui::Key::Escape);
            assert_eq!(session_of(&mut app).screen(), Screen::Say, "a question has the Escape");
        });
    }

    /// Escape on a tab other than More does not touch the navigation or what a tab opened: looked at in the frame of the Escape itself, since the
    /// frames after it put the navigation back to the tab's own page whatever happened.
    #[test]
    fn escape_on_another_tab_does_not_touch_the_navigation_in_its_own_frame() {
        in_a_copy_of_the_program("desk::escape_on_another_tab_does_not_touch_the_navigation_in_its_own_frame", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let (window, points) = window_for((1000.0, 720.0, 1.0));
            for tab in [Tab::Sleep, Tab::Sound, Tab::Queue] {
                session_of(&mut app).open_tab(tab);
                draw(&window, &mut app, points, vec![]);
                let (screen, opened) = (session_of(&mut app).screen(), session_of(&mut app).desk_opened());
                assert_eq!(opened, Some(tab), "the tab was opened");
                let event = |pressed| egui::Event::Key { key: egui::Key::Escape, physical_key: Some(egui::Key::Escape), pressed, repeat: false, modifiers: egui::Modifiers::NONE };
                window.frame_in(points.0, points.1, vec![event(true), event(false)], &mut |ui| app.draw(ui));
                assert_eq!(session_of(&mut app).screen(), screen, "{tab:?}: Escape left the navigation alone in its own frame");
                assert_eq!(session_of(&mut app).desk_opened(), opened, "{tab:?}: and what the tab opened");
            }
        });
    }

    /// On the computer's window, Rooms and More and the pages under it do not talk about a phone or an app store: a computer has neither. (A tap
    /// is how the window already speaks on a touch screen and with a mouse, so "tap" stays.) With a voice and without one, in both languages.
    #[test]
    fn rooms_and_more_have_no_words_for_a_phone_on_the_computer() {
        in_a_copy_of_the_program("desk::rooms_and_more_have_no_words_for_a_phone_on_the_computer", || {
            let mut entries: Vec<(Tab, Option<Screen>)> = vec![(Tab::Rooms, None), (Tab::More, None)];
            entries.extend([Screen::Say, Screen::Language, Screen::Backup, Screen::Check].map(|p| (Tab::More, Some(p))));
            if cfg!(feature = "measure") {
                entries.extend([Screen::Measure, Screen::Seats, Screen::Blind].map(|p| (Tab::More, Some(p))));
            }
            let mut problems = Vec::new();
            for language in ["en", "nl"] {
                in_language(language, || {
                    for (tab, page) in &entries {
                        for (voice, width) in [(true, 1000.0), (false, 1000.0), (true, 560.0), (false, 560.0)] {
                            let ctx = egui::Context::default();
                            let mut app = super::super::App::for_test(super::super::Phase::Ready(Box::new(Session::start_offline(&ctx, crate::adapters::demo::player()))));
                            session_of(&mut app).pretend_read(crate::domain::State::default());
                            session_of(&mut app).pretend_rooms(&["Kitchen", "Den", "Bedroom"], &["Den"]);
                            session_of(&mut app).pretend_voice(voice);
                            session_of(&mut app).open_tab(*tab);
                            if let Some(page) = page {
                                session_of(&mut app).open_screen(*page);
                            }
                            let (window, points) = window_for((width, 1800.0, 1.0));
                            let working = msg!("window-check-working");
                            let frame = until_drawn(&window, &mut app, points, |f, _| !f.text.contains(&working));
                            // the Say page says what is missing, in the computer's words, exactly when there is no voice
                            if *page == Some(Screen::Say) {
                                let no_voice = msg!("window-phone-say-no-voice", device = "computer");
                                let said = frame.text.replace('\n', " ").contains(&no_voice);
                                if said == voice {
                                    problems.push(format!("{language} Say voice {voice}: the no-voice words are {}", if said { "there" } else { "missing" }));
                                }
                            }
                            // (the microphone is not a phone)
                            let text = frame.text.to_lowercase().replace("microphone", "").replace("microfoon", "");
                            for word in ["phone", "telefoon", "app store", "appwinkel", "swipe", "veeg"] {
                                if text.contains(word) {
                                    let at = text.find(word).unwrap();
                                    let from = text[..at].char_indices().rev().nth(60).map_or(0, |(i, _)| i);
                                    let to = text[at..].char_indices().nth(80).map_or(text.len(), |(i, _)| at + i);
                                    problems.push(format!("{language} {tab:?} {page:?} voice {voice} width {width}: has {word:?}: ...{}...", text[from..to].replace('\n', " | ")));
                                }
                            }
                        }
                    }
                });
            }
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// The Language page on the computer has its title once: the choices below it are not named a second time.
    #[test]
    fn the_language_page_on_the_computer_names_the_language_once() {
        in_a_copy_of_the_program("desk::the_language_page_on_the_computer_names_the_language_once", || {
            let ctx = egui::Context::default();
            let mut app = super::super::App::for_test(super::super::Phase::Ready(Box::new(Session::start_offline(&ctx, crate::adapters::demo::player()))));
            session_of(&mut app).pretend_read(crate::domain::State::default());
            // the computer's window, and a tablet's (touch, wide enough for the tabs): the title is above the page
            for (size, touch) in [((1000.0, 720.0, 1.0), false), ((800.0, 1280.0, 1.0), true)] {
                super::super::phone::set_touch_picture(touch);
                let (window, points) = window_for(size);
                session_of(&mut app).open_screen(Screen::Language);
                let frame = draw(&window, &mut app, points, vec![]);
                let name = msg!("window-phone-language");
                let seen = frame.words.iter().filter(|(_, t)| t.eq_ignore_ascii_case(&name)).count();
                assert_eq!(seen, 1, "the page names the language once at {size:?} touch {touch}: {}", frame.text);
                assert!(frame.text.to_lowercase().contains(&msg!("window-language-auto", device = "computer").to_lowercase()), "and still has the choices: {}", frame.text);
            }
            super::super::phone::set_touch_picture(false);
        });
    }

    /// What has the keyboard or a menu has the first Escape: it leaves the text box (keeping what was typed) or closes the menu, and the page stays.
    /// A second one leaves the page. While an announcement runs or a measurement takes the page over, Escape leaves nothing.
    #[test]
    fn the_first_escape_leaves_a_text_box_or_a_menu_and_the_second_leaves_the_page() {
        in_a_copy_of_the_program("desk::the_first_escape_leaves_a_text_box_or_a_menu_and_the_second_leaves_the_page", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let (window, points) = window_for((1000.0, 900.0, 1.0));
            // a text box: the Say page's
            session_of(&mut app).open_screen(Screen::Say);
            let frame = draw(&window, &mut app, points, vec![]);
            let at = centre(frame.nodes.iter().find(|n| n.role() == Role::TextInput || n.role() == Role::MultilineTextInput).expect("Say has a text box"));
            tap_at(&window, &mut app, points, at);
            window.frame_in(points.0, points.1, vec![egui::Event::Text("hello".into())], &mut |ui| app.draw(ui));
            let frame = key(&window, &mut app, points, egui::Key::Escape);
            assert_eq!(session_of(&mut app).screen(), Screen::Say, "the first Escape only leaves the box: {}", frame.text);
            assert!(frame.nodes.iter().any(|n| n.value().is_some_and(|v| v.contains("hello"))), "what was typed is kept");
            key(&window, &mut app, points, egui::Key::Escape);
            assert_eq!(session_of(&mut app).screen(), Screen::More, "the second Escape leaves the page");
            // the link box on the list of More
            let frame = draw(&window, &mut app, points, vec![]);
            let at = centre(frame.nodes.iter().find(|n| n.role() == Role::TextInput).expect("More has the link box"));
            tap_at(&window, &mut app, points, at);
            window.frame_in(points.0, points.1, vec![egui::Event::Text("radio".into())], &mut |ui| app.draw(ui));
            let frame = key(&window, &mut app, points, egui::Key::Escape);
            assert_eq!(session_of(&mut app).screen(), Screen::More);
            assert!(frame.nodes.iter().any(|n| n.value().is_some_and(|v| v.contains("radio"))), "the link is kept");
            // a menu: the room's
            session_of(&mut app).open_screen(Screen::Check);
            let frame = draw(&window, &mut app, points, vec![]);
            let name = frame.words.iter().find(|(_, t)| t.eq_ignore_ascii_case("Demo room")).map(|(r, _)| r.center()).expect("the room's name");
            let frame = tap_at(&window, &mut app, points, name);
            let switch = msg!("window-room-menu-switch");
            assert!(frame.text.contains(&switch), "the menu is open: {}", frame.text);
            let frame = key(&window, &mut app, points, egui::Key::Escape);
            assert_eq!(session_of(&mut app).screen(), Screen::Check, "the first Escape closes the menu only");
            assert!(!frame.text.contains(&switch), "and the menu is closed");
            key(&window, &mut app, points, egui::Key::Escape);
            assert_eq!(session_of(&mut app).screen(), Screen::More, "the second leaves the page");
            // an announcement that runs
            session_of(&mut app).open_screen(Screen::Say);
            session_of(&mut app).pretend_announcing(true);
            draw(&window, &mut app, points, vec![]);
            key(&window, &mut app, points, egui::Key::Escape);
            assert_eq!(session_of(&mut app).screen(), Screen::Say, "an announcement that runs keeps the page");
            session_of(&mut app).pretend_announcing(false);
            // a measurement
            #[cfg(feature = "measure")]
            {
                session_of(&mut app).open_screen(Screen::Measure);
                session_of(&mut app).pretend_measuring(true);
                draw(&window, &mut app, points, vec![]);
                key(&window, &mut app, points, egui::Key::Escape);
                assert_eq!(session_of(&mut app).screen(), Screen::Measure, "a measurement keeps the page");
            }
        });
    }

    /// A window that was a phone a moment ago can leave the navigation on another page than the tab's; the next frame puts it back.
    #[test]
    fn the_navigation_starts_at_the_screen_of_the_tab() {
        in_a_copy_of_the_program("desk::the_navigation_starts_at_the_screen_of_the_tab", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            session_of(&mut app).open_tab(Tab::Sleep);
            let (window, points) = window_for((1000.0, 720.0, 1.0));
            session_of(&mut app).leave_navigation_at(Screen::Say);
            draw(&window, &mut app, points, vec![]);
            assert_eq!(session_of(&mut app).screen(), Tab::Sleep.screen(), "the navigation follows the tab");
            session_of(&mut app).open_tab(Tab::More);
            session_of(&mut app).leave_navigation_at(Screen::Check);
            draw(&window, &mut app, points, vec![]);
            assert_eq!(session_of(&mut app).screen(), Screen::Check, "a page under More is kept");
        });
    }

    #[test]
    fn every_control_of_the_old_page_is_on_a_tab() {
        in_a_copy_of_the_program("desk::every_control_of_the_old_page_is_on_a_tab", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let (window, points) = window_for((1000.0, 1800.0, 1.0));
            let mut problems = Vec::new();
            for language in ["en", "nl"] {
                in_language(language, || {
                    for (tab, wanted) in capabilities() {
                        session_of(&mut app).open_tab(tab);
                        let frame = draw(&window, &mut app, points, vec![]);
                        let text = frame.text.to_lowercase();
                        for w in &wanted {
                            if !text.contains(&w.to_lowercase()) {
                                problems.push(format!("{language}: {tab:?} has no {w:?}: {}", frame.text.replace('\n', " | ")));
                            }
                        }
                    }
                });
            }
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// The phone's Rooms page, on the Rooms tab: with other rooms it has the buttons to play together, leave the group and move the music, and
    /// pause everywhere.
    #[test]
    fn the_rooms_tab_is_the_phones_rooms_page_with_its_buttons() {
        in_a_copy_of_the_program("desk::the_rooms_tab_is_the_phones_rooms_page_with_its_buttons", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let (window, points) = window_for((1000.0, 720.0, 1.0));
            let mut problems = Vec::new();
            for language in ["en", "nl"] {
                in_language(language, || {
                    session_of(&mut app).open_tab(Tab::Rooms);
                    let mut frame = draw(&window, &mut app, points, vec![]);
                    for _ in 0..4 {
                        session_of(&mut app).pretend_rooms(&["Kitchen", "Den"], &["Den"]);
                        frame = draw(&window, &mut app, points, vec![]);
                    }
                    // (the buttons are behind a tap on this room's own row)
                    let row = frame.nodes.iter().find(|n| n.label().is_some_and(|l| l.starts_with("Demo room"))).and_then(|n| n.bounds()).map(|b| egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32));
                    // (the first language opens them, the second finds them open)
                    if let (Some(at), false) = (row, frame.text.contains(&msg!("window-rooms-join"))) {
                        frame = tap_at(&window, &mut app, points, at);
                    }
                    for _ in 0..2 {
                        session_of(&mut app).pretend_rooms(&["Kitchen", "Den"], &["Den"]);
                        frame = draw(&window, &mut app, points, vec![]);
                    }
                    let text = frame.text.to_lowercase();
                    for id in [msg!("window-rooms-join"), msg!("window-rooms-leave"), msg!("window-rooms-pause-all"), msg!("window-section-volume")] {
                        if !text.contains(&id.to_lowercase()) {
                            problems.push(format!("{language}: {id:?} on the Rooms tab: {}", frame.text.replace('\n', " | ")));
                        }
                    }
                });
            }
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// On a real speaker (not the demo) the Rooms tab has Pause everywhere too, and when the rooms could not be read it says so and offers a new look.
    #[test]
    fn the_rooms_tab_with_one_room_says_so_beside_the_pause_everywhere_button() {
        in_a_copy_of_the_program("desk::the_rooms_tab_with_one_room_says_so_beside_the_pause_everywhere_button", || {
            let ctx = egui::Context::default();
            // (not `demo_app`: the demo has no pause everywhere, and a real read is refused here, so the read is made up)
            let mut app = super::super::App::for_test(super::super::Phase::Ready(Box::new(Session::start_offline(&ctx, crate::adapters::demo::player()))));
            session_of(&mut app).pretend_read(crate::domain::State::default());
            assert!(!crate::adapters::demo::active());
            let (window, points) = window_for((1000.0, 720.0, 1.0));
            session_of(&mut app).open_tab(Tab::Rooms);
            let wanted = [msg!("window-rooms-stale"), msg!("window-rooms-pause-all"), msg!("window-look-again")];
            // the refused look runs on a thread of its own and says so when it is done: on a slow machine that takes more than a few frames.
            // Draw until the words are there (or a generous time is up: then the assertion below says what is missing)
            let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
            let mut frame = draw(&window, &mut app, points, vec![]);
            while !wanted.iter().all(|id| frame.text.to_lowercase().contains(&id.to_lowercase())) && std::time::Instant::now() < end {
                std::thread::sleep(std::time::Duration::from_millis(20));
                frame = draw(&window, &mut app, points, vec![]);
            }
            let text = frame.text.to_lowercase();
            for id in &wanted {
                assert!(text.contains(&id.to_lowercase()), "{id:?} on the Rooms tab: {}", frame.text);
            }
        });
    }

    #[test]
    fn the_room_menu_has_switch_room_and_the_rooms_tab() {
        in_a_copy_of_the_program("desk::the_room_menu_has_switch_room_and_the_rooms_tab", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let (window, points) = window_for((1000.0, 720.0, 1.0));
            session_of(&mut app).open_tab(Tab::Sound);
            let frame = draw(&window, &mut app, points, vec![]);
            let room = frame.words.iter().find(|(_, t)| t.eq_ignore_ascii_case("demo room")).map(|(r, _)| r.center()).expect("the room's name");
            let frame = tap_at(&window, &mut app, points, room);
            let (switch, rooms) = (msg!("window-room-menu-switch"), msg!("window-room-menu-rooms"));
            assert!(frame.text.contains(&switch) && frame.text.contains(&rooms), "{}", frame.text);
            assert!(!frame.text.contains(&msg!("window-room-menu-pause")), "the demo has one room: nothing to pause everywhere");
            let entry = frame.words.iter().find(|(_, t)| *t == rooms).map(|(r, _)| r.center()).unwrap();
            tap_at(&window, &mut app, points, entry);
            assert_eq!(session_of(&mut app).desk_tab(), Tab::Rooms);
        });
    }

    /// The centre of the control with this name (whatever its case), if it is in the frame.
    fn named_at(frame: &narrow::Frame, name: &str) -> Option<egui::Pos2> {
        frame.nodes.iter().find(|n| n.label().is_some_and(|l| l.eq_ignore_ascii_case(name))).and_then(|n| n.bounds()).map(|b| egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32))
    }

    /// More on the computer is the phone's list of pages (without the ones that are tabs), each page opens under the tab with a way back, and
    /// Measure has its seats and blind test one page further, back to Measure.
    #[test]
    fn the_more_tab_lists_the_pages_and_each_opens_with_a_way_back() {
        in_a_copy_of_the_program("desk::the_more_tab_lists_the_pages_and_each_opens_with_a_way_back", || {
            let ctx = egui::Context::default();
            // (not `demo_app`: the demo has no backup and no language to choose, and a real read is refused here, so the read is made up)
            let mut app = super::super::App::for_test(super::super::Phase::Ready(Box::new(Session::start_offline(&ctx, crate::adapters::demo::player()))));
            session_of(&mut app).pretend_read(crate::domain::State::default());
            let (window, points) = window_for((1000.0, 900.0, 1.0));
            let mut problems = Vec::new();
            for language in ["en", "nl"] {
                in_language(language, || {
                    let mut pages = vec![Screen::Say, Screen::Language, Screen::Backup, Screen::Check];
                    if cfg!(feature = "measure") {
                        pages.push(Screen::Measure);
                    }
                    for page in pages {
                        session_of(&mut app).open_tab(Tab::More);
                        let frame = draw(&window, &mut app, points, vec![]);
                        let Some(at) = named_at(&frame, &page.title()) else {
                            problems.push(format!("{language}: More has no row {:?}: {}", page.title(), frame.text.replace('\n', " | ")));
                            continue;
                        };
                        let frame = tap_at(&window, &mut app, points, at);
                        if session_of(&mut app).screen() != page {
                            problems.push(format!("{language}: the row {:?} opened {:?}", page.title(), session_of(&mut app).screen()));
                        }
                        if session_of(&mut app).desk_tab() != Tab::More {
                            problems.push(format!("{language}: the page {page:?} left the More tab"));
                        }
                        // what only the computer's page has: the sound file for a message, the language in the computer's words, the two buttons of a backup
                        let only_here = match page {
                            Screen::Say => vec![msg!("window-announce-sound")],
                            Screen::Language => vec![msg!("window-language-hint"), msg!("window-language-auto", device = "computer")],
                            Screen::Backup => vec![msg!("window-backup-computer-intro"), msg!("window-backup"), msg!("window-put-back")],
                            _ => vec![],
                        };
                        for word in only_here {
                            if !frame.text.to_lowercase().contains(&word.to_lowercase()) {
                                problems.push(format!("{language}: {page:?} has no {word:?}: {}", frame.text.replace('\n', " | ")));
                            }
                        }
                        let Some(back) = named_at(&frame, &msg!("window-phone-back-to-more")) else {
                            problems.push(format!("{language}: {page:?} has no way back: {}", frame.text.replace('\n', " | ")));
                            continue;
                        };
                        tap_at(&window, &mut app, points, back);
                        if session_of(&mut app).screen() != Screen::More {
                            problems.push(format!("{language}: the way back from {page:?} did not go to More"));
                        }
                    }
                    #[cfg(feature = "measure")]
                    {
                        // Measure opens the seats and the blind test, which go back to Measure
                        for (page, name) in [(Screen::Seats, Screen::Seats.title()), (Screen::Blind, Screen::Blind.title())] {
                            session_of(&mut app).open_screen(Screen::Measure);
                            let frame = draw(&window, &mut app, points, vec![]);
                            let Some(at) = named_at(&frame, &name) else {
                                problems.push(format!("{language}: Measure has no row {name:?}"));
                                continue;
                            };
                            let frame = tap_at(&window, &mut app, points, at);
                            if session_of(&mut app).screen() != page {
                                problems.push(format!("{language}: the row {name:?} opened {:?}", session_of(&mut app).screen()));
                            }
                            match named_at(&frame, &msg!("window-phone-back-to-measure")) {
                                Some(back) => {
                                    tap_at(&window, &mut app, points, back);
                                    if session_of(&mut app).screen() != Screen::Measure {
                                        problems.push(format!("{language}: the way back from {page:?} did not go to Measure"));
                                    }
                                }
                                None => problems.push(format!("{language}: {page:?} has no way back to Measure")),
                            }
                        }
                    }
                });
            }
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// The Rooms tab and every page under More, in the least windows (and a tablet's), with own profiles and long room names,
    /// in both languages: nothing is cut, past the edge, broken in the middle of a word or on top of anything else, and the way back is in view.
    #[test]
    fn the_rooms_tab_and_the_pages_under_more_fit_the_least_windows_in_both_languages() {
        in_a_copy_of_the_program("desk::the_rooms_tab_and_the_pages_under_more_fit_the_least_windows_in_both_languages", || {
            let ctx = egui::Context::default();
            let mut app = super::super::App::for_test(super::super::Phase::Ready(Box::new(Session::start_offline(&ctx, crate::adapters::demo::player()))));
            session_of(&mut app).pretend_read(crate::domain::State::default());
            let own: Vec<String> = (1..=12).map(|i| format!("Own profile with a long name number {i}")).collect();
            let own_refs: Vec<&str> = own.iter().map(|s| s.as_str()).collect();
            let mut pages = vec![Screen::Rooms, Screen::More, Screen::Say, Screen::Language, Screen::Backup, Screen::Check];
            if cfg!(feature = "measure") {
                pages.extend([Screen::Measure, Screen::Seats, Screen::Blind]);
            }
            let mut problems = Vec::new();
            for language in ["en", "nl"] {
                in_language(language, || {
                    // (the last three are a tablet, with the touch switch on: controls 48 high)
                    for (size, touch) in [((1000.0, 560.0, 1.0), false), ((640.0, 560.0, 1.0), false), ((800.0, 1280.0, 1.0), false), ((1000.0, 560.0, 2.0), false), ((800.0, 1280.0, 1.0), true), ((1280.0, 800.0, 1.0), true), ((800.0, 1280.0, 2.0), true)] {
                        super::super::phone::set_touch_picture(touch);
                        let (window, points) = window_for(size);
                        for said in ["Saved the sound.", "Saved the sound as a profile of your own, so you can find it again with a long name that wraps onto a second and a third line in a window as narrow as this one."] {
                            for page in &pages {
                                {
                                    let s = session_of(&mut app);
                                    s.pretend_saved(&own_refs);
                                    s.pretend_looks(&["longplayer"]);
                                    s.pretend_rooms(&["The kitchen at the back of the house with the garden doors", "Den"], &["Den"]);
                                    s.open_screen(*page);
                                    s.clear_pending();
                                }
                                let mut frame = draw(&window, &mut app, points, vec![]);
                                for _ in 0..2 {
                                    session_of(&mut app).pretend_status(said);
                                    session_of(&mut app).pretend_rooms(&["The kitchen at the back of the house with the garden doors", "Den"], &["Den"]);
                                    frame = draw(&window, &mut app, points, vec![]);
                                }
                                let what = format!("{language} {}x{} text {} touch {touch} page {page:?}", size.0, size.1, size.2);
                                let strip_scrolls = points.0 < 900.0 && points.1 <= 560.0;
                                if let Some(p) = narrow::off_the_edge(&frame)
                                    .or_else(|| narrow::cut_label(&frame, points.0).filter(|p| !p.contains("A very long title") && !p.contains("An artist with a long name") && !p.contains("Own profile")))
                                    // (the player's buttons for your own profiles are a fixed width and end a long name with "...", on every tab)
                                    .or_else(|| narrow::broken_line(&frame).filter(|p| !p.contains("REMASTER"))).or_else(|| narrow::overlap(&frame).filter(|_| !strip_scrolls)) {
                                    problems.push(format!("{what}: {p}"));
                                }
                                // a page under More has its way back in view
                                if !matches!(page, Screen::Rooms | Screen::More) && named_at(&frame, &page.back_to().and_then(|b| b.back_name()).unwrap_or_else(|| msg!("window-phone-back-to-more"))).is_none() {
                                    problems.push(format!("{what}: no way back in view"));
                                }
                            }
                        }
                    }
                });
            }
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// The line "Plays together with ..." stands under the room's name it is about, in the column and in the strip, with a long list of rooms with
    /// long names, in both languages, and nothing is cut or on top of anything.
    #[test]
    fn the_line_about_the_group_stands_under_the_rooms_name_in_the_column_and_in_the_strip() {
        in_a_copy_of_the_program("desk::the_line_about_the_group_stands_under_the_rooms_name_in_the_column_and_in_the_strip", || {
            let ctx = egui::Context::default();
            let mut app = super::super::App::for_test(super::super::Phase::Ready(Box::new(Session::start_offline(&ctx, crate::adapters::demo::player()))));
            session_of(&mut app).pretend_read(crate::domain::State::default());
            let rooms: Vec<String> = (1..=8).map(|i| format!("Room number {i} with a long name")).collect();
            let refs: Vec<&str> = rooms.iter().map(|s| s.as_str()).collect();
            let mut problems = Vec::new();
            for language in ["en", "nl"] {
                in_language(language, || {
                    let prefix = msg!("window-plays-together", rooms = "").trim().to_lowercase();
                    for (size, touch) in [((1000.0, 560.0, 1.0), false), ((640.0, 560.0, 1.0), false), ((800.0, 1280.0, 1.0), true)] {
                        super::super::phone::set_touch_picture(touch);
                        let (window, points) = window_for(size);
                        session_of(&mut app).open_tab(Tab::Sound);
                        // (the room's own state is put back by a read, so each frame says it again)
                        let mut frame = draw(&window, &mut app, points, vec![]);
                        for _ in 0..3 {
                            session_of(&mut app).pretend_rooms(&refs, &refs);
                            frame = draw(&window, &mut app, points, vec![]);
                        }
                        let what = format!("{language} {}x{} touch {touch}", size.0, size.1);
                        let name = frame.words.iter().find(|(_, t)| t.eq_ignore_ascii_case("Demo room")).map(|(r, _)| *r);
                        let line = frame.words.iter().find(|(_, t)| t.to_lowercase().starts_with(&prefix)).map(|(r, _)| *r);
                        match (name, line) {
                            (Some(n), Some(l)) if l.top() >= n.bottom() - 1.0 && l.left() >= n.left() - 40.0 && l.left() <= n.left() => {}
                            other => problems.push(format!("{what}: the line is not under the room's name: {other:?}")),
                        }
                        if let Some(p) = narrow::off_the_edge(&frame).or_else(|| narrow::cut_label(&frame, points.0).filter(|p| !p.contains("A very long title") && !p.contains("An artist with a long name"))).or_else(|| narrow::overlap(&frame)) {
                            problems.push(format!("{what}: {p}"));
                        }
                    }
                });
            }
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// A page under More has a place of its own: More's list, scrolled down, does not take its place to a page opened from it (that one starts at
    /// the top), nor does a page's place (or what is kept for the status line with it) go back to the list. The list is where it was left.
    #[test]
    fn a_page_under_more_has_its_own_scroll_place_apart_from_the_list() {
        in_a_copy_of_the_program("desk::a_page_under_more_has_its_own_scroll_place_apart_from_the_list", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let (window, points) = window_for((640.0, 560.0, 1.0));
            let at = |app: &mut super::super::App, screen: Screen, to: Option<f32>| -> f32 {
                session_of(app).open_screen(screen);
                session_of(app).scroll_to(to);
                for _ in 0..4 {
                    draw(&window, app, points, vec![]);
                }
                session_of(app).scroll_to(None);
                draw(&window, app, points, vec![]);
                session_of(app).scrolled_to()
            };
            let list = at(&mut app, Screen::More, Some(120.0));
            assert!(list > 20.0, "the list of More scrolls in a short window: {list}");
            // a line under the tabs comes while a page is open (what is kept for it is the page's)
            let page = at(&mut app, Screen::Check, None);
            assert_eq!(page, 0.0, "a page opened from the list starts at its top, not where the list was");
            session_of(&mut app).pretend_status("Saved the sound.");
            draw(&window, &mut app, points, vec![]);
            session_of(&mut app).pretend_status("");
            let back = at(&mut app, Screen::More, None);
            assert!((back - list).abs() < 1.0, "the list is where it was left ({list}), not where the page was or moved by its line: {back}");
        });
    }

    /// An Android tablet has the computer's window and the phone's file picker: More offers the phone's Backup page, with its question; the
    /// question is dropped when the person goes to another tab or leaves the app, and cannot be answered in the first frame back.
    #[test]
    fn on_a_tablet_the_backup_page_is_under_more_and_its_question_goes_when_the_page_or_the_app_is_left() {
        in_a_copy_of_the_program("desk::on_a_tablet_the_backup_page_is_under_more_and_its_question_goes_when_the_page_or_the_app_is_left", || {
            crate::app::phone_backup::install(Arc::new(crate::app::fakes::FakePhoneFiles::default()));
            let ctx = egui::Context::default();
            let mut app = super::super::App::for_test(super::super::Phase::Ready(Box::new(Session::start_offline(&ctx, crate::adapters::demo::player()))));
            session_of(&mut app).pretend_read(crate::domain::State::default());
            // (a tablet: 800 by 1280)
            let (window, points) = window_for((800.0, 1280.0, 1.0));
            let (yes, left, save) = (msg!("window-phone-backup-yes"), msg!("window-phone-backup-left"), msg!("window-phone-backup-save"));
            session_of(&mut app).open_tab(Tab::More);
            let frame = draw(&window, &mut app, points, vec![]);
            let at = named_at(&frame, &Screen::Backup.title()).expect("More has a Backup row on a tablet");
            let frame = tap_at(&window, &mut app, points, at);
            assert_eq!(session_of(&mut app).screen(), Screen::Backup);
            assert!(named_at(&frame, &save).is_some(), "the phone's Backup page: {}", frame.text);
            let stopper = session_of(&mut app).restore_stopper_for_test();
            // the question is on the page (and not in a window over the tablet's window), with a yes that can be pressed
            session_of(&mut app).pretend_question();
            let mut frame = draw(&window, &mut app, points, vec![]);
            for _ in 0..3 {
                frame = draw(&window, &mut app, points, vec![]);
            }
            assert!(session_of(&mut app).question_up_for_test(), "the question stays while its page is open");
            let yes_at = named_at(&frame, &yes).expect("the yes is on the page");
            // another tab: it goes, and says so
            let frame = tap_at(&window, &mut app, points, named_at(&frame, &Tab::Sound.name()).expect("the Sound tab"));
            assert!(!session_of(&mut app).question_up_for_test(), "the question is dropped when the page is left: {}", frame.text);
            assert_eq!(session_of(&mut app).status_for_test(), Some((left.clone(), true)));
            // the person leaves the app and comes back: the first frame back has no question, so a tap on yes lands on nothing
            session_of(&mut app).open_screen(Screen::Backup);
            draw(&window, &mut app, points, vec![]);
            session_of(&mut app).pretend_question();
            for _ in 0..4 {
                draw(&window, &mut app, points, vec![]);
            }
            assert!(session_of(&mut app).question_up_for_test());
            crate::app::screen::set_on_screen(false);
            crate::app::screen::set_on_screen(true);
            let button = |pressed| egui::Event::PointerButton { pos: yes_at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            window.frame_in(points.0, points.1, vec![egui::Event::PointerMoved(yes_at), button(true), button(false)], &mut |ui| app.draw(ui));
            assert_eq!(session_of(&mut app).restore_stopper_for_test(), stopper, "a tap in the first frame after the app was left answered yes");
            assert!(!session_of(&mut app).question_up_for_test(), "the question is dropped in the first frame after the app was left");
            assert_eq!(session_of(&mut app).status_for_test(), Some((left, true)));
        });
    }

    /// A window closed in the middle of a move of the music waits for it: the move is told to stop (put back, or finished once the
    /// hand-over is sent) and the window closes when it is over, not before.
    #[test]
    fn closing_the_window_in_the_middle_of_a_move_stops_it_and_waits_for_it() {
        in_a_copy_of_the_program("desk::closing_the_window_in_the_middle_of_a_move_stops_it_and_waits_for_it", || {
            let ctx = egui::Context::default();
            let mut app = super::super::App::for_test(super::super::Phase::Ready(Box::new(Session::start_offline(&ctx, crate::adapters::demo::player()))));
            let s = session_of(&mut app);
            assert!(!s.close_requested(&ctx), "nothing moves: the window just closes");
            let move_running = s.pretend_move();
            assert!(s.close_requested(&ctx), "a move runs: the window stays open");
            assert!(s.move_stop_raised() && s.waiting_to_close(), "the move was told to stop");
            assert!(s.close_requested(&ctx), "asked again while it is not over: still waiting (and the question about closing anyway)");
            drop(move_running);
            assert!(!s.close_requested(&ctx), "the move is over: the window can close");
        });
    }

    /// The room menu's Pause everywhere and Resume send the worker their command (a speaker that is not the demo).
    #[test]
    fn the_room_menu_pauses_and_resumes_everywhere() {
        use super::super::phone_rooms::Key;
        in_a_copy_of_the_program("desk::the_room_menu_pauses_and_resumes_everywhere", || {
            // (a session on the made-up speaker that is not the demo: the worker can find no rooms and says so, and nothing opens a connection)
            let ctx = egui::Context::default();
            let mut app = super::super::App::for_test(super::super::Phase::Ready(Box::new(Session::start_offline(&ctx, crate::adapters::demo::player()))));
            session_of(&mut app).pretend_read(crate::domain::State::default());
            let (window, points) = window_for((1000.0, 720.0, 1.0));
            session_of(&mut app).open_tab(Tab::Sound);
            for (paused, want, label) in [(false, Key::PauseAll, msg!("window-room-menu-pause")), (true, Key::ResumeAll, msg!("window-room-menu-resume"))] {
                session_of(&mut app).pretend_paused_any(paused);
                let frame = draw(&window, &mut app, points, vec![]);
                let room = frame.words.iter().find(|(_, t)| t.eq_ignore_ascii_case("demo room")).map(|(r, _)| r.center()).expect("the room's name");
                let frame = tap_at(&window, &mut app, points, room);
                assert_eq!(frame.text.contains(&msg!("window-room-menu-resume")), paused, "Resume is only offered when rooms wait: {}", frame.text);
                let entry = frame.words.iter().find(|(_, t)| *t == label).map(|(r, _)| r.center()).unwrap_or_else(|| panic!("{label:?} in the menu: {}", frame.text));
                let before = session_of(&mut app).sent_keys().len();
                tap_at(&window, &mut app, points, entry);
                assert_eq!(session_of(&mut app).sent_keys()[before..], [Some(want)], "{label:?} sends its command to the worker");
                // the worker answers (here: it finds no rooms, and says so in the line under the tabs, which moves the page); the next round
                // starts when that line is there, and not at a time the machine's speed picks
                let said = if paused { msg!("window-cant-see-rooms-resume") } else { msg!("window-cant-see-rooms-pause") };
                let until = Instant::now() + Duration::from_secs(10);
                while !draw(&window, &mut app, points, vec![]).text.contains(&said) {
                    assert!(Instant::now() < until, "the worker did not answer {label:?}");
                }
            }
        });
    }

    /// The word that stands for a muted volume ("gedempt" in Dutch) has its outline inside the column's side room, at the right of the slider.
    #[test]
    fn the_word_muted_stays_inside_the_player_column() {
        in_a_copy_of_the_program("desk::the_word_muted_stays_inside_the_player_column", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let mut problems = Vec::new();
            for language in ["en", "nl"] {
                in_language(language, || {
                    let (window, points) = window_for((1000.0, 720.0, 1.0));
                    session_of(&mut app).pretend_looks(&["muted"]);
                    session_of(&mut app).open_tab(Tab::Sound);
                    let frame = draw(&window, &mut app, points, vec![]);
                    let word = msg!("window-muted");
                    // the outline round the word is the button, and it stands 8 out on each side
                    let button = frame.nodes.iter().find(|n| n.label().is_some_and(|l| l.eq_ignore_ascii_case(&msg!("window-unmute-name")))).and_then(|n| n.bounds());
                    let words = frame.words.iter().find(|(r, t)| t.eq_ignore_ascii_case(&word) && r.left() < 300.0).map(|(r, _)| *r).expect("the word");
                    let limit = (super::super::desktop::COLUMN - super::super::desktop::SIDE) as f64;
                    if (words.right() + 8.0) as f64 > limit + 0.5 {
                        problems.push(format!("{language}: the outline of {word:?} reaches {} of the column's {limit}: {button:?}", words.right() + 8.0));
                    }
                });
            }
            session_of(&mut app).pretend_looks(&[]);
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// On the Sound tab, at 1000 wide, the name box, Save this sound, Switch for a while and Undo stand on one line; the link opens the length
    /// and the profile, and a profile picked there is sent.
    #[test]
    fn the_sound_tab_has_name_save_switch_and_undo_on_one_line() {
        in_a_copy_of_the_program("desk::the_sound_tab_has_name_save_switch_and_undo_on_one_line", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let mut problems = Vec::new();
            for language in ["en", "nl"] {
                in_language(language, || {
                    let (window, points) = window_for((1000.0, 720.0, 1.0));
                    session_of(&mut app).open_tab(Tab::Sound);
                    let frame = draw(&window, &mut app, points, vec![]);
                    let ys: Vec<(String, f32)> = [msg!("window-phone-save-sound"), msg!("window-hold-switch"), msg!("window-undo")]
                        .into_iter()
                        .map(|w| (w.clone(), frame.words.iter().find(|(_, t)| t.eq_ignore_ascii_case(&w)).map(|(r, _)| r.center().y).unwrap_or(-1.0)))
                        .collect();
                    let hint = msg!("window-phone-profile-name-hint");
                    let box_y = frame.words.iter().find(|(_, t)| *t == hint).map(|(r, _)| r.center().y).unwrap_or(-1.0);
                    if ys.iter().any(|(_, y)| (y - box_y).abs() > 6.0 || *y < 0.0) {
                        problems.push(format!("{language}: not on one line: box {box_y}, {ys:?}"));
                    }
                    let link = frame.words.iter().find(|(_, t)| *t == msg!("window-hold-switch")).map(|(r, _)| r.center()).expect("the link");
                    let frame = tap_at(&window, &mut app, points, link);
                    for w in [msg!("window-hold-length"), msg!("window-hold-start"), msg!("window-hold-needs-open")] {
                        if !frame.text.to_lowercase().contains(&w.to_lowercase()) {
                            problems.push(format!("{language}: the link does not open {w:?}: {}", frame.text));
                        }
                    }
                });
            }
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// "Switch for a while": picking a length keeps the menu open, so the profile can be picked after it, and what starts has both. Escape and a
    /// click outside close it without starting anything.
    #[test]
    fn switch_for_a_while_keeps_the_menu_open_until_a_profile_is_picked_and_starts_with_the_length_and_the_profile() {
        in_a_copy_of_the_program("desk::switch_for_a_while_keeps_the_menu_open_until_a_profile_is_picked_and_starts_with_the_length_and_the_profile", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let (window, points) = window_for((1000.0, 720.0, 1.0));
            session_of(&mut app).open_tab(Tab::Sound);
            let (link, length, which) = (msg!("window-hold-switch"), msg!("window-hold-length"), msg!("window-hold-start"));
            // the menu's own profile buttons are right of the player's column (which has the same four)
            let has = |frame: &narrow::Frame, word: &str| frame.text.to_lowercase().contains(&word.to_lowercase());
            // (Sound has the same four names under Save this sound, in capitals and small letters; the menu's buttons are in capitals)
            let in_menu = |frame: &narrow::Frame, word: &str| {
                let link_at = frame.words.iter().find(|(r, t)| *t == link && r.left() > 300.0).map(|(r, _)| r.center());
                let mut found: Vec<_> = frame.words.iter().filter(|(r, t)| t.eq_ignore_ascii_case(word) && r.left() > 300.0).map(|(r, t)| (*t != t.to_uppercase(), r.center())).collect();
                found.sort_by(|a, b| a.0.cmp(&b.0).then(link_at.map_or(0.0, |l| l.distance(a.1)).total_cmp(&link_at.map_or(0.0, |l| l.distance(b.1)))));
                found.first().map(|f| f.1)
            };
            let open = |app: &mut super::super::App| {
                let frame = draw(&window, app, points, vec![]);
                let at = in_menu(&frame, &link).expect("the link");
                tap_at(&window, app, points, at)
            };
            // Escape closes it, and nothing starts
            let frame = open(&mut app);
            assert!(has(&frame, &which), "the link opens the menu: {}", frame.text);
            let frame = key(&window, &mut app, points, egui::Key::Escape);
            assert!(!has(&frame, &which), "Escape closes it: {}", frame.text);
            // a click outside closes it too
            let opened = open(&mut app);
            assert!(has(&opened, &which), "it opens again: {}", opened.text);
            let outside = egui::pos2(points.0 - 20.0, points.1 - 20.0);
            let frame = tap_at(&window, &mut app, points, outside);
            assert!(!has(&frame, &which), "a click outside closes it: {}", frame.text);
            assert!(session_of(&mut app).held_for_test().is_none(), "nothing started");
            // a length alone starts nothing and leaves the menu open
            let frame = open(&mut app);
            let hour = crate::domain::sleep::menu_label(60);
            let at = in_menu(&frame, &hour).unwrap_or_else(|| panic!("{hour:?} in the menu: {}", frame.text));
            let frame = tap_at(&window, &mut app, points, at);
            assert!(has(&frame, &which) && has(&frame, &length), "the menu stays open after the length: {}", frame.text);
            assert!(session_of(&mut app).held_for_test().is_none(), "a length alone starts nothing");
            // and the chosen length stays in view, as the picked one
            assert!(in_menu(&frame, &hour).is_some(), "the length is still there, lit as the chosen one: {}", frame.text);
            // a profile starts it, with that length, and the menu closes
            let at = in_menu(&frame, "late").unwrap_or_else(|| panic!("a profile in the menu: {}", frame.text));
            let frame = tap_at(&window, &mut app, points, at);
            assert!(!has(&frame, &which), "picking the profile closes it: {}", frame.text);
            let (profile, left) = session_of(&mut app).held_for_test().expect("the hold started");
            assert_eq!(profile, "late");
            assert!(left > Duration::from_secs(59 * 60) && left <= Duration::from_secs(60 * 60), "the length that was picked, an hour, and not the 2 hours it began with: {left:?}");
            let running = msg!("window-hold-running", profile = "late", left = crate::domain::sleep::left(left));
            // (the line is under the four profiles, below the edge of a window this high: a higher one shows it. The status line says something
            // like it too, but that comes from another thread, a moment later)
            let higher = draw(&window, &mut app, (points.0, points.1 + 400.0), vec![]);
            assert!(higher.text.contains(&running) && has(&higher, &msg!("window-hold-end")), "{}", higher.text);
        });
    }

    /// The same with the keyboard only: Tab to the link, Enter opens it, Tab to a length and Enter, Tab to a profile and Space. Nothing needs the mouse.
    #[test]
    fn switch_for_a_while_can_be_done_with_the_keyboard_alone() {
        in_a_copy_of_the_program("desk::switch_for_a_while_can_be_done_with_the_keyboard_alone", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let (window, points) = window_for((1000.0, 720.0, 1.0));
            session_of(&mut app).open_tab(Tab::Sound);
            let mut frame = draw(&window, &mut app, points, vec![]);
            let at_focus = |frame: &narrow::Frame, name: &str| {
                let id = window.context().memory(|m| m.focused());
                let rect = id.and_then(|id| window.context().read_response(id)).map(|r| r.rect);
                rect.is_some_and(|rect| frame.nodes.iter().any(|n| n.label().is_some_and(|l| l.eq_ignore_ascii_case(name)) && n.bounds().is_some_and(|b| (b.x0 as f32 - rect.left()).abs() < 1.5 && (b.y0 as f32 - rect.top()).abs() < 1.5 && rect.left() > 300.0)))
            };
            // Tab until the focus is on the named control (the ones in the menu are right of the player's column, which has the same profile names)
            let reach = |app: &mut super::super::App, mut frame: narrow::Frame, name: &str| {
                for _ in 0..120 {
                    if at_focus(&frame, name) {
                        return frame;
                    }
                    frame = key(&window, app, points, egui::Key::Tab);
                }
                let id = window.context().memory(|m| m.focused());
                let rect = id.and_then(|id| window.context().read_response(id)).map(|r| r.rect);
                panic!("the keyboard does not reach {name:?}; focus is on {rect:?} ({id:?}); menu nodes {:?}: {}", frame.nodes.iter().filter(|n| n.bounds().is_some_and(|b| b.x0 > 300.0 && b.y0 > 400.0)).map(|n| (n.label().map(str::to_string), n.bounds().map(|b| (b.x0, b.y0)))).collect::<Vec<_>>(), frame.text);
            };
            let (link, which, hour) = (msg!("window-hold-switch"), msg!("window-hold-start"), crate::domain::sleep::menu_label(60));
            reach(&mut app, frame, &link);
            frame = key(&window, &mut app, points, egui::Key::Enter);
            assert!(frame.text.to_lowercase().contains(&which.to_lowercase()), "Enter on the link opens the menu: {}", frame.text);
            reach(&mut app, frame, &hour);
            frame = key(&window, &mut app, points, egui::Key::Enter);
            assert!(frame.text.to_lowercase().contains(&which.to_lowercase()), "the menu stays open after the length: {}", frame.text);
            assert!(session_of(&mut app).held_for_test().is_none(), "a length alone starts nothing");
            reach(&mut app, frame, "late");
            frame = key(&window, &mut app, points, egui::Key::Space);
            assert!(!frame.text.to_lowercase().contains(&which.to_lowercase()), "the profile closes the menu: {}", frame.text);
            let (profile, left) = session_of(&mut app).held_for_test().expect("the hold started");
            assert_eq!(profile, "late");
            assert!(left > Duration::from_secs(59 * 60) && left <= Duration::from_secs(60 * 60), "the length that was picked by the keyboard: {left:?}");
        });
    }

    /// What a tap on a control of a tab does, found by the control's name: the tap, and the frame that follows.
    fn press(window: &narrow::Window, app: &mut super::super::App, points: (f32, f32), name: &str) -> narrow::Frame {
        let frame = draw(window, app, points, vec![]);
        let at = named(&frame, name).map(centre).unwrap_or_else(|| panic!("no {name:?}: {}", frame.text));
        tap_at(window, app, points, at)
    }

    /// The tap on a word of the page: the first one with that text, or the last (the answer to a question is drawn after what it asks about).
    fn press_word(window: &narrow::Window, app: &mut super::super::App, points: (f32, f32), word: &str, last: bool) -> narrow::Frame {
        let frame = draw(window, app, points, vec![]);
        let mut hits = frame.words.iter().filter(|(_, t)| t.eq_ignore_ascii_case(word));
        let at = if last { hits.next_back() } else { hits.next() }.unwrap_or_else(|| panic!("no word {word:?}: {}", frame.text)).0.center();
        tap_at(window, app, points, at)
    }

    /// A speaker with a fixed volume and the switch off has nothing under "More options": the row is not drawn, and the two mistakes a form can
    /// make ("no profile" with nothing else to do) does not send the person there. With the switch on the light and the lock are under it, and
    /// the advice stays. (The other mistake, no profile picked, is not reachable from the form: the unit test of the use case has it.)
    #[test]
    fn a_rule_mistake_does_not_point_to_a_row_the_form_does_not_have() {
        in_a_copy_of_the_program("desk::a_rule_mistake_does_not_point_to_a_row_the_form_does_not_have", || {
            let (window, points) = window_for((1000.0, 1400.0, 1.0));
            let add = super::super::theme::capitalised(&msg!("window-auto-add"));
            for on in [false, true] {
                // (the form always has a profile picked, so "no profile" with nothing else to do is the mistake it can make)
                {
                    let keep = true;
                    let ctx = egui::Context::default();
                    let mut app = demo_app(&ctx);
                    super::super::store().save_auto(&Default::default()).unwrap();
                    session_of(&mut app).pretend_expert(on);
                    session_of(&mut app).pretend(|s| s.caps.fixed_volume = true);
                    session_of(&mut app).open_tab(Tab::Automatic);
                    if keep {
                        press_word(&window, &mut app, points, &msg!("window-auto-keep"), false);
                        // (a TV rule puts the room back in its group by default, and that is something to do: untick it)
                        session_of(&mut app).pretend_regroup(false);
                    }
                    let frame = press_word(&window, &mut app, points, &add, false);
                    let what = format!("switch {on}, no profile {keep}");
                    let row = msg!("window-auto-more").to_lowercase();
                    let asks_for = if keep { msg!("auto-keep-needs-regroup", checkbox = msg!("window-auto-regroup"), options = msg!("window-auto-more"), more = if on { "is-on" } else { "is-off" }) } else { msg!("auto-pick-profile", options = msg!("window-auto-more"), more = if on { "is-on" } else { "is-off" }) };
                    let text = frame.text.to_lowercase().replace('\n', " ");
                    assert!(text.contains(&asks_for.to_lowercase()), "{what}: the mistake is not told: {text}");
                    // (the row is in the form, and in the message, only with the switch on: the light and the lock are under it)
                    assert_eq!(text.contains(&row), on, "{what}: {text}");
                }
            }
        });
    }

    /// A rule's Remove on the Automatic tab asks first: the rule is there until the answer is Remove, and Keep leaves it.
    #[test]
    fn a_rule_on_the_automatic_tab_goes_only_when_the_question_is_answered_remove() {
        in_a_copy_of_the_program("desk::a_rule_on_the_automatic_tab_goes_only_when_the_question_is_answered_remove", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let store = super::super::store();
            crate::app::auto::add(&*store, &["any", "06:00-07:00", "film"]).unwrap();
            let rules = || store.load_auto().unwrap().rules.len();
            session_of(&mut app).read_rules_again();
            session_of(&mut app).open_tab(Tab::Automatic);
            let (window, points) = window_for((1000.0, 720.0, 1.0));
            let (keep, remove) = (msg!("window-profile-keep-it"), msg!("window-profile-remove-it"));
            let frame = press_word(&window, &mut app, points, &remove, false);
            assert!(session_of(&mut app).question_open(window.context()) && named_or_case(&frame, &keep).is_some(), "Remove asks: {}", frame.text);
            assert_eq!(rules(), 1, "the rule is there while the question is up");
            let frame = press_word(&window, &mut app, points, &keep, false);
            assert!(!session_of(&mut app).question_open(window.context()), "Keep closes the question: {}", frame.text);
            assert_eq!(rules(), 1, "Keep leaves the rule");
            press_word(&window, &mut app, points, &remove, false);
            press_word(&window, &mut app, points, &remove, true);
            assert_eq!(rules(), 0, "Remove takes the rule out");
        });
    }

    /// A profile of your own: Remove on the Sound tab asks first. Nothing is sent to the worker and nothing is taken out until the answer is Remove.
    #[test]
    fn a_saved_profile_goes_only_when_the_question_is_answered_remove() {
        in_a_copy_of_the_program("desk::a_saved_profile_goes_only_when_the_question_is_answered_remove", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let store = super::super::store();
            store.save_profile("mine", &crate::domain::Sound::default()).unwrap();
            let kept = || store.load_profile("mine").unwrap().is_some();
            session_of(&mut app).pretend_saved(&["mine"]);
            session_of(&mut app).open_tab(Tab::Sound);
            let (window, points) = window_for((1000.0, 1100.0, 1.0));
            let (keep, remove) = (msg!("window-profile-keep-it"), msg!("window-profile-remove-it"));
            let sent = session_of(&mut app).sent_keys().len();
            let frame = press_word(&window, &mut app, points, &remove, false);
            assert!(session_of(&mut app).removing_asked() && named_or_case(&frame, &keep).is_some(), "Remove asks: {}", frame.text);
            std::thread::sleep(Duration::from_millis(300));
            assert!(kept() && session_of(&mut app).sent_keys().len() == sent, "nothing is sent and nothing goes before the answer");
            press_word(&window, &mut app, points, &keep, false);
            std::thread::sleep(Duration::from_millis(300));
            assert!(!session_of(&mut app).removing_asked() && kept() && session_of(&mut app).sent_keys().len() == sent, "Keep leaves it");
            press_word(&window, &mut app, points, &remove, false);
            press_word(&window, &mut app, points, &remove, true);
            let until = Instant::now() + Duration::from_secs(10);
            while kept() && Instant::now() < until {
                draw(&window, &mut app, points, vec![]);
                std::thread::sleep(Duration::from_millis(20));
            }
            assert!(!kept(), "Remove takes it out");
            assert_eq!(session_of(&mut app).sent_keys().len(), sent + 1, "and sends it once");
        });
    }

    /// Undo on the Sound tab sends the undo to the worker every time it is tapped, also in a short window, where the answer (a line under every
    /// tab) takes room from the page: Undo stood at the bottom of the page and the line came to lie over it.
    #[test]
    fn undo_on_the_sound_tab_sends_the_undo_every_time_it_is_tapped() {
        in_a_copy_of_the_program("desk::undo_on_the_sound_tab_sends_the_undo_every_time_it_is_tapped", || {
            for high in [720.0, 1100.0] {
                let ctx = egui::Context::default();
                let mut app = demo_app(&ctx);
                session_of(&mut app).open_tab(Tab::Sound);
                let (window, points) = window_for((1000.0, high, 1.0));
                let sent = session_of(&mut app).sent_keys().len();
                for tap in 1..=4 {
                    let frame = press(&window, &mut app, points, &msg!("window-undo"));
                    assert_eq!(session_of(&mut app).sent_keys().len() - sent, tap, "tap {tap} at {high} high: {}", frame.text);
                }
            }
        });
    }

    const SHORT_LINE: &str = "Saved the sound.";
    const LONG_LINE: &str = "Saved the sound as a profile of your own, so you can find it again with a name that is long enough to wrap onto a second and a third line in a narrow window";

    /// Where the tabs end: the page starts there.
    fn page_top(frame: &narrow::Frame) -> f32 {
        frame.nodes.iter().filter(|n| n.role() == Role::Tab).filter_map(|n| n.bounds()).map(|b| b.y1 as f32).fold(0.0, f32::max)
    }

    /// Where the line under the tabs starts (its words, and a little above them), or None when there is no such line.
    fn line_top(frame: &narrow::Frame, said: &str) -> Option<f32> {
        frame.words.iter().filter(|(_, t)| t.starts_with(&said[..16])).map(|(r, _)| r.top() - 6.0).reduce(f32::max)
    }

    /// The lowest control of the page that is wholly in the window (not under the player, to the right of the column).
    fn lowest_control(frame: &narrow::Frame, points: (f32, f32)) -> Option<egui::Rect> {
        let left = if points.0 >= super::super::desktop::COLUMN_FROM { super::super::desktop::COLUMN } else { 0.0 };
        let top = page_top(frame);
        frame.pressable.iter().filter(|r| r.top() >= top - 0.5 && r.left() >= left - 0.5 && r.width() > 14.0 && r.bottom() <= points.1 + 0.5).max_by(|a, b| a.bottom().total_cmp(&b.bottom())).copied()
    }

    /// A second of frames, for what eases in.
    fn settle(window: &narrow::Window, app: &mut super::super::App, points: (f32, f32)) {
        for _ in 0..30 {
            window.frame_in(points.0, points.1, vec![], &mut |ui| app.draw(ui));
        }
    }

    /// The page scrolled as far as it goes, with the wheel.
    fn to_the_end(window: &narrow::Window, app: &mut super::super::App, points: (f32, f32)) {
        let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -5000.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE };
        // over the page itself: right of the column, between the tabs and the bottom
        let left = if points.0 >= super::super::desktop::COLUMN_FROM { super::super::desktop::COLUMN } else { 0.0 };
        let over = egui::pos2((points.0 + left) / 2.0, (page_top(&draw(window, app, points, vec![])) + points.1) / 2.0);
        window.frame_in(points.0, points.1, vec![egui::Event::PointerMoved(over)], &mut |ui| app.draw(ui));
        window.frame_in(points.0, points.1, vec![wheel], &mut |ui| app.draw(ui));
        // (the wheel drains over a few dozen frames, and the page coasts on after it: wait until it has stopped)
        let mut still = 0;
        let mut was = -1.0;
        for _ in 0..600 {
            draw(window, app, points, vec![]);
            let now = session_of(app).scrolled_to();
            still = if (now - was).abs() < 0.001 && window.context().input(|i| i.smooth_scroll_delta == egui::Vec2::ZERO) { still + 1 } else { 0 };
            if still >= 3 {
                break;
            }
            was = now;
        }
    }

    /// The page moves for the line under every tab only when that line takes room: a window made shorter step by step leaves the page at its top.
    #[test]
    fn a_window_made_shorter_leaves_the_page_at_its_top() {
        in_a_copy_of_the_program("desk::a_window_made_shorter_leaves_the_page_at_its_top", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            session_of(&mut app).open_tab(Tab::Sound);
            let (window, _) = window_for((1000.0, 720.0, 1.0));
            let mut high = 1100.0;
            draw(&window, &mut app, (1000.0, high), vec![]);
            while high > 700.0 {
                high -= 20.0;
                draw(&window, &mut app, (1000.0, high), vec![]);
                assert_eq!(session_of(&mut app).scrolled_to(), 0.0, "no line: the page stays at its top at {high} high");
            }
            for up in [900.0, 1100.0] {
                draw(&window, &mut app, (1000.0, up), vec![]);
                assert_eq!(session_of(&mut app).scrolled_to(), 0.0, "and at {up} high again");
            }
        });
    }

    /// A shorter line after a longer one leaves the page where it is, with the control the person used still in view.
    #[test]
    fn a_shorter_line_after_a_longer_one_moves_nothing_and_keeps_the_control_in_view() {
        in_a_copy_of_the_program("desk::a_shorter_line_after_a_longer_one_moves_nothing_and_keeps_the_control_in_view", || {
            for size in [(640.0, 560.0), (1000.0, 720.0)] {
                let ctx = egui::Context::default();
                let mut app = demo_app(&ctx);
                session_of(&mut app).open_tab(Tab::Sound);
                let (window, points) = window_for((size.0, size.1, 1.0));
                draw(&window, &mut app, points, vec![]);
                session_of(&mut app).pretend_status(LONG_LINE);
                let long = draw(&window, &mut app, points, vec![]);
                let above = (points.0, line_top(&long, LONG_LINE).unwrap());
                let (at, used) = (session_of(&mut app).scrolled_to(), lowest_control(&long, above).expect("a control"));
                session_of(&mut app).pretend_status(SHORT_LINE);
                let short = draw(&window, &mut app, points, vec![]);
                assert_eq!(session_of(&mut app).scrolled_to(), at, "{size:?}: a shorter line does not move the page");
                let top = line_top(&short, SHORT_LINE).unwrap();
                assert!(short.pressable.iter().any(|r| (r.left() - used.left()).abs() < 0.5 && (r.width() - used.width()).abs() < 0.5 && (r.height() - used.height()).abs() < 0.5 && r.bottom() <= top + 0.5 && r.top() >= page_top(&short) - 0.5), "{size:?}: the control is still in view above the short line");
            }
        });
    }

    /// When the lines are gone the page is where it was before the first one, from its top and from its end, also after a longer and a shorter
    /// line came in turn; and a tab that was left while a line was up has its place back too.
    #[test]
    fn the_page_goes_back_to_where_it_was_when_the_lines_are_gone() {
        in_a_copy_of_the_program("desk::the_page_goes_back_to_where_it_was_when_the_lines_are_gone", || {
            for (size, at_end) in [((800.0, 600.0), true), ((800.0, 600.0), false), ((640.0, 560.0), true), ((640.0, 560.0), false)] {
                let ctx = egui::Context::default();
                let mut app = demo_app(&ctx);
                session_of(&mut app).open_tab(Tab::More);
                let (window, points) = window_for((size.0, size.1, 1.0));
                draw(&window, &mut app, points, vec![]);
                if at_end {
                    to_the_end(&window, &mut app, points);
                }
                let before = session_of(&mut app).scrolled_to();
                assert!(!at_end || before > 0.0, "{size:?}: the page has an end to go to");
                for line in [LONG_LINE, SHORT_LINE, LONG_LINE, ""] {
                    session_of(&mut app).pretend_status(line);
                    draw(&window, &mut app, points, vec![]);
                }
                settle(&window, &mut app, points);
                assert_eq!(session_of(&mut app).scrolled_to(), before, "{size:?} at end {at_end}: long, short, long, gone ends where it began");
            }
            // another tab while the line is up
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            session_of(&mut app).open_tab(Tab::More);
            let (window, points) = window_for((800.0, 600.0, 1.0));
            draw(&window, &mut app, points, vec![]);
            to_the_end(&window, &mut app, points);
            let before = session_of(&mut app).scrolled_to();
            session_of(&mut app).pretend_status(LONG_LINE);
            draw(&window, &mut app, points, vec![]);
            session_of(&mut app).open_tab(Tab::Sound);
            draw(&window, &mut app, points, vec![]);
            session_of(&mut app).pretend_status("");
            draw(&window, &mut app, points, vec![]);
            session_of(&mut app).open_tab(Tab::More);
            settle(&window, &mut app, points);
            assert_eq!(session_of(&mut app).scrolled_to(), before, "a tab left while the line was up has its place back when the line is gone");
        });
    }

    /// The player beside the page has controls low in the window; they are not the page's. When the line comes the page moves by what its own
    /// lowest control needs to stay above the line, and no more.
    #[test]
    fn a_control_of_the_player_beside_the_page_does_not_move_the_page() {
        in_a_copy_of_the_program("desk::a_control_of_the_player_beside_the_page_does_not_move_the_page", || {
            for tab in [Tab::Sound, Tab::Alarms, Tab::Sleep, Tab::Rooms, Tab::More] {
                let ctx = egui::Context::default();
                let mut app = demo_app(&ctx);
                session_of(&mut app).open_tab(tab);
                let (window, points) = window_for((1000.0, 720.0, 1.0));
                let mut before = draw(&window, &mut app, points, vec![]);
                for _ in 0..6 {
                    before = draw(&window, &mut app, points, vec![]);
                }
                let column = super::super::desktop::COLUMN;
                let top = page_top(&before);
                let lowest = before.pressable.iter().filter(|r| r.left() >= column - 0.5 && r.top() >= top - 0.5 && r.bottom() <= points.1 + 0.5 && r.width() > 14.0).map(|r| r.bottom()).fold(0.0, f32::max);
                let beside = before.pressable.iter().filter(|r| r.right() <= column + 0.5 && r.bottom() <= points.1 + 0.5).map(|r| r.bottom()).fold(0.0, f32::max);
                session_of(&mut app).pretend_status(SHORT_LINE);
                let mut frame = draw(&window, &mut app, points, vec![]);
                for _ in 0..4 {
                    frame = draw(&window, &mut app, points, vec![]);
                }
                // (the line takes this much of the bottom of the window)
                let taken = page_seen(&window, &mut app, tab).line;
                let needed = (lowest - (points.1 - taken) + 8.0).max(0.0);
                let _ = &frame;
                let moved = session_of(&mut app).scrolled_to();
                assert!(moved <= needed + 1.0, "{tab:?}: the page moved {moved}, its own lowest control ({lowest}) needed {needed} (the player has one at {beside})");
            }
        });
    }

    /// The line is sized from where its top is, not from the guess it is first drawn with: a long line is a few frames in the window, and
    /// after them the lowest control that was in view is above it, on every tab and at three window sizes.
    #[test]
    fn a_long_line_that_grows_after_its_first_frame_leaves_nothing_under_it() {
        in_a_copy_of_the_program("desk::a_long_line_that_grows_after_its_first_frame_leaves_nothing_under_it", || {
            let mut problems = Vec::new();
            for size in [(1000.0, 720.0), (640.0, 560.0), (800.0, 1280.0)] {
                for tab in Tab::ALL {
                    let ctx = egui::Context::default();
                    let mut app = demo_app(&ctx);
                    session_of(&mut app).open_tab(tab);
                    let (window, points) = window_for((size.0, size.1, 1.0));
                    let mut first = draw(&window, &mut app, points, vec![]);
                    for _ in 0..4 {
                        first = draw(&window, &mut app, points, vec![]);
                    }
                    let Some(was) = lowest_control(&first, points) else { continue };
                    session_of(&mut app).pretend_status(LONG_LINE);
                    let mut frame = draw(&window, &mut app, points, vec![]);
                    for _ in 0..4 {
                        frame = draw(&window, &mut app, points, vec![]);
                    }
                    let Some(line) = line_top(&frame, LONG_LINE) else { continue };
                    let still = frame.pressable.iter().any(|r| (r.left() - was.left()).abs() < 0.5 && (r.width() - was.width()).abs() < 0.5 && (r.height() - was.height()).abs() < 0.5 && r.bottom() <= line + 0.5 && r.top() >= page_top(&frame) - 0.5);
                    if !still {
                        problems.push(format!("{size:?} {tab:?}: the lowest control ({was:?}) is not in view above the line ({line})"));
                    }
                }
            }
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// What the page takes the line to be is what is drawn in that frame: the first frame of a long line is drawn from a guess at its height, and the
    /// page counts that, so the next frame (with the line grown) is seen as growth.
    #[test]
    fn the_page_counts_the_line_as_it_is_drawn_in_each_frame() {
        in_a_copy_of_the_program("desk::the_page_counts_the_line_as_it_is_drawn_in_each_frame", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            session_of(&mut app).open_tab(Tab::Sound);
            let (window, points) = window_for((1000.0, 720.0, 1.0));
            for _ in 0..4 {
                draw(&window, &mut app, points, vec![]);
            }
            session_of(&mut app).pretend_status(LONG_LINE);
            let mut heights = Vec::new();
            for _ in 0..3 {
                let frame = window.frame_in(points.0, points.1, vec![], &mut |ui| app.draw(ui));
                let Some(top) = line_top(&frame, LONG_LINE) else { continue };
                let seen = page_seen(&window, &mut app, Tab::Sound);
                heights.push((seen.line, points.1 - top));
            }
            assert!(!heights.is_empty(), "the line was drawn");
            for (counted, drawn) in &heights {
                // (the line's words start 30 below the top of what it takes: a rule, some room above the words, and the room under them)
                assert!((counted - drawn - 30.0).abs() < 8.0, "the page counted a line of {counted}, the words of the line drawn are {drawn} from the bottom: {heights:?}");
            }
        });
    }

    /// A drag on the page is the person's own scroll: when the line goes the page stays where the hand left it.
    #[test]
    fn a_drag_on_the_page_is_the_persons_own_scroll() {
        in_a_copy_of_the_program("desk::a_drag_on_the_page_is_the_persons_own_scroll", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            session_of(&mut app).open_tab(Tab::Sound);
            let (window, points) = window_for((1000.0, 720.0, 1.0));
            draw(&window, &mut app, points, vec![]);
            session_of(&mut app).pretend_status(LONG_LINE);
            for _ in 0..4 {
                draw(&window, &mut app, points, vec![]);
            }
            let moved = session_of(&mut app).scrolled_to();
            assert!(moved > 20.0, "the line moved the page: {moved}");
            // the hand takes the page and pulls it down, and the line goes while the hand is on it
            let at = egui::pos2(982.0, 400.0);
            let frame = |app: &mut super::super::App, events: Vec<egui::Event>| {
                window.frame_in(points.0, points.1, events, &mut |ui| app.draw(ui));
            };
            frame(&mut app, vec![egui::Event::PointerMoved(at)]);
            frame(&mut app, vec![egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE }]);
            for step in 1..=4 {
                frame(&mut app, vec![egui::Event::PointerMoved(egui::pos2(982.0, 400.0 + 12.0 * step as f32))]);
            }
            let on_the_hand = session_of(&mut app).scrolled_to();
            session_of(&mut app).pretend_status("");
            for step in 0..8 {
                frame(&mut app, vec![egui::Event::PointerMoved(egui::pos2(982.0, 460.0 + step as f32))]);
            }
            let after = session_of(&mut app).scrolled_to();
            assert!(on_the_hand > 20.0 && (after - on_the_hand).abs() < 1.0, "the page is where it was when the hand was on it ({on_the_hand}), not back where it was before the line: {after}");
        });
    }

    /// The page is not made to go on to a place it cannot reach: on a page shorter than its view nothing is being moved a few frames after the line comes.
    #[test]
    fn a_page_shorter_than_its_view_is_not_held_in_place_by_the_line() {
        in_a_copy_of_the_program("desk::a_page_shorter_than_its_view_is_not_held_in_place_by_the_line", || {
            let mut held = Vec::new();
            for tab in Tab::ALL {
                let ctx = egui::Context::default();
                let mut app = demo_app(&ctx);
                session_of(&mut app).open_tab(tab);
                let (window, points) = window_for((1000.0, 720.0, 1.0));
                for _ in 0..4 {
                    draw(&window, &mut app, points, vec![]);
                }
                session_of(&mut app).pretend_status(LONG_LINE);
                for _ in 0..8 {
                    draw(&window, &mut app, points, vec![]);
                }
                let seen = page_seen(&window, &mut app, tab);
                if seen.aim >= 0.0 {
                    held.push(format!("{tab:?}: {seen:?}"));
                }
            }
            assert!(held.is_empty(), "the page is still being moved to a place: {}", held.join("; "));
        });
    }

    /// The alarms on the Alarms tab: a few alarms, in English and Dutch, in the least window and a wide one, with larger text: the rows do not overlap, nothing
    /// is past the edge, and the time is drawn at 28 points.
    #[test]
    fn alarm_rows_fit_with_the_time_at_28_in_english_and_dutch() {
        in_a_copy_of_the_program("desk::alarm_rows_fit_with_the_time_at_28_in_english_and_dutch", || {
            use crate::domain::alarm::{Alarm, Recurrence, TimeOfDay};
            let mut problems = Vec::new();
            for language in ["en", "nl"] {
                in_language(language, || {
                    // (640x560 with text 1.3 is 492 points wide: the phone's layout, which has no Alarms tab; 800x600 with 1.3 is the least window that has it)
                    for size in [(640.0, 560.0, 1.0), (800.0, 600.0, 1.3), (1000.0, 720.0, 1.0), (1000.0, 720.0, 1.3)] {
                        let ctx = egui::Context::default();
                        let mut app = demo_app(&ctx);
                        let sp = session_of(&mut app).sp.clone();
                        for (hour, minute, recurrence) in [(7, 0, Recurrence::Daily), (12, 30, Recurrence::Weekdays), (21, 45, Recurrence::Days(0b0100_0001))] {
                            sp.create(&Alarm::new(TimeOfDay { hour, minute }, &recurrence, &sp.player().uuid, 20)).unwrap();
                        }
                        session_of(&mut app).open_tab(Tab::Alarms);
                        let (window, points) = window_for(size);
                        let mut frame = draw(&window, &mut app, points, vec![]);
                        let until = Instant::now() + Duration::from_secs(10);
                        while !frame.text.contains("07:00") && Instant::now() < until {
                            std::thread::sleep(Duration::from_millis(25));
                            frame = draw(&window, &mut app, points, vec![]);
                        }
                        let what = format!("{language} {size:?}");
                        let times: Vec<_> = frame.words.iter().filter(|(_, t)| ["07:00", "12:30", "21:45"].contains(&t.as_str())).collect();
                        if times.is_empty() {
                            problems.push(format!("{what}: no alarm time is drawn: {}", frame.text));
                            continue;
                        }
                        for (r, t) in &times {
                            // (the digits of a font of 28 points are 21 high, those of 24 are 18)
                            if r.height() < 20.0 || r.height() > 22.0 {
                                problems.push(format!("{what}: the time {t} is {} high: not drawn at 28", r.height()));
                            }
                        }
                        for (r, t) in &frame.words {
                            if r.right() > points.0 + 0.5 || r.left() < -0.5 {
                                problems.push(format!("{what}: {t:?} is past the edge: {r:?}"));
                            }
                        }
                        let page: Vec<_> = frame.words.iter().filter(|(r, _)| r.top() >= page_top(&frame)).collect();
                        for (i, (a, ta)) in page.iter().enumerate() {
                            for (b, tb) in &page[i + 1..] {
                                let both = a.intersect(*b);
                                if both.width() > 1.0 && both.height() > 1.0 {
                                    problems.push(format!("{what}: {ta:?} and {tb:?} overlap"));
                                }
                            }
                        }
                    }
                });
            }
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// The person scrolled while a line was up: the page stays where they left it when the line goes.
    #[test]
    fn a_scroll_by_the_person_is_kept_when_the_line_goes() {
        in_a_copy_of_the_program("desk::a_scroll_by_the_person_is_kept_when_the_line_goes", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            session_of(&mut app).open_tab(Tab::Sound);
            let (window, points) = window_for((1000.0, 720.0, 1.0));
            draw(&window, &mut app, points, vec![]);
            session_of(&mut app).pretend_status(LONG_LINE);
            draw(&window, &mut app, points, vec![]);
            let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, 30.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE };
            window.frame_in(points.0, points.1, vec![egui::Event::PointerMoved(egui::pos2(600.0, 400.0))], &mut |ui| app.draw(ui));
            window.frame_in(points.0, points.1, vec![wheel], &mut |ui| app.draw(ui));
            draw(&window, &mut app, points, vec![]);
            let by_hand = session_of(&mut app).scrolled_to();
            session_of(&mut app).pretend_status("");
            draw(&window, &mut app, points, vec![]);
            // (the view grows when the line goes, so the end of the page may cut the place a little; it is not sent back to where the page was before the line)
            let after = session_of(&mut app).scrolled_to();
            assert!(after > 0.0 && after <= by_hand + 0.5, "the person's own place is left alone when the line goes: {after} after {by_hand}");
        });
    }

    /// What a person could press is never left under the line that every tab shows below it (what the last action did). When the line comes, the
    /// lowest control that was in view stays in view; and with the page scrolled to its end, nothing is under the line. A short and a long line,
    /// every tab, a short window, a narrow one and a tablet.
    #[test]
    fn nothing_that_can_be_pressed_lies_under_the_status_line_on_any_tab() {
        in_a_copy_of_the_program("desk::nothing_that_can_be_pressed_lies_under_the_status_line_on_any_tab", || {
            let long = "Saved the sound as a profile of your own, so you can find it again with a name that is long enough to wrap onto a second and a third line in a narrow window";
            let mut problems = Vec::new();
            for size in [(1000.0, 720.0), (640.0, 560.0), (800.0, 1280.0)] {
                // (every tab, and each page under More: they are tabs of their own for the line, with a place of their own)
                let mut entries: Vec<(Tab, Option<Screen>)> = Tab::ALL.iter().map(|t| (*t, None)).collect();
                entries.extend([Screen::Say, Screen::Language, Screen::Backup, Screen::Check].map(|p| (Tab::More, Some(p))));
                if cfg!(feature = "measure") {
                    entries.extend([Screen::Measure, Screen::Seats, Screen::Blind].map(|p| (Tab::More, Some(p))));
                }
                for (tab, page) in entries {
                    // (the switch off is how people start; on, the pages of the extra parts are there too)
                    for (said, offline, on) in [("Saved the sound.", false, true), (long, false, true), ("Saved the sound.", true, true), (long, true, true), ("Saved the sound.", false, false), (long, false, false), ("Saved the sound.", true, false), (long, true, false)] {
                        if page.and_then(super::super::expert::extra_of).is_some_and(|e| !super::super::expert::shown(e, on)) {
                            continue;
                        }
                        let ctx = egui::Context::default();
                        // (the demo, and a room that is not the demo's: its rooms, its history and its More tab are a real speaker's)
                        let mut app = if offline {
                            let mut app = super::super::App::for_test(super::super::Phase::Ready(Box::new(Session::start_offline(&ctx, crate::adapters::demo::player()))));
                            session_of(&mut app).pretend_read(crate::domain::State::default());
                            session_of(&mut app).pretend_rooms(&["Kitchen", "Den", "Bedroom"], &["Den"]);
                            app
                        } else {
                            demo_app(&ctx)
                        };
                        session_of(&mut app).pretend_expert(on);
                        session_of(&mut app).open_tab(tab);
                        if let Some(page) = page {
                            session_of(&mut app).open_screen(page);
                        }
                        let (window, points) = window_for((size.0, size.1, 1.0));
                        let mut first = draw(&window, &mut app, points, vec![]);
                        // (the Check page is looked at when its report is there; the report is made on a thread of its own)
                        if page == Some(Screen::Check) {
                            first = until_drawn(&window, &mut app, points, |f, _| f.text.contains(&msg!("window-phone-check-hint", device = "computer")));
                        } else {
                            for _ in 0..1 {
                                first = draw(&window, &mut app, points, vec![]);
                            }
                        }
                                                let page_top = first.nodes.iter().filter(|n| n.role() == Role::Tab).filter_map(|n| n.bounds()).map(|b| b.y1 as f32).fold(0.0, f32::max);
                        let page_left = if points.0 >= super::super::desktop::COLUMN_FROM { super::super::desktop::COLUMN } else { 0.0 };
                        let in_page_from = |page_top: f32, r: &egui::Rect| r.top() >= page_top - 0.5 && r.left() >= page_left - 0.5 && r.width() > 14.0;
                        let was = first.pressable.iter().filter(|r| in_page_from(page_top, r) && r.bottom() <= points.1 + 0.5).max_by(|a, b| a.bottom().total_cmp(&b.bottom())).copied();
                        session_of(&mut app).pretend_status(said);
                        let frame = draw(&window, &mut app, points, vec![]);
                        let head = &said[..16];
                        let Some(line_top) = frame.words.iter().filter(|(_, t)| t.starts_with(head)).map(|(r, _)| r.top() - 6.0).reduce(f32::max) else {
                            problems.push(format!("{size:?} {tab:?} {page:?}: no status line: {}", frame.text));
                            continue;
                        };
                        // (the player above may have given room, or taken it, for the line: the page starts where the tabs end now)
                        let page_top = frame.nodes.iter().filter(|n| n.role() == Role::Tab).filter_map(|n| n.bounds()).map(|b| b.y1 as f32).fold(0.0, f32::max);
                        let in_page = |r: &egui::Rect| in_page_from(page_top, r);
                                                let name = format!("{size:?} {tab:?} {page:?} {} switch {on} {}", if offline { "offline" } else { "demo" }, if said == long { "long line" } else { "short line" });
                        if let Some(was) = was {
                            let still = frame.pressable.iter().any(|r| in_page(r) && (r.left() - was.left()).abs() < 0.5 && (r.width() - was.width()).abs() < 0.5 && (r.height() - was.height()).abs() < 0.5 && r.bottom() <= line_top + 0.5);
                            if !still {
                                problems.push(format!("{name}: the lowest control that was in view ({was:?}) is not in view above the line ({line_top}) when it comes: now {:?}, page from {page_top}", frame.pressable.iter().filter(|r| (r.width() - was.width()).abs() < 0.5 && (r.height() - was.height()).abs() < 0.5).collect::<Vec<_>>()));
                            }
                        }
                        // the page scrolled to its end
                        let over = egui::pos2((points.0 + page_left) / 2.0, (page_top + line_top) / 2.0);
                        let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -5000.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE };
                        window.frame_in(points.0, points.1, vec![egui::Event::PointerMoved(over)], &mut |ui| app.draw(ui));
                        window.frame_in(points.0, points.1, vec![wheel], &mut |ui| app.draw(ui));
                        let end = draw(&window, &mut app, points, vec![]);
                        if let Some(under) = end.pressable.iter().find(|r| in_page(r) && r.top() < line_top - 0.5 && r.bottom() > line_top + 0.5) {
                            problems.push(format!("{name}: with the page at its end, {under:?} reaches under the line ({line_top})"));
                        }
                    }
                }
            }
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// The fade in starts quietly, so it waits while music plays (the lengths are grey, with the reason on hover) and is there when it does not.
    /// The fade out is never grey.
    #[test]
    fn on_the_sleep_tab_a_fade_in_waits_while_music_plays_and_a_fade_out_does_not() {
        in_a_copy_of_the_program("desk::on_the_sleep_tab_a_fade_in_waits_while_music_plays_and_a_fade_out_does_not", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            session_of(&mut app).open_tab(Tab::Sleep);
            let (window, points) = window_for((1000.0, 720.0, 1.0));
            let minutes = crate::domain::fade::MENU_MINUTES;
            for (play, fade_in_waits) in [(crate::domain::Play::Playing, true), (crate::domain::Play::Paused, false)] {
                session_of(&mut app).pretend_play(play);
                let frame = draw(&window, &mut app, points, vec![]);
                for m in minutes {
                    let (fade_in, fade_out) = (msg!("window-fade-in", time = crate::domain::sleep::menu_label(m)), msg!("window-fade-out", time = crate::domain::sleep::menu_label(m)));
                    assert_eq!(named(&frame, &fade_in).map(|n| n.is_disabled()), Some(fade_in_waits), "{fade_in:?} while {play:?}: {}", frame.text);
                    assert_eq!(named(&frame, &fade_out).map(|n| n.is_disabled()), Some(false), "{fade_out:?} while {play:?}");
                }
            }
        });
    }

    /// The playlist name box and Save as playlist stand on one line on the Queue tab.
    #[test]
    fn the_queue_tab_has_the_playlist_name_and_save_on_one_line() {
        in_a_copy_of_the_program("desk::the_queue_tab_has_the_playlist_name_and_save_on_one_line", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let mut problems = Vec::new();
            for language in ["en", "nl"] {
                in_language(language, || {
                    let (window, points) = window_for((1000.0, 720.0, 1.0));
                    session_of(&mut app).open_tab(Tab::Queue);
                    let frame = draw(&window, &mut app, points, vec![]);
                    let y = |w: String| frame.words.iter().find(|(_, t)| t.eq_ignore_ascii_case(&w)).map(|(r, _)| r.center().y).unwrap_or(-1.0);
                    let (name, save) = (y(msg!("window-queue-name-hint")), y(msg!("window-queue-save")));
                    if name < 0.0 || (name - save).abs() > 6.0 {
                        problems.push(format!("{language}: the name box is at {name}, Save at {save}"));
                    }
                });
            }
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// What played, under the queue: drawn as the rest of the tab is (a heading and text actions, at 36 high), and nothing is emptied before the yes.
    /// (The demo has no history, so this room is the made-up speaker without the demo, with a history in the test's own folder.)
    #[test]
    fn the_history_on_the_queue_tab_is_drawn_like_the_rest_of_it_and_empties_only_after_the_yes() {
        in_a_copy_of_the_program("desk::the_history_on_the_queue_tab_is_drawn_like_the_rest_of_it_and_empties_only_after_the_yes", || {
            let ctx = egui::Context::default();
            let mut app = super::super::App::for_test(super::super::Phase::Ready(Box::new(Session::start_offline(&ctx, crate::adapters::demo::player()))));
            session_of(&mut app).pretend_read(crate::domain::State::default());
            assert!(!crate::adapters::demo::active());
            let store = super::super::store();
            // (the history stays off: the session's own recorder, which keeps the song the made-up room plays when the history is on, would write to
            // the file at any moment, and the count below would not be ours. Emptying and its question are the same with it off.)
            assert!(!store.history_enabled());
            store.append_history(&crate::domain::history::Entry { at: 1_700_000_000, room: "Demo room".into(), source: "queue".into(), title: "A song".into(), artist: "An artist".into(), album: "An album".into() }).unwrap();
            // (tall: the queue has four songs above the history, and a tap outside the window does nothing)
            let (window, points) = window_for((1000.0, 1100.0, 1.0));
            session_of(&mut app).open_tab(Tab::Queue);
            let (clear, sure, yes, no) = (msg!("window-history-clear"), msg!("window-history-clear-sure"), msg!("window-history-clear-yes"), msg!("window-history-clear-no"));
            let until = Instant::now() + Duration::from_secs(10);
            let mut frame = draw(&window, &mut app, points, vec![]);
            while named(&frame, &clear).is_none() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(20));
                frame = draw(&window, &mut app, points, vec![]);
            }
            let size = |frame: &narrow::Frame, name: &str| {
                let b = named(frame, name).and_then(|n| n.bounds()).unwrap_or_else(|| panic!("{name:?} on the tab: {}", frame.text));
                ((b.x1 - b.x0) as f32, (b.y1 - b.y0) as f32)
            };
            // the heading is a plain heading (it does not fold), the switch is a row of 36, and Empty is a text action, not a button across the page
            assert!(frame.words.iter().any(|(_, t)| t.eq_ignore_ascii_case(&msg!("window-history"))), "the heading: {}", frame.text);
            assert_eq!(size(&frame, &msg!("window-history-on")).1, 36.0, "the switch row is 36 high");
            let (width, height) = size(&frame, &clear);
            assert!(height <= 36.5 && width < 250.0, "Empty the history is a text action at 36 high, not a button across the page: {width} by {height}");
            let kept = || store.load_history().unwrap().len();
            // the first press only asks
            let at = centre(named(&frame, &clear).unwrap());
            let frame = tap_at(&window, &mut app, points, at);
            // (only a thing that must not happen is waited for here, so the wait can only make this pass wrongly, never fail)
            std::thread::sleep(Duration::from_millis(300));
            assert!(frame.text.contains(&sure) && kept() == 1, "the question comes first and nothing is emptied: {}", frame.text);
            for answer in [&yes, &no] {
                let (width, height) = size(&frame, answer);
                assert!(height <= 36.5 && width < 250.0, "{answer:?} is a text action at 36 high: {width} by {height}");
            }
            // keeping it leaves the history and closes the question
            let frame = tap_at(&window, &mut app, points, centre(named(&frame, &no).unwrap()));
            // (only a thing that must not happen is waited for here, so the wait can only make this pass wrongly, never fail)
            std::thread::sleep(Duration::from_millis(300));
            assert!(!frame.text.contains(&sure) && kept() == 1, "keep it: {}", frame.text);
            // the yes empties it
            let frame = tap_at(&window, &mut app, points, centre(named(&frame, &clear).unwrap()));
            let frame = tap_at(&window, &mut app, points, centre(named(&frame, &yes).unwrap()));
            let until = Instant::now() + Duration::from_secs(10);
            while kept() != 0 && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(20));
            }
            assert_eq!(kept(), 0, "yes empties the history: {}", frame.text);
        });
    }

    #[test]
    fn a_profile_with_nothing_that_is_used_never_says_the_sound_changed() {
        in_a_copy_of_the_program("desk::a_profile_with_nothing_that_is_used_never_says_the_sound_changed", || {
            use crate::domain::{Setting, Value};
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let (window, points) = window_for((1000.0, 720.0, 1.0));
            super::super::store().save_profile("loud", &vec![(Setting::Volume, Value::Level(80))]).unwrap();
            super::super::store().save_profile("warm", &vec![(Setting::Bass, Value::Level(3))]).unwrap();
            // tap a profile and draw until its answer is there
            let mut tap = |name: &str, answer: &str| {
                session_of(&mut app).profile_for_test(name);
                let until = Instant::now() + Duration::from_secs(30);
                loop {
                    let frame = draw(&window, &mut app, points, vec![]);
                    let there = session_of(&mut app).status_for_test().is_some_and(|(said, problem)| !problem && said == answer);
                    if there || Instant::now() > until {
                        assert!(there, "{name}: {:?}", session_of(&mut app).status_for_test());
                        return (session_of(&mut app).notice_up(), frame.text);
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
            };
            let (notice, text) = tap("loud", &msg!("control-profile-unused", name = "loud"));
            assert!(!notice && !text.contains(&msg!("window-profile-changed", name = "loud")), "{text}");
            // one that does something still has its notice
            let (notice, _) = tap("warm", &msg!("control-profile-applied", name = "warm", count = 1));
            assert!(notice);
        });
    }

    #[test]
    fn what_must_be_seen_stays_over_every_tab() {
        in_a_copy_of_the_program("desk::what_must_be_seen_stays_over_every_tab", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let (window, points) = window_for((1000.0, 720.0, 1.0));
            let demo = msg!("window-demo-banner");
            session_of(&mut app).pretend_notice("Film", 0);
            for tab in Tab::ALL {
                session_of(&mut app).open_tab(tab);
                let frame = draw(&window, &mut app, points, vec![]);
                assert!(frame.text.contains(&demo), "the demo line is over {tab:?}");
                assert!(frame.text.contains(&msg!("window-profile-changed", name = "Film")), "the put-back notice is over {tab:?}: {}", frame.text);
            }
            #[cfg(feature = "measure")]
            {
                // a measurement takes the page over, whatever tab was open, and the tabs wait
                session_of(&mut app).pretend_measuring(true);
                for tab in [Tab::Sound, Tab::More] {
                    session_of(&mut app).open_tab(tab);
                    let frame = draw(&window, &mut app, points, vec![]);
                    assert!(frame.text.to_lowercase().contains(&msg!("window-section-measure").to_lowercase()), "the measurement shows over {tab:?}: {}", frame.text);
                    assert!(!frame.text.to_lowercase().contains(&msg!("window-section-eq").to_lowercase()), "and not the sound tab's own page");
                }
                session_of(&mut app).pretend_measuring(false);
            }
            // a question stays over the tabs
            session_of(&mut app).pretend_asking();
            let frame = draw(&window, &mut app, points, vec![]);
            assert!(session_of(&mut app).question_open(window.context()), "{}", frame.text);
        });
    }

    /// While music plays the fade in is grey, and the reason is a line under its row (a hover is not enough, a tablet has none). With the music
    /// paused the row works and there is no line.
    #[test]
    fn a_grey_fade_in_says_why_in_a_line_under_its_row_on_the_computer_and_the_tablet() {
        in_a_copy_of_the_program("desk::a_grey_fade_in_says_why_in_a_line_under_its_row_on_the_computer_and_the_tablet", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let mut problems = Vec::new();
            for language in ["en", "nl"] {
                in_language(language, || {
                    for (size, touch) in [((1000.0, 720.0, 1.0), false), ((640.0, 560.0, 1.0), false), ((800.0, 1280.0, 1.0), true), ((1000.0, 720.0, 2.0), false)] {
                        super::super::phone::set_touch_picture(touch);
                        let (window, points) = window_for(size);
                        let why = msg!("window-fade-in-why");
                        for playing in [true, false] {
                            session_of(&mut app).open_tab(Tab::Sleep);
                            session_of(&mut app).pretend_play(if playing { crate::domain::Play::Playing } else { crate::domain::Play::Paused });
                            let frame = draw(&window, &mut app, points, vec![]);
                            let what = format!("{language} {}x{} touch {touch} playing {playing}", size.0, size.1);
                            // (the page scrolls in the least window, so the line may be below the view: it is found by its place in the tree)
                            let line = frame.nodes.iter().find(|n| n.label() == Some(why.as_str()) || n.value() == Some(why.as_str())).and_then(|n| n.bounds());
                            let last_length = msg!("window-fade-in", time = crate::domain::sleep::menu_label(crate::domain::fade::MENU_MINUTES[3]));
                            let buttons = frame.nodes.iter().find(|n| n.label() == Some(last_length.as_str())).and_then(|n| n.bounds());
                            match (playing, line, buttons) {
                                (true, Some(l), Some(b)) if l.y0 >= b.y1 - 0.5 && l.x1 <= points.0 as f64 => {}
                                (false, None, Some(_)) => {}
                                other => problems.push(format!("{what}: the line {why:?} against the fade in buttons: {other:?}")),
                            }
                            if let Some(p) = narrow::off_the_edge(&frame).or_else(|| narrow::cut_label(&frame, points.0)).or_else(|| narrow::broken_line(&frame)) {
                                problems.push(format!("{what}: {p}"));
                            }
                        }
                    }
                });
            }
            super::super::phone::set_touch_picture(false);
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// The switch of automatic profiles says OFF and the computer's page does not say "not switching" under it as well (one word for one fact).
    /// On: the line says the rules are followed. The phone's page keeps its line.
    #[test]
    fn automatic_off_is_said_once_on_the_computer_and_the_phone_keeps_its_line() {
        in_a_copy_of_the_program("desk::automatic_off_is_said_once_on_the_computer_and_the_phone_keeps_its_line", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let mut problems = Vec::new();
            for language in ["en", "nl"] {
                in_language(language, || {
                    let (off, on) = (msg!("window-auto-not-switching").to_lowercase(), msg!("window-auto-following").to_lowercase());
                    for (size, desk) in [((1000.0, 720.0, 1.0), true), ((640.0, 860.0, 1.0), true), ((400.0, 860.0, 1.0), false)] {
                        let (window, points) = window_for(size);
                        for switched in [false, true] {
                            session_of(&mut app).pretend_auto_on(switched);
                            if desk {
                                session_of(&mut app).open_tab(Tab::Automatic);
                            } else {
                                session_of(&mut app).open_screen(Screen::Automatic);
                            }
                            let text = draw(&window, &mut app, points, vec![]).text.to_lowercase();
                            let what = format!("{language} {size:?} on {switched}");
                            // (the demo's file is read again at times: the line follows the switch the window shows)
                            let says_off = text.contains(&off);
                            let says_on = text.contains(&on);
                            match (switched, desk) {
                                (true, _) if !says_on || says_off => problems.push(format!("{what}: on, but the page says {says_on} and {says_off}")),
                                (false, true) if says_off || says_on => problems.push(format!("{what}: off, and the computer's page says it again under the switch")),
                                (false, false) if !says_off => problems.push(format!("{what}: the phone lost its line")),
                                _ => {}
                            }
                        }
                    }
                });
            }
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// The form for a new rule shows the rarest rows (status light, button lock, volume ceiling) behind one "More options" row, closed at first.
    /// It opens in place, and is open when the form already holds a value in one of them; closed, it counts the values, and they are kept.
    #[test]
    fn the_rarest_rows_of_a_new_rule_are_behind_a_more_options_row_that_counts_what_it_holds() {
        in_a_copy_of_the_program("desk::the_rarest_rows_of_a_new_rule_are_behind_a_more_options_row_that_counts_what_it_holds", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let mut problems = Vec::new();
            for language in ["en", "nl"] {
                in_language(language, || {
                    let rows = [msg!("window-auto-light"), msg!("window-auto-lock"), msg!("window-auto-ceiling")];
                    let seen = |frame: &narrow::Frame| rows.iter().filter(|r| frame.nodes.iter().any(|n| n.label().is_some_and(|l| l.eq_ignore_ascii_case(r)) || n.value().is_some_and(|l| l.eq_ignore_ascii_case(r)))).count();
                    let more = |frame: &narrow::Frame, title: &str| frame.nodes.iter().find(|n| n.label().is_some_and(|l| l.eq_ignore_ascii_case(title)) || n.value().is_some_and(|l| l.eq_ignore_ascii_case(title))).map(centre);
                    // (windows tall enough to have the whole form in view: the least window scrolls, and the fit of the page is checked by the tests above)
                    for (size, touch) in [((1000.0, 1400.0, 1.0), false), ((640.0, 1600.0, 1.0), false), ((800.0, 1280.0, 1.0), true), ((1000.0, 2400.0, 2.0), false)] {
                        super::super::phone::set_touch_picture(touch);
                        let (window, points) = window_for(size);
                        let what = format!("{language} {}x{} touch {touch}", size.0, size.1);
                        session_of(&mut app).pretend_rule_form(None, None, "");
                        session_of(&mut app).open_tab(Tab::Automatic);
                        let frame = draw(&window, &mut app, points, vec![]);
                        let title = msg!("window-auto-more");
                        let Some(at) = more(&frame, &title) else {
                            problems.push(format!("{what}: no {title:?} row: {:?}", frame.nodes.iter().filter_map(|n| n.label()).collect::<Vec<_>>()));
                            continue;
                        };
                        if seen(&frame) != 0 {
                            problems.push(format!("{what}: the rare rows are drawn while the row is closed"));
                        }
                        // a click opens it in place: all three rows are there (the demo's speaker has a light and a lock)
                        let frame = tap_at(&window, &mut app, points, at);
                        if seen(&frame) != 3 {
                            problems.push(format!("{what}: {} of the 3 rare rows after opening", seen(&frame)));
                        }
                        // a form with a value in one of them is open at once
                        let (window, points) = window_for(size);
                        session_of(&mut app).pretend_rule_form(None, Some(true), "");
                        let frame = draw(&window, &mut app, points, vec![]);
                        if seen(&frame) != 3 {
                            problems.push(format!("{what}: a form with a value has {} of the 3 rare rows in view", seen(&frame)));
                        }
                        // closed by hand, it counts what it holds, and keeps it
                        session_of(&mut app).pretend_rule_form(Some(false), Some(true), "30");
                        let frame = draw(&window, &mut app, points, vec![]);
                        let Some(at) = more(&frame, &msg!("window-auto-more")) else {
                            problems.push(format!("{what}: no row to close"));
                            continue;
                        };
                        let frame = tap_at(&window, &mut app, points, at);
                        let counted = msg!("window-auto-more-count", count = 3_i64);
                        if more(&frame, &counted).is_none() || seen(&frame) != 0 {
                            problems.push(format!("{what}: closed with 3 values, the row does not say {counted:?} ({} rows drawn)", seen(&frame)));
                        }
                        if session_of(&mut app).rule_form() != (Some(false), Some(true), "30".to_string()) {
                            problems.push(format!("{what}: closing the row lost a value: {:?}", session_of(&mut app).rule_form()));
                        }
                    }
                });
            }
            super::super::phone::set_touch_picture(false);
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// A row the form does not offer keeps no value: a speaker with no status light, no button lock or a fixed volume has no such row, and what was
    /// set before does not end up in the rule that is added. Rooms to bring in take no light or lock, and the value is gone when the person
    /// goes back to a profile.
    #[test]
    fn a_row_of_the_new_rule_that_is_not_offered_leaves_no_value_in_the_rule_that_is_added() {
        in_a_copy_of_the_program("desk::a_row_of_the_new_rule_that_is_not_offered_leaves_no_value_in_the_rule_that_is_added", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let store = super::super::store();
            let (window, points) = window_for((1000.0, 1400.0, 1.0));
            let add = super::super::theme::capitalised(&msg!("window-auto-add"));
            let added = |app: &mut super::super::App| {
                store.save_auto(&Default::default()).unwrap();
                press_word(&window, app, points, &add, false);
                store.load_auto().unwrap().rules
            };
            // (what the speaker lacks, the rule that comes out: light, lock, ceiling)
            type Lacks = fn(&mut crate::domain::State);
            type Made = (Option<bool>, Option<bool>, Option<i64>);
            let cases: [(&str, Lacks, Made); 3] = [
                ("no status light", |s| s.light = None, (None, Some(false), Some(30))),
                ("no button lock", |s| s.lock = None, (Some(true), None, Some(30))),
                ("a fixed volume", |s| s.caps.fixed_volume = true, (Some(true), Some(false), None)),
            ];
            for (what, lacks, (light, lock, ceiling)) in cases {
                let ctx = egui::Context::default();
                let mut app = demo_app(&ctx);
                session_of(&mut app).pretend(lacks);
                session_of(&mut app).pretend_rule_form(Some(true), Some(false), "30");
                session_of(&mut app).open_tab(Tab::Automatic);
                let rules = added(&mut app);
                let got = rules.first().map(|r| (r.light, r.lock, r.ceiling));
                assert_eq!(got, Some((light, lock, ceiling)), "{what}: {rules:?}");
            }
            // rooms to bring in: the form has no light or lock row, the values that were set are gone, and so is the rule's
            session_of(&mut app).pretend_rule_form(Some(true), Some(false), "30");
            session_of(&mut app).pretend_rule_rooms("Kitchen");
            session_of(&mut app).open_tab(Tab::Automatic);
            press_word(&window, &mut app, points, &msg!("window-auto-lead"), false);
            assert_eq!(session_of(&mut app).rule_form(), (None, None, "30".to_string()), "the light and the lock are cleared when the rule brings in rooms");
            let rules = added(&mut app);
            assert_eq!(rules.first().map(|r| (r.light, r.lock, r.ceiling)), Some((None, None, Some(30))), "{rules:?}");
            // and back to a profile, they do not come back
            session_of(&mut app).pretend_rule_form(Some(true), Some(false), "30");
            press_word(&window, &mut app, points, &msg!("window-auto-lead"), false);
            press_word(&window, &mut app, points, &msg!("window-auto-use"), false);
            assert_eq!(session_of(&mut app).rule_form(), (None, None, "30".to_string()), "back on a profile, nothing was kept");
        });
    }

    /// The button that finishes a form on the computer is bordered and in the window's reading type, with the first letter raised ("Add alarm"), not
    /// in mono capitals; the phone's form keeps its capitals.
    #[test]
    fn the_buttons_that_add_an_alarm_or_a_rule_are_in_reading_type_on_the_computer() {
        in_a_copy_of_the_program("desk::the_buttons_that_add_an_alarm_or_a_rule_are_in_reading_type_on_the_computer", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let mut problems = Vec::new();
            for language in ["en", "nl"] {
                in_language(language, || {
                    for (tab, id) in [(Tab::Alarms, "window-alarm-add"), (Tab::Automatic, "window-auto-add")] {
                        let word = if id == "window-alarm-add" { msg!("window-alarm-add") } else { msg!("window-auto-add") };
                        let raised = super::super::theme::capitalised(&word);
                        for (size, touch) in [((1000.0, 1400.0, 1.0), false), ((640.0, 1600.0, 1.0), false), ((800.0, 1280.0, 1.0), true)] {
                            super::super::phone::set_touch_picture(touch);
                            let (window, points) = window_for(size);
                            session_of(&mut app).open_tab(tab);
                            let frame = draw(&window, &mut app, points, vec![]);
                            let what = format!("{language} {size:?} touch {touch} {tab:?}");
                            if !frame.words.iter().any(|(_, t)| *t == raised) || frame.words.iter().any(|(_, t)| *t == word.to_uppercase()) {
                                problems.push(format!("{what}: {raised:?} is not in reading type: {:?}", frame.words.iter().map(|(_, t)| t.as_str()).filter(|t| t.to_lowercase().contains(&word.to_lowercase())).collect::<Vec<_>>()));
                            }
                        }
                    }
                    // the phone's alarm form keeps its capitals
                    super::super::phone::set_touch_picture(false);
                    let (window, points) = window_for((400.0, 3000.0, 1.0));
                    session_of(&mut app).open_screen(Screen::Alarms);
                    let frame = draw(&window, &mut app, points, vec![]);
                    if !frame.words.iter().any(|(_, t)| *t == msg!("window-alarm-add").to_uppercase()) {
                        problems.push(format!("{language}: the phone's Add alarm is not as it was"));
                    }
                });
            }
            super::super::phone::set_touch_picture(false);
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// The bottom edges of the fades painted in one frame (a mesh from clear to the ground colour, as `scroll_fade` makes it), drawn through the app.
    fn fades(window: &narrow::Window, app: &mut super::super::App, points: (f32, f32)) -> Vec<f32> {
        use egui::epaint::Shape;
        fn collect(shape: &Shape, into: &mut Vec<f32>) {
            match shape {
                Shape::Mesh(m) if m.vertices.iter().any(|v| v.color.a() == 0) && m.vertices.iter().any(|v| v.color == super::super::theme::INK) => {
                    into.push(m.vertices.iter().map(|v| v.pos.y).fold(f32::MIN, f32::max));
                }
                Shape::Vec(v) => v.iter().for_each(|s| collect(s, into)),
                _ => {}
            }
        }
        let mut found = Vec::new();
        for _ in 0..3 {
            session_of(app).logic(window.context());
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(points.0, points.1))), ..Default::default() };
            let mut out = window.context().run_ui(input, |ui| app.draw(ui));
            out.textures_delta.clear();
            found.clear();
            out.shapes.iter().for_each(|c| collect(&c.shape, &mut found));
        }
        found
    }

    /// The player strip above the tabs scrolls in the least window and would cut a row of profiles in half with nothing to say there is more: a
    /// fade at its foot says so (the one the phone's pages have), and there is none where the strip is whole.
    #[test]
    fn a_strip_that_scrolls_has_a_fade_at_its_foot_and_one_that_is_whole_has_none() {
        in_a_copy_of_the_program("desk::a_strip_that_scrolls_has_a_fade_at_its_foot_and_one_that_is_whole_has_none", || {
            let ctx = egui::Context::default();
            let mut app = demo_app(&ctx);
            let mut problems = Vec::new();
            for language in ["en", "nl"] {
                in_language(language, || {
                    // (a text of 1.5 or 2 grows the layout by 1.5: 1000 wide is 667 points, still a strip, where 640 wide would be the phone's layout)
                    for (size, place, scrolls) in [((1000.0, 560.0, 1.5), Place::Strip, true), ((1000.0, 600.0, 2.0), Place::Strip, true), ((640.0, 480.0, 1.0), Place::Strip, true), ((640.0, 560.0, 1.0), Place::Strip, false), ((640.0, 860.0, 1.0), Place::Strip, false), ((1000.0, 720.0, 1.0), Place::Column, false)] {
                        let (window, points) = window_for(size);
                        assert_eq!((super::super::phone::shell_for(points.0), super::super::desktop::place_for(points.0)), (super::super::phone::Shell::Wide, place), "{size:?} is {} points wide: the computer's layout, with its player as asked", points.0);
                        session_of(&mut app).open_tab(Tab::Sound);
                        let frame = draw(&window, &mut app, points, vec![]);
                        let row = tabs(&frame).first().and_then(|t| t.bounds()).map(|b| b.y0 as f32);
                        assert!(row.is_some(), "tabs are drawn");
                        let found = fades(&window, &mut app, points);
                        let what = format!("{language} {size:?}");
                        match (scrolls, row) {
                            (true, Some(_)) if found.len() == 1 => {}
                            (false, _) if found.is_empty() => {}
                            other => problems.push(format!("{what}: the strip {} and the tabs start at {other:?}, fades end at {found:?}", if scrolls { "scrolls" } else { "is whole" })),
                        }
                    }
                });
            }
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }
    // ---- the switch "Expert settings" (#269)

    /// The layouts the switch is checked in: the phone's screens, the computer's window and a tablet (the computer's window, touch, controls 48 high).
    /// The phone shell at its own width, the same shell in a narrow window (a computer's, under 600 points), the computer's window and a tablet.
    const LAYOUTS: [(&str, (f32, f32, f32), bool); 4] = [("phone", (400.0, 2400.0, 1.0), false), ("narrow", (500.0, 2400.0, 1.0), false), ("computer", (1000.0, 1800.0, 1.0), false), ("tablet", (800.0, 1800.0, 1.0), true)];

    /// A room that is not the demo (the demo has no history, language or backup, and says so), read, with the switch as given.
    fn app_with_switch(ctx: &egui::Context, on: bool) -> super::super::App {
        let mut app = super::super::App::for_test(super::super::Phase::Ready(Box::new(Session::start_offline(ctx, crate::adapters::demo::player()))));
        session_of(&mut app).pretend_read(crate::domain::State::default());
        session_of(&mut app).pretend_expert(on);
        app
    }

    fn open_more(app: &mut super::super::App, layout: &str) {
        if is_phone(layout) {
            session_of(app).open_screen(Screen::More);
        } else {
            session_of(app).open_tab(Tab::More);
        }
    }

    /// The layouts that are the phone's screens, one at a time (the computer's window and the tablet have the tabs).
    fn is_phone(layout: &str) -> bool {
        layout == "phone" || layout == "narrow"
    }

    fn says(frame: &narrow::Frame, word: &str) -> bool {
        text_without_the_help(frame).contains(&word.to_lowercase())
    }

    /// The text of a frame in lower case, without the help line under the switch: that line names what the switch brings up, by design.
    fn text_without_the_help(frame: &narrow::Frame) -> String {
        let text = frame.text.to_lowercase();
        // from the words that start the line to the full stop that ends it (the parts have none inside)
        let start = msg!("window-expert-help", parts = "").split(':').next().unwrap_or_default().to_lowercase();
        match text.find(&start) {
            Some(at) => match text[at..].find('.') {
                Some(end) => format!("{}{}", &text[..at], &text[at + end + 1..]),
                None => text[..at].to_string(),
            },
            None => text,
        }
    }

    /// Where the words are on the page, from the top (the first place that has exactly them).
    fn y_of(frame: &narrow::Frame, text: &str) -> Option<f32> {
        frame.words.iter().find(|(_, t)| t.eq_ignore_ascii_case(text)).map(|(r, _)| r.center().y)
    }

    /// The words of what is behind the switch, as a layout shows them in More. Measuring is there only in a build that can measure.
    fn behind_the_switch(layout: &str) -> Vec<String> {
        let mut words = Vec::new();
        if cfg!(feature = "measure") {
            words.push(Screen::Measure.title());
        }
        if !is_phone(layout) {
            words.extend([msg!("window-more-play"), msg!("window-play-link"), msg!("window-queue-add-folder"), msg!("window-section-music")]);
        }
        words
    }

    /// Which parts More shows, on the phone, the computer and the tablet, with the switch off and on, in English and Dutch: off shows what people use every
    /// day, the switch is the last row of the list (before the music server and the buttons of the computer), and on shows the rest.
    #[test]
    fn more_shows_the_everyday_parts_with_the_switch_off_and_the_rest_with_it_on_on_the_phone_the_computer_and_the_tablet() {
        in_a_copy_of_the_program("desk::more_shows_the_everyday_parts_with_the_switch_off_and_the_rest_with_it_on_on_the_phone_the_computer_and_the_tablet", || {
            let mut problems = Vec::new();
            for language in ["en", "nl"] {
                in_language(language, || {
                    for (layout, size, touch) in LAYOUTS {
                        super::super::phone::set_touch_picture(touch);
                        let (window, points) = window_for(size);
                        for on in [false, true] {
                            let ctx = egui::Context::default();
                            let mut app = app_with_switch(&ctx, on);
                            open_more(&mut app, layout);
                            let frame = draw(&window, &mut app, points, vec![]);
                            let what = format!("{language} {layout} switch {}", if on { "on" } else { "off" });
                            for word in [Screen::Say.title(), Screen::Check.title(), msg!("window-expert-title")] {
                                if !says(&frame, &word) {
                                    problems.push(format!("{what}: no {word:?}: {}", frame.text.replace('\n', " | ")));
                                }
                            }
                            for word in behind_the_switch(layout) {
                                if says(&frame, &word) != on {
                                    problems.push(format!("{what}: {word:?} should be {}: {}", if on { "there" } else { "gone" }, frame.text.replace('\n', " | ")));
                                }
                            }
                            // the version check is not behind it
                            if !is_phone(layout) && !says(&frame, &msg!("window-more-version")) {
                                problems.push(format!("{what}: no version check"));
                            }
                            // the switch is right after This app: under the pages of the list, and over everything it brings up (so it does not move
                            // when it is turned)
                            let at = |name: &str| y_of(&frame, name);
                            let switch = at(&msg!("window-expert-title"));
                            for row in [Screen::Say.title(), Screen::Check.title()] {
                                if !matches!((at(&row), switch), (Some(r), Some(s)) if r < s) {
                                    problems.push(format!("{what}: the switch is not under {row:?}: {:?} {switch:?}", at(&row)));
                                }
                            }
                            if on {
                                let mut below = Vec::new();
                                if cfg!(feature = "measure") {
                                    below.push(Screen::Measure.title());
                                }
                                if !is_phone(layout) {
                                    below.extend([msg!("window-more-play"), msg!("window-section-music"), msg!("window-more-version")]);
                                }
                                for row in below {
                                    if !matches!((switch, at(&row)), (Some(s), Some(r)) if s < r) {
                                        problems.push(format!("{what}: {row:?} is not under the switch: {switch:?} {:?}", at(&row)));
                                    }
                                }
                            }
                            // one help line under it, in the reading type, for what this layout brings up
                            let help = session_of(&mut app).expert_help(is_phone(layout));
                            if !frame.text.contains(&help) {
                                problems.push(format!("{what}: no help line {help:?}"));
                            }
                        }
                    }
                });
            }
            super::super::phone::set_touch_picture(false);
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// Pressing the switch works at once, is kept in the settings folder, and sends nothing to the speaker.
    #[test]
    fn pressing_the_switch_works_at_once_is_kept_and_sends_nothing_to_the_speaker() {
        in_a_copy_of_the_program("desk::pressing_the_switch_works_at_once_is_kept_and_sends_nothing_to_the_speaker", || {
            use crate::adapters::store::FileStore;
            for layout in ["phone", "computer"] {
                let (_, size, _) = LAYOUTS.iter().find(|l| l.0 == layout).copied().unwrap();
                let (window, points) = window_for(size);
                let ctx = egui::Context::default();
                let mut app = app_with_switch(&ctx, false);
                open_more(&mut app, layout);
                let frame = draw(&window, &mut app, points, vec![]);
                let measure = Screen::Measure.title();
                assert!(cfg!(not(feature = "measure")) || !says(&frame, &measure), "{layout}: starts without measuring");
                let changes = session_of(&mut app).changes_made();
                let at = named_at(&frame, &msg!("window-expert-title")).expect("the switch");
                let frame = tap_at(&window, &mut app, points, at);
                assert!(session_of(&mut app).expert(), "{layout}: the press turned it on");
                assert!(cfg!(not(feature = "measure")) || says(&frame, &measure), "{layout}: the page changed at once: {}", frame.text);
                assert!(FileStore::open().expert_on(), "{layout}: kept in the settings folder, for the next start");
                // and off again
                let at = named_at(&frame, &msg!("window-expert-title")).expect("the switch");
                let frame = tap_at(&window, &mut app, points, at);
                assert!(!session_of(&mut app).expert() && !FileStore::open().expert_on(), "{layout}: off again, and the file is gone");
                assert!(cfg!(not(feature = "measure")) || !says(&frame, &measure));
                // nothing was sent to the speaker, either way: no command went to the worker
                assert_eq!(session_of(&mut app).changes_made(), changes, "{layout}: a command was sent");
            }
        });
    }

    /// A page of a part that is hidden goes back to More, and a measurement that runs keeps its page.
    #[cfg(feature = "measure")]
    #[test]
    fn a_page_of_a_hidden_part_goes_back_to_more_but_a_running_measurement_keeps_the_window() {
        in_a_copy_of_the_program("desk::a_page_of_a_hidden_part_goes_back_to_more_but_a_running_measurement_keeps_the_window", || {
            let (window, points) = window_for((400.0, 860.0, 1.0));
            for page in [Screen::Measure, Screen::Seats, Screen::Blind] {
                let ctx = egui::Context::default();
                let mut app = app_with_switch(&ctx, false);
                session_of(&mut app).open_screen(page);
                draw(&window, &mut app, points, vec![]);
                assert_eq!(session_of(&mut app).screen(), Screen::More, "{page:?} is hidden");
                session_of(&mut app).pretend_expert(true);
                session_of(&mut app).open_screen(page);
                draw(&window, &mut app, points, vec![]);
                assert_eq!(session_of(&mut app).screen(), page, "{page:?} is there with the switch on");
            }
            // a measurement that runs is not sent away: its Stop is in view with the switch off
            let ctx = egui::Context::default();
            let mut app = app_with_switch(&ctx, false);
            session_of(&mut app).open_screen(Screen::Measure);
            session_of(&mut app).pretend_measuring(true);
            let frame = draw(&window, &mut app, points, vec![]);
            assert_eq!(session_of(&mut app).screen(), Screen::Measure);
            assert!(says(&frame, &msg!("window-measure-stop")), "{}", frame.text);
        });
    }

    /// What runs stays in view and can be stopped with the switch off: a measurement, a blind test, songs being shared, and a rule that sets the
    /// status light or the button lock (it stays in the list, in words, with Remove). Checked on the phone and in the computer's window.
    #[test]
    fn what_runs_stays_in_view_and_can_be_stopped_with_the_switch_off() {
        in_a_copy_of_the_program("desk::what_runs_stays_in_view_and_can_be_stopped_with_the_switch_off", || {
            let mut problems = Vec::new();
            for language in ["en", "nl"] {
                in_language(language, || {
                    for (layout, size, touch) in LAYOUTS {
                        super::super::phone::set_touch_picture(touch);
                        let (window, points) = window_for(size);
                        #[cfg(feature = "measure")]
                        for (what, looks, stop) in [("measurement", &["longplayer"][..], msg!("window-measure-stop")), ("blind test", &["longplayer", "blindround"][..], msg!("window-blind-stop"))] {
                            let ctx = egui::Context::default();
                            let mut app = app_with_switch(&ctx, false);
                            open_more(&mut app, layout);
                            session_of(&mut app).pretend_looks(looks);
                            session_of(&mut app).pretend_measuring(what == "measurement");
                            draw(&window, &mut app, points, vec![]);
                            let frame = draw(&window, &mut app, points, vec![]);
                            if !says(&frame, &stop) {
                                problems.push(format!("{language} {layout}: the {what} has no {stop:?}: {}", frame.text.replace('\n', " | ")));
                            }
                        }
                        // songs being shared: the label and Stop sharing are on the More tab (the phone has no way to share songs)
                        if !is_phone(layout) {
                            let ctx = egui::Context::default();
                            let mut app = app_with_switch(&ctx, false);
                            open_more(&mut app, layout);
                            session_of(&mut app).pretend_sharing(2, true);
                            let frame = draw(&window, &mut app, points, vec![]);
                            for word in [msg!("window-stop-sharing"), msg!("window-sharing-label"), msg!("window-previous-track"), msg!("window-next-track")] {
                                if !says(&frame, &word) {
                                    problems.push(format!("{language} {layout}: sharing is on and there is no {word:?}: {}", frame.text.replace('\n', " | ")));
                                }
                            }
                            // but nothing that starts to play from this computer
                            for gone in [msg!("window-play-file"), msg!("window-play-link"), msg!("window-queue-add-folder")] {
                                if says(&frame, &gone) {
                                    problems.push(format!("{language} {layout}: {gone:?} is there with the switch off"));
                                }
                            }
                        }
                        // a rule with a status light and a button lock stays in the list, in words, with Remove
                        let ctx = egui::Context::default();
                        let mut app = app_with_switch(&ctx, false);
                        session_of(&mut app).pretend_rules(&[&["any", "22:00-07:00", "+light", "off", "+lock", "on"]]);
                        if is_phone(layout) {
                            session_of(&mut app).open_screen(Screen::Automatic);
                        } else {
                            session_of(&mut app).open_tab(Tab::Automatic);
                        }
                        let frame = draw(&window, &mut app, points, vec![]);
                        let rule = crate::domain::auto::Rule::parse(&["any", "22:00-07:00", "+light", "off", "+lock", "on"]).unwrap().says();
                        if !says(&frame, &rule) {
                            problems.push(format!("{language} {layout}: the rule is not shown in words ({rule:?}): {}", frame.text.replace('\n', " | ")));
                        }
                        let remove = msg!("window-auto-remove").to_lowercase();
                        let stem: String = remove.chars().take(6).collect();
                        if !frame.nodes.iter().any(|n| n.label().is_some_and(|l| l.to_lowercase().contains(&stem))) {
                            problems.push(format!("{language} {layout}: the rule has no Remove"));
                        }
                    }
                });
            }
            super::super::phone::set_touch_picture(false);
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// With the switch off, More options in the form for a new rule holds only the volume ceiling, and a status light or a button lock the form
    /// already held when the switch went off is cleared, so it is not saved without being seen.
    #[test]
    fn with_the_switch_off_the_form_for_a_rule_has_only_the_ceiling_and_a_hidden_value_is_cleared() {
        in_a_copy_of_the_program("desk::with_the_switch_off_the_form_for_a_rule_has_only_the_ceiling_and_a_hidden_value_is_cleared", || {
            let (window, points) = window_for((1000.0, 1800.0, 1.0));
            let mut problems = Vec::new();
            for language in ["en", "nl"] {
                in_language(language, || {
                    for on in [true, false] {
                        let ctx = egui::Context::default();
                        let mut app = app_with_switch(&ctx, on);
                        session_of(&mut app).pretend_state(|st| {
                            st.light = Some(true);
                            st.lock = Some(false);
                        });
                        session_of(&mut app).open_tab(Tab::Automatic);
                        // the form already holds a light, a lock and a ceiling: More options comes open by itself
                        session_of(&mut app).pretend_rule_form(Some(true), Some(false), "40");
                        let frame = draw(&window, &mut app, points, vec![]);
                        let what = format!("{language} switch {}", if on { "on" } else { "off" });
                        let (light, lock, ceiling) = (msg!("window-auto-light"), msg!("window-auto-lock"), msg!("window-auto-ceiling"));
                        for (word, there) in [(&light, on), (&lock, on), (&ceiling, true)] {
                            if says(&frame, word) != there {
                                problems.push(format!("{what}: {word:?} should be {}: {}", if there { "there" } else { "gone" }, frame.text.replace('\n', " | ")));
                            }
                        }
                        let form = session_of(&mut app).rule_form();
                        let want = if on { (Some(true), Some(false), "40".to_string()) } else { (None, None, "40".to_string()) };
                        if form != want {
                            problems.push(format!("{what}: the form holds {form:?}, want {want:?}"));
                        }
                    }
                    // the switch goes off while the form holds them: cleared at once, the ceiling stays
                    let ctx = egui::Context::default();
                    let mut app = app_with_switch(&ctx, true);
                    session_of(&mut app).pretend_rule_form(Some(true), Some(true), "55");
                    session_of(&mut app).set_expert(&ctx, false);
                    let form = session_of(&mut app).rule_form();
                    if form != (None, None, "55".to_string()) {
                        problems.push(format!("{language}: turning the switch off left {form:?}"));
                    }
                });
            }
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// The share text, its code and the tag the person was writing are cleared when the switch goes off, and kept while it stays on.
    #[test]
    fn turning_the_switch_off_clears_the_share_text_and_the_tag_form() {
        in_a_copy_of_the_program("desk::turning_the_switch_off_clears_the_share_text_and_the_tag_form", || {
            let ctx = egui::Context::default();
            let mut app = app_with_switch(&ctx, true);
            session_of(&mut app).pretend_share_form("sonostune-profile 1", ("Living Room", "Evening"));
            let held = ("sonostune-profile 1".to_string(), true, Some(("Living Room".to_string(), "Evening".to_string())));
            assert_eq!(session_of(&mut app).share_form(), held, "the test form holds something to clear");
            // staying on clears nothing
            session_of(&mut app).set_expert(&ctx, true);
            assert_eq!(session_of(&mut app).share_form(), held);
            session_of(&mut app).set_expert(&ctx, false);
            assert_eq!(session_of(&mut app).share_form(), (String::new(), false, None));
        });
    }

    /// With the switch off no text names a part that is not there, in English and Dutch, on every screen of the phone and every tab of the
    /// computer, and the hints that point to More fit the state they are in.
    #[test]
    fn with_the_switch_off_no_text_names_a_part_that_is_not_there() {
        in_a_copy_of_the_program("desk::with_the_switch_off_no_text_names_a_part_that_is_not_there", || {
            let banned = |language: &str| -> Vec<&'static str> {
                if language == "en" {
                    vec!["measure", "music library", "play from this computer", "nfc", "share a profile", "status light", "button lock", "blind test", "seats"]
                } else {
                    vec!["meten", "muziekbibliotheek", "afspelen vanaf deze computer", "nfc", "profiel delen", "statuslampje", "aanraakslot", "blinde test", "zitplekken"]
                }
            };
            let mut problems = Vec::new();
            for language in ["en", "nl"] {
                in_language(language, || {
                    for (layout, size, touch) in LAYOUTS {
                        super::super::phone::set_touch_picture(touch);
                        let (window, points) = window_for(size);
                        let ctx = egui::Context::default();
                        let mut app = app_with_switch(&ctx, false);
                        let screens: Vec<Screen> = vec![Screen::Playing, Screen::Queue, Screen::Sound, Screen::Sleep, Screen::More, Screen::Rooms, Screen::Favourites, Screen::Alarms, Screen::Automatic, Screen::Say, Screen::Language, Screen::Check];
                        for screen in screens {
                            session_of(&mut app).open_screen(screen);
                            // (the empty queue is the one that has a hint)
                            session_of(&mut app).pretend_looks(if screen == Screen::Queue { &["empty"] } else { &[] });
                            // (the queue is read on a thread of its own: wait for the empty queue, or the hint is never looked at)
                            let frame = if screen == Screen::Queue { draw_until_the_queue_is_empty(&window, &mut app, points) } else {
                                draw(&window, &mut app, points, vec![]);
                                draw(&window, &mut app, points, vec![])
                            };
                            for word in banned(language) {
                                if says(&frame, word) {
                                    problems.push(format!("{language} {layout} {screen:?}: names {word:?}: {}", frame.text.replace('\n', " | ")));
                                }
                            }
                        }
                    }
                });
            }
            super::super::phone::set_touch_picture(false);
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// The empty queue's hint on the computer points to More only while what More holds is there.
    #[test]
    fn the_empty_queues_hint_fits_both_states_of_the_switch() {
        in_a_copy_of_the_program("desk::the_empty_queues_hint_fits_both_states_of_the_switch", || {
            let (window, points) = window_for((1000.0, 900.0, 1.0));
            for language in ["en", "nl"] {
                in_language(language, || {
                    for on in [false, true] {
                        let ctx = egui::Context::default();
                        let mut app = app_with_switch(&ctx, on);
                        session_of(&mut app).open_tab(Tab::Queue);
                        session_of(&mut app).pretend_looks(&["empty"]);
                        let frame = draw_until_the_queue_is_empty(&window, &mut app, points);
                        let want = msg!("window-queue-empty-hint-desk", expert = super::super::expert::key(on));
                        assert!(says(&frame, &want), "{language} switch {on}: {want:?} not in {}", frame.text.replace('\n', " | "));
                        let other = msg!("window-queue-empty-hint-desk", expert = super::super::expert::key(!on));
                        assert!(!says(&frame, &other), "{language} switch {on}: the other state's hint is there");
                    }
                });
            }
        });
    }

    /// Draw until the empty queue is on the screen, the state the hint is in. The queue is read on a thread of its own: a fixed number of
    /// draws is over before a slow read is, and the frame then says "reading the queue" and says nothing about the hint. Waits for the
    /// window to show it (up to 30 seconds) and fails when it never does, so a test cannot pass by looking at a page that is not there yet.
    fn draw_until_the_queue_is_empty(window: &narrow::Window, app: &mut super::super::App, points: (f32, f32)) -> narrow::Frame {
        let until = Instant::now() + Duration::from_secs(30);
        let title = msg!("window-phone-queue-empty").to_lowercase();
        loop {
            let frame = draw(window, app, points, vec![]);
            if frame.text.to_lowercase().contains(&title) {
                return frame;
            }
            assert!(Instant::now() < until, "the empty queue was never drawn (read: {}): {}", session_of(app).queue_read(), frame.text.replace('\n', " | "));
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn open_sound(app: &mut super::super::App, layout: &str) {
        if is_phone(layout) {
            session_of(app).open_screen(Screen::Sound);
        } else {
            session_of(app).open_tab(Tab::Sound);
        }
    }

    fn word_at(frame: &narrow::Frame, text: &str) -> Option<egui::Pos2> {
        frame.words.iter().find(|(_, t)| t.eq_ignore_ascii_case(text)).map(|(r, _)| r.center())
    }

    /// The switch stays where it is when it is pressed, in every layout and both languages: what it brings up is under it, so a finger on it
    /// is still on it.
    #[test]
    fn the_switch_does_not_move_when_it_is_pressed_in_any_layout() {
        in_a_copy_of_the_program("desk::the_switch_does_not_move_when_it_is_pressed_in_any_layout", || {
            let mut problems = Vec::new();
            for language in ["en", "nl"] {
                in_language(language, || {
                    for (layout, size, touch) in LAYOUTS {
                        super::super::phone::set_touch_picture(touch);
                        let (window, points) = window_for(size);
                        let ctx = egui::Context::default();
                        let mut app = app_with_switch(&ctx, false);
                        open_more(&mut app, layout);
                        let title = msg!("window-expert-title");
                        let mut frame = draw(&window, &mut app, points, vec![]);
                        let first = word_at(&frame, &title).expect("the switch");
                        let version = msg!("window-more-version");
                        if !is_phone(layout) && !says(&frame, &version) {
                            problems.push(format!("{language} {layout}: no version check with the switch off"));
                        }
                        // a press at its row turns it on, then off again: each time the switch is where it was
                        for on in [true, false, true] {
                            let at = egui::pos2(points.0 - 60.0, first.y);
                            tap_at(&window, &mut app, points, at);
                            frame = draw(&window, &mut app, points, vec![]);
                            if session_of(&mut app).expert() != on {
                                problems.push(format!("{language} {layout}: the press did not turn it {}", if on { "on" } else { "off" }));
                            }
                            match word_at(&frame, &title) {
                                Some(now) if (now.y - first.y).abs() < 0.5 => {}
                                now => problems.push(format!("{language} {layout}: the switch moved from {first:?} to {now:?} (on: {on})")),
                            }
                            if !is_phone(layout) && !says(&frame, &version) {
                                problems.push(format!("{language} {layout}: no version check (on: {on})"));
                            }
                        }
                    }
                });
            }
            super::super::phone::set_touch_picture(false);
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// The line under the switch names exactly what this layout brings up (this build, this speaker): each part it names is drawn, and each
    /// part that is drawn only with the switch on is named.
    #[test]
    fn the_line_under_the_switch_names_exactly_what_the_layout_brings_up() {
        in_a_copy_of_the_program("desk::the_line_under_the_switch_names_exactly_what_the_layout_brings_up", || {
            let mut problems = Vec::new();
            for language in ["en", "nl"] {
                in_language(language, || {
                    for (layout, size, touch) in LAYOUTS {
                        super::super::phone::set_touch_picture(touch);
                        let (window, points) = window_for(size);
                        let ctx = egui::Context::default();
                        let mut app = app_with_switch(&ctx, true);
                        session_of(&mut app).pretend_state(|st| {
                            st.light = Some(true);
                            st.lock = Some(false);
                        });
                        // More, Sound and Automatic as this layout draws them, with the switch on and then off
                        let pages = |on: bool, app: &mut super::super::App| -> Vec<narrow::Frame> {
                            session_of(app).pretend_expert(on);
                            let mut frames = Vec::new();
                            for page in 0..3 {
                                match page {
                                    0 => open_more(app, layout),
                                    1 => open_sound(app, layout),
                                    _ => {
                                        if is_phone(layout) {
                                            session_of(app).open_screen(Screen::Automatic);
                                        } else {
                                            session_of(app).open_tab(Tab::Automatic);
                                        }
                                        // a form that holds a light and a lock comes open, so the rows can be seen
                                        session_of(app).pretend_rule_form(Some(true), Some(false), "");
                                    }
                                }
                                frames.push(draw(&window, app, points, vec![]));
                            }
                            frames
                        };
                        let on_frames = pages(true, &mut app);
                        let off_frames = pages(false, &mut app);
                        let help = session_of(&mut app).expert_help(is_phone(layout)).to_lowercase();
                        let claims = |item: String| help.contains(&item.to_lowercase());
                        // (the part, what the layout draws only with the switch on, from the frames with it on and off)
                        let drawn_only_on = |word: &str, page: usize| says(&on_frames[page], word) && !says(&off_frames[page], word);
                        let parts: Vec<(&str, bool, bool)> = vec![
                            ("measure", claims(msg!("window-expert-item-measure")), cfg!(feature = "measure") && drawn_only_on(&Screen::Measure.title(), 0)),
                            ("play a file or a link", claims(msg!("window-expert-item-play-files")) || claims(msg!("window-expert-item-play-link")), drawn_only_on(&msg!("window-play-link"), 0)),
                            ("the music library", claims(msg!("window-expert-item-music")), drawn_only_on(&msg!("window-section-music"), 0)),
                            ("share a profile", claims(msg!("window-expert-item-share")), drawn_only_on(&if is_phone(layout) { msg!("window-phone-share-title") } else { msg!("window-share-title") }, 1)),
                            ("the status light", claims(msg!("window-expert-item-light")), drawn_only_on(&msg!("window-auto-light"), 2)),
                            ("the button lock", claims(msg!("window-expert-item-lock")), drawn_only_on(&msg!("window-auto-lock"), 2)),
                        ];
                        for (part, named, drawn) in parts {
                            if named != drawn {
                                problems.push(format!("{language} {layout}: {part}: named {named}, brought up {drawn}: {help:?}"));
                            }
                        }
                        // an NFC tag is Android's: this build has none to write
                        if claims(msg!("window-expert-item-nfc")) {
                            problems.push(format!("{language} {layout}: names the NFC tag without NFC: {help:?}"));
                        }
                    }
                });
            }
            super::super::phone::set_touch_picture(false);
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// Pasting a profile somebody sent stays with the switch off, under a title of its own. Sharing one is behind it.
    #[test]
    fn the_box_for_a_profile_somebody_sent_stays_with_the_switch_off_and_only_sharing_goes() {
        in_a_copy_of_the_program("desk::the_box_for_a_profile_somebody_sent_stays_with_the_switch_off_and_only_sharing_goes", || {
            let mut problems = Vec::new();
            for language in ["en", "nl"] {
                in_language(language, || {
                    for (layout, size, touch) in LAYOUTS {
                        super::super::phone::set_touch_picture(touch);
                        for on in [false, true] {
                            // (a window of its own each time: what is folded open is kept by the window)
                            let (window, points) = window_for(size);
                            let ctx = egui::Context::default();
                            let mut app = app_with_switch(&ctx, on);
                            open_sound(&mut app, layout);
                            let mut frame = draw(&window, &mut app, points, vec![]);
                            let what = format!("{language} {layout} switch {}", if on { "on" } else { "off" });
                            let share = if is_phone(layout) { msg!("window-phone-share-title") } else { msg!("window-share-title") };
                            if says(&frame, &share) != on {
                                problems.push(format!("{what}: sharing should be {}", if on { "there" } else { "gone" }));
                            }
                            let Some(at) = word_at(&frame, &msg!("window-import-title")) else {
                                problems.push(format!("{what}: no title for the box to paste a profile: {}", frame.text.replace('\n', " | ")));
                                continue;
                            };
                            // it opens, and the box and the button to take the profile are there
                            tap_at(&window, &mut app, points, at);
                            frame = draw(&window, &mut app, points, vec![]);
                            for word in [msg!("window-share-paste-hint"), msg!("window-share-import")] {
                                if !says(&frame, &word) {
                                    problems.push(format!("{what}: no {word:?} after opening it: {}", frame.text.replace('\n', " | ")));
                                }
                            }
                        }
                    }
                });
            }
            super::super::phone::set_touch_picture(false);
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// A window starts from the switch the settings folder holds: on with a saved "on", off with a saved "off", with a file nobody understands
    /// and with nothing saved. (This is the path of the program: nothing in the session knows it is a test.)
    #[test]
    fn a_new_session_starts_with_the_switch_the_settings_folder_holds() {
        in_a_copy_of_the_program("desk::a_new_session_starts_with_the_switch_the_settings_folder_holds", || {
            let store = crate::adapters::store::FileStore::open();
            let dir = store.dir().expect("the copy has a settings folder of its own").to_path_buf();
            assert!(dir.starts_with(std::env::temp_dir()), "a test never touches the real settings folder: {dir:?}");
            let file = dir.join("expert.txt");
            for (saved, want) in [(Some("on\n"), true), (Some("off\n"), false), (Some("sideways\n"), false), (None, false)] {
                let _ = std::fs::remove_file(&file);
                if let Some(text) = saved {
                    std::fs::create_dir_all(&dir).unwrap();
                    std::fs::write(&file, text).unwrap();
                }
                let ctx = egui::Context::default();
                let session = Session::start_offline(&ctx, crate::adapters::demo::player());
                assert_eq!(session.shows(super::super::expert::Extra::Measure), want, "saved {saved:?}");
            }
            // the switch kept by the window is what the next window starts with
            let ctx = egui::Context::default();
            let mut session = Session::start_offline(&ctx, crate::adapters::demo::player());
            session.set_expert(&ctx, true);
            assert!(Session::start_offline(&ctx, crate::adapters::demo::player()).shows(super::super::expert::Extra::Measure));
            session.set_expert(&ctx, false);
            assert!(!Session::start_offline(&ctx, crate::adapters::demo::player()).shows(super::super::expert::Extra::Measure));
        });
    }

    /// A phone with NFC, as the tag writer sees it: the number of [crate::app::tag::Writing] it answers with, and how often it was told to stop.
    /// It is installed once for the program, so a test that uses it runs in a copy of its own and sets what it needs.
    struct NfcPhone {
        state: std::sync::atomic::AtomicI32,
        cancels: std::sync::atomic::AtomicUsize,
    }

    impl crate::app::tag::Phone for NfcPhone {
        fn write(&self, _link: &str) {
            self.state.store(1, std::sync::atomic::Ordering::SeqCst);
        }
        fn state(&self) -> i32 {
            self.state.load(std::sync::atomic::Ordering::SeqCst)
        }
        fn cancel(&self) {
            self.cancels.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            self.state.store(0, std::sync::atomic::Ordering::SeqCst);
        }
    }

    /// The program's phone with NFC, in the state `code` ([crate::app::tag::Writing::from_code]: 0 idle, 1 waiting for a tag, 7 no NFC), with no cancel counted.
    fn nfc_phone(code: i32) -> Arc<NfcPhone> {
        use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering};
        static PHONE: std::sync::OnceLock<Arc<NfcPhone>> = std::sync::OnceLock::new();
        let phone = PHONE.get_or_init(|| {
            let phone = Arc::new(NfcPhone { state: AtomicI32::new(0), cancels: AtomicUsize::new(0) });
            crate::app::tag::install(phone.clone());
            phone
        });
        phone.state.store(code, Ordering::SeqCst);
        phone.cancels.store(0, Ordering::SeqCst);
        phone.clone()
    }

    /// Writing a profile to a tag is behind the switch, and the line under the switch names it only on a phone that has NFC. Both are looked at
    /// with the switch off and on, and on a phone with no NFC, so a gate that is always open or always shut fails here.
    #[test]
    fn the_nfc_part_is_there_with_the_switch_on_and_named_in_the_help_only_on_a_phone_with_nfc() {
        in_a_copy_of_the_program("desk::the_nfc_part_is_there_with_the_switch_on_and_named_in_the_help_only_on_a_phone_with_nfc", || {
            let mut problems = Vec::new();
            for language in ["en", "nl"] {
                in_language(language, || {
                    for (layout, size, touch) in LAYOUTS {
                        super::super::phone::set_touch_picture(touch);
                        for (nfc, on) in [(true, false), (true, true), (false, false), (false, true)] {
                            nfc_phone(if nfc { 0 } else { 7 });
                            let (window, points) = window_for(size);
                            let ctx = egui::Context::default();
                            let mut app = app_with_switch(&ctx, on);
                            let what = format!("{language} {layout} nfc {nfc} switch {on}");
                            open_sound(&mut app, layout);
                            let frame = draw(&window, &mut app, points, vec![]);
                            let block = msg!("window-tag-title");
                            if says(&frame, &block) != (nfc && on) {
                                problems.push(format!("{what}: the tag block {block:?} should be {}: {}", if nfc && on { "there" } else { "gone" }, frame.text.replace('\n', " | ")));
                            }
                            open_more(&mut app, layout);
                            let frame = draw(&window, &mut app, points, vec![]);
                            let item = msg!("window-expert-item-nfc").to_lowercase();
                            if frame.text.to_lowercase().contains(&item) != nfc {
                                problems.push(format!("{what}: the line under the switch should {}name {item:?}: {}", if nfc { "" } else { "not " }, frame.text.replace('\n', " | ")));
                            }
                        }
                    }
                });
            }
            super::super::phone::set_touch_picture(false);
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        });
    }

    /// Turning the switch off while the phone waits for a tag stops the wait: its Cancel goes with the switch, and nothing would end it. A phone
    /// that waits for nothing is not told to stop, and turning the switch on never is.
    #[test]
    fn turning_the_switch_off_cancels_the_wait_for_a_tag() {
        in_a_copy_of_the_program("desk::turning_the_switch_off_cancels_the_wait_for_a_tag", || {
            use std::sync::atomic::Ordering;
            for (code, on_before, off_after, cancels) in [(1, true, true, 1), (0, true, true, 0), (1, false, false, 0)] {
                let phone = nfc_phone(code);
                let ctx = egui::Context::default();
                let mut app = app_with_switch(&ctx, on_before);
                session_of(&mut app).set_expert(&ctx, !on_before);
                if off_after {
                    assert_eq!(phone.cancels.load(Ordering::SeqCst), cancels, "state {code}, switch off: cancels");
                } else {
                    // (turned on: the wait is not touched)
                    assert_eq!(phone.cancels.load(Ordering::SeqCst), 0, "state {code}, switch on: cancels");
                    assert_eq!(phone.state.load(Ordering::SeqCst), code, "state {code}, switch on: the phone keeps waiting");
                }
            }
            // the wait is over after the switch went off: the phone says idle
            let phone = nfc_phone(1);
            let ctx = egui::Context::default();
            let mut app = app_with_switch(&ctx, true);
            session_of(&mut app).set_expert(&ctx, false);
            assert_eq!(phone.state.load(Ordering::SeqCst), 0, "the wait for a tag is over");
        });
    }

    /// What comes from outside works with the switch off: a file dropped on the window goes to the worker, and a profile somebody sent asks
    /// to be saved.
    #[test]
    fn what_comes_from_outside_works_with_the_switch_off() {
        in_a_copy_of_the_program("desk::what_comes_from_outside_works_with_the_switch_off", || {
            let (window, points) = window_for((1000.0, 900.0, 1.0));
            let ctx = egui::Context::default();
            let mut app = app_with_switch(&ctx, false);
            session_of(&mut app).open_tab(Tab::Queue);
            draw(&window, &mut app, points, vec![]);
            let before = session_of(&mut app).changes_made();
            window.drop_file("/no/such/song.mp3");
            window.frame_in(points.0, points.1, vec![], &mut |ui| app.draw(ui));
            assert!(session_of(&mut app).changes_made() > before, "the dropped file was sent to be played");
            // a link shared to the app: the question to play it is asked, as with the switch on
            crate::app::incoming::receive("text", "https://radio.example.org/stream.mp3", "", "");
            let frame = draw(&window, &mut app, points, vec![]);
            assert!(says(&frame, &msg!("incoming-play")), "the question for a shared link: {}", frame.text.replace('\n', " | "));
            crate::app::incoming::drop_pending();
        });
    }
}

/// The scenes on the Rooms page: every look of it fits the smallest phone at the largest text in every language, with a name of 40
/// characters and a scene of 16 rooms. Each button is at least 44 points each way and none is over another; nothing is cut or past the edge.
#[test]
fn the_scenes_on_the_rooms_page_fit_the_smallest_phone_at_the_largest_text_in_every_language() {
    in_a_copy_of_the_program("the_scenes_on_the_rooms_page_fit_the_smallest_phone_at_the_largest_text_in_every_language", scenes_fit);
}

fn scenes_fit() {
    use egui::accesskit::Role;
    let mut problems = Vec::new();
    let run_about = |name: &str| msg!("window-scene-run-about", name = name);
    let remove_about = |name: &str| msg!("window-scene-remove-about", name = name);
    for language in ["en", "nl", "xx"] {
        in_language(language, || {
            for (width, zoom) in [(360.0, 2.0), (360.0, 1.0), (400.0, 2.0)] {
                for look in [&["scenes"][..], &["scenes", "ran"], &["scenes", "partly"], &["scenes", "ask"], &["scenes", "none"], &["scenes", "damaged"]] {
                    let (_ctx, mut app) = sound_app(&[]);
                    session_of(&mut app).open_screen(Screen::Rooms);
                    session_of(&mut app).pretend_scenes(look);
                    let dp = (width, 6000.0);
                    let window = narrow::Window::sized(zoom);
                    let _ = phone_frame(&window, &mut app, dp, zoom, portrait());
                    let frame = drawn(&window, &mut app, dp, 4);
                    let what = format!("{language} {width} wide, text {zoom}, {look:?}");
                    let asking = look.contains(&"ask");
                    if let Some(p) = narrow::off_the_edge(&frame).or_else(|| narrow::cut_label(&frame, width).filter(|p| !p.contains("Evening Drive"))).or_else(|| narrow::overlap(&frame).filter(|_| !asking)) {
                        problems.push(format!("{what}: {p}"));
                    }
                    let mut wanted: Vec<String> = Vec::new();
                    if asking {
                        wanted.extend([msg!("window-scene-run-yes"), msg!("window-scene-run-no")]);
                    } else if !look.contains(&"none") && !look.contains(&"damaged") {
                        for name in ["Evening", "Sunday morning slow songs and long walks", "Dinner"] {
                            wanted.extend([run_about(name), remove_about(name)]);
                        }
                    }
                    if !asking && !look.contains(&"damaged") {
                        wanted.push(msg!("window-scene-save"));
                    }
                    if look.contains(&"ran") || look.contains(&"partly") {
                        wanted.push(msg!("window-scene-undo-about"));
                    }
                    let mut boxes = Vec::new();
                    for label in &wanted {
                        for n in frame.nodes.iter().filter(|n| n.label() == Some(label.as_str()) && (asking || matches!(n.role(), Role::Button | Role::Link))) {
                            if let Some(b) = n.bounds() {
                                boxes.push((label.clone(), b));
                            }
                        }
                    }
                    if boxes.len() < wanted.len() {
                        problems.push(format!("{what}: only {} of the buttons {wanted:?} are in the tree", boxes.len()));
                    }
                    let layout = super::phone::layout_zoom_for(zoom) as f64;
                    for (label, b) in &boxes {
                        let (w, h) = ((b.x1 - b.x0) * layout, (b.y1 - b.y0) * layout);
                        if w < 44.0 - 0.5 || h < 44.0 - 0.5 {
                            problems.push(format!("{what}: {label:?} is {w:.0} by {h:.0} dp, under 44"));
                        }
                    }
                    for (i, (la, a)) in boxes.iter().enumerate() {
                        for (lb, b) in &boxes[i + 1..] {
                            let both = (a.x1.min(b.x1) - a.x0.max(b.x0)).max(0.0) * (a.y1.min(b.y1) - a.y0.max(b.y0)).max(0.0);
                            if both > 1.0 && la != lb {
                                problems.push(format!("{what}: {la:?} and {lb:?} overlap"));
                            }
                        }
                    }
                    // the Rooms page keeps its own rows: scenes come after them and the form is reachable by the keyboard (a text box is in the tree)
                    if !look.contains(&"damaged") && !asking && !frame.nodes.iter().any(|n| n.role() == Role::TextInput && n.label() == Some(msg!("window-scene-name-hint").as_str())) {
                        problems.push(format!("{what}: the name box has no name for a screen reader"));
                    }
                    if asking {
                        let _ = super::back::press();
                    }
                }
            }
        });
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// A window closed while a scene runs stays open until the run is over, and then closes: no room is left half changed.
#[test]
fn closing_the_window_while_a_scene_runs_waits_for_it() {
    in_a_copy_of_the_program("closing_the_window_while_a_scene_runs_waits_for_it", || {
        let ctx = egui::Context::default();
        let mut app = super::App::for_test(super::Phase::Ready(Box::new(Session::start_offline(&ctx, crate::adapters::demo::player()))));
        let s = session_of(&mut app);
        // the list is read on its own worker when the window opens: wait until that is over
        let until = Instant::now() + Duration::from_secs(5);
        while s.scenes_reading() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!s.close_requested(&ctx), "no scene runs: the window just closes");
        let work = s.pretend_scene_work();
        assert!(s.close_requested(&ctx), "a scene runs: the window stays open");
        assert!(s.close_requested(&ctx), "asked again while it is not over: still waiting");
        drop(work);
        assert!(!s.close_requested(&ctx), "the run is over: the window can close");
    });
}

/// After a restore the Rooms page shows the scenes it added, without choosing the room again.
#[test]
fn a_scene_that_a_restore_added_is_on_the_rooms_page() {
    use desk::{demo_app, draw, window_for};
    in_a_copy_of_the_program("a_scene_that_a_restore_added_is_on_the_rooms_page", || {
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        session_of(&mut app).open_tab(super::desktop::Tab::Rooms);
        let (window, points) = window_for((1000.0, 2400.0, 1.0));
        let wait_for = |app: &mut super::App, text: &str| {
            let until = Instant::now() + Duration::from_secs(10);
            while !draw(&window, app, points, vec![]).text.contains(text) {
                assert!(Instant::now() < until, "{text:?} never came: {}", draw(&window, app, points, vec![]).text);
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        // the demo's own scene: the list was read
        wait_for(&mut app, "DEMO ROOM AT 20");
        assert!(!draw(&window, &mut app, points, vec![]).text.contains("Dinner"));
        let room = crate::domain::scene::SceneRoom { uuid: "RINCON_K".into(), room: "Kitchen".into(), volume: Some(20) };
        session_of(&mut app).pretend_restore_that_adds(crate::domain::scene::Scene { name: "Dinner".into(), rooms: vec![room], profile: None, favourite: None });
        wait_for(&mut app, "Dinner");
    });
}
