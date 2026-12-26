//! The phone's own controls, painted by hand: a slider with a minus and a plus, a switch that says On or Off, a joined
//! row of choices, a text action and a button. The sizes follow the phone design (a finger is at least 48 points tall).
//!
//! Only the phone's screens use them (see `Session::phone_parts`): the window on a computer draws its own
//! controls, and nothing here is reached from there. Each control is drawn from numbers that the tests below check
//! without a window: where the thumb sits for a value, which value a finger asks for, what one tap changes.

use std::sync::Arc;

use eframe::egui::{self, epaint::StrokeKind, Color32, FocusDirection, Key, Pos2, Rect, Response, RichText, Role, Sense, Stroke, Vec2, WidgetInfo};

use super::motion;
use super::phone::TOUCH;
use super::theme::{mono_sized, prose_sized, width_of, DIM, EDGE, INK, INK_2, LINE, MUTED, PAPER};
use crate::i18n::msg;

/// The line the thumb slides on.
const RAIL: f32 = 4.0;
/// The thumb: narrow and tall, so it is easy to see and does not cover the line.
const THUMB: Vec2 = egui::vec2(12.0, 28.0);

/// How big a slider's parts are: the phone's (48 high, a thumb of 12 x 28) or the computer's (36 high, 10 x 20, the value in Archivo).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    /// The height of the row, and the side of the minus and the plus.
    pub touch: f32,
    pub thumb: Vec2,
    /// The value in the header in Archivo at this size; `None`: mono 16.
    pub big_value: Option<f32>,
}

impl Size {
    pub const PHONE: Size = Size { touch: TOUCH, thumb: THUMB, big_value: None };
    pub const DESK: Size = Size { touch: 36.0, thumb: egui::vec2(10.0, 20.0), big_value: Some(20.0) };

    /// The size of the widgets drawn now: the phone's, unless the computer's tab has said it draws with its own (see [Size::draw_with]).
    pub fn here(ui: &egui::Ui) -> Size {
        ui.data(|d| d.get_temp(egui::Id::NULL.with("widget-size"))).unwrap_or(Size::PHONE)
    }

    /// Is this drawn on one of the computer's tabs (which draw with a size of their own, see [Size::draw_with])? Then rows go on one line and
    /// the forms are compact, as in the design for the computer; the phone's screens never are.
    pub fn on_desk(ui: &egui::Ui) -> bool {
        ui.data(|d| d.get_temp::<Size>(egui::Id::NULL.with("widget-size"))).is_some()
    }

    /// The kind of device this is drawn on, as the fixed key the messages choose their words by: `computer`, `tablet` or `phone`.
    pub fn device_key(ui: &egui::Ui) -> &'static str {
        if !cfg!(target_os = "android") {
            "computer"
        } else if Self::on_desk(ui) {
            "tablet"
        } else {
            "phone"
        }
    }

    /// Draw `add` with the widgets of this size (the computer's tabs use the phone's widgets at 36 and not 48).
    pub fn draw_with<R>(self, ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
        let key = egui::Id::NULL.with("widget-size");
        let before: Option<Size> = ui.data(|d| d.get_temp(key));
        ui.data_mut(|d| d.insert_temp(key, self));
        let out = add(ui);
        ui.data_mut(|d| {
            match before {
                Some(b) => {
                    d.insert_temp(key, b);
                }
                None => d.remove::<Size>(key),
            }
        });
        out
    }
}
/// A run of buttons that are choices: one under the other on the phone, side by side (wrapping) on the computer, where a button is as wide as its words.
pub fn choice_row<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    if Size::here(ui).touch < TOUCH {
        ui.horizontal_wrapped(add).inner
    } else {
        add(ui)
    }
}

/// Between the minus (or the plus) and the end of the line. The thumb at the lowest value stands this far from the minus, plus
/// the dark edge it is drawn with, which is 2 points: never under 8 of white to the button.
const GAP: f32 = 10.0;
/// A finger that moves less than this has not said yet whether it wants to slide the thumb or scroll the page.
const SLOP: f32 = 6.0;
/// How much the thumb grows while it is held, in points: wider and taller, still inside its row.
const THUMB_GROWS: Vec2 = egui::vec2(2.0, 6.0);
/// The mark at zero on a slider that has its zero in the middle.
const ZERO_MARK: Vec2 = egui::vec2(2.0, 16.0);
/// How far above the thumb the value stands while the thumb is held: a finger never covers it.
const BUBBLE_RISE: f32 = 52.0;
/// The switch itself, and the room between it and the word On or Off.
const SWITCH: Vec2 = egui::vec2(44.0, 28.0);
const SIDE: f32 = 12.0;
/// Between the button that mutes and the minus.
const MUTE_GAP: f32 = 8.0;
/// The value in the header of a slider, and above the finger: mono 16, over the 14 the design asks for at the least.
const VALUE_SIZE: f32 = 16.0;
/// The room above a slider's name, and below it before its row: the name sits with its own row, not with the one above.
const ABOVE_NAME: f32 = 10.0;
const BELOW_NAME: f32 = 4.0;

/// Where the parts of a slider's row are: the minus, the plus, the line between them, and the two ends the thumb's centre moves between.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub minus: Rect,
    pub plus: Rect,
    pub track: Rect,
    /// The centre of the thumb at the lowest value, and at the highest.
    pub left: f32,
    pub right: f32,
}

/// The row of a slider in a box that is as wide as the screen and [TOUCH] tall.
#[cfg(test)]
pub fn row(rect: Rect) -> Row {
    row_sized(rect, Size::PHONE)
}

/// The same row with the sizes of `size`.
pub fn row_sized(rect: Rect, size: Size) -> Row {
    let side = egui::vec2(size.touch, size.touch);
    let minus = Rect::from_min_size(rect.min, side);
    let plus = Rect::from_min_size(egui::pos2(rect.right() - size.touch, rect.top()), side);
    // a window too narrow for anything between the buttons still gets a line the thumb fits on
    let right_end = (plus.left() - GAP).max(minus.right() + GAP + size.thumb.x);
    let track = Rect::from_min_max(egui::pos2(minus.right() + GAP, rect.top()), egui::pos2(right_end, rect.bottom()));
    Row { minus, plus, track, left: track.left() + size.thumb.x / 2.0, right: track.right() - size.thumb.x / 2.0 }
}

/// Where the centre of the thumb is for a value, between its two ends.
pub fn x_of(value: i64, min: i64, max: i64, left: f32, right: f32) -> f32 {
    if max <= min {
        return left;
    }
    let t = (value.clamp(min, max) - min) as f64 / (max - min) as f64;
    left + t as f32 * (right - left)
}

/// The value a finger at x asks for: the nearest whole value, and never outside the range.
pub fn value_at(x: f32, min: i64, max: i64, left: f32, right: f32) -> i64 {
    if max <= min || right <= left || !x.is_finite() {
        return min;
    }
    let t = (((x - left) / (right - left)) as f64).clamp(0.0, 1.0);
    (min as f64 + t * (max - min) as f64).round() as i64
}

/// One tap on the minus or the plus: one step, and not past the ends.
pub fn stepped(value: i64, delta: i64, min: i64, max: i64) -> i64 {
    (value + delta).clamp(min, max)
}

/// A slider with its zero in the middle fills from a mark there; every other one fills from its left end.
pub fn zero_in_the_middle(min: i64, max: i64) -> bool {
    min < 0 && max > 0
}

/// What a finger that went down on the thumb is doing.
#[derive(Clone, Copy, Debug)]
enum Grab {
    /// Not moved far enough to say. Nothing changes yet. 'offset' is how far from the thumb's centre the finger went down, so the thumb
    /// never jumps to the finger.
    Undecided { start: Pos2, offset: f32 },
    /// Mostly sideways: the thumb follows the finger.
    Slide { offset: f32 },
    /// Mostly up or down: the page scrolls, and the value stays as it was.
    Scroll,
}

pub(super) fn galley(ui: &egui::Ui, text: RichText, wrap: Option<f32>) -> Arc<egui::Galley> {
    let mode = if wrap.is_some() { egui::TextWrapMode::Wrap } else { egui::TextWrapMode::Extend };
    egui::WidgetText::from(text).into_galley(ui, Some(mode), wrap.unwrap_or(f32::INFINITY), egui::TextStyle::Body)
}

/// A speaker: with two waves when the sound is on, with a slash through it when it is off.
fn paint_speaker(p: &egui::Painter, c: Pos2, muted: bool, ink: Color32) {
    let line = Stroke::new(2.0, ink);
    p.rect_filled(Rect::from_min_max(egui::pos2(c.x - 9.0, c.y - 3.0), egui::pos2(c.x - 4.0, c.y + 3.0)), 0, ink);
    p.add(egui::Shape::convex_polygon(vec![egui::pos2(c.x - 4.0, c.y - 3.0), egui::pos2(c.x + 2.0, c.y - 8.0), egui::pos2(c.x + 2.0, c.y + 8.0), egui::pos2(c.x - 4.0, c.y + 3.0)], ink, Stroke::NONE));
    if muted {
        p.line_segment([egui::pos2(c.x + 5.0, c.y - 4.0), egui::pos2(c.x + 12.0, c.y + 4.0)], line);
        p.line_segment([egui::pos2(c.x + 12.0, c.y - 4.0), egui::pos2(c.x + 5.0, c.y + 4.0)], line);
    } else {
        p.line_segment([egui::pos2(c.x + 5.0, c.y - 3.0), egui::pos2(c.x + 7.0, c.y)], line);
        p.line_segment([egui::pos2(c.x + 7.0, c.y), egui::pos2(c.x + 5.0, c.y + 3.0)], line);
        p.line_segment([egui::pos2(c.x + 8.0, c.y - 6.0), egui::pos2(c.x + 11.0, c.y)], line);
        p.line_segment([egui::pos2(c.x + 11.0, c.y), egui::pos2(c.x + 8.0, c.y + 6.0)], line);
    }
}

/// A ring around what has the keyboard focus (not after a tap: only when it got there with Tab or the arrow keys).
pub(super) fn focus_ring(ui: &egui::Ui, response: &Response, around: Rect) {
    if response.has_focus() && response.focused_via().is_some_and(|via| via != FocusDirection::None) {
        ui.painter().rect_stroke(around.expand(2.0), 2, Stroke::new(2.0, PAPER), StrokeKind::Outside);
    }
}

fn fling_id() -> egui::Id {
    egui::Id::NULL.with("page-fling")
}

/// The page goes on scrolling after a finger that began on a slider's thumb scrolled it and let go (the page's own drag keeps going by itself, the
/// thumb's does not). Called once a frame inside the page; it uses the same slow-down as the page's own scrolling, and a new touch stops it.
pub fn keep_flinging(ui: &mut egui::Ui) {
    let Some(speed) = ui.data(|d| d.get_temp::<f32>(fling_id())) else { return };
    let kinetic = ui.spacing().scroll.kinetic;
    let (dt, down) = ui.input(|i| (i.stable_dt.min(0.1), i.pointer.any_down()));
    if down || kinetic.decay_time <= 0.0 || speed.abs() * kinetic.decay_time < kinetic.stop_distance {
        ui.data_mut(|d| d.remove::<f32>(fling_id()));
        return;
    }
    let slower = speed * (-dt / kinetic.decay_time).exp();
    ui.scroll_with_delta_animation(egui::vec2(0.0, kinetic.decay_time * (speed - slower)), egui::style::ScrollAnimation::none());
    ui.data_mut(|d| d.insert_temp(fling_id(), slower));
    ui.request_repaint();
}

/// A slider with a minus and a plus at its ends. The name and the value stand above it in one style. While the thumb is held, a ring
/// stands around it and the value stands again above the finger. The thumb stays white: blue only means that something is playing.
///
/// `show` is how a value is written (with its sign, say). The returned response is the thumb's, marked changed when the value
/// changed in any way (drag, a tap on the line, the minus or the plus, an arrow key, a screen reader).
///
/// A finger that goes down on the line (not on the thumb) only counts when it goes up again without moving, so a page that is swiped
/// from there scrolls. A finger on the thumb that moves up or down (more than sideways) scrolls the page too and changes nothing.
pub fn slider(ui: &mut egui::Ui, name: &str, value: &mut i64, min: i64, max: i64, show: &dyn Fn(i64) -> String) -> Response {
    slider_core(ui, name, value, min, max, show, Extras { size: Size::here(ui), ..Extras::default() })
}

/// Where the rail of a slider is drawn, from and to. With the thumb at one end (its centre `x`, `thumb` wide, the edge 2 wide) the rail would peep out
/// as a 1 or 2 pixel sliver beside the edge of the thumb, so it is drawn only from (or to) the thumb there.
pub fn rail_ends(left: f32, right: f32, x: f32, thumb: f32) -> (f32, f32) {
    let sliver = thumb / 2.0 + 4.0;
    (if x - left <= sliver { x } else { left }, if right - x <= sliver { x } else { right })
}

/// A slider whose minus and plus do not move the value: a tap is handed back (-1 or 1) for the caller to take as a step by its own rules (the
/// volume's key limit), and the value follows when the caller has moved it. `size` is the look. `button` makes the value a button, for a value that is a word and not a number (a muted volume says "muted"): a tap on it
/// sets the flag, and the text is the name a screen reader gives the button. The header row is as tall as a touch target while it shows.
#[allow(clippy::too_many_arguments)]
pub fn slider_stepping_sized(ui: &mut egui::Ui, name: &str, value: &mut i64, min: i64, max: i64, show: &dyn Fn(i64) -> String, size: Size, button: Option<(&str, &mut bool)>, mute: Option<MuteButton>) -> (Response, Option<i64>) {
    let mut step = None;
    let r = slider_core(ui, name, value, min, max, show, Extras { stepping: Some(&mut step), value_button: button, size, mute });
    (r, step)
}

/// The button beside the volume's value that turns the sound off, or back on when it is off. `spoken` is its name for a screen reader,
/// `muted` says which it is now (shown with a slash through the speaker, not with a colour), and a tap sets `tapped`.
pub struct MuteButton<'a> {
    pub spoken: &'a str,
    pub muted: bool,
    pub tapped: &'a mut bool,
}

/// What only some sliders have: the minus and the plus handed back as steps, and a value that is a button.
struct Extras<'a> {
    stepping: Option<&'a mut Option<i64>>,
    value_button: Option<(&'a str, &'a mut bool)>,
    size: Size,
    mute: Option<MuteButton<'a>>,
}

impl Default for Extras<'_> {
    fn default() -> Self {
        Extras { stepping: None, value_button: None, size: Size::PHONE, mute: None }
    }
}

fn slider_core(ui: &mut egui::Ui, name: &str, value: &mut i64, min: i64, max: i64, show: &dyn Fn(i64) -> String, extras: Extras) -> Response {
    let Extras { mut stepping, value_button, size, mute } = extras;
    let touch = size.touch;
    let id = ui.make_persistent_id(("phone-slider", name));
    let width = ui.available_width();
    let text = |v: i64| match size.big_value {
        Some(s) => super::theme::big(show(v), s),
        None => mono_sized(show(v), VALUE_SIZE).color(PAPER),
    };
    // the name takes what the widest value leaves, and wraps; the value is at the right end
    let widest = [min, max, *value].into_iter().map(|v| width_of(ui, text(v))).fold(0.0, f32::max);
    let name_galley = galley(ui, mono_sized(name, 12.0), Some((width - widest - 2.0 * SIDE).max(24.0)));
    // the name belongs to its own row: twice the room above it that there is below it
    ui.add_space(ABOVE_NAME);
    let value_height = galley(ui, text(*value), None).size().y;
    // a value that is a button has a touch target of the usual size: its row is that tall, up to the row below it
    let header_height = name_galley.size().y.max(value_height).max(if value_button.is_some() { touch - BELOW_NAME } else { 0.0 });
    let (header, _) = ui.allocate_exact_size(egui::vec2(width, header_height), Sense::hover());
    ui.add_space(BELOW_NAME - ui.spacing().item_spacing.y);
    let (whole, _) = ui.allocate_exact_size(egui::vec2(width, touch), Sense::hover());
    // the button that mutes has a place of its own at the left end of the row, as large as the minus, with the width of GAP between: no tap
    // area of it touches another
    let mute_at = mute.as_ref().map(|_| Rect::from_min_size(whole.min, egui::vec2(touch, touch)));
    let rect = match mute_at {
        Some(m) => Rect::from_min_max(egui::pos2(m.right() + MUTE_GAP, whole.top()), whole.max),
        None => whole,
    };
    let lay = row_sized(rect, size);
    let cy = rect.center().y;
    let old = *value;

    let minus = ui.interact(lay.minus, id.with("minus"), Sense::click());
    let rail = ui.interact(lay.track, id.with("rail"), Sense::CLICK);
    let x = x_of(*value, min, max, lay.left, lay.right);
    let thumb_box = Rect::from_center_size(egui::pos2(x, cy), egui::vec2(touch, touch)).intersect(lay.track);
    let thumb = ui.interact(thumb_box, id.with("thumb"), Sense::drag());
    let plus = ui.interact(lay.plus, id.with("plus"), Sense::click());

    for (button, by) in [(&minus, -1), (&plus, 1)] {
        if button.clicked() {
            match stepping.as_deref_mut() {
                Some(asked) => *asked = Some(by),
                None => *value = stepped(*value, by, min, max),
            }
        }
    }
    // a tap on the line (down and up without moving): the thumb goes there, as it does with the slider of the computer's window
    if rail.clicked() {
        if let Some(at) = rail.interact_pointer_pos() {
            *value = value_at(at.x, min, max, lay.left, lay.right);
        }
    }
    let mut grab = ui.data(|d| d.get_temp::<Grab>(thumb.id));
    // where the finger holds the thumb in this frame, when it does
    let mut following = None;
    if thumb.drag_started() {
        if let Some(at) = thumb.interact_pointer_pos() {
            grab = Some(Grab::Undecided { start: at, offset: at.x - x });
        }
    }
    if thumb.dragged() {
        if let (Some(at), Some(state)) = (thumb.interact_pointer_pos(), grab) {
            let mut scrolled = None;
            let state = match state {
                Grab::Undecided { start, offset } if (at - start).length() >= SLOP => {
                    let moved = at - start;
                    if moved.y.abs() > moved.x.abs() {
                        scrolled = Some(moved.y);
                        Grab::Scroll
                    } else {
                        Grab::Slide { offset }
                    }
                }
                other => other,
            };
            match state {
                Grab::Slide { offset } => {
                    *value = value_at(at.x - offset, min, max, lay.left, lay.right);
                    // the thumb is painted exactly under the finger, between the values too
                    following = Some((at.x - offset).clamp(lay.left, lay.right));
                }
                // the page follows the finger point for point, with no easing that would make it lag behind
                Grab::Scroll => ui.scroll_with_delta_animation(egui::vec2(0.0, scrolled.unwrap_or_else(|| thumb.drag_delta().y)), egui::style::ScrollAnimation::none()),
                Grab::Undecided { .. } => {}
            }
            grab = Some(state);
        }
    }
    // a finger that scrolled the page from the thumb and let go: the page goes on with the speed it had, like it does for a finger that began beside the slider
    if thumb.drag_stopped() && matches!(grab, Some(Grab::Scroll)) {
        let speed = ui.input(|i| i.pointer.velocity().y);
        ui.data_mut(|d| d.insert_temp(fling_id(), speed));
        ui.request_repaint();
    }
    if thumb.drag_stopped() || (!thumb.dragged() && !thumb.drag_started()) {
        grab = None;
    }
    ui.data_mut(|d| match grab {
        Some(g) => {
            d.insert_temp(thumb.id, g);
        }
        None => {
            d.remove::<Grab>(thumb.id);
        }
    });
    // the keyboard: an arrow moves the focused thumb one step; a screen reader steps and sets the value too
    if thumb.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(thumb.id, egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() });
        });
        let steps = ui.input(|i| {
            (i.num_presses(Key::ArrowRight) + i.num_presses(Key::ArrowUp)) as i64 - (i.num_presses(Key::ArrowLeft) + i.num_presses(Key::ArrowDown)) as i64
        });
        *value = stepped(*value, steps, min, max);
    }
    let asked = ui.input(|i| {
        use egui::accesskit::{Action, ActionData};
        let steps = i.num_accesskit_action_requests(thumb.id, Action::Increment) as i64 - i.num_accesskit_action_requests(thumb.id, Action::Decrement) as i64;
        let set = i.accesskit_action_requests(thumb.id, Action::SetValue).filter_map(|r| if let Some(ActionData::NumericValue(v)) = r.data { Some(v) } else { None }).last();
        (steps, set)
    });
    *value = stepped(*value, asked.0, min, max);
    if let Some(v) = asked.1 {
        *value = (v.round() as i64).clamp(min, max);
    }

    let held = matches!(ui.data(|d| d.get_temp::<Grab>(thumb.id)), Some(Grab::Slide { .. }));
    let target_x = x_of(*value, min, max, lay.left, lay.right);
    let shown = show(*value);
    // what is painted: under the finger while it holds the thumb, and otherwise on its way to where the value is (the value itself, and
    // the places that sense a press, are already the new ones)
    let ctx = ui.ctx().clone();
    let x = if held {
        let at = following.unwrap_or(target_x);
        motion::jump(&ctx, id.with("glide"), at);
        at
    } else {
        motion::glide(&ctx, id.with("glide"), target_x, motion::QUICK)
    };
    let grow = motion::glide(&ctx, id.with("grow"), if held { 1.0 } else { 0.0 }, motion::BRIEF);
    // a tick when the finger passes the mark at zero: once for each crossing, not for every shiver of the finger
    if held && zero_in_the_middle(min, max) {
        let key = thumb.id.with("zero");
        let mut crossing = ui.data(|d| d.get_temp::<motion::Crossing>(key)).unwrap_or_default();
        if crossing.moved(x - x_of(0, min, max, lay.left, lay.right)) {
            motion::tick(&ctx);
        }
        ui.data_mut(|d| d.insert_temp(key, crossing));
    } else {
        ui.data_mut(|d| d.remove::<motion::Crossing>(thumb.id.with("zero")));
    }

    // the header: the name at the left, the value at the right, in one style
    let painter = ui.painter();
    painter.galley(egui::pos2(header.left(), header.center().y - name_galley.size().y / 2.0), name_galley, MUTED);
    let value_galley = galley(ui, text(*value), None);
    // the computer's column has the outline round the word inside its sides (the phone's stands 8 out, as it always did)
    let inset = if value_button.is_some() && size.big_value.is_some() { 8.0 } else { 0.0 };
    let value_box = Rect::from_center_size(egui::pos2(header.right() - inset - value_galley.size().x / 2.0, header.center().y), value_galley.size());
    painter.galley(egui::pos2(header.right() - inset - value_galley.size().x, header.center().y - value_galley.size().y / 2.0), value_galley, PAPER);
    if let Some((spoken, tapped)) = value_button {
        // the outline round the word says it can be tapped; the place that senses a tap reaches the sides and the whole row's height
        let hit = Rect::from_min_max(egui::pos2(value_box.left() - SIDE, header.top()), egui::pos2(header.right(), header.bottom()));
        let button = ui.interact(hit, id.with("value-button"), Sense::click());
        let edge = if button.is_pointer_button_down_on() { PAPER } else if button.hovered() { MUTED } else { EDGE };
        ui.painter().rect_stroke(value_box.expand2(egui::vec2(8.0, 4.0)), 2, Stroke::new(1.0, edge), StrokeKind::Outside);
        focus_ring(ui, &button, hit);
        let enabled = ui.is_enabled();
        button.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, spoken));
        if button.clicked() {
            *tapped = true;
        }
    }

    if let (Some(MuteButton { spoken, muted, tapped }), Some(hit)) = (mute, mute_at) {
        let button = ui.interact(hit, id.with("mute-button"), Sense::click());
        let edge = if button.is_pointer_button_down_on() { PAPER } else if button.hovered() { MUTED } else { EDGE };
        ui.painter().rect(hit, 2, INK, Stroke::new(1.0, edge), StrokeKind::Inside);
        paint_speaker(ui.painter(), hit.center(), muted, if ui.is_enabled() { PAPER } else { MUTED });
        focus_ring(ui, &button, hit);
        let enabled = ui.is_enabled();
        button.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, spoken));
        if button.clone().on_hover_text(spoken).clicked() {
            *tapped = true;
        }
    }

    // the line, what is filled, and the mark at zero
    let (from, to) = rail_ends(lay.track.left(), lay.track.right(), x, size.thumb.x);
    painter.rect_filled(Rect::from_min_max(egui::pos2(from, cy - RAIL / 2.0), egui::pos2(to, cy + RAIL / 2.0)), 2, EDGE);
    let zero = zero_in_the_middle(min, max);
    let origin = if zero { x_of(0, min, max, lay.left, lay.right) } else { lay.track.left() };
    // (only what shows beside the thumb: the thumb's edge is 2 wide, and a fill narrower than 2 more is a sliver, not a fill)
    let beside = (x - origin).abs() - size.thumb.x / 2.0;
    if beside > 4.0 {
        let to = x - (x - origin).signum() * size.thumb.x / 2.0;
        painter.rect_filled(Rect::from_min_max(egui::pos2(origin.min(to), cy - RAIL / 2.0), egui::pos2(origin.max(to), cy + RAIL / 2.0)), 0, PAPER);
    }
    if zero {
        painter.rect_filled(Rect::from_center_size(egui::pos2(origin, cy), ZERO_MARK), 0, MUTED);
    }
    // the thumb: white with a dark edge, whatever the finger does. Held, a ring stands around it.
    let thumb_rect = Rect::from_center_size(egui::pos2(x, cy), size.thumb + THUMB_GROWS * grow);
    if grow > 0.0 {
        painter.circle_stroke(thumb_rect.center(), motion::mix(16.0, 26.0, grow), Stroke::new(2.0, EDGE.gamma_multiply(grow)));
    }
    painter.rect(thumb_rect, 2, PAPER, Stroke::new(2.0, INK), StrokeKind::Outside);
    focus_ring(ui, &thumb, thumb_rect.expand(2.0));
    step_button(ui, &minus, false, *value <= min);
    step_button(ui, &plus, true, *value >= max);

    // the value above the finger, on top of everything else, so that nothing it reaches over hides it
    if held {
        let bubble = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, id.with("bubble")));
        let g = galley(ui, mono_sized(&shown, VALUE_SIZE).color(PAPER), None);
        let size = egui::vec2((g.size().x + 20.0).max(44.0), 32.0);
        let screen = ui.ctx().content_rect();
        let cx = x.clamp(screen.left() + size.x / 2.0 + 4.0, screen.right() - size.x / 2.0 - 4.0);
        let at = Rect::from_center_size(egui::pos2(cx, (cy - BUBBLE_RISE).max(screen.top() + size.y / 2.0 + 4.0)), size);
        bubble.rect(at, 2, INK_2, Stroke::new(1.0, EDGE), StrokeKind::Inside);
        bubble.galley(at.center() - g.size() / 2.0, g, PAPER);
    }

    let lower = msg!("window-slider-lower", name = name);
    let higher = msg!("window-slider-higher", name = name);
    let enabled = ui.is_enabled();
    minus.widget_info(|| WidgetInfo::labeled(Role::Button, enabled && *value > min, &lower));
    plus.widget_info(|| WidgetInfo::labeled(Role::Button, enabled && *value < max, &higher));
    thumb.widget_info(|| WidgetInfo::slider(enabled, *value as f64, name));
    let at = *value;
    ui.ctx().accesskit_node_builder(thumb.id, |b| {
        use egui::accesskit::Action;
        b.set_min_numeric_value(min as f64);
        b.set_max_numeric_value(max as f64);
        b.set_numeric_value_step(1.0);
        b.set_value(shown.clone());
        b.add_action(Action::SetValue);
        if at < max {
            b.add_action(Action::Increment);
        }
        if at > min {
            b.add_action(Action::Decrement);
        }
    });
    minus.on_hover_text(lower);
    plus.on_hover_text(higher);
    let mut out = thumb;
    if *value != old {
        out.mark_changed();
    }
    out
}

/// The square minus or plus: an outline in EDGE and a sign painted from two bars, dim when there is nowhere left to go.
fn step_button(ui: &egui::Ui, r: &Response, plus: bool, at_limit: bool) {
    let painter = ui.painter();
    let down = r.is_pointer_button_down_on();
    // at the end of the range the button stays where it is and only dims: the sign is MUTED instead of PAPER and the outline is the faint one
    let stroke = if at_limit { DIM } else if r.hovered() { MUTED } else { EDGE };
    // the ground gives a little when pressed, and comes back softly
    let press = motion::glide(ui.ctx(), r.id.with("press"), if down && !at_limit { 1.0 } else { 0.0 }, motion::BRIEF);
    painter.rect(r.rect, 2, INK.lerp_to_gamma(LINE, press), Stroke::new(1.0, stroke), StrokeKind::Inside);
    let sign = if at_limit { MUTED } else { PAPER };
    let c = r.rect.center();
    painter.rect_filled(Rect::from_center_size(c, egui::vec2(16.0, 2.0)), 0, sign);
    if plus {
        painter.rect_filled(Rect::from_center_size(c, egui::vec2(2.0, 16.0)), 0, sign);
    }
    focus_ring(ui, r, r.rect);
}

/// A row of a list with a switch at the right and the word On or Off in front of it: the word is the second cue next to the fill, so a
/// person who sees no difference between two colours still reads the state. Returns the response of the whole row.
pub fn switch(ui: &mut egui::Ui, name: &str, on: bool) -> Response {
    switch_looking(ui, name, on, true)
}

/// A switch row with no hairline under it, for the top of a block that goes on under it (an alarm: the line comes after the whole block).
pub fn switch_in_block(ui: &mut egui::Ui, name: &str, on: bool) -> Response {
    switch_looking(ui, name, on, false)
}

fn switch_looking(ui: &mut egui::Ui, name: &str, on: bool, line: bool) -> Response {
    let width = ui.available_width();
    let word = |on: bool| mono_sized(if on { msg!("window-switch-on") } else { msg!("window-switch-off") }, 12.0).color(MUTED);
    let (beside, widest) = switch_room(ui, name, width);
    // no word of the label may break: when its widest word does not fit beside the state and the switch, the label has a full-width line
    // of its own and the state and the switch go under it
    // (a label that would need more than two short lines beside them has the line of its own too)
    let stacked = widest > beside || galley(ui, prose_sized(name, 16.0), Some(beside)).rows.len() > 2;
    let label = galley(ui, prose_sized(name, 16.0).color(PAPER), Some(if stacked { width.max(24.0) } else { beside }));
    let height = if stacked { label.size().y + 8.0 + SWITCH.y + 12.0 } else { (label.size().y + 16.0).max(Size::here(ui).touch.max(SWITCH.y + 8.0)) };
    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, height), Sense::click());
    let painter = ui.painter();
    let (label_y, line_y) = if stacked { (rect.top() + 4.0, rect.bottom() - 6.0 - SWITCH.y / 2.0) } else { (rect.center().y - label.size().y / 2.0, rect.center().y) };
    painter.galley(egui::pos2(rect.left(), label_y), label, PAPER);
    let track = Rect::from_center_size(egui::pos2(rect.right() - SWITCH.x / 2.0, line_y), SWITCH);
    let word = galley(ui, word(on), None);
    painter.galley(egui::pos2(track.left() - SIDE - word.size().x, line_y - word.size().y / 2.0), word, MUTED);
    // the knob slides and the colour fades along (the word and the state a screen reader hears are the real ones at once)
    if line {
        painter.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, LINE));
    }
    paint_switch(ui, &r, track, on, name);
    r
}

/// The track and the knob of a switch in `track`, with the colour and the knob sliding along, the focus ring and what a screen reader hears.
fn paint_switch(ui: &egui::Ui, r: &Response, track: Rect, on: bool, name: &str) {
    let painter = ui.painter();
    let along = motion::glide(ui.ctx(), ui.make_persistent_id(("phone-switch", name)).with("knob"), if on { 1.0 } else { 0.0 }, motion::QUICK);
    painter.rect(track, 2, INK.lerp_to_gamma(PAPER, along), Stroke::new(1.0, EDGE), StrokeKind::Inside);
    let knob = Vec2::splat(SWITCH.y - 8.0);
    let knob_x = motion::mix(track.left() + 4.0 + knob.x / 2.0, track.right() - 4.0 - knob.x / 2.0, along);
    painter.rect_filled(Rect::from_center_size(egui::pos2(knob_x, track.center().y), knob), 1, knob_colour(along));
    focus_ring(ui, r, track);
    let enabled = ui.is_enabled();
    r.widget_info(|| WidgetInfo::selected(Role::Switch, enabled, on, name));
}

/// The word On or Off and the switch, as wide as they are, at `at` (the right end of the switch, and its middle). Returns the response and the
/// left end of the word. Part of the computer's rows, where the switch sits beside other things and not at the end of a full-width row.
fn switch_at(ui: &egui::Ui, id: egui::Id, name: &str, on: bool, right: f32, y: f32) -> (Response, f32) {
    let track = Rect::from_center_size(egui::pos2(right - SWITCH.x / 2.0, y), SWITCH);
    let word = galley(ui, mono_sized(if on { msg!("window-switch-on") } else { msg!("window-switch-off") }, 12.0).color(MUTED), None);
    let word_room = width_of(ui, mono_sized(msg!("window-switch-on"), 12.0)).max(width_of(ui, mono_sized(msg!("window-switch-off"), 12.0)));
    ui.painter().galley(egui::pos2(track.left() - SIDE - word.size().x, y - word.size().y / 2.0), word, MUTED);
    let r = ui.interact(track.expand2(egui::vec2(SIDE + word_room, (Size::here(ui).touch - SWITCH.y).max(0.0) / 2.0)), id, Sense::click());
    paint_switch(ui, &r, track, on, name);
    (r, track.left() - SIDE - word_room)
}

/// The width the word On or Off and the switch take together.
fn switch_width(ui: &egui::Ui) -> f32 {
    width_of(ui, mono_sized(msg!("window-switch-on"), 12.0)).max(width_of(ui, mono_sized(msg!("window-switch-off"), 12.0))) + SIDE + SWITCH.x
}

/// A switch with its words beside it on one line, as wide as it needs: the word On or Off, the switch and the name after it. For the computer's
/// forms (a soft start), where a full-width row would hold five words and a lot of air.
pub fn switch_inline(ui: &mut egui::Ui, name: &str, on: bool) -> Response {
    let g = galley(ui, prose_sized(name, 14.0).color(PAPER), Some((ui.available_width() - switch_width(ui) - 2.0 * SIDE).max(60.0)));
    let width = switch_width(ui) + SIDE + g.size().x;
    let height = Size::here(ui).touch.max(g.size().y + 8.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
    let (r, _) = switch_at(ui, ui.make_persistent_id(("phone-switch-inline", name)), name, on, rect.left() + switch_width(ui), rect.center().y);
    ui.painter().galley(egui::pos2(rect.right() - g.size().x, rect.center().y - g.size().y / 2.0), g, PAPER);
    r
}

/// What a row of the computer's alarms (or rules) shows: a big `lead` (the time), `main` over `detail` and `extra`, a switch (when `on` is
/// given) and an action. The words of `main` and `detail` are not cut: they wrap, and when there is too little room the switch and the
/// action go under them.
pub struct DeskRow<'a> {
    pub lead: &'a str,
    pub main: &'a str,
    pub detail: &'a str,
    pub extra: &'a str,
    pub switch: Option<(&'a str, bool)>,
    pub action: &'a str,
    pub about: &'a str,
    pub dim: bool,
    /// Draw the hairline under the row. A list that puts more under a row draws it itself, below that (see [row_end]).
    pub line: bool,
}

/// One row of a list on the computer: everything on one line with a hairline under it (see [DeskRow]). Returns the switch's response (when
/// there is one) and the action's.
pub fn desk_row(ui: &mut egui::Ui, row: &DeskRow) -> (Option<Response>, Response) {
    let width = ui.available_width();
    let touch = Size::here(ui).touch;
    let lead = (!row.lead.is_empty()).then(|| galley(ui, mono_sized(row.lead, 28.0).color(if row.dim { MUTED } else { PAPER }), None));
    let lead_room = lead.as_ref().map_or(0.0, |g| g.size().x + 24.0);
    let action_g = galley(ui, prose_sized(row.action, 14.0).color(PAPER), None);
    let action_room = action_g.size().x.max(touch);
    let right_room = row.switch.map_or(0.0, |_| switch_width(ui) + 16.0) + action_room;
    // the words keep at least this much beside the time and the controls: with less, the controls go under them
    let wanted = 200.0_f32.min(width * 0.4);
    let stacked = width - lead_room - right_room - 16.0 < wanted;
    let text_width = if stacked { (width - lead_room).max(60.0) } else { (width - lead_room - right_room - 16.0).max(60.0) };
    let main = (!row.main.is_empty()).then(|| galley(ui, prose_sized(row.main, 15.0).color(PAPER), Some(text_width)));
    let detail = (!row.detail.is_empty()).then(|| galley(ui, prose_sized(row.detail, 12.0).color(MUTED), Some(text_width)));
    let extra = (!row.extra.is_empty()).then(|| galley(ui, prose_sized(row.extra, 12.0).color(MUTED), Some(text_width)));
    let text_height: f32 = [&main, &detail, &extra].iter().filter_map(|g| g.as_ref()).map(|g| g.size().y + 2.0).sum::<f32>() - 2.0;
    let lead_height = lead.as_ref().map_or(0.0, |g| g.size().y);
    let top_height = text_height.max(lead_height).max(0.0);
    let height = if stacked { top_height + 12.0 + touch + 8.0 } else { (top_height + 24.0).max(touch + 16.0) };
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
    let painter = ui.painter();
    let top_mid = if stacked { rect.top() + 8.0 + top_height / 2.0 } else { rect.center().y };
    if let Some(g) = lead {
        painter.galley(egui::pos2(rect.left(), top_mid - g.size().y / 2.0), g, PAPER);
    }
    let mut y = top_mid - text_height / 2.0;
    for (g, colour) in [(main, PAPER), (detail, MUTED), (extra, MUTED)] {
        if let Some(g) = g {
            let h = g.size().y + 2.0;
            painter.galley(egui::pos2(rect.left() + lead_room, y), g, colour);
            y += h;
        }
    }
    // the controls: at the right of the line, or under the words (at the right, so the switch and Remove stay where the eye looks for them)
    let line_y = if stacked { rect.bottom() - 4.0 - touch / 2.0 } else { rect.center().y };
    let right = rect.right();
    let hit = Rect::from_center_size(egui::pos2(right - action_room / 2.0, line_y), egui::vec2(action_room, touch));
    // the switch is made first, so the keyboard reaches it before the action at its right (the order of the eye)
    let switched = row.switch.map(|(name, on)| switch_at(ui, ui.make_persistent_id(("desk-row-switch", row.lead, row.main, name)), name, on, right - action_room - 16.0, line_y).0);
    let id = ui.make_persistent_id(("desk-row-action", row.main, row.lead, row.about));
    let remove = ui.interact(hit, id, Sense::click());
    let at = egui::pos2(right - action_g.size().x, line_y - action_g.size().y / 2.0);
    let painter = ui.painter();
    painter.hline(at.x..=at.x + action_g.size().x, at.y + action_g.size().y + 3.0, Stroke::new(1.0, if remove.is_pointer_button_down_on() { PAPER } else { EDGE }));
    painter.galley(at, action_g, PAPER);
    focus_ring(ui, &remove, hit);
    let enabled = ui.is_enabled();
    remove.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, row.about));
    if row.line {
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, LINE));
    }
    (switched, remove)
}

/// The hairline under a [desk_row] that has more below it (a button, an open form), so what is below still reads as part of that row.
pub fn row_end(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 9.0), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, LINE));
}

/// The colour of the switch's knob when the switch is `along` of the way from off (0) to on (1): grey on the dark track, dark on the white
/// one, and a smooth fade between, with no step. Around the middle the knob is close to the track's colour for a few frames, and that is all right: it
/// is a movement of 150 ms.
fn knob_colour(along: f32) -> Color32 {
    MUTED.lerp_to_gamma(INK, along)
}

/// The width a switch row of this `width` gives its label when the state and the switch sit beside it, and the width of the label's widest word.
fn switch_room(ui: &egui::Ui, name: &str, width: f32) -> (f32, f32) {
    let on = mono_sized(msg!("window-switch-on"), 12.0);
    let off = mono_sized(msg!("window-switch-off"), 12.0);
    let word_room = width_of(ui, on).max(width_of(ui, off));
    let beside = (width - word_room - SWITCH.x - 3.0 * SIDE).max(24.0);
    let widest = name.split_whitespace().map(|w| width_of(ui, prose_sized(w, 16.0))).fold(0.0, f32::max);
    (beside, widest)
}

/// A joined row of choices, one of them selected (white, with dark text). Returns the one that was tapped. When the words do not fit
/// side by side the row breaks into rows of choices that are as wide as the screen, never narrower than their longest word.
pub fn choices(ui: &mut egui::Ui, name: &str, options: &[String], selected: usize) -> Option<usize> {
    choices_looking(ui, name, options, selected, false, None)
}

/// The same, and on the computer the name has a hover text that says what the setting does (the phone has no hover).
pub fn choices_tip(ui: &mut egui::Ui, name: &str, options: &[String], selected: usize, tip: &str) -> Option<usize> {
    choices_looking(ui, name, options, selected, false, Size::on_desk(ui).then_some(tip))
}

/// The same row as wide as its words need, with no name drawn over it (a screen reader still hears the name): for the computer's forms, where it
/// stands beside other fields. It is one row; when it does not fit in what is left of the line it is as wide as the line and may break, as above.
pub fn choices_inline(ui: &mut egui::Ui, name: &str, options: &[String], selected: usize) -> Option<usize> {
    choices_looking(ui, name, options, selected, true, None)
}

fn choices_looking(ui: &mut egui::Ui, name: &str, options: &[String], selected: usize, inline: bool, tip: Option<&str>) -> Option<usize> {
    let word = |o: &str, colour: Color32| prose_sized(o, 14.0).color(colour);
    let longest = options.iter().map(|o| width_of(ui, word(o, PAPER))).fold(0.0, f32::max);
    let mut width = ui.available_width();
    if inline {
        width = width.min(options.len() as f32 * (longest + 24.0).max(Size::here(ui).touch));
    } else {
        let label = galley(ui, mono_sized(name, 12.0), Some(width));
        let (at, r) = ui.allocate_exact_size(label.size(), Sense::hover());
        ui.painter().galley(at.min, label, MUTED);
        if let Some(tip) = tip {
            r.on_hover_text(tip);
        }
    }
    let touch = Size::here(ui).touch;
    let per_row = ((width / (longest + 16.0).max(touch)).floor() as usize).clamp(1, options.len().max(1));
    let rows = options.len().div_ceil(per_row);
    let per_row = options.len().div_ceil(rows.max(1)).max(1);
    let id = ui.make_persistent_id(("phone-choices", name));
    // the mark is where the glide has it: between two choices on its way, and exactly on one at rest
    let mark = motion::glide(ui.ctx(), id.with("mark"), selected as f32, motion::QUICK);
    let mut tapped = None;
    for (n, chunk) in options.chunks(per_row).enumerate() {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, touch), Sense::hover());
        let each = width / chunk.len() as f32;
        let seg_at = |k: usize| Rect::from_min_size(egui::pos2(rect.left() + k as f32 * each, rect.top()), egui::vec2(each, touch));
        let first = n * per_row;
        // the choices first, then the mark over them (a choice's width is one step of the mark), then the words
        for k in 0..chunk.len() {
            ui.painter().rect(seg_at(k), 0, INK, Stroke::new(1.0, EDGE), StrokeKind::Inside);
        }
        let (lo, hi) = (mark.max(first as f32), (mark + 1.0).min((first + chunk.len()) as f32));
        if hi > lo {
            let from = rect.left() + (lo - first as f32) * each;
            ui.painter().rect(Rect::from_min_max(egui::pos2(from, rect.top()), egui::pos2(from + (hi - lo) * each, rect.bottom())), 0, PAPER, Stroke::new(1.0, EDGE), StrokeKind::Inside);
        }
        for (k, option) in chunk.iter().enumerate() {
            let i = first + k;
            let seg = seg_at(k);
            let r = ui.interact(seg, id.with(i), Sense::click());
            let on = i == selected;
            // the words go dark where the mark is under them and light where it is not
            let under = (1.0 - (mark - i as f32).abs()).clamp(0.0, 1.0);
            let painter = ui.painter();
            let g = galley(ui, word(option, PAPER.lerp_to_gamma(INK, under)), Some((each - 2.0 * 4.0).max(8.0)));
            painter.galley(seg.center() - g.size() / 2.0, g, PAPER);
            focus_ring(ui, &r, seg);
            let enabled = ui.is_enabled();
            r.widget_info(|| WidgetInfo::selected(Role::RadioButton, enabled, on, option));
            ui.ctx().accesskit_node_builder(r.id, |b| b.set_description(name));
            if r.clicked() {
                tapped = Some(i);
            }
        }
    }
    tapped
}

/// The profile buttons: square buttons in rows of `per_row`, 8 apart, each as wide as an equal share of the row. A name that does not fit ends in
/// "..."; a screen reader hears the whole name. Returns the one that was tapped.
pub fn profile_buttons(ui: &mut egui::Ui, names: &[String], per_row: usize) -> Option<usize> {
    profile_buttons_sized(ui, names, per_row, TOUCH, 16.0)
}

/// The same with buttons `height` tall and the names `text` big.
pub fn profile_buttons_sized(ui: &mut egui::Ui, names: &[String], per_row: usize, height: f32, text: f32) -> Option<usize> {
    let width = ui.available_width();
    let per_row = per_row.max(1);
    let gap = 8.0;
    let each = ((width - gap * (per_row as f32 - 1.0)) / per_row as f32).max(8.0);
    let mut tapped = None;
    for (n, chunk) in names.chunks(per_row).enumerate() {
        if n > 0 {
            ui.add_space(gap);
        }
        let (row, _) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
        for (k, name) in chunk.iter().enumerate() {
            let seg = Rect::from_min_size(egui::pos2(row.left() + k as f32 * (each + gap), row.top()), egui::vec2(each, height));
            let r = ui.interact(seg, ui.make_persistent_id(("phone-profile", name)), Sense::click());
            let g = egui::WidgetText::from(prose_sized(name, text).color(PAPER)).into_galley(ui, Some(egui::TextWrapMode::Truncate), (each - 12.0).max(8.0), egui::TextStyle::Body);
            let cut = g.elided;
            let painter = ui.painter();
            let press = motion::glide(ui.ctx(), r.id.with("press"), if r.is_pointer_button_down_on() { 1.0 } else { 0.0 }, motion::BRIEF);
            painter.rect(seg, 2, INK.lerp_to_gamma(LINE, press), Stroke::new(1.0, if r.hovered() { MUTED } else { EDGE }), StrokeKind::Inside);
            painter.galley(seg.center() - g.size() / 2.0, g, PAPER);
            focus_ring(ui, &r, seg);
            let enabled = ui.is_enabled();
            r.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
            if cut {
                r.clone().on_hover_text(name);
            }
            if r.clicked() {
                tapped = Some(n * per_row + k);
            }
        }
    }
    tapped
}

/// The most of a row's width its value (the word at the right, in mono) may take: a longer value wraps in that room, so the name keeps the rest.
const VALUE_SHARE: f32 = 0.45;

/// A page narrower than this (the largest text on a small phone) puts every value of a row under its name.
const VALUE_UNDER_BELOW: f32 = 260.0;

/// A row of a list of pages: its name at the left, what is behind it at the right (empty: nothing), a chevron, a hairline under it, 52 points tall: `value` is in mono and wraps when it is long (a room's
/// name), never over the name. A row that is not enabled is drawn in the quiet colour, name, value and chevron, so it is told from a row that
/// works. A screen reader hears the name, and the value as its description.
pub fn list_row_with(ui: &mut egui::Ui, label: &str, value: &str) -> Response {
    let width = ui.available_width();
    let enabled = ui.is_enabled();
    let (ink, quiet) = if enabled { (PAPER, MUTED) } else { (MUTED, DIM) };
    let chevron_room = 32.0;
    let share = ((width - chevron_room) * VALUE_SHARE).max(24.0);
    // a value with a word that is wider than its share (a room's long name at the largest text) goes under the name, where it has the whole
    // width: no word is broken to make it fit
    // (and at the largest text, where the page is narrow, every value does: the rows all have one shape)
    let stacked = !value.is_empty() && (width < VALUE_UNDER_BELOW || value.split_whitespace().any(|w| width_of(ui, mono_sized(w, 13.0)) > share));
    let value_galley = (!value.is_empty()).then(|| galley(ui, mono_sized(value, 13.0).color(ink), Some(if stacked { (width - chevron_room).max(24.0) } else { share })));
    let value_room = if stacked { 0.0 } else { value_galley.as_ref().map_or(0.0, |g| g.size().x + 12.0) };
    let g = galley(ui, prose_sized(label, 16.0).color(ink), Some((width - chevron_room - value_room).max(24.0)));
    let under = if stacked { value_galley.as_ref().map_or(0.0, |v| v.size().y + 4.0) } else { 0.0 };
    let height = (g.size().y.max(value_galley.as_ref().map_or(0.0, |v| if stacked { 0.0 } else { v.size().y })) + under + 16.0).max(52.0);
    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, height), Sense::click());
    let painter = ui.painter();
    let top = if stacked { rect.top() + 8.0 } else { rect.center().y - g.size().y / 2.0 };
    painter.galley(egui::pos2(rect.left(), top), g.clone(), ink);
    if let Some(v) = value_galley {
        if stacked {
            painter.galley(egui::pos2(rect.left(), top + g.size().y + 4.0), v, ink);
        } else {
            painter.galley(egui::pos2(rect.right() - chevron_room + 4.0 - v.size().x, rect.center().y - v.size().y / 2.0), v, ink);
        }
    }
    let c = egui::pos2(rect.right() - 10.0, rect.center().y);
    let stroke = Stroke::new(2.0, if r.is_pointer_button_down_on() { PAPER } else { quiet });
    painter.line_segment([egui::pos2(c.x - 5.0, c.y - 8.0), egui::pos2(c.x + 3.0, c.y)], stroke);
    painter.line_segment([egui::pos2(c.x + 3.0, c.y), egui::pos2(c.x - 5.0, c.y + 8.0)], stroke);
    painter.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, LINE));
    focus_ring(ui, &r, rect);
    r.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    if !value.is_empty() {
        ui.ctx().accesskit_node_builder(r.id, |b| b.set_description(value));
    }
    r
}

/// The name over a group of rows, in the small muted mono of the other names (a slider's, a choice's): some air above, a little under it.
pub fn group_label(ui: &mut egui::Ui, text: &str) {
    ui.add_space(18.0);
    field_label(ui, text);
}

/// A line of explanation under a heading or a row: small muted prose that wraps, the same on every page.
pub fn note(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(prose_sized(text, 12.0).color(MUTED)).wrap());
}

/// The name over a field or a row of choices (a time, the days), in the small muted mono: the same as the name a row of choices draws itself.
pub fn field_label(ui: &mut egui::Ui, text: &str) {
    let g = galley(ui, mono_sized(text, 12.0).color(MUTED), Some(ui.available_width()));
    let (at, _) = ui.allocate_exact_size(g.size(), Sense::hover());
    ui.painter().galley(at.min, g, MUTED);
    ui.add_space(4.0);
}

/// The end of a block (an alarm, a rule): a hairline with clearly more air around it than there is between the lines inside the block.
pub fn block_end(ui: &mut egui::Ui) {
    ui.add_space(8.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.center().y, Stroke::new(1.0, LINE));
    ui.add_space(22.0);
}

/// Words with a line under them, for what is not the main thing on the screen (Undo, Save): 48 points tall, as wide as the words.
pub fn text_action(ui: &mut egui::Ui, label: &str) -> Response {
    text_action_about(ui, label, label)
}

/// The same, and a screen reader hears `about` (names what the action is for: "Remove the alarm at 7:00").
pub fn text_action_about(ui: &mut egui::Ui, label: &str, about: &str) -> Response {
    text_action_in(ui, label, about, None)
}

/// A text action in a row of them: the same padding at both sides of the word (about half the control height less 6), so the gaps between the
/// words in the row are all the same, and none is narrower than the control height. The row must have no space of its own between them.
pub fn text_action_even(ui: &mut egui::Ui, label: &str) -> Response {
    text_action_even_about(ui, label, label)
}

/// The same, and a screen reader hears `about`.
pub fn text_action_even_about(ui: &mut egui::Ui, label: &str, about: &str) -> Response {
    let pad = Size::here(ui).touch / 2.0 - 6.0;
    text_action_in(ui, label, about, Some(pad))
}

fn text_action_in(ui: &mut egui::Ui, label: &str, about: &str, pad: Option<f32>) -> Response {
    // wraps when the words are wider than the page (the largest text, a long translation)
    let g = galley(ui, prose_sized(label, 16.0).color(PAPER), Some(ui.available_width() - 2.0 * pad.unwrap_or(0.0)));
    let touch = Size::here(ui).touch;
    let side = pad.unwrap_or(0.0);
    let (rect, r) = ui.allocate_exact_size(egui::vec2((g.size().x + 2.0 * side).max(touch), g.size().y.max(touch)), Sense::click());
    let painter = ui.painter();
    let at = egui::pos2(rect.left() + side, rect.center().y - g.size().y / 2.0);
    let line = at.y + g.size().y + 3.0;
    painter.hline(at.x..=at.x + g.size().x, line, Stroke::new(1.0, if r.is_pointer_button_down_on() { PAPER } else { EDGE }));
    painter.galley(at, g, PAPER);
    focus_ring(ui, &r, rect);
    let enabled = ui.is_enabled();
    r.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, about));
    r
}

/// Less room than this beside a queue title and the length goes under the title.
const TIME_BESIDE_MIN: f32 = 140.0;

/// A row of the queue: its place, the track and its length, 64 tall. The track that plays has a bar at its left edge and a lighter ground (never
/// blue: blue is the play button); a row that is open has the lighter ground too. A screen reader hears `label`.
pub fn queue_row(ui: &mut egui::Ui, place: &str, title: &str, time: &str, label: &str, playing: bool, open: bool) -> Response {
    let width = ui.available_width();
    let (pg, tg) = (galley(ui, mono_sized(place, 12.0).color(MUTED), None), galley(ui, mono_sized(time, 12.0).color(MUTED), None));
    let place_room = 36.0;
    let beside = (width - place_room - tg.size().x - 3.0 * SIDE).max(24.0);
    // with little room beside the title (the largest text) the length goes under it and the title gets the whole width
    let under = beside < TIME_BESIDE_MIN;
    let text_room = if under { (width - place_room - 2.0 * SIDE).max(24.0) } else { beside };
    // a long title wraps (the largest text has little room): the row grows, no title is cut
    let name = galley(ui, prose_sized(title, 16.0).color(PAPER), Some(text_room));
    let below = if under { tg.size().y + 4.0 } else { 0.0 };
    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, (name.size().y + below + 24.0).max(64.0)), Sense::click());
    let painter = ui.painter();
    if playing || open {
        painter.rect_filled(rect, 0, INK_2);
    }
    if playing {
        painter.rect_filled(Rect::from_min_size(rect.min, egui::vec2(3.0, rect.height())), 0, PAPER);
    }
    painter.galley(egui::pos2(rect.left() + SIDE, rect.center().y - pg.size().y / 2.0), pg, MUTED);
    let text_top = rect.center().y - (name.size().y + below) / 2.0;
    let name_bottom = text_top + name.size().y;
    painter.galley(egui::pos2(rect.left() + SIDE + place_room, text_top), name, PAPER);
    if under {
        painter.galley(egui::pos2(rect.left() + SIDE + place_room, name_bottom + 4.0), tg, MUTED);
    } else {
        painter.galley(egui::pos2(rect.right() - SIDE - tg.size().x, rect.center().y - tg.size().y / 2.0), tg, MUTED);
    }
    painter.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, LINE));
    focus_ring(ui, &r, rect);
    let enabled = ui.is_enabled();
    r.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    r
}

/// A row with a name at the left (it wraps when it is long) and a word with a line under it at the right, for something to do with that name
/// (Remove, Play). At least 48 points tall. The returned response is the word's; a screen reader hears `about` for it, which names what it is about.
pub fn name_with_action(ui: &mut egui::Ui, name: &str, action: &str, about: &str) -> Response {
    name_detail_action(ui, name, "", action, about)
}

/// The same row with a line of `detail` under the name, in the small muted words (what kind of thing it is). Empty: no line.
pub fn name_detail_action(ui: &mut egui::Ui, name: &str, detail: &str, action: &str, about: &str) -> Response {
    let r = name_detail_action_open(ui, name, detail, action, about);
    ui.painter().hline(r.1.x_range(), r.1.bottom() - 0.5, Stroke::new(1.0, LINE));
    r.0
}

/// The same row without the line under it, for a row that has more under its words (`end_row` draws the line after that). Also where the row is.
pub fn name_detail_action_open(ui: &mut egui::Ui, name: &str, detail: &str, action: &str, about: &str) -> (Response, Rect) {
    let width = ui.available_width();
    let touch = Size::here(ui).touch;
    let ag = galley(ui, prose_sized(action, 16.0).color(PAPER), Some(width.max(24.0)));
    let room = ag.size().x.max(touch);
    // the name keeps at least this share of the width: with less, the action goes under the name and the name has the whole width
    let stacked = width - room - 16.0 < width * NAME_SHARE;
    let text_width = if stacked { width.max(24.0) } else { (width - room - 16.0).max(24.0) };
    let ng = galley(ui, prose_sized(name, 16.0).color(PAPER), Some(text_width));
    let dg = (!detail.is_empty()).then(|| galley(ui, mono_sized(detail, 11.0).color(MUTED), Some(text_width)));
    let text_height = ng.size().y + dg.as_ref().map_or(0.0, |d| d.size().y + 2.0);
    let height = if stacked { text_height + 8.0 + touch.max(ag.size().y) } else { (text_height + 16.0).max(touch) };
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
    let hit = if stacked {
        Rect::from_min_size(egui::pos2(rect.left(), rect.bottom() - touch.max(ag.size().y)), egui::vec2(room, touch.max(ag.size().y)))
    } else {
        Rect::from_min_size(egui::pos2(rect.right() - room, rect.top()), egui::vec2(room, height))
    };
    let r = ui.interact(hit, ui.make_persistent_id(("name-action", name, action, about)), Sense::click());
    let painter = ui.painter();
    let top = if stacked { rect.top() + 8.0 } else { rect.center().y - text_height / 2.0 };
    let name_bottom = top + ng.size().y;
    painter.galley(egui::pos2(rect.left(), top), ng, PAPER);
    if let Some(d) = dg {
        painter.galley(egui::pos2(rect.left(), name_bottom + 2.0), d, MUTED);
    }
    let at = if stacked { egui::pos2(rect.left(), hit.center().y - ag.size().y / 2.0) } else { egui::pos2(rect.right() - ag.size().x, rect.center().y - ag.size().y / 2.0) };
    painter.hline(at.x..=at.x + ag.size().x, at.y + ag.size().y + 3.0, Stroke::new(1.0, if r.is_pointer_button_down_on() { PAPER } else { EDGE }));
    painter.galley(at, ag, PAPER);
    focus_ring(ui, &r, hit);
    let enabled = ui.is_enabled();
    r.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, about));
    (r, rect)
}

/// A row like `name_detail_action_open` with two words for it: the first the main one (Play), the second quiet and opening more under the row
/// (Queue), as a row of the queue opens its buttons. An open row has the lighter ground, the second word turns white, and a screen reader hears
/// it as open or closed. Too little room beside the name (the largest text): both words go under it, at its left edge, as the one word does.
/// Returns the two words' responses and where the row is. `enabled` false dims the second word and lets no tap through it.
#[allow(clippy::too_many_arguments)]
pub fn name_detail_two_actions(ui: &mut egui::Ui, name: &str, detail: &str, first: (&str, &str), second: (&str, &str), open: bool, enabled: bool, first_enabled: bool) -> (Response, Response, Rect) {
    let width = ui.available_width();
    let touch = Size::here(ui).touch;
    // wide enough that a slip of the thumb on Queue does not land on Play, which can replace what plays
    let gap = 16.0;
    let dim = |c: Color32, quiet: bool| if (quiet && enabled) || (!quiet && first_enabled) { c } else { DIM };
    let g1 = galley(ui, prose_sized(first.0, 16.0).color(PAPER), Some(width.max(24.0)));
    let g2 = galley(ui, prose_sized(second.0, 16.0).color(PAPER), Some(width.max(24.0)));
    let (room1, room2) = (g1.size().x.max(touch), g2.size().x.max(touch));
    let stacked = width - room1 - room2 - gap - 8.0 < width * NAME_SHARE;
    let text_width = if stacked { width.max(24.0) } else { (width - room1 - room2 - gap - 8.0).max(24.0) };
    let ng = galley(ui, prose_sized(name, 16.0).color(PAPER), Some(text_width));
    let dg = (!detail.is_empty()).then(|| galley(ui, mono_sized(detail, 11.0).color(MUTED), Some(text_width)));
    let text_height = ng.size().y + dg.as_ref().map_or(0.0, |d| d.size().y + 2.0);
    let row_touch = touch.max(g1.size().y).max(g2.size().y);
    let height = if stacked { text_height + 8.0 + row_touch } else { (text_height + 16.0).max(touch) };
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
    let (hit1, hit2) = if stacked {
        let top = rect.bottom() - row_touch;
        (Rect::from_min_size(egui::pos2(rect.left(), top), egui::vec2(room1, row_touch)), Rect::from_min_size(egui::pos2(rect.left() + room1 + gap, top), egui::vec2(room2, row_touch)))
    } else {
        (Rect::from_min_size(egui::pos2(rect.right() - room2 - gap - room1, rect.top()), egui::vec2(room1, height)), Rect::from_min_size(egui::pos2(rect.right() - room2, rect.top()), egui::vec2(room2, height)))
    };
    let r1 = ui.interact(hit1, ui.make_persistent_id(("name-actions-1", name, first.1)), if first_enabled { Sense::click() } else { Sense::hover() });
    let r2 = ui.interact(hit2, ui.make_persistent_id(("name-actions-2", name, second.1)), if enabled { Sense::click() } else { Sense::hover() });
    let painter = ui.painter();
    if open {
        painter.rect_filled(rect, 0, INK_2);
    }
    let top = if stacked { rect.top() + 8.0 } else { rect.center().y - text_height / 2.0 };
    let name_bottom = top + ng.size().y;
    painter.galley(egui::pos2(rect.left(), top), ng, PAPER);
    if let Some(d) = dg {
        painter.galley(egui::pos2(rect.left(), name_bottom + 2.0), d, MUTED);
    }
    for (g, hit, r, quiet) in [(&g1, hit1, &r1, false), (&g2, hit2, &r2, true)] {
        let at = if stacked { egui::pos2(hit.left(), hit.center().y - g.size().y / 2.0) } else { egui::pos2(hit.right() - g.size().x, rect.center().y - g.size().y / 2.0) };
        let line = if r.is_pointer_button_down_on() || (quiet && open) { PAPER } else { EDGE };
        painter.hline(at.x..=at.x + g.size().x, at.y + g.size().y + 3.0, Stroke::new(1.0, dim(line, quiet)));
        painter.galley(at, g.clone(), dim(if quiet && !open { MUTED } else { PAPER }, quiet));
    }
    painter.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, if open { PAPER } else { LINE }));
    focus_ring(ui, &r1, hit1);
    focus_ring(ui, &r2, hit2);
    r1.widget_info(|| WidgetInfo::labeled(Role::Button, first_enabled, first.1));
    r2.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, second.1));
    ui.ctx().accesskit_node_builder(r2.id, |b| b.set_expanded(open));
    (r1, r2, rect)
}

/// The line that ends a row begun with `name_detail_action_open`, as wide as the page.
pub fn end_row(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.center().y, Stroke::new(1.0, LINE));
}

/// The share of a row's width a name keeps beside its action (see `name_detail_action`).
const NAME_SHARE: f32 = 0.6;

/// A button as wide as the screen with its words at the left: outlined in EDGE, so the outline is a line a person can see.
pub fn button(ui: &mut egui::Ui, label: &str) -> Response {
    button_looking(ui, label, false, label)
}

/// The same button, and a screen reader hears `about` (a short label like "5 min" that is one of a row with a name of its own).
pub fn button_about(ui: &mut egui::Ui, label: &str, about: &str) -> Response {
    button_looking(ui, label, false, about)
}

/// The same button filled in white with dark words, the look of a picked choice: for the answer that is the safe one of a question.
pub fn button_filled(ui: &mut egui::Ui, label: &str) -> Response {
    button_looking(ui, label, true, label)
}

/// An action on a page that is not a form's own: a button as wide as the page on the phone, a text action on the computer's tabs (Reload, Read the
/// list again, as Remove and Undo are).
pub fn page_action(ui: &mut egui::Ui, label: &str) -> Response {
    if Size::on_desk(ui) {
        text_action(ui, label)
    } else {
        button(ui, label)
    }
}

/// The button that finishes a form ("Add alarm", "Add rule"). On the computer's tabs it is bordered like the other buttons but its words are in the
/// window's reading type with the first letter raised, as in the design, so it does not stand out as another kind of button between the text actions.
/// The phone keeps its mono capitals.
pub fn form_button(ui: &mut egui::Ui, label: &str) -> Response {
    if Size::on_desk(ui) {
        button_text(ui, label, false, label, true)
    } else {
        button(ui, label)
    }
}

fn button_looking(ui: &mut egui::Ui, label: &str, filled: bool, about: &str) -> Response {
    button_text(ui, label, filled, about, false)
}

fn button_text(ui: &mut egui::Ui, label: &str, filled: bool, about: &str, reading: bool) -> Response {
    let mut width = ui.available_width();
    let touch = Size::here(ui).touch;
    let colour = if filled { INK } else { PAPER };
    let words = if reading { prose_sized(super::theme::capitalised(label), 14.0).color(colour) } else { mono_sized(label, 13.0).color(colour) };
    let g = galley(ui, words, Some((width - 28.0).max(24.0)));
    // on the computer a button is as wide as its words need, not as wide as the page
    if touch < TOUCH {
        width = width.min(g.size().x + 28.0);
    }
    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, (g.size().y + 16.0).max(touch)), Sense::click());
    let painter = ui.painter();
    let (fill, stroke) = if filled {
        (if r.is_pointer_button_down_on() { MUTED } else { PAPER }, PAPER)
    } else {
        (if r.is_pointer_button_down_on() { LINE } else { INK }, if r.hovered() { MUTED } else { EDGE })
    };
    painter.rect(rect, 2, fill, Stroke::new(1.0, stroke), StrokeKind::Inside);
    painter.galley(egui::pos2(rect.left() + 14.0, rect.center().y - g.size().y / 2.0), g, if filled { INK } else { PAPER });
    focus_ring(ui, &r, rect);
    let enabled = ui.is_enabled();
    r.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, about));
    r
}

/// How tall the fade at the foot of a page that goes on is.
const FADE: f32 = 28.0;

/// Whether a page has more below what is in view: the offset and the content are in points of the page.
pub fn goes_on(view: f32, offset: f32, content: f32) -> bool {
    offset + view < content - 1.0
}

/// A fade into the ground at the foot of the page while it goes on below: a row that is cut by the bar is then seen to continue.
pub fn scroll_fade(ui: &egui::Ui, view: Rect, offset: f32, content: f32) {
    if !goes_on(view.height(), offset, content) {
        return;
    }
    let top = Rect::from_min_max(egui::pos2(view.left(), view.bottom() - FADE), view.right_bottom());
    let (clear, solid) = (INK.gamma_multiply(0.0), INK);
    let mut mesh = egui::Mesh::default();
    let i = mesh.vertices.len() as u32;
    for (pos, colour) in [(top.left_top(), clear), (top.right_top(), clear), (top.right_bottom(), solid), (top.left_bottom(), solid)] {
        mesh.vertices.push(egui::epaint::Vertex { pos, uv: egui::epaint::WHITE_UV, color: colour });
    }
    mesh.indices.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
    ui.painter().with_clip_rect(view).add(egui::Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_rail_does_not_peep_out_beside_a_thumb_at_either_end() {
        use super::rail_ends;
        // the thumb is 12 wide: within 10 of an end the rail starts (or stops) at the thumb
        assert_eq!(rail_ends(0.0, 200.0, 6.0, 12.0), (6.0, 200.0), "lowest value");
        assert_eq!(rail_ends(0.0, 200.0, 10.0, 12.0), (10.0, 200.0), "a sliver of 4 is still one");
        assert_eq!(rail_ends(0.0, 200.0, 194.0, 12.0), (0.0, 194.0), "highest value");
        assert_eq!(rail_ends(0.0, 200.0, 11.0, 12.0), (0.0, 200.0), "from 5 beside the edge the rail is a rail");
        assert_eq!(rail_ends(0.0, 200.0, 100.0, 12.0), (0.0, 200.0));
    }

    #[test]
    fn a_queue_row_with_little_room_puts_the_length_under_the_title() {
        use crate::ui::gui::phone::narrow;
        let row = |width: f32| {
            let window = narrow::Window::sized(2.0);
            narrow::settled(&window, width, &mut |ui| {
                queue_row(ui, "1", "A Rather Long Title Of A Song", "3:12", "1  A Rather Long Title Of A Song", false, false);
            })
        };
        let find = |frame: &narrow::Frame, text: &str| frame.words.iter().filter(|(_, t)| t == text).map(|(r, _)| *r).collect::<Vec<_>>();
        let small = row(180.0);
        let time = find(&small, "3:12");
        let title: Vec<_> = small.words.iter().filter(|(_, t)| t != "3:12" && t != "1").map(|(r, _)| *r).collect();
        assert!(!time.is_empty() && !title.is_empty(), "{:?}", small.words);
        let bottom = title.iter().map(|r| r.bottom()).fold(f32::MIN, f32::max);
        assert!(time[0].top() >= bottom - 0.5, "the length is under the title: {:?}", small.words);
        assert!(title.iter().all(|r| r.right() <= 180.0), "and the title has the width: {:?}", small.words);
        // with room the length stays at the right of the title
        let wide = row(400.0);
        let time = find(&wide, "3:12")[0];
        let title: Vec<_> = wide.words.iter().filter(|(_, t)| t != "3:12" && t != "1").map(|(r, _)| *r).collect();
        assert!(title.iter().all(|r| r.right() <= time.left()), "{:?}", wide.words);
    }

    #[test]
    fn a_switch_row_never_breaks_a_word_of_its_label_at_any_width() {
        use crate::ui::gui::phone::narrow;
        for language in ["en", "nl"] {
            crate::i18n::tests::in_language(language, || {
                for width in [180.0_f32, 196.0, 240.0, 316.0] {
                    let window = narrow::Window::sized(2.0);
                    // a label whose widest word is a little too wide to sit beside the state and the switch: measured here with the
                    // same fonts as the row, so a font that is narrower than a phone's cannot hide it
                    let mut name = String::from("Loudness");
                    let mut measured = (0.0, 0.0);
                    narrow::settled(&window, width, &mut |ui| {
                        measured = switch_room(ui, &name, ui.available_width());
                    });
                    while measured.1 <= measured.0 && name.len() < 60 {
                        name.push('s');
                        narrow::settled(&window, width, &mut |ui| {
                            measured = switch_room(ui, &name, ui.available_width());
                        });
                    }
                    assert!(measured.1 > measured.0 && measured.1 < width - 24.0, "{language} {width}: a word of {} for room of {} in a page of {width}", measured.1, measured.0);
                    let frame = narrow::settled(&window, width, &mut |ui| {
                        switch(ui, &name, true);
                    });
                    let label: Vec<_> = frame.words.iter().filter(|(_, t)| name.starts_with(t.as_str()) && t.len() > 3).collect();
                    assert!(label.iter().any(|(_, t)| *t == name), "{language} {width}: the word \"{name}\" is broken: {:?}", frame.words);
                    let state = frame.words.iter().find(|(_, t)| t.eq_ignore_ascii_case(&msg!("window-switch-on"))).expect("the state word");
                    let (at, _) = label.iter().find(|(_, t)| *t == name).unwrap();
                    assert!(state.0.top() >= at.bottom() - 0.5, "{language} {width}: the state and the switch go under the label");
                    // a label that would take many short lines beside the state and the switch is stacked too
                    let frame = narrow::settled(&window, width, &mut |ui| {
                        switch(ui, "Fade out over the last five minutes of the timer", true);
                    });
                    let state = frame.words.iter().find(|(_, t)| t.eq_ignore_ascii_case(&msg!("window-switch-on"))).unwrap();
                    let label_bottom = frame.words.iter().filter(|(_, t)| !t.eq_ignore_ascii_case(&msg!("window-switch-on"))).map(|(r, _)| r.bottom()).fold(f32::MIN, f32::max);
                    assert!(state.0.top() >= label_bottom - 0.5 || width >= 316.0, "{language} {width}: a long label is stacked: {:?}", frame.words);
                    // and a short label stays beside them
                    let frame = narrow::settled(&window, width.max(240.0), &mut |ui| {
                        switch(ui, "Night", false);
                    });
                    let night = frame.words.iter().find(|(_, t)| t == "Night").unwrap();
                    let state = frame.words.iter().find(|(_, t)| t.eq_ignore_ascii_case(&msg!("window-switch-off"))).unwrap();
                    assert!(state.0.top() < night.0.bottom(), "{language}: a short label has the state beside it");
                }
            });
        }
    }

    use super::*;
    use eframe::egui::{accesskit, epaint::Shape, Event, Modifiers, PointerButton, RawInput};

    use crate::ui::gui::theme::ACCENT;

    const SHOW: &dyn Fn(i64) -> String = &|v| if v == 0 { "0".into() } else { format!("{v:+}") };

    /// A window with one control in a page that scrolls, drawn frame by frame with the input a finger makes.
    struct Bench {
        ctx: egui::Context,
        width: f32,
        value: i64,
        changed: bool,
        offset: f32,
        /// The slider's row, as the last frame drew it.
        row: Rect,
        out: Option<egui::FullOutput>,
        /// The time the next frame is drawn at, when a test drives the clock (see [Bench::go]).
        time: Option<f64>,
        /// Whether the slider is drawn at all (a page that is not in view draws none).
        draw: bool,
        /// Everything that senses a press in the last frame.
        pressable: Vec<Rect>,
    }

    impl Bench {
        fn new(width: f32, value: i64) -> Bench {
            let ctx = egui::Context::default();
            crate::ui::gui::theme::install(&ctx);
            ctx.run_ui(RawInput::default(), |_| {}).textures_delta.clear();
            ctx.global_style_mut(|s| s.interaction.selectable_labels = false);
            ctx.enable_accesskit();
            Bench { ctx, width, value, changed: false, offset: 0.0, row: Rect::NOTHING, out: None, time: None, draw: true, pressable: Vec::new() }
        }

        fn frame(&mut self, events: Vec<Event>) {
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(self.width, 600.0))), events, time: self.time, ..Default::default() };
            let (mut value, mut changed, mut row, mut offset) = (self.value, false, self.row, self.offset);
            let mut pressable = Vec::new();
            let draw = self.draw;
            let mut out = self.ctx.run_ui(input, |ui| {
                crate::ui::gui::phone::touch_spacing(ui.spacing_mut());
                let area = egui::ScrollArea::vertical().id_salt("page").auto_shrink([false, false]).scroll_source(egui::scroll_area::ScrollSource::DRAG).show(ui, |ui| {
                    keep_flinging(ui);
                    ui.add_space(30.0);
                    let at = ui.cursor().min;
                    if draw {
                        let r = slider(ui, "bass", &mut value, -10, 10, SHOW);
                        changed |= r.changed();
                        row = Rect::from_min_size(egui::pos2(at.x, r.rect.top()), egui::vec2(ui.available_width(), TOUCH));
                    }
                    ui.add_space(2000.0);
                });
                offset = area.state.clamped_offset().y;
                let layer = ui.layer_id();
                pressable = ui.ctx().viewport(|v| v.this_pass.widgets.get_layer(layer).filter(|w| w.sense.interactive()).map(|w| w.rect).collect::<Vec<_>>());
            });
            out.textures_delta.clear();
            (self.value, self.row, self.offset, self.pressable) = (value, row, offset, pressable);
            // sticky: a change is announced in one frame and the next one is quiet again
            self.changed |= changed;
            self.out = Some(out);
        }

        fn settle(&mut self) {
            for _ in 0..3 {
                self.frame(vec![]);
            }
        }

        fn lay(&self) -> Row {
            row(self.row)
        }

        fn thumb(&self) -> Pos2 {
            let lay = self.lay();
            egui::pos2(x_of(self.value, -10, 10, lay.left, lay.right), self.row.center().y)
        }

        fn press(&mut self, at: Pos2) {
            self.frame(vec![Event::PointerMoved(at)]);
            self.frame(vec![pointer(at, true)]);
        }

        fn moved(&mut self, to: Pos2) {
            self.frame(vec![Event::PointerMoved(to)]);
        }

        fn release(&mut self, at: Pos2) {
            self.frame(vec![pointer(at, false)]);
            self.frame(vec![]);
        }

        fn tap(&mut self, at: Pos2) {
            self.press(at);
            self.release(at);
        }

        /// All the texts of the last frame.
        fn text(&self) -> Vec<String> {
            let out = self.out.as_ref().unwrap();
            out.shapes.iter().flat_map(|c| texts(&c.shape)).collect()
        }

        fn shapes(&self) -> Vec<Shape> {
            self.out.as_ref().unwrap().shapes.iter().map(|c| c.shape.clone()).collect()
        }

        fn nodes(&self) -> Vec<accesskit::Node> {
            let out = self.out.as_ref().unwrap();
            out.platform_output.accesskit_update.as_ref().map(|u| u.nodes.iter().map(|(_, n)| n.clone()).collect()).unwrap_or_default()
        }
    }

    fn pointer(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
    }

    fn key(key: Key) -> Vec<Event> {
        vec![Event::Key { key, physical_key: Some(key), pressed: true, repeat: false, modifiers: Modifiers::NONE }, Event::Key { key, physical_key: Some(key), pressed: false, repeat: false, modifiers: Modifiers::NONE }]
    }

    fn texts(shape: &Shape) -> Vec<String> {
        match shape {
            Shape::Text(t) => vec![t.galley.text().to_string()],
            Shape::Vec(v) => v.iter().flat_map(texts).collect(),
            _ => vec![],
        }
    }

    fn uses(shape: &Shape, colour: Color32) -> bool {
        match shape {
            Shape::Rect(r) => r.fill == colour || r.stroke.color == colour,
            Shape::Circle(c) => c.fill == colour || c.stroke.color == colour,
            Shape::LineSegment { stroke, .. } => stroke.color == colour,
            Shape::Text(t) => t.fallback_color == colour || t.galley.job.sections.iter().any(|s| s.format.color == colour),
            Shape::Vec(v) => v.iter().any(|s| uses(s, colour)),
            _ => false,
        }
    }

    fn named(nodes: &[accesskit::Node], label: &str) -> accesskit::Node {
        nodes.iter().find(|n| n.label() == Some(label)).unwrap_or_else(|| panic!("nothing is called {label:?} in {:?}", nodes.iter().filter_map(|n| n.label()).collect::<Vec<_>>())).clone()
    }

    // the maths

    #[test]
    fn the_thumb_stands_at_the_ends_for_the_lowest_and_the_highest_value() {
        assert_eq!(x_of(-10, -10, 10, 20.0, 120.0), 20.0);
        assert_eq!(x_of(10, -10, 10, 20.0, 120.0), 120.0);
        assert_eq!(x_of(0, -10, 10, 20.0, 120.0), 70.0);
        // a value outside the range stands at the end, and a range of one value at the start
        assert_eq!(x_of(99, -10, 10, 20.0, 120.0), 120.0);
        assert_eq!(x_of(-99, -10, 10, 20.0, 120.0), 20.0);
        assert_eq!(x_of(3, 3, 3, 20.0, 120.0), 20.0);
    }

    #[test]
    fn a_finger_asks_for_the_nearest_value_and_never_one_outside_the_range() {
        for v in -10..=10 {
            assert_eq!(value_at(x_of(v, -10, 10, 20.0, 120.0), -10, 10, 20.0, 120.0), v, "{v} comes back from where it stands");
        }
        assert_eq!(value_at(-500.0, -10, 10, 20.0, 120.0), -10);
        assert_eq!(value_at(500.0, -10, 10, 20.0, 120.0), 10);
        // half a step either side of a value is still that value
        assert_eq!(value_at(70.0 + 2.4, -10, 10, 20.0, 120.0), 0);
        assert_eq!(value_at(70.0 + 2.6, -10, 10, 20.0, 120.0), 1);
        // what can't be read gives the lowest value, not a made-up one
        assert_eq!(value_at(f32::NAN, -10, 10, 20.0, 120.0), -10);
        assert_eq!(value_at(50.0, 5, 5, 20.0, 120.0), 5);
        assert_eq!(value_at(50.0, 0, 10, 120.0, 120.0), 0);
    }

    #[test]
    fn one_tap_is_one_step_and_stops_at_the_ends() {
        assert_eq!(stepped(3, 1, -10, 10), 4);
        assert_eq!(stepped(3, -1, -10, 10), 2);
        assert_eq!(stepped(10, 1, -10, 10), 10);
        assert_eq!(stepped(-10, -1, -10, 10), -10);
        assert_eq!(stepped(0, 1, 0, 0), 0);
    }

    #[test]
    fn only_a_slider_with_its_zero_in_the_middle_has_a_mark_there() {
        assert!(zero_in_the_middle(-10, 10));
        assert!(zero_in_the_middle(-1, 5));
        assert!(!zero_in_the_middle(0, 5), "the delay starts at zero: it fills from the left");
        assert!(!zero_in_the_middle(50, 300), "so does the crossover");
        assert!(!zero_in_the_middle(-10, 0));
    }

    #[test]
    fn there_are_at_least_8_points_between_the_minus_and_the_thumb_at_the_lowest_value() {
        // at every width a phone has, also at the largest text size (360 points are 180 then, and 44 of them are margin)
        for width in (136..=560).step_by(8) {
            let lay = row(Rect::from_min_size(Pos2::ZERO, egui::vec2(width as f32, TOUCH)));
            let thumb_left = lay.left - THUMB.x / 2.0;
            assert!(thumb_left - lay.minus.right() >= 8.0 + 2.0, "{width} wide: {} between the minus and the thumb's edge", thumb_left - lay.minus.right());
            assert!(lay.plus.left() - (lay.right + THUMB.x / 2.0) >= 8.0 + 2.0, "{width} wide: the same at the plus");
            assert!(lay.right > lay.left, "{width} wide: the thumb has some line to move on");
            assert_eq!((lay.minus.size(), lay.plus.size()), (egui::vec2(TOUCH, TOUCH), egui::vec2(TOUCH, TOUCH)), "square, and big enough for a finger");
            assert!(lay.minus.right() <= lay.track.left() && lay.track.right() <= lay.plus.left(), "nothing overlaps");
        }
    }

    // a finger

    #[test]
    fn pressing_the_thumb_does_not_move_it_and_dragging_moves_it_by_as_much_as_the_finger_moved() {
        let mut b = Bench::new(400.0, 0);
        b.settle();
        let lay = b.lay();
        let grab = b.thumb() + egui::vec2(4.0, 3.0);
        b.press(grab);
        assert_eq!(b.value, 0, "going down a little beside the middle of the thumb is no jump");
        b.moved(grab);
        assert_eq!(b.value, 0);
        let to = egui::pos2(grab.x + x_of(5, -10, 10, lay.left, lay.right) - b.thumb().x, grab.y);
        b.moved(to);
        assert_eq!(b.value, 5);
        assert!(b.changed, "the slider says it changed");
        b.release(to);
        assert_eq!(b.value, 5, "letting go keeps it");
    }

    #[test]
    fn dragging_past_either_end_stops_at_the_end() {
        let mut b = Bench::new(400.0, 0);
        b.settle();
        let at = b.thumb();
        b.press(at);
        b.moved(egui::pos2(at.x + 20.0, at.y));
        b.moved(egui::pos2(900.0, at.y));
        assert_eq!(b.value, 10);
        b.moved(egui::pos2(-300.0, at.y));
        assert_eq!(b.value, -10);
        b.release(egui::pos2(-300.0, at.y));
        assert_eq!(b.value, -10);
    }

    #[test]
    fn a_tap_on_the_line_puts_the_thumb_there_as_the_slider_of_the_window_does() {
        // the slider of the computer's window goes to the finger the moment it goes down: its tap lands on the value under it
        let ctx = egui::Context::default();
        let mut today = 0.0f64;
        let at = egui::pos2(260.0, 20.0);
        for events in [vec![Event::PointerMoved(at)], vec![pointer(at, true)], vec![pointer(at, false)]] {
            ctx.run_ui(RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 100.0))), events, ..Default::default() }, |ui| {
                ui.spacing_mut().slider_width = 300.0;
                ui.add(egui::Slider::new(&mut today, -10.0..=10.0).show_value(false));
            })
            .textures_delta
            .clear();
        }
        assert_ne!(today, 0.0, "today's slider jumps to a tap");
        let mut b = Bench::new(400.0, 0);
        b.settle();
        let lay = b.lay();
        let want = egui::pos2(x_of(7, -10, 10, lay.left, lay.right), b.row.center().y + 10.0);
        b.press(want);
        assert_eq!(b.value, 0, "going down on the line changes nothing yet, so a swipe from here can still scroll");
        b.release(want);
        assert_eq!(b.value, 7, "and a tap that goes up where it went down puts the thumb there");
        assert!(b.changed);
    }

    #[test]
    fn a_swipe_up_or_down_from_the_line_scrolls_the_page_and_leaves_the_value() {
        let mut b = Bench::new(400.0, 2);
        b.settle();
        let lay = b.lay();
        let from = egui::pos2(x_of(-8, -10, 10, lay.left, lay.right), b.row.center().y);
        b.press(from);
        for step in 1..=10 {
            b.moved(egui::pos2(from.x, from.y - 12.0 * step as f32));
        }
        b.release(egui::pos2(from.x, from.y - 120.0));
        assert_eq!(b.value, 2, "the value stayed");
        assert!(b.offset > 40.0, "the page scrolled: {}", b.offset);
    }

    #[test]
    fn a_swipe_up_or_down_from_the_thumb_scrolls_the_page_too_and_a_swipe_sideways_does_not() {
        let mut b = Bench::new(400.0, 2);
        b.settle();
        let from = b.thumb();
        b.press(from);
        for step in 1..=10 {
            b.moved(egui::pos2(from.x + 1.0, from.y - 12.0 * step as f32));
        }
        assert_eq!(b.value, 2, "the value stayed, though the finger started on the thumb");
        let up = b.offset;
        assert!(up > 100.0, "the page followed the finger up, point for point: {up}");
        for step in 1..=10 {
            b.moved(egui::pos2(from.x + 1.0, from.y - 120.0 + 12.0 * step as f32));
        }
        b.release(from);
        assert_eq!(b.value, 2);
        assert!(b.offset < up - 100.0, "and back down with it: {} after {up}", b.offset);

        let mut b = Bench::new(400.0, 2);
        b.settle();
        let from = b.thumb();
        b.press(from);
        for step in 1..=10 {
            b.moved(egui::pos2(from.x + 8.0 * step as f32, from.y + 2.0));
        }
        b.release(from);
        assert_ne!(b.value, 2, "sideways moves the thumb");
        assert_eq!(b.offset, 0.0, "and leaves the page");
    }

    /// A swipe up that ends with the finger still moving, from here, and how far the page is after 30 frames more.
    fn flung_from(start: impl Fn(&Bench) -> Pos2) -> (f32, f32) {
        let mut b = Bench::new(400.0, 2);
        b.settle();
        let from = start(&b);
        b.press(from);
        for step in 1..=10 {
            b.moved(egui::pos2(from.x + 1.0, from.y - 12.0 * step as f32));
        }
        let end = egui::pos2(from.x + 1.0, from.y - 120.0);
        b.frame(vec![pointer(end, false)]);
        let at_release = b.offset;
        for _ in 0..30 {
            b.frame(vec![]);
        }
        (at_release, b.offset)
    }

    #[test]
    fn a_fling_that_starts_on_the_thumb_scrolls_on_like_one_that_starts_beside_the_slider() {
        let (_, beside) = flung_from(|b| {
            let lay = b.lay();
            egui::pos2(x_of(-8, -10, 10, lay.left, lay.right), b.row.center().y)
        });
        let (released, from_thumb) = flung_from(|b| b.thumb());
        assert!(beside > released, "a fling beside the slider goes on after the finger left");
        assert!(from_thumb > released + 50.0, "the page went on after the finger left the thumb: {released} then {from_thumb}");
        assert!((from_thumb - beside).abs() < 0.35 * beside, "about as far as one beside the slider: {from_thumb} against {beside}");
    }

    #[test]
    fn a_page_that_is_held_still_does_not_fling_and_a_touch_stops_one() {
        let mut b = Bench::new(400.0, 2);
        b.settle();
        let from = b.thumb();
        b.press(from);
        for step in 1..=10 {
            b.moved(egui::pos2(from.x + 1.0, from.y - 12.0 * step as f32));
        }
        // the finger waits a moment before it lets go: no speed to go on with
        for _ in 0..12 {
            b.frame(vec![]);
        }
        let held = b.offset;
        b.release(egui::pos2(from.x + 1.0, from.y - 120.0));
        for _ in 0..20 {
            b.frame(vec![]);
        }
        assert!((b.offset - held).abs() < 5.0, "no fling from a finger that stood still: {held} then {}", b.offset);
    }

    #[test]
    fn minus_and_plus_move_one_step_each_and_do_nothing_at_the_ends() {
        let mut b = Bench::new(400.0, 3);
        b.settle();
        let (minus, plus) = (b.lay().minus.center(), b.lay().plus.center());
        b.tap(plus);
        assert_eq!(b.value, 4);
        b.tap(plus);
        b.tap(minus);
        b.tap(minus);
        b.tap(minus);
        assert_eq!(b.value, 2, "one step for every tap");
        let mut b = Bench::new(400.0, 10);
        b.settle();
        b.tap(b.lay().plus.center());
        assert_eq!(b.value, 10);
        assert!(!b.changed, "a tap that changes nothing is not a change: nothing is sent");
        let mut b = Bench::new(400.0, -10);
        b.settle();
        b.tap(b.lay().minus.center());
        assert_eq!(b.value, -10);
        assert!(!b.changed);
    }

    #[test]
    fn a_tap_beside_the_buttons_and_the_line_does_nothing() {
        let mut b = Bench::new(400.0, 1);
        b.settle();
        // the name and the value above the row, and the gap under it, are not controls
        b.tap(egui::pos2(100.0, b.row.top() - 12.0));
        b.tap(egui::pos2(100.0, b.row.bottom() + 6.0));
        assert_eq!(b.value, 1);
    }

    // the keyboard and the screen reader

    #[test]
    fn the_arrow_keys_move_a_focused_thumb_one_step() {
        let mut b = Bench::new(400.0, 0);
        b.settle();
        // Tab goes minus, thumb
        b.frame(key(Key::Tab));
        b.frame(key(Key::Tab));
        b.settle();
        b.frame(key(Key::ArrowRight));
        assert_eq!(b.value, 1);
        b.frame(key(Key::ArrowRight));
        b.frame(key(Key::ArrowLeft));
        b.frame(key(Key::ArrowLeft));
        b.frame(key(Key::ArrowLeft));
        assert_eq!(b.value, -1);
        b.frame(key(Key::ArrowUp));
        assert_eq!(b.value, 0);
        for _ in 0..30 {
            b.frame(key(Key::ArrowLeft));
        }
        assert_eq!(b.value, -10, "and stops at the end");
        assert!(b.changed, "going from 0 down to the end is a change");
    }

    #[test]
    fn an_arrow_key_moves_nothing_while_the_slider_is_not_focused() {
        let mut b = Bench::new(400.0, 0);
        b.settle();
        b.frame(key(Key::ArrowRight));
        assert_eq!(b.value, 0);
    }

    #[test]
    fn a_focused_thumb_shows_a_ring_and_a_tapped_one_does_not() {
        let ring = |b: &Bench| b.shapes().iter().flat_map(|s| match s { Shape::Vec(v) => v.clone(), other => vec![other.clone()] }).any(|s| matches!(s, Shape::Rect(r) if r.stroke.width == 2.0 && r.stroke.color == PAPER && r.fill == Color32::TRANSPARENT));
        let mut b = Bench::new(400.0, 0);
        b.settle();
        assert!(!ring(&b));
        b.frame(key(Key::Tab));
        b.frame(key(Key::Tab));
        b.settle();
        assert!(ring(&b), "Tab to it, and there is a ring");
        let mut b = Bench::new(400.0, 0);
        b.settle();
        b.tap(b.thumb());
        b.settle();
        assert!(!ring(&b), "a finger on it is not a keyboard");
    }

    #[test]
    fn a_screen_reader_hears_the_name_the_value_and_what_the_buttons_do() {
        let mut b = Bench::new(400.0, 2);
        b.settle();
        let nodes = b.nodes();
        let thumb = named(&nodes, "bass");
        assert_eq!(thumb.role(), Role::Slider);
        assert_eq!(thumb.numeric_value(), Some(2.0));
        assert_eq!(thumb.value(), Some("+2"));
        assert_eq!((thumb.min_numeric_value(), thumb.max_numeric_value()), (Some(-10.0), Some(10.0)));
        assert!(thumb.supports_action(accesskit::Action::Increment) && thumb.supports_action(accesskit::Action::Decrement));
        assert_eq!(named(&nodes, "bass lower").role(), Role::Button);
        assert_eq!(named(&nodes, "bass higher").role(), Role::Button);
    }

    #[test]
    fn a_screen_reader_can_step_the_value_and_the_ends_say_so() {
        let mut b = Bench::new(400.0, 10);
        b.settle();
        let nodes = b.nodes();
        assert!(named(&nodes, "bass higher").is_disabled(), "nowhere higher to go at the top");
        assert!(!named(&nodes, "bass lower").is_disabled());
        assert!(!named(&nodes, "bass").supports_action(accesskit::Action::Increment));
        // an action request from the screen reader moves it one step, and the one it names sets it
        let id = b.out.as_ref().unwrap().platform_output.accesskit_update.as_ref().unwrap().nodes.iter().find(|(_, n)| n.label() == Some("bass")).unwrap().0;
        let request = |action, data| Event::AccessKitActionRequest(accesskit::ActionRequest { action, target_tree: accesskit::TreeId::ROOT, target_node: id, data });
        b.frame(vec![request(accesskit::Action::Decrement, None)]);
        assert_eq!(b.value, 9);
        b.frame(vec![request(accesskit::Action::SetValue, Some(accesskit::ActionData::NumericValue(-4.0)))]);
        assert_eq!(b.value, -4);
        b.frame(vec![request(accesskit::Action::SetValue, Some(accesskit::ActionData::NumericValue(400.0)))]);
        assert_eq!(b.value, 10, "never outside the range");
    }

    // what is drawn

    #[test]
    fn while_the_thumb_is_held_the_value_stands_twice_and_there_is_a_ring_and_the_thumb_stays_white() {
        let mut b = Bench::new(400.0, 3);
        b.settle();
        let count = |b: &Bench| b.text().iter().filter(|t| t.as_str() == "+3").count();
        assert_eq!(count(&b), 1, "above the row: once");
        let ring = |b: &Bench| b.shapes().iter().flat_map(|s| match s { Shape::Vec(v) => v.clone(), other => vec![other.clone()] }).any(|s| matches!(s, Shape::Circle(c) if c.stroke.color == EDGE));
        let thumb = |b: &Bench, size: Vec2| b.shapes().iter().flat_map(|s| match s { Shape::Vec(v) => v.clone(), other => vec![other.clone()] }).any(|s| matches!(s, Shape::Rect(r) if r.fill == PAPER && (r.rect.size() - size).abs().max_elem() < 0.01 && r.stroke.color == INK));
        assert!(!ring(&b));
        assert!(thumb(&b, THUMB), "white, 12 by 28, with a dark edge");
        let at = b.thumb();
        b.press(at);
        b.moved(egui::pos2(at.x + 1.0, at.y));
        b.moved(egui::pos2(at.x + 2.0, at.y));
        assert_eq!(b.value, 3, "so far it has not moved");
        b.moved(egui::pos2(at.x + 12.0, at.y));
        let held = b.value;
        let text = format!("{held:+}");
        assert!(held > 3);
        assert_eq!(b.text().iter().filter(|t| **t == text).count(), 2, "the row's value, and the one above the finger, written the same");
        assert!(ring(&b), "a ring in EDGE");
        assert!(thumb(&b, THUMB + THUMB_GROWS), "the thumb is white while it is held, and a little bigger");
        assert!(!b.shapes().iter().any(|s| uses(s, ACCENT)), "no blue: blue only means that something is playing");
        let bubble = b.shapes().iter().flat_map(|s| match s { Shape::Vec(v) => v.clone(), other => vec![other.clone()] }).find_map(|s| match s { Shape::Text(t) if t.galley.text() == text && t.pos.y < b.row.top() - 20.0 => Some(t.pos), _ => None });
        assert!(bubble.is_some(), "the number above the finger stands above the row, not under the finger");
        b.release(at);
        assert_eq!(b.text().iter().filter(|t| **t == format!("{:+}", b.value)).count(), 1, "and goes when the finger does");
        assert!(!ring(&b));
    }

    #[test]
    fn the_name_and_the_value_are_both_mono_and_the_value_is_16() {
        let mut b = Bench::new(400.0, 2);
        b.settle();
        let fonts: Vec<(String, f32, egui::FontFamily)> = b.shapes().iter().flat_map(|s| match s { Shape::Vec(v) => v.clone(), other => vec![other.clone()] }).filter_map(|s| match s { Shape::Text(t) => Some((t.galley.text().to_string(), t.galley.job.sections[0].format.font_id.size, t.galley.job.sections[0].format.font_id.family.clone())), _ => None }).collect();
        let font = |what: &str| fonts.iter().find(|(t, ..)| t == what).unwrap_or_else(|| panic!("{what} is not drawn: {fonts:?}")).clone();
        assert_eq!(font("BASS").2, font("+2").2, "one font for both");
        assert!(font("BASS").1 >= 12.0, "the smallest text anywhere is 12");
        assert_eq!(font("+2").1, 16.0, "the value is mono 16");
    }

    #[test]
    fn a_slider_name_sits_closer_to_its_own_row_than_to_the_row_above() {
        let ctx = fresh();
        let (out, rows) = in_window(400.0, vec![], &ctx, |ui| {
            let (mut a, mut b) = (0, 0);
            let first = slider(ui, "bass", &mut a, -10, 10, SHOW).rect;
            let second = slider(ui, "treble", &mut b, -10, 10, SHOW).rect;
            (first, second)
        });
        let (first, second) = rows.unwrap();
        let name = out.shapes.iter().flat_map(|c| match &c.shape { Shape::Vec(v) => v.clone(), other => vec![other.clone()] }).find_map(|s| match s { Shape::Text(t) if t.galley.text() == "TREBLE" => Some(t.visual_bounding_rect()), _ => None }).expect("the second name is drawn");
        let (above, below) = (name.top() - first.bottom(), second.top() - name.bottom());
        assert!(below > 0.0 && above >= 1.6 * below, "{above} above the name and {below} below it");
        assert!(above <= 2.6 * below, "about two to one, not far apart: {above} and {below}");
    }

    #[test]
    fn a_page_that_goes_on_below_the_bar_fades_at_its_foot_and_one_that_ends_does_not() {
        assert!(goes_on(400.0, 0.0, 600.0));
        assert!(goes_on(400.0, 100.0, 600.0));
        assert!(!goes_on(400.0, 200.0, 600.0), "scrolled to its end");
        assert!(!goes_on(400.0, 0.0, 300.0), "a page that fits");
        let ctx = egui::Context::default();
        let fades = |offset: f32, content: f32| {
            let mut out = ctx.run_ui(RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(200.0, 300.0))), ..Default::default() }, |ui| {
                let shown = egui::ScrollArea::vertical().max_height(100.0).vertical_scroll_offset(offset).show(ui, |ui| ui.allocate_space(egui::vec2(100.0, content)));
                scroll_fade(ui, shown.inner_rect, shown.state.clamped_offset().y, shown.content_size.y);
            });
            out.textures_delta.clear();
            fn meshes(s: &Shape) -> usize {
                match s {
                    // the fade: four corners, clear at the top and solid at the foot (the scroll bar and the text are other shapes)
                    Shape::Mesh(m) => usize::from(m.vertices.len() == 4 && m.vertices.iter().any(|v| v.color.a() == 0) && m.vertices.iter().any(|v| v.color == INK)),
                    Shape::Vec(v) => v.iter().map(meshes).sum(),
                    _ => 0,
                }
            }
            out.shapes.iter().map(|c| meshes(&c.shape)).sum::<usize>()
        };
        assert_eq!(fades(0.0, 400.0), 1, "it goes on below: a fade");
        assert_eq!(fades(0.0, 90.0), 0, "it fits: none");
        assert_eq!(fades(1.0e6, 400.0), 0, "scrolled to the end: none");
    }

    #[test]
    fn minus_and_plus_at_the_end_of_the_range_stay_in_view_and_only_dim() {
        let signs = |value: i64| {
            let mut b = Bench::new(400.0, value);
            b.settle();
            let lay = b.lay();
            let shapes: Vec<Shape> = b.shapes().iter().flat_map(|s| match s { Shape::Vec(v) => v.clone(), other => vec![other.clone()] }).collect();
            let at = |button: Rect| -> (bool, Option<Color32>) {
                let outline = shapes.iter().any(|s| matches!(s, Shape::Rect(r) if (r.rect.size() - button.size()).abs().max_elem() < 0.01 && (r.rect.center() - button.center()).length() < 0.5));
                let sign = shapes.iter().find_map(|s| match s { Shape::Rect(r) if (r.rect.center() - button.center()).length() < 0.5 && r.rect.width() == 16.0 && r.rect.height() == 2.0 => Some(r.fill), _ => None });
                (outline, sign)
            };
            (at(lay.minus), at(lay.plus))
        };
        let (minus, plus) = signs(-10);
        assert_eq!(minus, (true, Some(MUTED)), "the minus at the bottom is still drawn, dimmed");
        assert_eq!(plus, (true, Some(PAPER)), "the plus is as bright as ever");
        let (minus, plus) = signs(10);
        assert_eq!((minus, plus), ((true, Some(PAPER)), (true, Some(MUTED))));
        let (minus, plus) = signs(0);
        assert_eq!((minus.1, plus.1), (Some(PAPER), Some(PAPER)));
    }

    #[test]
    fn a_slider_fits_a_window_a_little_wider_than_its_buttons() {
        for width in [180.0, 200.0, 360.0, 599.0] {
            let mut b = Bench::new(width, -10);
            b.settle();
            let out = b.out.as_ref().unwrap();
            let right = out.shapes.iter().map(|c| c.shape.visual_bounding_rect().right()).filter(|r| r.is_finite()).fold(0.0, f32::max);
            assert!(right <= width + 1.5, "{width} wide: something reaches {right}");
            b.tap(b.lay().plus.center());
            assert_eq!(b.value, -9, "{width} wide: the plus is where the row says it is");
        }
    }

    // the other controls

    /// One control in a window, drawn with the input a finger makes.
    fn in_window<R>(width: f32, events: Vec<Event>, ctx: &egui::Context, mut add: impl FnMut(&mut egui::Ui) -> R) -> (egui::FullOutput, Option<R>) {
        let mut result = None;
        let mut out = ctx.run_ui(RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(width, 600.0))), events, ..Default::default() }, |ui| {
            crate::ui::gui::phone::touch_spacing(ui.spacing_mut());
            result = Some(add(ui));
        });
        out.textures_delta.clear();
        (out, result)
    }

    fn fresh() -> egui::Context {
        let ctx = egui::Context::default();
        crate::ui::gui::theme::install(&ctx);
        ctx.run_ui(RawInput::default(), |_| {}).textures_delta.clear();
        ctx.enable_accesskit();
        ctx
    }

    fn texts_of(out: &egui::FullOutput) -> Vec<String> {
        out.shapes.iter().flat_map(|c| texts(&c.shape)).collect()
    }

    #[test]
    fn a_switch_prints_on_or_off_and_a_tap_on_the_row_turns_it() {
        let ctx = fresh();
        for (on, word) in [(true, "ON"), (false, "OFF")] {
            let (out, rect) = in_window(400.0, vec![], &ctx, |ui| switch(ui, "loudness", on).rect);
            let words = texts_of(&out);
            assert!(words.iter().any(|t| t == word), "{on}: {words:?}");
            assert!(words.iter().any(|t| t == "Loudness"));
            let rect = rect.unwrap();
            assert!(rect.height() >= TOUCH, "the whole row is a target");
            let node = out.platform_output.accesskit_update.unwrap().nodes.into_iter().map(|(_, n)| n).find(|n| n.label() == Some("loudness")).unwrap();
            assert_eq!(node.role(), Role::Switch);
            assert_eq!(node.toggled(), Some(if on { accesskit::Toggled::True } else { accesskit::Toggled::False }));
            // a tap at the far left of the row, where the words are, turns it
            let at = rect.left_center() + egui::vec2(6.0, 0.0);
            let mut clicked = false;
            for events in [vec![Event::PointerMoved(at)], vec![pointer(at, true)], vec![pointer(at, false)]] {
                clicked |= in_window(400.0, events, &ctx, |ui| switch(ui, "loudness", on).clicked()).1.unwrap();
            }
            assert!(clicked, "{on}: a tap turns it");
        }
    }

    #[test]
    fn a_switch_that_is_off_limits_does_not_turn() {
        let ctx = fresh();
        let (_, rect) = in_window(400.0, vec![], &ctx, |ui| ui.add_enabled_ui(false, |ui| switch(ui, "trueplay", false)).inner.rect);
        let at = rect.unwrap().center();
        let mut clicked = false;
        for events in [vec![Event::PointerMoved(at)], vec![pointer(at, true)], vec![pointer(at, false)]] {
            clicked |= in_window(400.0, events, &ctx, |ui| ui.add_enabled_ui(false, |ui| switch(ui, "trueplay", false)).inner.clicked()).1.unwrap();
        }
        assert!(!clicked);
    }

    #[test]
    fn a_long_name_wraps_beside_a_switch_instead_of_pushing_it_out() {
        let ctx = fresh();
        let name = "a name that is a good deal longer than any row of a phone could hold on one line";
        for width in [180.0, 360.0] {
            let (out, rect) = in_window(width, vec![], &ctx, |ui| switch(ui, name, true).rect);
            let (out2, _) = in_window(width, vec![], &ctx, |ui| switch(ui, name, true).rect);
            let _ = out;
            let right = out2.shapes.iter().map(|c| c.shape.visual_bounding_rect().right()).filter(|r| r.is_finite()).fold(0.0, f32::max);
            assert!(right <= width + 1.5, "{width}: {right}");
            assert!(rect.unwrap().height() > TOUCH, "{width}: the row grew to hold the lines");
        }
    }

    #[test]
    fn choices_show_one_selected_and_say_which_was_tapped() {
        let ctx = fresh();
        let options: Vec<String> = ["off", "low", "medium", "high", "max"].map(String::from).to_vec();
        let (out, _) = in_window(400.0, vec![], &ctx, |ui| choices(ui, "speech", &options, 2));
        let nodes: Vec<accesskit::Node> = out.platform_output.accesskit_update.clone().unwrap().nodes.into_iter().map(|(_, n)| n).collect();
        for (i, o) in options.iter().enumerate() {
            let n = named(&nodes, o);
            assert_eq!(n.role(), Role::RadioButton);
            assert_eq!(n.toggled(), Some(if i == 2 { accesskit::Toggled::True } else { accesskit::Toggled::False }), "{o}");
            assert_eq!(n.description(), Some("speech"), "the group's name is said with each choice");
        }
        assert!(texts_of(&out).iter().any(|t| t == "SPEECH"));
        // the selected one is filled white: the fill is a cue besides the colour of its words
        let white = out.shapes.iter().flat_map(|c| match &c.shape { Shape::Vec(v) => v.clone(), other => vec![other.clone()] }).filter(|s| matches!(s, Shape::Rect(r) if r.fill == PAPER)).count();
        assert_eq!(white, 1);
        // five equal choices in one row: a tap on the fourth is the fourth
        let at = egui::pos2(400.0 * 0.7, 40.0);
        let mut tapped = None;
        for events in [vec![Event::PointerMoved(at)], vec![pointer(at, true)], vec![pointer(at, false)]] {
            tapped = tapped.or(in_window(400.0, events, &ctx, |ui| choices(ui, "speech", &options, 2)).1.unwrap());
        }
        assert_eq!(tapped, Some(3));
    }

    #[test]
    fn at_the_largest_text_size_on_a_360_phone_the_slider_has_a_line_to_slide_on() {
        // the page is 22 points in from each side; the layout stops at 1.5, so 360 dp is 240 points. It was 180 (zoom 2) and the line 20 long
        let page = |dp: f32, zoom: f32| dp / super::super::phone::layout_zoom_for(zoom) - 44.0;
        let track = |width: f32| row(Rect::from_min_size(Pos2::ZERO, egui::vec2(width, TOUCH))).track.width();
        assert!(track(page(360.0, 2.0)) >= 80.0, "{}", track(page(360.0, 2.0)));
        assert!(track(page(360.0, 2.0)) >= 3.0 * track(360.0 / 2.0 - 44.0), "far better than the layout that grew to 2");
        assert!(track(page(360.0, 1.0)) > track(page(360.0, 2.0)));
    }

    #[test]
    fn a_row_of_choices_that_does_not_fit_breaks_into_rows_that_do() {
        let ctx = fresh();
        let options: Vec<String> = ["Uit", "Laag", "Gemiddeld", "Hoog", "Maximaal"].map(String::from).to_vec();
        for width in [136.0, 200.0, 320.0, 400.0] {
            let (out, _) = in_window(width, vec![], &ctx, |ui| choices(ui, "spraak", &options, 0));
            let (out2, _) = in_window(width, vec![], &ctx, |ui| choices(ui, "spraak", &options, 0));
            let _ = out;
            for word in ["Uit", "Laag", "Gemiddeld", "Hoog", "Maximaal"] {
                assert!(texts_of(&out2).iter().any(|t| t == word), "{width}: {word} is drawn");
            }
            assert!(out2.shapes.iter().all(|c| c.shape.visual_bounding_rect().right() <= width + 1.5), "{width}: nothing past the edge");
            let boxes = out2.shapes.iter().flat_map(|c| match &c.shape { Shape::Vec(v) => v.clone(), other => vec![other.clone()] }).filter_map(|s| match s { Shape::Rect(r) if r.rect.height() == TOUCH && r.fill == INK => Some(r.rect), _ => None }).collect::<Vec<_>>();
            assert_eq!(boxes.len(), 5, "{width}: five choices");
            assert!(boxes.iter().all(|r| r.width() >= 48.0), "{width}: each wide enough for a finger: {boxes:?}");
            assert!(out2.shapes.iter().all(|c| texts(&c.shape).iter().all(|t| !t.is_empty())));
        }
    }

    #[test]
    fn a_text_action_and_a_button_answer_a_tap_and_have_their_words() {
        let ctx = fresh();
        let (out, rect) = in_window(400.0, vec![], &ctx, |ui| (text_action(ui, "undo").rect, button(ui, "back").rect));
        let (action, wide) = rect.unwrap();
        assert!(action.height() >= TOUCH && action.width() >= TOUCH && wide.height() >= TOUCH && wide.width() >= 399.0);
        let nodes: Vec<accesskit::Node> = out.platform_output.accesskit_update.unwrap().nodes.into_iter().map(|(_, n)| n).collect();
        assert_eq!(named(&nodes, "undo").role(), Role::Button);
        assert_eq!(named(&nodes, "back").role(), Role::Button);
        for (at, want) in [(action.center(), (true, false)), (wide.center(), (false, true))] {
            let mut got = (false, false);
            for events in [vec![Event::PointerMoved(at)], vec![pointer(at, true)], vec![pointer(at, false)]] {
                let (_, r) = in_window(400.0, events, &ctx, |ui| (text_action(ui, "undo").clicked(), button(ui, "back").clicked()));
                let r = r.unwrap();
                got = (got.0 || r.0, got.1 || r.1);
            }
            assert_eq!(got, want);
        }
    }

    /// The colour a text is drawn in, for the text that starts with `start`.
    fn colour_of(out: &egui::FullOutput, start: &str) -> Color32 {
        out.shapes
            .iter()
            .find_map(|c| match &c.shape {
                Shape::Text(t) if t.galley.text().to_lowercase().starts_with(&start.to_lowercase()) => Some(t.galley.job.sections.first().map_or(t.fallback_color, |s| s.format.color)),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no text starts with {start:?}"))
    }

    #[test]
    fn a_row_of_a_list_has_its_value_at_the_right_and_a_screen_reader_hears_it_as_the_description() {
        let ctx = fresh();
        let (out, rect) = in_window(400.0, vec![], &ctx, |ui| list_row_with(ui, "Rooms", "Living room").rect);
        let rect = rect.unwrap();
        assert!(rect.height() >= 52.0 && rect.width() >= 399.0);
        let nodes: Vec<accesskit::Node> = out.platform_output.accesskit_update.unwrap().nodes.into_iter().map(|(_, n)| n).collect();
        let node = named(&nodes, "Rooms");
        assert_eq!(node.role(), Role::Button);
        assert_eq!(node.description(), Some("Living room"));
        // a row without a value has no description, and the old call is that row
        let (out, _) = in_window(400.0, vec![], &ctx, |ui| list_row_with(ui, "Check my system", ""));
        let nodes: Vec<accesskit::Node> = out.platform_output.accesskit_update.unwrap().nodes.into_iter().map(|(_, n)| n).collect();
        assert_eq!(named(&nodes, "Check my system").description(), None);
    }

    #[test]
    fn a_long_value_wraps_beside_the_name_and_never_over_it_at_any_width() {
        use crate::ui::gui::phone::narrow;
        for language in ["en", "nl"] {
            crate::i18n::tests::in_language(language, || {
                for width in [180.0_f32, 240.0, 360.0, 400.0] {
                    let window = narrow::Window::sized(2.0);
                    let frame = narrow::settled(&window, width, &mut |ui| {
                        list_row_with(ui, "Automatic profiles", "The living room with the big sofa");
                    });
                    let name: Vec<_> = frame.words.iter().filter(|(_, t)| t.starts_with("Automatic")).collect();
                    let value: Vec<_> = frame.words.iter().filter(|(_, t)| t.to_lowercase().contains("sofa")).collect();
                    assert!(!name.is_empty() && !value.is_empty(), "{width}: {:?}", frame.words);
                    assert!(name[0].0.right() <= value[0].0.left() + 0.5 || name[0].0.bottom() <= value[0].0.top() + 0.5, "{language} {width}: the name is clear of the value: {:?}", frame.words);
                    assert!(value[0].0.right() <= width - 22.0 + 1.5 || width <= 240.0 || value[0].0.right() <= width, "{language} {width}: the value is on the page");
                    // no word of the name is broken
                    assert!(frame.rows.iter().all(|r| !r.ends_with('-')), "{:?}", frame.rows);
                    assert!(frame.cut.is_empty(), "{language} {width}: nothing is cut: {:?}", frame.cut);
                    // the row grows with its words: nothing is clipped
                    assert!(frame.pressable[0].height() >= frame.words.iter().map(|(r, _)| r.height()).fold(0.0, f32::max));
                }
            });
        }
    }

    #[test]
    fn a_value_that_is_one_long_word_goes_under_the_name_whole() {
        use crate::ui::gui::phone::narrow;
        let window = narrow::Window::sized(2.0);
        let frame = narrow::settled(&window, 360.0, &mut |ui| {
            ui.set_width(300.0);
            list_row_with(ui, "Rooms", "DEMOKAMERGROOT");
        });
        let value: Vec<_> = frame.words.iter().filter(|(_, t)| t.to_lowercase().contains("demokamer")).collect();
        assert_eq!(value.len(), 1, "the word stays in one piece: {:?}", frame.words);
        let name = frame.words.iter().find(|(_, t)| t.starts_with("Rooms")).unwrap();
        assert!(value[0].0.top() >= name.0.bottom() - 1.0, "the value is under the name: {:?}", frame.words);
        assert!(frame.cut.is_empty(), "{:?}", frame.cut);
    }

    #[test]
    fn a_row_that_does_not_work_is_drawn_quieter_than_one_that_does() {
        let ctx = fresh();
        let (working, _) = in_window(400.0, vec![], &ctx, |ui| list_row_with(ui, "Alarms", "2 on"));
        let (dimmed, _) = in_window(400.0, vec![], &ctx, |ui| ui.add_enabled_ui(false, |ui| list_row_with(ui, "Alarms", "2 on")).inner);
        for text in ["Alarms", "2 on"] {
            assert_eq!(colour_of(&working, text), PAPER, "{text} works");
            assert_ne!(colour_of(&dimmed, text), PAPER, "{text} is dimmed");
            assert_eq!(colour_of(&dimmed, text), MUTED, "{text} is the quiet colour");
        }
        // and the chevron is quieter too: a different colour of line than the working row
        let line = |out: &egui::FullOutput| {
            out.shapes.iter().filter_map(|c| if let Shape::LineSegment { stroke, .. } = &c.shape { Some(stroke.color) } else { None }).find(|c| *c != LINE).expect("the chevron")
        };
        assert_ne!(line(&working), line(&dimmed));
    }

    #[test]
    fn a_dimmed_row_does_not_answer_a_tap() {
        let ctx = fresh();
        let (_, rect) = in_window(400.0, vec![], &ctx, |ui| ui.add_enabled_ui(false, |ui| list_row_with(ui, "Alarms", "")).inner.rect);
        let at = rect.unwrap().center();
        let mut clicked = false;
        for events in [vec![Event::PointerMoved(at)], vec![pointer(at, true)], vec![pointer(at, false)]] {
            let (_, r) = in_window(400.0, events, &ctx, |ui| ui.add_enabled_ui(false, |ui| list_row_with(ui, "Alarms", "")).inner.clicked());
            clicked |= r.unwrap();
        }
        assert!(!clicked);
    }

    #[test]
    fn a_name_with_a_detail_and_an_action_keeps_the_action_in_reach_and_every_word_whole() {
        use crate::ui::gui::phone::narrow;
        let window = narrow::Window::sized(2.0);
        for width in [180.0_f32, 240.0, 400.0] {
            let frame = narrow::settled(&window, width, &mut |ui| {
                name_detail_action(ui, "Radio 2 with a long name that goes on", "playlist", "Play", "Play Radio 2");
            });
            let action = frame.words.iter().find(|(_, t)| t == "Play").expect("the action");
            assert!(action.0.right() <= width + 0.5, "{width}: the action is on the page");
            let detail = frame.words.iter().find(|(_, t)| t.to_lowercase().contains("playlist")).expect("the detail");
            let name = frame.words.iter().find(|(_, t)| t.starts_with("Radio")).unwrap();
            assert!(detail.0.top() >= name.0.bottom() - 0.5, "{width}: the detail is under the name");
            assert!(frame.pressable.iter().any(|r| r.height() >= TOUCH && r.width() >= TOUCH), "{width}: a finger can hit it");
        }
    }

    #[test]
    fn the_name_over_a_group_is_a_label_and_not_a_heading() {
        let ctx = fresh();
        let (out, _) = in_window(400.0, vec![], &ctx, |ui| group_label(ui, "Speaker"));
        let nodes: Vec<accesskit::Node> = out.platform_output.accesskit_update.unwrap().nodes.into_iter().map(|(_, n)| n).collect();
        assert!(nodes.iter().all(|n| n.role() != Role::Heading), "a screen is known by its one heading");
    }

    // movement (#312): what moves, how, and what stays still

    mod moving {
        use super::*;
        use crate::ui::gui::motion;

        fn rects(shape: &Shape, out: &mut Vec<egui::epaint::RectShape>) {
            match shape {
                Shape::Rect(r) => out.push(r.clone()),
                Shape::Vec(v) => v.iter().for_each(|s| rects(s, out)),
                _ => {}
            }
        }

        fn all_rects(out: &egui::FullOutput) -> Vec<egui::epaint::RectShape> {
            let mut v = Vec::new();
            out.shapes.iter().for_each(|c| rects(&c.shape, &mut v));
            v
        }

        /// The rectangle of the thumb: white with a dark edge of 2.
        fn thumb_of(out: &egui::FullOutput) -> Rect {
            all_rects(out).into_iter().find(|r| r.fill == PAPER && r.stroke.color == INK && r.stroke.width == 2.0).expect("the thumb").rect
        }

        fn asked(out: &egui::FullOutput) -> bool {
            out.viewport_output.values().any(|v| v.repaint_delay < std::time::Duration::from_secs(1))
        }

        impl Bench {
            /// A window that moves things, already settled, with the clock at 1 second.
            fn moving(width: f32, value: i64) -> Bench {
                let mut b = Bench::new(width, value);
                motion::set_on(&b.ctx, true);
                for n in 0..4 {
                    b.go(-4.0 + n as f64, vec![]);
                }
                b.go(1.0, vec![]);
                b
            }

            /// The same, with the phone's animations off.
            fn still(width: f32, value: i64) -> Bench {
                let b = Bench::moving(width, value);
                motion::set_on(&b.ctx, false);
                b
            }

            /// One frame at `time` seconds.
            fn go(&mut self, time: f64, events: Vec<Event>) {
                self.time = Some(time);
                self.frame(events);
            }

            fn thumb_rect(&self) -> Rect {
                thumb_of(self.out.as_ref().unwrap())
            }

            fn asked(&self) -> bool {
                asked(self.out.as_ref().unwrap())
            }

            /// Press and let go on `at` at `time` and `time + 0.03`: the value has changed after this.
            fn tap_at(&mut self, time: f64, at: Pos2) {
                self.go(time - 0.02, vec![Event::PointerMoved(at)]);
                self.go(time - 0.01, vec![pointer(at, true)]);
                self.go(time, vec![pointer(at, false)]);
            }
        }

        fn x_at(b: &Bench, value: i64) -> f32 {
            let lay = b.lay();
            x_of(value, -10, 10, lay.left, lay.right)
        }

        #[test]
        fn a_tap_on_the_plus_sets_the_value_at_once_and_the_thumb_glides_there() {
            let mut b = Bench::moving(400.0, 0);
            let (from, to) = (x_at(&b, 0), x_at(&b, 1));
            let plus = b.lay().plus.center();
            b.tap_at(2.0, plus);
            assert_eq!(b.value, 1, "the value is the new one in the frame of the tap");
            assert!((b.thumb_rect().center().x - from).abs() < 0.01, "the thumb starts where it was");
            assert!(b.asked(), "and the window asks for the next frame while it moves");
            b.go(2.0 + motion::QUICK as f64 / 2.0, vec![]);
            let half = b.thumb_rect().center().x;
            assert!(half > from + 0.1 && half < to, "halfway: {from} < {half} < {to}");
            assert!(b.asked());
            b.go(2.0 + motion::QUICK as f64 + 0.01, vec![]);
            assert!((b.thumb_rect().center().x - to).abs() < 0.01, "arrived");
            // (egui's own page fades its scroll bar for a moment after a touch)
            b.go(3.0, vec![]);
            b.go(4.0, vec![]);
            assert!(!b.asked(), "and then the window asks for nothing");
            assert_eq!(b.value, 1);
        }

        #[test]
        fn with_animations_off_the_thumb_is_there_in_the_frame_of_the_tap() {
            let mut b = Bench::still(400.0, 0);
            let to = x_at(&b, 1);
            let plus = b.lay().plus.center();
            b.tap_at(2.0, plus);
            assert_eq!(b.value, 1);
            assert!((b.thumb_rect().center().x - to).abs() < 0.01);
            b.go(3.0, vec![]);
            b.go(4.0, vec![]);
            assert!(!b.asked(), "nothing moves, nothing is asked for");
        }

        #[test]
        fn a_tap_in_the_middle_of_a_movement_works_at_once_and_turns_the_thumb_without_a_jump() {
            let mut b = Bench::moving(400.0, 0);
            let plus = b.lay().plus.center();
            b.tap_at(2.0, plus);
            b.go(2.06, vec![]);
            let before = b.thumb_rect().center().x;
            assert!(before > x_at(&b, 0) && before < x_at(&b, 1));
            b.go(2.07, vec![Event::PointerMoved(plus)]);
            b.go(2.08, vec![pointer(plus, true)]);
            let moving = b.thumb_rect().center().x;
            b.go(2.09, vec![pointer(plus, false)]);
            assert_eq!(b.value, 2, "the second tap counts, though the first one still moves");
            let after = b.thumb_rect().center().x;
            assert!(after >= moving - 0.01 && after < x_at(&b, 2), "no jump back: {moving} then {after}");
            b.go(3.0, vec![]);
            assert!((b.thumb_rect().center().x - x_at(&b, 2)).abs() < 0.01);
        }

        #[test]
        fn a_thumb_under_a_finger_is_exactly_under_it_in_every_frame() {
            for on in [true, false] {
                let mut b = if on { Bench::moving(400.0, 0) } else { Bench::still(400.0, 0) };
                let lay = b.lay();
                let grab = b.thumb() + egui::vec2(4.0, 3.0);
                b.go(2.0, vec![Event::PointerMoved(grab)]);
                b.go(2.001, vec![pointer(grab, true)]);
                // the finger goes on in tiny steps, at odd moments, some of them between two values
                let mut x = grab.x;
                let mut time = 2.002;
                for step in [9.0_f32, 1.3, 2.9, 0.4, 5.7, 6.1, 3.3, -2.2, -7.4, 8.8, 0.6, 12.5] {
                    x += step;
                    time += 0.004;
                    let at = egui::pos2(x, grab.y);
                    b.go(time, vec![Event::PointerMoved(at)]);
                    let wanted = (x - 4.0).clamp(lay.left, lay.right);
                    assert!((b.thumb_rect().center().x - wanted).abs() < 0.01, "motion {on}: the finger is at {x}, the thumb at {}", b.thumb_rect().center().x);
                }
                // and past the end it stops at the end
                b.go(time + 0.004, vec![Event::PointerMoved(egui::pos2(900.0, grab.y))]);
                assert!((b.thumb_rect().center().x - lay.right).abs() < 0.01);
            }
        }

        #[test]
        fn a_value_that_comes_from_the_speaker_glides_but_not_while_the_thumb_is_held() {
            let mut b = Bench::moving(400.0, 0);
            b.value = 6;
            b.go(2.0, vec![]);
            assert!((b.thumb_rect().center().x - x_at(&b, 0)).abs() < 0.01, "it starts from where it was");
            b.go(2.0 + motion::QUICK as f64 / 2.0, vec![]);
            let half = b.thumb_rect().center().x;
            assert!(half > x_at(&b, 0) && half < x_at(&b, 6), "{half}");
            b.go(3.0, vec![]);
            assert!((b.thumb_rect().center().x - x_at(&b, 6)).abs() < 0.01);
            // held: the finger decides, whatever the speaker says
            let grab = b.thumb();
            b.go(4.0, vec![Event::PointerMoved(grab)]);
            b.go(4.01, vec![pointer(grab, true)]);
            b.go(4.02, vec![Event::PointerMoved(grab + egui::vec2(-20.0, 0.0))]);
            let held_at = b.thumb_rect().center().x;
            b.value = 10;
            b.go(4.03, vec![]);
            assert!((b.thumb_rect().center().x - held_at).abs() < 0.01, "the thumb stays under the finger");
        }

        #[test]
        fn the_thumb_grows_a_little_while_held_and_shrinks_when_let_go() {
            let mut b = Bench::moving(400.0, 0);
            let rest = b.thumb_rect().size();
            assert_eq!(rest, THUMB);
            let grab = b.thumb();
            b.go(2.0, vec![Event::PointerMoved(grab)]);
            b.go(2.01, vec![pointer(grab, true)]);
            b.go(2.02, vec![Event::PointerMoved(grab + egui::vec2(10.0, 0.0))]);
            let start = b.thumb_rect().size();
            assert!(start.y < THUMB.y + 3.0, "it starts small and grows: {start:?}");
            b.go(2.02 + motion::BRIEF as f64 / 2.0, vec![Event::PointerMoved(grab + egui::vec2(10.0, 0.0))]);
            let half = b.thumb_rect().size();
            assert!(half.y > start.y && half.y < THUMB.y + 6.0, "{half:?}");
            b.go(2.5, vec![]);
            let held = b.thumb_rect().size();
            assert!(held.x > THUMB.x && held.y > THUMB.y && held.y <= THUMB.y * 1.3, "bigger, but a little: {held:?}");
            assert!(b.thumb_rect().height() < TOUCH, "still inside the row");
            b.go(3.0, vec![pointer(grab + egui::vec2(10.0, 0.0), false)]);
            assert!(b.thumb_rect().size().y > THUMB.y, "soft end: not small at once");
            b.go(3.5, vec![]);
            assert_eq!(b.thumb_rect().size(), THUMB);
            b.go(4.0, vec![]);
            assert!(!b.asked());
        }

        #[test]
        fn with_animations_off_the_thumb_does_not_grow_over_time_but_is_final_at_once() {
            let mut b = Bench::still(400.0, 0);
            let grab = b.thumb();
            b.go(2.0, vec![Event::PointerMoved(grab)]);
            b.go(2.01, vec![pointer(grab, true)]);
            b.go(2.02, vec![Event::PointerMoved(grab + egui::vec2(10.0, 0.0))]);
            let first = b.thumb_rect().size();
            b.go(2.03, vec![Event::PointerMoved(grab + egui::vec2(10.0, 0.0))]);
            assert_eq!(b.thumb_rect().size(), first);
            b.go(2.5, vec![pointer(grab + egui::vec2(10.0, 0.0), false)]);
            assert_eq!(b.thumb_rect().size(), THUMB);
        }

        #[test]
        fn what_goes_to_the_speaker_is_the_same_with_and_without_movement() {
            // the same fingers at the same moments: the values the slider reports, frame by frame, never differ
            let run = |on: bool| {
                let mut b = if on { Bench::moving(400.0, 0) } else { Bench::still(400.0, 0) };
                let mut seen = Vec::new();
                let lay = b.lay();
                let plus = lay.plus.center();
                let minus = lay.minus.center();
                let mut events: Vec<(f64, Vec<Event>)> = Vec::new();
                for (t, at) in [(2.0, plus), (2.05, plus), (2.3, minus)] {
                    events.push((t - 0.02, vec![Event::PointerMoved(at)]));
                    events.push((t - 0.01, vec![pointer(at, true)]));
                    events.push((t, vec![pointer(at, false)]));
                }
                let grab = egui::pos2(x_of(1, -10, 10, lay.left, lay.right), b.row.center().y);
                events.push((3.0, vec![Event::PointerMoved(grab)]));
                events.push((3.01, vec![pointer(grab, true)]));
                for n in 0..30 {
                    events.push((3.02 + n as f64 * 0.016, vec![Event::PointerMoved(grab + egui::vec2(3.0 * n as f32, 0.0))]));
                }
                events.push((3.6, vec![pointer(grab + egui::vec2(87.0, 0.0), false)]));
                events.push((3.62, vec![]));
                events.push((3.9, vec![]));
                for (t, e) in events {
                    b.changed = false;
                    b.go(t, e);
                    seen.push((b.value, b.changed));
                }
                seen
            };
            let (with, without) = (run(true), run(false));
            assert_eq!(with, without);
            assert!(with.iter().any(|(v, _)| *v == 2) && with.last().unwrap().0 > 2, "the script really moved the value: {with:?}");
        }

        #[test]
        fn the_hit_areas_stay_where_they_are_during_a_movement() {
            let mut b = Bench::moving(400.0, 0);
            let plus = b.lay().plus.center();
            b.tap_at(2.0, plus);
            b.go(2.01, vec![]);
            let at_start = b.pressable.clone();
            b.go(2.07, vec![]);
            assert_eq!(b.pressable, at_start, "halfway");
            b.go(2.14, vec![]);
            assert_eq!(b.pressable, at_start, "nearly there");
            b.go(2.5, vec![]);
            assert_eq!(b.pressable, at_start, "arrived");
            assert!(!at_start.is_empty());
        }

        #[test]
        fn a_screen_reader_hears_the_real_value_at_once() {
            let mut b = Bench::moving(400.0, 0);
            let plus = b.lay().plus.center();
            let heard = |b: &Bench| {
                let n = named(&b.nodes(), "bass");
                (n.numeric_value(), n.value().map(str::to_string))
            };
            b.tap_at(2.0, plus);
            assert_eq!(heard(&b), (Some(1.0), Some("+1".to_string())), "in the frame of the tap");
            b.go(2.07, vec![]);
            assert_eq!(heard(&b), (Some(1.0), Some("+1".to_string())), "halfway");
            // and the text of the value is the real one too
            assert!(b.text().iter().any(|t| t == "+1"), "{:?}", b.text());
        }

        #[test]
        fn a_slider_that_stands_still_asks_for_no_new_frame() {
            let mut b = Bench::moving(400.0, 3);
            for n in 0..6 {
                b.go(2.0 + n as f64, vec![]);
                assert!(!b.asked(), "frame {n}");
            }
        }

        #[test]
        fn the_text_of_a_slider_does_not_move_while_the_thumb_does() {
            let mut b = Bench::moving(400.0, 0);
            let words = |b: &Bench| -> Vec<(Rect, String)> {
                let out = b.out.as_ref().unwrap();
                out.shapes.iter().filter_map(|c| if let Shape::Text(t) = &c.shape { Some((t.visual_bounding_rect(), t.galley.text().to_string())) } else { None }).collect()
            };
            let plus = b.lay().plus.center();
            b.tap_at(2.0, plus);
            b.go(2.01, vec![]);
            let a = words(&b);
            b.go(2.07, vec![]);
            let m = words(&b);
            b.go(2.5, vec![]);
            let z = words(&b);
            assert_eq!(a, m);
            assert_eq!(m, z);
        }

        fn drag_over(b: &mut Bench, from: f32, to: f32, step: f32, start: f64) -> f64 {
            let y = b.row.center().y;
            b.go(start, vec![Event::PointerMoved(egui::pos2(from, y))]);
            b.go(start + 0.001, vec![pointer(egui::pos2(from, y), true)]);
            let mut time = start + 0.002;
            let mut x = from;
            while (x - to).abs() > 0.01 {
                x = if to > from { (x + step).min(to) } else { (x - step).max(to) };
                time += 0.008;
                b.go(time, vec![Event::PointerMoved(egui::pos2(x, y))]);
            }
            time
        }

        #[test]
        fn a_thumb_dragged_over_zero_ticks_once_and_back_ticks_once_more() {
            for on in [true, false] {
                let mut b = if on { Bench::moving(400.0, -6) } else { Bench::still(400.0, -6) };
                let lay = b.lay();
                let (left, zero, right) = (x_of(-6, -10, 10, lay.left, lay.right), x_of(0, -10, 10, lay.left, lay.right), x_of(6, -10, 10, lay.left, lay.right));
                let t = drag_over(&mut b, left, right, 1.5, 2.0);
                assert_eq!(motion::ticks(&b.ctx), 1, "motion {on}: over zero, once");
                // a finger that trembles at the mark afterwards makes no buzz
                let y = b.row.center().y;
                for (n, dx) in [-3.0_f32, 2.0, -2.0, 3.0, 1.0].into_iter().enumerate() {
                    b.go(t + 0.01 * (n + 1) as f64, vec![Event::PointerMoved(egui::pos2(zero + dx, y))]);
                }
                assert_eq!(motion::ticks(&b.ctx), 2, "motion {on}: coming back to the mark from the right is the second crossing, and the trembling adds none beyond it: {}", motion::ticks(&b.ctx));
                b.go(t + 0.2, vec![pointer(egui::pos2(zero, y), false)]);
            }
        }

        #[test]
        fn a_finger_that_trembles_around_zero_makes_one_tick() {
            let mut b = Bench::moving(400.0, -8);
            let lay = b.lay();
            let (left, zero) = (x_of(-8, -10, 10, lay.left, lay.right), x_of(0, -10, 10, lay.left, lay.right));
            let t = drag_over(&mut b, left, zero - 4.0, 2.0, 2.0);
            let y = b.row.center().y;
            for (n, dx) in [3.0_f32, -2.0, 4.0, -3.0, 2.0, -4.0, 3.0, -1.0].into_iter().enumerate() {
                b.go(t + 0.01 * (n + 1) as f64, vec![Event::PointerMoved(egui::pos2(zero + dx, y))]);
            }
            assert_eq!(motion::ticks(&b.ctx), 1);
        }

        #[test]
        fn taps_the_keyboard_and_a_slider_without_zero_in_the_middle_never_tick() {
            let mut b = Bench::moving(400.0, -1);
            let plus = b.lay().plus.center();
            b.tap_at(2.0, plus);
            assert_eq!(b.value, 0);
            b.tap_at(2.5, plus);
            assert_eq!(b.value, 1);
            assert_eq!(motion::ticks(&b.ctx), 0, "a tap on the plus over zero is no drag");
            // a slider from 0 up has no middle
            let ctx = fresh();
            motion::set_on(&ctx, true);
            let mut value = 0_i64;
            let frame = |time: f64, events: Vec<Event>, value: &mut i64| {
                let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 600.0))), events, time: Some(time), ..Default::default() };
                let mut out = ctx.run_ui(input, |ui| {
                    crate::ui::gui::phone::touch_spacing(ui.spacing_mut());
                    slider(ui, "delay", value, 0, 20, SHOW);
                });
                out.textures_delta.clear();
                out
            };
            for n in 0..4 {
                frame(n as f64, vec![], &mut value);
            }
            let out = frame(5.0, vec![], &mut value);
            let thumb = thumb_of(&out);
            frame(6.0, vec![Event::PointerMoved(thumb.center())], &mut value);
            frame(6.01, vec![pointer(thumb.center(), true)], &mut value);
            for n in 1..30 {
                frame(6.02 + n as f64 * 0.01, vec![Event::PointerMoved(thumb.center() + egui::vec2(8.0 * n as f32, 0.0))], &mut value);
            }
            assert!(value > 10, "it was dragged far: {value}");
            assert_eq!(motion::ticks(&ctx), 0);
        }

        // the switch

        fn switch_frame(ctx: &egui::Context, time: f64, events: Vec<Event>, on: &mut bool) -> egui::FullOutput {
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 600.0))), events, time: Some(time), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                crate::ui::gui::phone::touch_spacing(ui.spacing_mut());
                if switch(ui, "loudness", *on).clicked() {
                    *on = !*on;
                }
            });
            out.textures_delta.clear();
            out
        }

        fn settled_switch(on: bool, moving: bool) -> (egui::Context, bool) {
            let ctx = fresh();
            let mut on = on;
            for n in 0..4 {
                switch_frame(&ctx, -4.0 + n as f64, vec![], &mut on);
            }
            motion::set_on(&ctx, moving);
            switch_frame(&ctx, 1.0, vec![], &mut on);
            (ctx, on)
        }

        /// The knob: the small square inside the switch, and the fill of the switch.
        fn knob_and_track(out: &egui::FullOutput) -> (egui::epaint::RectShape, egui::epaint::RectShape) {
            let rs = all_rects(out);
            let track = rs.iter().find(|r| r.rect.size() == SWITCH).expect("the switch").clone();
            let knob = rs.iter().find(|r| r.rect.size() == egui::vec2(20.0, 20.0)).expect("the knob").clone();
            (knob, track)
        }

        fn tap_switch(ctx: &egui::Context, time: f64, on: &mut bool) -> egui::FullOutput {
            let at = egui::pos2(20.0, 20.0);
            switch_frame(ctx, time - 0.02, vec![Event::PointerMoved(at)], on);
            switch_frame(ctx, time - 0.01, vec![pointer(at, true)], on);
            switch_frame(ctx, time, vec![pointer(at, false)], on);
            // the caller turns it after the tap, so the new state is drawn in the next frame: that is where a movement starts
            switch_frame(ctx, time + 0.001, vec![], on)
        }

        #[test]
        fn a_switch_slides_and_the_colour_fades_along() {
            let (ctx, mut on) = settled_switch(false, true);
            let out = switch_frame(&ctx, 1.5, vec![], &mut on);
            let (k0, t0) = knob_and_track(&out);
            let out = tap_switch(&ctx, 2.0, &mut on);
            assert!(on, "the tap turned it");
            let (ks, ts) = knob_and_track(&out);
            assert_eq!((ks.rect, ks.fill, ts.fill), (k0.rect, k0.fill, t0.fill), "it starts as it was");
            assert!(asked(&out));
            let out = switch_frame(&ctx, 2.0 + motion::QUICK as f64 / 2.0, vec![], &mut on);
            let (km, tm) = knob_and_track(&out);
            assert!(km.rect.center().x > k0.rect.center().x + 1.0, "the knob has moved");
            assert!(tm.fill != t0.fill && tm.fill != PAPER, "and the fill is on its way: {:?}", tm.fill);
            let out = switch_frame(&ctx, 2.0 + motion::QUICK as f64 + 0.01, vec![], &mut on);
            let (ke, te) = knob_and_track(&out);
            assert!(ke.rect.center().x > km.rect.center().x);
            assert_eq!((te.fill, ke.fill), (PAPER, INK));
            assert!((ke.rect.right() - (te.rect.right() - 4.0)).abs() < 0.01, "at the right end");
            switch_frame(&ctx, 3.0, vec![], &mut on);
            let out = switch_frame(&ctx, 4.0, vec![], &mut on);
            assert!(!asked(&out), "and then it asks for nothing");
        }

        #[test]
        fn a_switch_with_animations_off_is_at_its_end_at_once() {
            let (ctx, mut on) = settled_switch(false, false);
            let out = tap_switch(&ctx, 2.0, &mut on);
            let (ke, te) = knob_and_track(&out);
            assert_eq!((te.fill, ke.fill), (PAPER, INK));
            assert!((ke.rect.right() - (te.rect.right() - 4.0)).abs() < 0.01);
            switch_frame(&ctx, 3.0, vec![], &mut on);
            let out = switch_frame(&ctx, 4.0, vec![], &mut on);
            assert!(!asked(&out));
        }

        #[test]
        fn a_switch_keeps_its_words_and_its_hit_area_while_it_slides_and_tells_the_truth_at_once() {
            let (ctx, mut on) = settled_switch(false, true);
            let words = |out: &egui::FullOutput| -> Vec<(Rect, String)> { out.shapes.iter().filter_map(|c| if let Shape::Text(t) = &c.shape { Some((t.visual_bounding_rect(), t.galley.text().to_string())) } else { None }).collect() };
            let before = switch_frame(&ctx, 1.5, vec![], &mut on);
            let first = tap_switch(&ctx, 2.0, &mut on);
            // the words on the row are the new state in the frame of the tap: the same places, only the word On instead of Off
            let w_first = words(&first);
            let mid = switch_frame(&ctx, 2.07, vec![], &mut on);
            assert_eq!(words(&mid), w_first);
            let places = |ws: &[(Rect, String)]| ws.iter().filter(|(_, t)| t == "Loudness").map(|(r, _)| *r).collect::<Vec<_>>();
            assert_eq!(places(&words(&before)), places(&w_first), "the label does not move");
            assert!(w_first.iter().any(|(_, t)| t == "ON"), "the word says On at once");
            // a screen reader hears the real state in the frame of the tap and halfway
            for out in [first, mid] {
                let node = out.platform_output.accesskit_update.unwrap().nodes.into_iter().map(|(_, n)| n).find(|n| n.label() == Some("loudness")).unwrap();
                assert_eq!(node.toggled(), Some(accesskit::Toggled::True));
            }
            // a tap in the middle of the slide turns it back at once
            let out = tap_switch(&ctx, 2.1, &mut on);
            assert!(!on);
            let node = out.platform_output.accesskit_update.unwrap().nodes.into_iter().map(|(_, n)| n).find(|n| n.label() == Some("loudness")).unwrap();
            assert_eq!(node.toggled(), Some(accesskit::Toggled::False));
        }

        #[test]
        fn the_knob_fades_from_one_end_to_the_other_with_no_big_step() {
            assert_eq!((knob_colour(0.0), knob_colour(1.0)), (MUTED, INK), "the ends are as they were");
            let mut last = knob_colour(0.0);
            for n in 1..=60 {
                let now = knob_colour(n as f32 / 60.0);
                let step = [(last.r(), now.r()), (last.g(), now.g()), (last.b(), now.b())].iter().map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap();
                assert!(step <= 8, "frame {n}: the knob jumps {step}");
                last = now;
            }
        }

        #[test]
        fn a_switch_that_appears_between_two_others_does_not_move_and_neither_do_the_others() {
            fn column(ctx: &egui::Context, time: f64, rows: &[(&str, bool)]) -> (Vec<(f32, Color32)>, bool) {
                let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 800.0))), time: Some(time), ..Default::default() };
                let mut out = ctx.run_ui(input, |ui| {
                    crate::ui::gui::phone::touch_spacing(ui.spacing_mut());
                    for (name, on) in rows {
                        switch(ui, name, *on);
                    }
                });
                out.textures_delta.clear();
                let rs = all_rects(&out);
                let tracks: Vec<_> = rs.iter().filter(|r| r.rect.size() == SWITCH).collect();
                let knobs: Vec<_> = rs.iter().filter(|r| r.rect.size() == Vec2::splat(SWITCH.y - 8.0)).collect();
                let at = tracks.iter().zip(&knobs).map(|(t, k)| (k.rect.center().x - t.rect.left(), t.fill)).collect();
                (at, asked(&out))
            }
            let ctx = fresh();
            motion::set_on(&ctx, true);
            let two = [("loudness", false), ("trueplay", true)];
            for n in 0..4 {
                column(&ctx, 1.0 + n as f64, &two);
            }
            let (before, _) = column(&ctx, 6.0, &two);
            // the night switch comes in between, off
            let three = [("loudness", false), ("night", false), ("trueplay", true)];
            let (mid, _) = column(&ctx, 6.01, &three);
            assert_eq!(mid, vec![before[0], before[0], before[1]], "nothing moved, and the new one is where an off switch is");
            column(&ctx, 7.0, &three);
            let (_, asked) = column(&ctx, 8.0, &three);
            assert!(!asked, "no frame is asked for");
        }

        #[test]
        fn a_slider_that_glides_over_zero_makes_no_tick() {
            // a value from the speaker, a tap on the line and taps on the plus all move the thumb over the mark, with no finger on it
            let mut b = Bench::moving(400.0, -6);
            b.value = 6;
            for n in 0..25 {
                b.go(2.0 + n as f64 * 0.01, vec![]);
            }
            assert_eq!(b.thumb_rect().center().x, x_at(&b, 6));
            let lay = b.lay();
            b.tap_at(3.0, egui::pos2(x_of(-6, -10, 10, lay.left, lay.right), b.row.center().y));
            for n in 0..25 {
                b.go(3.01 + n as f64 * 0.01, vec![]);
            }
            assert_eq!(b.value, -6, "the tap on the line moved it back over zero");
            let (plus, minus) = (lay.plus.center(), lay.minus.center());
            let mut t = 4.0;
            for _ in 0..8 {
                b.tap_at(t, plus);
                for n in 0..4 {
                    b.go(t + 0.01 + n as f64 * 0.01, vec![]);
                }
                t += 0.2;
            }
            assert!(b.value > 0, "the plus took it over zero: {}", b.value);
            for _ in 0..8 {
                b.tap_at(t, minus);
                for n in 0..4 {
                    b.go(t + 0.01 + n as f64 * 0.01, vec![]);
                }
                t += 0.2;
            }
            assert_eq!(motion::ticks(&b.ctx), 0);
        }

        #[test]
        fn a_slider_that_comes_back_after_a_frame_away_is_at_its_value_and_so_is_one_in_another_room() {
            // (a) the page was not drawn for a frame, and the value changed meanwhile
            let mut b = Bench::moving(400.0, 0);
            b.draw = false;
            b.go(2.0, vec![]);
            b.value = 6;
            b.draw = true;
            b.go(2.01, vec![]);
            assert_eq!(b.thumb_rect().center().x, x_at(&b, 6), "it is just there");
            b.go(3.0, vec![]);
            b.go(4.0, vec![]);
            assert!(!b.asked());
            // (b) the room changes while the slider stays on the screen: the same slider, another room's value
            b.value = -4;
            motion::everything_at_its_end(&b.ctx);
            b.go(5.0, vec![]);
            assert_eq!(b.thumb_rect().center().x, x_at(&b, -4), "it is there in the first frame of the new room");
            // and a change in the same room glides, as it did
            b.value = 5;
            b.go(6.0, vec![]);
            assert!(b.thumb_rect().center().x < x_at(&b, 5));
        }

        #[test]
        fn a_switch_that_comes_back_or_is_in_another_room_is_in_its_state_at_once() {
            let (ctx, _) = settled_switch(false, true);
            let mut on = true;
            // (a) one frame without it, and it is on when it comes back
            ctx.run_ui(RawInput { time: Some(2.0), ..Default::default() }, |_| {}).textures_delta.clear();
            let (knob, track) = knob_and_track(&switch_frame(&ctx, 2.01, vec![], &mut on));
            assert_eq!((track.fill, knob.fill), (PAPER, INK));
            // (b) the room changes: off in the other room
            on = false;
            switch_frame(&ctx, 3.0, vec![], &mut on);
            on = true;
            motion::everything_at_its_end(&ctx);
            let (knob, track) = knob_and_track(&switch_frame(&ctx, 3.01, vec![], &mut on));
            assert_eq!((track.fill, knob.fill), (PAPER, INK));
        }

        #[test]
        fn choices_that_come_back_or_are_in_another_room_have_the_mark_on_the_choice_at_once() {
            let (ctx, _) = settled_choices(0, true);
            let mut sel = 2;
            ctx.run_ui(RawInput { time: Some(2.0), ..Default::default() }, |_| {}).textures_delta.clear();
            let out = choices_frame(&ctx, 2.01, vec![], &mut sel);
            assert!((mark_of(&out).left() - 400.0 * 2.0 / 3.0).abs() < 0.5, "{:?}", mark_of(&out));
            sel = 0;
            choices_frame(&ctx, 3.0, vec![], &mut sel);
            sel = 1;
            motion::everything_at_its_end(&ctx);
            let out = choices_frame(&ctx, 3.01, vec![], &mut sel);
            assert!((mark_of(&out).left() - 400.0 / 3.0).abs() < 0.5, "{:?}", mark_of(&out));
        }

        // the choices

        fn choices_frame(ctx: &egui::Context, time: f64, events: Vec<Event>, selected: &mut usize) -> egui::FullOutput {
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 600.0))), events, time: Some(time), ..Default::default() };
            let options: Vec<String> = ["Low", "Middle", "High"].iter().map(|s| s.to_string()).collect();
            let mut out = ctx.run_ui(input, |ui| {
                crate::ui::gui::phone::touch_spacing(ui.spacing_mut());
                if let Some(i) = choices(ui, "size", &options, *selected) {
                    *selected = i;
                }
            });
            out.textures_delta.clear();
            out
        }

        fn mark_of(out: &egui::FullOutput) -> Rect {
            all_rects(out).into_iter().find(|r| r.fill == PAPER).expect("the mark").rect
        }

        fn label_colour(out: &egui::FullOutput, word: &str) -> Color32 {
            fn find(shape: &Shape, word: &str) -> Option<Color32> {
                match shape {
                    Shape::Text(t) if t.galley.text() == word => t.galley.job.sections.first().map(|s| s.format.color),
                    Shape::Vec(v) => v.iter().find_map(|s| find(s, word)),
                    _ => None,
                }
            }
            out.shapes.iter().find_map(|c| find(&c.shape, word)).unwrap_or_else(|| panic!("no {word}"))
        }

        fn settled_choices(selected: usize, moving: bool) -> (egui::Context, usize) {
            let ctx = fresh();
            let mut selected = selected;
            for n in 0..4 {
                choices_frame(&ctx, -4.0 + n as f64, vec![], &mut selected);
            }
            motion::set_on(&ctx, moving);
            choices_frame(&ctx, 1.0, vec![], &mut selected);
            (ctx, selected)
        }

        fn tap_third(ctx: &egui::Context, time: f64, selected: &mut usize) -> egui::FullOutput {
            let at = egui::pos2(400.0 * 5.0 / 6.0, 30.0);
            let at = egui::pos2(at.x, choices_row_y(ctx, selected));
            choices_frame(ctx, time - 0.02, vec![Event::PointerMoved(at)], selected);
            choices_frame(ctx, time - 0.01, vec![pointer(at, true)], selected);
            choices_frame(ctx, time, vec![pointer(at, false)], selected);
            // the new choice is drawn from the next frame on: that is where a movement starts
            choices_frame(ctx, time + 0.001, vec![], selected)
        }

        fn choices_row_y(ctx: &egui::Context, selected: &mut usize) -> f32 {
            mark_of(&choices_frame(ctx, 0.5, vec![], selected)).center().y
        }

        #[test]
        fn the_mark_of_a_choice_glides_to_the_new_one() {
            let (ctx, mut selected) = settled_choices(0, true);
            let start = mark_of(&choices_frame(&ctx, 1.5, vec![], &mut selected));
            let first = tap_third(&ctx, 2.0, &mut selected);
            assert_eq!(selected, 2, "the tap's answer is there at once");
            assert_eq!(mark_of(&first), start, "the mark starts where it was");
            assert!(asked(&first));
            let mid = choices_frame(&ctx, 2.0 + motion::QUICK as f64 / 2.0, vec![], &mut selected);
            assert!(mark_of(&mid).left() > start.left() + 1.0 && mark_of(&mid).left() < 400.0 * 2.0 / 3.0, "{:?}", mark_of(&mid));
            let colour = label_colour(&mid, "Low");
            assert!(colour != PAPER && colour != INK || mark_of(&mid).left() > start.left(), "the words follow the mark");
            let end = choices_frame(&ctx, 2.0 + motion::QUICK as f64 + 0.01, vec![], &mut selected);
            assert!((mark_of(&end).left() - 400.0 * 2.0 / 3.0).abs() < 0.5, "{:?}", mark_of(&end));
            assert_eq!((label_colour(&end, "High"), label_colour(&end, "Low")), (INK, PAPER));
            choices_frame(&ctx, 3.0, vec![], &mut selected);
            assert!(!asked(&choices_frame(&ctx, 4.0, vec![], &mut selected)));
        }

        #[test]
        fn the_words_of_a_row_of_choices_stay_where_they_are_while_the_mark_moves() {
            let (ctx, mut selected) = settled_choices(0, true);
            let words = |out: &egui::FullOutput| -> Vec<(Rect, String)> { out.shapes.iter().filter_map(|c| if let Shape::Text(t) = &c.shape { Some((t.visual_bounding_rect(), t.galley.text().to_string())) } else { None }).collect() };
            let before = words(&choices_frame(&ctx, 1.5, vec![], &mut selected));
            let first = tap_third(&ctx, 2.0, &mut selected);
            assert_eq!(words(&first), before);
            assert_eq!(words(&choices_frame(&ctx, 2.07, vec![], &mut selected)), before);
            assert_eq!(words(&choices_frame(&ctx, 2.5, vec![], &mut selected)), before);
        }

        #[test]
        fn with_animations_off_the_mark_is_on_the_new_choice_at_once() {
            let (ctx, mut selected) = settled_choices(0, false);
            let first = tap_third(&ctx, 2.0, &mut selected);
            assert!((mark_of(&first).left() - 400.0 * 2.0 / 3.0).abs() < 0.5);
            choices_frame(&ctx, 3.0, vec![], &mut selected);
            assert!(!asked(&choices_frame(&ctx, 4.0, vec![], &mut selected)));
        }
    }
}
