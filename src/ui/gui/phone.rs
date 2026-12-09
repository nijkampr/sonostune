//! The phone shell: which screen the window shows, and what is on it, decided from numbers so it can be
//! tested without drawing anything. `panel.rs` draws what this says.
//!
//! The layout follows the width of the window, not the kind of computer: under [PHONE_MAX_WIDTH] points
//! (a phone upright, or a narrow window on a computer) the window shows one screen at a time; wider, it
//! shows the whole column as always. The screen the person is on is kept in [Nav], which never looks at the
//! width, so turning the phone to landscape and back leaves them where they were.

use std::sync::atomic::{AtomicU32, Ordering};

use eframe::egui;

use crate::domain::{Capabilities, Setting};

/// Narrower than this (in points, which are dp on a phone) is the phone layout. The window on a computer opens
/// wider than this, so it keeps the whole column.
pub const PHONE_MAX_WIDTH: f32 = 600.0;

/// The smallest thing a finger should have to hit, in points (dp on a phone).
pub const TOUCH: f32 = 48.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shell {
    /// The whole column, as on a computer.
    Wide,
    /// One room, one screen at a time.
    Phone,
}

pub fn shell_for(width: f32) -> Shell {
    // a width we can't read (NaN) gets the whole column, which works at any size
    if width < PHONE_MAX_WIDTH {
        Shell::Phone
    } else {
        Shell::Wide
    }
}

/// The screens of one room on a phone. The list of rooms is not one of them: it is the same page as on a
/// computer, one tap away (`Leave::SwitchRoom`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Screen {
    /// Now playing, volume, profiles, undo.
    #[default]
    Room,
    /// Bass, treble and the rest of the sound.
    Sound,
}

/// Where the person is on the phone. It lives as long as the room's window and does not depend on the width.
#[derive(Clone, Copy, Debug, Default)]
pub struct Nav {
    screen: Screen,
}

impl Nav {
    pub fn screen(&self) -> Screen {
        self.screen
    }

    pub fn open_sound(&mut self) {
        self.screen = Screen::Sound;
    }

    pub fn back(&mut self) {
        self.screen = Screen::Room;
    }
}

/// One block of a phone screen, top to bottom, under the header (which every screen has).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// Who this room plays together with, and the way to join or leave.
    Group,
    /// What plays, and its buttons.
    NowPlaying,
    /// What the speaker is doing with the sound (the big word).
    Hud,
    /// The volume: one slider, or the group's slider and each room's.
    Volume,
    /// The button that opens [Screen::Sound].
    SoundButton,
    Profiles,
    /// The switch for automatic profiles, shown while they are on or running: they change the speaker by themselves,
    /// so the phone must be able to turn them off.
    Automatic,
    /// Clock rules that run with the app closed (#88). Only where the phone can schedule alarms.
    Clock,
    Undo,
    /// The way back to [Screen::Room].
    Back,
    Eq,
    Modes,
    /// The measurement: the button that starts one (#38), and while one runs its stop button, which must stay in reach.
    Measurement,
    /// What was done last, or what went wrong.
    Status,
}

/// What a phone screen shows. Playing a file or a folder from this computer, the folder queue and the web
/// link are not here on purpose: a phone has no files to play from (#34).
pub fn parts(screen: Screen, running: Running) -> &'static [Part] {
    use Part::*;
    // a measurement can start on a computer and the window then be made narrow: it must stay stoppable
    if running.measuring {
        return &[Measurement, Status];
    }
    match (screen, running.automatic, running.clock) {
        (Screen::Room, false, false) => &[Group, NowPlaying, Hud, Volume, SoundButton, Profiles, Measurement, Undo, Status],
        (Screen::Room, true, false) => &[Group, NowPlaying, Hud, Volume, SoundButton, Profiles, Automatic, Measurement, Undo, Status],
        (Screen::Room, false, true) => &[Group, NowPlaying, Hud, Volume, SoundButton, Profiles, Clock, Measurement, Undo, Status],
        (Screen::Room, true, true) => &[Group, NowPlaying, Hud, Volume, SoundButton, Profiles, Automatic, Clock, Measurement, Undo, Status],
        (Screen::Sound, _, _) => &[Back, Eq, Modes, Status],
    }
}

/// What the window is doing to the speaker right now, which the phone screens must leave a way to stop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Running {
    /// A measurement is on.
    pub measuring: bool,
    /// Automatic profiles are switched on, or their loop is still running.
    pub automatic: bool,
    /// The phone can run clock rules with the app closed (#88): the rules and the missed ones are shown.
    pub clock: bool,
}

/// The width of a box that shares a row with something else, so it never spills over a narrow screen: what is
/// left after `reserve`, at least 120 when there is room for that, and never more than the row.
pub fn field_width(available: f32, reserve: f32) -> f32 {
    (available - reserve).max(120.0).min(available.max(0.0))
}

/// Which sound sliders this speaker has. No sub, no sub slider; no surrounds, no surround slider.
pub fn eq_shown(caps: &Capabilities, setting: Setting) -> bool {
    match setting {
        Setting::Sub => caps.sub,
        Setting::Surround => caps.surrounds,
        Setting::Height => caps.height,
        Setting::Bass | Setting::Treble => true,
        _ => false,
    }
}

/// A button the whole width of the screen and [TOUCH] tall, for the things a thumb reaches for.
pub fn wide_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let text = super::theme::mono_sized(label, 13.0).color(super::theme::PAPER);
    ui.add(egui::Button::new(text).fill(super::theme::INK).corner_radius(2).min_size(egui::vec2(ui.available_width(), TOUCH)))
}

/// Room for a finger: every button, slider and box is at least [TOUCH] tall, with space between them.
pub fn touch_spacing(spacing: &mut egui::style::Spacing) {
    spacing.interact_size.y = spacing.interact_size.y.max(TOUCH);
    spacing.button_padding.x = spacing.button_padding.x.max(14.0);
    spacing.item_spacing.y = spacing.item_spacing.y.max(10.0);
}

/// The phone's text size setting (Android's `fontScale`, 1.0 is normal), as the bits of an f32. Java hands it
/// over when the window opens and again when it changes (the activity is kept, not restarted).
static TEXT_SCALE: AtomicU32 = AtomicU32::new(0);

pub fn set_text_scale(scale: f32) {
    TEXT_SCALE.store(scale.to_bits(), Ordering::Relaxed);
}

/// The zoom to draw with for a text size setting. Everything is drawn in points, so zooming makes the text
/// (and the buttons around it) follow the setting. A setting we can't make sense of is taken as normal, and
/// a wild one is held to what a screen can hold.
pub fn zoom_for(scale: f32) -> f32 {
    if scale.is_finite() && scale > 0.0 {
        scale.clamp(0.8, 2.0)
    } else {
        1.0
    }
}

/// The zoom the phone's setting asks for: normal until Java says otherwise, and always normal on a computer.
pub fn wanted_zoom() -> f32 {
    match TEXT_SCALE.load(Ordering::Relaxed) {
        0 => 1.0,
        bits => zoom_for(f32::from_bits(bits)),
    }
}

/// Follow the phone's text size: sets the zoom only when it changed since `applied`, so a computer's own zoom
/// keys are left alone.
pub fn follow_text_size(ctx: &egui::Context, applied: &mut f32) {
    let wanted = wanted_zoom();
    if (wanted - *applied).abs() > f32::EPSILON {
        ctx.set_zoom_factor(wanted);
        *applied = wanted;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caps(sub: bool, surrounds: bool, height: bool) -> Capabilities {
        Capabilities { sub, surrounds, height, tv: true, line_in: true, fixed_volume: false }
    }

    #[test]
    fn the_width_picks_the_shell_and_600_is_the_first_wide_one() {
        assert_eq!(shell_for(480.0), Shell::Phone);
        assert_eq!(shell_for(599.9), Shell::Phone);
        assert_eq!(shell_for(600.0), Shell::Wide);
        assert_eq!(shell_for(1200.0), Shell::Wide);
        assert_eq!(shell_for(f32::NAN), Shell::Wide, "an unreadable width keeps the whole column");
    }

    #[test]
    fn turning_the_phone_keeps_the_screen_it_was_on() {
        let mut nav = Nav::default();
        assert_eq!(nav.screen(), Screen::Room);
        nav.open_sound();
        // upright, sideways (wide), upright again: the shell comes from the width, the screen from the Nav
        for width in [480.0, 900.0, 480.0] {
            let _ = shell_for(width);
            assert_eq!(nav.screen(), Screen::Sound);
        }
        nav.back();
        assert_eq!(nav.screen(), Screen::Room);
    }

    #[test]
    fn the_room_screen_has_what_the_issue_lists_and_nothing_from_this_computer() {
        use Part::*;
        let idle = Running::default();
        assert_eq!(parts(Screen::Room, idle), [Group, NowPlaying, Hud, Volume, SoundButton, Profiles, Measurement, Undo, Status]);
        // sound is one tap from now playing, and back is one tap from sound
        assert!(parts(Screen::Room, idle).contains(&SoundButton));
        assert_eq!(parts(Screen::Sound, idle), [Back, Eq, Modes, Status]);
    }

    #[test]
    fn automatic_profiles_can_be_switched_off_while_they_are_on() {
        use Part::*;
        let auto = Running { measuring: false, automatic: true, clock: false };
        assert_eq!(parts(Screen::Room, auto), [Group, NowPlaying, Hud, Volume, SoundButton, Profiles, Automatic, Measurement, Undo, Status]);
        // off: no switch on the phone, nothing to stop
        assert!(!parts(Screen::Room, Running::default()).contains(&Automatic));
        // the sound screen is only sound
        assert!(!parts(Screen::Sound, auto).contains(&Automatic));
    }

    #[test]
    fn clock_rules_are_on_the_room_screen_only_where_the_phone_has_alarms() {
        use Part::*;
        let clock = Running { measuring: false, automatic: false, clock: true };
        assert_eq!(parts(Screen::Room, clock), [Group, NowPlaying, Hud, Volume, SoundButton, Profiles, Clock, Measurement, Undo, Status]);
        let both = Running { measuring: false, automatic: true, clock: true };
        assert_eq!(parts(Screen::Room, both), [Group, NowPlaying, Hud, Volume, SoundButton, Profiles, Automatic, Clock, Measurement, Undo, Status]);
        assert!(!parts(Screen::Room, Running::default()).contains(&Clock), "not on a computer");
        assert!(!parts(Screen::Sound, clock).contains(&Clock), "the sound screen is only sound");
    }

    #[test]
    fn a_box_sharing_a_row_fits_the_narrowest_screen() {
        // 360 dp at the largest text size is about 180 points, less the margins
        for available in [136.0, 200.0, 400.0] {
            let w = field_width(available, 90.0);
            assert!(w <= available, "{w} in {available}");
        }
        assert_eq!(field_width(136.0, 90.0), 120.0);
        assert_eq!(field_width(100.0, 90.0), 100.0, "no room for 120: the row, not more");
        assert_eq!(field_width(400.0, 90.0), 310.0);
        assert_eq!(field_width(-5.0, 90.0), 0.0);
    }

    #[test]
    fn a_measurement_in_a_narrow_window_stays_in_reach() {
        use Part::*;
        // also with automatic profiles on: the measurement takes the room over from them
        for automatic in [false, true] {
            let r = Running { measuring: true, automatic, clock: true };
            assert_eq!(parts(Screen::Room, r), [Measurement, Status]);
            assert_eq!(parts(Screen::Sound, r), [Measurement, Status]);
        }
    }

    #[test]
    fn a_speaker_shows_only_the_sliders_it_has() {
        let plain = caps(false, false, false);
        assert!(!eq_shown(&plain, Setting::Sub));
        assert!(!eq_shown(&plain, Setting::Surround));
        assert!(!eq_shown(&plain, Setting::Height));
        assert!(eq_shown(&plain, Setting::Bass) && eq_shown(&plain, Setting::Treble));
        let full = caps(true, true, true);
        assert!([Setting::Sub, Setting::Surround, Setting::Height].iter().all(|s| eq_shown(&full, *s)));
        // what is not a slider is not asked for
        assert!(!eq_shown(&full, Setting::Volume));
    }

    #[test]
    fn a_finger_gets_at_least_48_points_to_hit() {
        let mut spacing = egui::style::Spacing::default();
        assert!(spacing.interact_size.y < TOUCH);
        touch_spacing(&mut spacing);
        assert!(spacing.interact_size.y >= 48.0);
        // already big: left alone
        spacing.interact_size.y = 60.0;
        touch_spacing(&mut spacing);
        assert_eq!(spacing.interact_size.y, 60.0);
    }

    #[test]
    fn the_text_size_setting_becomes_a_zoom() {
        assert_eq!(zoom_for(1.0), 1.0);
        assert_eq!(zoom_for(1.3), 1.3);
        assert_eq!(zoom_for(0.1), 0.8, "not too small to read");
        assert_eq!(zoom_for(9.0), 2.0, "not too big for the screen");
        for odd in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(zoom_for(odd), 1.0, "{odd}");
        }
    }

    #[test]
    fn nothing_is_zoomed_until_java_says_so_and_a_change_is_followed() {
        // one test for the global, so it is not raced
        assert_eq!(wanted_zoom(), 1.0, "a computer never hears from Java");
        set_text_scale(1.5);
        assert_eq!(wanted_zoom(), 1.5);
        set_text_scale(f32::NAN);
        assert_eq!(wanted_zoom(), 1.0);
        set_text_scale(1.0);
        assert_eq!(wanted_zoom(), 1.0);
    }
}
