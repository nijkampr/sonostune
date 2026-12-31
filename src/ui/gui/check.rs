//! "Check my system": the report on a page of its own. It runs on a worker thread, shows the text first, and
//! only puts it on the clipboard when the person clicks "Copy report". Nothing here talks to a speaker: the use
//! case in `app::check` does, and only reads.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::thread;

use eframe::egui::{self, RichText};

use super::theme::{mono, primary, toggle, ACCENT, INK, LINE, PAPER};
use crate::adapters::upnp::{UpnpEvents, UpnpSurvey};
use crate::adapters::store::FileStore;
use crate::app::check::{check_setup, REACH_WAIT};
use crate::domain::check::Report;
use crate::i18n::msg;

/// "Stats for nerds" on this page: it runs when the button is pressed, on a worker thread, and ends when the page is left.
enum Nerds {
    Idle,
    Running { rx: Receiver<Option<String>>, stop: Arc<AtomicBool> },
    Done(String),
    Failed,
}

impl Drop for Nerds {
    /// Leaving the page lets the worker know: it stops waiting and asks nothing more.
    fn drop(&mut self) {
        if let Nerds::Running { stop, .. } = self {
            stop.store(true, Ordering::SeqCst);
        }
    }
}

/// Where the stats look: the room of the page, else the demo's made-up speaker (a search is refused there), else every room that `find` finds.
fn nerds_addresses(room: Option<crate::domain::Player>, demo: bool, find: impl FnOnce() -> Option<Vec<String>>) -> Option<Vec<String>> {
    match room {
        Some(p) => Some(vec![p.address]),
        None if demo => Some(vec![crate::adapters::demo::player().address]),
        None => find(),
    }
}

pub(super) struct Page {
    /// The room the stats are for. None: every room that is found.
    room: Option<crate::domain::Player>,
    nerds: Nerds,
    /// The person copied the stats, or asked to and the clipboard did not take them.
    nerds_copied: bool,
    nerds_copy_failed: bool,
    rx: Receiver<String>,
    /// The report as text, once it is ready.
    text: Option<String>,
    /// The worker ended without a report.
    failed: bool,
    /// The person copied it.
    copied: bool,
    /// The person asked to copy it and the clipboard did not take it.
    copy_failed: bool,
}

impl Page {
    /// Look at the real network in the background.
    /// `as_device` is for a picture of the phone's page made on a computer: the report is worded for that device.
    pub(super) fn start(ctx: &egui::Context, as_device: Option<crate::domain::check::Device>, room: Option<crate::domain::Player>) -> Page {
        let mut page = Page::start_with(ctx, move || {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            let mut report = check_setup(&UpnpSurvey, &|address| Box::new(UpnpEvents::new(address)), REACH_WAIT, &FileStore::open(), now, crate::adapters::clock::local_offset());
            if let Some(device) = as_device {
                report.device = device;
            }
            report
        });
        page.room = room;
        page
    }

    /// Make the report with `make` in the background.
    pub(super) fn start_with(ctx: &egui::Context, make: impl FnOnce() -> Report + Send + 'static) -> Page {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let _ = tx.send(make().text());
            ctx.request_repaint();
        });
        Page { room: None, nerds: Nerds::Idle, nerds_copied: false, nerds_copy_failed: false, rx, text: None, failed: false, copied: false, copy_failed: false }
    }

    /// Take the stats for nerds in the background, with `make` (which ends early when the flag is set and gives nothing then).
    fn start_nerds_with(&mut self, ctx: &egui::Context, make: impl FnOnce(&Arc<AtomicBool>) -> Option<String> + Send + 'static) {
        if matches!(self.nerds, Nerds::Running { .. }) {
            return;
        }
        let (tx, rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let (flag, ctx) = (stop.clone(), ctx.clone());
        thread::spawn(move || {
            let _ = tx.send(make(&flag));
            ctx.request_repaint();
        });
        self.nerds = Nerds::Running { rx, stop };
        self.nerds_copied = false;
        self.nerds_copy_failed = false;
    }

    /// The real speakers of the room (or of every room found), asked twice. Reads only.
    fn start_nerds(&mut self, ctx: &egui::Context) {
        let room = self.room.clone();
        self.start_nerds_with(ctx, move |stop| {
            let addresses = nerds_addresses(room, crate::adapters::demo::active(), || crate::app::ports::Network::find(&crate::adapters::upnp::UpnpNetwork).ok().map(|found| found.into_iter().map(|p| p.address).collect()))?;
            let report = crate::app::nerds::nerds(&crate::adapters::upnp::UpnpWire, &crate::app::nerds::StopFlag::new(stop.clone()), &addresses).ok()?;
            // the page was left: nobody is waiting for it
            (!report.stopped).then(|| crate::app::phone_mic::with_facts(report.text(), crate::app::phone_mic::phone().map(|p| p.as_ref() as &dyn crate::app::phone_mic::PhoneMic)))
        });
    }

    fn poll_nerds(&mut self) {
        let Nerds::Running { rx, .. } = &self.nerds else { return };
        match rx.try_recv() {
            Ok(Some(t)) => self.nerds = Nerds::Done(t),
            Ok(None) | Err(TryRecvError::Disconnected) => self.nerds = Nerds::Failed,
            Err(TryRecvError::Empty) => {}
        }
    }

    /// The stats: the button, then while it runs a spinner, then the numbers in a box of their own with a button that copies them.
    fn nerds_ui(&mut self, ui: &mut egui::Ui, phone: bool) {
        use super::phone_widgets as w;
        self.poll_nerds();
        let running = matches!(self.nerds, Nerds::Running { .. });
        ui.add_space(12.0);
        let label = msg!("window-check-nerds");
        let pressed = if phone { w::button(ui, &label).clicked() } else { ui.add_enabled(!running, egui::Button::new(label.as_str())).clicked() };
        if pressed && !running {
            self.start_nerds(ui.ctx());
        }
        match &self.nerds {
            Nerds::Idle => {}
            Nerds::Running { .. } => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.add(egui::Label::new(RichText::new(msg!("window-check-nerds-working")).color(PAPER)).wrap());
                });
            }
            Nerds::Failed => {
                ui.add(egui::Label::new(RichText::new(msg!("window-check-nerds-failed")).color(PAPER)).wrap());
            }
            Nerds::Done(text) => {
                let text = text.clone();
                ui.add_space(8.0);
                egui::Frame::new().fill(INK).stroke(egui::Stroke::new(1.0, LINE)).inner_margin(egui::Margin::same(if phone { 10 } else { 8 })).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if phone {
                        ui.add(egui::Label::new(RichText::new(text.as_str()).monospace().size(12.0).color(PAPER)).wrap().selectable(false));
                    } else {
                        ui.add(egui::TextEdit::multiline(&mut text.as_str()).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY).frame(egui::Frame::NONE));
                    }
                });
                ui.add_space(8.0);
                let copy = if phone { w::button(ui, &msg!("window-check-nerds-copy")).clicked() } else { primary(ui, &msg!("window-check-nerds-copy"), true).clicked() };
                if copy {
                    self.nerds_copied = super::field::copy(ui.ctx(), &text);
                    self.nerds_copy_failed = !self.nerds_copied;
                }
                if self.nerds_copied {
                    ui.label(RichText::new(msg!("window-check-copied")).color(PAPER));
                }
                if self.nerds_copy_failed {
                    ui.add(egui::Label::new(RichText::new(msg!("window-check-nerds-not-copied")).color(PAPER)).wrap());
                }
            }
        }
    }

    /// Pick up the report when it has arrived.
    fn poll(&mut self) {
        if self.text.is_none() && !self.failed {
            match self.rx.try_recv() {
                Ok(t) => self.text = Some(t),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => self.failed = true,
            }
        }
    }

    /// Put the report on the clipboard and note whether it got there. Called only when the person clicks, and only once there is a report.
    /// "Copied" is said only when the clipboard took it.
    fn copy(&mut self, ctx: &egui::Context) {
        let Some(text) = self.text.clone() else { return };
        self.copied = super::field::copy(ctx, &text);
        self.copy_failed = !self.copied;
    }

    /// True once there is something to see (for the screenshot helper).
    pub(super) fn is_done(&mut self) -> bool {
        self.poll();
        self.text.is_some() || self.failed
    }

    /// The page on the phone, under the heading the window keeps at the top and with the way back there: the report is shown before anything
    /// is copied, and only the button copies it.
    pub(super) fn phone_ui(&mut self, ui: &mut egui::Ui) {
        use super::phone_widgets as w;
        self.poll();
        if self.failed {
            ui.label(super::theme::prose(msg!("window-phone-check-failed")).color(PAPER));
        } else if self.text.is_none() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.add(egui::Label::new(super::theme::prose(msg!("window-check-working")).color(PAPER)).wrap());
            });
        }
        let Some(text) = self.text.clone() else { return };
        ui.label(super::theme::prose_sized(msg!("window-phone-check-hint", device = super::phone_widgets::Size::device_key(ui)), 12.0).color(super::theme::MUTED));
        ui.add_space(8.0);
        egui::Frame::new().fill(INK).stroke(egui::Stroke::new(1.0, LINE)).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(RichText::new(text.as_str()).monospace().size(12.0).color(PAPER)).wrap().selectable(false));
        });
        ui.add_space(8.0);
        if w::button(ui, &msg!("window-check-copy")).clicked() {
            self.copy(ui.ctx());
        }
        if self.copied {
            ui.label(super::theme::prose_sized(msg!("window-check-copied"), 12.0).color(PAPER));
        }
        if self.copy_failed {
            ui.add(egui::Label::new(super::theme::prose_sized(msg!("window-check-not-copied"), 12.0).color(PAPER)).wrap());
        }
        self.nerds_ui(ui, true);
    }

    /// Draw the page. True when the person chose to go back.
    /// The page is one scroll, and Back stands under it: it is in view in every state, however long the report and the stats are.
    pub(super) fn ui(&mut self, ui: &mut egui::Ui) -> bool {
        self.poll();
        let mut back = false;
        egui::Panel::bottom("check-back").frame(egui::Frame::new()).show_separator_line(false).show(ui, |ui| {
            ui.add_space(8.0);
            if toggle(ui, &msg!("window-check-back"), false).clicked() {
                back = true;
            }
        });
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            super::title(ui);
            ui.label(mono(msg!("window-check-title")).color(ACCENT));
            ui.add_space(8.0);
            if self.failed {
                ui.label(RichText::new(msg!("window-check-failed")).color(PAPER));
            } else if self.text.is_none() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(msg!("window-check-working")).color(PAPER));
                });
            }
            if let Some(text) = self.text.clone() {
                ui.label(RichText::new(msg!("window-check-hint")).color(PAPER));
                ui.add_space(8.0);
                // the report, read-only: the person sees what would be copied before it is
                egui::Frame::new().fill(INK).stroke(egui::Stroke::new(1.0, LINE)).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
                    ui.add(egui::TextEdit::multiline(&mut text.as_str()).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY).frame(egui::Frame::NONE));
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if primary(ui, &msg!("window-check-copy"), true).clicked() {
                        self.copy(ui.ctx());
                    }
                    if self.copied {
                        ui.label(RichText::new(msg!("window-check-copied")).color(PAPER));
                    }
                    if self.copy_failed {
                        ui.label(RichText::new(msg!("window-check-not-copied")).color(PAPER));
                    }
                });
                self.nerds_ui(ui, false);
            }
        });
        back
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeEvents, FakePairing, FakeSurvey, FakeUnit};
    use crate::app::ports::Described;
    use std::time::{Duration, Instant};
    use crate::ui::gui::{phone::narrow, App, Phase};

    fn report() -> Report {
        let described = Described { unit: "RINCON_5CAAFD1A2B3C01400".into(), room: "Den".into(), model: "Sonos Beam".into(), software: "1.0".into() };
        let unit = FakeUnit { address: "192.168.1.49:1400".into(), described: Some(described), pairing: FakePairing::UpnpOff };
        let events = FakeEvents::new(Duration::from_secs(1));
        crate::app::check::check(&FakeSurvey::with(vec![unit]), &move |_| Box::new(events.clone()), Duration::from_millis(20))
    }

    fn wait_for(p: &mut Page) {
        let end = Instant::now() + Duration::from_secs(5);
        while !p.is_done() && Instant::now() < end {
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn stats_without_a_room_look_at_the_demos_speaker_and_never_search_in_the_demo() {
        let room = crate::domain::Player::new("10.0.0.5", "RINCON_X", "Den");
        let never = || -> Option<Vec<String>> { panic!("a search in the demo is refused: it must not be started") };
        assert_eq!(nerds_addresses(None, true, never), Some(vec![crate::adapters::demo::player().address]));
        assert_eq!(nerds_addresses(Some(room.clone()), true, never), Some(vec!["10.0.0.5".to_string()]), "a chosen room is the room");
        assert_eq!(nerds_addresses(Some(room), false, never), Some(vec!["10.0.0.5".to_string()]));
        assert_eq!(nerds_addresses(None, false, || Some(vec!["a".into(), "b".into()])), Some(vec!["a".to_string(), "b".to_string()]), "no room, no demo: every room found");
        assert_eq!(nerds_addresses(None, false, || None), None, "a search that fails gives no stats");
    }

    #[test]
    fn the_report_is_there_to_see_before_anything_is_copied() {
        let mut p = Page::start_with(&egui::Context::default(), report);
        let ctx = egui::Context::default();
        p.copy(&ctx);
        assert!(!p.copied && !p.copy_failed, "nothing to copy before the report is ready");
        wait_for(&mut p);
        let shown = p.text.clone().expect("a report");
        assert!(shown.contains("Den") && shown.contains("192.168.1.x") && !shown.contains("RINCON") && !shown.contains("1400"), "{shown}");
        assert!(!p.copied, "seen, not copied");
        // only the click copies, and it copies exactly what is shown
        p.copy(&ctx);
        assert!(p.copied && !p.copy_failed);
        let copied: Vec<String> = ctx.output(|o| o.commands.iter().filter_map(|c| if let egui::OutputCommand::CopyText(t) = c { Some(t.clone()) } else { None }).collect());
        assert_eq!(copied, vec![shown]);
    }

    #[test]
    fn the_stats_come_when_the_button_is_pressed_and_are_copied_as_shown() {
        let ctx = egui::Context::default();
        let mut p = Page::start_with(&ctx, report);
        assert!(matches!(p.nerds, Nerds::Idle), "nothing is looked at before the button");
        p.start_nerds_with(&ctx, |_| Some("Stats for nerds\nNo errors seen.".to_string()));
        let end = Instant::now() + Duration::from_secs(5);
        while !matches!(p.nerds, Nerds::Done(_)) && Instant::now() < end {
            p.poll_nerds();
            thread::sleep(Duration::from_millis(10));
        }
        let Nerds::Done(shown) = &p.nerds else { panic!("no stats") };
        assert!(shown.contains("No errors seen"));
        let shown = shown.clone();
        assert!(super::super::field::copy(&ctx, &shown));
    }

    #[test]
    fn stats_that_cannot_be_made_say_so() {
        let ctx = egui::Context::default();
        let mut p = Page::start_with(&ctx, report);
        p.start_nerds_with(&ctx, |_| None);
        let end = Instant::now() + Duration::from_secs(5);
        while matches!(p.nerds, Nerds::Running { .. }) && Instant::now() < end {
            p.poll_nerds();
            thread::sleep(Duration::from_millis(10));
        }
        assert!(matches!(p.nerds, Nerds::Failed));
    }

    #[test]
    fn leaving_the_page_stops_the_stats() {
        let ctx = egui::Context::default();
        let mut p = Page::start_with(&ctx, report);
        let (told, heard) = channel();
        p.start_nerds_with(&ctx, move |stop| {
            let end = Instant::now() + Duration::from_secs(5);
            while !stop.load(Ordering::SeqCst) && Instant::now() < end {
                thread::sleep(Duration::from_millis(5));
            }
            let _ = told.send(stop.load(Ordering::SeqCst));
            None
        });
        drop(p);
        assert_eq!(heard.recv_timeout(Duration::from_secs(3)), Ok(true), "the worker was told to stop");
    }

    #[test]
    fn the_button_does_not_start_a_second_look_while_one_runs() {
        let ctx = egui::Context::default();
        let mut p = Page::start_with(&ctx, report);
        let count = Arc::new(std::sync::atomic::AtomicU32::new(0));
        for _ in 0..3 {
            let c = count.clone();
            p.start_nerds_with(&ctx, move |stop| {
                c.fetch_add(1, Ordering::SeqCst);
                while !stop.load(Ordering::SeqCst) {
                    thread::sleep(Duration::from_millis(5));
                }
                None
            });
        }
        thread::sleep(Duration::from_millis(100));
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_clipboard_that_refuses_is_not_called_copied() {
        struct Refuses;
        impl crate::app::phone_text::PhoneText for Refuses {
            fn copy(&self, _: &str) -> bool {
                false
            }
            fn paste(&self) -> Option<String> {
                None
            }
            fn restart_keyboard(&self) {}
        }
        let mut p = Page::start_with(&egui::Context::default(), report);
        wait_for(&mut p);
        super::super::field::TEST_PHONE.with(|t| *t.borrow_mut() = Some(std::sync::Arc::new(Refuses)));
        p.copy(&egui::Context::default());
        super::super::field::TEST_PHONE.with(|t| *t.borrow_mut() = None);
        assert!(!p.copied && p.copy_failed);
    }

    #[test]
    fn a_worker_that_ends_without_a_report_is_said_so_and_there_is_nothing_to_copy() {
        let mut p = Page::start_with(&egui::Context::default(), || panic!("the check crashed"));
        wait_for(&mut p);
        assert!(p.failed && p.text.is_none());
        p.copy(&egui::Context::default());
        assert!(!p.copied && !p.copy_failed);
    }

    /// The page as a window draws it, not drawn from the session: a page, held with the sender that keeps its report "not there yet".
    fn page_in(text: Option<&str>, failed: bool, nerds: Nerds) -> (std::sync::mpsc::Sender<String>, Page) {
        let (tx, rx) = channel();
        let page = Page { room: None, nerds, nerds_copied: false, nerds_copy_failed: false, rx, text: text.map(str::to_string), failed, copied: false, copy_failed: false };
        (tx, page)
    }

    /// What four speakers' stats come to: 60 lines.
    fn long_stats() -> String {
        (0..60).map(|i| format!("Speaker {} line {i}: asked twice, answered twice, no restarts and no errors seen at all", i % 4)).collect::<Vec<_>>().join("\n")
    }

    fn long_report() -> String {
        (0..30).map(|i| format!("Room {i}: a Sonos speaker that answers, and nothing the person must do about it")).collect::<Vec<_>>().join("\n")
    }

    /// The windows the page is drawn in: the smallest the app allows, the default, a short one and a small phone.
    const WINDOWS: [(f32, f32); 5] = [(400.0, 560.0), (640.0, 860.0), (640.0, 720.0), (360.0, 640.0), (360.0, 560.0)];

    /// Draw the page in `window` a few times and give the last frame.
    fn settle(window: &narrow::Window, app: &mut App, size: (f32, f32), events: Vec<egui::Event>) -> narrow::Frame {
        let mut frame = window.frame_in(size.0, size.1, events, &mut |ui| app.draw(ui));
        for _ in 0..3 {
            frame = window.frame_in(size.0, size.1, vec![], &mut |ui| app.draw(ui));
        }
        frame
    }

    fn page_of(app: &mut App) -> &mut Page {
        match &mut app.phase {
            Phase::Check(p) => p,
            _ => panic!("not the check page"),
        }
    }

    /// The place of the word `word` that comes last on the page.
    fn word_at(frame: &narrow::Frame, word: &str) -> Option<egui::Rect> {
        let mut found = frame.words.iter().filter(|(_, t)| t.to_uppercase() == word.to_uppercase()).map(|(r, _)| *r);
        found.next_back()
    }

    /// Every state of the page, as `(what it is, the page)`; the sender keeps a page that is still working working.
    fn states() -> Vec<(String, std::sync::mpsc::Sender<String>, Page)> {
        let mut all = Vec::new();
        let mut add = |what: &str, (tx, mut page): (std::sync::mpsc::Sender<String>, Page), copied: bool, not_copied: bool, nerds_copied: bool, nerds_not_copied: bool| {
            page.copied = copied;
            page.copy_failed = not_copied;
            page.nerds_copied = nerds_copied;
            page.nerds_copy_failed = nerds_not_copied;
            all.push((what.to_string(), tx, page));
        };
        add("working", page_in(None, false, Nerds::Idle), false, false, false, false);
        add("failed", page_in(None, true, Nerds::Idle), false, false, false, false);
        let report = long_report();
        add("report", page_in(Some(&report), false, Nerds::Idle), false, false, false, false);
        add("report, copied", page_in(Some(&report), false, Nerds::Idle), true, false, false, false);
        add("report, not copied", page_in(Some(&report), false, Nerds::Idle), false, true, false, false);
        let running = || {
            let (_tx, rx) = channel();
            Nerds::Running { rx, stop: Arc::new(AtomicBool::new(false)) }
        };
        add("stats running", page_in(Some(&report), false, running()), false, false, false, false);
        add("stats failed", page_in(Some(&report), false, Nerds::Failed), false, false, false, false);
        add("stats done", page_in(Some(&report), false, Nerds::Done(long_stats())), false, false, false, false);
        add("stats done, copied", page_in(Some(&report), false, Nerds::Done(long_stats())), true, false, true, false);
        add("stats done, not copied", page_in(Some(&report), false, Nerds::Done(long_stats())), false, true, false, true);
        all
    }

    #[test]
    fn back_is_whole_in_the_window_in_every_state_of_the_page_and_the_stats_copy_can_be_pressed() {
        let _one_at_a_time = super::super::back::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut problems = Vec::new();
        for language in ["en", "nl"] {
            crate::i18n::tests::in_language(language, || {
                for size in WINDOWS {
                    for (what, _keep, page) in states() {
                        let window = narrow::Window::new();
                        let mut app = App::for_test(Phase::Check(page));
                        let frame = settle(&window, &mut app, size, vec![]);
                        let inside = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(size.0, size.1));
                        let back = msg!("window-check-back");
                        match word_at(&frame, &back) {
                            Some(r) if inside.contains_rect(r) => {}
                            other => problems.push(format!("{language} {size:?} {what}: Back is at {other:?}, the window is {inside:?}")),
                        }
                        // the stats' Copy: scrolled into view and pressed
                        if what.starts_with("stats done") {
                            let middle = egui::pos2(size.0 / 2.0, size.1 / 3.0);
                            window.frame_in(size.0, size.1, vec![egui::Event::PointerMoved(middle)], &mut |ui| app.draw(ui));
                            let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -100000.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE };
                            window.frame_in(size.0, size.1, vec![wheel], &mut |ui| app.draw(ui));
                            // the scroll glides: draw until the page stands still
                            let mut frame = settle(&window, &mut app, size, vec![]);
                            for _ in 0..200 {
                                let next = settle(&window, &mut app, size, vec![]);
                                let still = word_at(&next, &msg!("window-check-nerds-copy")) == word_at(&frame, &msg!("window-check-nerds-copy"));
                                frame = next;
                                if still {
                                    break;
                                }
                            }
                            let copy = msg!("window-check-nerds-copy");
                            let back_top = word_at(&frame, &back).map_or(size.1, |r| r.top());
                            match word_at(&frame, &copy) {
                                Some(r) if r.top() >= 0.0 && r.bottom() <= back_top => {
                                    page_of(&mut app).nerds_copied = false;
                                    let at = r.center();
                                    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
                                    for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)], vec![]] {
                                        window.frame_in(size.0, size.1, events, &mut |ui| app.draw(ui));
                                    }
                                    if !page_of(&mut app).nerds_copied {
                                        problems.push(format!("{language} {size:?} {what}: pressing the stats' Copy at {r:?} copied nothing"));
                                    }
                                }
                                other => problems.push(format!("{language} {size:?} {what}: the stats' Copy is at {other:?} with Back at {back_top}")),
                            }
                        }
                    }
                }
            });
        }
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }
}
