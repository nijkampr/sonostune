//! The body of the Backup page on the phone (#280): the two buttons that open the phone's file picker, what is waiting while it is open, and
//! the question before anything is put back, with what would change. This file draws and says which button was pressed; what the buttons do
//! (the picker, the use cases, the refusals) is in `panel/phone_backup.rs`.

use eframe::egui;

use super::phone_widgets as w;
use super::theme::{prose, prose_sized, ACCENT, INK, LINE, PAPER};
use crate::i18n::msg;

/// What the page shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum View<'a> {
    /// The two buttons. A button that is dimmed does nothing; `why` says why one is (a measurement, the rules), under the buttons.
    Idle { save: bool, open: bool, why: Option<&'a str> },
    /// Something is going on and nothing can be pressed: the words say what, and a spinner shows it is not stuck.
    Working(&'a str),
    /// The question: what putting the backup back would change, and yes or no. `can_apply` is false when there is nothing to write, or the
    /// answer yes is held back for the reason in `why`.
    Ask { text: &'a str, can_apply: bool, why: Option<&'a str> },
}

/// What was pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    Save,
    Open,
    Yes,
    No,
}

/// Draw the page. The button that was pressed, if any.
pub fn page(ui: &mut egui::Ui, view: &View) -> Option<Press> {
    let mut pressed = None;
    match view {
        View::Idle { save, open, why } => {
            w::note(ui, &msg!("window-phone-backup-intro"));
            ui.add_space(14.0);
            if ui.add_enabled_ui(*save, |ui| w::button(ui, &msg!("window-phone-backup-save"))).inner.clicked() {
                pressed = Some(Press::Save);
            }
            ui.add_space(4.0);
            w::note(ui, &msg!("window-phone-backup-save-note"));
            ui.add_space(18.0);
            if ui.add_enabled_ui(*open, |ui| w::button(ui, &msg!("window-phone-backup-open"))).inner.clicked() {
                pressed = Some(Press::Open);
            }
            ui.add_space(4.0);
            w::note(ui, &msg!("window-phone-backup-open-note"));
            if let Some(why) = why {
                reason(ui, why);
            }
        }
        View::Working(words) => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.add(egui::Label::new(prose(words).color(PAPER)).wrap());
            });
        }
        View::Ask { text, can_apply, why } => {
            ui.add(egui::Label::new(prose(msg!("window-phone-backup-ask")).color(PAPER)).wrap());
            ui.add_space(8.0);
            // the list, read-only: the person sees what would change before the answer
            egui::Frame::new().fill(INK).stroke(egui::Stroke::new(1.0, LINE)).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                // a long list scrolls in its own box: the answers stay near, not at the end of a very long page
                let most = (ui.ctx().content_rect().height() * 0.3).max(100.0);
                long_list(ui, egui::ScrollArea::vertical().max_height(most).auto_shrink([false, true]), text, |ui| {
                    ui.add(egui::Label::new(egui::RichText::new(*text).monospace().size(12.0).color(PAPER)).wrap().selectable(false));
                });
            });
            ui.add_space(12.0);
            // the safe answer first and filled, as in the other questions of the phone
            if w::button_filled(ui, &msg!("window-phone-backup-no")).clicked() {
                pressed = Some(Press::No);
            }
            ui.add_space(8.0);
            if ui.add_enabled_ui(*can_apply, |ui| w::button(ui, &msg!("window-phone-backup-yes"))).inner.clicked() {
                pressed = Some(Press::Yes);
            }
            if let Some(why) = why {
                reason(ui, why);
            }
        }
    }
    pressed
}

/// What `long_list` remembers about one list between passes.
#[derive(Clone, PartialEq)]
struct LongList {
    /// The list's text, hashed: a new text is a new question.
    text: u64,
    /// The last pass it was drawn in: one that was skipped means the question was closed and opened again.
    pass: u64,
    /// The box's width and the window's height, in whole pixels.
    size: (i32, i32),
    /// The end of the list has been in view since the text or the size last changed.
    seen_end: bool,
}

/// A list in a box that scrolls (the phone's page and the computer's window ask the same question the same way). When the content is
/// taller than the box, one line under it says so, until the end of the list has been in view. `key` is the list's text. A new text,
/// and the same text shown again (it was not drawn in the pass before: the question was closed and opened), start at the top and have
/// not been seen to their end. A window of another size (the phone turned, a bar showing) keeps the place in the list and only asks
/// for the end to be seen again, which counts at once when it is in view. Nothing is said when it all fits. The box has one fixed id
/// and the list's state is one small entry in egui's temporary memory, so nothing piles up while a window is dragged.
/// The state is kept under the id of the `ui` it is shown in, and the box's id is fixed: two of these in one `ui` would share both, so each goes in its own (a frame or a `ui.scope`).
pub(super) fn long_list(ui: &mut egui::Ui, area: egui::ScrollArea, key: &str, add: impl FnOnce(&mut egui::Ui)) {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hasher);
    let (pass, screen) = (ui.ctx().cumulative_pass_nr(), ui.ctx().content_rect().size());
    let size = (ui.available_width().round() as i32, screen.y.round() as i32);
    let memory = ui.scope_id().with("long-list");
    let before = ui.data(|d| d.get_temp::<LongList>(memory)).filter(|s| s.text == hasher.finish() && pass <= s.pass + 1);
    let fresh = before.is_none();
    let mut state = before.unwrap_or(LongList { text: hasher.finish(), pass, size, seen_end: false });
    if state.size != size {
        state.size = size;
        state.seen_end = false;
    }
    state.pass = pass;
    let area = if fresh { area.vertical_scroll_offset(0.0) } else { area };
    let out = area.id_salt("long-list").show(ui, add);
    let overflows = out.content_size.y > out.inner_rect.height() + 1.0;
    if out.state.clamped_offset().y + out.inner_rect.height() >= out.content_size.y - 1.0 {
        state.seen_end = true;
    }
    ui.data_mut(|d| d.insert_temp(memory, state.clone()));
    if overflows && !state.seen_end {
        reason(ui, &msg!("window-backup-list-longer"));
    }
}

/// Why a button is dimmed, in words, under the buttons.
fn reason(ui: &mut egui::Ui, why: &str) {
    ui.add_space(8.0);
    ui.add(egui::Label::new(prose_sized(why, 12.0).color(ACCENT)).wrap());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::tests::in_language;
    use crate::ui::gui::phone::narrow;

    const LIST: &str = "Living room: volume from 20 to 33\nLiving room: sub from 0 to 2\nAdd the alarm: 07:30 on weekdays in Living room, volume 25\nAdd the profile 'evening'\nPinned rooms become: Kitchen\nAutomatic rules: put back 1 (you have 0 now)\nswitch on\ntv 22:00-07:00 late\nNothing else is put back.";

    fn idle() -> View<'static> {
        View::Idle { save: true, open: true, why: None }
    }

    fn ask() -> View<'static> {
        View::Ask { text: LIST, can_apply: true, why: None }
    }

    fn press_at(window: &narrow::Window, width: f32, view: &View, at: egui::Pos2) -> Option<Press> {
        let mut got = None;
        let b = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        for events in [vec![egui::Event::PointerMoved(at)], vec![b(true)], vec![b(false)], vec![]] {
            window.frame_at(width, events, &mut |ui| {
                if let Some(p) = page(ui, view) {
                    got = Some(p);
                }
            });
        }
        got
    }

    #[test]
    fn the_idle_page_says_what_a_backup_is_and_has_two_buttons_for_a_finger() {
        in_language("en", || {
            let window = narrow::Window::new();
            let frame = narrow::settled(&window, 400.0, &mut |ui| {
                page(ui, &idle());
            });
            for words in ["one file with the settings of every room", "save a backup", "put a backup back", "Nothing on a speaker changes", "nothing changes until you say yes"] {
                assert!(frame.text.to_lowercase().contains(&words.to_lowercase()), "{words} in {:?}", frame.text);
            }
            assert_eq!(frame.pressable.len(), 2);
            assert!(frame.pressable.iter().all(|r| r.height() >= 48.0), "{:?}", frame.pressable);
        });
    }

    #[test]
    fn a_press_on_a_button_says_which_and_a_dimmed_button_says_nothing() {
        let window = narrow::Window::new();
        let frame = narrow::settled(&window, 400.0, &mut |ui| {
            page(ui, &idle());
        });
        assert_eq!(press_at(&window, 400.0, &idle(), frame.pressable[0].center()), Some(Press::Save));
        assert_eq!(press_at(&window, 400.0, &idle(), frame.pressable[1].center()), Some(Press::Open));
        let dimmed = View::Idle { save: false, open: false, why: Some("Wait.") };
        let frame = narrow::settled(&window, 400.0, &mut |ui| {
            page(ui, &dimmed);
        });
        for r in &frame.pressable {
            assert_eq!(press_at(&window, 400.0, &dimmed, r.center()), None, "a dimmed button opens nothing");
        }
        assert!(frame.text.contains("Wait."), "the reason is in words: {:?}", frame.text);
        // only one is dimmed
        let only_open = View::Idle { save: true, open: false, why: None };
        let frame = narrow::settled(&window, 400.0, &mut |ui| {
            page(ui, &only_open);
        });
        assert_eq!(press_at(&window, 400.0, &only_open, frame.pressable[0].center()), Some(Press::Save));
        assert_eq!(press_at(&window, 400.0, &only_open, frame.pressable[1].center()), None);
    }

    #[test]
    fn the_question_shows_what_would_change_before_the_answers_and_says_no_first() {
        in_language("en", || {
            let window = narrow::Window::new();
            let frame = narrow::settled(&window, 400.0, &mut |ui| {
                page(ui, &ask());
            });
            let at = |text: &str| frame.words.iter().position(|(_, t)| t.to_lowercase().contains(&text.to_lowercase())).unwrap_or_else(|| panic!("no {text} in {:?}", frame.words));
            // the list comes before both answers
            let list = at("Living");
            assert!(list < at("cancel") && list < at("put it back"), "{:?}", frame.words);
            assert!(frame.text.contains("Nothing has changed yet"), "{:?}", frame.text);
            assert_eq!(frame.pressable.len(), 2);
            assert_eq!(press_at(&window, 400.0, &ask(), frame.pressable[0].center()), Some(Press::No));
            assert_eq!(press_at(&window, 400.0, &ask(), frame.pressable[1].center()), Some(Press::Yes));
        });
    }

    #[test]
    fn a_long_list_scrolls_in_its_own_box_so_the_answers_stay_in_reach_on_a_phone() {
        in_language("en", || {
            let many: String = (1..=50).map(|i| format!("Scenes: replace Scene number {i}: Living room at 100 and Kitchen at 100 play together.\n")).collect();
            let long = View::Ask { text: &many, can_apply: true, why: None };
            let window = narrow::Window::new();
            for height in [640.0, 780.0] {
                let frame = window.frame_in(narrow::WIDTH, height, vec![], &mut |ui| {
                    egui::Frame::new().inner_margin(egui::Margin::symmetric(narrow::PAGE_MARGIN as i8, 0)).show(ui, |ui| {
                        page(ui, &long);
                    });
                });
                let answers: Vec<_> = frame.pressable.iter().filter(|r| r.width() > 100.0 && r.height() >= 48.0).collect();
                assert_eq!(answers.len(), 2, "{:?}", frame.pressable);
                assert!(answers.iter().all(|r| r.bottom() <= height), "both answers are on the screen of {height}: {answers:?}");
            }
        });
    }

    const HINT: &str = "The list is longer than this box";

    fn long_text() -> String {
        (1..=50).map(|i| format!("Scenes: replace Scene number {i}: Living room at 100 and Kitchen at 100 play together.\n")).collect()
    }

    #[test]
    fn the_phone_says_the_list_goes_on_only_when_it_does_and_the_buttons_stay_on_the_screen_at_every_text_size() {
        in_language("en", || {
            let (many, few) = (long_text(), "Living room: volume from 20 to 33".to_string());
            for (zoom, width, height) in [(1.0, 360.0, 640.0), (2.0, 240.0, 640.0 / 1.5)] {
                let window = narrow::Window::sized(zoom);
                for (text, says) in [(&many, true), (&few, false)] {
                    let view = View::Ask { text, can_apply: true, why: None };
                    let mut frame = None;
                    for _ in 0..3 {
                        frame = Some(window.frame_in(width, height, vec![], &mut |ui| {
                            egui::Frame::new().inner_margin(egui::Margin::symmetric(narrow::PAGE_MARGIN as i8, 0)).show(ui, |ui| {
                                page(ui, &view);
                            });
                        }));
                    }
                    let frame = frame.unwrap();
                    assert_eq!(frame.text.contains(HINT), says, "zoom {zoom}: {:?}", frame.text);
                    let answers: Vec<_> = frame.pressable.iter().filter(|r| r.width() > 100.0 && r.height() >= 48.0).collect();
                    assert_eq!(answers.len(), 2, "zoom {zoom}: {:?}", frame.pressable);
                    // at the largest text the question above and the line take much of the screen: the page is dragged a little (from the page, not the box)
                    let reach = if zoom > 1.5 { height * 1.25 } else { height };
                    assert!(answers.iter().all(|r| r.bottom() <= reach), "zoom {zoom}: both answers are within {reach} of a screen of {height}: {answers:?}");
                    if says {
                        // the box is still big enough to read in, and the page above it can be dragged
                        let list = frame.words.iter().find(|(_, t)| t.starts_with("Scenes: replace Scene number 1:")).map(|(r, _)| *r).unwrap();
                        assert!(list.top() > 20.0, "there is page above the box to start a drag on: {list:?}");
                        let boxed = frame.pressable.iter().find(|r| r.height() > 100.0 && r.width() < 20.0).map(|r| r.height());
                        assert!(boxed.is_none_or(|h| h >= 100.0), "{boxed:?}");
                    }
                }
            }
        });
    }

    #[test]
    fn the_line_about_a_longer_list_goes_away_once_the_end_has_been_seen_and_the_window_says_it_the_same_way() {
        in_language("en", || {
            let window = narrow::Window::new();
            let many = long_text();
            let draw = |events: Vec<egui::Event>| {
                // the computer's window: a box 320 high and 520 wide, the same helper
                window.frame_in(600.0, 900.0, events, &mut |ui| {
                    long_list(ui, egui::ScrollArea::vertical().max_height(320.0).max_width(520.0), &many, |ui| {
                        ui.add(egui::Label::new(many.as_str()).wrap());
                    });
                })
            };
            for _ in 0..3 {
                draw(vec![]);
            }
            assert!(draw(vec![]).text.contains(HINT));
            // scrolled to the end, in the box
            let at = egui::pos2(100.0, 100.0);
            for _ in 0..3 {
                draw(vec![egui::Event::PointerMoved(at), egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -5000.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE }]);
            }
            assert!(!draw(vec![]).text.contains(HINT), "seen to the end: no line any more");
            // a short list in the same box says nothing
            let few = "Living room: volume from 20 to 33";
            let frame = window.frame_in(600.0, 900.0, vec![], &mut |ui| {
                long_list(ui, egui::ScrollArea::vertical().max_height(320.0).max_width(520.0), few, |ui| {
                    ui.add(egui::Label::new(few).wrap());
                });
            });
            assert!(!frame.text.contains(HINT));
        });
    }

    #[test]
    fn the_line_comes_back_for_another_list_for_the_same_list_shown_again_and_for_a_box_of_another_size() {
        in_language("en", || {
            let window = narrow::Window::new();
            let (one, two) = (long_text(), long_text().replace("Scene number", "Another scene"));
            let draw = |text: &str, width: f32, height: f32, events: Vec<egui::Event>| {
                window.frame_in(width, height, events, &mut |ui| {
                    long_list(ui, egui::ScrollArea::vertical().max_height(320.0), text, |ui| {
                        ui.add(egui::Label::new(text).wrap());
                    });
                })
            };
            // a few frames, so a scroll area that is new has had its first look at the content
            let shown = |text: &str, width: f32, height: f32| {
                for _ in 0..3 {
                    draw(text, width, height, vec![]);
                }
                draw(text, width, height, vec![]).text.contains(HINT)
            };
            let to_end = |text: &str, width: f32, height: f32| {
                for _ in 0..4 {
                    draw(text, width, height, vec![egui::Event::PointerMoved(egui::pos2(100.0, 100.0)), egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -9000.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE }]);
                }
                // the scrolling of the wheel dies down before the next list is drawn
                for _ in 0..30 {
                    draw(text, width, height, vec![egui::Event::PointerGone]);
                }
                assert!(!draw(text, width, height, vec![]).text.contains(HINT), "seen to the end");
            };
            to_end(&one, 600.0, 900.0);
            // another list in the same place
            assert!(shown(&two, 600.0, 900.0), "a new list has not been seen");
            to_end(&two, 600.0, 900.0);
            // the same list in a smaller window (the phone turned)
            assert!(shown(&two, 500.0, 700.0), "a box of another size has not been seen to its end");
            to_end(&two, 500.0, 700.0);
            // the same list again after the question was closed (nothing drawn for a few passes)
            for _ in 0..3 {
                window.frame_in(500.0, 700.0, vec![], &mut |_| {});
            }
            assert!(shown(&two, 500.0, 700.0), "opened again: part of it is hidden again");
        });
    }

    #[test]
    fn a_small_resize_keeps_the_place_in_the_list_and_a_new_text_or_a_list_shown_again_starts_at_the_top() {
        in_language("en", || {
            let window = narrow::Window::new();
            let (one, two) = (long_text(), long_text().replace("Scene number", "Another scene"));
            // where the content starts: the higher it is, the further the list is scrolled
            let top = std::cell::Cell::new(0.0_f32);
            let draw = |text: &str, width: f32, height: f32, events: Vec<egui::Event>| {
                window.frame_in(width, height, events, &mut |ui| {
                    long_list(ui, egui::ScrollArea::vertical().max_height(320.0), text, |ui| {
                        top.set(ui.min_rect().top());
                        ui.add(egui::Label::new(text).wrap());
                    });
                });
                top.get()
            };
            // until the scrolling has died down: egui steps a fixed time for each frame (the test input has no time), so it is a number of frames, not of seconds
            let settle = |text: &str, width: f32, height: f32| {
                let (mut last, mut same) = (f32::NAN, 0);
                for _ in 0..2000 {
                    let now = draw(text, width, height, vec![egui::Event::PointerGone]);
                    same = if now == last { same + 1 } else { 0 };
                    last = now;
                    if same >= 5 {
                        break;
                    }
                }
                last
            };
            let wheel = |dy: f32| vec![egui::Event::PointerMoved(egui::pos2(100.0, 100.0)), egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, dy), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE }];
            let start = settle(&one, 600.0, 900.0);
            for _ in 0..3 {
                draw(&one, 600.0, 900.0, wheel(-300.0));
            }
            let halfway = settle(&one, 600.0, 900.0);
            assert!(halfway < start - 100.0, "scrolled down: {halfway} from {start}");
            // a window a few pixels smaller (a bar shows): the same place
            let after = settle(&one, 597.0, 880.0);
            assert!((after - halfway).abs() < 1.0, "the place is kept: {after} against {halfway}");
            // another text starts at the top
            assert!((settle(&two, 597.0, 880.0) - start).abs() < 1.0, "a new text starts at the top");
            for _ in 0..3 {
                draw(&two, 597.0, 880.0, wheel(-300.0));
            }
            assert!(settle(&two, 597.0, 880.0) < start - 100.0, "scrolled again");
            // the same text after the question was closed (nothing drawn for a few passes)
            for _ in 0..3 {
                window.frame_in(597.0, 880.0, vec![], &mut |_| {});
            }
            assert!((draw(&two, 597.0, 880.0, vec![]) - start).abs() < 1.0, "shown again: at the top");
        });
    }

    #[test]
    fn a_yes_that_is_held_back_does_nothing_and_says_why() {
        let held = View::Ask { text: LIST, can_apply: false, why: Some("A measurement is running.") };
        let window = narrow::Window::new();
        let frame = narrow::settled(&window, 400.0, &mut |ui| {
            page(ui, &held);
        });
        assert_eq!(press_at(&window, 400.0, &held, frame.pressable[1].center()), None);
        assert_eq!(press_at(&window, 400.0, &held, frame.pressable[0].center()), Some(Press::No), "no always works");
        assert!(frame.text.contains("A measurement is running."));
    }

    #[test]
    fn while_something_goes_on_nothing_can_be_pressed() {
        let window = narrow::Window::new();
        let frame = narrow::settled(&window, 400.0, &mut |ui| {
            page(ui, &View::Working("Reading the file."));
        });
        assert!(frame.pressable.is_empty(), "{:?}", frame.pressable);
        assert!(frame.text.contains("Reading the file."));
    }

    #[test]
    fn every_look_fits_every_phone_in_english_and_dutch_at_the_largest_text() {
        let long = "x ".repeat(300);
        // what a scene from a file does is a long line: wrapped, never cut off
        let scenes = "  Scenes: add 1, replace 1\n      New here: Evening with a long name of forty characters.: Living room at 100, Kitchen at 100, Bedroom at 100 and Study at 100 play together. Sound profile: a profile with a long name. Favourite: A favourite whose title is very long indeed.\n      You have now: Dinner: Living room at 20.\n      Replaced by the one in the backup: Dinner: Living room at 100 and Kitchen at 100 play together. Favourite: Loud Radio.\n      Left as they are: Quiet, Garden";
        let looks: Vec<(&str, View)> = vec![
            ("ask scenes", View::Ask { text: scenes, can_apply: true, why: None }),
            ("idle", idle()),
            ("idle held", View::Idle { save: false, open: false, why: Some("Nothing was put back. Automatic profiles are on, or still putting the sound back.") }),
            ("working", View::Working("Putting the backup back. Please wait, it takes a few seconds.")),
            ("ask", ask()),
            ("ask long", View::Ask { text: &long, can_apply: true, why: Some("A measurement is running, so nothing was put back.") }),
            ("ask empty", View::Ask { text: "Everything is already as it is in the backup. Nothing to change.", can_apply: false, why: None }),
        ];
        for (name, view) in &looks {
            let problems = narrow::everywhere(name, &mut |ui| {
                // inside the margin the window gives its page
                egui::Frame::new().inner_margin(egui::Margin::symmetric(narrow::PAGE_MARGIN as i8, 0)).show(ui, |ui| {
                    page(ui, view);
                });
            });
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        }
    }

    #[test]
    fn no_word_is_broken_in_two_on_the_phone_in_either_language() {
        for language in ["en", "nl"] {
            in_language(language, || {
                for (width, zoom, points) in narrow::sizes().into_iter().filter(|(w, _, _)| *w < crate::ui::gui::phone::PHONE_MAX_WIDTH) {
                    for view in [idle(), ask(), View::Working("Reading the file and the rooms. Nothing changes yet.")] {
                        let window = narrow::Window::sized(zoom);
                        let frame = narrow::settled(&window, points, &mut |ui| {
                            egui::Frame::new().inner_margin(egui::Margin::symmetric(narrow::PAGE_MARGIN as i8, 0)).show(ui, |ui| {
                                page(ui, &view);
                            });
                        });
                        if let Some(p) = narrow::broken_line(&frame) {
                            panic!("{language} {width} (text size {zoom}): {p}");
                        }
                    }
                }
            });
        }
    }
}
