//! What the phone's share menu sent to sonostune (#41), as the window shows it: a line above the rooms while no
//! room is open, and a question once one is. Nothing plays until the person says yes in the question, which names
//! the room. What is shared waits in `app::incoming`, which also decides what each tap does; this file only draws.

use eframe::egui::{self, RichText};

use super::theme::{prose, toggle, ACCENT, PAPER};
use crate::app::incoming::{self, Answer, Tap, Thing};
use crate::i18n::msg;

/// Above the list of rooms: what was shared, that a room is to be picked, and a way to drop it.
pub fn pick_banner(ui: &mut egui::Ui) {
    let Some(thing) = incoming::pending() else { return };
    let said = match thing {
        Thing::Profile { .. } => msg!("incoming-profile-pick", name = thing.label()),
        _ => msg!("incoming-pick", what = thing.label()),
    };
    ui.label(RichText::new(said).color(PAPER));
    if toggle(ui, &msg!("window-cancel"), false).clicked() {
        incoming::answer(Some(Tap::No), false);
    }
    ui.add_space(10.0);
}

/// The question for the room that is open. `busy` is a measurement running: it is no time for sound, so there is no yes.
pub fn dialog(ctx: &egui::Context, room: &str, busy: bool) -> Answer {
    let Some(thing) = incoming::pending() else { return Answer::Wait };
    let mut tap = None;
    // a profile is only saved, so a measurement does not stop it and there is no other room to choose
    let profile = matches!(thing, Thing::Profile { .. });
    let (title, busy) = if profile { (msg!("incoming-profile-title"), false) } else { (msg!("incoming-title"), busy) };
    egui::Window::new(title).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
        if busy {
            ui.label(RichText::new(msg!("window-measuring-link")).color(ACCENT));
        } else {
            let question = if profile { msg!("incoming-profile-question", name = thing.label(), room = room) } else { msg!("incoming-question", what = thing.label(), room = room) };
            ui.label(prose(question).color(PAPER));
        }
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if !busy && toggle(ui, &if profile { msg!("incoming-profile-save") } else { msg!("incoming-play") }, false).clicked() {
                tap = Some(Tap::Play);
            }
            if !profile && toggle(ui, &msg!("incoming-other-room"), false).clicked() {
                tap = Some(Tap::OtherRoom);
            }
            if toggle(ui, &msg!("window-cancel"), false).clicked() {
                tap = Some(Tap::No);
            }
        });
    });
    incoming::answer(tap, busy)
}
