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
use crate::app::room_list::{self, Choices, Look, Member, Opener, RoomLine, RoomState};
use crate::domain::now::clean_text;
use crate::domain::Player;
use crate::i18n::{list_and, msg};

/// How many lines a room's name may take in its row. A longer name ends in "...": its row, and the buttons under it, stay in reach.
const NAME_ROWS: usize = 2;
/// The room a name needs beside the state word of its room; with less, the word goes under the name.
const NAME_BESIDE_MIN: f32 = 120.0;
/// Between the edge of a row and its words, and the width the chevron has at the right.
const SIDE: f32 = 12.0;
const CHEVRON: f32 = 36.0;
/// The least a row is tall.
const ROW: f32 = 56.0;
/// The longest a name is on a button or over a slider, in letters: a longer one is cut at a word and ends in "...".
const SHORT: usize = 60;
/// The longest a room's name is inside a button that names two rooms.
const PAIR: usize = 30;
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

/// What the page shows of the rooms `room_list::members` decided on: a clean name, and the address for a name that two rooms have.
#[cfg(test)]
pub fn lines(here: &Player, here_group: &[String], glance: &[RoomLine], known: &[Player], lost: bool) -> Vec<Line> {
    lines_of(&room_list::members(here, here_group, glance, known, &[], lost))
}

pub fn lines_of(members: &[Member]) -> Vec<Line> {
    let mut out: Vec<Line> = members
        .iter()
        .map(|m| Line {
            id: m.room.uuid.clone(),
            name: clean_text(&m.room.room),
            address: m.room.address.clone(),
            state: m.state,
            with: m.with.iter().map(|p| clean_text(&p.room)).collect(),
            together: m.together,
            twin: false,
        })
        .collect();
    let names: Vec<String> = out.iter().map(|l| l.name.to_lowercase()).collect();
    for l in out.iter_mut() {
        l.twin = names.iter().filter(|n| **n == l.name.to_lowercase()).count() > 1;
    }
    out
}

/// What a room says it is doing: its own word, "With Kitchen" for a room that plays together with others elsewhere, "Can't reach" for one
/// that does not answer. None while it is not known.
pub fn state_word(l: &Line) -> Option<String> {
    word_for(l, false)
}

/// The same for the room you control: it says so (whole messages, one for each state).
pub fn here_word(l: &Line) -> Option<String> {
    word_for(l, true)
}

fn word_for(l: &Line, here: bool) -> Option<String> {
    if here {
        return match l.state {
            Some(RoomState::Unreachable) => Some(msg!("window-rooms-this-unreachable")),
            Some(RoomState::Playing) => Some(msg!("window-rooms-this-playing")),
            Some(RoomState::Paused) => Some(msg!("window-rooms-this-paused")),
            Some(RoomState::Quiet) => Some(msg!("window-rooms-this-quiet")),
            None => None,
        };
    }
    match l.state {
        Some(RoomState::Unreachable) => Some(msg!("window-rooms-unreachable")),
        _ if !l.together && !l.with.is_empty() => Some(msg!("window-rooms-with", rooms = list_and(&l.with))),
        Some(RoomState::Playing) => Some(msg!("window-rooms-playing")),
        Some(RoomState::Paused) => Some(msg!("window-rooms-paused")),
        Some(RoomState::Quiet) => Some(msg!("window-rooms-quiet")),
        None => None,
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
    let name = short_name(&l.name, PAIR);
    Pick { id: l.id.clone(), shown: if l.twin { format!("{name}, {}", l.address) } else { name } }
}

/// What can be done with the room that is controlled. Only what applies: no list is there when it would be empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Actions {
    /// The name of the room that is controlled, as the buttons that name two rooms say it.
    pub here: String,
    /// Rooms to play together with: every other room that is not in the group already.
    pub join: Vec<Pick>,
    /// The room plays together with others, and can leave.
    pub leave: bool,
    /// This room has a TV input: a soundbar goes silent for the TV while it plays with another room.
    pub tv: bool,
    /// Rooms to take the music from. Not a room that plays nothing, and not one that does not answer.
    pub move_here: Vec<Pick>,
    /// Rooms to send the music to (only when what plays here can move: not the TV, not a line-in).
    pub move_to: Vec<Pick>,
    /// This room has a line-in of its own.
    pub line_in_own: bool,
    /// Other rooms that have a line-in.
    pub line_in: Vec<Pick>,
    /// Rooms to bring here in one go, each with a switch: the rooms that could join, and only when there are two or more (with one, Play
    /// together with does it).
    pub gather: Vec<Pick>,
    /// The names of the other rooms that play together with this room already, said over the switches.
    pub already: Vec<String>,
    /// The group is three rooms or more: one action lets every room play on its own. With two, Leave the group does it.
    pub dissolve: bool,
}

impl Actions {
    pub fn any(&self) -> bool {
        !self.join.is_empty() || self.leave || self.dissolve || !self.gather.is_empty() || !self.move_here.is_empty() || !self.move_to.is_empty() || self.line_in_own || !self.line_in.is_empty()
    }
}

/// The buttons for the room `here` from who can be picked (the rules are in `room_list::choices`).
pub fn actions_from(here: &str, lines: &[Line], c: &Choices, own_line_in: bool) -> Actions {
    let picks = |ids: &[String]| -> Vec<Pick> { ids.iter().filter_map(|id| lines.iter().find(|l| l.id == *id)).map(pick_of).collect() };
    Actions {
        here: lines.iter().find(|l| l.id == here).map(|l| short_name(&l.name, PAIR)).unwrap_or_default(),
        join: picks(&c.join),
        leave: c.leave,
        tv: false,
        move_here: picks(&c.move_here),
        move_to: picks(&c.move_to),
        line_in_own: own_line_in,
        line_in: picks(&c.line_in),
        gather: if c.join.len() >= 2 { picks(&c.join) } else { Vec::new() },
        already: lines.iter().filter(|l| l.together && l.id != here).map(|l| short_name(&l.name, PAIR)).collect(),
        dissolve: c.leave && lines.iter().filter(|l| l.together).count() >= 3,
    }
}

/// The switch of a room was pressed: on becomes off and off becomes on.
pub fn toggled(ticked: &mut Vec<String>, id: &str) {
    match ticked.iter().position(|t| t == id) {
        Some(at) => {
            ticked.remove(at);
        }
        None => ticked.push(id.to_string()),
    }
}

/// The rooms that are switched on and still there to bring, in the order of the list. A room that joined, or went, since is not.
pub fn brought(ticked: &[String], list: &[Pick]) -> Vec<String> {
    list.iter().filter(|p| ticked.contains(&p.id)).map(|p| p.id.clone()).collect()
}

/// The actions for the room `here`, from the rooms listed (for the tests: the page gets its choices from the members).
#[cfg(test)]
pub fn actions(here: &str, lines: &[Line], line_in_rooms: &[Player], own_line_in: bool, can_move: bool) -> Actions {
    let members: Vec<Member> = lines.iter().map(|l| Member { room: Player::new(&l.address, &l.id, &l.name), state: l.state, with: Vec::new(), together: l.together }).collect();
    actions_from(here, lines, &room_list::choices(&members, here, line_in_rooms, can_move), own_line_in)
}

/// Which of the lists of rooms under the actions is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    Join,
    Gather,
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
    /// An action runs: what it is doing, and which button started it.
    pub working: Option<Working>,
    /// The last look could not read the rooms: the list may be out of date.
    pub stale: bool,
    /// The rooms switched on in the list of Bring rooms here (unit ids).
    pub ticked: Vec<String>,
    /// Rooms that were left out and that a yes would bring: the question shows until it is answered.
    pub offer: Option<OfferShown>,
}

/// The question about rooms that were left out: what each loses, and which rooms a yes brings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OfferShown {
    pub text: String,
    pub offer: crate::app::gather_window::Offer,
}

/// The button that started an action, said by what it is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    PauseAll,
    ResumeAll,
    Join(String),
    Leave,
    MoveHere(String),
    MoveTo(String),
    LineIn(Option<String>),
    /// Bring the rooms that are switched on.
    Gather,
    /// Bring the rooms of the question too.
    GatherAnyway,
    /// Let every room of the group play on its own.
    Dissolve,
}

/// An action that runs: the words at the top of the page, and the button that keeps its pressed look while the others that would clash are dimmed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Working {
    pub said: String,
    pub key: Key,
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
    /// A switch of the list of Bring rooms here was pressed (the room's unit id).
    pub tick: Option<String>,
    /// Bring these rooms here (the ones that are switched on).
    pub gather: Option<Vec<String>>,
    /// Yes to the question: bring these rooms too, although what they play stops.
    pub gather_anyway: Option<crate::app::gather_window::Offer>,
    /// No to the question.
    pub gather_no: bool,
    /// Let every room of the group play on its own.
    pub dissolve: bool,
    /// The button that started an action.
    pub key: Option<Key>,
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
    let mark = if r.tap == Tap::Nothing { 0.0 } else { CHEVRON };
    let inner = (width - 2.0 * SIDE - mark).max(24.0);
    // (a long word, like "This room, playing" at the largest text, wraps instead of running under the chevron)
    let state = (!r.state.is_empty()).then(|| galley(ui, mono_sized(r.state, 12.0).color(ink), Some(inner)));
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

/// A small label over a block of rooms: the name over a group, as on every other page.
fn label(ui: &mut egui::Ui, text: &str) {
    phone_widgets::group_label(ui, text);
}

/// Draw the page. `open` is what is folded out, and the page changes it itself.
pub fn show(ui: &mut egui::Ui, m: &Model, open: &mut Open) -> Reply {
    let mut reply = Reply::default();
    if let Some(w) = &m.working {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add(egui::Spinner::new().size(18.0).color(MUTED));
            ui.add(egui::Label::new(prose_sized(w.said.clone(), 14.0)).wrap());
        });
    }
    // the list may be old: said first, because it is why the rest of the page may not be right
    if m.stale && !m.searching {
        ui.add_space(6.0);
        ui.add(egui::Label::new(prose_sized(msg!("window-rooms-stale"), 16.0).color(PAPER)).wrap());
        if phone_widgets::text_action(ui, &super::theme::capitalised(&msg!("window-look-again"))).clicked() {
            reply.look_again = true;
        }
        ui.add_space(8.0);
    }
    if m.pause_all && text_button(ui, &m.working, Key::PauseAll, &msg!("window-rooms-pause-all"), &msg!("window-pause-everywhere-tip")) {
        reply.pause_all = true;
        reply.key = Some(Key::PauseAll);
    }
    if m.pause_all {
        // a phone shows no tooltip: what Pause everywhere does is said on the page
        phone_widgets::note(ui, &msg!("window-rooms-pause-note"));
    }
    if m.resume_all && text_button(ui, &m.working, Key::ResumeAll, &msg!("window-rooms-resume-all"), &msg!("window-resume-everywhere-tip")) {
        reply.resume_all = true;
        reply.key = Some(Key::ResumeAll);
    }
    if m.searching {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add(egui::Spinner::new().size(18.0).color(MUTED));
            ui.add(egui::Label::new(prose_sized(msg!("window-searching"), 14.0)).wrap());
        });
    }
    if let Some(offer) = &m.offer {
        offer_block(ui, offer, &m.working, &mut reply);
    }
    if open.actions && !m.actions.any() {
        *open = Open::default();
    }
    let together = m.lines.iter().filter(|l| l.together).count() > 1;
    let mut section = None;
    let mut hinted = false;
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
        let seen = if here { here_word(l) } else { word.clone() };
        let shown = seen.as_deref().unwrap_or("");
        let spoken = spoken_name(l);
        let reach = l.state != Some(RoomState::Unreachable);
        let tap = if here { if m.actions.any() { Tap::Actions(open.actions) } else { Tap::Nothing } } else if reach { Tap::Switch } else { Tap::Nothing };
        let label = match &word {
            Some(w) => msg!("window-rooms-row", room = spoken.as_str(), state = w.as_str()),
            None => spoken.clone(),
        };
        let hint = match tap {
            Tap::Switch => msg!("window-rooms-row-hint"),
            Tap::Actions(_) => msg!("window-rooms-row-here-hint"),
            Tap::Nothing if here => msg!("window-rooms-row-here-plain"),
            Tap::Nothing => String::new(),
        };
        if !here && reach && !hinted {
            // once, where the other rooms start: a tap on one controls it
            hinted = true;
            ui.add_space(4.0);
            phone_widgets::note(ui, &msg!("window-rooms-tap-hint"));
            ui.add_space(4.0);
        }
        let r = row(ui, &Row { name: &l.name, sub: l.twin.then_some(l.address.as_str()), state: shown, here, tap, label: &label, hint: &hint });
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
            actions_block(ui, &m.actions, &m.ticked, &m.working, open, &mut reply);
        }
    }
    if m.lines.iter().any(|l| l.twin) {
        ui.add_space(10.0);
        phone_widgets::note(ui, &msg!("window-rooms-twin-note"));
    }
    let alone = m.lines.len() <= 1;
    if alone && !m.stale && !m.searching {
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

/// Whether a button may be pressed while an action runs: the one that started it keeps its pressed look, the rest dim.
fn gate<R>(ui: &mut egui::Ui, working: &Option<Working>, key: &Key, draw: impl FnOnce(&mut egui::Ui, bool) -> R) -> R {
    match working {
        None => draw(ui, false),
        Some(w) if &w.key == key => draw(ui, true),
        Some(_) => ui.add_enabled_ui(false, |ui| draw(ui, false)).inner,
    }
}

/// A text action. True when it was pressed.
fn text_button(ui: &mut egui::Ui, working: &Option<Working>, key: Key, label: &str, tip: &str) -> bool {
    let label = super::theme::capitalised(label);
    let ours = working.as_ref().is_some_and(|w| w.key == key);
    gate(ui, working, &key, |ui, _| {
        let r = phone_widgets::text_action(ui, &label).on_hover_text(tip);
        r.clicked() && !ours
    })
}

/// A button that names its result. True when it was pressed.
fn do_button(ui: &mut egui::Ui, working: &Option<Working>, key: Key, label: &str) -> bool {
    gate(ui, working, &key, |ui, pressed| if pressed { phone_widgets::button_filled(ui, label); false } else { phone_widgets::button(ui, label).clicked() })
}

/// The name of an action that opens or does something: its words at the left, a chevron at the right that turns while it is open (`None`: it opens
/// nothing), a line under it. At least 52 tall, and the words wrap.
fn head(ui: &mut egui::Ui, label: &str, open: Option<bool>) -> egui::Response {
    let width = ui.available_width();
    let mark = if open.is_some() { CHEVRON } else { 0.0 };
    let g = galley(ui, prose_sized(label, 16.0).color(PAPER), Some((width - mark - SIDE).max(24.0)));
    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, (g.size().y + 20.0).max(52.0)), Sense::click());
    let painter = ui.painter();
    painter.galley(egui::pos2(rect.left(), rect.center().y - g.size().y / 2.0), g, PAPER);
    if let Some(open) = open {
        let c = egui::pos2(rect.right() - SIDE - 4.0, rect.center().y);
        let stroke = Stroke::new(2.0, if open || r.is_pointer_button_down_on() { PAPER } else { MUTED });
        let tip = if open { -4.0 } else { 4.0 };
        painter.line_segment([egui::pos2(c.x - 7.0, c.y - tip * 0.75), egui::pos2(c.x, c.y + tip)], stroke);
        painter.line_segment([egui::pos2(c.x, c.y + tip), egui::pos2(c.x + 7.0, c.y - tip * 0.75)], stroke);
    }
    painter.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, if open == Some(true) { PAPER } else { LINE }));
    phone_widgets::focus_ring(ui, &r, rect);
    let enabled = ui.is_enabled();
    r.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    if let Some(open) = open {
        ui.ctx().accesskit_node_builder(r.id, |b| b.set_expanded(open));
    }
    r
}

/// What can be done with the room that is controlled, under its row. Each action is a block of its own: its name, then (when it opens) what it does
/// in a sentence, then the buttons that each say their result.
fn actions_block(ui: &mut egui::Ui, a: &Actions, ticked: &[String], working: &Option<Working>, open: &mut Open, reply: &mut Reply) {
    // a list that has no room left to pick from is not left open
    let empty = match open.menu {
        Some(Menu::Join) => a.join.is_empty(),
        Some(Menu::Gather) => a.gather.is_empty(),
        Some(Menu::MoveHere) => a.move_here.is_empty(),
        Some(Menu::MoveTo) => a.move_to.is_empty(),
        Some(Menu::LineIn) => !a.line_in_own && a.line_in.is_empty(),
        None => false,
    };
    if empty {
        open.menu = None;
    }
    ui.add_space(8.0);
    let here = a.here.as_str();
    // the name of an action that opens a list: true while it is open
    let fold = |ui: &mut egui::Ui, open: &mut Open, menu: Menu, text: String, tip: Option<String>| -> bool {
        let mut r = head(ui, &text, Some(open.menu == Some(menu)));
        if let Some(tip) = tip {
            r = r.on_hover_text(tip);
        }
        if r.clicked() {
            open.menu = if open.menu == Some(menu) { None } else { Some(menu) };
        }
        open.menu == Some(menu)
    };
    let note = |ui: &mut egui::Ui, text: String| {
        ui.add_space(6.0);
        phone_widgets::note(ui, &text);
        ui.add_space(8.0);
    };
    if !a.join.is_empty() {
        if fold(ui, open, Menu::Join, msg!("window-rooms-join"), None) {
            note(ui, if a.tv { msg!("window-rooms-join-note") } else { msg!("window-rooms-join-note-plain") });
            for p in &a.join {
                if do_button(ui, working, Key::Join(p.id.clone()), &msg!("window-rooms-do-join", room = p.shown.as_str())) {
                    reply.join = Some(p.id.clone());
                    reply.key = Some(Key::Join(p.id.clone()));
                }
            }
        }
        ui.add_space(12.0);
    }
    if a.leave {
        if text_button(ui, working, Key::Leave, &msg!("window-rooms-leave"), &msg!("window-leave-group-tip")) {
            reply.leave = true;
            reply.key = Some(Key::Leave);
        }
        note(ui, msg!("window-rooms-leave-note"));
        ui.add_space(4.0);
    }
    if a.dissolve {
        if text_button(ui, working, Key::Dissolve, &msg!("window-rooms-dissolve"), &msg!("window-dissolve-tip")) {
            reply.dissolve = true;
            reply.key = Some(Key::Dissolve);
        }
        note(ui, msg!("window-rooms-dissolve-note"));
        ui.add_space(4.0);
    }
    if !a.move_here.is_empty() {
        if fold(ui, open, Menu::MoveHere, msg!("window-rooms-move-here"), None) {
            note(ui, msg!("window-rooms-move-here-note"));
            for p in &a.move_here {
                if do_button(ui, working, Key::MoveHere(p.id.clone()), &msg!("window-rooms-do-move-here", room = p.shown.as_str(), here = here)) {
                    reply.move_here = Some(p.id.clone());
                    reply.key = Some(Key::MoveHere(p.id.clone()));
                }
            }
        }
        ui.add_space(12.0);
    }
    if !a.move_to.is_empty() {
        if fold(ui, open, Menu::MoveTo, msg!("window-rooms-move-to"), None) {
            note(ui, msg!("window-rooms-move-to-note"));
            for p in &a.move_to {
                if do_button(ui, working, Key::MoveTo(p.id.clone()), &msg!("window-rooms-do-move-to", room = p.shown.as_str())) {
                    reply.move_to = Some(p.id.clone());
                    reply.key = Some(Key::MoveTo(p.id.clone()));
                }
            }
        }
        ui.add_space(12.0);
    }
    if a.line_in_own || !a.line_in.is_empty() {
        if fold(ui, open, Menu::LineIn, msg!("window-rooms-line-in"), Some(msg!("window-line-in-tip"))) {
            note(ui, msg!("window-rooms-line-in-note"));
            if a.line_in_own && do_button(ui, working, Key::LineIn(None), &msg!("window-rooms-do-line-in-own", here = here)) {
                reply.line_in = Some(None);
                reply.key = Some(Key::LineIn(None));
            }
            for p in &a.line_in {
                if do_button(ui, working, Key::LineIn(Some(p.id.clone())), &msg!("window-rooms-do-line-in-other", room = p.shown.as_str(), here = here)) {
                    reply.line_in = Some(Some(p.id.clone()));
                    reply.key = Some(Key::LineIn(Some(p.id.clone())));
                }
            }
        }
        ui.add_space(12.0);
    }
    // (last, so the actions that were there before keep their place on a small screen)
    if !a.gather.is_empty() {
        if fold(ui, open, Menu::Gather, msg!("window-rooms-gather"), None) {
            note(ui, msg!("window-rooms-gather-note"));
            if !a.already.is_empty() {
                phone_widgets::note(ui, &msg!("window-rooms-gather-already", rooms = list_and(&a.already)));
                ui.add_space(8.0);
            }
            // the switches are held while the rooms are being brought
            ui.add_enabled_ui(working.is_none(), |ui| {
                for p in &a.gather {
                    if phone_widgets::switch(ui, &p.shown, ticked.contains(&p.id)).clicked() {
                        reply.tick = Some(p.id.clone());
                    }
                }
            });
            ui.add_space(6.0);
            let chosen = brought(ticked, &a.gather);
            if chosen.is_empty() {
                ui.add_enabled_ui(false, |ui| phone_widgets::button(ui, &msg!("window-rooms-do-gather-none")));
            } else if do_button(ui, working, Key::Gather, &msg!("window-rooms-do-gather", count = (chosen.len() as i64))) {
                reply.gather = Some(chosen);
                reply.key = Some(Key::Gather);
            }
        }
        ui.add_space(12.0);
    }
}

/// The question about the rooms that were left out: what each of them loses, and the two answers. It stays until it is answered.
fn offer_block(ui: &mut egui::Ui, offer: &OfferShown, working: &Option<Working>, reply: &mut Reply) {
    ui.add_space(10.0);
    label(ui, &msg!("window-gather-offer-title"));
    ui.add(egui::Label::new(prose_sized(offer.text.clone(), 14.0).color(PAPER)).wrap());
    ui.add_space(8.0);
    if do_button(ui, working, Key::GatherAnyway, &msg!("window-gather-offer-yes", count = (offer.offer.count() as i64))) {
        reply.gather_anyway = Some(offer.offer.clone());
        reply.key = Some(Key::GatherAnyway);
    }
    if working.is_none() && phone_widgets::text_action(ui, &super::theme::capitalised(&msg!("window-gather-offer-no"))).clicked() {
        reply.gather_no = true;
    }
    ui.add_space(8.0);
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
                // two rooms can have the same (shortened) name: each slider has its own id, from the room, so they never share a movement or a drag
                if ui.push_id(&r.id, |ui| phone_widgets::slider(ui, &short_name(&r.name, SHORT), &mut level, 0, 100, &|x| x.to_string())).inner.changed() {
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
    /// An action that runs (the page says so, and the button that started it keeps its look).
    pub working: Option<Key>,
    /// What the line at the top says: how the last action went.
    pub status: Option<Result<String, String>>,
    /// Something was paused, so Resume is offered.
    pub resume: bool,
    /// The last look could not read the rooms.
    pub stale: bool,
    /// The room has no TV input (so the note of Play together has no TV sentence).
    pub no_tv: bool,
    /// The rooms whose switch is on under Bring rooms here.
    pub ticked: Vec<String>,
    /// The question about rooms that were left out.
    pub offer: Option<crate::app::gather_window::Offer>,
}

/// The words of `SONOSTUNE_LOOK` that are for this page: `rooms` (three other rooms, one playing, one paused, one quiet), `group` (this room plays
/// with Kitchen, Den and Bedroom play together elsewhere), `same` (two rooms called Kitchen), `lost` (Bedroom does not answer), `longname` (the
/// name of Kitchen is 300 letters long), `levels` (the group's volume and each room's), `fixed` (the volume of every room is fixed), `unreadable`
/// (the levels can't be read), `searching`, `gone` (this room can't be reached), `actions`, and `join`, `movehere`, `moveto` or `linein` (that list
/// is open). `gather` (Bring rooms here is open, with Kitchen and Den switched on), `gatheroffer` (the same, and the question about a room that plays
/// something of its own), `roomthree` (the group is three rooms, so Let every room play on its own is there). Also `roomresume` (Resume what I paused is offered), `roomworkmove` and `roomworkpause` (that action runs), `roomdonemove`, `roomfailmove`,
/// `roomdonepause` and `roomfailpause` (the line at the top says how it went). None when none of them is there.
pub fn picture(looks: &[String], here: &Player) -> Option<Picture> {
    let has = |w: &str| looks.iter().any(|l| l == w);
    const WORDS: [&str; 28] = ["gather", "gatheroffer", "roomthree", "roomnotv", "roomstale", "rooms", "group", "roomsame", "roomlost", "roomlong", "levels", "fixed", "unreadable", "roomsearch", "roomgone", "actions", "join", "movehere", "moveto", "linein", "roomalone", "roomresume", "roomworkmove", "roomworkpause", "roomdonemove", "roomfailmove", "roomdonepause", "roomfailpause"];
    if !WORDS.iter().any(|w| has(w)) {
        return None;
    }
    let room = |name: &str, id: &str| Player::new(&format!("192.0.2.{}", 100 + id.len() * 7 % 90), id, name);
    let long = "A room with a name that goes on and on ".repeat(8).trim().chars().take(300).collect::<String>();
    let kitchen = room(if has("roomlong") { &long } else { "Kitchen" }, "RINCON_KITCHEN");
    let den = room("Den", "RINCON_DEN");
    let bedroom = room("Bedroom", "RINCON_BEDROOM");
    let grouped = has("group") || has("roomthree") || has("levels") || has("fixed") || has("unreadable");
    // after Pause everywhere the rooms that played say Paused (the real page looks again a moment after the press)
    let played = if has("roomdonepause") { RoomState::Paused } else { RoomState::Playing };
    let mut all: Vec<(Player, RoomState, Vec<Player>)> = vec![(here.clone(), played, Vec::new())];
    if !has("roomalone") {
        all.push((kitchen.clone(), played, Vec::new()));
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
        if has("roomthree") {
            link(&mut all, &[here.uuid.as_str(), "RINCON_KITCHEN", "RINCON_DEN"]);
            together = vec![clean_text(&kitchen.room), "Den".to_string()];
        } else {
            link(&mut all, &[here.uuid.as_str(), "RINCON_KITCHEN"]);
            link(&mut all, &["RINCON_DEN", "RINCON_BEDROOM"]);
            together = vec![clean_text(&kitchen.room)];
        }
    }
    let levels = (has("levels") || has("fixed")).then(|| {
        let fixed = has("fixed");
        (40, vec![(here.clone(), 30, fixed), (kitchen.clone(), 50, fixed)])
    });
    let open = Open {
        actions: ["actions", "gather", "gatheroffer", "roomthree", "join", "movehere", "moveto", "linein", "roomworkmove"].iter().any(|w| has(w)),
        menu: [("gather", Menu::Gather), ("gatheroffer", Menu::Gather), ("join", Menu::Join), ("movehere", Menu::MoveHere), ("moveto", Menu::MoveTo), ("roomworkmove", Menu::MoveTo), ("linein", Menu::LineIn)].iter().find(|(w, _)| has(w)).map(|(_, m)| *m),
    };
    let here_name = clean_text(&here.room);
    let paused_names = list_and(&[here_name.clone(), "Kitchen".to_string()]);
    Some(Picture {
        glance: all.into_iter().map(|(room, state, with)| RoomLine { room, state, with }).collect(),
        together,
        levels,
        unreadable: has("unreadable"),
        line_in: vec![kitchen],
        gone: has("roomgone"),
        searching: has("roomsearch"),
        open,
        working: if has("roomworkmove") { Some(Key::MoveTo("RINCON_DEN".into())) } else if has("roomworkpause") { Some(Key::PauseAll) } else { None },
        status: if has("roomdonemove") {
            Some(Ok(msg!("move-done", room = here_name.as_str(), other = "Den", volume = 30)))
        } else if has("roomfailmove") {
            Some(Err(msg!("move-target-busy", other = "Den")))
        } else if has("roomdonepause") {
            Some(Ok(msg!("everywhere-paused", rooms = paused_names.as_str())))
        } else if has("roomfailpause") {
            Some(Err(msg!("window-cant-see-rooms-pause")))
        } else {
            None
        },
        resume: has("roomresume") || has("roomdonepause"),
        stale: has("roomstale"),
        no_tv: has("roomnotv"),
        ticked: if has("gather") || has("gatheroffer") { vec!["RINCON_KITCHEN".into(), "RINCON_DEN".into()] } else { Vec::new() },
        offer: has("gatheroffer").then(|| crate::app::gather_window::Offer::new(vec![("RINCON_KITCHEN".into(), "Kitchen".into(), crate::app::gather::Why::Playing), ("RINCON_BEDROOM".into(), "Bedroom".into(), crate::app::gather::Why::Tv)])),
    })
}

/// How the rooms are looked at: gives what the look found, or None when the rooms could not be read at all.
pub type Looker = Arc<dyn Fn(&Arc<dyn Device>, &Look) -> Option<Vec<RoomLine>> + Send + Sync>;

/// How long the layout of the rooms may take. With the time the rooms get (`Look::limit`), a look takes about 7 seconds at the most.
const LAYOUT_LIMIT: Duration = Duration::from_secs(3);

/// The real look: the rooms of the layout, each asked at the same time (see `room_list::glance`).
fn look_at_the_house(sp: &Arc<dyn Device>, look: &Look) -> Option<Vec<RoomLine>> {
    let address = sp.player().address.clone();
    let open: Opener = Arc::new(|p| Box::new(crate::adapters::upnp::UpnpSpeaker::new(p)));
    let layout = move || crate::adapters::upnp::discovery::layout_within(&address, LAYOUT_LIMIT).map(|(rooms, leads)| room_list::Layout::new(rooms, leads));
    room_list::look_at_the_house(layout, LAYOUT_LIMIT, &open, look)
}

/// Ends a look however its thread ends: the flag is cleared, and a look that sent nothing (a panic) says it failed.
struct EndOfLook {
    looking: Arc<AtomicBool>,
    /// The number of joins there were when the look started.
    started: u64,
    tx: Sender<(u64, Option<Vec<RoomLine>>)>,
    sent: bool,
}

impl EndOfLook {
    fn send(&mut self, found: Option<Vec<RoomLine>>) {
        self.sent = true;
        let _ = self.tx.send((self.started, found));
    }
}

impl Drop for EndOfLook {
    fn drop(&mut self) {
        if !self.sent {
            let _ = self.tx.send((self.started, None));
        }
        self.looking.store(false, Ordering::SeqCst);
    }
}

/// The rooms of the house, looked at on a thread of its own: every few seconds while the page is open (the page draws `poll`; closed, nothing asks
/// again), and at once when asked. One look at a time, and none while an earlier one still has a room out.
pub struct Watch {
    tx: Sender<(u64, Option<Vec<RoomLine>>)>,
    rx: Receiver<(u64, Option<Vec<RoomLine>>)>,
    /// How many joins this window made. A look that started before the latest one may not clear `joined`: it could not have seen it.
    joins: u64,
    looking: Arc<AtomicBool>,
    asked: Option<Instant>,
    look: Look,
    looker: Looker,
    /// What the last good look said.
    pub glance: Vec<RoomLine>,
    /// A person asked to look again, and the answer has not come.
    again: bool,
    /// The last look could not read the rooms: the list is the one from before, and may be out of date.
    pub failed: bool,
    /// Rooms this window joined to the room that is controlled since the last good look (their unit ids).
    pub joined: Vec<String>,
    /// A picture of the page while it searches (see [picture]).
    pub pretend_searching: bool,
    pub open: Open,
    /// How many times a look was asked for by hand (tests).
    #[cfg(test)]
    pub forced: usize,
}

impl Watch {
    pub fn new() -> Watch {
        Watch::with(Arc::new(look_at_the_house), Look::new())
    }

    pub fn with(looker: Looker, look: Look) -> Watch {
        let (tx, rx) = channel();
        Watch { tx, rx, joins: 0, looking: Arc::new(AtomicBool::new(false)), asked: None, look, looker, glance: Vec::new(), again: false, failed: false, joined: Vec::new(), pretend_searching: false, open: Open::default(), #[cfg(test)] forced: 0 }
    }

    /// Take what a look found, and start the next when it is due (`force`: now). The demo has one made-up room and nothing to look at.
    pub fn poll(&mut self, ctx: &egui::Context, sp: &Arc<dyn Device>, force: bool) {
        self.poll_with(ctx, sp, force, crate::adapters::demo::active());
    }

    fn poll_with(&mut self, ctx: &egui::Context, sp: &Arc<dyn Device>, force: bool, demo: bool) {
        #[cfg(test)]
        if force {
            self.forced += 1;
        }
        while let Ok((started, found)) = self.rx.try_recv() {
            self.again = false;
            match found {
                Some(list) => {
                    self.glance = list;
                    self.failed = false;
                    if started == self.joins {
                        self.joined.clear();
                    }
                }
                // the list stays as it was, and the page says so
                None => self.failed = true,
            }
        }
        if demo {
            self.again = false;
            return;
        }
        let due = self.asked.is_none_or(|t| t.elapsed() >= LOOK_EVERY);
        if force {
            self.again = true;
        }
        if (due || force) && !self.look.busy() && !self.looking.swap(true, Ordering::SeqCst) {
            self.asked = Some(Instant::now());
            let (sp, look, looker, ctx) = (sp.clone(), self.look.clone(), self.looker.clone(), ctx.clone());
            let mut end = EndOfLook { looking: self.looking.clone(), started: self.joins, tx: self.tx.clone(), sent: false };
            std::thread::spawn(move || {
                let found = looker(&sp, &look);
                end.send(found);
                drop(end);
                ctx.request_repaint();
            });
        }
        ctx.request_repaint_after(LOOK_EVERY);
    }

    /// This window joined that room to the room that is controlled: the page counts it as together until a look that started after this says so.
    pub fn joined_room(&mut self, id: String) {
        self.joins += 1;
        self.joined.push(id);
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
        assert_eq!(state_word(&seen[1]), None);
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
                let words: Vec<String> = [Some(RoomState::Playing), Some(RoomState::Paused), Some(RoomState::Quiet), Some(RoomState::Unreachable)].into_iter().map(|s| state_word(&line(s, &[], false)).unwrap()).collect();
                assert!(words.iter().all(|w| !w.is_empty()), "{language}: {words:?}");
                let mut sorted = words.clone();
                sorted.dedup();
                assert_eq!(sorted.len(), 4, "{language}: four states, four words: {words:?}");
                let with = state_word(&line(Some(RoomState::Playing), &["Den", "Hall"], false)).unwrap();
                assert!(with.contains("Den") && with.contains("Hall"), "{language}: {with}");
                // in this room's own group the word is the room's, not "with"
                assert_eq!(state_word(&line(Some(RoomState::Playing), &["Den"], true)).as_deref(), Some(words[0].as_str()));
            });
        }
        assert_eq!(state_word(&line(Some(RoomState::Playing), &["Den", "Hall"], false)).as_deref(), Some("With Den and Hall"));
        assert_eq!(state_word(&line(None, &[], false)), None);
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
        m.actions.tv = true;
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
            assert!(b.is_some_and(|b| b.y1 < 600.0), "{action} is at {b:?}");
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

    // ----- several rooms at once

    fn one_offer(id: &str, name: &str) -> crate::app::gather_window::Offer {
        crate::app::gather_window::Offer::new(vec![(id.into(), name.into(), crate::app::gather::Why::Playing)])
    }

    /// The house for the gather tests: this room alone, and three rooms that could come (Den and Bedroom play together elsewhere, which does not stop them).
    fn lone_house(group: &[&str]) -> Vec<RoomLine> {
        let mut rooms: Vec<(&str, &str, RoomState, Vec<&str>)> = vec![("Demo room", "RINCON_HERE", RoomState::Playing, group.to_vec())];
        for (n, id) in [("Kitchen", "RINCON_K"), ("Den", "RINCON_D"), ("Attic", "RINCON_A")] {
            let with = if group.contains(&id) { vec!["RINCON_HERE"] } else { vec![] };
            rooms.push((n, id, RoomState::Quiet, with));
        }
        let rooms: Vec<(&str, &str, RoomState, &[&str])> = rooms.iter().map(|(n, id, st, w)| (*n, *id, *st, w.as_slice())).collect();
        glance_of(&rooms)
    }

    fn actions_of(group: &[&str], names: &[String]) -> Actions {
        let seen = lines(&here(), names, &lone_house(group), &[], false);
        actions("RINCON_HERE", &seen, &[], false, true)
    }

    #[test]
    fn the_gather_action_needs_two_rooms_that_could_come_and_one_room_is_left_to_play_together_with() {
        let a = actions_of(&[], &[]);
        assert_eq!(a.gather.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["RINCON_A", "RINCON_D", "RINCON_K"]);
        assert!(a.already.is_empty() && !a.dissolve && !a.leave);
        // one room that could come: Play together with does it
        let seen = lines(&here(), &[], &lone_house(&[])[..2], &[], false);
        let one = actions("RINCON_HERE", &seen, &[], false, true);
        assert_eq!(one.join.len(), 1);
        assert!(one.gather.is_empty(), "{:?}", one.gather);
        assert!(one.any(), "Play together with is still there");
        // nobody else at all
        let seen = lines(&here(), &[], &lone_house(&[])[..1], &[], false);
        let none = actions("RINCON_HERE", &seen, &[], false, true);
        assert!(none.gather.is_empty() && !none.dissolve && !none.any());
    }

    #[test]
    fn the_dissolve_action_needs_a_group_of_three_rooms_and_two_use_leave_the_group() {
        let two = actions_of(&["RINCON_K"], &["Kitchen".into()]);
        assert!(two.leave && !two.dissolve, "with two rooms Leave the group does it");
        let three = actions_of(&["RINCON_K", "RINCON_D"], &["Kitchen".into(), "Den".into()]);
        assert!(three.leave && three.dissolve);
        assert_eq!(three.already, ["Den", "Kitchen"], "a to z");
        // a room that is gone from the group's list does not count
        let none = actions_of(&[], &[]);
        assert!(!none.dissolve);
    }

    #[test]
    fn a_room_that_played_together_with_this_one_is_said_over_the_switches_and_is_not_one_of_them() {
        let a = actions_of(&["RINCON_K"], &["Kitchen".into()]);
        assert_eq!(a.already, ["Kitchen"]);
        assert!(a.gather.iter().all(|p| p.id != "RINCON_K"), "{:?}", a.gather);
    }

    #[test]
    fn a_switch_turns_a_room_on_and_off_and_a_room_that_left_the_list_is_not_brought() {
        let mut t = Vec::new();
        toggled(&mut t, "RINCON_D");
        toggled(&mut t, "RINCON_K");
        assert_eq!(t, ["RINCON_D", "RINCON_K"]);
        toggled(&mut t, "RINCON_D");
        assert_eq!(t, ["RINCON_K"]);
        let list = actions_of(&[], &[]).gather;
        t.push("RINCON_A".into());
        t.push("RINCON_GONE".into());
        // in the order of the list, and a room the list no longer has is dropped
        assert_eq!(brought(&t, &list), ["RINCON_A", "RINCON_K"]);
        assert!(brought(&[], &list).is_empty());
    }

    fn gather_model(group: &[&str], names: &[String], ticked: &[&str]) -> Model {
        let seen = lines(&here(), names, &lone_house(group), &[], false);
        let a = actions("RINCON_HERE", &seen, &[], false, true);
        Model { ticked: ticked.iter().map(|s| s.to_string()).collect(), ..model(seen, a) }
    }

    fn gather_open() -> Open {
        Open { actions: true, menu: Some(Menu::Gather) }
    }

    #[test]
    fn a_tap_on_a_switch_ticks_that_room_and_nothing_starts() {
        let m = gather_model(&[], &[], &[]);
        let mut open = gather_open();
        let r = tap(&m, "Den", &mut open).expect("the switch is there");
        assert_eq!(r.tick.as_deref(), Some("RINCON_D"));
        assert!(r.gather.is_none() && r.key.is_none(), "{r:?}");
    }

    #[test]
    fn the_button_brings_the_rooms_that_are_on_says_how_many_and_a_tap_names_them() {
        let m = gather_model(&[], &[], &["RINCON_K", "RINCON_D"]);
        let mut open = gather_open();
        let r = tap(&m, "Bring 2 rooms here", &mut open).expect("the button is there");
        assert_eq!(r.gather, Some(vec!["RINCON_D".to_string(), "RINCON_K".to_string()]));
        assert_eq!(r.key, Some(Key::Gather));
        // one room: the singular
        let m = gather_model(&[], &[], &["RINCON_K"]);
        assert!(tap(&m, "Bring this room here", &mut gather_open()).unwrap().gather.is_some());
    }

    #[test]
    fn with_no_room_switched_on_the_button_cannot_be_pressed() {
        let m = gather_model(&[], &[], &[]);
        let r = tap(&m, "Switch on the rooms to bring", &mut gather_open()).expect("the dimmed button is there");
        assert_eq!(r, Reply::default());
        // a switched room that is not on the list any more does not count as one
        let mut m = gather_model(&[], &[], &["RINCON_GONE"]);
        assert_eq!(tap(&m, "Switch on the rooms to bring", &mut gather_open()).unwrap(), Reply::default());
        m.ticked.clear();
    }

    #[test]
    fn the_switches_are_held_while_rooms_are_being_brought_and_the_button_that_started_it_is_not_pressed_twice() {
        let mut m = gather_model(&[], &[], &["RINCON_K"]);
        m.working = Some(Working { said: msg!("window-rooms-working-join"), key: Key::Gather });
        assert_eq!(tap(&m, "Den", &mut gather_open()).unwrap().tick, None, "a switch does nothing while a run is on");
        assert!(tap(&m, "Bring this room here", &mut gather_open()).unwrap().gather.is_none());
        // another action's work holds them too
        m.working = Some(Working { said: msg!("window-rooms-working-move"), key: Key::MoveTo("RINCON_B".into()) });
        assert_eq!(tap(&m, "Den", &mut gather_open()).unwrap().tick, None);
        assert!(tap(&m, "Bring this room here", &mut gather_open()).unwrap().gather.is_none());
    }

    #[test]
    fn dissolve_is_a_button_with_its_own_key_and_it_is_not_there_for_two_rooms() {
        let m = gather_model(&["RINCON_K", "RINCON_D"], &["Kitchen".into(), "Den".into()], &[]);
        let r = tap(&m, "Let every room play on its own", &mut Open { actions: true, menu: None }).expect("the action is there");
        assert!(r.dissolve);
        assert_eq!(r.key, Some(Key::Dissolve));
        let m = gather_model(&["RINCON_K"], &["Kitchen".into()], &[]);
        assert!(tap(&m, "Let every room play on its own", &mut Open { actions: true, menu: None }).is_none());
        // dimmed while something else runs
        let mut m = gather_model(&["RINCON_K", "RINCON_D"], &["Kitchen".into(), "Den".into()], &[]);
        m.working = Some(Working { said: msg!("window-rooms-working-leave"), key: Key::Leave });
        assert!(!tap(&m, "Let every room play on its own", &mut Open { actions: true, menu: None }).unwrap().dissolve);
    }

    fn offer_model() -> Model {
        let mut m = gather_model(&[], &[], &["RINCON_K"]);
        m.offer = Some(OfferShown { text: "Kitchen is playing something. Bringing it stops that.".into(), offer: one_offer("RINCON_K", "Kitchen") });
        m
    }

    #[test]
    fn the_question_has_two_answers_and_each_one_is_its_own_reply() {
        let m = offer_model();
        let r = tap(&m, "Bring this room anyway", &mut Open::default()).expect("yes is there");
        assert_eq!(r.gather_anyway.map(|o| o.ids()), Some(vec!["RINCON_K".to_string()]));
        assert_eq!(r.key, Some(Key::GatherAnyway));
        assert!(!r.gather_no);
        let r = tap(&m, "No, leave them out", &mut Open::default()).expect("no is there");
        assert!(r.gather_no && r.gather_anyway.is_none() && r.key.is_none(), "{r:?}");
        // the question names the rooms and what they lose
        let window = narrow::Window::new();
        let frame = narrow::settled(&window, 316.0, &mut |ui| {
            show(ui, &m, &mut Open::default());
        });
        let said = frame.rows.join(" ").to_lowercase();
        assert!(said.contains("bring them anyway?") && said.contains("kitchen is playing something"), "{:?}", frame.rows);
        // with no question open there is nothing to answer
        assert!(tap(&gather_model(&[], &[], &[]), "No, leave them out", &mut Open::default()).is_none());
    }

    #[test]
    fn the_question_cannot_be_answered_no_while_a_yes_runs() {
        let mut m = offer_model();
        m.working = Some(Working { said: msg!("window-rooms-working-join"), key: Key::GatherAnyway });
        assert!(tap(&m, "No, leave them out", &mut Open::default()).is_none(), "the no is gone while the yes runs");
        assert!(tap(&m, "Bring this room anyway", &mut Open::default()).unwrap().gather_anyway.is_none(), "and the yes is not pressed twice");
    }

    #[test]
    fn the_gather_parts_fit_every_window_in_both_languages_and_every_switch_has_a_spoken_name() {
        let names = ["Kitchen".to_string(), "Den".to_string()];
        let mut all = Vec::new();
        for long in [false, true] {
            let mut m = gather_model(&["RINCON_K", "RINCON_D"], &names, &["RINCON_A"]);
            if long {
                for l in &mut m.lines {
                    l.name = format!("A room with a name {0} {0} {0}", l.name);
                }
                for p in m.actions.gather.iter_mut().chain(m.actions.join.iter_mut()) {
                    p.shown = format!("A room with a name {0} {0} {0}", p.shown);
                }
                m.actions.already = m.actions.already.iter().map(|n| format!("A room with a name {n} {n}")).collect();
            }
            m.offer = Some(OfferShown { text: "Attic is playing something. Bringing it stops that. Den is playing from the TV. Bringing it ends what plays there.".into(), offer: one_offer("RINCON_A", "Attic") });
            for open in [Open { actions: true, menu: Some(Menu::Gather) }, Open { actions: true, menu: None }] {
                for language in ["en", "nl"] {
                    in_language(language, || {
                        for (width, zoom, points) in narrow::sizes() {
                            let mut o = open;
                            let frame = narrow::settled(&narrow::Window::sized(zoom), points, &mut |ui| {
                                show(ui, &m, &mut o);
                            });
                            if let Some(p) = narrow::problem(&frame).or_else(|| narrow::cut_label(&frame, points)) {
                                all.push(format!("{language} {width} (text size {zoom}, long names {long}, {:?}): {p}", open.menu));
                            }
                        }
                    });
                }
            }
        }
        assert!(all.is_empty(), "{}", all.join("\n"));
        // a switch is a switch for a screen reader, with the room as its name
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let m = gather_model(&[], &[], &["RINCON_K"]);
        let frame = narrow::settled(&window, 316.0, &mut |ui| {
            show(ui, &m, &mut gather_open());
        });
        for room in ["Kitchen", "Den", "Attic"] {
            let node = frame.nodes.iter().find(|n| n.label() == Some(room) && n.role() == Role::Switch);
            assert!(node.is_some(), "{room} has no switch: {:?}", frame.nodes.iter().filter_map(|n| n.label()).collect::<Vec<_>>());
        }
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
    fn each_button_says_what_it_does_and_which_rooms_it_is_about() {
        let m = full(false);
        let open_with = |menu| Open { actions: true, menu: Some(menu) };
        let mut a = open_with(Menu::Join);
        let r = tap(&m, "Play together with Attic", &mut a).unwrap();
        assert_eq!((r.join.as_deref(), r.key), (Some("RINCON_A"), Some(Key::Join("RINCON_A".into()))));
        let mut b = open_with(Menu::MoveHere);
        assert_eq!(tap(&m, "Move the music from Den to Demo room", &mut b).unwrap().move_here.as_deref(), Some("RINCON_D"));
        let mut c = open_with(Menu::MoveTo);
        assert_eq!(tap(&m, "Move the music to Bedroom", &mut c).unwrap().move_to.as_deref(), Some("RINCON_B"));
        let mut d = open_with(Menu::LineIn);
        assert_eq!(tap(&m, "Play the line-in of Demo room", &mut d).unwrap().line_in, Some(None));
        let mut d = open_with(Menu::LineIn);
        assert_eq!(tap(&m, "Play the line-in of Attic in Demo room", &mut d).unwrap().line_in, Some(Some("RINCON_A".into())));
        let mut e = Open { actions: true, menu: None };
        assert!(tap(&m, "Leave the group", &mut e).unwrap().leave);
        // the lists are folded away until their action is tapped
        let mut folded = Open { actions: true, menu: None };
        tap(&m, "Play together with...", &mut folded).unwrap();
        assert_eq!(folded.menu, Some(Menu::Join));
        tap(&m, "Play together with...", &mut folded).unwrap();
        assert_eq!(folded.menu, None);
    }

    #[test]
    fn the_sentence_of_an_action_is_over_its_buttons_and_the_opened_action_sits_right_above_them() {
        for (menu, note, button) in [
            (Menu::Join, msg!("window-rooms-join-note"), "Play together with Attic"),
            (Menu::MoveHere, msg!("window-rooms-move-here-note"), "Move the music from Den to Demo room"),
            (Menu::MoveTo, msg!("window-rooms-move-to-note"), "Move the music to Den"),
            (Menu::LineIn, msg!("window-rooms-line-in-note"), "Play the line-in of Demo room"),
        ] {
            let m = full(false);
            let window = narrow::Window::new();
            window.context().enable_accesskit();
            let frame = narrow::settled(&window, 316.0, &mut |ui| {
                show(ui, &m, &mut Open { actions: true, menu: Some(menu) });
            });
            let words_at = frame.words.iter().find(|(_, t)| note.starts_with(t.as_str()) || t.starts_with(&note[..12])).map(|(r, _)| r.top());
            let button_at = frame.nodes.iter().find(|n| n.label() == Some(button)).and_then(|n| n.bounds()).map(|b| b.y0 as f32);
            let (words_at, button_at) = (words_at.unwrap_or_else(|| panic!("{note:?} is not drawn: {:?}", frame.rows)), button_at.unwrap_or_else(|| panic!("{button} is not there")));
            assert!(words_at < button_at, "{menu:?}: the sentence is at {words_at}, the first button at {button_at}");
        }
    }

    #[test]
    fn the_actions_are_told_apart_by_space_and_the_open_one_is_marked() {
        let m = full(false);
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let frame = narrow::settled(&window, 316.0, &mut |ui| {
            show(ui, &m, &mut Open { actions: true, menu: Some(Menu::Join) });
        });
        let node = |name: &str| frame.nodes.iter().find(|n| n.label() == Some(name)).unwrap_or_else(|| panic!("{name} is not there")).clone();
        // the open action says it is open, the others that they are not
        assert_eq!(node("Play together with...").is_expanded(), Some(true));
        assert_eq!(node("Move the music to...").is_expanded(), Some(false));
        // at least 10 points of clear space between one action and the next
        let (leave, move_here) = (node("Leave the group").bounds().unwrap(), node("Move the music here from...").bounds().unwrap());
        let last_join = node("Play together with Den").bounds().unwrap();
        assert!(leave.y0 - last_join.y1 >= 10.0, "Leave the group is {} under the last button of the open list", leave.y0 - last_join.y1);
        assert!(move_here.y0 - leave.y1 >= 10.0, "no space between Leave the group and the next action: {}", move_here.y0 - leave.y1);
    }

    #[test]
    fn the_line_in_note_says_who_hears_it_and_that_it_cannot_be_paused() {
        let note = msg!("window-rooms-line-in-note");
        assert!(note.contains("in this room and in the rooms that play together with it"), "{note}");
        assert!(note.contains("can't pause"), "{note}");
        assert!(!note.contains("leads"), "{note}");
    }

    #[test]
    fn the_address_is_only_there_for_rooms_with_one_name_and_a_sentence_says_why() {
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let note = msg!("window-rooms-twin-note");
        let mut twins = house();
        twins.push(glance_of(&[("Kitchen", "RINCON_K2", RoomState::Paused, &[])]).remove(0));
        let m = model(lines(&here(), &[], &twins, &[], false), Actions::default());
        let with = narrow::settled(&window, 316.0, &mut |ui| {
            show(ui, &m, &mut Open::default());
        });
        assert!(with.text.contains(&note), "{:?}", with.rows);
        assert!(with.text.contains("192.0.2."), "the address of a twin is shown");
        let m = model(lines(&here(), &[], &house(), &[], false), Actions::default());
        let without = narrow::settled(&window, 316.0, &mut |ui| {
            show(ui, &m, &mut Open::default());
        });
        assert!(!without.text.contains(&note) && !without.text.contains("192.0.2."), "no sentence and no address when every name is its own");
    }

    #[test]
    fn alone_the_sentence_does_not_say_look_again_and_the_link_does() {
        let m = model(lines(&here(), &[], &glance_of(&[("Demo room", "RINCON_HERE", RoomState::Playing, &[])]), &[], false), Actions::default());
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let frame = narrow::settled(&window, 316.0, &mut |ui| {
            show(ui, &m, &mut Open::default());
        });
        assert!(frame.text.contains("No other room found.") && !frame.text.contains("No other room found. Look again."), "{:?}", frame.rows);
        assert_eq!(frame.nodes.iter().filter(|n| n.label() == Some("Look again")).count(), 1);
    }

    #[test]
    fn while_an_action_runs_the_page_is_not_grey_and_only_what_would_clash_is_dimmed() {
        let mut m = full(false);
        m.working = Some(Working { said: msg!("window-rooms-working-move"), key: Key::MoveTo("RINCON_B".into()) });
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let mut open = Open { actions: true, menu: Some(Menu::MoveTo) };
        let frame = narrow::settled(&window, 316.0, &mut |ui| {
            show(ui, &m, &mut open);
        });
        let node = |name: &str| frame.nodes.iter().find(|n| n.label() == Some(name)).unwrap_or_else(|| panic!("{name} is not there"));
        assert!(frame.text.contains("Moving the music..."), "the page says it works: {:?}", frame.rows);
        assert!(!node("Move the music to Bedroom").is_disabled(), "the button that was pressed keeps its look");
        assert!(node("Move the music to Den").is_disabled(), "another choice of the same list is dimmed");
        assert!(node("Pause everywhere").is_disabled(), "a second action would clash");
        assert!(!node("Kitchen, Playing").is_disabled(), "the other rooms can still be picked");
        assert!(!node("volume, whole group higher").is_disabled(), "the volume works while the music moves");
        // tapping the button that runs does nothing a second time
        assert_eq!(tap(&m, "Move the music to Bedroom", &mut open), Some(Reply::default()));
        // nothing runs: nothing is dimmed
        m.working = None;
        let frame = narrow::settled(&window, 316.0, &mut |ui| {
            show(ui, &m, &mut open);
        });
        assert!(frame.nodes.iter().all(|n| !n.is_disabled()), "nothing is dimmed when nothing runs");
    }

    #[test]
    fn a_room_that_you_control_and_cannot_reach_says_so_on_its_own_row_and_has_no_actions() {
        let seen = lines(&here(), &[], &house(), &[], true);
        assert_eq!(seen[0].state, Some(RoomState::Unreachable));
        assert_eq!(state_word(&seen[0]).as_deref(), Some("Can't reach"));
        // the others stay rooms to pick
        let m = model(seen.clone(), Actions::default());
        let mut open = Open::default();
        let kitchen = seen.iter().find(|l| l.id == "RINCON_K").unwrap();
        let word = state_word(kitchen).unwrap();
        let label = msg!("window-rooms-row", room = kitchen.name.as_str(), state = word.as_str());
        assert_eq!(tap(&m, &label, &mut open).unwrap().switch.as_deref(), Some("RINCON_K"));
        assert!(!m.actions.any());
    }

    #[test]
    fn the_state_word_keeps_clear_of_the_chevron_at_the_largest_text() {
        let m = full(false);
        let window = narrow::Window::sized(1.5);
        let frame = narrow::settled(&window, 316.0 / 1.0, &mut |ui| {
            show(ui, &m, &mut Open::default());
        });
        // every word at the right of a row ends at least 10 points before the chevron, which is 16 points from the edge
        let edge = frame.width;
        for (r, t) in &frame.words {
            if matches!(t.as_str(), "PLAYING" | "PAUSED" | "NOTHING PLAYING" | "WITH BEDROOM" | "WITH DEN") && r.left() > 150.0 {
                assert!(r.right() <= edge - 12.0 - 36.0 + 1.0, "{t} ends at {} in a window {edge} wide", r.right());
            }
        }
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
    fn two_rooms_with_the_same_name_have_sliders_of_their_own() {
        let mut m = full(false);
        let room = |id: &str, level: i64| RoomLevel { id: id.into(), name: "Den".into(), level, fixed: false };
        m.volume = Some(Volume::Group { group: 40, rooms: vec![room("RINCON_A", 20), room("RINCON_B", 60)] });
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let frame = narrow::settled(&window, 316.0, &mut |ui| {
            show(ui, &m, &mut Open::default());
        });
        let sliders: Vec<_> = frame.nodes.iter().filter(|n| n.role() == Role::Slider).collect();
        assert_eq!(sliders.len(), 3);
        // a tap on the plus of the second room changes that room only
        let plus: Vec<_> = frame.nodes.iter().filter(|n| n.label().is_some_and(|l| l.ends_with("higher"))).collect();
        assert_eq!(plus.len(), 3);
        let b = plus[2].bounds().unwrap();
        let at = egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
        let mut seen = Reply::default();
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)], vec![]] {
            window.frame_at(316.0, events, &mut |ui| {
                let r = show(ui, &m, &mut Open::default());
                if r != Reply::default() {
                    seen = r;
                }
            });
        }
        assert_eq!(seen.room_volume, Some(("RINCON_B".to_string(), 61)));
    }

    #[test]
    fn a_list_that_may_be_old_says_so_once_and_the_line_goes_with_the_next_good_look() {
        let mut m = model(lines(&here(), &[], &house(), &[], false), Actions::default());
        m.stale = true;
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let frame = narrow::settled(&window, 316.0, &mut |ui| {
            show(ui, &m, &mut Open::default());
        });
        assert!(frame.text.contains("could not be read just now") || frame.text.contains(&msg!("window-rooms-stale")), "{}", frame.text);
        assert!(frame.text.contains("Kitchen"), "the old list stays: {}", frame.text);
        assert_eq!(frame.nodes.iter().filter(|n| n.label() == Some("Look again")).count(), 1, "one way to look again");
        assert!(tap(&m, "Look again", &mut Open::default()).is_some_and(|r| r.look_again));
        m.stale = false;
        let frame = narrow::settled(&window, 316.0, &mut |ui| {
            show(ui, &m, &mut Open::default());
        });
        assert!(!frame.text.contains(&msg!("window-rooms-stale")) && frame.nodes.iter().all(|n| n.label() != Some("Look again")), "{}", frame.text);
    }

    #[test]
    fn the_old_list_line_is_the_first_thing_on_the_page_and_the_no_other_room_line_stays_below() {
        let mut m = model(lines(&here(), &[], &house(), &[], false), Actions::default());
        m.stale = true;
        let window = narrow::Window::new();
        let at = |m: &Model, text: &str| {
            let frame = narrow::settled(&window, 316.0, &mut |ui| {
                show(ui, m, &mut Open::default());
            });
            frame.text.find(text).unwrap_or_else(|| panic!("{text:?} is not on the page: {}", frame.text))
        };
        let stale = msg!("window-rooms-stale");
        assert!(at(&m, &stale) < at(&m, "Pause everywhere"), "the line about the old list is above Pause everywhere");
        assert!(at(&m, &stale) < at(&m, "Kitchen"));
        let mut alone = model(lines(&here(), &[], &[], &[], false), Actions::default());
        alone.stale = false;
        let said = msg!("window-rooms-alone");
        assert!(at(&alone, "Pause everywhere") < at(&alone, &said), "the line about no other room is below the list");
    }

    #[test]
    fn leaving_the_group_says_what_it_does_to_this_room_and_promises_nothing_about_the_others() {
        let m = full(false);
        assert!(m.actions.leave, "the house has a group to leave");
        let window = narrow::Window::new();
        let frame = narrow::settled(&window, 316.0, &mut |ui| {
            show(ui, &m, &mut Open { actions: true, menu: None });
        });
        let note = msg!("window-rooms-leave-note");
        assert_eq!(note, "This room stops playing along with the other rooms. To hear something here again, start it here.");
        let at = |text: &str| frame.text.find(text).unwrap_or_else(|| panic!("{text:?} is not on the page: {}", frame.text));
        assert!(at("Leave the group") < at("This room stops playing along"), "the note is under its button");
        assert!(at("This room stops playing along") < at("Move the music here"), "and above the next action");
        let nl = in_language("nl", || msg!("window-rooms-leave-note"));
        assert!(nl.starts_with("Deze kamer speelt niet meer mee"), "{nl}");
    }

    #[test]
    fn the_times_a_look_may_take_are_the_ones_the_docs_name() {
        assert_eq!(LAYOUT_LIMIT, Duration::from_secs(3));
        assert_eq!(room_list::ROOM_LIMIT, Duration::from_secs(4));
        assert_eq!(Look::new().limit, room_list::ROOM_LIMIT);
        assert_eq!(Look::new().cap, room_list::ROOMS_CAP);
        assert_eq!(LAYOUT_LIMIT + room_list::ROOM_LIMIT, Duration::from_secs(7));
        let docs = include_str!("../../../docs/phone.md");
        assert!(docs.contains("3 s") && docs.contains("4 s") && docs.contains("7 s"), "docs/phone.md names the 3 s, the 4 s and the 7 s");
    }

    /// A watch whose look is held until the test lets it go, and says what `answer` says. The look's start is known when it is going.
    fn held_look(answer: Vec<RoomLine>) -> (Watch, Arc<std::sync::Mutex<()>>, Arc<std::sync::atomic::AtomicUsize>) {
        let gate = Arc::new(std::sync::Mutex::new(()));
        let started = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (g, s) = (gate.clone(), started.clone());
        let looker: Looker = Arc::new(move |_, _| {
            s.fetch_add(1, Ordering::SeqCst);
            let _wait = g.lock().unwrap();
            Some(answer.clone())
        });
        (Watch::with(looker, Look::new()), gate, started)
    }

    #[test]
    fn a_look_that_started_before_a_join_does_not_clear_it_when_it_comes_back() {
        let (mut watch, gate, started) = held_look(house());
        let (ctx, sp) = (egui::Context::default(), device());
        let held = gate.lock().unwrap();
        watch.poll_with(&ctx, &sp, true, false);
        assert!(wait_for(|| started.load(Ordering::SeqCst) == 1), "the look is out");
        watch.joined_room("RINCON_K".into());
        drop(held);
        assert!(wait_for(|| !watch.looking.load(Ordering::SeqCst)), "the look came back");
        watch.poll_with(&ctx, &sp, false, false);
        assert_eq!(watch.joined, ["RINCON_K"], "it could not have seen the join: the page keeps counting the room as together");
        assert!(!watch.glance.is_empty(), "what it found is shown all the same");
    }

    #[test]
    fn a_look_that_started_after_a_join_clears_it() {
        let (mut watch, gate, started) = held_look(house());
        let (ctx, sp) = (egui::Context::default(), device());
        watch.joined_room("RINCON_K".into());
        let held = gate.lock().unwrap();
        watch.poll_with(&ctx, &sp, true, false);
        assert!(wait_for(|| started.load(Ordering::SeqCst) == 1));
        drop(held);
        assert!(wait_for(|| !watch.looking.load(Ordering::SeqCst)));
        watch.poll_with(&ctx, &sp, false, false);
        assert!(watch.joined.is_empty(), "this look saw the join, so the list says the rest");
        // a second join, after that look, and a look from before it: kept
        watch.joined_room("RINCON_L".into());
        assert_eq!(watch.joined, ["RINCON_L"]);
    }

    #[test]
    fn the_join_note_has_the_tv_sentence_only_for_a_room_with_a_tv_input() {
        let window = narrow::Window::new();
        let page = |tv: bool| {
            let mut m = full(false);
            m.actions.tv = tv;
            narrow::settled(&window, 316.0, &mut |ui| {
                show(ui, &m, &mut Open { actions: true, menu: Some(Menu::Join) });
            })
            .text
        };
        for language in ["en", "nl"] {
            in_language(language, || {
                let (with_tv, plain) = (msg!("window-rooms-join-note"), msg!("window-rooms-join-note-plain"));
                assert!(page(true).contains(&with_tv), "{language}: a room with a TV input says what happens to the TV");
                assert!(page(false).contains(&plain) && !page(false).contains(&with_tv), "{language}: a room without one only says what playing together does");
                assert!(with_tv.starts_with(plain.trim_end_matches('.')), "{language}: the long note begins with the short one: {with_tv}");
                assert!(!plain.contains("TV") && !plain.contains("tv"), "{plain}");
            });
        }
        assert_eq!(in_language("nl", || msg!("window-rooms-join-note-plain")), "Deze kamer speelt mee met de kamer die je kiest.");
    }

    #[test]
    fn one_line_where_the_other_rooms_start_says_a_tap_controls_one_and_only_when_there_is_one() {
        let window = narrow::Window::new();
        let text_of = |m: &Model| narrow::settled(&window, 316.0, &mut |ui| {
            show(ui, m, &mut Open::default());
        })
        .text;
        let page = text_of(&full(false));
        assert_eq!(page.matches("Tap a room to control it.").count(), 1, "{page}");
        assert!(page.find("Demo room").unwrap() < page.find("Tap a room to control it.").unwrap() && page.find("Tap a room to control it.").unwrap() < page.find("Kitchen").unwrap(), "{page}");
        let alone = model(lines(&here(), &[], &[], &[], false), Actions::default());
        assert!(!text_of(&alone).contains("Tap a room"), "no other room, nothing to tap");
        assert_eq!(in_language("nl", || msg!("window-rooms-tap-hint")), "Tik op een kamer om die te bedienen.");
    }

    #[test]
    fn no_hint_to_tap_a_room_when_no_other_room_can_be_reached() {
        let window = narrow::Window::new();
        let text_of = |m: &Model| narrow::settled(&window, 316.0, &mut |ui| {
            show(ui, m, &mut Open::default());
        })
        .text;
        let mut m = full(false);
        assert!(text_of(&m).contains("Tap a room to control it."));
        for l in m.lines.iter_mut().filter(|l| l.id != m.here) {
            l.state = Some(RoomState::Unreachable);
        }
        let page = text_of(&m);
        assert!(page.contains("Kitchen"), "the rooms are still listed: {page}");
        assert!(!page.contains("Tap a room"), "none of them can be tapped, so no hint: {page}");
    }

    #[test]
    fn leaving_the_group_is_a_text_action_like_pause_and_not_a_row_that_opens() {
        let m = full(false);
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let frame = narrow::settled(&window, 316.0, &mut |ui| {
            show(ui, &m, &mut Open { actions: true, menu: None });
        });
        let node = |name: &str| frame.nodes.iter().find(|n| n.label() == Some(name)).unwrap_or_else(|| panic!("{name} is not on the page"));
        assert_eq!(node("Leave the group").role(), node("Pause everywhere").role(), "the same kind of control");
        assert!(node("Leave the group").is_expanded().is_none(), "it opens nothing");
        let b = node("Leave the group").bounds().unwrap();
        assert!(b.y1 - b.y0 >= 40.0, "the touch height stays: {b:?}");
    }

    #[test]
    fn an_open_menu_closes_when_its_list_has_run_dry() {
        // the Join menu is open and the last room it could join has gone
        let alone = lines(&here(), &[], &glance_of(&[("Demo room", "RINCON_HERE", RoomState::Playing, &[])]), &[], false);
        let m = model(alone, Actions::default());
        let mut open = Open { actions: true, menu: Some(Menu::Join) };
        let window = narrow::Window::new();
        narrow::settled(&window, 316.0, &mut |ui| {
            show(ui, &m, &mut open);
        });
        assert_eq!(open.menu, None);
    }

    /// Wait until `done` says yes, for up to five seconds.
    fn wait_for(mut done: impl FnMut() -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end {
            if done() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    fn device() -> Arc<dyn Device> {
        Arc::new(crate::app::fakes::FakeSpeaker::new())
    }

    /// A watch whose looks are counted and answer what `answer` says. Nothing waits six seconds: every look is asked for.
    fn watch_with(answer: impl Fn(usize) -> Option<Vec<RoomLine>> + Send + Sync + 'static) -> (Watch, Arc<std::sync::atomic::AtomicUsize>) {
        let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let c = count.clone();
        let looker: Looker = Arc::new(move |_, _| answer(c.fetch_add(1, Ordering::SeqCst) + 1));
        (Watch::with(looker, Look::new()), count)
    }

    #[test]
    fn a_page_that_is_not_drawn_never_looks() {
        let (watch, count) = watch_with(|_| Some(Vec::new()));
        std::thread::sleep(Duration::from_millis(60));
        assert_eq!(count.load(Ordering::SeqCst), 0);
        assert!(watch.glance.is_empty());
    }

    #[test]
    fn the_page_looks_when_it_is_drawn_and_never_two_looks_at_once() {
        let gate = Arc::new(std::sync::Mutex::new(()));
        let held = gate.lock().unwrap();
        let g = gate.clone();
        let running = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let most = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (r, m) = (running.clone(), most.clone());
        let looker: Looker = Arc::new(move |_, _| {
            let now = r.fetch_add(1, Ordering::SeqCst) + 1;
            m.fetch_max(now, Ordering::SeqCst);
            let _wait = g.lock().unwrap();
            r.fetch_sub(1, Ordering::SeqCst);
            Some(Vec::new())
        });
        let mut watch = Watch::with(looker, Look::new());
        let (ctx, sp) = (egui::Context::default(), device());
        for _ in 0..20 {
            watch.poll_with(&ctx, &sp, true, false);
        }
        assert!(wait_for(|| running.load(Ordering::SeqCst) == 1), "the look started");
        for _ in 0..20 {
            watch.poll_with(&ctx, &sp, true, false);
        }
        assert_eq!(most.load(Ordering::SeqCst), 1, "one look at a time");
        drop(held);
        assert!(wait_for(|| running.load(Ordering::SeqCst) == 0));
        assert!(wait_for(|| !watch.looking.load(Ordering::SeqCst)), "the flag is back down");
    }

    #[test]
    fn the_demo_looks_at_nothing() {
        let (mut watch, count) = watch_with(|_| Some(Vec::new()));
        let (ctx, sp) = (egui::Context::default(), device());
        watch.poll_with(&ctx, &sp, true, true);
        std::thread::sleep(Duration::from_millis(60));
        assert_eq!(count.load(Ordering::SeqCst), 0);
        assert!(!watch.searching());
    }

    #[test]
    fn a_failed_look_keeps_the_old_list_and_the_next_good_look_clears_it() {
        let (mut watch, count) = watch_with(|n| match n {
            1 | 3 => Some(house()),
            _ => None,
        });
        let (ctx, sp) = (egui::Context::default(), device());
        let look = |watch: &mut Watch, n: usize| {
            watch.poll_with(&ctx, &sp, true, false);
            assert!(wait_for(|| count.load(Ordering::SeqCst) == n && !watch.looking.load(Ordering::SeqCst)), "look {n} ended");
            watch.poll_with(&ctx, &sp, false, true);
        };
        look(&mut watch, 1);
        assert_eq!(watch.glance.len(), 5);
        assert!(!watch.failed);
        look(&mut watch, 2);
        assert!(watch.failed, "the look failed");
        assert_eq!(watch.glance.len(), 5, "the old list stays");
        assert!(!watch.again, "the answer came, even if it was no");
        // the look goes on after a failed one
        look(&mut watch, 3);
        assert!(!watch.failed, "a good look takes the line away");
    }

    #[test]
    fn a_look_that_panics_frees_the_watch_and_counts_as_failed() {
        let (mut watch, count) = watch_with(|n| if n == 1 { panic!("the look broke") } else { Some(house()) });
        let (ctx, sp) = (egui::Context::default(), device());
        watch.poll_with(&ctx, &sp, true, false);
        assert!(wait_for(|| count.load(Ordering::SeqCst) == 1 && !watch.looking.load(Ordering::SeqCst)), "the flag is cleared");
        watch.poll_with(&ctx, &sp, false, true);
        assert!(watch.failed);
        watch.poll_with(&ctx, &sp, true, false);
        assert!(wait_for(|| count.load(Ordering::SeqCst) == 2 && !watch.looking.load(Ordering::SeqCst)), "the next look runs");
        watch.poll_with(&ctx, &sp, false, true);
        assert!(!watch.failed && watch.glance.len() == 5);
    }

    #[test]
    fn no_new_look_starts_while_an_earlier_one_still_has_a_room_out() {
        let (mut watch, count) = watch_with(|_| Some(Vec::new()));
        watch.look.running.fetch_add(1, Ordering::SeqCst);
        let (ctx, sp) = (egui::Context::default(), device());
        watch.poll_with(&ctx, &sp, true, false);
        std::thread::sleep(Duration::from_millis(60));
        assert_eq!(count.load(Ordering::SeqCst), 0);
        watch.look.running.fetch_sub(1, Ordering::SeqCst);
        watch.poll_with(&ctx, &sp, true, false);
        assert!(wait_for(|| count.load(Ordering::SeqCst) == 1));
    }

    #[test]
    fn pause_everywhere_says_on_the_page_what_it_does_because_a_phone_shows_no_tooltip() {
        let mut m = full(false);
        let window = narrow::Window::new();
        let frame = narrow::settled(&window, 316.0, &mut |ui| {
            show(ui, &m, &mut Open::default());
        });
        let note = msg!("window-rooms-pause-note");
        assert!(note.contains("every playing room") && note.contains("TV") && note.contains("resume"), "{note}");
        let at = |text: &str| frame.text.find(text).unwrap_or_else(|| panic!("{text:?} is not on the page: {}", frame.text));
        assert!(at("Pause everywhere") < at("Pauses every playing room") && at("Pauses every playing room") < at("Resume what I paused"), "the line sits under the button it belongs to");
        m.pause_all = false;
        let frame = narrow::settled(&window, 316.0, &mut |ui| {
            show(ui, &m, &mut Open::default());
        });
        assert!(!frame.text.contains("Pauses every playing room"), "no button, no line");
    }

    #[test]
    fn the_room_you_control_says_so_in_words_and_the_others_do_not() {
        let m = full(false);
        let window = narrow::Window::new();
        let frame = narrow::settled(&window, 316.0, &mut |ui| {
            show(ui, &m, &mut Open::default());
        });
        let text = frame.text.to_lowercase();
        assert!(text.contains("this room, playing"), "{text}");
        assert_eq!(text.matches("this room,").count(), 1, "only the room you control: {text}");
        let line = |state, together| Line { id: "RINCON_HERE".into(), name: "Demo room".into(), address: "x".into(), state, with: Vec::new(), together, twin: false };
        for (state, want) in [(RoomState::Paused, "This room, paused"), (RoomState::Quiet, "This room, nothing playing"), (RoomState::Unreachable, "This room, can't be reached")] {
            assert_eq!(here_word(&line(Some(state), true)).as_deref(), Some(want));
        }
        assert_eq!(here_word(&line(None, true)), None);
    }

    #[test]
    fn the_join_note_says_what_happens_to_the_tv_and_how_to_get_it_back_with_a_button_that_exists() {
        let note = msg!("window-rooms-join-note");
        assert!(note.contains("If this room is the TV's soundbar, the TV goes silent while it plays with another room.") && note.contains("leave the group and choose TV in the Sonos app"), "{note}");
        assert!(!note.contains("press TV"), "this app has no TV button to press: {note}");
        in_language("nl", || assert!(msg!("window-rooms-join-note").contains("Sonos-app")));
    }

    #[test]
    fn the_rooms_page_never_paints_the_accent() {
        // blue means that something plays: the room that is controlled is white, and nothing else on this page is blue
        let source = include_str!("phone_rooms.rs");
        let code = source.split("#[cfg(test)]").next().unwrap();
        assert!(!code.contains("ACCENT"), "the Rooms page never paints the accent");
    }
}
