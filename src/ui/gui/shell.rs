//! The frame of the phone's window as numbers: where the phone's own bars are (the status bar, the cutout, the gesture bar, the keyboard),
//! and from them where the content, the small player and the bar at the bottom go. Nothing here draws or reads the screen, so it can be
//! tested; `phone_chrome.rs` draws what this says.
//!
//! Java gives the insets in dp ([set_insets]) when they change. The window draws edge to edge: nothing pads it any more, so the bar can
//! reach the bottom edge of the screen with its items above the gesture bar.

use std::sync::atomic::{AtomicU32, Ordering};

use eframe::egui;

use super::phone::Shell;

/// The bar at the bottom: Playing, Sound, Sleep, More. Its items are this tall; the phone's gesture bar comes under them.
pub const BAR: f32 = 56.0;

/// The small player above the bar.
pub const MINI: f32 = 56.0;

/// The spaces the phone keeps for itself, in dp or in points (see [Insets::in_points]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets {
    pub left: f32,
    /// The status bar and the camera hole.
    pub top: f32,
    pub right: f32,
    /// The gesture bar or the buttons.
    pub bottom: f32,
    /// How much of the bottom of the screen the keyboard takes, with the gesture bar under it. 0 when there is no keyboard.
    pub keyboard: f32,
}

impl Insets {
    /// A number we can't make sense of (not a number, negative, absurd) is no space at all: a wrong inset must not push the window off the screen.
    fn clean(self) -> Insets {
        let one = |v: f32| if v.is_finite() { v.clamp(0.0, 600.0) } else { 0.0 };
        Insets { left: one(self.left), top: one(self.top), right: one(self.right), bottom: one(self.bottom), keyboard: one(self.keyboard) }
    }

    /// The same spaces in egui points, for a layout zoom: a point is a dp divided by the zoom.
    pub fn in_points(self, zoom: f32) -> Insets {
        let zoom = if zoom.is_finite() && zoom > 0.0 { zoom } else { 1.0 };
        let c = self.clean();
        Insets { left: c.left / zoom, top: c.top / zoom, right: c.right / zoom, bottom: c.bottom / zoom, keyboard: c.keyboard / zoom }
    }

    pub fn keyboard_up(&self) -> bool {
        self.keyboard > 0.0
    }
}

static LEFT: AtomicU32 = AtomicU32::new(0);
static TOP: AtomicU32 = AtomicU32::new(0);
static RIGHT: AtomicU32 = AtomicU32::new(0);
static BOTTOM: AtomicU32 = AtomicU32::new(0);
static KEYBOARD: AtomicU32 = AtomicU32::new(0);

/// MainActivity passes the insets in dp when the window opens and whenever they change (turning the phone, the keyboard, the
/// gesture bar). Until it does there are none, which is also what a computer has.
pub fn set_insets(left: f32, top: f32, right: f32, bottom: f32, keyboard: f32) {
    let c = Insets { left, top, right, bottom, keyboard }.clean();
    let changed = insets_dp() != c;
    for (cell, v) in [(&LEFT, c.left), (&TOP, c.top), (&RIGHT, c.right), (&BOTTOM, c.bottom), (&KEYBOARD, c.keyboard)] {
        cell.store(v.to_bits(), Ordering::Relaxed);
    }
    if changed {
        super::back::wake();
    }
}

/// The insets Java gave last, in dp.
pub fn insets_dp() -> Insets {
    let get = |cell: &AtomicU32| f32::from_bits(cell.load(Ordering::Relaxed));
    Insets { left: get(&LEFT), top: get(&TOP), right: get(&RIGHT), bottom: get(&BOTTOM), keyboard: get(&KEYBOARD) }
}

fn key() -> egui::Id {
    egui::Id::NULL.with("sonostune-insets")
}

/// Every frame the window turns the dp it was given into points of this window's zoom, and keeps them with the window's context, so the
/// bar, the page and the tests read them from one place (a test sets its own with [set_in]).
pub fn follow_insets(ctx: &egui::Context) {
    set_in(ctx, insets_dp().in_points(ctx.zoom_factor()));
}

pub fn set_in(ctx: &egui::Context, insets: Insets) {
    ctx.data_mut(|d| d.insert_temp(key(), insets.clean()));
}

/// What the room has put at the bottom of this window this frame (see `Session::chrome`), so the page knows whether the bar stands under it.
pub fn set_chrome(ctx: &egui::Context, chrome: Chrome) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::NULL.with("sonostune-chrome"), (chrome.bar, chrome.mini)));
}

pub fn chrome_of(ctx: &egui::Context) -> Chrome {
    let (bar, mini) = ctx.data(|d| d.get_temp::<(bool, bool)>(egui::Id::NULL.with("sonostune-chrome"))).unwrap_or_default();
    Chrome { bar, mini }
}

/// The insets of this window, in points.
pub fn insets(ctx: &egui::Context) -> Insets {
    ctx.data(|d| d.get_temp::<Insets>(key())).unwrap_or_default()
}

/// What the window shows besides the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chrome {
    pub bar: bool,
    pub mini: bool,
}

/// The bar is on every screen of a room on the phone, except while a measurement takes the window over (its stop button must be all there is) and
/// while the keyboard is up (it would ride on top of the keyboard, over the box that is being typed in). The small player is on every
/// screen but Playing, and only when there is a song to show.
pub fn chrome(shell: Shell, measuring: bool, keyboard: bool, on_playing: bool, song: bool) -> Chrome {
    let bar = shell == Shell::Phone && !measuring && !keyboard;
    Chrome { bar, mini: bar && !on_playing && song }
}

/// May the small player's button touch the speaker? Not while the sound is being put back (the window is closing, or a restore runs), not while a
/// measurement plays, and not while an announcement holds the room: the same gates as the buttons on the card of what plays.
pub fn mini_enabled(closing: bool, measuring: bool, restoring: bool, announcing: bool) -> bool {
    !(closing || measuring || restoring || announcing)
}

/// Where everything goes, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// What the page may use: clear of the bars, the small player and the keyboard.
    pub content: egui::Rect,
    /// The small player's ground reaches the edges of the screen like the bar's; its controls are in `content`'s sides (see `phone_chrome::mini_player`).
    pub mini: Option<egui::Rect>,
    /// The bar reaches the edges of the screen, and the gesture bar's space is its bottom: its items are in the top [BAR] of it.
    pub bar: Option<egui::Rect>,
}

pub fn layout(screen: egui::Rect, insets: Insets, chrome: Chrome) -> Layout {
    let insets = insets.clean();
    let (left, right) = (screen.left() + insets.left, screen.right() - insets.right);
    let top = screen.top() + insets.top;
    let mut floor = screen.bottom() - insets.bottom;
    if insets.keyboard_up() {
        floor = screen.bottom() - insets.keyboard.max(insets.bottom);
    }
    let (mut bar, mut mini) = (None, None);
    if chrome.bar {
        let bar_rect = egui::Rect::from_min_max(egui::pos2(screen.left(), screen.bottom() - insets.bottom - BAR), egui::pos2(screen.right(), screen.bottom()));
        floor = bar_rect.top();
        bar = Some(bar_rect);
        if chrome.mini {
            let m = egui::Rect::from_min_max(egui::pos2(screen.left(), floor - MINI), egui::pos2(screen.right(), floor));
            floor = m.top();
            mini = Some(m);
        }
    }
    Layout { content: egui::Rect::from_min_max(egui::pos2(left, top), egui::pos2(right, floor.max(top))), mini, bar }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> egui::Rect {
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(360.0, 780.0))
    }

    const PORTRAIT: Insets = Insets { left: 0.0, top: 24.0, right: 0.0, bottom: 24.0, keyboard: 0.0 };

    #[test]
    fn the_bar_reaches_the_bottom_edge_and_its_items_are_above_the_gesture_bar() {
        let l = layout(screen(), PORTRAIT, Chrome { bar: true, mini: false });
        let bar = l.bar.unwrap();
        assert_eq!(bar.bottom(), 780.0, "to the bottom edge");
        assert_eq!((bar.left(), bar.right()), (0.0, 360.0), "and to both sides");
        assert_eq!(bar.height(), BAR + 24.0, "the items are 56 tall and the gesture bar's space is under them");
        assert_eq!(l.content.bottom(), bar.top(), "the page ends where the bar starts");
        assert_eq!(l.content.top(), 24.0, "under the status bar");
    }

    #[test]
    fn the_small_player_is_above_the_bar_and_the_page_ends_above_both() {
        let l = layout(screen(), PORTRAIT, Chrome { bar: true, mini: true });
        let (bar, mini) = (l.bar.unwrap(), l.mini.unwrap());
        assert_eq!(mini.bottom(), bar.top());
        assert_eq!(mini.height(), MINI);
        assert_eq!(l.content.bottom(), mini.top(), "the last thing on a page can be scrolled clear of the player");
        assert!(!l.content.shrink(0.01).intersects(mini) && !l.content.shrink(0.01).intersects(bar));
    }

    #[test]
    fn without_a_bar_the_page_ends_above_the_gesture_bar() {
        let l = layout(screen(), PORTRAIT, Chrome { bar: false, mini: false });
        assert_eq!((l.bar, l.mini), (None, None));
        assert_eq!(l.content.bottom(), 780.0 - 24.0);
    }

    #[test]
    fn a_keyboard_takes_the_bottom_and_nothing_rides_on_it() {
        let keyboard = Insets { keyboard: 300.0, ..PORTRAIT };
        // the window says there is no bar while the keyboard is up
        let c = chrome(Shell::Phone, false, keyboard.keyboard_up(), false, true);
        assert_eq!(c, Chrome { bar: false, mini: false });
        let l = layout(screen(), keyboard, c);
        assert_eq!(l.content.bottom(), 780.0 - 300.0, "the page ends at the top of the keyboard");
    }

    #[test]
    fn the_phone_turned_sideways_keeps_clear_of_the_side_insets() {
        // landscape: the camera hole on the left, the gesture bar thin, the status bar gone
        let landscape = Insets { left: 48.0, top: 0.0, right: 24.0, bottom: 16.0, keyboard: 0.0 };
        let sideways = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(780.0, 360.0));
        let l = layout(sideways, landscape, Chrome { bar: true, mini: true });
        assert_eq!((l.content.left(), l.content.right()), (48.0, 756.0));
        let (bar, mini) = (l.bar.unwrap(), l.mini.unwrap());
        assert_eq!((bar.left(), bar.right()), (0.0, 780.0), "the bar's ground still reaches the edges");
        assert_eq!((mini.left(), mini.right()), (0.0, 780.0), "the small player's ground reaches the edges too, as the bar's does, with no gaps at the sides");
        assert_eq!((l.content.left(), l.content.right()), (48.0, 756.0), "and its controls are drawn inside the insets, in these sides");
        assert_eq!(bar.bottom(), 360.0);
    }

    #[test]
    fn the_bar_is_on_the_phone_only_and_the_small_player_only_off_playing_with_a_song() {
        assert_eq!(chrome(Shell::Phone, false, false, true, true), Chrome { bar: true, mini: false }, "no small player on Playing");
        assert_eq!(chrome(Shell::Phone, false, false, false, true), Chrome { bar: true, mini: true });
        assert_eq!(chrome(Shell::Phone, false, false, false, false), Chrome { bar: true, mini: false }, "nothing to show");
        assert_eq!(chrome(Shell::Wide, false, false, false, true), Chrome { bar: false, mini: false }, "the computer's window has none");
        assert_eq!(chrome(Shell::Phone, true, false, false, true), Chrome { bar: false, mini: false }, "a measurement takes the window over");
        assert_eq!(chrome(Shell::Phone, false, true, false, true), Chrome { bar: false, mini: false }, "not on top of the keyboard");
    }

    #[test]
    fn the_small_players_button_waits_while_the_speaker_must_not_be_touched() {
        assert!(mini_enabled(false, false, false, false));
        for (closing, measuring, restoring, announcing) in [(true, false, false, false), (false, true, false, false), (false, false, true, false), (false, false, false, true)] {
            assert!(!mini_enabled(closing, measuring, restoring, announcing), "{closing} {measuring} {restoring} {announcing}");
        }
    }

    #[test]
    fn insets_that_make_no_sense_are_no_space_and_dp_become_points_of_the_zoom() {
        assert_eq!(Insets { left: f32::NAN, top: -5.0, right: f32::INFINITY, bottom: 99999.0, keyboard: 10.0 }.in_points(1.0), Insets { left: 0.0, top: 0.0, right: 0.0, bottom: 600.0, keyboard: 10.0 });
        let p = Insets { left: 0.0, top: 24.0, right: 0.0, bottom: 48.0, keyboard: 0.0 }.in_points(1.5);
        assert_eq!((p.top, p.bottom), (16.0, 32.0));
        assert_eq!(Insets { top: 10.0, ..Default::default() }.in_points(0.0).top, 10.0, "a zoom we can't read is 1");
    }

    #[test]
    fn what_java_says_comes_out_as_it_was_said_and_a_window_reads_its_own() {
        let _one_at_a_time = super::super::back::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_insets(1.0, 24.0, 2.0, 48.0, 0.0);
        assert_eq!(insets_dp(), Insets { left: 1.0, top: 24.0, right: 2.0, bottom: 48.0, keyboard: 0.0 });
        let ctx = egui::Context::default();
        assert_eq!(insets(&ctx), Insets::default(), "a window that was never told has none");
        follow_insets(&ctx);
        assert_eq!(insets(&ctx).bottom, 48.0);
        set_insets(0.0, 0.0, 0.0, 0.0, 0.0);
    }
}
