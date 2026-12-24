//! The list of More on the phone: the pages grouped under Speaker, This app and Measure, each row with the word that says what is behind it.
//! What is in the list and in which order comes from `phone::more_groups`; this file draws it, and says which row was pressed.

use eframe::egui;

use super::phone::{self, Facts, Offer, Screen};
use super::phone_widgets;

/// The list: a name over each group, then its rows. The rows that need the speaker are dimmed (and answer no press) while `speaker` is false.
/// The page that was pressed, if any.
#[cfg(test)]
pub fn list(ui: &mut egui::Ui, offer: Offer, facts: &Facts, speaker: bool) -> Option<Screen> {
    list_with_switch(ui, offer, facts, speaker, &[], None).0
}

/// The list with the switch "Expert settings" in it, without the pages in `left_out` (the computer's window has some of them as tabs). A group with no row left has no name either. The switch goes: after This app, and over the group of what the switch brings up (the Measure
/// group), so the switch stays where it is when it turns that group on. `switch` is whether it is on, with the line under it. The page that
/// was pressed, if any, and whether the switch was pressed.
pub fn list_with_switch(ui: &mut egui::Ui, offer: Offer, facts: &Facts, speaker: bool, left_out: &[Screen], switch: Option<(bool, &str)>) -> (Option<Screen>, bool) {
    let mut opened = None;
    let mut pressed = false;
    let mut drawn = switch.is_none();
    for (group, rows) in phone::more_groups(offer) {
        let rows: Vec<Screen> = rows.into_iter().filter(|s| !left_out.contains(s)).collect();
        if rows.is_empty() {
            continue;
        }
        if !drawn && group == phone::MoreGroup::Measure {
            pressed = expert_switch(ui, switch.is_some_and(|(on, _)| on), switch.map_or("", |(_, help)| help));
            drawn = true;
        }
        phone_widgets::group_label(ui, &group.name());
        for screen in rows {
            let working = speaker || !phone::needs_speaker(screen);
            let row = ui.add_enabled_ui(working, |ui| phone_widgets::list_row_with(ui, &screen.title(), &phone::more_value(screen, facts))).inner;
            if row.on_hover_text(screen.tip()).clicked() {
                opened = Some(screen);
            }
        }
    }
    if !drawn {
        pressed = expert_switch(ui, switch.is_some_and(|(on, _)| on), switch.map_or("", |(_, help)| help));
    }
    (opened, pressed)
}

/// The switch "Expert settings", with one line under it that says what it brings up on this device (`help`, in the reading type at 14 on 20, muted).
/// True when it was pressed (the caller turns it, keeps the choice and says nothing to the speaker).
fn expert_switch(ui: &mut egui::Ui, on: bool, help: &str) -> bool {
    use crate::i18n::msg;
    let pressed = phone_widgets::switch(ui, &msg!("window-expert-title"), on).clicked();
    ui.add_space(2.0);
    if !help.is_empty() {
        ui.add(egui::Label::new(super::theme::prose_sized(help, 14.0).line_height(Some(20.0)).color(super::theme::MUTED)).wrap());
    }
    pressed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::tests::in_language;
    use crate::ui::gui::phone::narrow;

    const ALL: Offer = Offer { favourites: true, automatic: true, measure: true, language: true, backup: true };

    fn facts() -> Facts {
        Facts { room: "Living room".into(), alarms: Some((2, 3)), rules: 3, language: "English".into() }
    }

    fn draw(window: &narrow::Window, width: f32, speaker: bool, events: Vec<egui::Event>, opened: &mut Option<Screen>) -> narrow::Frame {
        window.frame_at(width, events, &mut |ui| {
            if let Some(s) = list(ui, ALL, &facts(), speaker) {
                *opened = Some(s);
            }
        })
    }

    #[test]
    fn more_shows_the_groups_in_order_with_a_row_for_every_page_and_its_value() {
        in_language("en", || {
            let window = narrow::Window::new();
            let frame = narrow::settled(&window, 400.0, &mut |ui| {
                list(ui, ALL, &facts(), true);
            });
            let at = |text: &str| frame.words.iter().position(|(_, t)| t.eq_ignore_ascii_case(text)).unwrap_or_else(|| panic!("no {text} in {:?}", frame.words));
            let order = ["Speaker", "Rooms", "Alarms", "Favourites", "Say something", "Automatic profiles", "This app", "Language", "Backup", "Check my system", "Measure", "Measure the room"];
            let places: Vec<usize> = order.iter().map(|t| at(t)).collect();
            assert!(places.windows(2).all(|w| w[0] < w[1]), "the rows are in the order of the brief: {places:?} {:?}", frame.words);
            for value in ["Living room", "2 on", "3 rules", "English"] {
                at(value);
            }
            // the switch is drawn after the list by `expert_switch`, not as a row of it; no version
            for gone in ["expert", "version"] {
                assert!(!frame.text.to_lowercase().contains(gone), "{gone} is not in the rows of More");
            }
            // every row is as tall as a finger needs and as wide as the page
            assert_eq!(frame.pressable.len(), 9);
            assert!(frame.pressable.iter().all(|r| r.height() >= 48.0 && r.width() >= 399.0), "{:?}", frame.pressable);
        });
    }

    #[test]
    fn the_switch_is_right_after_this_app_with_its_help_in_the_reading_type_and_over_the_group_it_turns_on_and_a_press_is_answered() {
        for language in ["en", "nl"] {
            in_language(language, || {
                let window = narrow::Window::new();
                let help = crate::i18n::msg!("window-expert-help", parts = "one, two");
                let title = crate::i18n::msg!("window-expert-title");
                let mut switch_at = Vec::new();
                for on in [false, true] {
                    let frame = narrow::settled(&window, 400.0, &mut |ui| {
                        list_with_switch(ui, Offer { measure: on, ..ALL }, &facts(), true, &[], Some((on, &help)));
                    });
                    let y = |text: &str| frame.words.iter().find(|(_, t)| t.eq_ignore_ascii_case(text)).map(|(r, _)| r.center().y).unwrap_or_else(|| panic!("{language}: no {text:?} in {:?}", frame.words));
                    switch_at.push(y(&title));
                    // after This app (its last row, Check my system) and before the Measure group
                    assert!(y(&Screen::Check.title()) < y(&title), "{language}: {:?}", frame.words);
                    if on {
                        assert!(y(&title) < y(&crate::i18n::msg!("window-phone-group-measure")) && y(&title) < y(&Screen::Measure.title()), "{language}: the group it turns on is under it");
                    } else {
                        assert!(!frame.words.iter().any(|(_, t)| t.eq_ignore_ascii_case(&Screen::Measure.title())), "{language}");
                    }
                    // the help is a sentence in the reading type, not capitals: the text is there as it was written
                    assert!(frame.text.contains(&help), "{language}: one help line, {help:?}: {}", frame.text);
                }
                assert_eq!(switch_at[0], switch_at[1], "{language}: the switch does not move when it is turned");
                // a press returns true, and only a press
                let mut pressed = false;
                let frame = narrow::settled(&window, 400.0, &mut |ui| {
                    list_with_switch(ui, ALL, &facts(), true, &[], Some((false, &help)));
                });
                let at = frame.pressable.iter().find(|r| r.height() >= 48.0 && r.width() >= 399.0 && r.center().y > switch_at[0] - 30.0 && r.center().y < switch_at[0] + 30.0).expect("the switch").center();
                let b = |down| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: down, modifiers: egui::Modifiers::NONE };
                for events in [vec![egui::Event::PointerMoved(at)], vec![b(true)], vec![b(false)], vec![]] {
                    window.frame_at(400.0, events, &mut |ui| pressed |= list_with_switch(ui, ALL, &facts(), true, &[], Some((false, &help))).1);
                }
                assert!(pressed, "{language}: the press was answered");
                let mut idle = false;
                window.frame_at(400.0, vec![], &mut |ui| idle |= list_with_switch(ui, ALL, &facts(), true, &[], Some((false, &help))).1);
                assert!(!idle, "{language}: no press, no answer");
            });
        }
    }

    #[test]
    fn the_computers_list_leaves_out_the_pages_that_are_tabs_and_a_group_with_no_row_has_no_name() {
        in_language("en", || {
            let window = narrow::Window::new();
            let tabs = [Screen::Rooms, Screen::Alarms, Screen::Favourites, Screen::Automatic];
            let frame = narrow::settled(&window, 400.0, &mut |ui| {
                list_with_switch(ui, ALL, &facts(), true, &tabs, None);
            });
            assert_eq!(frame.pressable.len(), 5, "Say something, Language, Backup, Check my system and Measure the room");
            for gone in ["Rooms", "Alarms", "Favourites", "Automatic profiles"] {
                assert!(!frame.words.iter().any(|(_, t)| t.eq_ignore_ascii_case(gone)), "{gone} is a tab: {:?}", frame.words);
            }
            // nothing left in a group: no name over it
            let every = [Screen::Say, Screen::Language, Screen::Backup, Screen::Check, Screen::Measure];
            let frame = narrow::settled(&window, 400.0, &mut |ui| {
                list_with_switch(ui, ALL, &facts(), true, &[tabs.as_slice(), every.as_slice()].concat(), None);
            });
            assert!(frame.pressable.is_empty() && !frame.text.to_lowercase().contains("speaker"), "{:?}", frame.words);
        });
    }

    #[test]
    fn a_tap_on_a_row_opens_its_page_and_a_dimmed_row_opens_nothing() {
        let window = narrow::Window::new();
        let mut opened;
        let frame = narrow::settled(&window, 400.0, &mut |ui| {
            list(ui, ALL, &facts(), true);
        });
        // the rows come in order: Rooms, Alarms, Favourites, Say something, Automatic profiles, Language, Backup, Check my system, Measure
        let expect = [Screen::Rooms, Screen::Alarms, Screen::Favourites, Screen::Say, Screen::Automatic, Screen::Language, Screen::Backup, Screen::Check, Screen::Measure];
        for (row, screen) in expect.iter().enumerate() {
            opened = None;
            let at = frame.pressable[row].center();
            let b = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            for events in [vec![egui::Event::PointerMoved(at)], vec![b(true)], vec![b(false)], vec![]] {
                draw(&window, 400.0, true, events, &mut opened);
            }
            assert_eq!(opened, Some(*screen), "row {row}");
        }
        // the speaker is gone: the rows that need it do nothing, Rooms (the way to another room), Language and the check still work
        for (row, screen) in expect.iter().enumerate() {
            opened = None;
            let at = frame.pressable[row].center();
            let b = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            for events in [vec![egui::Event::PointerMoved(at)], vec![b(true)], vec![b(false)], vec![]] {
                draw(&window, 400.0, false, events, &mut opened);
            }
            let works = !phone::needs_speaker(*screen);
            assert_eq!(opened.is_some(), works, "{screen:?} with the speaker gone");
        }
    }

    #[test]
    fn nothing_breaks_or_is_cut_in_english_and_dutch_at_every_width_and_at_the_largest_text() {
        for language in ["en", "nl"] {
            in_language(language, || {
                for (width, zoom, points) in narrow::sizes().into_iter().filter(|(w, _, _)| *w < phone::PHONE_MAX_WIDTH) {
                    let window = narrow::Window::sized(zoom);
                    let mut f = facts();
                    f.room = "A room with a name that is a good deal longer than the screen".into();
                    // inside the margin the window gives its page
                    let frame = narrow::settled(&window, points, &mut |ui| {
                        egui::Frame::new().inner_margin(egui::Margin::symmetric(narrow::PAGE_MARGIN as i8, 0)).show(ui, |ui| {
                            list_with_switch(ui, ALL, &f, true, &[], Some((true, "Extra parts: a long sentence that has to wrap on a narrow screen, with many words in it, and more.")));
                        });
                    });
                    if let Some(p) = narrow::off_the_edge_within(&frame, points - narrow::PAGE_MARGIN).or_else(|| narrow::cut_label(&frame, points)) {
                        panic!("{language} {width} (text size {zoom}): {p}");
                    }
                    // a word of a name is never broken in two: every row of text is a whole word or more
                    assert!(frame.rows.iter().all(|r| !r.trim().is_empty()), "{:?}", frame.rows);
                }
            });
        }
    }
}
