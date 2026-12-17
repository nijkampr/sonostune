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
/// so the picture is the same every time. A window on a computer never moves, however narrow it is: it gets the phone's layout but not
/// its movement.
pub fn follow(ctx: &egui::Context) {
    #[cfg(test)]
    if ctx.data(|d| d.get_temp::<bool>(pretend_id())).unwrap_or(false) {
        return follow_for(ctx, true);
    }
    follow_for(ctx, cfg!(target_os = "android"));
}

#[cfg(test)]
fn pretend_id() -> egui::Id {
    egui::Id::NULL.with("motion-pretend-phone")
}

/// This window is a phone's, for a test that draws the whole program on a computer and looks at its movement.
#[cfg(test)]
pub fn pretend_phone(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(pretend_id(), true));
}

fn follow_for(ctx: &egui::Context, on_a_phone: bool) {
    static PICTURE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let picture = *PICTURE.get_or_init(|| std::env::var_os("SONOSTUNE_SHOT").is_some());
    set_on(ctx, on_a_phone && super::phone::animations_on() && !picture);
}

/// A value on its way: where it was when the movement began, where it goes, and when that started. `frame` is the last frame the control was
/// drawn in and `scene` the generation it was made in (see [everything_at_its_end]).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Tween {
    from: f32,
    to: f32,
    start: f64,
    seconds: f32,
    frame: u64,
    scene: u32,
    /// Two controls used this id in one frame with different targets: it never moves (see [glide]).
    clash: bool,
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

fn scene_id() -> egui::Id {
    egui::Id::NULL.with("motion-scene")
}

/// The generation of what is on the screen. Every control remembers the one it was made in, and a control from an older one has no past.
pub fn scene(ctx: &egui::Context) -> u32 {
    ctx.data(|d| d.get_temp::<u32>(scene_id())).unwrap_or(0)
}

/// Put every control at its end, with no movement: what is shown now is a new thing and not a change of the old (another room or another
/// speaker, where a slider of the same name has another value). Call it where that happens, once; no control needs to know.
pub fn everything_at_its_end(ctx: &egui::Context) {
    let next = scene(ctx).wrapping_add(1);
    ctx.data_mut(|d| d.insert_temp(scene_id(), next));
}

/// The value to paint for `id` now, on its way to `target`. A new target starts a movement from where the value is painted at that
/// moment (so a tap in the middle of a movement turns it round without a jump). It is at its target, with no movement and no frame asked
/// for, when: this is the first time; motion is off (also when it is switched off in the middle of a movement); the control was not drawn in
/// the last frame (a page that comes back shows what is true now); or [everything_at_its_end] was called since. It asks for the next frame
/// only while the value moves. Two calls for one id in one frame with different targets (two controls that share an id) settle: the id is
/// at its target and never moves, so the window does not redraw for ever.
pub fn glide(ctx: &egui::Context, id: egui::Id, target: f32, seconds: f32) -> f32 {
    let key = tween_id(id);
    if !on(ctx) {
        ctx.data_mut(|d| d.remove::<Tween>(key));
        return target;
    }
    let now = ctx.input(|i| i.time);
    let (frame, scene) = (ctx.cumulative_frame_nr(), scene(ctx));
    let seconds = seconds.clamp(0.01, LONGEST);
    let rest = Tween { from: target, to: target, start: now, seconds, frame, scene, clash: false };
    let tween = match ctx.data(|d| d.get_temp::<Tween>(key)) {
        Some(t) if t.scene != scene || t.frame + 1 < frame => rest,
        Some(t) if t.clash => Tween { from: target, to: target, frame, ..t },
        Some(t) if t.frame == frame && t.to != target => Tween { clash: true, ..rest },
        Some(t) if t.to == target => Tween { frame, ..t },
        Some(t) => Tween { from: t.at(now), to: target, start: now, ..rest },
        None => rest,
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
    let (frame, scene) = (ctx.cumulative_frame_nr(), scene(ctx));
    ctx.data_mut(|d| d.insert_temp(tween_id(id), Tween { from: value, to: value, start: now, seconds: QUICK, frame, scene, clash: false }));
}

/// Start a movement for `id` at `from` towards `to`, whatever it was doing, and give the value to paint now. For something that begins on
/// purpose (a new screen, a new cover), where [glide] with the same `to` carries it on, in this frame and the next ones. With motion off it
/// is at `to` at once.
pub fn start(ctx: &egui::Context, id: egui::Id, from: f32, to: f32, seconds: f32) -> f32 {
    if !on(ctx) {
        ctx.data_mut(|d| d.remove::<Tween>(tween_id(id)));
        return to;
    }
    let now = ctx.input(|i| i.time);
    let (frame, scene) = (ctx.cumulative_frame_nr(), scene(ctx));
    ctx.data_mut(|d| d.insert_temp(tween_id(id), Tween { from, to, start: now, seconds: seconds.clamp(0.01, LONGEST), frame, scene, clash: false }));
    ctx.request_repaint();
    from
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
    fn only_a_phone_moves_a_narrow_window_on_a_computer_stands_still() {
        let ctx = egui::Context::default();
        assert!(crate::ui::gui::phone::animations_on(), "the phone's setting is on unless the phone says otherwise");
        follow_for(&ctx, false);
        assert!(!on(&ctx), "a computer's window, narrow or not");
        follow_for(&ctx, true);
        assert!(on(&ctx) || std::env::var_os("SONOSTUNE_SHOT").is_some(), "a phone with animations on");
        follow_for(&ctx, false);
        assert!(!on(&ctx), "and it is switched off again when the window is not a phone's");
        // this build is not a phone's
        follow(&ctx);
        assert_eq!(on(&ctx), cfg!(target_os = "android") && std::env::var_os("SONOSTUNE_SHOT").is_none());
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
        assert_eq!(frame(&ctx, 1.0, 20.0), (20.0, false), "on again: a value that was not moving has nothing to move from");
        assert!(frame(&ctx, 2.0, 30.0).1, "and the next change moves");
        set_on(&ctx, false);
        assert_eq!(frame(&ctx, 2.01, 40.0).0, 40.0, "off in the middle of a movement: at once");
        assert!(!frame(&ctx, 2.02, 40.0).1);
    }

    #[test]
    fn switched_off_in_the_middle_of_a_movement_the_value_is_at_its_target_even_when_the_target_stays() {
        let ctx = moving_window();
        frame(&ctx, 0.0, 0.0);
        let (first, asked) = frame(&ctx, 1.0, 10.0);
        assert!(first < 10.0 && asked);
        set_on(&ctx, false);
        let (now, _) = frame(&ctx, 1.05, 10.0);
        assert_eq!(now, 10.0, "the movement does not go on");
        let (still, _) = frame(&ctx, 1.06, 10.0);
        assert_eq!(still, 10.0);
        frame(&ctx, 1.07, 10.0);
        assert!(!frame(&ctx, 1.08, 10.0).1, "and nothing asks for a frame");
        // on again, the old movement does not come back
        set_on(&ctx, true);
        assert_eq!(frame(&ctx, 1.09, 10.0), (10.0, false));
    }

    #[test]
    fn a_movement_with_no_time_given_still_moves_and_one_with_a_lot_of_time_is_cut_short() {
        let ctx = moving_window();
        let run = |time: f64, target: f32, seconds: f32| {
            let mut v = 0.0;
            clock::step(&ctx, time, egui::vec2(100.0, 100.0), vec![], &mut |ui| v = glide(ui.ctx(), egui::Id::NULL.with("t"), target, seconds));
            v
        };
        run(1.0, 0.0, 0.0);
        assert_eq!(run(2.0, 10.0, 0.0), 0.0, "zero seconds is not a jump: it starts where it was");
        assert_eq!(run(2.0 + LONGEST as f64 + 0.01, 10.0, 0.0), 10.0);
        run(3.0, 10.0, 99.0);
        assert_eq!(run(4.0, 5.0, 99.0), 10.0, "it starts where it was");
        assert_eq!(run(4.0 + LONGEST as f64 + 0.01, 5.0, 99.0), 5.0, "a long time is cut to the longest");
    }

    #[test]
    fn two_controls_with_one_id_and_different_targets_settle_and_ask_for_no_frames() {
        let ctx = moving_window();
        let id = egui::Id::NULL.with("shared");
        let both = |ctx: &egui::Context, time: f64| {
            let mut got = (0.0, 0.0);
            let again = clock::step(ctx, time, egui::vec2(100.0, 100.0), vec![], &mut |ui| {
                got = (glide(ui.ctx(), id, 3.0, QUICK), glide(ui.ctx(), id, 9.0, QUICK));
            });
            (got, again)
        };
        both(&ctx, 0.0);
        let mut last = ((0.0, 0.0), true);
        for n in 1..8 {
            last = both(&ctx, n as f64 * 0.016);
        }
        assert!(!last.1, "no frame is asked for, however many frames come");
        assert_eq!(last.0, (3.0, 9.0), "each is at its own target");
    }

    #[test]
    fn a_movement_started_on_purpose_is_carried_on_by_glide_in_the_same_frame_and_the_next_ones() {
        let ctx = moving_window();
        let id = egui::Id::NULL.with("started");
        let run = |ctx: &egui::Context, time: f64, begin: bool| {
            let mut got = 0.0;
            let again = clock::step(ctx, time, egui::vec2(100.0, 100.0), vec![], &mut |ui| {
                glide(ui.ctx(), id, 1.0, QUICK);
                if begin {
                    start(ui.ctx(), id, 0.0, 1.0, QUICK);
                }
                got = glide(ui.ctx(), id, 1.0, QUICK);
            });
            (got, again)
        };
        assert_eq!(run(&ctx, 0.0, false), (1.0, false));
        assert_eq!(run(&ctx, 1.0, true), (0.0, true), "it begins at the start and asks for the next frame");
        let (half, again) = run(&ctx, 1.0 + QUICK as f64 / 2.0, false);
        assert!(half > 0.0 && half < 1.0 && again, "{half}");
        assert_eq!(run(&ctx, 1.0 + QUICK as f64 + 0.01, false).0, 1.0, "it ends");
        // egui itself draws one frame more after the last one that was asked for
        assert_eq!(run(&ctx, 1.0 + QUICK as f64 + 0.03, false), (1.0, false), "and asks for nothing more");
        set_on(&ctx, false);
        assert_eq!(run(&ctx, 2.0, true), (1.0, false), "with motion off it is at its end at once");
    }

    #[test]
    fn a_value_that_was_not_drawn_in_the_last_frame_is_at_its_target_when_it_comes_back() {
        let ctx = moving_window();
        frame(&ctx, 0.0, 0.0);
        // the page is away for a frame
        clock::step(&ctx, 1.0, egui::vec2(100.0, 100.0), vec![], &mut |_| {});
        let (back, asked) = frame(&ctx, 1.01, 10.0);
        assert_eq!((back, asked), (10.0, false), "it is just there");
        // drawn every frame, it moves
        assert!(frame(&ctx, 2.0, 20.0).1);
    }

    #[test]
    fn when_everything_is_put_at_its_end_a_control_is_at_its_target_at_once_with_the_same_or_another_target() {
        let ctx = moving_window();
        frame(&ctx, 0.0, 0.0);
        let (mid, asked) = frame(&ctx, 1.0, 10.0);
        assert!(mid < 10.0 && asked);
        let before = scene(&ctx);
        everything_at_its_end(&ctx);
        assert_ne!(scene(&ctx), before);
        assert_eq!(frame(&ctx, 1.01, 10.0).0, 10.0, "the same target: there");
        assert!(!frame(&ctx, 1.02, 10.0).1, "and no frame is asked for (egui draws one more after the frame that asked)");
        frame(&ctx, 2.0, 15.0);
        everything_at_its_end(&ctx);
        assert_eq!(frame(&ctx, 2.01, 99.0).0, 99.0, "another value, another room: there as well");
        assert!(!frame(&ctx, 2.02, 99.0).1);
        assert!(frame(&ctx, 3.0, 50.0).1, "and from then on it moves again");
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
