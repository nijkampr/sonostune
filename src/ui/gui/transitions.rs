//! The phone's small movements between and inside its screens: a screen that slides in a little while it fades in, the small player that
//! rises into place, the full player that grows out of it, a cover that fades into the next one, and play that turns into pause.
//! Built on `motion.rs` (time is egui's input time, so a test drives it with a made-up clock).
//!
//! What every one of these keeps to, on top of the rules in `motion.rs`:
//! - Only the paint moves. The screen that arrives is drawn at its final places in its first frame, so a tap in the middle of a movement
//!   hits what it shows at once. The screen that leaves is not drawn at all (it does no work, sends nothing, and a screen reader never
//!   hears it): what the person sees is the new screen coming in.
//! - A change in the middle of a movement goes on from where the paint is, so nothing jumps.
//! - With the phone's animations off everything is at its end in the same frame, also when they are switched off in the middle.

use eframe::egui;
use egui::emath::TSTransform;
use egui::layers::ShapeIdx;
use egui::{Color32, Context, Id, LayerId, Pos2, Rect, Shape, Stroke, Vec2};

use super::motion;
use super::phone::{Screen, Tab};

/// How far a screen slides in, in points: a small distance, not the width of the window.
pub const SLIDE: f32 = 24.0;
/// How much of a screen shows in its first frame: a screen that starts as the ground alone would be a blank frame.
pub const START_ALPHA: f32 = 0.3;
/// The full player starts this much smaller than it ends, and grows out of the small player.
pub const GROW_FROM: f32 = 0.92;
/// The small player's words and buttons rise this far into place, in points.
pub const RISE: f32 = 10.0;

/// How deep a screen is: the places of the bar are 0, a page opened from one of them 1, a page inside such a page 2.
pub fn depth(screen: Screen) -> u8 {
    match screen {
        Screen::Playing | Screen::Sound | Screen::Sleep | Screen::More => 0,
        Screen::Seats | Screen::Blind => 2,
        _ => 1,
    }
}

/// Does `new` come in from the right (true) or from the left, after `old`? Between the places of the bar it follows the order of the bar;
/// inside one place a deeper page comes from the right and a way back from the left.
pub fn from_right(old: Screen, new: Screen) -> bool {
    let place = |s: Screen| Tab::ALL.iter().position(|t| *t == s.tab()).unwrap_or(0);
    if old.tab() != new.tab() {
        place(old) < place(new)
    } else {
        depth(old) <= depth(new)
    }
}

/// How the screen is painted now: moved sideways, faded, and scaled about the bottom of the page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Points to the right of the screen's place (the left when negative).
    pub x: f32,
    /// 0 is the ground only, 1 the screen whole.
    pub alpha: f32,
    pub scale: f32,
    /// How far the movement is, 0 to 1. 1 is at rest.
    pub progress: f32,
    /// The small player is on its way in (the full player was just left), so its words rise into place.
    pub rising: bool,
}

impl Look {
    pub const REST: Look = Look { x: 0.0, alpha: 1.0, scale: 1.0, progress: 1.0, rising: false };

    pub fn at_rest(&self) -> bool {
        self.progress >= 1.0
    }
}

/// Where a movement began and what it is: the screen it ends on, and where the paint was when it started.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stage {
    screen: Screen,
    x0: f32,
    a0: f32,
    s0: f32,
    rising: bool,
}

impl Stage {
    fn at(&self, p: f32) -> Look {
        Look { x: motion::mix(self.x0, 0.0, p), alpha: motion::mix(self.a0, 1.0, p), scale: motion::mix(self.s0, 1.0, p), progress: p, rising: self.rising && p < 1.0 }
    }
}

fn stage_id() -> Id {
    Id::NULL.with("screen-stage")
}

fn progress_id() -> Id {
    Id::NULL.with("screen-progress")
}

fn grow_id() -> Id {
    Id::NULL.with("screen-grow")
}

/// The small player was tapped: the screen that opens next is the full player growing out of it, not a slide.
pub fn opened_from_mini(ctx: &Context) {
    let frame = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| d.insert_temp(grow_id(), frame));
}

/// A new room: the first screen of it is just there.
pub fn forget(ctx: &Context) {
    ctx.data_mut(|d| d.remove::<Stage>(stage_id()));
}

/// Once or twice a frame, before the screen is drawn: how the screen shown now is painted. A change of screen since the last call starts
/// a movement; asks for the next frame only while it goes on.
pub fn step(ctx: &Context, screen: Screen) -> Look {
    let mut p = motion::glide(ctx, progress_id(), 1.0, motion::QUICK);
    let Some(mut stage) = ctx.data(|d| d.get_temp::<Stage>(stage_id())) else {
        ctx.data_mut(|d| d.insert_temp(stage_id(), Stage { screen, x0: 0.0, a0: 1.0, s0: 1.0, rising: false }));
        return Look::REST;
    };
    if stage.screen != screen {
        let grow = tapped_on_mini(ctx, true) && screen == Screen::Playing;
        let before = stage.at(p);
        let moving = !before.at_rest();
        // a change in the middle of a movement goes on from where the paint is
        let sideways = if grow { 0.0 } else if from_right(stage.screen, screen) { SLIDE } else { -SLIDE };
        stage = Stage {
            screen,
            x0: if moving { before.x } else { sideways },
            a0: if moving { before.alpha } else { START_ALPHA },
            s0: if grow { GROW_FROM } else if moving { before.scale } else { 1.0 },
            rising: stage.screen == Screen::Playing && screen != Screen::Playing,
        };
        ctx.data_mut(|d| d.insert_temp(stage_id(), stage));
        p = motion::start(ctx, progress_id(), 0.0, 1.0, motion::QUICK);
    }
    // a tap on the small player that changed no screen leaves nothing behind for a later change
    if stage.screen == screen {
        tapped_on_mini(ctx, false);
    }
    stage.at(p)
}

/// Was the small player tapped in this frame or the one before (the screen it opens is drawn in one of them)? An older tap is let go, so it
/// cannot turn a later slide into a grow. `take` uses the tap up.
fn tapped_on_mini(ctx: &Context, take: bool) -> bool {
    let frame = ctx.cumulative_frame_nr();
    let Some(at) = ctx.data(|d| d.get_temp::<u64>(grow_id())) else { return false };
    let fresh = frame <= at + 1;
    if take || !fresh {
        ctx.data_mut(|d| d.remove_temp::<u64>(grow_id()));
    }
    fresh
}

/// Where the next shape painted into `layer` will go: the start of what [paint_page] and [paint_rise] move.
pub fn mark(ctx: &Context, layer: LayerId) -> ShapeIdx {
    ctx.graphics_mut(|g| g.entry(layer).next_idx())
}

/// Move and fade everything painted into `layer` since `from`, inside `area`. Only what is painted moves: what can be pressed stays where
/// the screen put it.
pub fn paint_page(ctx: &Context, layer: LayerId, from: ShapeIdx, area: Rect, ground: Color32, look: Look) {
    if look.at_rest() {
        return;
    }
    let anchor = area.center_bottom().to_vec2();
    let transform = TSTransform::new(anchor * (1.0 - look.scale) + Vec2::new(look.x, 0.0), look.scale);
    ctx.graphics_mut(|g| {
        let list = g.entry(layer);
        let end = list.next_idx();
        list.transform_range(from, end, transform);
        // the fade: the ground over the screen, less and less of it
        let cover = Rect::from_min_max(area.min + Vec2::splat(-1.0), area.max + Vec2::splat(1.0));
        list.add(area, Shape::rect_filled(cover, 0, ground.gamma_multiply((1.0 - look.alpha).clamp(0.0, 1.0))));
    });
}

fn content_id() -> Id {
    Id::NULL.with("mini-content")
}

/// The small player says where its words and buttons start in `layer`, after its ground and its line: those stay where they are, and
/// [paint_rise] moves what comes after them.
pub fn content_starts(ctx: &Context, layer: LayerId) {
    let at = mark(ctx, layer);
    ctx.data_mut(|d| d.insert_temp(content_id(), at.0));
}

/// The small player's words and buttons rise into place while the full player is left, and fade in. The ground and the line stay, and what
/// rises is cut to the small player, so nothing of it lies over the bar below it.
pub fn paint_rise(ctx: &Context, layer: LayerId, area: Rect, ground: Color32, look: Look) {
    if !look.rising {
        return;
    }
    let Some(from) = ctx.data(|d| d.get_temp::<usize>(content_id())) else { return };
    let up = RISE * (1.0 - look.progress);
    ctx.graphics_mut(|g| {
        let list = g.entry(layer);
        let end = list.next_idx();
        list.transform_range(ShapeIdx(from), end, TSTransform::from_translation(Vec2::new(0.0, up)));
        for i in from..end.0 {
            list.mutate_shape(ShapeIdx(i), |c| c.clip_rect = c.clip_rect.intersect(area));
        }
        // the fade, below the line at the top of the small player
        let below = Rect::from_min_max(area.min + Vec2::new(0.0, 1.0), area.max);
        list.add(area, Shape::rect_filled(below, 0, ground.gamma_multiply((1.0 - look.progress).clamp(0.0, 1.0))));
    });
}

// ---- play and pause --------------------------------------------------------------------------------------------------------------------

/// How far play has turned into pause, 0 (the triangle) to 1 (the two bars). A new state moves it from where it is.
pub fn play_pause(ctx: &Context, id: Id, pause: bool) -> f32 {
    motion::glide(ctx, id, if pause { 1.0 } else { 0.0 }, motion::BRIEF.max(0.12))
}

/// The size of the mark, from the centre of the button: the triangle runs from `x0` to `x1` and is `2 * high` tall; the two bars are `bar` wide,
/// `2 * bar_high` tall, and their centres `apart` from the middle.
#[derive(Clone, Copy, Debug)]
pub struct Mark {
    pub x0: f32,
    pub x1: f32,
    pub high: f32,
    pub apart: f32,
    pub bar: f32,
    pub bar_high: f32,
}

/// The mark of the big button on Playing.
pub const PLAYER_MARK: Mark = Mark { x0: -7.0, x1: 10.0, high: 11.0, apart: 5.0, bar: 5.0, bar_high: 10.0 };
/// The mark of the small player's button.
pub const MINI_MARK: Mark = Mark { x0: -5.0, x1: 8.0, high: 9.0, apart: 5.0, bar: 4.0, bar_high: 8.0 };

impl Mark {
    /// The two pieces of the mark at `t` (0 play, 1 pause), each as top left, bottom left, bottom right and top right. The triangle is cut in two
    /// at its middle, the pieces turn into the two bars.
    pub fn pieces(&self, c: Pos2, t: f32) -> [[Pos2; 4]; 2] {
        let xm = (self.x0 + self.x1) / 2.0;
        let play = [
            [(self.x0, -self.high), (self.x0, self.high), (xm, self.high / 2.0), (xm, -self.high / 2.0)],
            [(xm, -self.high / 2.0), (xm, self.high / 2.0), (self.x1, 0.0), (self.x1, 0.0)],
        ];
        let (l, r) = (-self.apart, self.apart);
        let h = self.bar / 2.0;
        let pause = [
            [(l - h, -self.bar_high), (l - h, self.bar_high), (l + h, self.bar_high), (l + h, -self.bar_high)],
            [(r - h, -self.bar_high), (r - h, self.bar_high), (r + h, self.bar_high), (r + h, -self.bar_high)],
        ];
        let mut out = [[Pos2::ZERO; 4]; 2];
        for piece in 0..2 {
            for corner in 0..4 {
                let (a, b) = (play[piece][corner], pause[piece][corner]);
                out[piece][corner] = Pos2::new(c.x + motion::mix(a.0, b.0, t), c.y + motion::mix(a.1, b.1, t));
            }
        }
        out
    }

    /// Paint it. At its two ends it is the plain triangle or the plain bars, as before; in between the pieces turn into each other.
    pub fn paint(&self, painter: &egui::Painter, c: Pos2, t: f32, ink: Color32) {
        if t <= 0.0 {
            painter.add(Shape::convex_polygon(vec![Pos2::new(c.x + self.x0, c.y - self.high), Pos2::new(c.x + self.x0, c.y + self.high), Pos2::new(c.x + self.x1, c.y)], ink, Stroke::NONE));
        } else if t >= 1.0 {
            for dx in [-self.apart, self.apart] {
                painter.rect_filled(Rect::from_center_size(Pos2::new(c.x + dx, c.y), Vec2::new(self.bar, self.bar_high * 2.0)), 0, ink);
            }
        } else {
            for piece in self.pieces(c, t) {
                painter.add(Shape::convex_polygon(piece.to_vec(), ink, Stroke::NONE));
            }
        }
    }
}

// ---- the bars of the mark ---------------------------------------------------------------------------------------------------------------

/// How much the bars of the mark move, 0 (standing still, as the app icon) to 1 (moving). They sink to 0 when the music pauses, and rise when
/// it plays.
pub fn bars_alive(ctx: &Context, id: Id, moving: bool) -> f32 {
    motion::glide(ctx, id, if moving { 1.0 } else { 0.0 }, motion::QUICK)
}

// ---- the cover --------------------------------------------------------------------------------------------------------------------------

fn under_id() -> Id {
    Id::NULL.with("cover-under")
}

/// The picture of the track before, and how far the new one has faded in over it (0 to 1), while a cover changes. Said once a frame by the
/// strip, read by everything that draws the cover.
pub fn set_cover_under(ctx: &Context, under: Option<(egui::TextureId, f32)>) {
    ctx.data_mut(|d| match under {
        Some(u) => {
            d.insert_temp(under_id(), u);
        }
        None => {
            d.remove::<(egui::TextureId, f32)>(under_id());
        }
    });
}

pub(super) fn cover_under(ctx: &Context) -> Option<(egui::TextureId, f32)> {
    ctx.data(|d| d.get_temp::<(egui::TextureId, f32)>(under_id()))
}

/// Paint the cover `id` in `rect`: the new picture over the one before while it fades in.
pub fn paint_cover(ui: &egui::Ui, rect: Rect, id: egui::TextureId, radius: u8) {
    if let Some((was, fade)) = cover_under(ui.ctx()).filter(|(was, _)| *was != id) {
        egui::Image::new((was, rect.size())).corner_radius(radius).paint_at(ui, rect);
        egui::Image::new((id, rect.size())).corner_radius(radius).tint(Color32::WHITE.gamma_multiply(fade.clamp(0.0, 1.0))).paint_at(ui, rect);
    } else {
        egui::Image::new((id, rect.size())).corner_radius(radius).paint_at(ui, rect);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::gui::phone::Screen as S;

    const SIZE: Vec2 = Vec2::new(360.0, 600.0);

    fn window() -> Context {
        let ctx = Context::default();
        // a new window asks for a frame or two while it sets itself up
        for n in 0..3 {
            motion::clock::step(&ctx, -4.0 + n as f64, SIZE, vec![], &mut |_| {});
        }
        motion::set_on(&ctx, true);
        ctx
    }

    fn area() -> Rect {
        Rect::from_min_size(Pos2::ZERO, Vec2::new(360.0, 500.0))
    }

    const BOX: Rect = Rect::from_min_max(Pos2::new(40.0, 100.0), Pos2::new(140.0, 160.0));

    /// One frame of a screen that is a single box with something to press in it.
    struct Shown {
        look: Look,
        painted: Rect,
        faded: f32,
        pressed: bool,
        asked: bool,
    }

    fn frame(ctx: &Context, time: f64, screen: S, events: Vec<egui::Event>) -> Shown {
        let mut look = Look::REST;
        let mut pressed = false;
        let input = egui::RawInput { time: Some(time), screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)), events, ..Default::default() };
        let out = ctx.run_ui(input, |ui| {
            look = step(ui.ctx(), screen);
            let from = mark(ui.ctx(), ui.layer_id());
            let r = ui.interact(BOX, Id::NULL.with("the box").with(screen as u8), egui::Sense::click());
            ui.painter().rect_filled(BOX, 0, Color32::WHITE);
            pressed = r.clicked();
            paint_page(ui.ctx(), ui.layer_id(), from, area(), Color32::BLACK, look);
        });
        let rects: Vec<(Rect, Color32)> = out.shapes.iter().filter_map(|c| if let Shape::Rect(r) = &c.shape { Some((r.rect, r.fill)) } else { None }).collect();
        let painted = rects.iter().find(|(_, c)| *c == Color32::WHITE).map(|(r, _)| *r).expect("the box was painted");
        // the fade is the black rectangle over it: its alpha
        let faded = rects.iter().find(|(r, c)| r.contains_rect(area()) && c.r() == 0 && *c != Color32::WHITE).map_or(0.0, |(_, c)| c.a() as f32 / 255.0);
        let asked = out.viewport_output.values().any(|v| v.repaint_delay < std::time::Duration::from_secs(1));
        Shown { look, painted, faded, pressed, asked }
    }

    fn pointer(at: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }
    }

    /// A window that has shown `screen` for a while.
    fn settled(screen: S) -> Context {
        let ctx = window();
        for t in [0.0, 0.5, 1.0] {
            frame(&ctx, t, screen, vec![]);
        }
        ctx
    }

    #[test]
    fn a_page_opened_goes_deeper_from_the_right_and_back_comes_from_the_left_and_the_bar_goes_in_its_own_order() {
        assert!(from_right(S::More, S::Alarms), "deeper");
        assert!(!from_right(S::Alarms, S::More), "back");
        assert!(from_right(S::Measure, S::Seats));
        assert!(!from_right(S::Seats, S::Measure));
        assert!(from_right(S::Playing, S::Sound) && from_right(S::Sound, S::Sleep) && from_right(S::Sleep, S::More));
        assert!(!from_right(S::More, S::Sleep) && !from_right(S::Sleep, S::Sound) && !from_right(S::Sound, S::Playing));
        // a page under More, opened from Playing by the room's name, is on the right of Playing, and its way back leads left again
        assert!(from_right(S::Playing, S::Rooms) && !from_right(S::Rooms, S::Playing));
        // the queue is a page on top of Playing
        assert!(from_right(S::Playing, S::Queue) && !from_right(S::Queue, S::Playing));
        // the bar is the way out of a page: from a page under More to Sound goes left, to Playing left
        assert!(!from_right(S::Alarms, S::Sound) && from_right(S::Queue, S::Sound));
        for a in [S::Playing, S::Sound, S::Sleep, S::More, S::Queue, S::Rooms, S::Seats] {
            for b in [S::Playing, S::Sound, S::Sleep, S::More, S::Queue, S::Rooms, S::Seats] {
                if a != b && a.tab() != b.tab() {
                    assert_ne!(from_right(a, b), from_right(b, a), "{a:?} {b:?}: the way there and the way back are the two directions");
                }
            }
        }
    }

    #[test]
    fn the_first_screen_of_a_room_is_just_there() {
        let ctx = window();
        let f = frame(&ctx, 0.0, S::Playing, vec![]);
        assert_eq!(f.look, Look::REST);
        assert_eq!(f.painted, BOX);
        // a new room starts again with nothing moving
        frame(&ctx, 1.0, S::Playing, vec![]);
        forget(&ctx);
        let f = frame(&ctx, 1.1, S::Alarms, vec![]);
        assert_eq!((f.look, f.painted), (Look::REST, BOX));
    }

    #[test]
    fn a_new_screen_starts_a_little_to_the_side_faded_and_ends_where_it_belongs_on_time() {
        let ctx = settled(S::Playing);
        let start = frame(&ctx, 2.0, S::Sound, vec![]);
        assert_eq!(start.painted, BOX.translate(Vec2::new(SLIDE, 0.0)), "it starts a small distance to the right, not the whole width");
        assert!((start.faded - (1.0 - START_ALPHA)).abs() < 0.01, "and it starts faint, not blank: {}", start.faded);
        assert!(start.asked, "the window asks for the next frame while it moves");
        let half = frame(&ctx, 2.0 + motion::QUICK as f64 / 2.0, S::Sound, vec![]);
        assert!(half.painted.left() > BOX.left() && half.painted.left() < BOX.left() + SLIDE, "halfway: {:?}", half.painted);
        assert!(half.faded > 0.0 && half.faded < 1.0, "{}", half.faded);
        assert!(half.asked);
        let end = frame(&ctx, 2.0 + motion::QUICK as f64 + 0.001, S::Sound, vec![]);
        assert_eq!((end.painted, end.look), (BOX, Look::REST), "arrived on time");
        assert_eq!(end.faded, 0.0, "and nothing is over it");
        // (egui itself draws one more frame after a frame that asked for one)
        frame(&ctx, 2.5, S::Sound, vec![]);
        assert!(!frame(&ctx, 3.0, S::Sound, vec![]).asked, "then the window asks for nothing");
    }

    #[test]
    fn going_back_comes_in_from_the_left() {
        let ctx = settled(S::Alarms);
        let start = frame(&ctx, 2.0, S::More, vec![]);
        assert_eq!(start.painted, BOX.translate(Vec2::new(-SLIDE, 0.0)));
    }

    #[test]
    fn a_screen_that_stays_the_same_asks_for_no_frame() {
        let ctx = settled(S::Sound);
        for n in 0..5 {
            let f = frame(&ctx, 2.0 + n as f64, S::Sound, vec![]);
            assert!(!f.asked && f.look == Look::REST && f.painted == BOX);
        }
    }

    #[test]
    fn with_animations_off_the_new_screen_is_whole_at_once_also_when_they_go_off_in_the_middle() {
        let ctx = settled(S::Playing);
        motion::set_on(&ctx, false);
        let f = frame(&ctx, 2.0, S::Sound, vec![]);
        assert_eq!((f.painted, f.look, f.faded), (BOX, Look::REST, 0.0));
        assert!(!frame(&ctx, 2.5, S::Sound, vec![]).asked);
        motion::set_on(&ctx, true);
        let started = frame(&ctx, 3.0, S::Sleep, vec![]);
        assert_ne!(started.painted, BOX);
        motion::set_on(&ctx, false);
        let off = frame(&ctx, 3.02, S::Sleep, vec![]);
        assert_eq!((off.painted, off.faded), (BOX, 0.0), "off in the middle: at its end at once");
        assert!(!frame(&ctx, 3.5, S::Sleep, vec![]).asked);
    }

    #[test]
    fn a_tap_on_the_new_screen_works_in_its_first_frame_at_its_final_place() {
        let ctx = settled(S::Playing);
        let at = BOX.center();
        // the tap that opened the screen is done; the next one lands in the middle of the movement, on what is painted somewhere else
        frame(&ctx, 2.0, S::Sound, vec![]);
        let middle = frame(&ctx, 2.05, S::Sound, vec![egui::Event::PointerMoved(at)]);
        assert_ne!(middle.painted, BOX, "it is still on its way");
        frame(&ctx, 2.06, S::Sound, vec![pointer(at, true)]);
        let up = frame(&ctx, 2.07, S::Sound, vec![pointer(at, false)]);
        assert!(up.pressed, "the tap counted at the final place, though the paint was not there yet");
        // and the same in the very first frame of the screen
        let ctx = settled(S::Playing);
        frame(&ctx, 2.0, S::Sound, vec![egui::Event::PointerMoved(at)]);
        frame(&ctx, 2.001, S::Sound, vec![pointer(at, true)]);
        assert!(frame(&ctx, 2.002, S::Sound, vec![pointer(at, false)]).pressed);
        // a press on the painted place, away from the final one, does nothing
        let ctx = settled(S::Playing);
        frame(&ctx, 2.0, S::Sound, vec![]);
        let off = Pos2::new(BOX.right() + 10.0, BOX.center().y);
        frame(&ctx, 2.01, S::Sound, vec![egui::Event::PointerMoved(off)]);
        frame(&ctx, 2.02, S::Sound, vec![pointer(off, true)]);
        assert!(!frame(&ctx, 2.03, S::Sound, vec![pointer(off, false)]).pressed);
    }

    #[test]
    fn a_second_change_in_the_middle_goes_on_from_where_the_paint_is() {
        let ctx = settled(S::Playing);
        frame(&ctx, 2.0, S::Sound, vec![]);
        let before = frame(&ctx, 2.07, S::Sound, vec![]);
        // the other way: Playing again, which is on the left
        let after = frame(&ctx, 2.07, S::Playing, vec![]);
        assert_eq!(after.painted, before.painted, "no jump when it is turned round");
        assert!((after.faded - before.faded).abs() < 0.01);
        assert!(after.asked);
        let end = frame(&ctx, 2.07 + motion::QUICK as f64 + 0.01, S::Playing, vec![]);
        assert_eq!(end.painted, BOX);
        // a quick run of taps along the bar ends at rest at the last
        let ctx = settled(S::Playing);
        for (i, s) in [S::Sound, S::Sleep, S::More, S::Sleep].into_iter().enumerate() {
            frame(&ctx, 2.0 + i as f64 * 0.03, s, vec![]);
        }
        assert_eq!(frame(&ctx, 2.5, S::Sleep, vec![]).painted, BOX);
    }

    #[test]
    fn the_full_player_grows_out_of_the_small_one_and_only_the_small_one() {
        let ctx = settled(S::More);
        opened_from_mini(&ctx);
        let start = frame(&ctx, 2.0, S::Playing, vec![]);
        assert!(start.look.scale < 1.0 && start.look.scale >= GROW_FROM - 0.001, "{:?}", start.look);
        assert_eq!(start.look.x, 0.0, "it grows, it does not slide");
        let mid = frame(&ctx, 2.07, S::Playing, vec![]);
        assert!(mid.look.scale > start.look.scale && mid.look.scale < 1.0);
        // it grows about the bottom of the page, which is where the small player is
        assert!((mid.painted.bottom() - BOX.bottom()).abs() > 0.0 && mid.painted.width() < BOX.width());
        let end = frame(&ctx, 2.3, S::Playing, vec![]);
        assert_eq!((end.painted, end.look), (BOX, Look::REST));
        // Playing reached by the bar slides as any other screen does, and the flag is used up
        let ctx = settled(S::More);
        let slide = frame(&ctx, 2.0, S::Playing, vec![]);
        assert_eq!((slide.look.scale, slide.look.x), (1.0, -SLIDE));
        opened_from_mini(&ctx);
        frame(&ctx, 3.0, S::Sound, vec![]);
        assert_eq!(frame(&ctx, 3.001, S::Sound, vec![]).look.scale, 1.0, "a flag for another screen does not grow it");
    }

    #[test]
    fn a_tap_on_the_small_player_that_changed_no_screen_does_not_turn_a_later_slide_into_a_grow() {
        let ctx = settled(S::More);
        opened_from_mini(&ctx);
        // the screen did not change (the tap had no effect); the frames go by
        for t in [2.0, 2.5, 3.0, 3.5] {
            assert_eq!(frame(&ctx, t, S::More, vec![]).look, Look::REST);
        }
        // much later Playing is opened by the bar: it slides in from the left, it does not grow
        let later = frame(&ctx, 5.0, S::Playing, vec![]);
        assert_eq!((later.look.scale, later.look.x), (1.0, -SLIDE), "{:?}", later.look);
        // the next frame after a real tap still grows
        let ctx = settled(S::More);
        opened_from_mini(&ctx);
        assert!(frame(&ctx, 2.0, S::Playing, vec![]).look.scale < 1.0, "the screen drawn in the frame of the tap, or the next, grows");
    }

    #[test]
    fn leaving_the_full_player_makes_the_small_one_rise_into_place() {
        let ctx = settled(S::Playing);
        let f = frame(&ctx, 2.0, S::Sound, vec![]);
        assert!(f.look.rising);
        let ctx = settled(S::Sound);
        assert!(!frame(&ctx, 2.0, S::Sleep, vec![]).look.rising, "only on the way out of Playing");
        let ctx = settled(S::Playing);
        frame(&ctx, 2.0, S::Sound, vec![]);
        assert!(!frame(&ctx, 2.3, S::Sound, vec![]).look.rising, "and only while it moves");
    }

    #[test]
    fn nothing_is_repainted_for_a_screen_that_does_not_move() {
        let ctx = settled(S::Sound);
        frame(&ctx, 2.0, S::Sound, vec![]);
        for t in [3.0, 4.0, 5.0] {
            assert!(!frame(&ctx, t, S::Sound, vec![]).asked);
        }
    }

    // ---- play and pause -------------------------------------------------------------------------------------------------------------------

    fn glyph(ctx: &Context, time: f64, pause: bool) -> (f32, bool) {
        let mut t = 0.0;
        let asked = motion::clock::step(ctx, time, SIZE, vec![], &mut |ui| t = play_pause(ui.ctx(), Id::NULL.with("main"), pause));
        (t, asked)
    }

    #[test]
    fn play_turns_into_pause_and_back_in_a_short_time_and_then_asks_for_nothing() {
        let ctx = window();
        assert_eq!(glyph(&ctx, 0.0, false), (0.0, false));
        let (start, asked) = glyph(&ctx, 1.0, true);
        assert_eq!(start, 0.0);
        assert!(asked);
        let (half, _) = glyph(&ctx, 1.06, true);
        assert!(half > 0.0 && half < 1.0, "{half}");
        assert_eq!(glyph(&ctx, 1.0 + motion::LONGEST as f64, true).0, 1.0);
        glyph(&ctx, 1.5, true);
        assert_eq!(glyph(&ctx, 2.0, true), (1.0, false));
        // and back; a press in the middle turns it round from where it is
        glyph(&ctx, 3.0, false);
        let (mid, _) = glyph(&ctx, 3.05, false);
        let (turned, _) = glyph(&ctx, 3.05, true);
        assert_eq!(turned, mid, "no jump");
        motion::set_on(&ctx, false);
        assert_eq!(glyph(&ctx, 4.0, false).0, 0.0, "with animations off it is the other one at once");
        assert_eq!(glyph(&ctx, 4.01, false), (0.0, false), "and asks for no frame");
    }

    #[test]
    fn the_mark_is_the_plain_triangle_and_the_plain_bars_at_its_ends_and_the_pieces_meet_between() {
        let c = Pos2::new(100.0, 50.0);
        let ctx = Context::default();
        let shapes_at = |t: f32| {
            let mut out = Vec::new();
            let mut run = ctx.run_ui(egui::RawInput::default(), |ui| {
                PLAYER_MARK.paint(ui.painter(), c, t, Color32::WHITE);
            });
            run.textures_delta.clear();
            run.shapes.iter().for_each(|s| out.push(s.shape.clone()));
            out
        };
        let play = shapes_at(0.0);
        assert_eq!(play.len(), 1);
        assert!(matches!(&play[0], Shape::Path(p) if p.points.len() == 3));
        let pause = shapes_at(1.0);
        assert_eq!(pause.len(), 2);
        assert!(pause.iter().all(|s| matches!(s, Shape::Rect(r) if r.rect.height() == 20.0 && r.rect.width() == 5.0)));
        let middle = shapes_at(0.5);
        assert_eq!(middle.len(), 2, "two pieces");
        for t in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
            let [l, r] = PLAYER_MARK.pieces(c, t);
            assert!(l[2].x <= r[0].x + 0.01 || t > 0.0, "the pieces do not overlap at 0");
            assert!(l[3].x <= r[1].x + 0.01, "{t}: the left piece stays on the left");
        }
        // at 1 the pieces are the bars and at 0 they are the triangle's halves
        let [l, r] = PLAYER_MARK.pieces(c, 1.0);
        assert_eq!((l[0], l[2]), (Pos2::new(c.x - 7.5, c.y - 10.0), Pos2::new(c.x - 2.5, c.y + 10.0)));
        assert_eq!((r[0], r[2]), (Pos2::new(c.x + 2.5, c.y - 10.0), Pos2::new(c.x + 7.5, c.y + 10.0)));
        let [l, r] = PLAYER_MARK.pieces(c, 0.0);
        assert_eq!(l[0], Pos2::new(c.x - 7.0, c.y - 11.0));
        assert_eq!(r[2], Pos2::new(c.x + 10.0, c.y));
        assert_eq!(l[2].x, r[0].x, "the halves of the triangle meet");
    }

    #[test]
    fn the_bars_of_the_mark_sink_when_the_music_pauses_and_rise_when_it_plays() {
        let ctx = window();
        let at = |time: f64, moving: bool| {
            let mut v = 0.0;
            let asked = motion::clock::step(&ctx, time, SIZE, vec![], &mut |ui| v = bars_alive(ui.ctx(), Id::NULL.with("bars"), moving));
            (v, asked)
        };
        assert_eq!(at(0.0, true), (1.0, false), "the first time it is as told");
        let (start, asked) = at(1.0, false);
        assert_eq!(start, 1.0);
        assert!(asked);
        let (half, _) = at(1.075, false);
        assert!(half > 0.0 && half < 1.0, "sinking: {half}");
        assert_eq!(at(1.0 + motion::QUICK as f64 + 0.001, false).0, 0.0);
        at(1.5, false);
        assert_eq!(at(2.0, false), (0.0, false));
        at(3.0, true);
        assert!(at(3.05, true).0 > 0.0, "rising");
        motion::set_on(&ctx, false);
        assert_eq!(at(4.0, false).0, 0.0);
        assert_eq!(at(4.01, false), (0.0, false));
    }

    #[test]
    fn a_new_room_shows_its_play_mark_and_bars_as_they_are_without_a_movement_from_the_old_room() {
        let ctx = window();
        let at = |time: f64, playing: bool| {
            let (mut mark, mut bars) = (0.0, 0.0);
            let asked = motion::clock::step(&ctx, time, SIZE, vec![], &mut |ui| {
                mark = play_pause(ui.ctx(), Id::NULL.with("mark"), playing);
                bars = bars_alive(ui.ctx(), Id::NULL.with("bars"), playing);
            });
            (mark, bars, asked)
        };
        at(0.0, true);
        at(1.0, true);
        assert!(at(2.0, false).2, "pausing in the first room moves");
        motion::everything_at_its_end(&ctx);
        let (mark, bars, _) = at(2.01, true);
        assert_eq!((mark, bars), (1.0, 1.0), "the next room plays: at its end at once");
        assert_eq!(at(2.02, true), (1.0, 1.0, false), "and asks for no frame");
        motion::everything_at_its_end(&ctx);
        let (mark, bars, _) = at(3.0, false);
        assert_eq!((mark, bars), (0.0, 0.0));
    }

    // ---- the cover --------------------------------------------------------------------------------------------------------------------------

    fn cover_shapes(under: Option<(egui::TextureId, f32)>) -> Vec<(egui::TextureId, Color32)> {
        let ctx = Context::default();
        set_cover_under(&ctx, under);
        let new = egui::TextureId::Managed(2);
        let mut found = Vec::new();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            paint_cover(ui, Rect::from_min_size(Pos2::ZERO, Vec2::splat(100.0)), new, 2);
        });
        out.textures_delta.clear();
        fn walk(s: &Shape, into: &mut Vec<(egui::TextureId, Color32)>) {
            match s {
                Shape::Vec(v) => v.iter().for_each(|s| walk(s, into)),
                Shape::Rect(r) => into.extend(r.brush.as_ref().map(|b| (b.fill_texture_id, r.fill))),
                _ => {}
            }
        }
        out.shapes.iter().for_each(|c| walk(&c.shape, &mut found));
        found
    }

    #[test]
    fn a_cover_is_painted_once_and_the_new_one_fades_in_over_the_old_while_it_changes() {
        let plain = cover_shapes(None);
        assert_eq!(plain.len(), 1);
        assert_eq!(plain[0].0, egui::TextureId::Managed(2));
        assert_eq!(plain[0].1, Color32::WHITE);
        let fading = cover_shapes(Some((egui::TextureId::Managed(1), 0.4)));
        assert_eq!(fading.len(), 2);
        assert_eq!(fading[0], (egui::TextureId::Managed(1), Color32::WHITE), "the old one whole underneath");
        assert_eq!(fading[1].0, egui::TextureId::Managed(2));
        assert_eq!(fading[1].1, Color32::WHITE.gamma_multiply(0.4), "and the new one over it, as faint as it is early");
        // the old one is the same picture as the new one (a stale note): painted once
        assert_eq!(cover_shapes(Some((egui::TextureId::Managed(2), 0.4))).len(), 1);
    }
}
