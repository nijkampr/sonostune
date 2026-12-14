//! The Playing screen of the phone: the room's name with the moving bars and the way to the queue, the cover, what plays, the progress, the
//! transport, one volume slider and the profile buttons. Drawn from a [Model] that the window fills from the speaker, and it says what was
//! pressed in a [Reply]; it never talks to the speaker. The numbers that decide the layout (the cover's size, when the bars move, how long
//! a notice stays) are plain functions, checked by the tests below without drawing.

use std::time::{Duration, Instant};

use eframe::egui::{self, epaint::StrokeKind, pos2, vec2, Rect, Role, Sense, Stroke, WidgetInfo};

use super::phone::TOUCH;
use super::phone_widgets::{self, galley};
use super::theme::{big, mono_sized, prose_sized, DIM, EDGE, INK, INK_2, LINE, MUTED, PAPER, ACCENT};
use crate::i18n::msg;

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
pub fn per_row(compact: bool, width: f32) -> usize {
    if compact || (width - 24.0) / 4.0 < 64.0 {
        2
    } else {
        4
    }
}

pub fn rows(profiles: usize, per_row: usize) -> usize {
    profiles.div_ceil(per_row.max(1))
}

/// The cover's side: the height that is left above the blocks under it, never under [COVER_MIN], never more than [COVER_MAX] or the width.
pub fn cover_side(left: f32, width: f32, below: f32) -> f32 {
    (left - below).clamp(COVER_MIN, COVER_MAX).min(width.max(0.0))
}

/// When the bars are drawn again: only while something plays, the window is on the screen and the phone has animations on.
pub fn bars_repaint(playing: bool, on_screen: bool, animations: bool) -> Option<Duration> {
    (playing && on_screen && animations).then_some(BARS_EVERY)
}

/// The heights of the five bars of the mark, as a share of its height. Standing still they are the mark of the app icon.
pub fn bar_heights(t: f64, moving: bool) -> [f32; 5] {
    const STILL: [f32; 5] = [0.29, 0.64, 1.0, 0.46, 0.18];
    if !moving {
        return STILL;
    }
    let mut h = STILL;
    for (i, v) in h.iter_mut().enumerate() {
        let wave = ((t * (2.0 + i as f64 * 0.9) + i as f64 * 1.7).sin() as f32 + 1.0) / 2.0;
        *v = (0.2 + 0.8 * wave).clamp(0.15, 1.0);
    }
    h
}

/// The line that says what a profile tap changed, and since when.
#[derive(Clone, Debug)]
pub struct Notice {
    pub name: String,
    since: Instant,
}

impl Notice {
    pub fn new(name: String, now: Instant) -> Notice {
        Notice { name, since: now }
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
    pub title: String,
    pub by: String,
    /// The source word, and the format on the TV, then the chips: one mono line.
    pub source_line: String,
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
    pub profile: Option<String>,
    pub undo: bool,
    pub favourites: bool,
    pub choose_room: bool,
    pub toggle_check: bool,
}

/// Make the screen look like a state the demo does not have, for a picture (`SONOSTUNE_LOOK=tv,muted,own,notice`, only with `SONOSTUNE_SHOT`). The
/// words: tv, nothing, loading, gone, muted, own (five made-up profiles of your own, never saved) and notice.
pub fn look_for_picture(m: &mut Model, looks: &[String]) {
    for word in looks {
        match word.as_str() {
            "tv" => {
                m.look = Look::Tv;
                // the demo plays a song from the queue; a TV says its own format where the source stood
                let rest = m.source_line.split_once("  ").map(|(_, rest)| rest.to_string());
                m.source_line = match rest {
                    Some(rest) => format!("Dolby Atmos  {rest}"),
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
            "own" => m.profiles.extend(["Evening", "Cooking", "Friends round", "Sunday morning", "Late film"].map(String::from)),
            "notice" => m.notice = Some(msg!("window-profile-changed", name = "Sunday morning")),
            _ => {}
        }
    }
}

fn animations_on() -> bool {
    super::phone::animations_on()
}

/// The five bars of the mark.
fn paint_bars(painter: &egui::Painter, rect: Rect, heights: [f32; 5], colour: egui::Color32) {
    let pitch = rect.width() / 5.0;
    for (i, h) in heights.iter().enumerate() {
        let bar = Rect::from_min_max(pos2(rect.left() + i as f32 * pitch + pitch * 0.15, rect.bottom() - rect.height() * h), pos2(rect.left() + (i as f32 + 1.0) * pitch - pitch * 0.15, rect.bottom()));
        painter.rect_filled(bar, 0, colour);
    }
}

fn header(ui: &mut egui::Ui, m: &Model, compact: bool, r: &mut Reply) {
    let width = ui.available_width();
    // very large text: no room for the mark, and the name wraps
    let mark = if m.look == Look::Gone || compact { 0.0 } else { 34.0 };
    let name_w = (width - TOUCH - mark - 22.0).max(24.0);
    let (size, fits) = super::theme::heading_size(ui, &m.room, 20.0, 12.0, name_w);
    let g = if fits {
        galley(ui, big(&m.room, size), Some(name_w))
    } else {
        egui::WidgetText::from(big(&m.room, size)).into_galley(ui, Some(egui::TextWrapMode::Truncate), name_w, egui::TextStyle::Body)
    };
    let (rect, _) = ui.allocate_exact_size(vec2(width, (g.size().y + 16.0).max(TOUCH)), Sense::hover());
    let name_rect = Rect::from_min_max(rect.min, pos2(rect.right() - TOUCH, rect.bottom()));
    let rooms = ui.interact(name_rect, ui.make_persistent_id("player-rooms"), Sense::click());
    let queue = ui.interact(Rect::from_center_size(pos2(rect.right() - TOUCH / 2.0, rect.center().y), vec2(TOUCH, TOUCH)), ui.make_persistent_id("player-queue"), Sense::click());
    let t = ui.ctx().input(|i| i.time);
    let moving = m.moving && animations_on();
    if mark > 0.0 {
        paint_bars(ui.painter(), Rect::from_center_size(pos2(rect.left() + 12.0, rect.center().y), vec2(24.0, 24.0)), bar_heights(t, moving), PAPER);
    }
    let text_at = pos2(rect.left() + mark, rect.center().y - g.size().y / 2.0);
    let text_w = g.size().x;
    ui.painter().galley(text_at, g, PAPER);
    let c = pos2((text_at.x + text_w + 16.0).min(name_rect.right() - 10.0), rect.center().y);
    let stroke = Stroke::new(2.0, if rooms.is_pointer_button_down_on() { PAPER } else { MUTED });
    ui.painter().line_segment([pos2(c.x - 6.0, c.y - 3.0), pos2(c.x, c.y + 3.0)], stroke);
    ui.painter().line_segment([pos2(c.x, c.y + 3.0), pos2(c.x + 6.0, c.y - 3.0)], stroke);
    let qc = queue.rect.center();
    let ink = if queue.is_pointer_button_down_on() { MUTED } else { PAPER };
    for (dy, w) in [(-6.0, 22.0), (0.0, 22.0), (6.0, 14.0)] {
        ui.painter().rect_filled(Rect::from_min_size(pos2(qc.x - 11.0, qc.y + dy - 1.0), vec2(w, 2.0)), 0, ink);
    }
    let enabled = ui.is_enabled();
    rooms.widget_info(|| WidgetInfo::labeled(Role::Heading, enabled, &m.room));
    ui.ctx().accesskit_node_builder(rooms.id, |b| b.set_description(msg!("window-phone-room-open")));
    let qname = super::phone::Screen::Queue.title();
    queue.widget_info(|| WidgetInfo::labeled(Role::Button, true, &qname));
    if rooms.on_hover_text(msg!("window-phone-room-open")).clicked() {
        r.rooms = true;
    }
    if queue.on_hover_text(super::phone::Screen::Queue.tip()).clicked() {
        r.queue = true;
    }
}

/// The line under a header or above the cover: a sentence of its own, as many lines as it needs.
fn sentence(ui: &mut egui::Ui, text: &str, strong: bool) {
    let g = galley(ui, prose_sized(text, 13.0).color(if strong { PAPER } else { MUTED }), Some(ui.available_width()));
    let (rect, _) = ui.allocate_exact_size(g.size().max(vec2(ui.available_width(), 0.0)), Sense::hover());
    ui.painter().galley(rect.min, g, PAPER);
    ui.add_space(4.0);
}

/// An underlined action that wraps when the text is large and the room is small (the one in phone_widgets stays on a line).
fn wrapped_action(ui: &mut egui::Ui, text: &str) -> bool {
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
fn notice(ui: &mut egui::Ui, text: &str, r: &mut Reply) {
    let width = ui.available_width();
    let undo = msg!("window-undo");
    let ug = galley(ui, prose_sized(&undo, 16.0).color(PAPER), None);
    // the name of the profile is the word that matters: the sentence takes as many lines as it needs, and the band grows with it
    let beside = width - ug.size().x - 24.0 - 12.0 - 12.0;
    // very large text leaves no room beside Undo: it goes under the sentence then, on the right
    let stacked = beside < width * 0.5;
    let room = if stacked { (width - 24.0).max(40.0) } else { beside.max(40.0) };
    let tg = galley(ui, prose_sized(text, 14.0).color(PAPER), Some(room));
    let height = if stacked { tg.size().y + 16.0 + TOUCH } else { TOUCH.max(tg.size().y + 16.0) };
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
    let press = ui.interact(undo_rect, id.with("undo"), Sense::click());
    let at = pos2(undo_rect.left() + 12.0, undo_rect.center().y - ug.size().y / 2.0);
    let line = at.y + ug.size().y + 3.0;
    ui.painter().hline(at.x..=at.x + ug.size().x, line, Stroke::new(1.0, if press.is_pointer_button_down_on() { PAPER } else { EDGE }));
    ui.painter().galley(at, ug, PAPER);
    let enabled = ui.is_enabled();
    press.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, &undo));
    if press.clicked() {
        r.undo = true;
    }
    ui.add_space(8.0);
}

fn plate(ui: &mut egui::Ui, rect: Rect, m: &Model) {
    if let (Look::Song | Look::Gone, Some(id)) = (m.look, m.cover) {
        egui::Image::new((id, rect.size())).corner_radius(2).paint_at(ui, rect);
        return;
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
            if rect.width() >= 100.0 {
                let pad = (rect.width() * 0.06).clamp(6.0, 16.0);
                let by = egui::WidgetText::from(mono_sized(&m.by, 12.0).color(MUTED)).into_galley(ui, Some(egui::TextWrapMode::Truncate), rect.width() - 2.0 * pad, egui::TextStyle::Body);
                ui.painter().galley(rect.min + vec2(pad, pad), by, MUTED);
            }
            let size = (rect.height() * 0.12).clamp(12.0, 36.0);
            let t = galley(ui, big(&m.title, size), Some(rect.width() - 12.0));
            let at = pos2(rect.left() + 6.0, (rect.bottom() - 6.0 - t.size().y).max(rect.top() + 6.0));
            ui.painter().galley(at, t, PAPER);
        }
    }
}

/// One line of text that ends in "..." when it does not fit, or as many lines as it needs when it may wrap.
fn line(ui: &mut egui::Ui, text: egui::RichText, width: f32, height: f32, wrap: bool) {
    let g = if wrap {
        galley(ui, text, Some(width))
    } else {
        egui::WidgetText::from(text).into_galley(ui, Some(egui::TextWrapMode::Truncate), width, egui::TextStyle::Body)
    };
    let (rect, _) = ui.allocate_exact_size(vec2(width, if wrap { g.size().y } else { height.max(g.size().y) }), Sense::hover());
    ui.painter().galley(pos2(rect.left(), rect.center().y - g.size().y / 2.0), g, PAPER);
}

fn info(ui: &mut egui::Ui, m: &Model, width: f32, wrap: bool, r: &mut Reply) {
    // wrapping is for very large text, where every size is a little smaller: the text is made big again by the phone's setting
    let (t, b, c) = if wrap { (18.0, 14.0, 11.0) } else { (22.0, 16.0, 12.0) };
    match m.look {
        Look::Song | Look::Gone | Look::Tv => {
            let title = if m.look == Look::Tv { msg!("window-play-tv") } else { m.title.clone() };
            line(ui, prose_sized(&title, t).color(PAPER), width, 28.0, wrap);
            if !m.by.is_empty() && m.look != Look::Tv {
                line(ui, prose_sized(&m.by, b).color(MUTED), width, 24.0, wrap);
            }
            if !m.source_line.is_empty() {
                line(ui, mono_sized(&m.source_line, c).color(MUTED), width, 20.0, true);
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
            line(ui, prose_sized(msg!("window-play-idle-hint"), b).color(MUTED), width, 24.0, true);
            if phone_widgets::text_action(ui, &super::phone::Screen::Favourites.title()).clicked() {
                r.favourites = true;
            }
        }
        Look::Loading => line(ui, mono_sized(msg!("window-reading-speaker"), 12.0).color(MUTED), width, 20.0, true),
    }
}

fn progress(ui: &mut egui::Ui, p: &Progress, compact: bool, r: &mut Reply) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, if compact { 32.0 } else { TOUCH }), Sense::hover());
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
    let x = track.left() + 6.0 + (track.width() - 12.0) * f;
    painter.rect_filled(Rect::from_min_max(pos2(track.left(), cy - 2.0), pos2(track.right(), cy + 2.0)), 2, EDGE);
    painter.rect_filled(Rect::from_min_max(pos2(track.left(), cy - 2.0), pos2(x, cy + 2.0)), 0, PAPER);
    painter.rect(Rect::from_center_size(pos2(x, cy), vec2(12.0, 28.0)), 2, PAPER, Stroke::new(2.0, INK), StrokeKind::Outside);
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
        Icon::Pause => {
            for dx in [-5.0, 5.0] {
                p.rect_filled(Rect::from_center_size(pos2(c.x + dx, c.y), vec2(5.0, 20.0)), 0, ink);
            }
        }
        Icon::Play => {
            p.add(egui::Shape::convex_polygon(vec![pos2(c.x - 7.0, c.y - 11.0), pos2(c.x - 7.0, c.y + 11.0), pos2(c.x + 10.0, c.y)], ink, Stroke::NONE));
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

fn transport(ui: &mut egui::Ui, t: &Transport, compact: bool, r: &mut Reply) {
    let (side, main, gap) = if compact { (48.0, 56.0, 8.0) } else { (56.0, 64.0, 16.0) };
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
}

fn below_key(m: &Model, compact: bool, rows: usize) -> egui::Id {
    egui::Id::NULL.with(("player-below", m.look as u8, compact, rows, m.progress.is_some(), m.transport.is_some(), m.volume.is_ok()))
}

/// The whole screen. The cover takes the height that is left above everything under it; how tall that is was measured on the frame before.
pub fn show(ui: &mut egui::Ui, m: &Model) -> Reply {
    let mut r = Reply::default();
    let ctx = ui.ctx().clone();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let compact = compact(ctx.zoom_factor(), ctx.content_rect().width());
        let start = ui.min_rect().top();
        let used = |ui: &egui::Ui| ui.cursor().top() - start;
        header(ui, m, compact, &mut r);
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
        if let Some(n) = &m.notice {
            notice(ui, n, &mut r);
        }
        let gone = m.look == Look::Gone;
        let width = ui.available_width();
        let n_rows = rows(m.profiles.len(), per_row(compact, width));
        let key = below_key(m, compact, n_rows);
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
                info(&mut text, m, width - side - 12.0, true, &mut r);
                let bottom = text.min_rect().bottom().max(cover.bottom());
                ui.advance_cursor_after_rect(Rect::from_min_max(cover.min, pos2(cover.right(), bottom)));
                ui.add_space(8.0);
            } else {
                let left = ui.clip_rect().height() - used(ui);
                let below: f32 = ui.data(|d| d.get_temp(key)).unwrap_or(guess);
                let side = cover_side(left, width, below);
                cover_side_used = side;                let (row, _) = ui.allocate_exact_size(vec2(width, side), Sense::hover());
                plate(ui, Rect::from_center_size(row.center(), vec2(side, side)), m);
                ui.add_space(12.0);
                info(ui, m, width, false, &mut r);
                ui.add_space(4.0);
            }
        });
        let enabled = m.enabled;
        ui.add_enabled_ui(enabled, |ui| {
            if let Some(p) = &m.progress {
                progress(ui, p, compact, &mut r);
            }
            if let Some(t) = &m.transport {
                ui.add_space(4.0);
                transport(ui, t, compact, &mut r);
                ui.add_space(8.0);
            }
            match &m.volume {
                Ok(v) => {
                    let mut value = v.value;
                    let muted = v.muted;
                    let show = move |x: i64| if gone || m.look == Look::Loading { "...".to_string() } else if muted { msg!("window-muted") } else { x.to_string() };
                    if phone_widgets::slider(ui, &v.name, &mut value, 0, 100, &show).changed() {
                        r.volume = Some(value);
                    }
                }
                Err(fixed) => sentence(ui, fixed, false),
            }
            ui.add_space(12.0);
            if let Some(i) = phone_widgets::profile_buttons(ui, &m.profiles, per_row(compact, width)) {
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
        let wait = [
            bars_repaint(m.moving && m.look != Look::Gone, crate::app::screen::on_screen(), animations_on()),
            (m.moving && m.progress.is_some() && crate::app::screen::on_screen()).then_some(PROGRESS_EVERY),
        ];
        if let Some(d) = wait.into_iter().flatten().min() {
            ctx.request_repaint_after(d);
        }
    });
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::gui::phone::narrow;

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
    fn rows_of_four_and_two_in_very_large_text() {
        assert_eq!((rows(4, 4), rows(5, 4), rows(0, 4), rows(8, 4), rows(9, 4)), (1, 2, 0, 2, 3));
        assert_eq!((per_row(false, 316.0), per_row(true, 316.0), per_row(false, 233.0)), (4, 2, 2));
        assert!(compact(1.5, 360.0) && compact(2.0, 180.0) && compact(1.0, 280.0));
        assert!(!compact(1.0, 360.0) && !compact(1.3, 320.0));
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
            title: "Evening Drive".into(),
            by: "The Lantern Club".into(),
            source_line: "Spotify".into(),
            cover: None,
            progress: Some(Progress { fraction: 0.3, position: "1:04".into(), length: "3:12".into(), seek: true }),
            transport: Some(Transport { previous: true, next: true, playing: true }),
            volume: Ok(Volume { name: "Volume".into(), value: 22, muted: false }),
            profiles: ["Film", "Music", "Late", "Party"].map(String::from).to_vec(),
            moving: true,
            stale: false,
            enabled: true,
            tv_check: None,
            tv_check_open: false,
        }
    }

    /// One frame with the shapes kept, so colours can be looked at; the tree is on for a screen reader.
    fn drawn(window: &narrow::Window, width: f32, height: f32, events: Vec<egui::Event>, m: &Model) -> (egui::FullOutput, Reply) {
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(width, height))), events, ..Default::default() };
        let mut reply = None;
        let mut out = window.context().run_ui(input, |ui| {
            crate::ui::gui::phone::touch_spacing(ui.spacing_mut());
            reply = Some(show(ui, m));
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
        for look in ["tv", "nothing", "loading", "gone", "muted", "own", "notice"] {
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
        for said in ["Geluid veranderd naar Zondagochtend met de hele familie.", "Sound changed to Friends round for the long Sunday morning."] {
            let mut m = song();
            m.notice = Some(said.into());
            let (out, _) = settled(&window, 240.0, 520.0, &m);
            // (240 points is a phone of 360 at the largest text size: Undo goes under the sentence there, and the sentence has the width)
            let text = texts(&out).into_iter().find(|(t, _)| t.contains("hele familie") || t.contains("Sunday morning")).expect("the notice is drawn");
            assert_eq!(text.0, said, "all of it, no dots");
            assert!(text.1.y > 17.0 && text.1.x > 100.0, "it takes more than one line, and a whole line is wide at this width: {:?}", text.1);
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

    #[test]
    fn a_notice_takes_its_room_from_the_cover_so_what_is_under_the_cover_does_not_move() {
        let window = narrow::Window::new();
        let y_of_profiles = |m: &Model| {
            let mut y = 0.0;
            for _ in 0..4 {
                let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, 700.0))), ..Default::default() };
                window.context().run_ui(input, |ui| {
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        show(ui, m);
                        y = ui.min_rect().bottom();
                    });
                }).textures_delta.clear();
            }
            y
        };
        let plain = song();
        let mut with = song();
        with.notice = Some("Sound changed to Film.".into());
        assert!((y_of_profiles(&plain) - y_of_profiles(&with)).abs() < 1.0, "the page is as tall with the notice as without");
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
        let in_view = h - (49.0 + 24.0 + 56.0) / 1.5;
        let (out, _) = settled(&window, w, h, &song());
        let tree = out.platform_output.accesskit_update.unwrap().nodes;
        let b = tree.iter().find(|(_, n)| n.label() == Some(msg!("window-strip-pause").as_str())).and_then(|(_, n)| n.bounds()).expect("pause");
        assert!(b.y1 as f32 <= in_view, "the pause button ends at {} and the page at {in_view}", b.y1);
        // the cover is small, beside the title
        assert!(tree.iter().all(|(_, n)| n.bounds().is_none_or(|b| (b.x1 as f32) <= w + 1.0)), "nothing is wider than the window");
        window.context().set_zoom_factor(1.0);
    }
}
