//! Removing a profile you saved, from the computer window: a small button by its name, and the question before it goes.
//! The phone's Sound screen has its own place for this, so the button is only drawn from the width where the computer's
//! layout starts. What removing does (and refuses) is all in `control::remove_profile`; this file only asks and shows.

use eframe::egui;

use super::phone::{self, Shell};
use super::theme::toggle;
use crate::i18n::msg;

/// The profile the person pressed the small button of, while the question about it is up.
#[derive(Default)]
pub struct Remove {
    asking: Option<String>,
}

impl Remove {
    /// The small button after a saved profile's name. It only opens the question: nothing is removed by pressing it.
    pub fn button(&mut self, ui: &mut egui::Ui, name: &str) {
        if phone::shell_for(ui.ctx().content_rect().width()) == Shell::Phone {
            return;
        }
        if toggle(ui, "×", false).on_hover_text(msg!("window-profile-remove-tip", name = name)).clicked() {
            self.asking = Some(name.to_string());
        }
    }

    /// The question while there is one. The name of the profile when the answer is Remove; keeping it closes the question.
    pub fn dialog(&mut self, ctx: &egui::Context) -> Option<String> {
        let name = self.asking.clone()?;
        let mut answer = None;
        egui::Window::new(msg!("window-profile-remove-title")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.label(msg!("window-profile-remove-question", name = name.as_str()));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if toggle(ui, &msg!("window-profile-remove-it"), false).clicked() {
                    answer = Some(true);
                }
                if toggle(ui, &msg!("window-profile-keep-it"), false).clicked() {
                    answer = Some(false);
                }
            });
        });
        let yes = answer?;
        self.asking = None;
        yes.then_some(name)
    }

    #[cfg(test)]
    fn asking(&self) -> Option<&str> {
        self.asking.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::tests::in_language;
    use crate::ui::gui::phone::narrow;

    /// One frame of the profiles' row at a width: each name, then its small button, and the question when one is up.
    fn draw(window: &narrow::Window, width: f32, r: &mut Remove, names: &[&str]) -> (narrow::Frame, Option<String>) {
        let mut said = None;
        let frame = window.frame_at(width, vec![], &mut |ui| {
            ui.horizontal(|ui| {
                for n in names {
                    toggle(ui, n, false);
                    r.button(ui, n);
                }
            });
            said = said.take().or_else(|| r.dialog(ui.ctx()));
        });
        (frame, said)
    }

    fn tap(window: &narrow::Window, width: f32, at: egui::Pos2, r: &mut Remove, names: &[&str]) -> Option<String> {
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        let mut said = None;
        for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)], vec![]] {
            let mut frame_said = None;
            window.frame_at(width, events, &mut |ui| {
                ui.horizontal(|ui| {
                    for n in names {
                        toggle(ui, n, false);
                        r.button(ui, n);
                    }
                });
                frame_said = r.dialog(ui.ctx());
            });
            said = said.or(frame_said);
        }
        said
    }

    #[test]
    fn a_button_by_each_saved_name_on_the_computer_and_none_on_the_phone() {
        let window = narrow::Window::new();
        let (wide, _) = draw(&window, 640.0, &mut Remove::default(), &["Evening", "Quiet"]);
        assert_eq!(wide.pressable.len(), 4, "a name and a remove button, twice");
        let (phone, _) = draw(&window, 360.0, &mut Remove::default(), &["Evening", "Quiet"]);
        assert_eq!(phone.pressable.len(), 2, "the phone keeps its own layout");
    }

    #[test]
    fn pressing_the_button_only_asks_and_remove_gives_the_name_and_keep_gives_nothing() {
        for language in ["en", "nl"] {
            in_language(language, || {
                let window = narrow::Window::new();
                let names = ["Evening", "Quiet"];
                let (frame, _) = draw(&window, 640.0, &mut Remove::default(), &names);
                let mut r = Remove::default();
                // the second profile's button is the fourth thing that can be pressed
                assert_eq!(tap(&window, 640.0, frame.pressable[3].center(), &mut r, &names), None, "{language}: asking removes nothing");
                assert_eq!(r.asking(), Some("Quiet"));
                // a window takes a pass or two to find its place
                let mut asked = draw(&window, 640.0, &mut r, &names).0;
                for _ in 0..3 {
                    asked = draw(&window, 640.0, &mut r, &names).0;
                }
                // the buttons are drawn in capitals, so look at the words without caring about case
                let shown = asked.text.to_lowercase();
                if language == "en" {
                    assert!(shown.contains("remove quiet? you can't get it back.") && shown.contains("keep"), "{shown}");
                } else {
                    assert!(shown.contains("quiet verwijderen? je krijgt het niet terug.") && shown.contains("bewaar"), "{shown}");
                }
                // the question is a window of its own, so its buttons are found by their words
                let find = |word: &str| asked.words.iter().find(|(_, t)| t.to_lowercase() == word).map(|(r, _)| *r).unwrap_or_else(|| panic!("no {word} in {:?}", asked.text));
                let (remove, keep) = if language == "en" { (find("remove"), find("keep")) } else { (find("verwijder"), find("bewaar")) };
                let mut again = Remove { asking: r.asking.clone() };
                assert_eq!(tap(&window, 640.0, keep.center(), &mut again, &names), None, "keeping asks for nothing");
                assert_eq!(again.asking(), None, "and the question is gone");
                assert_eq!(tap(&window, 640.0, remove.center(), &mut r, &names).as_deref(), Some("Quiet"));
                assert_eq!(r.asking(), None);
            });
        }
    }
}
