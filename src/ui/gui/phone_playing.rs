//! The Playing screen of the phone: the room's name with the moving bars and the way to the queue, the cover, what plays, the progress, the
//! transport, one volume slider and the profile buttons. Drawn from a [Model] that the window fills from the speaker, and it says what was
//! pressed in a [Reply]; it never talks to the speaker. The numbers that decide the layout (the cover's size, when the bars move, how long
//! a notice stays) are plain functions, checked by the tests below without drawing.

use std::time::{Duration, Instant};

use eframe::egui::{self, epaint::StrokeKind, pos2, vec2, Rect, Role, Sense, Stroke, WidgetInfo};

use super::phone::TOUCH;
use super::phone_widgets::{self, galley};
use super::theme::{big, mono_sized, prose_sized, DIM, EDGE, INK, INK_2, LINE, MUTED, PAPER, ACCENT, WARN};
use crate::i18n::msg;

/// How big the parts of the player are: the phone's, or the computer's column (see `desktop`).
#[derive(Clone, Copy)]
pub(super) struct Geo {
    /// The queue icon at the top right: the computer has the Queue tab instead.
    pub queue_icon: bool,
    /// The smallest and the largest cover.
    pub cover: (f32, f32),
    /// Previous, play and the gap, as `(side, main, gap)`: for the usual size and for very large text.
    pub transport: [(f32, f32, f32); 2],
    /// The sizes of the sliders and the progress line.
    pub size: phone_widgets::Size,
    /// The height of a profile button, and how big its name is.
    pub profile: (f32, f32),
    /// The least width of a profile button for four to a row (a name that does not fit still makes it two).
    pub profile_least: f32,
    /// The song's title in Inter at this size under the cover (even when the cover shows it too); `None`: only where the cover has none.
    pub title: Option<f32>,
    /// The word PROFILE above the profile buttons.
    pub profile_label: bool,
    /// The cover's side in the strip across the top (a window that is wide and not tall), at the usual text size and at very large text.
    pub strip_cover: (f32, f32),
    /// In the strip: the progress goes under the transport and the volume, when the window is too short for it above them.
    pub progress_last: bool,
    /// The page is short (a phone held sideways, with its bars): the transport goes at the right of the title, and the volume and the progress
    /// side by side under them, so the controls stand whole above the bar.
    pub tight: bool,
}

impl Geo {
    pub const PHONE: Geo = Geo {
        queue_icon: true,
        cover: (COVER_MIN, COVER_MAX),
        transport: [(56.0, 64.0, 16.0), (48.0, 56.0, 8.0)],
        size: phone_widgets::Size::PHONE,
        profile: (TOUCH, 16.0),
        profile_least: 64.0,
        title: None,
        profile_label: false,
        strip_cover: (128.0, 96.0),
        progress_last: false,
        tight: false,
    };
    /// The computer's player, as in the design: controls 36 high, the transport 40 / 48 / 40, a thumb of 10 x 20, profile buttons 36 high, a cover
    /// as wide as the column (264) at most.
    pub const DESK: Geo = Geo {
        queue_icon: false,
        cover: (96.0, 264.0),
        transport: [(40.0, 48.0, 12.0), (40.0, 48.0, 8.0)],
        size: phone_widgets::Size::DESK,
        profile: (36.0, 14.0),
        profile_least: 52.0,
        title: Some(20.0),
        profile_label: true,
        strip_cover: (128.0, 96.0),
        progress_last: false,
        tight: false,
    };
    /// The same on a touch screen (an Android tablet): the controls are 48 high and the transport is the phone's.
    pub const DESK_TOUCH: Geo = Geo {
        size: phone_widgets::Size::PHONE,
        profile: (TOUCH, 16.0),
        profile_least: 64.0,
        transport: [(48.0, 56.0, 12.0), (48.0, 56.0, 8.0)],
        ..Geo::DESK
    };

    /// A phone held sideways: the strip arrangement with a small cover and the phone's sizes (48), so the transport and the volume are in the
    /// first screenful. The queue icon stays, there is no Queue tab.
    pub const SIDEWAYS: Geo = Geo {
        queue_icon: true,
        profile_label: false,
        title: None,
        strip_cover: (96.0, 64.0),
        ..Geo::DESK_TOUCH
    };

    /// [Geo::SIDEWAYS] for a page this tall (in points): under 320 the progress is last, so the transport and the volume stay in the first screenful
    /// (the bar at the foot takes 56).
    pub fn sideways(height: f32) -> Geo {
        Geo { progress_last: height < 320.0, tight: height < TIGHT_BELOW, ..Geo::SIDEWAYS }
    }

    /// The player's sizes for the computer's window on this device: a pointer (36) or a finger (48).
    pub fn desk() -> Geo {
        Geo::desk_for(super::phone::touch_device())
    }

    pub fn desk_for(touch: bool) -> Geo {
        if touch {
            Geo::DESK_TOUCH
        } else {
            Geo::DESK
        }
    }

    fn cover_side(&self, left: f32, width: f32, below: f32) -> f32 {
        if self.queue_icon {
            return cover_between(self.cover, left, width, below);
        }
        // the computer's column: the cover shrinks when the room is short, and is gone under half the least it has; what is left scrolls
        let room = (left - below).min(width.max(0.0));
        match room {
            r if r >= self.cover.0 => r.min(self.cover.1),
            r if r >= self.cover.0 / 2.0 => r,
            _ => 0.0,
        }
    }
}

/// A page under this tall (the height that is in view above the bar) is laid out tight, see [Geo::tight].
pub const TIGHT_BELOW: f32 = 330.0;
/// The cover is about this big at most, and never smaller than this: a page with many own profiles scrolls instead.
pub const COVER_MAX: f32 = 360.0;
pub const COVER_MIN: f32 = 160.0;
/// How long the line that says what a profile changed stays.
pub const NOTICE_FOR: Duration = Duration::from_secs(8);
/// How often the bars are drawn again while they move: 8 times a second is enough to look alive and keeps the phone asleep the rest of the time.
pub const BARS_EVERY: Duration = Duration::from_millis(125);
/// How often the progress bar moves on while something plays.
const PROGRESS_EVERY: Duration = Duration::from_millis(500);
const COMPACT_ZOOM: f32 = 1.5;
const COMPACT_WIDTH: f32 = 300.0;

/// Very large text: the cover sits small beside the title, the page scrolls, and the profiles are two to a row.
pub fn compact(zoom: f32, window_width: f32) -> bool {
    zoom >= COMPACT_ZOOM - 0.01 || window_width < COMPACT_WIDTH
}

/// Four to a row while each button is wide enough for a short name, else two.
#[cfg(test)]
pub fn per_row(compact: bool, width: f32) -> usize {
    if compact || (width - 24.0) / 4.0 < 64.0 {
        2
    } else {
        4
    }
}

/// [per_row] for these names: four to a row only while every name fits its button whole, else two (the names a person gives are as long as they like).
pub fn per_row_for(ui: &egui::Ui, names: &[String], compact: bool, width: f32) -> usize {
    Geo::PHONE.per_row(ui, names, compact, width)
}

impl Geo {
    /// [per_row_for] with this player's button sizes.
    pub(super) fn per_row(&self, ui: &egui::Ui, names: &[String], compact: bool, width: f32) -> usize {
        let four = if compact || (width - 24.0) / 4.0 < self.profile_least { 2 } else { 4 };
        let each = (width - 8.0 * 3.0) / 4.0 - 12.0;
        let text = self.profile.1;
        let whole = |n: &String| egui::WidgetText::from(prose_sized(n, text)).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body).size().x <= each;
        if four == 4 && !names.iter().all(whole) {
            2
        } else {
            four
        }
    }
}

/// The space to leave above the profile rows so that the foot of the first screenful falls between two rows and not through one. `room` is the height
/// from the top of the rows to the foot of the page (the page at its start), `rows` how many rows there are. Nothing when all of them fit.
pub fn fold_pad(room: f32, rows: usize) -> f32 {
    let pitch = TOUCH + PROFILE_GAP;
    if rows == 0 || rows as f32 * pitch - PROFILE_GAP <= room || room <= 0.0 {
        return 0.0;
    }
    room - (room / pitch).floor() * pitch
}

/// The space between two rows of profile buttons.
const PROFILE_GAP: f32 = 8.0;

pub fn rows(profiles: usize, per_row: usize) -> usize {
    profiles.div_ceil(per_row.max(1))
}

/// The cover's side: the height that is left above the blocks under it, never under [COVER_MIN], never more than [COVER_MAX] or the width.
#[cfg(test)]
pub fn cover_side(left: f32, width: f32, below: f32) -> f32 {
    cover_between((COVER_MIN, COVER_MAX), left, width, below)
}

/// The same between any `(least, most)`.
pub(super) fn cover_between((least, most): (f32, f32), left: f32, width: f32, below: f32) -> f32 {
    (left - below).clamp(least, most).min(width.max(0.0))
}

/// The bars of the mark move for a room that plays: not when the speaker is gone, and not while what is shown is a read that failed.
pub fn moving(playing: bool, lost: bool, stale: bool) -> bool {
    playing && !lost && !stale
}

/// What the window knows about the phone that the drawing depends on, given in so that a test can say it.
#[derive(Clone, Copy, Debug)]
pub struct Env {
    /// The phone allows animations.
    pub animations: bool,
    /// The window is in front.
    pub on_screen: bool,
}

impl Env {
    pub fn now() -> Env {
        Env { animations: super::phone::animations_on(), on_screen: crate::app::screen::on_screen() }
    }
}

/// Do the bars of the mark move on this screen: something plays, what is shown is not stale, and the phone allows animations.
pub fn bars_move(m: &Model, env: Env) -> bool {
    m.moving && !m.stale && m.look != Look::Gone && env.animations
}

/// What a tap on Undo or on a profile button may do: nothing while an announcement holds the room (its end puts the volume back, #223).
pub fn gate(mut reply: Reply, held: bool) -> Reply {
    if held {
        reply.undo = false;
        reply.profile = None;
        reply.volume = None;
        reply.step = None;
        // an announcement puts the sound and the queue back when it ends
        reply.mute = false;
        reply.mode = None;
    }
    reply
}

/// When the bars are drawn again: only while something plays, the window is on the screen and the phone has animations on.
pub fn bars_repaint(playing: bool, on_screen: bool, animations: bool) -> Option<Duration> {
    (playing && on_screen && animations).then_some(BARS_EVERY)
}

/// The heights of the five bars of the mark, as a share of its height. Standing still they are the mark of the app icon.
pub fn bar_heights(t: f64, moving: bool) -> [f32; 5] {
    bar_heights_alive(t, if moving { 1.0 } else { 0.0 })
}

/// The same with the bars part way between standing still (0) and moving (1): they sink to the mark when the music pauses.
pub fn bar_heights_alive(t: f64, alive: f32) -> [f32; 5] {
    const STILL: [f32; 5] = [0.29, 0.64, 1.0, 0.46, 0.18];
    if alive <= 0.0 {
        return STILL;
    }
    let mut h = STILL;
    for (i, v) in h.iter_mut().enumerate() {
        let wave = ((t * (2.0 + i as f64 * 0.9) + i as f64 * 1.7).sin() as f32 + 1.0) / 2.0;
        let moving = (0.2 + 0.8 * wave).clamp(0.15, 1.0);
        *v = if alive >= 1.0 { moving } else { super::motion::mix(*v, moving, alive) };
    }
    h
}

/// The line that says what a profile tap changed, and since when.
#[derive(Clone, Debug)]
pub struct Notice {
    pub name: String,
    since: Instant,
    /// The identity of the undo step its profile made: its Undo undoes that step only.
    pub step: Option<String>,
}

impl Notice {
    pub fn new(name: String, now: Instant) -> Notice {
        Notice { name, since: now, step: None }
    }

    pub fn with_step(mut self, step: Option<String>) -> Notice {
        self.step = step;
        self
    }

    pub fn left(&self, now: Instant) -> Option<Duration> {
        NOTICE_FOR.checked_sub(now.saturating_duration_since(self.since)).filter(|d| !d.is_zero())
    }
}

/// What the screen is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Song,
    Tv,
    Nothing,
    Loading,
    Gone,
}

/// Which look: a speaker that went away wins, then one not read yet, then the TV, a song, and else nothing.
pub fn look_of(lost: bool, read: bool, tv: bool, song: bool) -> Look {
    if lost {
        Look::Gone
    } else if !read {
        Look::Loading
    } else if tv {
        Look::Tv
    } else if song {
        Look::Song
    } else {
        Look::Nothing
    }
}

pub struct Transport {
    pub previous: bool,
    pub next: bool,
    pub playing: bool,
    /// Shuffle and repeat of the speaker's own queue: None for a source that has none (radio, a line-in, a file).
    pub modes: Option<ModeButtons>,
}

/// What the shuffle and repeat buttons show. A play mode sonostune does not know shows both off and takes no tap (None).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModeButtons {
    pub shuffle: Option<bool>,
    pub repeat: Option<crate::domain::playmode::Repeat>,
}

pub struct Progress {
    pub fraction: f32,
    pub position: String,
    pub length: String,
    pub seek: bool,
}

pub struct Volume {
    pub name: String,
    pub value: i64,
    pub muted: bool,
    /// The room plays in a group: turning the sound back on does it in every room of the group.
    pub grouped: bool,
}

/// All of what the screen shows.
pub struct Model {
    pub look: Look,
    pub room: String,
    pub group_line: Option<String>,
    /// The speaker went away: the sentence that says so.
    pub lost: Option<String>,
    /// What was done last, or what went wrong (true).
    pub status: Option<(String, bool)>,
    pub notice: Option<String>,
    /// Undo in the notice works (it does not while an announcement holds the room, as on Sound).
    pub undo_enabled: bool,
    /// The notice has an Undo at all: not when its profile left no undo step (the speaker could not be read, or the step could not be saved), as
    /// an Undo there could only fail.
    pub undo_offered: bool,
    pub title: String,
    pub by: String,
    /// The source word, and the format on the TV, then the chips: one mono line.
    pub source_line: String,
    /// The one chip of `source_line` that is a warning (a low battery that is not charging): it has its own words and the warning colour.
    pub alert: Option<String>,
    pub cover: Option<egui::TextureId>,
    pub progress: Option<Progress>,
    pub transport: Option<Transport>,
    /// None: the volume of this room is fixed, and this sentence says so.
    pub volume: Result<Volume, String>,
    pub profiles: Vec<String>,
    /// The bars move: something plays.
    pub moving: bool,
    /// The last read failed: what is shown is the last good one, greyed.
    pub stale: bool,
    /// The controls may be used (not while a measurement runs, or the speaker is gone).
    pub enabled: bool,
    /// What the TV page says to check, when the TV sends less than it could.
    pub tv_check: Option<(String, Vec<String>)>,
    pub tv_check_open: bool,
}

#[derive(Default)]
pub struct Reply {
    pub rooms: bool,
    pub queue: bool,
    pub previous: bool,
    pub next: bool,
    pub toggle: bool,
    pub seek: Option<f32>,
    pub volume: Option<i64>,
    /// A tap on the minus (-1) or the plus (1) of the volume: taken as a step by the window's own rules (the key limit).
    pub step: Option<i64>,
    /// A tap on the word muted: turn the sound back on.
    pub unmute: bool,
    /// A tap on the speaker beside the volume: turn the sound off, or back on when it is off.
    pub mute: bool,
    /// A tap on shuffle or repeat: the change to ask the speaker for.
    pub mode: Option<crate::domain::playmode::Change>,
    pub profile: Option<String>,
    pub undo: bool,
    pub favourites: bool,
    pub choose_room: bool,
    pub toggle_check: bool,
    /// Where the room's name is: a menu on the computer opens under it.
    pub rooms_at: Option<Rect>,
}

/// The profiles of your own that `SONOSTUNE_LOOK=own` shows (on Playing and on Sound).
pub const OWN_FOR_PICTURE: [&str; 5] = ["Evening", "Cooking", "Friends round", "Sunday morning", "Late film"];

/// Make the screen look like a state the demo does not have, for a picture (`SONOSTUNE_LOOK=tv,muted,own,notice`, only with `SONOSTUNE_SHOT`). The
/// words: tv, nothing, loading, gone, muted, own (five made-up profiles of your own, never saved), lowbattery (a Move at 9 percent that does not charge) and notice.
pub fn look_for_picture(m: &mut Model, looks: &[String]) {
    for word in looks {
        match word.as_str() {
            "tv" => {
                m.look = Look::Tv;
                // the demo plays a song from the queue; a TV says its own format where the source stood
                let rest = m.source_line.split_once(CHIP_GAP).map(|(_, rest)| rest.to_string());
                m.source_line = match rest {
                    Some(rest) => format!("Dolby Atmos{CHIP_GAP}{rest}"),
                    None => "Dolby Atmos".into(),
                };
                m.progress = None;
                m.transport = None;
            }
            "nothing" | "loading" => {
                m.look = if word == "nothing" { Look::Nothing } else { Look::Loading };
                m.progress = None;
                m.transport = None;
                m.moving = false;
                m.enabled = word == "nothing";
            }
            "gone" => {
                m.look = Look::Gone;
                m.lost = Some(msg!("window-lost"));
                m.moving = false;
                m.enabled = false;
            }
            "muted" => {
                if let Ok(v) = &mut m.volume {
                    v.muted = true;
                }
            }
            "own" => {
                // (the window itself may have them already, from `SONOSTUNE_LOOK=own` on its list of saved profiles)
                let missing: Vec<String> = OWN_FOR_PICTURE.iter().filter(|n| !m.profiles.iter().any(|p| p == *n)).map(|n| n.to_string()).collect();
                m.profiles.extend(missing);
            }
            "longplayer" => {
                // a long room name, title and artist, for a picture of how they are kept inside the player
                m.room = "The living room at the back of the house with the garden doors".into();
                m.title = "A very long title of a song that goes on and on, part two (remastered)".into();
                m.by = "An artist with a long name and the band she plays with, featuring a guest".into();
            }
            "lowbattery" => {
                // a Move at 9 percent that is not charging, as the chip says it
                let words = crate::domain::battery::Battery { percent: 9, power: crate::domain::battery::Power::OnBattery }.words();
                let text = msg!("window-battery-low", words = words.as_str());
                m.source_line = format!("{}{CHIP_GAP}{text}", m.source_line);
                m.alert = Some(text);
            }
            "notice" => m.notice = Some(msg!("window-profile-changed", name = "Sunday morning")),
            _ => {}
        }
    }
}

/// The five bars of the mark.
pub(super) fn paint_bars(painter: &egui::Painter, rect: Rect, heights: [f32; 5], colour: egui::Color32) {
    let pitch = rect.width() / 5.0;
    for (i, h) in heights.iter().enumerate() {
        let bar = Rect::from_min_max(pos2(rect.left() + i as f32 * pitch + pitch * 0.15, rect.bottom() - rect.height() * h), pos2(rect.left() + (i as f32 + 1.0) * pitch - pitch * 0.15, rect.bottom()));
        painter.rect_filled(bar, 0, colour);
    }
}

pub(super) fn header(ui: &mut egui::Ui, m: &Model, compact: bool, env: Env, queue_icon: bool, r: &mut Reply) {
    let width = ui.available_width();
    // very large text: no room for the mark, and the name wraps
    let mark = if m.look == Look::Gone || compact { 0.0 } else { 34.0 };
    let name_w = (width - if queue_icon { TOUCH } else { 12.0 } - mark - 22.0).max(24.0);
    let (size, fits) = super::theme::heading_size(ui, &m.room, 20.0, if compact { 9.0 } else { 12.0 }, name_w);
    let g = if fits {
        galley(ui, big(&m.room, size), Some(name_w))
    } else {
        egui::WidgetText::from(big(&m.room, size)).into_galley(ui, Some(egui::TextWrapMode::Truncate), name_w, egui::TextStyle::Body)
    };
    let (rect, _) = ui.allocate_exact_size(vec2(width, (g.size().y + 16.0).max(TOUCH)), Sense::hover());
    let name_rect = Rect::from_min_max(rect.min, pos2(rect.right() - if queue_icon { TOUCH } else { 0.0 }, rect.bottom()));
    let rooms = ui.interact(name_rect, ui.make_persistent_id("player-rooms"), Sense::click());
    let queue_at = Rect::from_center_size(pos2(rect.right() - TOUCH / 2.0, rect.center().y), vec2(TOUCH, TOUCH));
    // (nothing that can be hit when there is no icon: the widget is still made, so the ids stay the same)
    let queue = ui.interact(if queue_icon { queue_at } else { Rect::NOTHING }, ui.make_persistent_id("player-queue"), Sense::click());
    let t = ui.ctx().input(|i| i.time);
    let moving = bars_move(m, env);
    if mark > 0.0 {
        let alive = super::transitions::bars_alive(ui.ctx(), ui.make_persistent_id("player-bars-alive"), moving);
        paint_bars(ui.painter(), Rect::from_center_size(pos2(rect.left() + 12.0, rect.center().y), vec2(24.0, 24.0)), bar_heights_alive(t, alive), PAPER);
    }
    let text_at = pos2(rect.left() + mark, rect.center().y - g.size().y / 2.0);
    let text_w = g.size().x;
    ui.painter().galley(text_at, g, PAPER);
    let c = pos2((text_at.x + text_w + 16.0).min(name_rect.right() - 10.0), rect.center().y);
    let stroke = Stroke::new(2.0, if rooms.is_pointer_button_down_on() { PAPER } else { MUTED });
    ui.painter().line_segment([pos2(c.x - 6.0, c.y - 3.0), pos2(c.x, c.y + 3.0)], stroke);
    ui.painter().line_segment([pos2(c.x, c.y + 3.0), pos2(c.x + 6.0, c.y - 3.0)], stroke);
    let qc = queue_at.center();
    let ink = if queue.is_pointer_button_down_on() { MUTED } else { PAPER };
    for (dy, w) in [(-6.0, 22.0), (0.0, 22.0), (6.0, 14.0)].into_iter().filter(|_| queue_icon) {
        ui.painter().rect_filled(Rect::from_min_size(pos2(qc.x - 11.0, qc.y + dy - 1.0), vec2(w, 2.0)), 0, ink);
    }
    r.rooms_at = Some(name_rect);
    let enabled = ui.is_enabled();
    rooms.widget_info(|| WidgetInfo::labeled(Role::Heading, enabled, &m.room));
    ui.ctx().accesskit_node_builder(rooms.id, |b| b.set_description(msg!("window-phone-room-open")));
    let qname = super::phone::Screen::Queue.title();
    if queue_icon {
        queue.widget_info(|| WidgetInfo::labeled(Role::Button, true, &qname));
    }
    if rooms.on_hover_text(msg!("window-phone-room-open")).clicked() {
        r.rooms = true;
    }
    if queue_icon && queue.on_hover_text(super::phone::Screen::Queue.tip()).clicked() {
        r.queue = true;
    }
}

/// The word PROFILE above the profile buttons in the computer's column and strip.
pub(super) fn profile_label(ui: &mut egui::Ui) {
    ui.add_space(4.0);
    let g = galley(ui, mono_sized(msg!("window-profile-label"), 12.0), None);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y + 8.0), Sense::hover());
    ui.painter().galley(pos2(rect.left(), rect.top()), g, MUTED);
}

/// The line under a header or above the cover: a sentence of its own, as many lines as it needs.
pub(super) fn sentence(ui: &mut egui::Ui, text: &str, strong: bool) {
    let g = galley(ui, prose_sized(text, 13.0).color(if strong { PAPER } else { MUTED }), Some(ui.available_width()));
    let (rect, _) = ui.allocate_exact_size(g.size().max(vec2(ui.available_width(), 0.0)), Sense::hover());
    ui.painter().galley(rect.min, g, PAPER);
    ui.add_space(4.0);
}

/// An underlined action that wraps when the text is large and the room is small (the one in phone_widgets stays on a line).
pub(super) fn wrapped_action(ui: &mut egui::Ui, text: &str) -> bool {
    let width = ui.available_width();
    let g = galley(ui, prose_sized(text, 16.0).color(PAPER), Some(width));
    let (rect, response) = ui.allocate_exact_size(vec2(width, TOUCH.max(g.size().y)), Sense::click());
    let at = pos2(rect.left(), rect.center().y - g.size().y / 2.0);
    let line = at.y + g.size().y + 3.0;
    ui.painter().hline(rect.left()..=rect.left() + g.size().x, line, Stroke::new(1.0, if response.is_pointer_button_down_on() { PAPER } else { EDGE }));
    ui.painter().galley(at, g, PAPER);
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, text));
    response.clicked()
}

/// "Sound changed to Film." and Undo beside it. A screen reader hears it when it comes.
fn notice(ui: &mut egui::Ui, text: &str, undo_offered: bool, undo_enabled: bool, at_least: f32, r: &mut Reply) {
    let width = ui.available_width();
    let undo = msg!("window-undo");
    let ug = galley(ui, prose_sized(&undo, 16.0).color(PAPER), None);
    // the name of the profile is the word that matters: the sentence takes as many lines as it needs, and the band grows with it
    let beside = width - if undo_offered { ug.size().x + 24.0 } else { 0.0 } - 12.0 - 12.0;
    // very large text leaves no room beside Undo: it goes under the sentence then, on the right
    let stacked = undo_offered && beside < width * 0.5;
    let room = if stacked { (width - 24.0).max(40.0) } else { beside.max(40.0) };
    let tg = galley(ui, prose_sized(text, 14.0).color(PAPER), Some(room));
    let height = (if stacked { tg.size().y + 16.0 + TOUCH } else { TOUCH.max(tg.size().y + 16.0) }).max(at_least);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    ui.painter().rect(rect, 2, INK_2, Stroke::new(1.0, EDGE), StrokeKind::Inside);
    let undo_rect = if stacked {
        Rect::from_min_max(pos2(rect.right() - ug.size().x - 24.0, rect.bottom() - TOUCH), rect.max)
    } else {
        Rect::from_min_max(pos2(rect.right() - ug.size().x - 24.0, rect.top()), rect.max)
    };
    let text_at = if stacked { pos2(rect.left() + 12.0, rect.top() + 8.0) } else { pos2(rect.left() + 12.0, rect.center().y - tg.size().y / 2.0) };
    ui.painter().galley(text_at, tg, PAPER);
    let id = ui.make_persistent_id("player-notice");
    let said = ui.interact(rect, id, Sense::hover());
    said.widget_info(|| WidgetInfo::labeled(Role::Status, true, text));
    ui.ctx().accesskit_node_builder(id, |b| b.set_live(egui::accesskit::Live::Polite));
    if !undo_offered {
        return;
    }
    let press = ui.interact(undo_rect, id.with("undo"), if undo_enabled { Sense::click() } else { Sense::hover() });
    let at = pos2(undo_rect.left() + 12.0, undo_rect.center().y - ug.size().y / 2.0);
    let line = at.y + ug.size().y + 3.0;
    let ink = if undo_enabled { PAPER } else { MUTED };
    ui.painter().hline(at.x..=at.x + ug.size().x, line, Stroke::new(1.0, if press.is_pointer_button_down_on() { PAPER } else { EDGE }));
    ui.painter().galley_with_override_text_color(at, ug, ink);
    let enabled = ui.is_enabled() && undo_enabled;
    press.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, &undo));
    if !undo_enabled {
        press.on_hover_text(msg!("window-announcing-hold"));
    } else if press.clicked() {
        r.undo = true;
    }
}

/// The notice floats over the top of the cover, on a layer of its own with its own id: it takes no room, so nothing under it moves when it
/// comes or goes, and the widgets that follow keep the ids they had (a child that comes and goes in the page closes the keyboard).
/// Where the notice goes: its top left, its width, the part of the page in sight, and how tall it is at least.
pub(super) struct NoticePlace {
    pub(super) at: egui::Pos2,
    pub(super) width: f32,
    pub(super) view: Rect,
    pub(super) at_least: f32,
}

/// It stays inside `view` (the part of the page that is in sight, also when the page is scrolled), and where it is as tall as the block under it
/// (`at_least`, the very large text) it covers that block whole, so no line of it is cut in half at the notice's edge.
pub(super) fn notice_over(ctx: &egui::Context, place: NoticePlace, text: &str, undo: (bool, bool), r: &mut Reply) -> f32 {
    let NoticePlace { at, width, view, at_least } = place;
    let at = pos2(at.x.clamp(view.left(), (view.right() - width).max(view.left())), at.y.max(view.top()));
    let shown = egui::Area::new(egui::Id::NULL.with("player-notice-area")).order(egui::Order::Foreground).fixed_pos(at).constrain_to(view).interactable(true).show(ctx, |ui| {
        ui.set_width(width.min(view.width()));
        ui.spacing_mut().item_spacing.y = 0.0;
        notice(ui, text, undo.0, undo.1, at_least, r);
    });
    shown.response.rect.height()
}

/// Where the notice goes: the first of these places that covers none of `keep_clear` (the progress, the transport and the volume: what a finger
/// reaches for), else the one that covers the least of it. The notice is `height` tall and `width` wide.
pub fn notice_place(candidates: &[egui::Pos2], width: f32, height: f32, keep_clear: Option<Rect>) -> egui::Pos2 {
    let covered = |at: egui::Pos2| keep_clear.map_or(0.0, |k| {
        let i = Rect::from_min_size(at, vec2(width, height)).intersect(k);
        if i.is_positive() { i.width() * i.height() } else { 0.0 }
    });
    candidates.iter().copied().min_by(|a, b| covered(*a).total_cmp(&covered(*b))).unwrap_or(egui::Pos2::ZERO)
}

/// The plate says the title itself, large, where there is no picture and it is big enough; then the line under it does not say it again.
pub(super) fn plate_has_title(m: &Model, side: f32) -> bool {
    matches!(m.look, Look::Song | Look::Gone) && m.cover.is_none() && side >= 100.0 && !m.title.is_empty()
}

pub(super) fn plate(ui: &mut egui::Ui, rect: Rect, m: &Model) {
    if let (Look::Song | Look::Gone, Some(id)) = (m.look, m.cover) {
        super::transitions::paint_cover(ui, rect, id, 2);
        return;
    }
    if plate_has_title(m, rect.width()) {
        // the plate is not a picture: a screen reader gets the title from it
        let id = ui.make_persistent_id("player-plate");
        ui.interact(rect, id, Sense::hover());
        ui.ctx().accesskit_node_builder(id, |b| {
            b.set_role(Role::Label);
            b.set_label(m.title.clone());
        });
    }
    ui.painter().rect(rect, 2, INK_2, Stroke::new(1.0, LINE), StrokeKind::Inside);
    match m.look {
        Look::Tv => {
            let g = galley(ui, big("TV", (rect.height() * 0.4).clamp(20.0, 120.0)), None);
            ui.painter().galley(rect.center() - g.size() / 2.0, g, PAPER);
        }
        Look::Nothing | Look::Loading => {
            let side = (rect.height() * 0.3).clamp(16.0, 96.0);
            paint_bars(ui.painter(), Rect::from_center_size(rect.center(), vec2(side, side)), bar_heights(0.0, false), if m.look == Look::Nothing { MUTED } else { DIM });
        }
        Look::Song | Look::Gone if rect.width() < 100.0 => {
            let initials: String = m.title.split_whitespace().filter_map(|w| w.chars().next()).take(2).collect();
            // the letters are wide: the size comes down until both fit inside the plate
            let mut size = rect.height() * 0.4;
            let mut g = galley(ui, big(&initials, size), None);
            while g.size().x > rect.width() - 12.0 && size > 8.0 {
                size -= 2.0;
                g = galley(ui, big(&initials, size), None);
            }
            ui.painter().galley(pos2(rect.left() + 6.0, rect.bottom() - 6.0 - g.size().y), g, PAPER);
        }
        Look::Song | Look::Gone => {
            if plate_has_title(m, rect.width()) {
                let size = (rect.height() * 0.12).clamp(12.0, 36.0);
                let t = galley(ui, big(&m.title, size), Some(rect.width() - 12.0));
                let at = pos2(rect.left() + 6.0, (rect.bottom() - 6.0 - t.size().y).max(rect.top() + 6.0));
                // a long title is cut at the edge of the plate, never past it
                ui.painter().with_clip_rect(rect.shrink(1.0)).galley(at, t, PAPER);
            }
        }
    }
}

/// One line of text that ends in "..." when it does not fit, or as many lines as it needs when it may wrap.
pub(super) fn line(ui: &mut egui::Ui, text: egui::RichText, width: f32, height: f32, wrap: bool) {
    let g = if wrap {
        galley(ui, text, Some(width))
    } else {
        egui::WidgetText::from(text).into_galley(ui, Some(egui::TextWrapMode::Truncate), width, egui::TextStyle::Body)
    };
    let (rect, _) = ui.allocate_exact_size(vec2(width, if wrap { g.size().y } else { height.max(g.size().y) }), Sense::hover());
    ui.painter().galley(pos2(rect.left(), rect.center().y - g.size().y / 2.0), g, PAPER);
}

/// Between the source and the chips on the source line.
pub const CHIP_GAP: &str = "  ";

/// The source line: the words in a row, and a new row when the next word does not fit, so no row begins with a gap.
pub(super) fn chips(ui: &mut egui::Ui, line: &str, alert: Option<&str>, size: f32, width: f32) {
    let gap = galley(ui, mono_sized(CHIP_GAP, size), None).size().x;
    let mut rows: Vec<Vec<std::sync::Arc<egui::Galley>>> = vec![Vec::new()];
    let mut x = 0.0;
    for part in line.split(CHIP_GAP).filter(|p| !p.is_empty()) {
        let colour = if alert == Some(part) { WARN } else { MUTED };
        let g = galley(ui, mono_sized(part, size).color(colour), Some(width));
        if x > 0.0 && x + gap + g.size().x > width {
            rows.push(Vec::new());
            x = 0.0;
        }
        x += if x > 0.0 { gap } else { 0.0 } + g.size().x;
        rows.last_mut().unwrap().push(g);
    }
    for row in rows.into_iter().filter(|r| !r.is_empty()) {
        let height = row.iter().map(|g| g.size().y).fold(0.0, f32::max).max(20.0);
        let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let mut x = rect.left();
        for g in row {
            let w = g.size().x;
            ui.painter().galley(pos2(x, rect.center().y - g.size().y / 2.0), g, MUTED);
            x += w + gap;
        }
    }
}

pub(super) fn info(ui: &mut egui::Ui, m: &Model, width: f32, wrap: bool, plate_title: bool, title_size: Option<f32>, r: &mut Reply) {
    // wrapping is for very large text, where every size is a little smaller: the text is made big again by the phone's setting
    let (t, b, c) = if wrap { (18.0, 14.0, 11.0) } else { (22.0, 16.0, 12.0) };
    match m.look {
        Look::Song | Look::Gone | Look::Tv => {
            let title = if m.look == Look::Tv { msg!("window-play-tv") } else { m.title.clone() };
            if !plate_title {
                let (t, h) = title_size.map_or((t, 28.0), |s| (s, s + 6.0));
                line(ui, prose_sized(&title, t).color(PAPER), width, h, wrap);
            }
            if !m.by.is_empty() && m.look != Look::Tv {
                // at the largest text the page is short: the artist keeps to a line (the full text is in the queue)
                line(ui, prose_sized(&m.by, b).color(MUTED), width, 24.0, false);
            }
            if !m.source_line.is_empty() {
                chips(ui, &m.source_line, m.alert.as_deref(), c, width);
            }
            if m.look == Look::Tv {
                if let Some((summary, causes)) = &m.tv_check {
                    ui.add_space(4.0);
                    if phone_widgets::text_action(ui, &msg!("window-tv-check")).clicked() {
                        r.toggle_check = true;
                    }
                    if m.tv_check_open {
                        sentence(ui, summary, false);
                        for c in causes {
                            sentence(ui, &format!("- {c}"), false);
                        }
                    }
                }
            }
        }
        Look::Nothing => {
            line(ui, prose_sized(msg!("window-play-idle"), t).color(PAPER), width, 28.0, true);
            // at the largest text the second sentence would push the volume under the bar: the first says it, and Favourites is below
            if !wrap {
                line(ui, prose_sized(msg!("window-play-idle-hint"), b).color(MUTED), width, 24.0, true);
            }
            if phone_widgets::text_action(ui, &super::phone::Screen::Favourites.title()).clicked() {
                r.favourites = true;
            }
        }
        Look::Loading => line(ui, mono_sized(msg!("window-reading-speaker"), 12.0).color(MUTED), width, 20.0, true),
    }
}

pub(super) fn progress(ui: &mut egui::Ui, p: &Progress, compact: bool, r: &mut Reply) {
    progress_tall(ui, p, compact, if compact { 28.0 } else { TOUCH }, phone_widgets::Size::PHONE.thumb, r)
}

/// The progress line in a row `height` tall.
pub(super) fn progress_tall(ui: &mut egui::Ui, p: &Progress, compact: bool, height: f32, thumb: egui::Vec2, r: &mut Reply) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    // very large text: no times, only the line
    let words = |t: &str| if compact { String::new() } else { t.to_string() };
    let left = galley(ui, mono_sized(words(&p.position), 14.0).color(PAPER), None);
    let right = galley(ui, mono_sized(words(&p.length), 14.0).color(MUTED), None);
    let gap = if compact { 0.0 } else { 12.0 };
    let track = Rect::from_min_max(pos2(rect.left() + left.size().x + gap, rect.top()), pos2(rect.right() - right.size().x - gap, rect.bottom()));
    let id = ui.make_persistent_id("player-progress");
    let sense = if p.seek { Sense::click_and_drag() } else { Sense::hover() };
    let resp = ui.interact(track, id, sense);
    let at = |resp: &egui::Response| resp.interact_pointer_pos().map(|pos| ((pos.x - track.left()) / track.width().max(1.0)).clamp(0.0, 1.0));
    let drag_key = id.with("drag");
    if resp.dragged() {
        if let Some(f) = at(&resp) {
            ui.data_mut(|d| d.insert_temp(drag_key, f));
        }
    }
    let dragging: Option<f32> = ui.data(|d| d.get_temp(drag_key));
    if resp.drag_stopped() {
        r.seek = dragging.or_else(|| at(&resp));
        ui.data_mut(|d| d.remove::<f32>(drag_key));
    } else if resp.clicked() {
        r.seek = at(&resp);
    }
    let f = dragging.filter(|_| resp.dragged()).unwrap_or(p.fraction).clamp(0.0, 1.0);
    let painter = ui.painter();
    let cy = rect.center().y;
    painter.galley(pos2(rect.left(), cy - left.size().y / 2.0), left, PAPER);
    painter.galley(pos2(rect.right() - right.size().x, cy - right.size().y / 2.0), right, MUTED);
    let x = track.left() + thumb.x / 2.0 + (track.width() - thumb.x) * f;
    let (from, to) = phone_widgets::rail_ends(track.left(), track.right(), x, thumb.x);
    painter.rect_filled(Rect::from_min_max(pos2(from, cy - 2.0), pos2(to, cy + 2.0)), 2, EDGE);
    // (only what shows beside the thumb: the thumb's edge is 2 wide, and a fill narrower than 2 more is a sliver, not a fill)
    if x - thumb.x / 2.0 - track.left() > 4.0 {
        painter.rect_filled(Rect::from_min_max(pos2(track.left(), cy - 2.0), pos2(x - thumb.x / 2.0, cy + 2.0)), 0, PAPER);
    }
    painter.rect(Rect::from_center_size(pos2(x, cy), thumb), 2, PAPER, Stroke::new(2.0, INK), StrokeKind::Outside);
}

fn icon_button(ui: &mut egui::Ui, centre: egui::Pos2, side: f32, name: &str, kind: Icon, playing: bool, enabled: bool) -> bool {
    let rect = Rect::from_center_size(centre, vec2(side, side));
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let r = ui.interact(rect, ui.make_persistent_id(("player-button", name)), sense);
    let main = matches!(kind, Icon::Play | Icon::Pause);
    let lit = main && playing && enabled;
    let (fill, edge, ink) = match (enabled, lit) {
        (false, _) => (INK, DIM, MUTED),
        (true, true) => (ACCENT, ACCENT, INK),
        (true, false) => (if r.is_pointer_button_down_on() { LINE } else { INK }, if main { PAPER } else { EDGE }, PAPER),
    };
    let p = ui.painter();
    p.rect(rect, 2, fill, Stroke::new(if main { 2.0 } else { 1.0 }, edge), StrokeKind::Inside);
    let c = rect.center();
    let tri = |x0: f32, x1: f32| p.add(egui::Shape::convex_polygon(vec![pos2(x0, c.y - 8.0), pos2(x0, c.y + 8.0), pos2(x1, c.y)], ink, Stroke::NONE));
    match kind {
        Icon::Pause | Icon::Play => {
            // play and pause turn into each other
            let t = super::transitions::play_pause(ui.ctx(), ui.make_persistent_id("player-main-glyph"), matches!(kind, Icon::Pause));
            super::transitions::PLAYER_MARK.paint(p, c, t, ink);
        }
        Icon::Next => {
            tri(c.x - 9.0, c.x + 5.0);
            p.rect_filled(Rect::from_center_size(pos2(c.x + 8.0, c.y), vec2(3.0, 16.0)), 0, ink);
        }
        Icon::Previous => {
            tri(c.x + 9.0, c.x - 5.0);
            p.rect_filled(Rect::from_center_size(pos2(c.x - 8.0, c.y), vec2(3.0, 16.0)), 0, ink);
        }
    }
    if r.has_focus() && r.focused_via().is_some_and(|v| v != egui::FocusDirection::None) {
        p.rect_stroke(rect.expand(2.0), 2, Stroke::new(2.0, PAPER), StrokeKind::Outside);
    }
    r.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
    r.clone().on_hover_text(name).clicked()
}

#[derive(Clone, Copy)]
enum Icon {
    Previous,
    Pause,
    Play,
    Next,
}

/// The transport (previous, play or pause, next) with the sizes of `(side, main, gap)`.
pub(super) fn transport_sized(ui: &mut egui::Ui, t: &Transport, (side, main, gap): (f32, f32, f32), r: &mut Reply) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, main), Sense::hover());
    let cy = rect.center().y;
    let mid = rect.center().x;
    let enabled = ui.is_enabled();
    let step = main / 2.0 + gap + side / 2.0;
    if icon_button(ui, pos2(mid - step, cy), side, &msg!("window-strip-previous"), Icon::Previous, false, enabled && t.previous) {
        r.previous = true;
    }
    let (name, icon) = if t.playing { (msg!("window-strip-pause"), Icon::Pause) } else { (msg!("window-strip-play"), Icon::Play) };
    if icon_button(ui, pos2(mid, cy), main, &name, icon, t.playing, enabled) {
        r.toggle = true;
    }
    if icon_button(ui, pos2(mid + step, cy), side, &msg!("window-strip-next"), Icon::Next, false, enabled && t.next) {
        r.next = true;
    }
    if t.modes.is_some() && modes_beside(width, step, side) {
        let off = step + side / 2.0 + MODE_GAP + mode_side(side) / 2.0;
        draw_modes(ui, t, (pos2(mid - off, cy), pos2(mid + off, cy)), side, r);
    }
}

/// Shuffle and repeat in a row of their own, for a column too narrow to hold them at the ends of the transport (the largest text on a small
/// phone). It comes after the volume, so pause and the volume stay in view; the page scrolls to it.
pub(super) fn modes_below(ui: &mut egui::Ui, t: &Transport, (side, main, gap): (f32, f32, f32), r: &mut Reply) {
    let width = ui.available_width();
    let step = main / 2.0 + gap + side / 2.0;
    if t.modes.is_none() || modes_beside(width, step, side) {
        return;
    }
    let m = mode_side(side);
    ui.add_space(4.0);
    let (row, _) = ui.allocate_exact_size(vec2(width, m.max(side)), Sense::hover());
    let off = m / 2.0 + MODE_GAP;
    draw_modes(ui, t, (pos2(row.center().x - off, row.center().y), pos2(row.center().x + off, row.center().y)), side, r);
}

/// The two buttons, shuffle at `left` and repeat at `right` (their centres).
fn draw_modes(ui: &mut egui::Ui, t: &Transport, (left, right): (egui::Pos2, egui::Pos2), side: f32, r: &mut Reply) {
    let Some(modes) = &t.modes else { return };
    let enabled = ui.is_enabled();
    let m = mode_side(side);
    use crate::domain::playmode::Change;
    let known = modes.shuffle.is_some() && modes.repeat.is_some();
    let on = modes.shuffle.unwrap_or(false);
    let tip = if known { msg!("window-shuffle-tip", state = if on { "is-on" } else { "is-off" }) } else { msg!("window-modes-odd") };
    if mode_button(ui, left, (m, side, -1.0), "shuffle", &msg!("window-shuffle"), &tip, ModeIcon::Shuffle, on, enabled && known) {
        r.mode = Some(Change::Shuffle(!on));
    }
    let repeat = modes.repeat.unwrap_or_default();
    let tip = if known { msg!("window-repeat-tip", repeat = repeat.word()) } else { msg!("window-modes-odd") };
    if mode_button(ui, right, (m, side, 1.0), "repeat", &msg!("window-repeat"), &tip, ModeIcon::Repeat(repeat), repeat != crate::domain::playmode::Repeat::Off, enabled && known) {
        r.mode = Some(Change::Repeat(repeat.next()));
    }
}

/// The gap between the buttons of the transport and shuffle or repeat.
const MODE_GAP: f32 = 8.0;

/// Do shuffle and repeat fit at the two ends of the transport's row? `step` is how far previous and next are from the middle.
pub(super) fn modes_beside(width: f32, step: f32, side: f32) -> bool {
    width >= 2.0 * (step + side / 2.0 + MODE_GAP + mode_side(side))
}

/// How wide the transport's row is: previous, play or pause and next, and shuffle and repeat at its ends when there are any.
pub(super) fn transport_width((side, main, gap): (f32, f32, f32), modes: bool) -> f32 {
    2.0 * side + main + 2.0 * gap + if modes { 2.0 * (MODE_GAP + mode_side(side)) } else { 0.0 }
}

/// The side of a shuffle or repeat button: as large as previous and next, but not over 40 points, so that they stay beside the transport.
fn mode_side(side: f32) -> f32 {
    side.min(40.0)
}

#[derive(Clone, Copy)]
enum ModeIcon {
    Shuffle,
    Repeat(crate::domain::playmode::Repeat),
}

/// A shuffle or repeat button. On is a filled button with a dot under the glyph, never colour alone; repeat for one track has a 1 in its
/// loop. Shuffle is a switch for a screen reader (its name and whether it is on); repeat is a button whose name says where it is and what a
/// press does. `tip` is that sentence.
#[allow(clippy::too_many_arguments)]
fn mode_button(ui: &mut egui::Ui, centre: egui::Pos2, (side, touch, outward): (f32, f32, f32), key: &str, name: &str, tip: &str, kind: ModeIcon, on: bool, enabled: bool) -> bool {
    let rect = Rect::from_center_size(centre, vec2(side, side));
    // the tap area is as large as a touch target: the button grows it away from the transport, up and down
    let reach = vec2(touch, touch).max(rect.size());
    let hit = Rect::from_center_size(rect.center() + vec2(outward * (reach.x - side) / 2.0, 0.0), reach);
    // (and never past the edge of the column)
    let edge = ui.max_rect();
    let hit = hit.translate(vec2((edge.left() - hit.left()).max(0.0) - (hit.right() - edge.right()).max(0.0), 0.0));
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let r = ui.interact(hit, ui.make_persistent_id(("player-mode", key)), sense);
    let (fill, edge, ink) = match (enabled, on) {
        (false, _) => (INK, DIM, MUTED),
        (true, true) => (PAPER, PAPER, INK),
        (true, false) => (if r.is_pointer_button_down_on() { LINE } else { INK }, EDGE, PAPER),
    };
    let p = ui.painter();
    p.rect(rect, 2, fill, Stroke::new(1.0, edge), StrokeKind::Inside);
    let c = rect.center() - vec2(0.0, 2.0);
    let line = Stroke::new(2.0, ink);
    let head = |x: f32, y: f32, right: bool| {
        let d = if right { 1.0 } else { -1.0 };
        p.add(egui::Shape::convex_polygon(vec![pos2(x, y - 3.5), pos2(x, y + 3.5), pos2(x + 4.5 * d, y)], ink, Stroke::NONE));
    };
    match kind {
        ModeIcon::Shuffle => {
            p.add(egui::Shape::line(vec![pos2(c.x - 9.0, c.y + 5.0), pos2(c.x - 4.0, c.y + 5.0), pos2(c.x + 3.0, c.y - 5.0), pos2(c.x + 6.0, c.y - 5.0)], line));
            p.add(egui::Shape::line(vec![pos2(c.x - 9.0, c.y - 5.0), pos2(c.x - 4.0, c.y - 5.0), pos2(c.x + 3.0, c.y + 5.0), pos2(c.x + 6.0, c.y + 5.0)], line));
            head(c.x + 6.0, c.y - 5.0, true);
            head(c.x + 6.0, c.y + 5.0, true);
        }
        ModeIcon::Repeat(repeat) => {
            p.add(egui::Shape::line(vec![pos2(c.x - 8.0, c.y + 1.0), pos2(c.x - 8.0, c.y - 5.0), pos2(c.x + 4.0, c.y - 5.0)], line));
            head(c.x + 4.0, c.y - 5.0, true);
            p.add(egui::Shape::line(vec![pos2(c.x + 8.0, c.y - 1.0), pos2(c.x + 8.0, c.y + 5.0), pos2(c.x - 4.0, c.y + 5.0)], line));
            head(c.x - 4.0, c.y + 5.0, false);
            if repeat == crate::domain::playmode::Repeat::One {
                p.text(c, egui::Align2::CENTER_CENTER, "1", egui::FontId::monospace(9.0), ink);
            }
        }
    }
    if on && enabled {
        p.circle_filled(pos2(rect.center().x, rect.bottom() - 5.0), 2.0, ink);
    }
    if r.has_focus() && r.focused_via().is_some_and(|v| v != egui::FocusDirection::None) {
        p.rect_stroke(rect.expand(2.0), 2, Stroke::new(2.0, PAPER), StrokeKind::Outside);
    }
    match kind {
        ModeIcon::Shuffle => r.widget_info(|| WidgetInfo::selected(Role::Switch, enabled, on, name)),
        ModeIcon::Repeat(_) => r.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, tip)),
    }
    r.clone().on_hover_text(tip).clicked()
}

fn below_key(m: &Model, compact: bool, rows: usize) -> egui::Id {
    egui::Id::NULL.with(("player-below", m.look as u8, compact, rows, m.progress.is_some(), m.transport.is_some(), m.volume.is_ok(), m.transport.as_ref().is_some_and(|t| t.modes.is_some())))
}

/// The volume: one slider with a minus and a plus (a word that says why when the volume is fixed). What was pressed goes into `r`.
pub(super) fn volume_block(ui: &mut egui::Ui, m: &Model, size: phone_widgets::Size, r: &mut Reply) {
    let gone = m.look == Look::Gone;
    match &m.volume {
        Ok(v) => {
            let mut value = v.value;
            let muted = v.muted;
            let show = move |x: i64| if gone || m.look == Look::Loading { "...".to_string() } else if muted { msg!("window-muted") } else { x.to_string() };
            // the minus and the plus are steps for the window to take by its own rules; the rest is a new level
            let shown_muted = muted && !gone;
            let spoken = if v.grouped { msg!("window-unmute-name-group") } else { msg!("window-unmute-name") };
            let mut unmute = false;
            let button = shown_muted.then_some((spoken.as_str(), &mut unmute));
            let mut mute = false;
            let spoken_mute = match (muted, v.grouped) {
                (true, true) => msg!("window-mute-button-on-group"),
                (true, false) => msg!("window-mute-button-on"),
                (false, true) => msg!("window-mute-name-group"),
                (false, false) => msg!("window-mute-name"),
            };
            let mute_button = (!gone && m.look != Look::Loading).then_some(phone_widgets::MuteButton { spoken: &spoken_mute, muted, tapped: &mut mute });
            let (changed, step) = phone_widgets::slider_stepping_sized(ui, &v.name, &mut value, 0, 100, &show, size, button, mute_button);
            r.unmute = unmute;
            r.mute = mute;
            if changed.changed() {
                r.volume = Some(value);
            }
            r.step = step;
            if muted && !gone {
                sentence(ui, &if v.grouped { msg!("window-muted-tip-group") } else { msg!("window-muted-tip") }, false);
            }
        }
        Err(fixed) => sentence(ui, fixed, false),
    }
}

/// Ask for the next frame while the bars or the progress move: only while something plays on a screen that is shown.
pub(super) fn keep_moving(ctx: &egui::Context, m: &Model, env: Env) {
    let playing = m.moving && !m.stale && m.look != Look::Gone;
    let wait = [bars_repaint(playing, env.on_screen, env.animations), (playing && m.progress.is_some() && env.on_screen).then_some(PROGRESS_EVERY)];
    if let Some(d) = wait.into_iter().flatten().min() {
        ctx.request_repaint_after(d);
    }
}

/// The whole screen. The cover takes the height that is left above everything under it; how tall that is was measured on the frame before.
pub fn show(ui: &mut egui::Ui, m: &Model) -> Reply {
    show_with(ui, m, Env::now())
}

pub fn show_with(ui: &mut egui::Ui, m: &Model, env: Env) -> Reply {
    show_in(ui, m, env, Geo::PHONE)
}

/// The same screen with the sizes of `geo`: the computer's column is this with a smaller cover and no queue icon.
pub(super) fn show_in(ui: &mut egui::Ui, m: &Model, env: Env, geo: Geo) -> Reply {
    let mut r = Reply::default();
    let ctx = ui.ctx().clone();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let compact = compact(ctx.zoom_factor(), ctx.content_rect().width());
        let start = ui.min_rect().top();
        let used = |ui: &egui::Ui| ui.cursor().top() - start;
        header(ui, m, compact, env, geo.queue_icon, &mut r);
        if let Some(g) = &m.group_line {
            sentence(ui, g, true);
        }
        if let Some(lost) = &m.lost {
            sentence(ui, lost, true);
            if wrapped_action(ui, &msg!("window-lost-choose")) {
                r.choose_room = true;
            }
        }
        if let Some((text, bad)) = &m.status {
            sentence(ui, text, *bad);
        }
        // where the notice floats: right under what is above the cover, over the cover's top
        // (at the very large text the title starts there: the notice must not cut its first line)
        let notice_at = pos2(ui.cursor().left(), ui.cursor().top() + if compact { 0.0 } else { 4.0 });
        let notice_width = ui.available_width();
        let gone = m.look == Look::Gone;
        let width = ui.available_width();
        let per = geo.per_row(ui, &m.profiles, compact, width);
        let n_rows = rows(m.profiles.len(), per);
        let key = below_key(m, compact, n_rows);
        // what a song has under the cover that this look has not (progress, transport): the cover is as big as the song's
        let missing = if m.progress.is_none() { TOUCH } else { 0.0 } + if m.transport.is_none() { 4.0 + 64.0 + 8.0 } else { 0.0 } + if m.by.is_empty() || m.look == Look::Tv { 24.0 } else { 0.0 };
        let guess = 330.0 + 56.0 * n_rows as f32;
        let before_cover = ui.cursor().top();
        let mut cover_side_used = 0.0;
        ui.scope(|ui| {
            if gone || m.stale {
                ui.set_opacity(0.45);
            }
            if compact {
                let side = 64.0;
                let (cover, _) = ui.allocate_exact_size(vec2(width, side), Sense::hover());
                plate(ui, Rect::from_min_size(cover.min, vec2(side, side)), m);
                let mut text = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(cover.left() + side + 12.0, cover.top()), pos2(cover.right(), f32::MAX / 4.0))).layout(egui::Layout::top_down(egui::Align::Min)));
                text.spacing_mut().item_spacing.y = 0.0;
                info(&mut text, m, width - side - 12.0, true, false, None, &mut r);
                let bottom = text.min_rect().bottom().max(cover.bottom());
                ui.advance_cursor_after_rect(Rect::from_min_max(cover.min, pos2(cover.right(), bottom)));
                ui.add_space(4.0);
            } else {
                // the phone's page scrolls, so what is left is what the first screenful has; the computer's column never scrolls: it is the column's height
                let left = if geo.queue_icon { ui.clip_rect().height() - used(ui) } else { ui.data(|d| d.get_temp::<f32>(egui::Id::NULL.with("desk-column-height"))).unwrap_or(f32::MAX / 4.0) - used(ui) };
                let below: f32 = ui.data(|d| d.get_temp(key)).unwrap_or(guess);
                let side = geo.cover_side(left, width, below + missing);
                cover_side_used = side;
                let (row, _) = ui.allocate_exact_size(vec2(width, side), Sense::hover());
                if side > 0.0 {
                    plate(ui, Rect::from_center_size(row.center(), vec2(side, side)), m);
                    ui.add_space(12.0);
                }
                info(ui, m, width, false, plate_has_title(m, side) && geo.title.is_none(), geo.title, &mut r);
                ui.add_space(4.0);
            }
        });
        let block_bottom = ui.cursor().top();
        let enabled = m.enabled;
        let mut controls = (ui.cursor().top(), ui.cursor().top());
        ui.add_enabled_ui(enabled, |ui| {
            if let Some(p) = &m.progress {
                if geo.queue_icon {
                    progress(ui, p, compact, &mut r);
                } else {
                    progress_tall(ui, p, compact, geo.size.touch, geo.size.thumb, &mut r);
                }
            }
            if let Some(t) = &m.transport {
                ui.add_space(if compact { 2.0 } else { 4.0 });
                transport_sized(ui, t, geo.transport[compact as usize], &mut r);
                ui.add_space(if compact { 4.0 } else { 8.0 });
            }
            volume_block(ui, m, geo.size, &mut r);
            controls.1 = ui.cursor().top();
            if let Some(t) = &m.transport {
                modes_below(ui, t, geo.transport[compact as usize], &mut r);
            }
            // where the page's first screenful ends must not be in the middle of a row: the space above the rows is what puts it between two
            let pad_key = egui::Id::NULL.with("player-fold-pad");
            let was: f32 = ui.data(|d| d.get_temp(pad_key)).unwrap_or(0.0);
            let room = ui.clip_rect().height() - (ui.cursor().top() + 12.0 - start);
            let pad = if geo.queue_icon { fold_pad(room, n_rows) } else { 0.0 };
            if (pad - was).abs() > 0.5 {
                ui.data_mut(|d| d.insert_temp(pad_key, pad));
                ctx.request_repaint();
            }
            ui.add_space(12.0 + was);
            if geo.profile_label && !m.profiles.is_empty() {
                profile_label(ui);
            }
            if let Some(i) = phone_widgets::profile_buttons_sized(ui, &m.profiles, per, geo.profile.0, geo.profile.1) {
                r.profile = Some(m.profiles[i].clone());
            }
        });
        // what is under the cover, for the next frame
        let below = ui.cursor().top() - before_cover - cover_side_used;
        let old: Option<f32> = ui.data(|d| d.get_temp(key));
        if old.is_none_or(|o| (o - below).abs() > 0.5) {
            ui.data_mut(|d| d.insert_temp(key, below));
            ctx.request_repaint();
        }
        keep_moving(&ctx, m, env);
        if let Some(n) = &m.notice {
            let view = ui.clip_rect();
            // its height from the last frame: where it goes depends on it
            let key = egui::Id::NULL.with("player-notice-height");
            let height: f32 = ui.data(|d| d.get_temp(key)).unwrap_or(TOUCH + 8.0);
            let natural = pos2(notice_at.x, notice_at.y.max(view.top()));
            // the page scrolled: the notice stays in view, but never on the progress, the transport or the volume. Under the bar of the page, at
            // its foot, it covers the profiles at worst.
            let low = pos2(notice_at.x, (view.bottom() - height).max(view.top()));
            let keep_clear = (controls.0 < controls.1).then(|| Rect::from_min_max(pos2(view.left(), controls.0), pos2(view.right(), controls.1)));
            let at = notice_place(&[natural, low], notice_width, height, keep_clear);
            // the block under the notice is covered whole at the very large text: its lines are small and a cut one would be read as a mistake
            let cover_it = if compact && at == natural { (block_bottom - at.y).max(0.0) } else { 0.0 };
            let h = notice_over(&ctx, NoticePlace { at, width: notice_width, view, at_least: cover_it }, n, (m.undo_offered, m.undo_enabled), &mut r);
            if (h - height).abs() > 0.5 {
                ui.data_mut(|d| d.insert_temp(key, h));
                ctx.request_repaint();
            }
        }
    });
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::gui::phone::narrow;

    #[test]
    fn the_computers_cover_shrinks_and_goes_when_the_column_is_short() {
        let side = |left: f32| Geo::DESK.cover_side(left, 264.0, 0.0);
        assert_eq!(side(900.0), 264.0, "never more than its most");
        assert_eq!(side(200.0), 200.0);
        assert_eq!(side(96.0), 96.0);
        assert_eq!(side(70.0), 70.0, "smaller than its least while there is room for half of it");
        assert_eq!(side(48.0), 48.0);
        assert_eq!(side(47.0), 0.0, "and gone when there is not");
        assert_eq!(side(-300.0), 0.0, "the column scrolls instead");
        assert_eq!(Geo::DESK.cover_side(500.0, 100.0, 0.0), 100.0, "never wider than the column");
        assert_eq!(Geo::PHONE.cover_side(100.0, 400.0, 300.0), 160.0, "the phone's cover keeps its least");
    }

    #[test]
    fn the_cover_takes_what_is_left_and_stays_between_160_and_360_and_inside_the_width() {
        // what is left above the blocks under it
        assert_eq!(cover_side(600.0, 400.0, 300.0), 300.0);
        assert_eq!(cover_side(900.0, 400.0, 300.0), 360.0, "never more than about 360");
        assert_eq!(cover_side(900.0, 300.0, 300.0), 300.0, "never wider than the page");
        assert_eq!(cover_side(400.0, 400.0, 300.0), 160.0, "never under 160, the page scrolls instead");
        assert_eq!(cover_side(-50.0, 400.0, 300.0), 160.0);
        // each row of own profiles takes 56 from the cover
        let at = |rows: usize| cover_side(600.0, 400.0, 300.0 + 56.0 * rows as f32);
        assert_eq!((at(0), at(1), at(2)), (300.0, 244.0, 188.0));
        assert_eq!(at(3), 160.0, "and the floor holds");
    }

    #[test]
    fn the_foot_of_the_first_screenful_falls_between_two_rows_of_profiles() {
        let pitch = TOUCH + PROFILE_GAP;
        // everything fits: nothing is added
        assert_eq!(fold_pad(300.0, 4), 0.0);
        assert_eq!(fold_pad(0.0, 3), 0.0);
        assert_eq!(fold_pad(100.0, 0), 0.0);
        // it does not fit: the rows end up either wholly above the foot or wholly below it
        for room in [60.0, 99.0, 100.0, 120.0, 150.0, 200.0, 233.5, 300.0] {
            let rows = 9;
            let pad = fold_pad(room, rows);
            assert!((0.0..pitch).contains(&pad), "{room}: {pad}");
            for k in 0..rows {
                let (top, bottom) = (pad + k as f32 * pitch, pad + k as f32 * pitch + TOUCH);
                assert!(bottom <= room + 0.001 || top >= room - 0.001, "room {room}, pad {pad}: row {k} ({top}..{bottom}) is cut by the foot");
            }
        }
    }

    #[test]
    fn rows_of_four_and_two_in_very_large_text() {
        assert_eq!((rows(4, 4), rows(5, 4), rows(0, 4), rows(8, 4), rows(9, 4)), (1, 2, 0, 2, 3));
        assert_eq!((per_row(false, 316.0), per_row(true, 316.0), per_row(false, 233.0)), (4, 2, 2));
        assert!(compact(1.5, 360.0) && compact(2.0, 180.0) && compact(1.0, 280.0));
        assert!(!compact(1.0, 360.0) && !compact(1.3, 320.0));
    }

    #[test]
    fn own_names_that_do_not_fit_four_to_a_row_go_two_to_a_row_and_keep_their_whole_name() {
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let mut m = song();
        m.profiles = ["Sunday morning", "Sunday evening", "Film", "Late"].map(String::from).to_vec();
        let (out, _) = settled(&window, 316.0, 800.0, &m);
        let tree = tree_of(&out);
        let at = |name: &str| at_of(&tree, name);
        // two to a row: the first two names are on one row, the next two under them
        assert_eq!(at("Sunday morning").y0, at("Sunday evening").y0);
        assert!(at("Film").y0 > at("Sunday morning").y1, "Film is on the second row");
        let shown = texts(&out).into_iter().map(|(t, _)| t).collect::<Vec<_>>();
        assert!(shown.iter().any(|t| t == "Sunday morning") && shown.iter().any(|t| t == "Sunday evening"), "the names are drawn whole: {shown:?}");
        // short names stay four to a row
        let (out, _) = settled(&window, 316.0, 800.0, &song());
        let tree = tree_of(&out);
        assert_eq!(at_of(&tree, "Film").y0, at_of(&tree, "Party").y0);
    }
    fn at_of(tree: &[(egui::accesskit::NodeId, egui::accesskit::Node)], name: &str) -> egui::accesskit::Rect {
        tree.iter().find(|(_, n)| n.label() == Some(name)).and_then(|(_, n)| n.bounds()).unwrap_or_else(|| panic!("{name}"))
    }

    #[test]
    fn the_bars_ask_for_a_new_frame_only_while_something_plays_on_a_screen_that_is_shown_with_animations_on() {
        assert_eq!(bars_repaint(true, true, true), Some(BARS_EVERY));
        for (playing, shown, animations) in [(false, true, true), (true, false, true), (true, true, false), (false, false, false)] {
            assert_eq!(bars_repaint(playing, shown, animations), None, "playing {playing}, shown {shown}, animations {animations}");
        }
        assert!(BARS_EVERY >= Duration::from_millis(100), "a low rate: at most 10 frames a second");
    }

    #[test]
    fn the_bars_stand_as_the_icon_when_still_and_change_over_time_when_moving() {
        assert_eq!(bar_heights(0.0, false), bar_heights(7.3, false));
        assert_eq!(bar_heights(0.0, false), [0.29, 0.64, 1.0, 0.46, 0.18]);
        assert_ne!(bar_heights(0.0, true), bar_heights(0.3, true));
        assert!(bar_heights(1.7, true).iter().all(|h| (0.1..=1.0).contains(h)));
    }

    #[test]
    fn a_notice_is_gone_after_8_seconds_and_not_before() {
        let t = Instant::now();
        let n = Notice::new("Film".into(), t);
        assert_eq!(n.left(t), Some(NOTICE_FOR));
        assert!(n.left(t + Duration::from_millis(7999)).is_some());
        assert_eq!(n.left(t + NOTICE_FOR), None);
        assert_eq!(n.left(t + Duration::from_secs(60)), None);
    }

    #[test]
    fn the_look_follows_the_speaker_in_this_order() {
        assert_eq!(look_of(true, true, true, true), Look::Gone, "a speaker that went away wins");
        assert_eq!(look_of(true, false, false, false), Look::Gone);
        assert_eq!(look_of(false, false, true, true), Look::Loading);
        assert_eq!(look_of(false, true, true, true), Look::Tv);
        assert_eq!(look_of(false, true, false, true), Look::Song);
        assert_eq!(look_of(false, true, false, false), Look::Nothing);
    }

    fn song() -> Model {
        Model {
            look: Look::Song,
            room: "Living Room".into(),
            group_line: None,
            lost: None,
            status: None,
            notice: None,
            undo_enabled: true,
            undo_offered: true,
            title: "Evening Drive".into(),
            by: "The Lantern Club".into(),
            source_line: "Spotify".into(),
            alert: None,
            cover: None,
            progress: Some(Progress { fraction: 0.3, position: "1:04".into(), length: "3:12".into(), seek: true }),
            transport: Some(Transport { previous: true, next: true, playing: true, modes: None }),
            volume: Ok(Volume { name: "Volume".into(), value: 22, muted: false, grouped: false }),
            profiles: ["Film", "Music", "Late", "Party"].map(String::from).to_vec(),
            moving: true,
            stale: false,
            enabled: true,
            tv_check: None,
            tv_check_open: false,
        }
    }

    const ENV: Env = Env { animations: true, on_screen: true };

    /// One frame with the shapes kept, so colours can be looked at; the tree is on for a screen reader.
    fn drawn(window: &narrow::Window, width: f32, height: f32, events: Vec<egui::Event>, m: &Model) -> (egui::FullOutput, Reply) {
        drawn_in(window, width, height, events, m, ENV, None)
    }

    fn drawn_in(window: &narrow::Window, width: f32, height: f32, events: Vec<egui::Event>, m: &Model, env: Env, time: Option<f64>) -> (egui::FullOutput, Reply) {
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(width, height))), events, time, ..Default::default() };
        let mut reply = None;
        let mut out = window.context().run_ui(input, |ui| {
            crate::ui::gui::phone::touch_spacing(ui.spacing_mut());
            reply = Some(show_with(ui, m, env));
        });
        out.textures_delta.clear();
        (out, reply.unwrap())
    }

    fn settled(window: &narrow::Window, width: f32, height: f32, m: &Model) -> (egui::FullOutput, Reply) {
        let mut last = drawn(window, width, height, vec![], m);
        for _ in 0..3 {
            last = drawn(window, width, height, vec![], m);
        }
        last
    }

    /// Every filled rectangle of one colour, as drawn.
    fn filled(out: &egui::FullOutput, colour: egui::Color32) -> Vec<Rect> {
        fn walk(s: &egui::epaint::Shape, colour: egui::Color32, into: &mut Vec<Rect>) {
            match s {
                egui::epaint::Shape::Rect(r) if r.fill == colour => into.push(r.rect),
                egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, colour, into)),
                _ => {}
            }
        }
        let mut into = Vec::new();
        out.shapes.iter().for_each(|c| walk(&c.shape, colour, &mut into));
        into
    }

    #[test]
    fn the_progress_at_0_00_has_no_white_fill_beside_the_thumb_and_at_a_later_point_it_stops_at_the_thumb() {
        let window = narrow::Window::new();
        // the rails are 4 high; the thumb is 12 by 28 (the phone's)
        let rails = |out: &egui::FullOutput| filled(out, PAPER).into_iter().filter(|r| (r.height() - 4.0).abs() < 0.01 && r.width() > 1.0).collect::<Vec<_>>();
        let mut m = song();
        // (the volume at its lowest too: a slider at its lowest value has no fill either)
        m.volume = Ok(Volume { name: "Volume".into(), value: 0, muted: false, grouped: false });
        m.progress = Some(Progress { fraction: 0.0, position: "0:00".into(), length: "3:12".into(), seek: true });
        let (out, _) = settled(&window, 360.0, 800.0, &m);
        assert!(rails(&out).is_empty(), "nothing filled at the start: {:?}", rails(&out));
        m.progress = Some(Progress { fraction: 0.5, position: "1:36".into(), length: "3:12".into(), seek: true });
        let (out, _) = settled(&window, 360.0, 800.0, &m);
        let thumb = filled(&out, PAPER).into_iter().find(|r| (r.width() - 12.0).abs() < 0.01 && (r.height() - 28.0).abs() < 0.01).expect("the thumb");
        let fill = rails(&out);
        assert_eq!(fill.len(), 1, "{fill:?}");
        assert!((fill[0].right() - thumb.left()).abs() < 0.01, "the fill ends where the thumb starts: {:?} {thumb:?}", fill[0]);
    }

    fn uses(shape: &egui::epaint::Shape, colour: egui::Color32) -> bool {
        use egui::epaint::Shape;
        match shape {
            Shape::Rect(r) => r.fill == colour || r.stroke.color == colour,
            Shape::Path(p) => p.fill == colour || p.stroke.color == egui::epaint::ColorMode::Solid(colour),
            Shape::LineSegment { stroke, .. } => stroke.color == colour,
            Shape::Circle(c) => c.fill == colour || c.stroke.color == colour,
            Shape::Text(t) => t.override_text_color == Some(colour) || t.galley.job.sections.iter().any(|s| s.format.color == colour),
            Shape::Vec(v) => v.iter().any(|s| uses(s, colour)),
            _ => false,
        }
    }

    fn blue_shapes(out: &egui::FullOutput) -> usize {
        out.shapes.iter().filter(|c| uses(&c.shape, ACCENT)).count()
    }

    #[test]
    fn blue_is_the_play_button_while_it_plays_and_nothing_at_all_when_it_does_not() {
        let window = narrow::Window::new();
        let mut m = song();
        let (out, _) = settled(&window, 400.0, 700.0, &m);
        assert!(blue_shapes(&out) >= 1, "the button of a song that plays is blue");
        // the one blue thing is the button: remove the progress, the volume and the profiles and it is still the same count
        let playing = blue_shapes(&out);
        m.transport.as_mut().unwrap().playing = false;
        m.moving = false;
        let (out, _) = settled(&window, 400.0, 700.0, &m);
        assert_eq!(blue_shapes(&out), 0, "paused: no blue anywhere");
        // and for the other looks
        for look in ["tv", "nothing", "loading", "gone", "muted", "own", "lowbattery", "notice"] {
            let mut m = song();
            m.transport.as_mut().unwrap().playing = false;
            m.moving = false;
            look_for_picture(&mut m, &[look.to_string()]);
            let (out, _) = settled(&window, 400.0, 700.0, &m);
            assert_eq!(blue_shapes(&out), 0, "{look}: no blue");
        }
        assert!(playing <= 3, "the play button is painted in a few shapes, not all over the page: {playing}");
    }

    #[test]
    fn while_it_plays_the_window_is_drawn_again_soon_and_when_paused_never() {
        let window = narrow::Window::new();
        let mut m = song();
        m.progress = None;
        let wait = |out: &egui::FullOutput| out.viewport_output.values().map(|v| v.repaint_delay).min().unwrap();
        let (out, _) = settled(&window, 400.0, 700.0, &m);
        assert!(wait(&out) <= BARS_EVERY, "playing: the bars ask again within {BARS_EVERY:?}, asked {:?}", wait(&out));
        m.moving = false;
        m.transport.as_mut().unwrap().playing = false;
        let (out, _) = settled(&window, 400.0, 700.0, &m);
        assert!(wait(&out) > Duration::from_secs(60), "paused: nothing is asked for, but {:?} was", wait(&out));
    }

    #[test]
    fn icons_have_spoken_names_and_a_profile_has_its_whole_name() {
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let mut m = song();
        m.profiles.push("A profile with a name that is far too long to fit its button".into());
        let (out, _) = settled(&window, 400.0, 900.0, &m);
        let names: Vec<String> = out.platform_output.accesskit_update.as_ref().unwrap().nodes.iter().filter(|(_, n)| n.role() == egui::accesskit::Role::Button).filter_map(|(_, n)| n.label().map(str::to_string)).collect();
        for want in [msg!("window-strip-previous"), msg!("window-strip-pause"), msg!("window-strip-next"), msg!("window-phone-queue"), "A profile with a name that is far too long to fit its button".to_string(), "Film".to_string()] {
            assert!(names.contains(&want), "{want:?} is not a button for a screen reader: {names:?}");
        }
    }

    #[test]
    fn a_tap_on_a_profile_the_transport_the_room_and_the_queue_say_what_was_pressed() {
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let m = song();
        let (out, _) = settled(&window, 400.0, 900.0, &m);
        let tree = out.platform_output.accesskit_update.unwrap().nodes;
        let centre = |name: &str| {
            let b = tree.iter().find(|(_, n)| n.label() == Some(name)).and_then(|(_, n)| n.bounds()).unwrap_or_else(|| panic!("{name}"));
            egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32)
        };
        let tap = |at: egui::Pos2| -> Reply {
            let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            let _ = drawn(&window, 400.0, 900.0, vec![egui::Event::PointerMoved(at)], &m);
            let _ = drawn(&window, 400.0, 900.0, vec![button(true)], &m);
            drawn(&window, 400.0, 900.0, vec![button(false)], &m).1
        };
        assert_eq!(tap(centre("Music")).profile.as_deref(), Some("Music"));
        assert!(tap(centre(&msg!("window-strip-pause"))).toggle);
        assert!(tap(centre(&msg!("window-strip-next"))).next);
        assert!(tap(centre(&msg!("window-strip-previous"))).previous);
        assert!(tap(centre(&msg!("window-phone-queue"))).queue);
        assert!(tap(centre("Living Room")).rooms);
        // a tap beside everything does nothing
        let r = tap(egui::pos2(380.0, 500.0));
        assert!(!r.toggle && r.profile.is_none() && !r.queue);
    }

    fn texts(out: &egui::FullOutput) -> Vec<(String, egui::Vec2)> {
        fn walk(s: &egui::epaint::Shape, into: &mut Vec<(String, egui::Vec2)>) {
            match s {
                egui::epaint::Shape::Text(t) => into.push((t.galley.text().to_string(), t.galley.size())),
                egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, into)),
                _ => {}
            }
        }
        let mut into = Vec::new();
        out.shapes.iter().for_each(|c| walk(&c.shape, &mut into));
        into
    }

    #[test]
    fn the_name_in_the_notice_is_never_cut_even_when_it_is_long_and_the_room_is_small() {
        let window = narrow::Window::new();
        for said in ["Geluid staat nu op Zondagochtend met de hele familie.", "Sound changed to Friends round for the long Sunday morning."] {
            let mut m = song();
            m.notice = Some(said.into());
            let (out, _) = settled(&window, 240.0, 520.0, &m);
            // (240 points is a phone of 360 at the largest text size: Undo goes under the sentence there, and the sentence has the width)
            let text = texts(&out).into_iter().find(|(t, _)| t.contains("hele familie") || t.contains("Sunday morning")).expect("the notice is drawn");
            assert_eq!(text.0, said, "all of it, no dots");
            assert!(text.1.y > 17.0 && text.1.x > 100.0, "it takes more than one line, and a whole line is wide at this width: {:?}", text.1);
        }
    }

    /// Every drawn text with its place.
    fn placed_texts(out: &egui::FullOutput) -> Vec<(String, Rect)> {
        fn walk(s: &egui::epaint::Shape, into: &mut Vec<(String, Rect)>) {
            match s {
                egui::epaint::Shape::Text(t) => into.push((t.galley.text().to_string(), Rect::from_min_size(t.pos, t.galley.size()))),
                egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, into)),
                _ => {}
            }
        }
        let mut into = Vec::new();
        out.shapes.iter().for_each(|s| walk(&s.shape, &mut into));
        into
    }

    #[test]
    fn the_notice_stays_inside_the_page_also_when_scrolled_and_cuts_no_line_of_the_text_under_it() {
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let said = "Sound changed to Film.";
        let mut m = song();
        m.notice = Some(said.into());
        m.title = "Evening Drive and the Long Way Home".into();
        m.by = "The Lantern Club".into();
        let (width, view_height) = (240.0, 300.0);
        for offset in [0.0, 90.0, 400.0] {
            let mut out = None;
            for _ in 0..4 {
                let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 600.0))), ..Default::default() };
                let mut one = window.context().run_ui(input, |ui| {
                    crate::ui::gui::phone::touch_spacing(ui.spacing_mut());
                    // the page is a scroll area that shows the top 300 points, 50 points down from the top of the window, as it is on the phone
                    ui.add_space(50.0);
                    egui::ScrollArea::vertical().max_height(view_height).vertical_scroll_offset(offset).show(ui, |ui| {
                        show_with(ui, &m, ENV);
                    });
                });
                one.textures_delta.clear();
                out = Some(one);
            }
            let out = out.unwrap();
            let tree = tree_of(&out);
            let b = tree.iter().find(|(_, n)| n.label() == Some(said)).and_then(|(_, n)| n.bounds()).expect("the notice is in the tree");
            let (top, bottom) = (50.0, 50.0 + view_height);
            assert!(b.y0 as f32 >= top - 0.5 && b.y1 as f32 <= bottom + 0.5, "scrolled {offset}: the notice is at {}..{} and the page at {top}..{bottom}", b.y0, b.y1);
            // no text that is partly under the notice: it is under it whole or not at all
            for (text, r) in placed_texts(&out) {
                if text == said || text == msg!("window-undo") {
                    continue;
                }
                let under = r.top() < b.y1 as f32 - 0.5 && r.bottom() > b.y0 as f32 + 0.5;
                if under && r.top() < b.y1 as f32 - 0.5 {
                    assert!(r.bottom() <= b.y1 as f32 + 0.5 && r.top() >= b.y0 as f32 - 0.5 || r.top() < top, "scrolled {offset}: {text:?} at {}..{} sticks out of the notice at {}..{}", r.top(), r.bottom(), b.y0, b.y1);
                }
            }
        }
    }

    #[test]
    fn a_title_an_artist_and_a_source_that_are_too_long_stay_inside_the_width() {
        let window = narrow::Window::new();
        let mut m = song();
        // a picture, so the title is a line of its own and not on the plate
        m.cover = Some(egui::TextureId::Managed(0));
        m.title = "Evening".repeat(14);
        m.by = "TheLanternClub".repeat(9);
        m.source_line = "Spotify".repeat(12);
        for width in [316.0, 240.0] {
            let (out, _) = settled(&window, width, 700.0, &m);
            let shown = placed_texts(&out);
            let long: Vec<_> = shown.iter().filter(|(t, _)| t.starts_with("Evening") || t.starts_with("TheLantern") || t.to_lowercase().starts_with("spotify")).collect();
            assert!(long.len() >= 3, "{width}: the long texts are drawn: {shown:?}");
            for (text, r) in long {
                assert!(r.right() <= width + 0.5, "{width}: {text:?} reaches {} and the window ends at {width}", r.right());
            }
        }
    }

    #[test]
    fn at_the_largest_text_nothing_playing_says_one_sentence_and_the_volume_stays_in_view() {
        let hint = msg!("window-play-idle-hint");
        let mut m = song();
        m.look = Look::Nothing;
        m.title.clear();
        m.by.clear();
        m.source_line.clear();
        m.progress = None;
        m.transport = None;
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let said = |width: f32, zoom: f32| {
            window.context().set_zoom_factor(zoom);
            let (out, _) = settled(&window, width, 520.0, &m);
            let all = texts(&out).into_iter().map(|(t, _)| t).collect::<Vec<_>>().join(" ");
            let volume = tree_of(&out).iter().find(|(_, n)| n.label() == Some(msg!("window-slider-lower", name = "Volume").as_str())).and_then(|(_, n)| n.bounds()).map(|b| b.y1);
            window.context().set_zoom_factor(1.0);
            (all.contains(&hint), volume)
        };
        assert!(said(316.0, 1.0).0, "at the usual size both sentences are there");
        let (has, volume) = said(240.0, 1.5);
        assert!(!has, "at the largest text the second sentence is left out");
        assert!(volume.is_some_and(|y| y <= (780.0 - 49.0 - 24.0) / 1.5 - 56.0), "the volume row is in view: {volume:?}");
    }

    #[test]
    fn a_notice_without_an_undo_step_has_no_undo_and_says_what_changed() {
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let said = "Sound changed to Film.";
        for (offered, width) in [(true, 316.0), (false, 316.0), (false, 240.0)] {
            let mut m = song();
            m.notice = Some(said.into());
            m.undo_offered = offered;
            let (out, _) = settled(&window, width, 700.0, &m);
            let tree = tree_of(&out);
            assert!(tree.iter().any(|(_, n)| n.label() == Some(said)), "the notice is there");
            let undo = tree.iter().any(|(_, n)| n.label() == Some(msg!("window-undo").as_str()));
            assert_eq!(undo, offered, "Undo is there only when the profile left a step (width {width})");
        }
    }

    #[test]
    fn the_tv_picture_says_the_format_where_the_source_stood() {
        let mut m = song();
        m.source_line = "queue  Trueplay on".into();
        look_for_picture(&mut m, &["tv".to_string()]);
        assert_eq!(m.source_line, "Dolby Atmos  Trueplay on");
    }

    #[test]
    fn the_letters_on_a_small_plate_stay_inside_it() {
        let window = narrow::Window::new();
        let mut m = song();
        m.title = "Wide Wonderful".into();
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(300.0, 300.0))), ..Default::default() };
        let mut out = window.context().run_ui(input, |ui| plate(ui, Rect::from_min_size(pos2(10.0, 10.0), vec2(64.0, 64.0)), &m));
        out.textures_delta.clear();
        let initials = texts(&out).into_iter().find(|(t, _)| t == "WW").expect("the letters are drawn");
        assert!(initials.1.x <= 64.0 - 12.0 + 0.5, "inside the plate: {:?}", initials.1);
    }

    #[test]
    fn the_notice_is_heard_by_a_screen_reader_and_undo_beside_it_works() {
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let mut m = song();
        let said = msg!("window-profile-changed", name = "Film");
        m.notice = Some(said.clone());
        let (out, _) = settled(&window, 400.0, 900.0, &m);
        let tree = out.platform_output.accesskit_update.unwrap().nodes;
        let node = tree.iter().map(|(_, n)| n).find(|n| n.label() == Some(said.as_str())).expect("the notice is in the tree");
        assert_eq!(node.role(), egui::accesskit::Role::Status);
        assert_eq!(node.live(), Some(egui::accesskit::Live::Polite), "it is read out when it comes");
        let b = tree.iter().find(|(_, n)| n.label() == Some(msg!("window-undo").as_str())).and_then(|(_, n)| n.bounds()).expect("Undo is beside it");
        let at = egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        let _ = drawn(&window, 400.0, 900.0, vec![egui::Event::PointerMoved(at)], &m);
        let _ = drawn(&window, 400.0, 900.0, vec![button(true)], &m);
        assert!(drawn(&window, 400.0, 900.0, vec![button(false)], &m).1.undo);
        // without a notice there is no Undo on Playing at all
        let (out, _) = settled(&window, 400.0, 900.0, &song());
        let tree = out.platform_output.accesskit_update.unwrap().nodes;
        assert!(!tree.iter().any(|(_, n)| n.label() == Some(msg!("window-undo").as_str())));
    }

    fn page_height(window: &narrow::Window, width: f32, height: f32, m: &Model) -> f32 {
        let mut y = 0.0;
        for _ in 0..4 {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(width, height))), ..Default::default() };
            window.context().run_ui(input, |ui| {
                crate::ui::gui::phone::touch_spacing(ui.spacing_mut());
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    show(ui, m);
                    y = ui.min_rect().height();
                });
            }).textures_delta.clear();
        }
        y
    }

    #[test]
    fn nothing_scrolls_with_none_or_a_row_of_own_profiles_and_a_page_of_many_may() {
        let window = narrow::Window::new();
        // the page is 860 less the status bar (49), the bar (56) and the gesture bar (24): the window of the player
        let height = 860.0 - 49.0 - 56.0 - 24.0;
        for own in [0usize, 4] {
            let mut m = song();
            m.profiles.extend((0..own).map(|i| format!("Own {i}")));
            let used = page_height(&window, 356.0 + 44.0, height, &m);
            assert!(used <= height + 0.5, "{own} own profiles: the page is {used} tall in {height}");
            assert!(used >= height - 30.0, "{own} own profiles: the cover takes what is left, not less: {used} of {height}");
        }
        let mut many = song();
        many.profiles.extend((0..40).map(|i| format!("Own {i}")));
        assert!(page_height(&window, 400.0, height, &many) > height, "with many of them the page scrolls");
    }

    #[test]
    fn at_the_largest_text_on_a_small_phone_pause_is_in_view_without_scrolling() {
        use crate::ui::gui::phone;
        let window = narrow::Window::sized(2.0);
        window.context().set_zoom_factor(phone::layout_zoom_for(2.0));
        window.context().enable_accesskit();
        let (w, h) = (360.0 / 1.5, 780.0 / 1.5);
        // the screen without the status bar, the gesture strip and the bar (which is 56 points, whatever the zoom)
        let in_view = (780.0 - 49.0 - 24.0) / 1.5 - 56.0;
        let mut model = song();
        model.by = "The Lantern Club - Night Shift, with a long list of guests".to_string();
        model.title = "Evening Drive and the Long Way Home".to_string();
        model.source_line = "Spotify Connect  Trueplay on".to_string();
        let (out, _) = settled(&window, w, h, &model);
        let tree = out.platform_output.accesskit_update.unwrap().nodes;
        let b = tree.iter().find(|(_, n)| n.label() == Some(msg!("window-strip-pause").as_str())).and_then(|(_, n)| n.bounds()).expect("pause");
        assert!(b.y1 as f32 <= in_view, "the pause button ends at {} and the page at {in_view}", b.y1);
        // the volume row is in view too: the slider, the minus and the plus, none of them under the bar
        let volume = song().volume.unwrap().name;
        for name in [msg!("window-slider-lower", name = volume.clone()), msg!("window-slider-higher", name = volume)] {
            let b = tree.iter().find(|(_, n)| n.label() == Some(name.as_str())).and_then(|(_, n)| n.bounds()).unwrap_or_else(|| panic!("{name}"));
            assert!(b.y1 as f32 <= in_view, "{name} ends at {} and the page at {in_view}", b.y1);
        }
        // the cover is small, beside the title
        assert!(tree.iter().all(|(_, n)| n.bounds().is_none_or(|b| (b.x1 as f32) <= w + 1.0)), "nothing is wider than the window");
        window.context().set_zoom_factor(1.0);
    }
    fn with_modes(shuffle: bool, repeat: crate::domain::playmode::Repeat) -> Model {
        let mut m = song();
        m.transport.as_mut().unwrap().modes = Some(ModeButtons { shuffle: Some(shuffle), repeat: Some(repeat) });
        m
    }

    #[test]
    fn shuffle_and_repeat_are_named_with_their_state_have_a_touch_sized_tap_area_and_each_tap_asks_for_one_change() {
        use crate::domain::playmode::{Change, Repeat};
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let m = with_modes(true, Repeat::All);
        let (out, none) = settled(&window, 360.0, 780.0, &m);
        assert!(none.mode.is_none() && !none.mute);
        let tree = tree_of(&out);
        let repeat = msg!("window-repeat-tip", repeat = "all");
        let node = |name: &str| tree.iter().find(|(_, n)| n.label() == Some(name)).map(|(_, n)| n.clone()).unwrap_or_else(|| panic!("{name} is not there"));
        // shuffle is a switch that says it is on; repeat is a button whose name says where it is and what a press does
        assert_eq!(node(&msg!("window-shuffle")).role(), egui::accesskit::Role::Switch);
        assert_eq!(node(&msg!("window-shuffle")).toggled(), Some(egui::accesskit::Toggled::True));
        assert_eq!(node(&repeat).role(), egui::accesskit::Role::Button);
        let b = node(&repeat).bounds().unwrap();
        assert!(b.width() >= 44.0 && b.height() >= 44.0, "a tap area of {} by {}", b.width(), b.height());
        // a tap changes one thing
        let at = centre_of(&tree, &msg!("window-shuffle"));
        let press = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        drawn(&window, 360.0, 780.0, vec![egui::Event::PointerMoved(at)], &m);
        drawn(&window, 360.0, 780.0, vec![press(true)], &m);
        let (_, reply) = drawn(&window, 360.0, 780.0, vec![press(false)], &m);
        assert_eq!(reply.mode, Some(Change::Shuffle(false)));
    }

    #[test]
    fn shuffle_and_repeat_that_are_on_are_white_with_a_dark_sign_and_never_blue() {
        let window = narrow::Window::new();
        let mut m = with_modes(true, crate::domain::playmode::Repeat::One);
        m.transport.as_mut().unwrap().playing = false;
        m.moving = false;
        let (out, _) = settled(&window, 400.0, 700.0, &m);
        assert_eq!(blue_shapes(&out), 0, "paused with both on: no blue anywhere");
        // both buttons are filled in the white of a chosen option
        let whites = filled(&out, PAPER).into_iter().filter(|r| r.width() < 44.0 && r.width() > 30.0 && r.height() < 44.0).count();
        assert_eq!(whites, 2, "shuffle and repeat are white squares");
    }

    #[test]
    fn a_speaker_that_has_no_modes_shows_no_shuffle_and_no_repeat_and_a_play_mode_we_do_not_know_shows_them_off() {
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let (out, _) = settled(&window, 360.0, 780.0, &song());
        let tree = tree_of(&out);
        assert!(tree.iter().all(|(_, n)| n.label() != Some(msg!("window-shuffle").as_str())), "no shuffle without modes");
        let mut odd = song();
        odd.transport.as_mut().unwrap().modes = Some(ModeButtons { shuffle: None, repeat: None });
        let (out, _) = settled(&window, 360.0, 780.0, &odd);
        let tree = tree_of(&out);
        let at = centre_of(&tree, &msg!("window-shuffle"));
        let press = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        for events in [vec![egui::Event::PointerMoved(at)], vec![press(true)]] {
            drawn(&window, 360.0, 780.0, events, &odd);
        }
        let (_, reply) = drawn(&window, 360.0, 780.0, vec![press(false)], &odd);
        assert!(reply.mode.is_none(), "a play mode we do not know is never overwritten by a tap");
    }

    #[test]
    fn at_the_largest_text_shuffle_and_repeat_come_after_the_volume_so_the_volume_stays_in_view() {
        let window = narrow::Window::sized(2.0);
        window.context().set_zoom_factor(crate::ui::gui::phone::layout_zoom_for(2.0));
        window.context().enable_accesskit();
        let m = with_modes(false, crate::domain::playmode::Repeat::Off);
        let (out, _) = settled(&window, 360.0 / 1.5, 780.0 / 1.5, &m);
        let tree = tree_of(&out);
        let volume = tree.iter().find(|(_, n)| n.label() == Some(msg!("window-slider-higher", name = song().volume.unwrap().name).as_str())).and_then(|(_, n)| n.bounds()).unwrap();
        let shuffle = tree.iter().find(|(_, n)| n.label() == Some(msg!("window-shuffle").as_str())).and_then(|(_, n)| n.bounds()).unwrap();
        assert!(shuffle.y0 >= volume.y1, "shuffle starts at {} and the volume ends at {}", shuffle.y0, volume.y1);
        window.context().set_zoom_factor(1.0);
    }

    fn tree_of(out: &egui::FullOutput) -> Vec<(egui::accesskit::NodeId, egui::accesskit::Node)> {
        out.platform_output.accesskit_update.as_ref().expect("the tree is on").nodes.clone()
    }

    fn centre_of(tree: &[(egui::accesskit::NodeId, egui::accesskit::Node)], name: &str) -> egui::Pos2 {
        let b = tree.iter().find(|(_, n)| n.label() == Some(name)).and_then(|(_, n)| n.bounds()).unwrap_or_else(|| panic!("{name} is not there"));
        pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32)
    }

    fn tap_in(window: &narrow::Window, m: &Model, at: egui::Pos2) -> Reply {
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        let _ = drawn(window, 400.0, 900.0, vec![egui::Event::PointerMoved(at)], m);
        let _ = drawn(window, 400.0, 900.0, vec![button(true)], m);
        drawn(window, 400.0, 900.0, vec![button(false)], m).1
    }

    /// The painted rectangles of the mark's five bars (the header's left end).
    fn bar_rects(out: &egui::FullOutput) -> Vec<Rect> {
        fn walk(s: &egui::epaint::Shape, into: &mut Vec<Rect>) {
            match s {
                egui::epaint::Shape::Rect(r) if r.fill == PAPER && r.rect.left() < 40.0 && r.rect.top() < 60.0 && r.rect.width() < 8.0 => into.push(r.rect),
                egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, into)),
                _ => {}
            }
        }
        let mut into = Vec::new();
        out.shapes.iter().for_each(|c| walk(&c.shape, &mut into));
        into
    }

    #[test]
    fn the_bars_are_drawn_still_unless_something_plays_the_read_is_fresh_the_speaker_is_there_and_the_phone_allows_it() {
        let window = narrow::Window::new();
        let at = |m: &Model, env: Env, t: f64| bar_rects(&drawn_in(&window, 400.0, 700.0, vec![], m, env, Some(t)).0);
        let m = song();
        let (a, b) = (at(&m, ENV, 1.0), at(&m, ENV, 1.37));
        assert_eq!(a.len(), 5);
        assert_ne!(a, b, "playing: the bars move with time");
        let still = |m: &Model, env: Env, what: &str| {
            let (a, b) = (at(m, env, 1.0), at(m, env, 1.37));
            assert_eq!(a.len(), 5, "{what}");
            assert_eq!(a, b, "{what}: the bars stand still");
        };
        still(&m, Env { animations: false, ..ENV }, "the phone has animations off");
        let mut paused = song();
        paused.moving = false;
        still(&paused, ENV, "paused");
        let mut stale = song();
        stale.stale = true;
        still(&stale, ENV, "the read is stale");
        // (a speaker that is gone has no mark at all)
        let mut gone = song();
        gone.look = Look::Gone;
        assert!(!bars_move(&gone, ENV) && bars_move(&m, ENV) && !bars_move(&stale, ENV) && !bars_move(&m, Env { animations: false, ..ENV }));
    }

    #[test]
    fn moving_needs_a_room_that_plays_that_is_there_and_was_read() {
        assert!(moving(true, false, false));
        assert!(!moving(false, false, false), "paused");
        assert!(!moving(true, true, false), "the speaker is gone");
        assert!(!moving(true, false, true), "a stale read");
    }

    #[test]
    fn nothing_asks_for_a_new_frame_when_paused_gone_stale_hidden_or_without_animations() {
        let window = narrow::Window::new();
        let wait = |m: &Model, env: Env| {
            let mut last = None;
            for _ in 0..4 {
                last = Some(drawn_in(&window, 400.0, 700.0, vec![], m, env, None).0);
            }
            last.unwrap().viewport_output.values().map(|v| v.repaint_delay).min().unwrap()
        };
        let quiet = Duration::from_secs(60);
        let mut m = song();
        assert!(wait(&m, ENV) <= BARS_EVERY);
        assert!(wait(&m, Env { on_screen: false, ..ENV }) > quiet, "the window is not in front");
        assert!(wait(&m, Env { animations: false, ..ENV }) <= PROGRESS_EVERY, "no bars, but the progress moves");
        assert!(wait(&m, Env { animations: false, on_screen: false }) > quiet, "the progress waits for the window to be in front too");
        m.look = Look::Gone;
        assert!(wait(&m, ENV) > quiet, "a speaker that is gone plays nothing");
        let mut stale = song();
        stale.stale = true;
        assert!(wait(&stale, ENV) > quiet, "a stale read does not move");
    }

    #[test]
    fn what_is_stale_or_gone_is_drawn_dim_and_the_rest_is_not() {
        let window = narrow::Window::new();
        let title_opacity = |m: &Model| {
            let (out, _) = settled(&window, 400.0, 700.0, m);
            fn find(s: &egui::epaint::Shape) -> Option<f32> {
                match s {
                    egui::epaint::Shape::Text(t) if t.galley.text() == "Evening Drive" => Some(t.fallback_color.a() as f32 / 255.0),
                    egui::epaint::Shape::Vec(v) => v.iter().find_map(find),
                    _ => None,
                }
            }
            out.shapes.iter().find_map(|c| find(&c.shape)).expect("the title is drawn")
        };
        let mut m = song();
        m.cover = Some(egui::TextureId::default());
        assert_eq!(title_opacity(&m), 1.0);
        let mut stale = song();
        stale.cover = m.cover;
        stale.stale = true;
        assert!(title_opacity(&stale) < 0.6, "a stale read is dim: {}", title_opacity(&stale));
        let mut gone = song();
        gone.cover = m.cover;
        gone.look = Look::Gone;
        assert!(title_opacity(&gone) < 0.6, "a speaker that is gone is dim");
    }

    #[test]
    fn a_hold_stops_what_a_tap_on_undo_a_profile_or_the_volume_can_do() {
        let all = || Reply { undo: true, profile: Some("Film".into()), volume: Some(10), step: Some(1), toggle: true, ..Default::default() };
        let free = gate(all(), false);
        assert!(free.undo && free.profile.is_some() && free.volume.is_some() && free.step.is_some());
        let held = gate(all(), true);
        assert!(!held.undo && held.profile.is_none() && held.volume.is_none() && held.step.is_none(), "an announcement holds the room");
        assert!(held.toggle, "play and pause are not what it holds");
    }

    #[test]
    fn undo_in_the_notice_is_off_while_the_room_is_held_as_it_is_on_sound() {
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let mut m = song();
        m.notice = Some("Sound changed to Film.".into());
        let (out, _) = settled(&window, 400.0, 900.0, &m);
        let tree = tree_of(&out);
        let undo = msg!("window-undo");
        let node = tree.iter().map(|(_, n)| n).find(|n| n.label() == Some(undo.as_str())).expect("Undo");
        assert!(!node.is_disabled());
        m.undo_enabled = false;
        let (out, _) = settled(&window, 400.0, 900.0, &m);
        let tree = tree_of(&out);
        let node = tree.iter().map(|(_, n)| n).find(|n| n.label() == Some(undo.as_str())).expect("Undo is still shown");
        assert!(node.is_disabled(), "but it does nothing");
        assert!(!tap_in(&window, &m, centre_of(&tree, &undo)).undo);
    }

    #[test]
    fn nothing_moves_when_the_notice_comes_or_goes_and_the_widgets_keep_their_ids() {
        use crate::ui::gui::phone;
        for (width, height) in [(400.0, 860.0 - 49.0 - 56.0 - 24.0), (360.0, 780.0 - 49.0 - 56.0 - 24.0)] {
            for own in [0usize, 4] {
                let window = narrow::Window::new();
                window.context().enable_accesskit();
                let mut plain = song();
                plain.profiles.extend((0..own).map(|i| format!("Own {i}")));
                let mut with = song();
                with.profiles = plain.profiles.clone();
                with.notice = Some(msg!("window-profile-changed", name = "Sunday morning"));
                let _ = phone::TOUCH;
                let (before, _) = settled(&window, width, height, &plain);
                let (during, _) = settled(&window, width, height, &with);
                let (after, _) = settled(&window, width, height, &plain);
                let (a, b, c) = (tree_of(&before), tree_of(&during), tree_of(&after));
                let said = with.notice.clone().unwrap();
                let undo = msg!("window-undo");
                let mine = |n: &egui::accesskit::Node| n.label() == Some(said.as_str()) || n.label() == Some(undo.as_str());
                let rest: Vec<_> = b.iter().filter(|(_, n)| !mine(n)).collect();
                for (id, n) in &a {
                    let (_, m) = rest.iter().find(|(i, _)| i == id).unwrap_or_else(|| panic!("{width}x{height}, {own} own: {:?} has another id while the notice is up", n.label()));
                    assert_eq!(m.bounds().map(|b| (b.x0, b.y0, b.x1, b.y1)), n.bounds().map(|b| (b.x0, b.y0, b.x1, b.y1)), "{width}x{height}, {own} own: {:?} moved when the notice came", n.label());
                }
                // what the notice adds (its layer, the sentence, Undo) lies inside the notice
                let band = b.iter().find(|(_, n)| n.label() == Some(said.as_str())).and_then(|(_, n)| n.bounds()).expect("the notice has bounds");
                for (id, n) in rest.iter().filter(|(id, _)| !a.iter().any(|(i, _)| i == id)) {
                    let inside = n.bounds().is_none_or(|x| x.x0 >= band.x0 - 1.0 && x.x1 <= band.x1 + 1.0 && x.y0 >= band.y0 - 1.0 && x.y1 <= band.y1 + 1.0);
                    assert!(inside, "{id:?} is new and outside the notice: {:?}", n.bounds());
                }
                for (id, n) in &a {
                    let (_, m) = c.iter().find(|(i, _)| i == id).expect("same ids after");
                    assert_eq!(m.bounds().map(|b| (b.x0, b.y0)), n.bounds().map(|b| (b.x0, b.y0)), "moved back when the notice went");
                }
                assert!(b.iter().any(|(_, n)| n.label() == Some(said.as_str())), "the notice is up");
            }
        }
    }

    fn title_shapes(out: &egui::FullOutput, title: &str) -> Vec<(Rect, f32)> {
        fn walk(s: &egui::epaint::Shape, clip: Rect, title: &str, into: &mut Vec<(Rect, f32)>) {
            match s {
                egui::epaint::Shape::Text(t) if t.galley.text().eq_ignore_ascii_case(title) => into.push((clip, t.galley.size().y)),
                egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, clip, title, into)),
                _ => {}
            }
        }
        let mut into = Vec::new();
        out.shapes.iter().for_each(|c| walk(&c.shape, c.clip_rect, title, &mut into));
        into
    }

    #[test]
    fn a_long_title_on_the_plate_is_cut_at_its_edge() {
        let window = narrow::Window::new();
        let mut m = song();
        m.title = "A title that goes on and on and on, with more words after it, and more again, until it is eighty".into();
        let plate_rect = Rect::from_min_size(pos2(20.0, 20.0), vec2(160.0, 160.0));
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(300.0, 300.0))), ..Default::default() };
        let mut out = window.context().run_ui(input, |ui| plate(ui, plate_rect, &m));
        out.textures_delta.clear();
        let found = title_shapes(&out, &m.title);
        assert_eq!(found.len(), 1, "the title is drawn once on the plate");
        assert!(found[0].1 > 160.0, "this title is taller than the plate ({}), so it has to be cut", found[0].1);
        assert!(plate_rect.contains_rect(found[0].0), "drawn only inside the plate: {:?}", found[0].0);
    }

    #[test]
    fn the_title_is_said_once_with_a_plate_without_a_picture_with_a_picture_and_in_small_text() {
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let count = |m: &Model, width: f32, height: f32| {
            let (out, _) = settled(&window, width, height, m);
            (title_shapes(&out, &m.title).len(), tree_of(&out).iter().filter(|(_, n)| n.label() == Some(m.title.as_str())).count())
        };
        let m = song();
        assert_eq!(count(&m, 400.0, 700.0), (1, 1), "no picture: on the plate, and a screen reader gets it from there");
        let mut art = song();
        art.cover = Some(egui::TextureId::default());
        assert_eq!(count(&art, 400.0, 700.0).0, 1, "a picture: under it");
        let mut gone = song();
        gone.look = Look::Gone;
        assert_eq!(count(&gone, 400.0, 700.0).0, 1);
        // a small plate (the cover beside the title) has no room for the title: it is under, once
        window.context().set_zoom_factor(1.5);
        assert_eq!(count(&m, 240.0, 520.0).0, 1);
        window.context().set_zoom_factor(1.0);
    }

    fn plate_width(out: &egui::FullOutput) -> f32 {
        fn walk(s: &egui::epaint::Shape) -> Option<f32> {
            match s {
                egui::epaint::Shape::Rect(r) if r.fill == INK_2 && r.stroke.color == LINE => Some(r.rect.width()),
                egui::epaint::Shape::Vec(v) => v.iter().find_map(walk),
                _ => None,
            }
        }
        out.shapes.iter().find_map(|c| walk(&c.shape)).expect("a plate is drawn")
    }

    #[test]
    fn the_tv_cover_is_as_wide_as_the_cover_of_a_song() {
        let window = narrow::Window::new();
        // a song with a picture has its title under it; the plate that stands in for a picture says it itself, so the reference has none
        let mut reference = song();
        reference.title = String::new();
        let song_side = plate_width(&settled(&window, 400.0, 731.0, &reference).0);
        let mut m = song();
        look_for_picture(&mut m, &["tv".to_string()]);
        let side = plate_width(&settled(&window, 400.0, 731.0, &m).0);
        assert!((side - song_side).abs() < 1.5, "tv: {side} against {song_side}");
    }

    #[test]
    fn a_low_battery_that_is_not_charging_is_in_words_and_marked_as_the_warning_chip() {
        let mut m = song();
        assert_eq!(m.alert, None);
        look_for_picture(&mut m, &["lowbattery".to_string()]);
        let chip = m.alert.clone().expect("a warning chip");
        assert_eq!(chip, "battery low: 9 percent, not charging");
        assert!(m.source_line.split(CHIP_GAP).any(|p| p == chip), "the warning is one of the chips");
    }

    #[test]
    fn the_source_line_is_one_word_after_another_and_never_starts_a_row_with_a_gap() {
        let window = narrow::Window::new();
        let mut m = song();
        m.source_line = ["Spotify", "Trueplay on", "Night sound", "Speech"].join(CHIP_GAP);
        let (out, _) = settled(&window, 150.0, 700.0, &m);
        let parts = texts(&out);
        for word in ["Spotify", "Trueplay on", "Night sound", "Speech"] {
            assert!(parts.iter().any(|(t, _)| t.eq_ignore_ascii_case(word)), "{word} is drawn on its own: {parts:?}");
        }
        assert!(!parts.iter().any(|(t, _)| t.starts_with(' ') || t.contains(CHIP_GAP)), "no row starts with a gap");
    }

    #[test]
    fn a_muted_room_says_how_to_hear_it_again() {
        let window = narrow::Window::new();
        let mut m = song();
        let said = |m: &Model| texts(&settled(&window, 400.0, 731.0, m).0).iter().any(|(t, _)| *t == msg!("window-muted-tip"));
        assert!(!said(&m));
        look_for_picture(&mut m, &["muted".to_string()]);
        assert!(said(&m));
    }

    #[test]
    fn in_a_group_the_tip_and_the_spoken_name_say_every_room_of_the_group() {
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let mut m = song();
        look_for_picture(&mut m, &["muted".to_string()]);
        if let Ok(v) = &mut m.volume {
            v.grouped = true;
        }
        let (out, _) = settled(&window, 400.0, 900.0, &m);
        assert!(texts(&out).iter().any(|(t, _)| *t == msg!("window-muted-tip-group")));
        assert!(!texts(&out).iter().any(|(t, _)| *t == msg!("window-muted-tip")));
        let tree = tree_of(&out);
        let name = msg!("window-unmute-name-group");
        assert!(msg!("window-muted-tip-group").contains("every room of the group") && name.contains("every room of the group"));
        assert!(tree.iter().any(|(_, n)| n.label() == Some(name.as_str())), "the spoken name says every room");
        assert!(!tree.iter().any(|(_, n)| n.label() == Some(msg!("window-unmute-name").as_str())));
        assert!(tap_in(&window, &m, centre_of(&tree, &name)).unmute);
    }

    #[test]
    fn the_minus_and_the_plus_are_steps_for_the_window_and_the_thumb_is_a_new_level() {
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let m = song();
        let (out, _) = settled(&window, 400.0, 900.0, &m);
        let tree = tree_of(&out);
        let plus = tap_in(&window, &m, centre_of(&tree, &msg!("window-slider-higher", name = "Volume")));
        assert_eq!((plus.step, plus.volume), (Some(1), None), "plus is one step up, to be taken by the rules of the keys");
        let minus = tap_in(&window, &m, centre_of(&tree, &msg!("window-slider-lower", name = "Volume")));
        assert_eq!((minus.step, minus.volume), (Some(-1), None));
    }

    #[test]
    fn the_word_muted_is_a_button_with_a_spoken_name_that_asks_for_the_sound_back() {
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let mut m = song();
        // not muted: no such button, and the plain slider as before
        let (out, _) = settled(&window, 400.0, 900.0, &m);
        assert!(!tree_of(&out).iter().any(|(_, n)| n.label() == Some(msg!("window-unmute-name").as_str())));
        look_for_picture(&mut m, &["muted".to_string()]);
        let (out, _) = settled(&window, 400.0, 900.0, &m);
        let tree = tree_of(&out);
        let name = msg!("window-unmute-name");
        let (_, node) = tree.iter().find(|(_, n)| n.label() == Some(name.as_str())).expect("the muted word is a button with a spoken name");
        assert_eq!(node.role(), egui::accesskit::Role::Button);
        let b = node.bounds().unwrap();
        assert!(b.y1 - b.y0 >= f64::from(TOUCH) - 4.5, "a target of the usual height, not the height of the letters: {b:?}");
        let tapped = tap_in(&window, &m, centre_of(&tree, &name));
        assert!(tapped.unmute, "a tap on it asks for the sound back");
        assert_eq!((tapped.volume, tapped.step), (None, None), "and moves no volume");
        assert!(!tap_in(&window, &m, egui::pos2(20.0, 20.0)).unmute, "a tap elsewhere does not");
    }

    #[test]
    fn plus_and_minus_stay_where_they_were_on_a_muted_room() {
        let window = narrow::Window::new();
        window.context().enable_accesskit();
        let mut m = song();
        look_for_picture(&mut m, &["muted".to_string()]);
        let (out, _) = settled(&window, 400.0, 900.0, &m);
        let tree = tree_of(&out);
        let plus = tap_in(&window, &m, centre_of(&tree, &msg!("window-slider-higher", name = "Volume")));
        assert_eq!((plus.step, plus.unmute), (Some(1), false), "the window decides what plus does on a muted room");
    }
}
