//! The Rooms page of the phone: which room is controlled, which rooms play together, and what can be done with the rooms. Drawn from a
//! [Model] that the window fills, and it says what was pressed in a [Reply]; it never talks to a speaker. The rows, their order and their
//! words come from plain functions ([lines], [state_word], [actions]), which the tests below check without drawing.
//!
//! The page opens from the room's name on Playing and from the row in More. A tap on another room controls that room. A tap on the room
//! that is controlled opens what can be done with it (play together with, leave the group, move the music, line-in): only what applies.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{self, Response, Role, Sense, Stroke, WidgetInfo};

use super::phone_widgets::{self, galley};
use super::theme::{mono_sized, prose_sized, INK, INK_2, LINE, MUTED, PAPER};
use crate::app::ports::Device;
use crate::app::room_list::{RoomLine, RoomState};
use crate::domain::now::clean_text;
use crate::domain::Player;
use crate::i18n::{list_and, msg};

/// How many lines a room's name may take in its row. A longer name ends in "...": its row, and the buttons under it, stay in reach.
const NAME_ROWS: usize = 2;
/// The room a name needs beside the state word of its room; with less, the word goes under the name.
const NAME_BESIDE_MIN: f32 = 120.0;
/// Between the edge of a row and its words, and the width the chevron has at the right.
const SIDE: f32 = 12.0;
const CHEVRON: f32 = 24.0;
/// The least a row is tall.
const ROW: f32 = 56.0;
/// The longest a name is on a button or over a slider, in letters: a longer one is cut at a word and ends in "...".
const SHORT: usize = 60;
/// How often the rooms are looked at again while the page is open, and how long after a change of the group.
const LOOK_EVERY: Duration = Duration::from_secs(6);
const SETTLE: Duration = Duration::from_secs(2);

/// A room as the page lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// The unit id: two rooms with the same name are two rooms, and this is what tells them apart.
    pub id: String,
    pub name: String,
    pub address: String,
    /// What the room does, or None while that is not known yet.
    pub state: Option<RoomState>,
    /// The other rooms it plays together with (their names), for a room that is not in this room's group.
    pub with: Vec<String>,
    /// In the group of the room that is controlled (that room included).
    pub together: bool,
    /// Another room has the same name: its address is shown to tell them apart.
    pub twin: bool,
}

/// The rooms to list, in the order to show them: the room that is controlled first, then the rooms that play together with it, then the rest A to Z.
/// `glance` is what the last look at the house said (it may be empty: nothing is known yet, and `known` is the list of rooms the window has).
/// `here_group` is the names the room itself says it plays together with.
pub fn lines(here: &Player, here_group: &[String], glance: &[RoomLine], known: &[Player], lost: bool) -> Vec<Line> {
    let mut all: Vec<(Player, Option<RoomState>, Vec<Player>)> = if glance.is_empty() {
        let mut v: Vec<(Player, Option<RoomState>, Vec<Player>)> = Vec::new();
        for p in known {
            if !v.iter().any(|(q, _, _)| q.uuid == p.uuid) {
                v.push((p.clone(), None, Vec::new()));
            }
        }
        v
    } else {
        glance.iter().map(|l| (l.room.clone(), Some(l.state), l.with.clone())).collect()
    };
    if !all.iter().any(|(p, _, _)| p.uuid == here.uuid) {
        all.push((here.clone(), None, Vec::new()));
    }
    // who plays with this room: the names the room says itself are the newest word, the look at the house tells two rooms with one name apart
    let by_name = |all: &[(Player, Option<RoomState>, Vec<Player>)]| -> Vec<String> {
        all.iter().filter(|(p, _, _)| p.uuid != here.uuid && here_group.iter().any(|n| crate::domain::rooms::same(n, &p.room))).map(|(p, _, _)| p.uuid.clone()).collect()
    };
    let mates: Vec<String> = match all.iter().find(|(p, _, _)| p.uuid == here.uuid) {
        Some((_, Some(_), with)) if with.len() == here_group.len() && with.iter().all(|p| here_group.iter().any(|n| crate::domain::rooms::same(n, &p.room))) => with.iter().map(|p| p.uuid.clone()).collect(),
        _ => by_name(&all),
    };
    let named = |p: &Player| clean_text(&p.room);
    let mut out: Vec<Line> = all
        .iter()
        .map(|(p, state, with)| {
            let is_here = p.uuid == here.uuid;
            Line {
                id: p.uuid.clone(),
                name: named(p),
                address: p.address.clone(),
                state: if is_here && lost { Some(RoomState::Unreachable) } else { *state },
                with: with.iter().map(&named).collect(),
                together: is_here || mates.contains(&p.uuid),
                twin: false,
            }
        })
        .collect();
    out.sort_by_key(|l| (l.id != here.uuid, !l.together, l.name.to_lowercase(), l.id.clone()));
    let names: Vec<String> = out.iter().map(|l| l.name.to_lowercase()).collect();
    for l in out.iter_mut() {
        l.twin = names.iter().filter(|n| **n == l.name.to_lowercase()).count() > 1;
    }
    out
}

/// What a room says it is doing: its own word, "With Kitchen" for a room that plays together with others elsewhere, "Can't reach" for one
/// that does not answer. Empty while it is not known.
pub fn state_word(l: &Line) -> String {
    match l.state {
        Some(RoomState::Unreachable) => msg!("window-rooms-unreachable"),
        _ if !l.together && !l.with.is_empty() => msg!("window-rooms-with", rooms = list_and(&l.with)),
        Some(RoomState::Playing) => msg!("window-rooms-playing"),
        Some(RoomState::Paused) => msg!("window-rooms-paused"),
        Some(RoomState::Quiet) => msg!("window-rooms-quiet"),
        None => String::new(),
    }
}

/// What a screen reader says for a name: with its address when another room has the same name.
fn spoken_name(l: &Line) -> String {
    if l.twin {
        msg!("window-rooms-at", room = l.name.as_str(), address = l.address.as_str())
    } else {
        l.name.clone()
    }
}

/// A name no longer than `max` letters: a longer one is cut after a whole word and ends in "...".
pub fn short_name(name: &str, max: usize) -> String {
    if name.chars().count() <= max {
        return name.to_string();
    }
    let cut: String = name.chars().take(max).collect();
    let whole = match cut.rfind(char::is_whitespace) {
        Some(at) if at > 0 => &cut[..at],
        _ => cut.as_str(),
    };
    format!("{}...", whole.trim_end())
}

/// A room to pick in one of the lists under the room's actions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pick {
    pub id: String,
    /// What the button says: the name, and the address after it when another room has the same name.
    pub shown: String,
}

fn pick_of(l: &Line) -> Pick {
    let name = short_name(&l.name, SHORT);
    Pick { id: l.id.clone(), shown: if l.twin { format!("{name}, {}", l.address) } else { name } }
}

/// What can be done with the room that is controlled. Only what applies: no list is there when it would be empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Actions {
    /// Rooms to play together with: every other room that is not in the group already.
    pub join: Vec<Pick>,
    /// The room plays together with others, and can leave.
    pub leave: bool,
    /// Rooms to take the music from. Not a room that plays nothing, and not one that does not answer.
    pub move_here: Vec<Pick>,
    /// Rooms to send the music to (only when what plays here can move: not the TV, not a line-in).
    pub move_to: Vec<Pick>,
    /// This room has a line-in of its own.
    pub line_in_own: bool,
    /// Other rooms that have a line-in.
    pub line_in: Vec<Pick>,
}

impl Actions {
    pub fn any(&self) -> bool {
        !self.join.is_empty() || self.leave || !self.move_here.is_empty() || !self.move_to.is_empty() || self.line_in_own || !self.line_in.is_empty()
    }
}

/// The actions for the room `here`, from the rooms listed. `line_in_rooms` are the other rooms that have a line-in.
pub fn actions(here: &str, lines: &[Line], line_in_rooms: &[Player], own_line_in: bool, can_move: bool) -> Actions {
    let others: Vec<&Line> = lines.iter().filter(|l| l.id != here && l.state != Some(RoomState::Unreachable)).collect();
    Actions {
        join: others.iter().filter(|l| !l.together).map(|l| pick_of(l)).collect(),
        leave: lines.iter().any(|l| l.together && l.id != here),
        move_here: others.iter().filter(|l| l.state != Some(RoomState::Quiet)).map(|l| pick_of(l)).collect(),
        move_to: if can_move { others.iter().map(|l| pick_of(l)).collect() } else { Vec::new() },
        line_in_own: own_line_in,
        line_in: others.iter().filter(|l| line_in_rooms.iter().any(|p| p.uuid == l.id)).map(|l| pick_of(l)).collect(),
    }
}

/// Which of the lists of rooms under the actions is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    Join,
    MoveHere,
    MoveTo,
    LineIn,
}

/// What is open on the page: the actions of the room that is controlled, and one list of rooms under them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Open {
    pub actions: bool,
    pub menu: Option<Menu>,
}

/// One room of a group, and how loud it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomLevel {
    pub id: String,
    pub name: String,
    pub level: i64,
    /// Its volume is set to fixed: no slider.
    pub fixed: bool,
}

/// The last block of the page, while this room plays together with others.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Volume {
    /// No room of the group can change its volume: one sentence says why.
    FixedGroup,
    /// The whole group on top, each room under it.
    Group { group: i64, rooms: Vec<RoomLevel> },
    /// The levels of the group could not be read: the one slider moves this room only, and a note says so.
    ThisRoomOnly { level: i64 },
}

#[derive(Clone, Debug, Default)]
pub struct Model {
    pub here: String,
    pub lines: Vec<Line>,
    /// A look at the rooms is on its way and the list is not complete yet.
    pub searching: bool,
    pub actions: Actions,
    /// Pause everywhere is offered, and resume what was paused.
    pub pause_all: bool,
    pub resume_all: bool,
    pub volume: Option<Volume>,
    /// An announcement holds the room: the volume sliders are dimmed, with a line that says why.
    pub volume_held: bool,
}

/// What a person pressed on the page. Rooms are named by their unit id.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reply {
    /// Control this room (and go to Playing).
    pub switch: Option<String>,
    pub join: Option<String>,
    pub leave: bool,
    pub move_here: Option<String>,
    pub move_to: Option<String>,
    /// The line-in of this room (`Some(None)`) or of another room.
    pub line_in: Option<Option<String>>,
    pub pause_all: bool,
    pub resume_all: bool,
    pub look_again: bool,
    pub group_volume: Option<i64>,
    pub room_volume: Option<(String, i64)>,
    /// The slider that moves this room only, when the levels of the group can't be read.
    pub this_room_volume: Option<i64>,
    pub level_all: bool,
}

/// What a row of the page does when it is pressed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tap {
    /// Nothing: a room that does not answer, or a room with a fixed volume.
    Nothing,
    /// Control this room.
    Switch,
    /// Show or hide what can be done with it (open or not).
    Actions(bool),
}

struct Row<'a> {
    name: &'a str,
    sub: Option<&'a str>,
    state: &'a str,
    /// The room that is controlled: white, with dark words.
    here: bool,
    tap: Tap,
    /// What a screen reader says, and the hint it adds.
    label: &'a str,
    hint: &'a str,
}

/// A name in its font, at most `rows` lines: what does not fit ends in "...".
fn capped(ui: &egui::Ui, text: egui::RichText, width: f32, rows: usize) -> Arc<egui::Galley> {
    let wrap = egui::text::TextWrapping { max_width: width, max_rows: rows, break_anywhere: false, overflow_character: Some('…') };
    egui::WidgetText::from(text).into_galley_impl(ui.ctx(), ui.style(), wrap, egui::TextStyle::Body.into(), ui.text_valign())
}

/// One room: its name at the left (two lines at most), what it does at the right (under the name when there is no room beside it), a chevron when
/// it opens something. At least 56 tall.
fn row(ui: &mut egui::Ui, r: &Row) -> Response {
    let width = ui.available_width();
    let ink = if r.here { INK } else if r.tap == Tap::Nothing { MUTED } else { PAPER };
    let state = (!r.state.is_empty()).then(|| galley(ui, mono_sized(r.state, 12.0).color(ink), None));
    let mark = if r.tap == Tap::Nothing { 0.0 } else { CHEVRON };
    let inner = (width - 2.0 * SIDE - mark).max(24.0);
    let beside = state.as_ref().map_or(inner, |g| inner - g.size().x - SIDE);
    let under = state.is_some() && beside < NAME_BESIDE_MIN;
    let name = capped(ui, prose_sized(r.name, 16.0).color(ink), if under || state.is_none() { inner } else { beside }, NAME_ROWS);
    let sub = r.sub.map(|s| galley(ui, mono_sized(s, 12.0).color(ink), Some(inner)));
    let below = state.as_ref().filter(|_| under).map_or(0.0, |g| g.size().y + 2.0) + sub.as_ref().map_or(0.0, |g| g.size().y + 2.0);
    let height = (name.size().y + below + 24.0).max(ROW);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, height), Sense::click());
    let painter = ui.painter();
    let down = resp.is_pointer_button_down_on();
    if r.here {
        painter.rect_filled(rect, 0, if down { MUTED } else { PAPER });
    } else if down {
        painter.rect_filled(rect, 0, INK_2);
    }
    let top = rect.center().y - (name.size().y + below) / 2.0;
    let mut y = top + name.size().y;
    painter.galley(egui::pos2(rect.left() + SIDE, top), name, ink);
    if let Some(g) = sub {
        painter.galley(egui::pos2(rect.left() + SIDE, y + 2.0), g.clone(), ink);
        y += g.size().y + 2.0;
    }
    if let Some(g) = state {
        let at = if under { egui::pos2(rect.left() + SIDE, y + 2.0) } else { egui::pos2(rect.right() - SIDE - mark - g.size().x, rect.center().y - g.size().y / 2.0) };
        painter.galley(at, g, ink);
    }
    let c = egui::pos2(rect.right() - SIDE - 4.0, rect.center().y);
    let stroke = Stroke::new(2.0, if r.here { INK } else { MUTED });
    match r.tap {
        Tap::Switch => {
            painter.line_segment([egui::pos2(c.x - 5.0, c.y - 8.0), egui::pos2(c.x + 3.0, c.y)], stroke);
            painter.line_segment([egui::pos2(c.x + 3.0, c.y), egui::pos2(c.x - 5.0, c.y + 8.0)], stroke);
        }
        Tap::Actions(open) => {
            // down while the actions are folded away, up while they are shown
            let tip = if open { -4.0 } else { 4.0 };
            painter.line_segment([egui::pos2(c.x - 7.0, c.y - tip * 0.75), egui::pos2(c.x, c.y + tip)], stroke);
            painter.line_segment([egui::pos2(c.x, c.y + tip), egui::pos2(c.x + 7.0, c.y - tip * 0.75)], stroke);
        }
        Tap::Nothing => {}
    }
    painter.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, LINE));
    phone_widgets::focus_ring(ui, &resp, rect);
    let enabled = ui.is_enabled();
    let (role, label) = (if r.tap == Tap::Nothing { Role::ListItem } else { Role::Button }, r.label);
    resp.widget_info(|| WidgetInfo::labeled(role, enabled, label));
    if !r.hint.is_empty() {
        ui.ctx().accesskit_node_builder(resp.id, |b| b.set_description(r.hint));
    }
    resp
}

/// A small label over a block of rooms.
fn label(ui: &mut egui::Ui, text: &str) {
    ui.add_space(14.0);
    ui.add(egui::Label::new(mono_sized(text, 12.0).color(MUTED)).wrap());
    ui.add_space(2.0);
}

/// Draw the page. `open` is what is folded out, and the page changes it itself.
pub fn show(ui: &mut egui::Ui, m: &Model, open: &mut Open) -> Reply {
    let mut reply = Reply::default();
    if m.pause_all && phone_widgets::text_action(ui, &msg!("window-rooms-pause-all")).on_hover_text(msg!("window-pause-everywhere-tip")).clicked() {
        reply.pause_all = true;
    }
    if m.resume_all && phone_widgets::text_action(ui, &msg!("window-rooms-resume-all")).on_hover_text(msg!("window-resume-everywhere-tip")).clicked() {
        reply.resume_all = true;
    }
    if m.searching {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add(egui::Spinner::new().size(18.0).color(MUTED));
            ui.add(egui::Label::new(prose_sized(msg!("window-searching"), 14.0)).wrap());
        });
    }
    let together = m.lines.iter().filter(|l| l.together).count() > 1;
    let mut section = None;
    for l in &m.lines {
        let now = if together { Some(l.together) } else { None };
        if now != section {
            if let Some(t) = now {
                label(ui, &if t { msg!("window-rooms-together") } else { msg!("window-rooms-others") });
            }
            section = now;
        }
        let here = l.id == m.here;
        let word = state_word(l);
        let spoken = spoken_name(l);
        let reach = l.state != Some(RoomState::Unreachable);
        let tap = if here { if m.actions.any() { Tap::Actions(open.actions) } else { Tap::Nothing } } else if reach { Tap::Switch } else { Tap::Nothing };
        let label = if word.is_empty() { spoken.clone() } else { msg!("window-rooms-row", room = spoken.as_str(), state = word.as_str()) };
        let hint = match tap {
            Tap::Switch => msg!("window-rooms-row-hint"),
            Tap::Actions(_) => msg!("window-rooms-row-here-hint"),
            Tap::Nothing if here => msg!("window-rooms-row-here-plain"),
            Tap::Nothing => String::new(),
        };
        let r = row(ui, &Row { name: &l.name, sub: l.twin.then_some(l.address.as_str()), state: &word, here, tap, label: &label, hint: &hint });
        if r.clicked() {
            match tap {
                Tap::Switch => reply.switch = Some(l.id.clone()),
                Tap::Actions(_) => {
                    open.actions = !open.actions;
                    open.menu = None;
                }
                Tap::Nothing => {}
            }
        }
        if here && open.actions && m.actions.any() {
            actions_block(ui, &m.actions, open, &mut reply);
        }
    }
    if m.lines.len() <= 1 && !m.searching {
        ui.add_space(14.0);
        ui.add(egui::Label::new(prose_sized(msg!("window-rooms-alone"), 16.0).color(PAPER)).wrap());
        if phone_widgets::text_action(ui, &super::theme::capitalised(&msg!("window-look-again"))).clicked() {
            reply.look_again = true;
        }
    }
    if let Some(v) = &m.volume {
        volume_block(ui, v, m.volume_held, &mut reply);
    }
    reply
}

/// What can be done with the room that is controlled, under its row.
fn actions_block(ui: &mut egui::Ui, a: &Actions, open: &mut Open, reply: &mut Reply) {
    ui.add_space(6.0);
    let mut fold = |ui: &mut egui::Ui, menu: Menu, text: String, picks: &[Pick], note: String, took: &mut Option<String>| {
        if phone_widgets::text_action(ui, &text).clicked() {
            open.menu = if open.menu == Some(menu) { None } else { Some(menu) };
        }
        if open.menu == Some(menu) {
            for p in picks {
                if phone_widgets::button(ui, &p.shown).clicked() {
                    *took = Some(p.id.clone());
                    open.menu = None;
                }
            }
            ui.add(egui::Label::new(prose_sized(note, 14.0)).wrap());
            ui.add_space(6.0);
        }
    };
    if !a.join.is_empty() {
        fold(ui, Menu::Join, msg!("window-rooms-join"), &a.join, msg!("window-join-note"), &mut reply.join);
    }
    if a.leave && phone_widgets::text_action(ui, &msg!("window-rooms-leave")).on_hover_text(msg!("window-leave-group-tip")).clicked() {
        reply.leave = true;
    }
    if !a.move_here.is_empty() {
        fold(ui, Menu::MoveHere, msg!("window-rooms-move-here"), &a.move_here, msg!("window-move-note"), &mut reply.move_here);
    }
    if !a.move_to.is_empty() {
        fold(ui, Menu::MoveTo, msg!("window-rooms-move-to"), &a.move_to, msg!("window-move-note"), &mut reply.move_to);
    }
    if a.line_in_own || !a.line_in.is_empty() {
        let text = msg!("window-rooms-line-in");
        if phone_widgets::text_action(ui, &text).on_hover_text(msg!("window-line-in-tip")).clicked() {
            open.menu = if open.menu == Some(Menu::LineIn) { None } else { Some(Menu::LineIn) };
        }
        if open.menu == Some(Menu::LineIn) {
            if a.line_in_own && phone_widgets::button(ui, &msg!("window-line-in-own")).clicked() {
                reply.line_in = Some(None);
                open.menu = None;
            }
            for p in &a.line_in {
                if phone_widgets::button(ui, &msg!("window-line-in-other", room = p.shown.as_str())).clicked() {
                    reply.line_in = Some(Some(p.id.clone()));
                    open.menu = None;
                }
            }
            ui.add(egui::Label::new(prose_sized(msg!("window-line-in-note"), 14.0)).wrap());
            ui.add_space(6.0);
        }
    }
}

/// The volume of the group and of each room, last on the page.
fn volume_block(ui: &mut egui::Ui, v: &Volume, held: bool, reply: &mut Reply) {
    // the sliders name themselves (the group's, each room's): no heading of its own
    ui.add_space(14.0);
    super::theme::hairline(ui);
    if held {
        ui.add(egui::Label::new(prose_sized(msg!("window-announcing-hold"), 12.0)).wrap());
    }
    ui.add_enabled_ui(!held, |ui| volume_sliders(ui, v, reply));
}

fn volume_sliders(ui: &mut egui::Ui, v: &Volume, reply: &mut Reply) {
    match v {
        Volume::FixedGroup => {
            ui.add(egui::Label::new(prose_sized(msg!("window-volume-fixed-group"), 14.0)).wrap());
        }
        Volume::ThisRoomOnly { level } => {
            let mut now = *level;
            if phone_widgets::slider(ui, &msg!("window-section-volume"), &mut now, 0, 100, &|x| x.to_string()).changed() {
                reply.this_room_volume = Some(now);
            }
            ui.add_space(4.0);
            ui.add(egui::Label::new(prose_sized(msg!("window-volume-this-room-only"), 14.0)).wrap());
        }
        Volume::Group { group, rooms } => {
            let mut now = *group;
            if phone_widgets::slider(ui, &msg!("window-section-volume-group"), &mut now, 0, 100, &|x| x.to_string()).changed() {
                reply.group_volume = Some(now);
            }
            ui.add_space(8.0);
            ui.add(egui::Label::new(mono_sized(msg!("window-volume-each-room"), 12.0).color(MUTED)).wrap());
            for r in rooms {
                if r.fixed {
                    let word = msg!("window-volume-room-fixed");
                    let said = msg!("window-rooms-row", room = r.name.as_str(), state = word.as_str());
                    row(ui, &Row { name: &r.name, sub: None, state: &word, here: false, tap: Tap::Nothing, label: &said, hint: "" });
                    continue;
                }
                let mut level = r.level;
                if phone_widgets::slider(ui, &short_name(&r.name, SHORT), &mut level, 0, 100, &|x| x.to_string()).changed() {
                    reply.room_volume = Some((r.id.clone(), level));
                }
            }
            ui.add_space(4.0);
            if phone_widgets::text_action(ui, &super::theme::capitalised(&msg!("window-level-all"))).on_hover_text(msg!("window-level-all-tip")).clicked() {
                reply.level_all = true;
            }
        }
    }
}

/// A room, its level and whether the level is fixed.
pub type LevelRow = (Player, i64, bool);

/// What a picture of the page shows that the demo (one room, alone) does not have. Only for a picture (`SONOSTUNE_LOOK` with `SONOSTUNE_SHOT`).
#[derive(Clone, Debug, Default)]
pub struct Picture {
    pub glance: Vec<RoomLine>,
    /// The names this room says it plays together with.
    pub together: Vec<String>,
    /// The group's level, and each room's (room, level, fixed): the levels the speakers would say.
    pub levels: Option<(i64, Vec<LevelRow>)>,
    /// The levels of the group could not be read.
    pub unreadable: bool,
    pub line_in: Vec<Player>,
    pub gone: bool,
    pub searching: bool,
    pub open: Open,
}

/// The words of `SONOSTUNE_LOOK` that are for this page: `rooms` (three other rooms, one playing, one paused, one quiet), `group` (this room plays
/// with Kitchen, Den and Bedroom play together elsewhere), `same` (two rooms called Kitchen), `lost` (Bedroom does not answer), `longname` (the
/// name of Kitchen is 300 letters long), `levels` (the group's volume and each room's), `fixed` (the volume of every room is fixed), `unreadable`
/// (the levels can't be read), `searching`, `gone` (this room can't be reached), `actions`, and `join`, `movehere`, `moveto` or `linein` (that list
/// is open). None when none of them is there.
pub fn picture(looks: &[String], here: &Player) -> Option<Picture> {
    let has = |w: &str| looks.iter().any(|l| l == w);
    const WORDS: [&str; 16] = ["rooms", "group", "roomsame", "roomlost", "roomlong", "levels", "fixed", "unreadable", "roomsearch", "roomgone", "actions", "join", "movehere", "moveto", "linein", "roomalone"];
    if !WORDS.iter().any(|w| has(w)) {
        return None;
    }
    let room = |name: &str, id: &str| Player::new(&format!("192.0.2.{}", 100 + id.len() * 7 % 90), id, name);
    let long = "A room with a name that goes on and on ".repeat(8).trim().chars().take(300).collect::<String>();
    let kitchen = room(if has("roomlong") { &long } else { "Kitchen" }, "RINCON_KITCHEN");
    let den = room("Den", "RINCON_DEN");
    let bedroom = room("Bedroom", "RINCON_BEDROOM");
    let grouped = has("group") || has("levels") || has("fixed") || has("unreadable");
    let mut all: Vec<(Player, RoomState, Vec<Player>)> = vec![(here.clone(), RoomState::Playing, Vec::new())];
    if !has("roomalone") {
        all.push((kitchen.clone(), RoomState::Playing, Vec::new()));
        all.push((den.clone(), RoomState::Paused, Vec::new()));
        all.push((bedroom.clone(), if has("roomlost") { RoomState::Unreachable } else { RoomState::Quiet }, Vec::new()));
        if has("roomsame") {
            all.push((Player::new("192.0.2.140", "RINCON_KITCHEN2", "Kitchen"), RoomState::Paused, Vec::new()));
        }
    }
    let link = |all: &mut Vec<(Player, RoomState, Vec<Player>)>, ids: &[&str]| {
        let members: Vec<Player> = all.iter().filter(|(p, _, _)| ids.contains(&p.uuid.as_str())).map(|(p, _, _)| p.clone()).collect();
        for (p, _, with) in all.iter_mut() {
            if ids.contains(&p.uuid.as_str()) {
                *with = members.iter().filter(|q| q.uuid != p.uuid).cloned().collect();
            }
        }
    };
    let mut together = Vec::new();
    if grouped && !has("roomalone") {
        link(&mut all, &[here.uuid.as_str(), "RINCON_KITCHEN"]);
        link(&mut all, &["RINCON_DEN", "RINCON_BEDROOM"]);
        together = vec![clean_text(&kitchen.room)];
    }
    let levels = (has("levels") || has("fixed")).then(|| {
        let fixed = has("fixed");
        (40, vec![(here.clone(), 30, fixed), (kitchen.clone(), 50, fixed)])
    });
    let open = Open {
        actions: ["actions", "join", "movehere", "moveto", "linein"].iter().any(|w| has(w)),
        menu: [("join", Menu::Join), ("movehere", Menu::MoveHere), ("moveto", Menu::MoveTo), ("linein", Menu::LineIn)].iter().find(|(w, _)| has(w)).map(|(_, m)| *m),
    };
    Some(Picture {
        glance: all.into_iter().map(|(room, state, with)| RoomLine { room, state, with }).collect(),
        together,
        levels,
        unreadable: has("unreadable"),
        line_in: vec![kitchen],
        gone: has("roomgone"),
        searching: has("roomsearch"),
        open,
    })
}

/// The rooms of the house, looked at on a thread of its own: every few seconds while the page is open, and at once when asked.
pub struct Watch {
    tx: Sender<Vec<RoomLine>>,
    rx: Receiver<Vec<RoomLine>>,
    looking: Arc<AtomicBool>,
    asked: Option<Instant>,
    /// What the last look said.
    pub glance: Vec<RoomLine>,
    /// A person asked to look again, and the answer has not come.
    again: bool,
    /// A picture of the page while it searches (see [picture]).
    pub pretend_searching: bool,
    pub open: Open,
}

impl Watch {
    pub fn new() -> Watch {
        let (tx, rx) = channel();
        Watch { tx, rx, looking: Arc::new(AtomicBool::new(false)), asked: None, glance: Vec::new(), again: false, pretend_searching: false, open: Open::default() }
    }

    /// Take what a look found, and start the next when it is due (`force`: now). The demo has one made-up room and nothing to look at.
    pub fn poll(&mut self, ctx: &egui::Context, sp: &Arc<dyn Device>, force: bool) {
        while let Ok(found) = self.rx.try_recv() {
            self.glance = found;
            self.again = false;
        }
        if crate::adapters::demo::active() {
            self.again = false;
            return;
        }
        let due = self.asked.is_none_or(|t| t.elapsed() >= LOOK_EVERY);
        if force {
            self.again = true;
        }
        if (due || force) && !self.looking.swap(true, Ordering::SeqCst) {
            self.asked = Some(Instant::now());
            let (sp, tx, looking, ctx) = (sp.clone(), self.tx.clone(), self.looking.clone(), ctx.clone());
            std::thread::spawn(move || {
                let me = sp.player().clone();
                if let Ok(list) = crate::adapters::upnp::discovery::rooms(&me.address) {
                    let seen = crate::app::room_list::glance(&*sp, &list, &|p| Box::new(crate::adapters::upnp::UpnpSpeaker::new(p)));
                    let _ = tx.send(seen);
                }
                looking.store(false, Ordering::SeqCst);
                ctx.request_repaint();
            });
        }
        ctx.request_repaint_after(LOOK_EVERY);
    }

    /// Look again in a moment: the speakers need a little time to show a change of the group.
    pub fn look_soon(&mut self) {
        self.asked = Some(Instant::now() + SETTLE - LOOK_EVERY);
    }

    /// A look is on its way and what is shown is not complete: nothing has been found yet, or a person asked to look again.
    pub fn searching(&self) -> bool {
        self.pretend_searching || (self.looking.load(Ordering::SeqCst) && (self.glance.is_empty() || self.again))
    }
}

impl Default for Watch {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::tests::in_language;
    use crate::ui::gui::phone::narrow;

    fn p(room: &str, id: &str) -> Player {
        Player::new(&format!("192.0.2.{}", 10 + id.len()), id, room)
    }

    fn here() -> Player {
        p("Demo room", "RINCON_HERE")
    }

    fn glance_of(rooms: &[(&str, &str, RoomState, &[&str])]) -> Vec<RoomLine> {
        let all: Vec<Player> = rooms.iter().map(|(n, id, _, _)| p(n, id)).collect();
        rooms.iter().enumerate().map(|(i, (_, _, state, with))| RoomLine { room: all[i].clone(), state: *state, with: all.iter().filter(|q| with.contains(&q.uuid.as_str())).cloned().collect() }).collect()
    }

    fn house() -> Vec<RoomLine> {
        glance_of(&[
            ("Demo room", "RINCON_HERE", RoomState::Playing, &["RINCON_K"]),
            ("Kitchen", "RINCON_K", RoomState::Playing, &["RINCON_HERE"]),
            ("Den", "RINCON_D", RoomState::Paused, &["RINCON_B"]),
            ("Bedroom", "RINCON_B", RoomState::Quiet, &["RINCON_D"]),
            ("Attic", "RINCON_A", RoomState::Quiet, &[]),
        ])
    }

    fn names(lines: &[Line]) -> Vec<&str> {
        lines.iter().map(|l| l.name.as_str()).collect()
    }

    #[test]
    fn the_room_that_is_controlled_comes_first_then_its_group_then_the_rest_a_to_z() {
        let seen = lines(&here(), &["Kitchen".into()], &house(), &[], false);
        assert_eq!(names(&seen), ["Demo room", "Kitchen", "Attic", "Bedroom", "Den"]);
        assert_eq!(seen.iter().map(|l| l.together).collect::<Vec<_>>(), [true, true, false, false, false]);
        // a room that plays together with others elsewhere says with whom
        assert_eq!(seen[4].with, ["Bedroom"]);
        assert!(!seen[0].twin && seen.iter().all(|l| !l.twin));
    }

    #[test]
    fn before_the_first_look_the_rooms_the_window_knows_are_listed_without_a_state() {
        let known = [here(), p("Kitchen", "RINCON_K"), p("Kitchen", "RINCON_K")];
        let seen = lines(&here(), &[], &[], &known, false);
        assert_eq!(names(&seen), ["Demo room", "Kitchen"], "one unit heard twice is one room");
        assert!(seen.iter().all(|l| l.state.is_none()));
        assert_eq!(state_word(&seen[1]), "");
        // this room is there even when nobody has listed it
        assert_eq!(names(&lines(&here(), &[], &[], &[], false)), ["Demo room"]);
    }

    #[test]
    fn two_rooms_with_the_same_name_stay_two_rooms_and_the_address_tells_them_apart() {
        let all = glance_of(&[("Demo room", "RINCON_HERE", RoomState::Playing, &[]), ("Kitchen", "RINCON_K1", RoomState::Playing, &[]), ("kitchen", "RINCON_K22", RoomState::Paused, &[])]);
        let seen = lines(&here(), &[], &all, &[], false);
        let kitchens: Vec<&Line> = seen.iter().filter(|l| l.name.eq_ignore_ascii_case("kitchen")).collect();
        assert_eq!(kitchens.len(), 2);
        assert!(kitchens.iter().all(|l| l.twin) && !seen[0].twin);
        assert_ne!(kitchens[0].id, kitchens[1].id);
        assert_ne!(spoken_name(kitchens[0]), spoken_name(kitchens[1]));
        assert!(spoken_name(kitchens[0]).contains("192.0.2."), "{}", spoken_name(kitchens[0]));
        // and each can be picked by its id
        let picks = actions("RINCON_HERE", &seen, &[], false, false).join;
        assert_eq!(picks.len(), 2);
        assert_ne!(picks[0].id, picks[1].id);
        assert_ne!(picks[0].shown, picks[1].shown, "the two buttons are told apart");
    }

    #[test]
    fn who_plays_with_this_room_follows_what_the_room_says_now_not_an_old_look() {
        // the look says Kitchen plays with us, the room says it plays alone now: it left a moment ago
        let seen = lines(&here(), &[], &house(), &[], false);
        assert_eq!(seen.iter().filter(|l| l.together).count(), 1);
        // the room says Den: Den is with us, whatever the look said
        let seen = lines(&here(), &["Den".into()], &house(), &[], false);
        assert_eq!(seen.iter().filter(|l| l.together).map(|l| l.name.as_str()).collect::<Vec<_>>(), ["Demo room", "Den"]);
    }

    #[test]
    fn a_room_that_can_not_be_reached_is_marked_and_the_others_are_not() {
        let seen = lines(&here(), &[], &house(), &[], true);
        assert_eq!(seen[0].state, Some(RoomState::Unreachable));
        assert_eq!(seen[1].state, Some(RoomState::Quiet), "the others keep their own");
    }

    #[test]
    fn every_state_has_a_word_in_every_language() {
        let line = |state, with: &[&str], together| Line { id: "a".into(), name: "Kitchen".into(), address: "x".into(), state, with: with.iter().map(|s| s.to_string()).collect(), together, twin: false };
        for language in ["en", "nl", "xx"] {
            in_language(language, || {
                let words: Vec<String> = [Some(RoomState::Playing), Some(RoomState::Paused), Some(RoomState::Quiet), Some(RoomState::Unreachable)].into_iter().map(|s| state_word(&line(s, &[], false))).collect();
                assert!(words.iter().all(|w| !w.is_empty()), "{language}: {words:?}");
                let mut sorted = words.clone();
                sorted.dedup();
                assert_eq!(sorted.len(), 4, "{language}: four states, four words: {words:?}");
                let with = state_word(&line(Some(RoomState::Playing), &["Den", "Hall"], false));
                assert!(with.contains("Den") && with.contains("Hall"), "{language}: {with}");
                // in this room's own group the word is the room's, not "with"
                assert_eq!(state_word(&line(Some(RoomState::Playing), &["Den"], true)), words[0]);
            });
        }
        assert_eq!(state_word(&line(Some(RoomState::Playing), &["Den", "Hall"], false)), "With Den and Hall");
        assert_eq!(state_word(&line(None, &[], false)), "");
    }

    #[test]
    fn the_actions_are_only_what_applies() {
        // alone in the house: nothing to do
        let alone = lines(&here(), &[], &glance_of(&[("Demo room", "RINCON_HERE", RoomState::Playing, &[])]), &[], false);
        assert!(!actions("RINCON_HERE", &alone, &[], false, true).any());
        // a line-in of its own is an action by itself
        assert!(actions("RINCON_HERE", &alone, &[], true, true).line_in_own);
        // with other rooms
        let seen = lines(&here(), &[], &house(), &[], false);
        let a = actions("RINCON_HERE", &seen, &[p("Attic", "RINCON_A")], false, true);
        let ids = |v: &[Pick]| v.iter().map(|p| p.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&a.join), ["RINCON_A", "RINCON_B", "RINCON_D", "RINCON_K"].map(String::from), "everything but this room, A to Z");
        assert!(!a.leave, "alone in its group");
        assert_eq!(ids(&a.move_to).len(), 4);
        assert_eq!(ids(&a.line_in), ["RINCON_A"]);
        // a room that plays nothing has no music to take; a room that does not answer is nobody's choice
        assert!(!ids(&a.move_here).contains(&"RINCON_A".to_string()) && ids(&a.move_here).contains(&"RINCON_D".to_string()));
        // what plays here can't move (the TV): no list of rooms to send it to
        assert!(actions("RINCON_HERE", &seen, &[], false, false).move_to.is_empty());
        // in a group: leave is there, and the room that plays with us is not offered to join
        let grouped = lines(&here(), &["Kitchen".into()], &house(), &[], false);
        let a = actions("RINCON_HERE", &grouped, &[], false, true);
        assert!(a.leave && !ids(&a.join).contains(&"RINCON_K".to_string()));
        // a room that can't be reached is offered for nothing
        let mut lost = house();
        lost[2].state = RoomState::Unreachable;
        let a = actions("RINCON_HERE", &lines(&here(), &[], &lost, &[], false), &[], false, true);
        assert!(!ids(&a.join).contains(&"RINCON_D".to_string()) && !ids(&a.move_to).contains(&"RINCON_D".to_string()));
    }

    #[test]
    fn a_long_name_is_cut_after_a_whole_word() {
        assert_eq!(short_name("Kitchen", 60), "Kitchen");
        let long = "A room with a name that goes on ".repeat(20);
        let cut = short_name(&long, 60);
        assert!(cut.chars().count() <= 63 && cut.ends_with("..."), "{cut}");
        assert!(long.starts_with(cut.trim_end_matches("...")) && cut.trim_end_matches("...").ends_with(|c: char| !c.is_whitespace()));
        assert!(!cut.trim_end_matches("...").ends_with("goe"), "no word is broken: {cut}");
        // one long word has no place to cut: it is cut where it must be
        assert_eq!(short_name(&"x".repeat(100), 10), format!("{}...", "x".repeat(10)));
        assert_eq!(short_name("", 10), "");
    }

    #[test]
    fn a_picture_is_only_made_when_a_word_asks_for_it() {
        let looks = |w: &[&str]| w.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(picture(&looks(&["plain", "own"]), &here()).is_none());
        let pic = picture(&looks(&["rooms"]), &here()).unwrap();
        assert_eq!(pic.glance.len(), 4);
        let pic = picture(&looks(&["roomsame", "rooms"]), &here()).unwrap();
        assert_eq!(pic.glance.iter().filter(|l| l.room.room == "Kitchen").count(), 2);
        assert!(picture(&looks(&["roomalone"]), &here()).unwrap().glance.len() == 1);
    }

    // ----- drawn

    fn model(lines: Vec<Line>, actions: Actions) -> Model {
        Model { here: "RINCON_HERE".into(), lines, actions, pause_all: true, ..Default::default() }
    }

    fn full(language_names: bool) -> Model {
        let name = |s: &str| if language_names { format!("A room with a name {s} {s} {s}") } else { s.to_string() };
        let mut all = house();
        all[1].room.room = name("Kitchen");
        let seen = lines(&here(), &[all[1].room.room.clone()], &all, &[], false);
        let a = actions("RINCON_HERE", &seen, &[p("Attic", "RINCON_A")], true, true);
        let mut m = model(seen, a);
        m.resume_all = true;
        m.volume = Some(Volume::Group { group: 40, rooms: vec![RoomLevel { id: "RINCON_HERE".into(), name: "Demo room".into(), level: 30, fixed: false }, RoomLevel { id: "RINCON_K".into(), name: name("Kitchen"), level: 50, fixed: true }] });
        m
    }

    fn open_all() -> Open {
        Open { actions: true, menu: Some(Menu::Join) }
    }

    #[test]
    fn the_page_fits_every_window_in_both_languages_with_everything_open() {
        for (long, menu) in [(false, Menu::Join), (true, Menu::MoveHere), (false, Menu::LineIn)] {
            let m = full(long);
            let mut open = Open { actions: true, menu: Some(menu) };
            let mut all = Vec::new();
            for language in ["en", "nl"] {
                in_language(language, || {
                    for (width, zoom, points) in narrow::sizes() {
                        let frame = narrow::settled(&narrow::Window::sized(zoom), points, &mut |ui| {
                            show(ui, &m, &mut open);
                        });
                        if let Some(p) = narrow::problem(&frame).or_else(|| narrow::cut_label(&frame, points)) {
                            all.push(format!("{language} {width} (text size {zoom}): {p}"));
                        }
                    }
                });
            }
            assert!(all.is_empty(), "{}", all.join("\n"));
        }
    }

    #[test]
    fn a_name_that_is_300_letters_long_takes_two_lines_and_the_rest_stays_in_reach() {
        let long = "A room with a name that goes on and on ".repeat(8).chars().take(300).collect::<String>();
        let mut all = house();
        all[1].room.room = long.clone();
        let seen = lines(&here(), &[], &all, &[], false);
        let mut m = model(seen.clone(), actions("RINCON_HERE", &seen, &[], false, true));
        m.lines.sort_by_key(|l| l.id != "RINCON_HERE");
        for (width, zoom, points) in narrow::sizes() {
            let window = narrow::Window::sized(zoom);
            let frame = narrow::settled(&window, points, &mut |ui| {
                show(ui, &m, &mut Open::default());
            });
            let tall = frame.used.height();
            // four short rooms and one that is 300 letters long: at most two lines for it, so the page is not much longer than its rows
            let rows = frame.rows.iter().filter(|r| r.contains("A room with a name") || r.contains("goes on")).count();
            assert!(rows <= 2 + 1, "{width}/{zoom}: the name has {rows} lines: {:?}", frame.rows);
            assert!(frame.cut.iter().any(|c| c.starts_with("A room with a name")), "{width}/{zoom}: the long name ends in ...");
            assert!(tall < 1000.0 * zoom, "{width}/{zoom}: the page is {tall} tall");
        }
    }

    #[test]
    fn the_buttons_stay_in_view_under_a_long_name() {
        // Pause everywhere is the first thing on the page: a name in a row below it cannot push it away
        let long = "word ".repeat(60);
        let mut all = house();
        all[1].room.room = long.trim().to_string();
        let seen = lines(&here(), &[all[1].room.room.clone()], &all, &[], false);
        let m = model(seen.clone(), actions("RINCON_HERE", &seen, &[], false, true));
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let frame = narrow::settled(&window, 316.0, &mut |ui| {
            show(ui, &m, &mut Open { actions: true, menu: None });
        });
        let pause = frame.nodes.iter().find(|n| n.label() == Some("Pause everywhere")).and_then(|n| n.bounds()).expect("Pause everywhere is in the tree");
        assert!(pause.y1 < 140.0, "Pause everywhere is at {pause:?}");
        for action in ["Play together with...", "Leave the group", "Move the music here from...", "Move the music to..."] {
            let b = frame.nodes.iter().find(|n| n.label() == Some(action)).and_then(|n| n.bounds());
            // the room that is controlled is the first row: its actions follow it directly
            assert!(b.is_some_and(|b| b.y1 < 520.0), "{action} is at {b:?}");
        }
    }

    #[test]
    fn every_row_and_action_has_a_spoken_name_and_the_current_room_is_told_apart() {
        let m = full(false);
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let mut open = open_all();
        let frame = narrow::settled(&window, 316.0, &mut |ui| {
            show(ui, &m, &mut open);
        });
        let labels: Vec<&str> = frame.nodes.iter().filter_map(|n| n.label()).collect();
        for want in ["Demo room, Playing", "Kitchen, Playing", "Den, With Bedroom", "Bedroom, With Den", "Pause everywhere", "Resume what I paused", "Play together with...", "Leave the group", "Line-in..."] {
            assert!(labels.contains(&want), "{want:?} is not in {labels:?}");
        }
        // the room you control says so, and what a tap does
        let here = frame.nodes.iter().find(|n| n.label() == Some("Demo room, Playing")).unwrap();
        assert!(here.description().is_some_and(|d| d.contains("room you control")), "{:?}", here.description());
        let den = frame.nodes.iter().find(|n| n.label() == Some("Den, With Bedroom")).unwrap();
        assert!(den.description().is_some_and(|d| d.contains("Tap to control")), "{:?}", den.description());
        // the slider buttons have names too
        assert!(labels.iter().any(|l| l.contains("volume, whole group") && l.to_lowercase().contains("lower")), "{labels:?}");
        // everything that can be pressed is a finger tall
        assert!(frame.pressable.iter().all(|r| r.height() >= 47.5), "{:?}", frame.pressable.iter().filter(|r| r.height() < 47.5).collect::<Vec<_>>());
    }

    /// Tap the control with this name, in a page drawn from `m`. The reply of the last frame, and what was open after it.
    fn tap(m: &Model, name: &str, open: &mut Open) -> Option<Reply> {
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let frame = narrow::settled(&window, 316.0, &mut |ui| {
            show(ui, m, open);
        });
        let b = frame.nodes.iter().find(|n| n.label() == Some(name))?.bounds()?;
        let at = egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
        let mut seen = Reply::default();
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)], vec![]] {
            let r = window.frame_at(316.0, events, &mut |ui| {
                let r = show(ui, m, open);
                if r != Reply::default() {
                    seen = r;
                }
            });
            drop(r);
        }
        Some(seen)
    }

    #[test]
    fn a_tap_on_another_room_switches_to_it_and_a_tap_on_this_room_opens_its_actions() {
        let m = full(false);
        let mut open = Open::default();
        let r = tap(&m, "Den, With Bedroom", &mut open).expect("the row is there");
        assert_eq!(r.switch.as_deref(), Some("RINCON_D"));
        assert_eq!(open, Open::default(), "nothing opened");
        // this room: no switch, its actions open, and again they close
        let r = tap(&m, "Demo room, Playing", &mut open).unwrap();
        assert_eq!(r, Reply::default());
        assert!(open.actions);
        tap(&m, "Demo room, Playing", &mut open).unwrap();
        assert!(!open.actions);
    }

    #[test]
    fn a_room_that_can_not_be_reached_is_not_a_button_and_the_others_still_are() {
        let mut m = full(false);
        m.lines.retain(|l| l.id != "RINCON_D" && l.id != "RINCON_B");
        m.lines.iter_mut().find(|l| l.id == "RINCON_A").unwrap().state = Some(RoomState::Unreachable);
        let mut open = Open::default();
        // a screen reader hears that it can't be reached, and finds no button to press
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let frame = narrow::settled(&window, 316.0, &mut |ui| {
            show(ui, &m, &mut open);
        });
        let node = frame.nodes.iter().find(|n| n.label() == Some("Attic, Can't reach")).unwrap_or_else(|| panic!("its row is there: {:?}", frame.nodes.iter().filter_map(|n| n.label().map(String::from)).collect::<Vec<_>>()));
        assert_ne!(node.role(), Role::Button);
        assert!(tap(&m, "Attic, Can't reach", &mut open).is_some_and(|r| r.switch.is_none()));
        assert_eq!(tap(&m, "Kitchen, Playing", &mut open).unwrap().switch.as_deref(), Some("RINCON_K"));
    }

    #[test]
    fn each_action_says_which_room_it_is_about() {
        let m = full(false);
        let (mut a, mut b, mut c, mut d, mut e) = (Open::default(), Open::default(), Open::default(), Open::default(), Open::default());
        a.actions = true;
        a.menu = Some(Menu::Join);
        assert_eq!(tap(&m, "Attic", &mut a).unwrap().join.as_deref(), Some("RINCON_A"));
        assert_eq!(a.menu, None, "the list closes once a room is picked");
        b.actions = true;
        b.menu = Some(Menu::MoveHere);
        assert_eq!(tap(&m, "Den", &mut b).unwrap().move_here.as_deref(), Some("RINCON_D"));
        c.actions = true;
        c.menu = Some(Menu::MoveTo);
        assert_eq!(tap(&m, "Bedroom", &mut c).unwrap().move_to.as_deref(), Some("RINCON_B"));
        d.actions = true;
        d.menu = Some(Menu::LineIn);
        assert_eq!(tap(&m, "this room's line-in", &mut d).unwrap().line_in, Some(None));
        e.actions = true;
        assert!(tap(&m, "Leave the group", &mut e).unwrap().leave);
        // the lists are folded away until their action is tapped
        let mut folded = Open { actions: true, menu: None };
        tap(&m, "Play together with...", &mut folded).unwrap();
        assert_eq!(folded.menu, Some(Menu::Join));
        tap(&m, "Play together with...", &mut folded).unwrap();
        assert_eq!(folded.menu, None);
    }

    #[test]
    fn pause_everywhere_and_resume_are_text_actions_and_resume_is_only_there_when_asked() {
        let mut m = full(false);
        let mut open = Open::default();
        assert!(tap(&m, "Pause everywhere", &mut open).unwrap().pause_all);
        assert!(tap(&m, "Resume what I paused", &mut open).unwrap().resume_all);
        m.resume_all = false;
        m.pause_all = false;
        assert!(tap(&m, "Pause everywhere", &mut open).is_none());
        assert!(tap(&m, "Resume what I paused", &mut open).is_none());
    }

    #[test]
    fn alone_the_page_says_so_and_looking_again_is_a_tap_away() {
        let alone = lines(&here(), &[], &[], &[], false);
        let mut m = model(alone, Actions::default());
        m.pause_all = false;
        let r = tap(&m, "Look again", &mut Open::default()).expect("the action is there");
        assert!(r.look_again);
        let window = narrow::Window::new();
        let frame = narrow::settled(&window, 316.0, &mut |ui| {
            show(ui, &m, &mut Open::default());
        });
        assert!(frame.text.contains("No other room found"), "{}", frame.text);
        // searching: the line says so, the list stays, and the sentence about being alone is not said while it looks
        m.searching = true;
        let frame = narrow::settled(&window, 316.0, &mut |ui| {
            show(ui, &m, &mut Open::default());
        });
        assert!(frame.text.contains("Looking for Sonos speakers") && frame.text.to_lowercase().contains("demo room") && !frame.text.contains("No other room"), "{}", frame.text);
    }

    #[test]
    fn the_volume_block_is_the_group_then_each_room_and_a_fixed_room_has_no_slider() {
        let m = full(false);
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let frame = narrow::settled(&window, 316.0, &mut |ui| {
            show(ui, &m, &mut Open::default());
        });
        let sliders = frame.nodes.iter().filter(|n| n.role() == Role::Slider).count();
        assert_eq!(sliders, 2, "the group's and the one room that can change; the other is fixed");
        assert!(frame.text.to_uppercase().contains("VOLUME FIXED"), "{}", frame.text);
        // moving the group slider by its plus button says so
        let mut open = Open::default();
        let r = tap(&m, "volume, whole group higher", &mut open);
        assert!(r.is_some_and(|r| r.group_volume == Some(41)));
        let r = tap(&m, "Demo room higher", &mut open);
        assert!(r.is_some_and(|r| r.room_volume == Some(("RINCON_HERE".to_string(), 31))));
        assert!(tap(&m, "Same level for every room", &mut open).unwrap().level_all);
    }

    #[test]
    fn the_other_volume_blocks_are_a_sentence_and_one_slider() {
        let mut m = full(false);
        m.volume = Some(Volume::FixedGroup);
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let frame = narrow::settled(&window, 316.0, &mut |ui| {
            show(ui, &m, &mut Open::default());
        });
        assert!(frame.text.contains("fixed") && frame.nodes.iter().all(|n| n.role() != Role::Slider), "{}", frame.text);
        m.volume = Some(Volume::ThisRoomOnly { level: 22 });
        let frame = narrow::settled(&window, 316.0, &mut |ui| {
            show(ui, &m, &mut Open::default());
        });
        assert!(frame.text.contains("only this room") || frame.text.contains("sets only this room"), "{}", frame.text);
        assert_eq!(frame.nodes.iter().filter(|n| n.role() == Role::Slider).count(), 1);
        let r = tap(&m, "volume higher", &mut Open::default());
        assert_eq!(r.and_then(|r| r.this_room_volume), Some(23));
        // an announcement holds the room: the sliders are dimmed and a line says why
        m.volume_held = true;
        let frame = narrow::settled(&window, 316.0, &mut |ui| {
            show(ui, &m, &mut Open::default());
        });
        assert!(frame.text.contains("announcement") || frame.text.to_lowercase().contains("announc"), "{}", frame.text);
        assert!(tap(&m, "volume higher", &mut Open::default()).is_none_or(|r| r.this_room_volume.is_none()));
    }

    #[test]
    fn the_rooms_page_never_paints_the_accent() {
        // blue means that something plays: the room that is controlled is white, and nothing else on this page is blue
        let source = include_str!("phone_rooms.rs");
        let code = source.split("#[cfg(test)]").next().unwrap();
        assert!(!code.contains("ACCENT"), "the Rooms page never paints the accent");
    }
}
