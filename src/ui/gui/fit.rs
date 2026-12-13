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
use crate::domain::Sound;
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
    for language in ["en", "nl"] {
        in_language(language, || {
            for (width, zoom, points) in narrow::sizes() {
                for screen in SCREENS {
                    // the wide window is one page, whatever screen the phone was on
                    if points >= super::phone::PHONE_MAX_WIDTH && screen != Screen::Room {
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
