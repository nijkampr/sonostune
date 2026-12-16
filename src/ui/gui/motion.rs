//! The phone's small movements, shared by its controls: whether the phone allows movement, how long a movement lasts, how it
//! eases, and a value that glides to a new target. Time is egui's input time, so a test drives it with a made-up clock.
//!
//! The rules every movement keeps:
//! - Nothing waits for it: the value a control reports is the real one at once, and a movement only changes how it is painted.
//! - A movement lasts [QUICK] (or less) and never longer than [LONGEST].
//! - While a value moves the window asks for the next frame; when it has arrived it asks for nothing.
//! - With the phone's animations off (see `phone::set_animations`) a value is at its target at once.

use eframe::egui;

/// How long a usual movement takes, in seconds.
pub const QUICK: f32 = 0.15;
/// The shortest movements (a press, a thumb that grows).
pub const BRIEF: f32 = 0.1;
/// No movement lasts longer than this.
pub const LONGEST: f32 = 0.25;

/// Slow down towards the end: a soft stop, with no overshoot. `t` is how far along the movement is, 0 to 1.
pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

fn on_id() -> egui::Id {
    egui::Id::NULL.with("motion-on")
}

/// Does this window move things? A window that was never told does not (tests and pictures stay still unless they ask).
pub fn on(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(on_id())).unwrap_or(false)
}

pub fn set_on(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|d| d.insert_temp(on_id(), on));
}

/// Once a frame on the phone: follow the phone's setting for animations. A window that makes a picture (`SONOSTUNE_SHOT`) stands still,
/// so the picture is the same every time.
pub fn follow(ctx: &egui::Context) {
    static PICTURE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let picture = *PICTURE.get_or_init(|| std::env::var_os("SONOSTUNE_SHOT").is_some());
    set_on(ctx, super::phone::animations_on() && !picture);
}

/// A value on its way: where it was when the movement began, where it goes, and when that started.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Tween {
    from: f32,
    to: f32,
    start: f64,
    seconds: f32,
}

impl Tween {
    fn at(&self, now: f64) -> f32 {
        let t = ((now - self.start) / self.seconds as f64) as f32;
        if t >= 1.0 {
            self.to
        } else {
            self.from + (self.to - self.from) * ease(t)
        }
    }

    fn done(&self, now: f64) -> bool {
        self.from == self.to || now - self.start >= self.seconds as f64
    }
}

fn tween_id(id: egui::Id) -> egui::Id {
    id.with("motion-tween")
}

/// The value to paint for `id` now, on its way to `target`. A new target starts a movement from where the value is painted at that
/// moment (so a tap in the middle of a movement turns it round without a jump). The first time, with motion off, and when the
/// window is long since still, the value is the target. Asks for the next frame only while it moves.
pub fn glide(ctx: &egui::Context, id: egui::Id, target: f32, seconds: f32) -> f32 {
    let now = ctx.input(|i| i.time);
    let key = tween_id(id);
    let seconds = seconds.clamp(0.01, LONGEST);
    let old = ctx.data(|d| d.get_temp::<Tween>(key));
    let tween = match old {
        Some(t) if t.to == target => t,
        Some(t) if on(ctx) => Tween { from: t.at(now), to: target, start: now, seconds },
        _ => Tween { from: target, to: target, start: now, seconds },
    };
    ctx.data_mut(|d| d.insert_temp(key, tween));
    if tween.done(now) {
        return tween.to;
    }
    ctx.request_repaint();
    tween.at(now)
}

/// Put the value for `id` at `value` with no movement (a finger holds it there).
pub fn jump(ctx: &egui::Context, id: egui::Id, value: f32) {
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(tween_id(id), Tween { from: value, to: value, start: now, seconds: QUICK }));
}

/// Mix two numbers by how far along a movement is.
pub fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// How far a finger must move away from the zero mark, after a tick, before the next crossing can tick.
pub const CLEAR: f32 = 8.0;

/// Which side of the zero mark a dragged thumb is on, so a tick comes once for each time it passes the mark, and not for a finger
/// that trembles around it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Crossing {
    side: i8,
    quiet: bool,
}

impl Crossing {
    /// The finger is `dx` points to the right of the mark (left when negative). True: it has just passed the mark, tick now.
    pub fn moved(&mut self, dx: f32) -> bool {
        let side = if dx > 0.0 { 1 } else if dx < 0.0 { -1 } else { 0 };
        if side == 0 {
            return false;
        }
        let flipped = self.side != 0 && side != self.side;
        self.side = side;
        if self.quiet {
            if dx.abs() >= CLEAR {
                self.quiet = false;
            }
            return false;
        }
        if flipped {
            self.quiet = true;
        }
        flipped
    }
}

fn ticks_id() -> egui::Id {
    egui::Id::NULL.with("motion-ticks")
}

/// A tick of vibration for the phone, and a count of them in this window for the tests.
pub fn tick(ctx: &egui::Context) {
    ctx.data_mut(|d| *d.get_temp_mut_or_insert_with::<u32>(ticks_id(), || 0) += 1);
    crate::app::phone_touch::tick();
}

/// How many ticks this window has asked for.
#[cfg(test)]
pub fn ticks(ctx: &egui::Context) -> u32 {
    ctx.data(|d| d.get_temp::<u32>(ticks_id())).unwrap_or(0)
}

/// For the tests of the controls: one frame at a made-up time.
#[cfg(test)]
pub(super) mod clock {
    use eframe::egui;

    /// Draw one frame at `time` seconds with `events`; true when the window asked for another frame straight away.
    pub fn step(ctx: &egui::Context, time: f64, screen: egui::Vec2, events: Vec<egui::Event>, add: &mut dyn FnMut(&mut egui::Ui)) -> bool {
        let input = egui::RawInput { time: Some(time), screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, screen)), events, ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| add(ui));
        out.textures_delta.clear();
        out.viewport_output.values().any(|v| v.repaint_delay < std::time::Duration::from_secs(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One frame at `time` seconds: the value painted for `id` going to `target`, and whether the window asked for another frame.
    fn frame(ctx: &egui::Context, time: f64, target: f32) -> (f32, bool) {
        let mut shown = 0.0;
        let again = clock::step(ctx, time, egui::vec2(100.0, 100.0), vec![], &mut |ui| shown = glide(ui.ctx(), egui::Id::NULL.with("x"), target, QUICK));
        (shown, again)
    }

    fn moving_window() -> egui::Context {
        let ctx = egui::Context::default();
        // a new window asks for a frame or two while it sets itself up
        for n in 0..3 {
            clock::step(&ctx, -3.0 + n as f64, egui::vec2(100.0, 100.0), vec![], &mut |_| {});
        }
        set_on(&ctx, true);
        ctx
    }

    #[test]
    fn ease_starts_at_zero_ends_at_one_and_never_passes_it() {
        assert_eq!(ease(0.0), 0.0);
        assert_eq!(ease(1.0), 1.0);
        assert_eq!(ease(-3.0), 0.0);
        assert_eq!(ease(7.0), 1.0);
        let mut last = 0.0;
        for n in 0..=100 {
            let v = ease(n as f32 / 100.0);
            assert!(v >= last && v <= 1.0, "{n}: {v} after {last}");
            last = v;
        }
        assert!(ease(0.5) > 0.5, "it is quick at first and soft at the end");
    }

    #[test]
    fn no_movement_lasts_longer_than_a_quarter_of_a_second() {
        let lengths = [BRIEF, QUICK, LONGEST];
        assert!(lengths.windows(2).all(|w| w[0] <= w[1]) && lengths.iter().all(|l| *l <= 0.25));
        let ctx = moving_window();
        let run = |time: f64, target: f32| {
            let mut v = 0.0;
            clock::step(&ctx, time, egui::vec2(100.0, 100.0), vec![], &mut |ui| v = glide(ui.ctx(), egui::Id::NULL.with("long"), target, 1.0));
            v
        };
        run(2.0, 0.0);
        run(3.0, 1.0);
        // asked for a second, it still ends within a quarter
        assert_eq!(run(3.0 + LONGEST as f64 + 0.001, 1.0), 1.0);
    }

    #[test]
    fn a_value_glides_to_a_new_target_and_arrives_on_time() {
        let ctx = moving_window();
        assert_eq!(frame(&ctx, 0.0, 0.0), (0.0, false), "the first time it is where it is told");
        let (start, asked) = frame(&ctx, 1.0, 10.0);
        assert_eq!(start, 0.0);
        assert!(asked);
        let (half, asked) = frame(&ctx, 1.0 + QUICK as f64 / 2.0, 10.0);
        assert!(half > 5.0 && half < 10.0 && asked, "{half}");
        let (end, asked) = frame(&ctx, 1.0 + QUICK as f64 + 0.001, 10.0);
        assert_eq!(end, 10.0, "arrived on time");
        // egui itself draws one more frame after a frame that asked for one; after that the window asks for nothing
        let _ = asked;
        assert_eq!(frame(&ctx, 1.5, 10.0), (10.0, false), "and then the window asks for nothing more");
    }

    #[test]
    fn a_still_value_asks_for_no_frame() {
        let ctx = moving_window();
        frame(&ctx, 0.0, 3.0);
        for n in 1..5 {
            assert_eq!(frame(&ctx, n as f64, 3.0), (3.0, false));
        }
    }

    #[test]
    fn with_motion_off_a_value_is_at_its_target_at_once() {
        let ctx = moving_window();
        set_on(&ctx, false);
        assert!(!on(&ctx), "a window that was never told does not move");
        frame(&ctx, 0.0, 0.0);
        assert_eq!(frame(&ctx, 0.5, 10.0), (10.0, false));
        set_on(&ctx, true);
        assert_eq!(frame(&ctx, 1.0, 20.0).0, 10.0, "on again: it moves from where it was");
        set_on(&ctx, false);
        assert_eq!(frame(&ctx, 1.01, 30.0).0, 30.0, "off in the middle of a movement: at once");
        assert!(!frame(&ctx, 1.02, 30.0).1);
    }

    #[test]
    fn a_new_target_in_the_middle_starts_from_where_the_value_is_painted() {
        let ctx = moving_window();
        frame(&ctx, 0.0, 0.0);
        frame(&ctx, 1.0, 10.0);
        let (mid, _) = frame(&ctx, 1.075, 10.0);
        let (back, asked) = frame(&ctx, 1.075, 0.0);
        assert_eq!(back, mid, "no jump when it is turned round");
        assert!(asked);
    }

    #[test]
    fn jump_puts_the_value_there_with_no_movement() {
        let ctx = moving_window();
        frame(&ctx, 0.0, 0.0);
        clock::step(&ctx, 1.0, egui::vec2(100.0, 100.0), vec![], &mut |ui| jump(ui.ctx(), egui::Id::NULL.with("x"), 4.0));
        assert_eq!(frame(&ctx, 1.0, 4.0), (4.0, false));
    }

    #[test]
    fn a_thumb_ticks_once_for_each_time_it_passes_the_mark() {
        let mut c = Crossing::default();
        let mut ticks = 0;
        // from the left, over the mark, away to the right, and back
        for dx in [-40.0, -20.0, -5.0, 5.0, 20.0, 40.0, 20.0, 5.0, -5.0, -20.0] {
            ticks += c.moved(dx) as u32;
        }
        assert_eq!(ticks, 2);
    }

    #[test]
    fn a_trembling_finger_at_the_mark_ticks_once() {
        let mut c = Crossing::default();
        let mut ticks = 0;
        for dx in [-30.0, -2.0, 2.0, -1.0, 3.0, -3.0, 1.0, -2.0, 2.0, -4.0, 4.0] {
            ticks += c.moved(dx) as u32;
        }
        assert_eq!(ticks, 1);
        // once it has gone clear of the mark, the next time over it ticks again
        assert!(!c.moved(20.0));
        assert!(c.moved(-1.0));
    }

    #[test]
    fn a_drag_that_starts_at_the_mark_or_never_crosses_does_not_tick() {
        let mut c = Crossing::default();
        assert!(![0.0, 0.0, 10.0, 30.0, 12.0, 1.0, 0.0, 5.0].into_iter().any(|dx| c.moved(dx)));
        // a finger that jumps over the mark in one frame still ticks
        let mut c = Crossing::default();
        c.moved(-50.0);
        assert!(c.moved(50.0));
    }
}
