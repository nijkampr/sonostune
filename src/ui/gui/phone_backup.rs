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
                let most = (ui.ctx().content_rect().height() * 0.4).max(120.0);
                egui::ScrollArea::vertical().id_salt("backup-ask-list").max_height(most).auto_shrink([false, true]).show(ui, |ui| {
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
