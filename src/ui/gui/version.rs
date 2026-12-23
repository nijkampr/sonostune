//! The footer's "check for a new version" (#211). It asks GitHub only when the button is pressed, on its own thread so
//! the window never waits, and shows the answer under the button. Nothing is downloaded or installed.

use std::sync::{Arc, Mutex};
use std::thread;

use eframe::egui;

use super::theme::prose;
use crate::app::ports::Releases;
use crate::app::version::{self, Found};
use crate::i18n::msg;

enum State {
    /// Not asked yet.
    Idle,
    Asking,
    Found(Found),
    /// Why it could not be asked, with what to do next.
    Failed(String),
}

pub struct VersionCheck {
    state: Arc<Mutex<State>>,
}

impl VersionCheck {
    pub fn new() -> Self {
        VersionCheck { state: Arc::new(Mutex::new(State::Idle)) }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Ask now, unless a question is already out. The thread ends with the answer.
    fn ask(&self, releases: Arc<dyn Releases>, ctx: &egui::Context) -> Option<thread::JoinHandle<()>> {
        {
            let mut state = self.lock();
            if matches!(*state, State::Asking) {
                return None;
            }
            *state = State::Asking;
        }
        let (state, ctx) = (self.state.clone(), ctx.clone());
        let work = {
            let (state, ctx) = (state.clone(), ctx.clone());
            move || {
                // a worker that panics must not leave the window waiting for ever
                let answer = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| version::check(&*releases, env!("CARGO_PKG_VERSION"))));
                *state.lock().unwrap_or_else(|p| p.into_inner()) = match answer {
                    Ok(Ok(found)) => State::Found(found),
                    Ok(Err(e)) => State::Failed(e.to_string()),
                    Err(_) => State::Failed(msg!("window-version-failed")),
                };
                ctx.request_repaint();
            }
        };
        match thread::Builder::new().name("version-check".into()).spawn(work) {
            Ok(handle) => Some(handle),
            Err(_) => {
                // no thread to ask on: say so, and the button works again
                *state.lock().unwrap_or_else(|p| p.into_inner()) = State::Failed(msg!("window-version-failed"));
                ctx.request_repaint();
                None
            }
        }
    }

    /// The button and the answer under it.
    pub fn ui(&self, ui: &mut egui::Ui) {
        // the phone app has no download page to send you to (it is a test build), so the row would ask a question it can't answer
        if cfg!(target_os = "android") {
            return;
        }
        let asking = matches!(*self.lock(), State::Asking);
        ui.horizontal(|ui| {
            ui.add_enabled_ui(!asking, |ui| {
                if super::phone_widgets::text_action(ui, &msg!("window-check-version")).on_hover_text(msg!("window-check-version-tip")).clicked() {
                    self.ask(Arc::new(crate::adapters::releases::GithubReleases), ui.ctx());
                }
            });
        });
        match &*self.lock() {
            State::Idle => {}
            State::Asking => {
                ui.label(prose(msg!("window-version-asking")));
            }
            State::Failed(why) => {
                ui.label(prose(why));
            }
            State::Found(found) => {
                ui.label(prose(found.headline()));
                if found.is_newer() {
                    if !found.notes.is_empty() {
                        ui.add_space(4.0);
                        ui.label(prose(found.notes_title()));
                        egui::ScrollArea::vertical().id_salt("version-notes").max_height(180.0).show(ui, |ui| {
                            ui.label(prose(&found.notes));
                        });
                    }
                    ui.add_space(4.0);
                    ui.label(prose(found.download_text()));
                    // a phone has no way to open a page from here: the address above is there to copy
                    #[cfg(not(target_os = "android"))]
                    if super::phone_widgets::text_action(ui, &msg!("window-version-open")).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(found.page.as_str()));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::FakeReleases;

    fn result(v: &VersionCheck) -> String {
        match &*v.lock() {
            State::Idle => "idle".into(),
            State::Asking => "asking".into(),
            State::Found(f) => format!("found {} {}", f.latest, f.is_newer()),
            State::Failed(w) => format!("failed {w}"),
        }
    }

    #[test]
    fn nothing_is_asked_until_the_button_is_pressed() {
        let r = Arc::new(FakeReleases::answering("v9.0.0", ""));
        let v = VersionCheck::new();
        assert_eq!(result(&v), "idle");
        assert_eq!(r.asked(), 0);
    }

    #[test]
    fn pressing_asks_once_and_keeps_the_answer() {
        let r = Arc::new(FakeReleases::answering("v9.0.0", "- news"));
        let v = VersionCheck::new();
        v.ask(r.clone(), &egui::Context::default()).unwrap().join().unwrap();
        assert_eq!((result(&v), r.asked()), ("found 9.0.0 true".to_string(), 1));
    }

    #[test]
    fn a_failure_is_shown_as_it_was_said() {
        let v = VersionCheck::new();
        v.ask(Arc::new(FakeReleases::failing("Check that this computer is online, then try again.")), &egui::Context::default()).unwrap().join().unwrap();
        assert_eq!(result(&v), "failed Check that this computer is online, then try again.");
    }

    struct Panics;
    impl Releases for Panics {
        fn latest(&self) -> crate::R<crate::app::ports::Release> {
            panic!("made-up failure of the worker")
        }
    }

    #[test]
    fn a_worker_that_panics_leaves_asking_with_a_message_and_the_button_works_again() {
        let v = VersionCheck::new();
        v.ask(Arc::new(Panics), &egui::Context::default()).unwrap().join().unwrap();
        assert!(result(&v).starts_with("failed ") && result(&v).contains("try again"), "{}", result(&v));
        let r = Arc::new(FakeReleases::answering("v9.0.0", ""));
        v.ask(r.clone(), &egui::Context::default()).unwrap().join().unwrap();
        assert_eq!(result(&v), "found 9.0.0 true");
    }

    #[test]
    fn a_second_press_while_asking_does_not_ask_again() {
        let r = Arc::new(FakeReleases::answering("v9.0.0", ""));
        let v = VersionCheck::new();
        *v.lock() = State::Asking;
        assert!(v.ask(r.clone(), &egui::Context::default()).is_none());
        assert_eq!(r.asked(), 0);
    }
}
