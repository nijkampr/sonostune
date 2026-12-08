//! What the phone's share menu sent to sonostune (#41), as the window shows it: a line above the rooms while no
//! room is open, and a question once one is. Nothing plays until the person says yes in the question, which names
//! the room. What is shared waits in `app::incoming`; this file only shows it and reports the answer.

use eframe::egui::{self, RichText};

use super::theme::{mono, toggle, ACCENT, PAPER};
use crate::app::incoming::{self, Thing};
use crate::i18n::msg;

/// What the person answered, if anything.
pub enum Answer {
    /// Nothing waits, or nothing was tapped yet.
    Wait,
    /// Yes: play it in this room.
    Play(Thing),
    /// Pick another room first: what is shared stays waiting.
    OtherRoom,
}

/// Above the list of rooms: what was shared, that a room is to be picked, and a way to drop it.
pub fn pick_banner(ui: &mut egui::Ui) {
    let Some(thing) = incoming::pending() else { return };
    ui.label(RichText::new(msg!("incoming-pick", what = thing.label())).color(PAPER));
    if toggle(ui, &msg!("window-cancel"), false).clicked() {
        incoming::drop_pending();
    }
    ui.add_space(10.0);
}

/// The question for the room that is open. `busy` is a measurement running: it is no time for sound, so the only
/// way out is to say no (or to share again afterwards).
pub fn dialog(ctx: &egui::Context, room: &str, busy: bool) -> Answer {
    let Some(thing) = incoming::pending() else { return Answer::Wait };
    let mut answer = Answer::Wait;
    let mut no = false;
    egui::Window::new(msg!("incoming-title")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
        if busy {
            ui.label(RichText::new(msg!("window-measuring-link")).color(ACCENT));
        } else {
            ui.label(mono(msg!("incoming-question", what = thing.label(), room = room)).color(PAPER));
        }
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if !busy && toggle(ui, &msg!("incoming-play"), false).clicked() {
                answer = Answer::Play(thing.clone());
            }
            if toggle(ui, &msg!("incoming-other-room"), false).clicked() {
                answer = Answer::OtherRoom;
            }
            if toggle(ui, &msg!("window-cancel"), false).clicked() {
                no = true;
            }
        });
    });
    if no {
        incoming::drop_pending();
        return Answer::Wait;
    }
    answer
}
