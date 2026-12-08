//! What the phone's share menu sent to sonostune (#41), as the window shows it: a line above the rooms while no
//! room is open, and a question once one is. Nothing plays until the person says yes in the question, which names
//! the room. What is shared waits in `app::incoming`, which also decides what each tap does; this file only draws.

use eframe::egui::{self, RichText};

use super::theme::{mono, toggle, ACCENT, PAPER};
use crate::app::incoming::{self, Answer, Tap};
use crate::i18n::msg;

/// Above the list of rooms: what was shared, that a room is to be picked, and a way to drop it.
pub fn pick_banner(ui: &mut egui::Ui) {
    let Some(thing) = incoming::pending() else { return };
    ui.label(RichText::new(msg!("incoming-pick", what = thing.label())).color(PAPER));
    if toggle(ui, &msg!("window-cancel"), false).clicked() {
        incoming::answer(Some(Tap::No), false);
    }
    ui.add_space(10.0);
}

/// The question for the room that is open. `busy` is a measurement running: it is no time for sound, so there is no yes.
pub fn dialog(ctx: &egui::Context, room: &str, busy: bool) -> Answer {
    let Some(thing) = incoming::pending() else { return Answer::Wait };
    let mut tap = None;
    egui::Window::new(msg!("incoming-title")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
        if busy {
            ui.label(RichText::new(msg!("window-measuring-link")).color(ACCENT));
        } else {
            ui.label(mono(msg!("incoming-question", what = thing.label(), room = room)).color(PAPER));
        }
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if !busy && toggle(ui, &msg!("incoming-play"), false).clicked() {
                tap = Some(Tap::Play);
            }
            if toggle(ui, &msg!("incoming-other-room"), false).clicked() {
                tap = Some(Tap::OtherRoom);
            }
            if toggle(ui, &msg!("window-cancel"), false).clicked() {
                tap = Some(Tap::No);
            }
        });
    });
    incoming::answer(tap, busy)
}
