//! The phone's own controls, painted by hand: a slider with a minus and a plus, a switch that says On or Off, a joined
//! row of choices, a text action and a button. The sizes follow the phone design (a finger is at least 48 points tall).
//!
//! Only the phone's screens use them (see `Session::phone_parts`): the window on a computer draws its own
//! controls, and nothing here is reached from there. Each control is drawn from numbers that the tests below check
//! without a window: where the thumb sits for a value, which value a finger asks for, what one tap changes.

use std::sync::Arc;

use eframe::egui::{self, epaint::StrokeKind, Color32, FocusDirection, Key, Pos2, Rect, Response, RichText, Role, Sense, Stroke, Vec2, WidgetInfo};

use super::phone::TOUCH;
use super::theme::{mono_sized, prose_sized, width_of, DIM, EDGE, INK, INK_2, LINE, MUTED, PAPER};
use crate::i18n::msg;

/// The line the thumb slides on.
const RAIL: f32 = 4.0;
/// The thumb: narrow and tall, so it is easy to see and does not cover the line.
const THUMB: Vec2 = egui::vec2(12.0, 28.0);
/// Between the minus (or the plus) and the end of the line. The thumb at the lowest value stands this far from the minus, plus
/// the dark edge it is drawn with, which is 2 points: never under 8 of white to the button.
const GAP: f32 = 10.0;
/// A finger that moves less than this has not said yet whether it wants to slide the thumb or scroll the page.
const SLOP: f32 = 6.0;
/// The mark at zero on a slider that has its zero in the middle.
const ZERO_MARK: Vec2 = egui::vec2(2.0, 16.0);
/// How far above the thumb the value stands while the thumb is held: a finger never covers it.
const BUBBLE_RISE: f32 = 52.0;
/// The switch itself, and the room between it and the word On or Off.
const SWITCH: Vec2 = egui::vec2(44.0, 28.0);
const SIDE: f32 = 12.0;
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
pub fn row(rect: Rect) -> Row {
    let side = egui::vec2(TOUCH, TOUCH);
    let minus = Rect::from_min_size(rect.min, side);
    let plus = Rect::from_min_size(egui::pos2(rect.right() - TOUCH, rect.top()), side);
    // a window too narrow for anything between the buttons still gets a line the thumb fits on
    let right_end = (plus.left() - GAP).max(minus.right() + GAP + THUMB.x);
    let track = Rect::from_min_max(egui::pos2(minus.right() + GAP, rect.top()), egui::pos2(right_end, rect.bottom()));
    Row { minus, plus, track, left: track.left() + THUMB.x / 2.0, right: track.right() - THUMB.x / 2.0 }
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
    slider_core(ui, name, value, min, max, show, None)
}

/// The same slider, but a tap on the minus or the plus does not move the value: it is handed back (-1 or 1) for the caller to take as a
/// step by its own rules (the volume's key limit), and the value follows when the caller has moved it.
pub fn slider_stepping(ui: &mut egui::Ui, name: &str, value: &mut i64, min: i64, max: i64, show: &dyn Fn(i64) -> String) -> (Response, Option<i64>) {
    let mut step = None;
    let r = slider_core(ui, name, value, min, max, show, Some(&mut step));
    (r, step)
}

fn slider_core(ui: &mut egui::Ui, name: &str, value: &mut i64, min: i64, max: i64, show: &dyn Fn(i64) -> String, mut stepping: Option<&mut Option<i64>>) -> Response {
    let id = ui.make_persistent_id(("phone-slider", name));
    let width = ui.available_width();
    let text = |v: i64| mono_sized(show(v), VALUE_SIZE).color(PAPER);
    // the name takes what the widest value leaves, and wraps; the value is at the right end
    let widest = [min, max, *value].into_iter().map(|v| width_of(ui, text(v))).fold(0.0, f32::max);
    let name_galley = galley(ui, mono_sized(name, 12.0), Some((width - widest - 2.0 * SIDE).max(24.0)));
    // the name belongs to its own row: twice the room above it that there is below it
    ui.add_space(ABOVE_NAME);
    let value_height = galley(ui, text(*value), None).size().y;
    let header_height = name_galley.size().y.max(value_height);
    let (header, _) = ui.allocate_exact_size(egui::vec2(width, header_height), Sense::hover());
    ui.add_space(BELOW_NAME - ui.spacing().item_spacing.y);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, TOUCH), Sense::hover());
    let lay = row(rect);
    let cy = rect.center().y;
    let old = *value;

    let minus = ui.interact(lay.minus, id.with("minus"), Sense::click());
    let rail = ui.interact(lay.track, id.with("rail"), Sense::CLICK);
    let x = x_of(*value, min, max, lay.left, lay.right);
    let thumb_box = Rect::from_center_size(egui::pos2(x, cy), egui::vec2(TOUCH, TOUCH)).intersect(lay.track);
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
                Grab::Slide { offset } => *value = value_at(at.x - offset, min, max, lay.left, lay.right),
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
    let x = x_of(*value, min, max, lay.left, lay.right);
    let shown = show(*value);

    // the header: the name at the left, the value at the right, in one style
    let painter = ui.painter();
    painter.galley(egui::pos2(header.left(), header.center().y - name_galley.size().y / 2.0), name_galley, MUTED);
    let value_galley = galley(ui, text(*value), None);
    painter.galley(egui::pos2(header.right() - value_galley.size().x, header.center().y - value_galley.size().y / 2.0), value_galley, PAPER);

    // the line, what is filled, and the mark at zero
    painter.rect_filled(Rect::from_min_max(egui::pos2(lay.track.left(), cy - RAIL / 2.0), egui::pos2(lay.track.right(), cy + RAIL / 2.0)), 2, EDGE);
    let zero = zero_in_the_middle(min, max);
    let origin = if zero { x_of(0, min, max, lay.left, lay.right) } else { lay.track.left() };
    if (x - origin).abs() > 0.0 {
        painter.rect_filled(Rect::from_min_max(egui::pos2(origin.min(x), cy - RAIL / 2.0), egui::pos2(origin.max(x), cy + RAIL / 2.0)), 0, PAPER);
    }
    if zero {
        painter.rect_filled(Rect::from_center_size(egui::pos2(origin, cy), ZERO_MARK), 0, MUTED);
    }
    // the thumb: white with a dark edge, whatever the finger does. Held, a ring stands around it.
    let thumb_rect = Rect::from_center_size(egui::pos2(x, cy), THUMB);
    if held {
        painter.circle_stroke(thumb_rect.center(), 26.0, Stroke::new(2.0, EDGE));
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
    painter.rect(r.rect, 2, if down && !at_limit { LINE } else { INK }, Stroke::new(1.0, stroke), StrokeKind::Inside);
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
    let height = if stacked { label.size().y + 8.0 + SWITCH.y + 12.0 } else { (label.size().y + 16.0).max(TOUCH) };
    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, height), Sense::click());
    let painter = ui.painter();
    let (label_y, line_y) = if stacked { (rect.top() + 4.0, rect.bottom() - 6.0 - SWITCH.y / 2.0) } else { (rect.center().y - label.size().y / 2.0, rect.center().y) };
    painter.galley(egui::pos2(rect.left(), label_y), label, PAPER);
    let track = Rect::from_center_size(egui::pos2(rect.right() - SWITCH.x / 2.0, line_y), SWITCH);
    let word = galley(ui, word(on), None);
    painter.galley(egui::pos2(track.left() - SIDE - word.size().x, line_y - word.size().y / 2.0), word, MUTED);
    painter.rect(track, 2, if on { PAPER } else { INK }, Stroke::new(1.0, EDGE), StrokeKind::Inside);
    let knob = Vec2::splat(SWITCH.y - 8.0);
    let knob_x = if on { track.right() - 4.0 - knob.x / 2.0 } else { track.left() + 4.0 + knob.x / 2.0 };
    painter.rect_filled(Rect::from_center_size(egui::pos2(knob_x, track.center().y), knob), 1, if on { INK } else { MUTED });
    if line {
        painter.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, LINE));
    }
    focus_ring(ui, &r, track);
    let enabled = ui.is_enabled();
    r.widget_info(|| WidgetInfo::selected(Role::Switch, enabled, on, name));
    r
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
    let width = ui.available_width();
    let label = galley(ui, mono_sized(name, 12.0), Some(width));
    let (at, _) = ui.allocate_exact_size(label.size(), Sense::hover());
    ui.painter().galley(at.min, label, MUTED);
    let word = |o: &str, colour: Color32| prose_sized(o, 14.0).color(colour);
    let longest = options.iter().map(|o| width_of(ui, word(o, PAPER))).fold(0.0, f32::max);
    let per_row = ((width / (longest + 16.0).max(TOUCH)).floor() as usize).clamp(1, options.len().max(1));
    let rows = options.len().div_ceil(per_row);
    let per_row = options.len().div_ceil(rows.max(1)).max(1);
    let id = ui.make_persistent_id(("phone-choices", name));
    let mut tapped = None;
    for (n, chunk) in options.chunks(per_row).enumerate() {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, TOUCH), Sense::hover());
        let each = width / chunk.len() as f32;
        for (k, option) in chunk.iter().enumerate() {
            let i = n * per_row + k;
            let seg = Rect::from_min_size(egui::pos2(rect.left() + k as f32 * each, rect.top()), egui::vec2(each, TOUCH));
            let r = ui.interact(seg, id.with(i), Sense::click());
            let on = i == selected;
            let painter = ui.painter();
            painter.rect(seg, 0, if on { PAPER } else { INK }, Stroke::new(1.0, EDGE), StrokeKind::Inside);
            let g = galley(ui, word(option, if on { INK } else { PAPER }), Some((each - 2.0 * 4.0).max(8.0)));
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
    let width = ui.available_width();
    let per_row = per_row.max(1);
    let gap = 8.0;
    let each = ((width - gap * (per_row as f32 - 1.0)) / per_row as f32).max(8.0);
    let mut tapped = None;
    for (n, chunk) in names.chunks(per_row).enumerate() {
        if n > 0 {
            ui.add_space(gap);
        }
        let (row, _) = ui.allocate_exact_size(egui::vec2(width, TOUCH), Sense::hover());
        for (k, name) in chunk.iter().enumerate() {
            let seg = Rect::from_min_size(egui::pos2(row.left() + k as f32 * (each + gap), row.top()), egui::vec2(each, TOUCH));
            let r = ui.interact(seg, ui.make_persistent_id(("phone-profile", name)), Sense::click());
            let g = egui::WidgetText::from(prose_sized(name, 16.0).color(PAPER)).into_galley(ui, Some(egui::TextWrapMode::Truncate), (each - 12.0).max(8.0), egui::TextStyle::Body);
            let cut = g.elided;
            let painter = ui.painter();
            painter.rect(seg, 2, if r.is_pointer_button_down_on() { LINE } else { INK }, Stroke::new(1.0, if r.hovered() { MUTED } else { EDGE }), StrokeKind::Inside);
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
    // wraps when the words are wider than the page (the largest text, a long translation)
    let g = galley(ui, prose_sized(label, 16.0).color(PAPER), Some(ui.available_width()));
    let (rect, r) = ui.allocate_exact_size(egui::vec2(g.size().x.max(TOUCH), g.size().y.max(TOUCH)), Sense::click());
    let painter = ui.painter();
    let at = egui::pos2(rect.left(), rect.center().y - g.size().y / 2.0);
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
    let width = ui.available_width();
    let ag = galley(ui, prose_sized(action, 16.0).color(PAPER), Some(width.max(24.0)));
    let room = ag.size().x.max(TOUCH);
    // the name keeps at least this share of the width: with less, the action goes under the name and the name has the whole width
    let stacked = width - room - 16.0 < width * NAME_SHARE;
    let text_width = if stacked { width.max(24.0) } else { (width - room - 16.0).max(24.0) };
    let ng = galley(ui, prose_sized(name, 16.0).color(PAPER), Some(text_width));
    let dg = (!detail.is_empty()).then(|| galley(ui, mono_sized(detail, 11.0).color(MUTED), Some(text_width)));
    let text_height = ng.size().y + dg.as_ref().map_or(0.0, |d| d.size().y + 2.0);
    let height = if stacked { text_height + 8.0 + TOUCH.max(ag.size().y) } else { (text_height + 16.0).max(TOUCH) };
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
    let hit = if stacked {
        Rect::from_min_size(egui::pos2(rect.left(), rect.bottom() - TOUCH.max(ag.size().y)), egui::vec2(room, TOUCH.max(ag.size().y)))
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
    painter.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, LINE));
    focus_ring(ui, &r, hit);
    let enabled = ui.is_enabled();
    r.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, about));
    r
}

/// The share of a row's width a name keeps beside its action (see `name_detail_action`).
const NAME_SHARE: f32 = 0.6;

/// A button as wide as the screen with its words at the left: outlined in EDGE, so the outline is a line a person can see.
pub fn button(ui: &mut egui::Ui, label: &str) -> Response {
    button_looking(ui, label, false)
}

/// The same button filled in white with dark words, the look of a picked choice: for the answer that is the safe one of a question.
pub fn button_filled(ui: &mut egui::Ui, label: &str) -> Response {
    button_looking(ui, label, true)
}

fn button_looking(ui: &mut egui::Ui, label: &str, filled: bool) -> Response {
    let width = ui.available_width();
    let g = galley(ui, mono_sized(label, 13.0).color(if filled { INK } else { PAPER }), Some((width - 28.0).max(24.0)));
    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, (g.size().y + 16.0).max(TOUCH)), Sense::click());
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
    r.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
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
    }

    impl Bench {
        fn new(width: f32, value: i64) -> Bench {
            let ctx = egui::Context::default();
            crate::ui::gui::theme::install(&ctx);
            ctx.run_ui(RawInput::default(), |_| {}).textures_delta.clear();
            ctx.global_style_mut(|s| s.interaction.selectable_labels = false);
            ctx.enable_accesskit();
            Bench { ctx, width, value, changed: false, offset: 0.0, row: Rect::NOTHING, out: None }
        }

        fn frame(&mut self, events: Vec<Event>) {
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(self.width, 600.0))), events, ..Default::default() };
            let (mut value, mut changed, mut row, mut offset) = (self.value, false, self.row, self.offset);
            let mut out = self.ctx.run_ui(input, |ui| {
                crate::ui::gui::phone::touch_spacing(ui.spacing_mut());
                let area = egui::ScrollArea::vertical().id_salt("page").auto_shrink([false, false]).scroll_source(egui::scroll_area::ScrollSource::DRAG).show(ui, |ui| {
                    keep_flinging(ui);
                    ui.add_space(30.0);
                    let at = ui.cursor().min;
                    let r = slider(ui, "bass", &mut value, -10, 10, SHOW);
                    changed |= r.changed();
                    row = Rect::from_min_size(egui::pos2(at.x, r.rect.top()), egui::vec2(ui.available_width(), TOUCH));
                    ui.add_space(2000.0);
                });
                offset = area.state.clamped_offset().y;
            });
            out.textures_delta.clear();
            (self.value, self.row, self.offset) = (value, row, offset);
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
        let thumb = |b: &Bench| b.shapes().iter().flat_map(|s| match s { Shape::Vec(v) => v.clone(), other => vec![other.clone()] }).any(|s| matches!(s, Shape::Rect(r) if r.fill == PAPER && (r.rect.size() - THUMB).abs().max_elem() < 0.01 && r.stroke.color == INK));
        assert!(!ring(&b));
        assert!(thumb(&b), "white, 12 by 28, with a dark edge");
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
        assert!(thumb(&b), "the thumb is white while it is held");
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
            let boxes = out2.shapes.iter().flat_map(|c| match &c.shape { Shape::Vec(v) => v.clone(), other => vec![other.clone()] }).filter_map(|s| match s { Shape::Rect(r) if r.rect.height() == TOUCH => Some(r.rect), _ => None }).collect::<Vec<_>>();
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
}
