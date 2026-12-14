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
    /// The speaker's favourites: one tap plays.
    Favourites,
    /// The sleep timer: the same lengths as the computer, and off.
    Sleep,
    /// The alarms: the list, on or off, and a new one.
    Alarms,
    /// The queue: the tracks, tap one to play it, take one out.
    Queue,
}

/// What this room has to offer on the phone's list of screens. Alarms and the queue are always there; the others
/// are left out when they would have nothing to show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Offer {
    /// The demo has no favourites.
    pub favourites: bool,
    /// Something plays, and the speaker has not turned the timer down for it.
    pub sleep: bool,
}

/// The button label and the hover text for a screen the room screen opens. Only the four lists have one.
pub fn list_labels(screen: Screen) -> (String, String) {
    use crate::i18n::msg;
    match screen {
        Screen::Favourites => (msg!("window-phone-favourites"), msg!("window-phone-favourites-tip")),
        Screen::Sleep => (msg!("window-phone-sleep"), msg!("window-phone-sleep-tip")),
        Screen::Alarms => (msg!("window-phone-alarms"), msg!("window-phone-alarms-tip")),
        Screen::Queue => (msg!("window-phone-queue"), msg!("window-phone-queue-tip")),
        Screen::Room | Screen::Sound => (msg!("window-phone-back"), String::new()),
    }
}

/// The screen a picture is asked for by name (`SONOSTUNE_SCREEN`, with `SONOSTUNE_SHOT`).
pub fn screen_named(name: &str) -> Option<Screen> {
    Some(match name {
        "sound" => Screen::Sound,
        "favourites" => Screen::Favourites,
        "sleep" => Screen::Sleep,
        "alarms" => Screen::Alarms,
        "queue" => Screen::Queue,
        _ => return None,
    })
}

/// The screens one tap from the room screen, in the order of their buttons.
pub fn lists(offer: Offer) -> Vec<Screen> {
    let mut v = Vec::new();
    if offer.favourites {
        v.push(Screen::Favourites);
    }
    if offer.sleep {
        v.push(Screen::Sleep);
    }
    v.push(Screen::Alarms);
    v.push(Screen::Queue);
    v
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
        self.open(Screen::Sound);
    }

    pub fn open(&mut self, screen: Screen) {
        self.screen = screen;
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
    /// The buttons that open favourites, the sleep timer, alarms and the queue (see [lists]).
    Lists,
    /// The body of [Screen::Favourites], [Screen::Sleep], [Screen::Alarms] and [Screen::Queue].
    FavouritesList,
    SleepTimer,
    AlarmList,
    QueueList,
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
        (Screen::Room, false, false) => &[Group, NowPlaying, Hud, Volume, Undo, SoundButton, Lists, Profiles, Measurement, Status],
        (Screen::Room, true, false) => &[Group, NowPlaying, Hud, Volume, Undo, SoundButton, Lists, Profiles, Automatic, Measurement, Status],
        (Screen::Room, false, true) => &[Group, NowPlaying, Hud, Volume, Undo, SoundButton, Lists, Profiles, Clock, Measurement, Status],
        (Screen::Room, true, true) => &[Group, NowPlaying, Hud, Volume, Undo, SoundButton, Lists, Profiles, Automatic, Clock, Measurement, Status],
        (Screen::Sound, _, _) => &[Back, Eq, Modes, Undo, Status],
        (Screen::Favourites, _, _) => &[Back, FavouritesList, Status],
        (Screen::Sleep, _, _) => &[Back, SleepTimer, Status],
        (Screen::Alarms, _, _) => &[Back, AlarmList, Status],
        (Screen::Queue, _, _) => &[Back, QueueList, Status],
    }
}

/// Does this screen have its own BACK button, so the phone's Back goes to the room screen? Not the room screen itself, not
/// the wide window (it has no screens), and not while a measurement takes the window over (the screen shows only that).
pub fn has_back_button(shell: Shell, screen: Screen, running: Running) -> bool {
    shell == Shell::Phone && parts(screen, running).contains(&Part::Back)
}

/// One turn of the window for the phone's Back: tell `back` whether the screen has a BACK button, and when Back came in
/// since the last turn, do what the button does. True when it did. Nothing about the speaker is read here, so a lost
/// connection (the room screen keeps the last state it read and says the connection is gone) changes nothing about Back.
pub fn take_back(nav: &mut Nav, shell: Shell, running: Running, ctx: Option<&eframe::egui::Context>) -> bool {
    super::back::set_can_go_back(has_back_button(shell, nav.screen(), running), ctx);
    let asked = super::back::take();
    if asked {
        nav.back();
    }
    asked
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

/// The width of each of `n` boxes side by side in `available`, with `gap` between them, so a row of buttons never
/// spills over a narrow screen.
pub fn share_width(available: f32, n: usize, gap: f32) -> f32 {
    if n == 0 {
        return 0.0;
    }
    ((available - gap * (n as f32 - 1.0)) / n as f32).max(0.0)
}

/// A button exactly `width` wide and [TOUCH] tall, with its text in the middle. A text that does not fit wraps (two lines fit) instead of
/// making the button wider: a button that grows with its text pushes the screen past the edge, and its neighbours with it.
pub fn button_of_width(ui: &mut egui::Ui, label: &str, width: f32, on: bool) -> egui::Response {
    sized_button(ui, label, width, on, false, false)
}

/// A button exactly `width` wide and [TOUCH] tall, with its text at the left, for a row of a list (a track, a favourite): the text is a
/// title or a name, so one that does not fit ends in "...". Every text starts at the same place, whatever its length.
pub fn list_button(ui: &mut egui::Ui, label: &str, width: f32, on: bool) -> egui::Response {
    sized_button(ui, label, width, on, true, true)
}

/// A button the whole width of the screen and [TOUCH] tall, for the things a thumb reaches for. The text is at the left, and wraps
/// when it does not fit.
pub fn wide_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let width = ui.available_width();
    sized_button(ui, label, width, false, true, false)
}

fn sized_button(ui: &mut egui::Ui, label: &str, width: f32, on: bool, left: bool, cut: bool) -> egui::Response {
    let colour = if on { super::theme::ACCENT } else { super::theme::PAPER };
    let text = super::theme::mono_sized(label, 13.0).color(colour);
    // a grow after the text pushes it to the left of the button
    let mut b = if left { egui::Button::new((text, egui::Atom::grow())) } else { egui::Button::new(text) };
    // a name or a title is cut short; a word of ours wraps, so none of it is lost
    b = b.fill(super::theme::INK).corner_radius(2);
    b = if cut { b.truncate() } else { b.wrap() };
    if on {
        b = b.stroke(egui::Stroke::new(1.0, super::theme::ACCENT));
    }
    ui.add_sized(egui::vec2(width.max(0.0), TOUCH), b)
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

/// The text size setting as we follow it. Everything is drawn in points, so the layout grows with the text (see
/// [layout_zoom_for]) and the rest is made up in the text itself ([text_factor_for]). A setting we can't make sense of is
/// taken as normal, and a wild one is held to what a screen can hold.
pub fn zoom_for(scale: f32) -> f32 {
    if scale.is_finite() && scale > 0.0 {
        scale.clamp(0.8, 2.0)
    } else {
        1.0
    }
}

/// How far the layout grows with the text size: past this a 360 point phone would have too few points left for a slider.
pub const LAYOUT_ZOOM_MAX: f32 = 1.5;

/// The zoom of the layout for a text size setting: the setting, but never more than [LAYOUT_ZOOM_MAX].
pub fn layout_zoom_for(scale: f32) -> f32 {
    zoom_for(scale).min(LAYOUT_ZOOM_MAX)
}

/// What the text is made bigger by on top of the layout's zoom, so that layout and text together are the setting
/// (a setting of 2 is a layout of 1.5 and text 4/3 as big).
pub fn text_factor_for(scale: f32) -> f32 {
    zoom_for(scale) / layout_zoom_for(scale)
}

/// The text size a person asked for by hand (`SONOSTUNE_TEXT_SIZE`, for a picture of the largest text without a phone), as the setting
/// Android passes: a number from 0.8 to 2. Something that is not a number is not an answer; a number outside the range is held to it.
pub fn text_size_asked(value: Option<&str>) -> Option<f32> {
    let scale: f32 = value?.trim().parse().ok()?;
    scale.is_finite().then(|| zoom_for(scale))
}

/// The text size setting the phone asks for: normal until Java says otherwise, and always normal on a computer.
pub fn wanted_scale() -> f32 {
    match TEXT_SCALE.load(Ordering::Relaxed) {
        0 => 1.0,
        bits => zoom_for(f32::from_bits(bits)),
    }
}

/// Follow the phone's text size: sets the layout's zoom and the text's own size only when the setting changed since
/// `applied`, so a computer's own zoom keys are left alone.
pub fn follow_text_size(ctx: &egui::Context, applied: &mut f32) {
    let wanted = wanted_scale();
    if (wanted - *applied).abs() > f32::EPSILON {
        ctx.set_zoom_factor(layout_zoom_for(wanted));
        super::theme::set_text_factor(ctx, text_factor_for(wanted));
        *applied = wanted;
    }
}

/// Drawing a phone screen in a narrow window, for the tests of the screens: where a finger can press, how far the
/// screen reaches, and a tap.
#[cfg(test)]
pub(super) mod narrow {
    use eframe::egui;

    /// A phone upright, in points.
    pub const WIDTH: f32 = 360.0;

    pub struct Frame {
        /// Everything that senses a press, in the order it was added.
        pub pressable: Vec<egui::Rect>,
        /// How far the contents reach.
        pub used: egui::Rect,
        /// All the text drawn, one piece after the other.
        pub text: String,
        /// Where each piece of text landed.
        pub texts: Vec<egui::Rect>,
        /// The same texts, each with its place.
        pub words: Vec<(egui::Rect, String)>,
        /// How wide the window was, in points.
        pub width: f32,
        /// The right edge of everything that was drawn (text, boxes, lines), whether or not the window cuts it off.
        pub reach: f32,
        /// The texts that were cut short with "..." because they did not fit (the text in full).
        pub cut: Vec<String>,
        /// Everything that was drawn, in the order of drawing, with its text when it is text.
        pub drawn: Vec<(egui::Rect, Option<String>)>,
        /// What a screen reader is told (only after `Window::context().enable_accesskit()`): every control with its role, name and place.
        pub nodes: Vec<egui::accesskit::Node>,
    }

    pub struct Window {
        ctx: egui::Context,
    }

    impl Window {
        pub fn new() -> Window {
            Self::sized(1.0)
        }

        /// A window for the phone's text size setting `zoom`: the layout's zoom is the caller's business (it draws in
        /// `width / layout_zoom_for(zoom)` points, see [sizes]), the text's own size is made here.
        pub fn sized(zoom: f32) -> Window {
            let ctx = egui::Context::default();
            // the program's own fonts, text sizes and spacing: with egui's defaults every text is another width than on a
            // screen, and a test of the layout says nothing (the fonts take effect from the next pass)
            super::super::theme::install(&ctx);
            ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
            // text you can select senses presses too: only what is made to be pressed is counted
            ctx.global_style_mut(|s| s.interaction.selectable_labels = false);
            super::super::theme::set_text_factor(&ctx, super::text_factor_for(zoom));
            ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
            Window { ctx }
        }

        pub fn context(&self) -> &egui::Context {
            &self.ctx
        }

        /// One frame of the screen in a window [WIDTH] wide, drawn with the phone's spacing, as the window does.
        pub fn frame(&self, events: Vec<egui::Event>, add: &mut dyn FnMut(&mut egui::Ui)) -> Frame {
            self.frame_at(WIDTH, events, add)
        }

        /// The same in a window `width` wide: 180 is what 360 dp is at the largest text size (a zoom of 2).
        pub fn frame_at(&self, width: f32, events: Vec<egui::Event>, add: &mut dyn FnMut(&mut egui::Ui)) -> Frame {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 8000.0))), events, ..Default::default() };
            let mut seen = None;
            let mut out = self.ctx.run_ui(input, |ui| {
                super::touch_spacing(ui.spacing_mut());
                add(ui);
                let layer = ui.layer_id();
                let pressable = ui.ctx().viewport(|v| v.this_pass.widgets.get_layer(layer).filter(|w| w.sense.interactive()).map(|w| w.rect).collect::<Vec<_>>());
                seen = Some(Frame { pressable, used: ui.min_rect(), text: String::new(), texts: Vec::new(), words: Vec::new(), width, reach: f32::MIN, cut: Vec::new(), drawn: Vec::new(), nodes: Vec::new() });
            });
            out.textures_delta.clear();
            let nodes = out.platform_output.accesskit_update.as_ref().map(|u| u.nodes.iter().map(|(_, n)| n.clone()).collect()).unwrap_or_default();
            let text: String = out.shapes.iter().filter_map(|c| if let egui::epaint::Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }).collect::<Vec<_>>().join("\n");
            let texts = out.shapes.iter().filter_map(|c| if let egui::epaint::Shape::Text(t) = &c.shape { Some(t.visual_bounding_rect()) } else { None }).collect();
            let words: Vec<(egui::Rect, String)> = out.shapes.iter().filter_map(|c| if let egui::epaint::Shape::Text(t) = &c.shape { Some((t.visual_bounding_rect(), t.galley.text().to_string())) } else { None }).collect();
            // the page's own ground is as wide as what is on it, so what is on it is what to look at
            let drawn: Vec<(egui::Rect, Option<String>)> = out
                .shapes
                .iter()
                .map(|c| (c.shape.visual_bounding_rect(), if let egui::epaint::Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }))
                .filter(|(r, _)| r.is_finite() && r.width() >= 0.0 && r.height() < 1000.0)
                .collect();
            let reach = drawn.iter().map(|(r, _)| r.right()).fold(f32::MIN, f32::max);
            let cut: Vec<String> = out.shapes.iter().filter_map(|c| if let egui::epaint::Shape::Text(t) = &c.shape { t.galley.elided.then(|| t.galley.text().to_string()) } else { None }).collect();
            seen.map(|f| Frame { text, texts, words, reach, cut, drawn, nodes, ..f }).expect("the frame was drawn")
        }

        /// Press and let go at a point, drawing a frame for each step as a finger does.
        pub fn tap(&self, at: egui::Pos2, add: &mut dyn FnMut(&mut egui::Ui)) {
            let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            self.frame(vec![egui::Event::PointerMoved(at)], add);
            self.frame(vec![button(true)], add);
            self.frame(vec![button(false)], add);
            self.frame(vec![], add);
        }
    }

    /// The margin on both sides of the page (the window's `page`), in points.
    pub const PAGE_MARGIN: f32 = 22.0;

    /// The widths of the window the screens are drawn for, in points: a small phone, a phone, the widest the phone layout gets (one under
    /// `PHONE_MAX_WIDTH`), and the window on a computer when it is first opened.
    pub const WIDTHS: [f32; 4] = [360.0, 400.0, 599.0, 640.0];

    /// The text size settings the screens are drawn for: normal, and the largest.
    pub const ZOOMS: [f32; 2] = [1.0, 2.0];

    /// Every width at every text size: `(the width of the window, the text size, the points left to draw in)`. The layout grows with the
    /// text up to 1.5 and the text takes the rest, so a setting of 2 leaves two thirds of the points (240 of 360), and draws the text
    /// 4/3 as big: make the window with [Window::sized].
    pub fn sizes() -> Vec<(f32, f32, f32)> {
        WIDTHS.iter().flat_map(|w| ZOOMS.iter().map(move |z| (*w, *z, *w / super::layout_zoom_for(*z)))).collect()
    }

    /// Draw a few frames, so sizes that take two passes to settle have settled, and return the last.
    pub fn settled(window: &Window, width: f32, add: &mut dyn FnMut(&mut egui::Ui)) -> Frame {
        let mut frame = window.frame_at(width, vec![], add);
        for _ in 0..3 {
            frame = window.frame_at(width, vec![], add);
        }
        frame
    }

    /// Draw a screen in English and in Dutch, in every window of [sizes], and say what is drawn past the right edge, one line for each
    /// size. Nothing is wrong when this is empty.
    pub fn everywhere(what: &str, add: &mut dyn FnMut(&mut egui::Ui)) -> Vec<String> {
        let mut problems = Vec::new();
        for language in ["en", "nl"] {
            crate::i18n::tests::in_language(language, || {
                for (width, zoom, points) in sizes() {
                    let frame = settled(&Window::sized(zoom), points, add);
                    if let Some(p) = off_the_edge(&frame).or_else(|| cut_label(&frame, points)) {
                        problems.push(format!("{language} {width} (text size {zoom}, {points} points) {what}: {p}"));
                    }
                }
            });
        }
        problems
    }

    /// Say what is wrong with a frame of a phone screen, if anything: a thing too small for a finger, or a screen wider than the window.
    pub fn problem(f: &Frame) -> Option<String> {
        if let Some(r) = f.pressable.iter().find(|r| r.height() < super::TOUCH - 0.5) {
            return Some(format!("{:?} is only {} points tall", r, r.height()));
        }
        off_the_edge(f).or_else(|| overlap(f))
    }

    /// Say if anything was drawn past the right edge of the window, or the page is wider than the window.
    pub fn off_the_edge(f: &Frame) -> Option<String> {
        off_the_edge_within(f, f.width)
    }

    /// The same for a page with a margin: nothing may be drawn past `limit`, the right edge of what is inside the margin.
    pub fn off_the_edge_within(f: &Frame, limit: f32) -> Option<String> {
        // a box or a piece of text drawn past the edge is cut off by the window, so it can't be read or pressed
        if f.reach > limit + 1.5 {
            // what comes after the first one that is too far out is only as wide as the page is by then: that one is the cause
            let first = f.drawn.iter().find(|(r, _)| r.height() > 2.0 && r.right() > limit + 1.5);
            let what = match first {
                Some((_, Some(text))) => format!("the text \"{text}\""),
                Some((r, None)) => format!("a box at {r:?} around {:?}", f.words.iter().filter(|(w, _)| (w.center().y - r.center().y).abs() < 30.0).map(|(_, t)| t.as_str()).take(4).collect::<Vec<_>>()),
                None => "a line".to_string(),
            };
            return Some(format!("{what} is drawn up to {} where the page ends at {limit} (the window is {} wide)", f.reach, f.width));
        }
        if let Some(r) = f.pressable.iter().find(|r| r.right() > limit + 1.5) {
            return Some(format!("{r:?} runs off the edge of the page, which ends at {limit} (the window is {} wide)", f.width));
        }
        if f.used.right() > f.width + 1.5 {
            return Some(format!("the screen reaches {} in a window {} wide", f.used.right(), f.width));
        }
        None
    }

    /// What may be cut short with "...": the titles and names of other people's things, whose length no message can know. Every other text
    /// (a button, a heading, a sentence) has to fit, or wrap.
    const TITLES: [&str; 8] = ["A name that goes", "A favourite with", "Another very long", "Lantern Club", "Marit Okoye", "A room with a name", "Demo room", "Demokamer"];

    /// Say if a text that is not a title or a name was cut short.
    /// A hint in a box as wide as the screen may be cut too, at the largest text size (`points` under 280: 400 dp at layout 1.5): there is no room for more.
    pub fn cut_label(f: &Frame, points: f32) -> Option<String> {
        let hints = [crate::i18n::msg!("window-profiles-name-hint"), crate::i18n::msg!("window-share-name-hint"), crate::i18n::msg!("window-share-paste-hint"), crate::i18n::msg!("window-address-prompt")];
        f.cut
            .iter()
            .find(|t| !TITLES.iter().any(|title| t.to_lowercase().contains(&title.to_lowercase())) && !(points < 280.0 && hints.contains(t)))
            .map(|t| format!("the text \"{t}\" is cut short"))
    }

    /// Say if two texts are printed over each other.
    fn overlap(f: &Frame) -> Option<String> {
        // two texts printed over each other (a sliver of touching edges does not count)
        for (i, a) in f.texts.iter().enumerate() {
            if let Some(b) = f.texts[i + 1..].iter().find(|b| a.shrink(1.5).intersects(b.shrink(1.5))) {
                return Some(format!("texts over each other: {a:?} and {b:?}"));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caps(sub: bool, surrounds: bool, height: bool) -> Capabilities {
        Capabilities { sub, surrounds, height, tv: true, line_in: true, fixed_volume: false }
    }

    #[test]
    fn the_text_size_for_a_picture_is_the_setting_android_passes() {
        assert_eq!(text_size_asked(Some("1.5")), Some(1.5));
        assert_eq!(text_size_asked(Some(" 2 ")), Some(2.0));
        assert_eq!(text_size_asked(Some("0.8")), Some(0.8));
        // held to what a phone allows, the way the real setting is
        assert_eq!(text_size_asked(Some("5")), Some(2.0));
        assert_eq!(text_size_asked(Some("0.1")), Some(0.8));
        // not an answer: the text stays as it is
        assert_eq!(text_size_asked(Some("big")), None);
        assert_eq!(text_size_asked(Some("")), None);
        assert_eq!(text_size_asked(Some("NaN")), None);
        assert_eq!(text_size_asked(Some("inf")), None);
        assert_eq!(text_size_asked(None), None);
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
        assert_eq!(parts(Screen::Room, idle), [Group, NowPlaying, Hud, Volume, Undo, SoundButton, Lists, Profiles, Measurement, Status]);
        // sound is one tap from now playing, and back is one tap from sound
        assert!(parts(Screen::Room, idle).contains(&SoundButton));
        assert_eq!(parts(Screen::Sound, idle), [Back, Eq, Modes, Undo, Status]);
    }

    #[test]
    fn each_list_is_one_tap_from_the_room_screen_and_back_is_one_tap_from_it() {
        use Part::*;
        let idle = Running::default();
        assert!(parts(Screen::Room, idle).contains(&Lists));
        assert_eq!(parts(Screen::Favourites, idle), [Back, FavouritesList, Status]);
        assert_eq!(parts(Screen::Sleep, idle), [Back, SleepTimer, Status]);
        assert_eq!(parts(Screen::Alarms, idle), [Back, AlarmList, Status]);
        assert_eq!(parts(Screen::Queue, idle), [Back, QueueList, Status]);
        // the room screen is not where a list is drawn, and no list shows on the sound screen
        for part in [FavouritesList, SleepTimer, AlarmList, QueueList] {
            assert!(!parts(Screen::Room, idle).contains(&part) && !parts(Screen::Sound, idle).contains(&part));
        }
        // a measurement that is running still takes the window over, from every screen
        let measuring = Running { measuring: true, ..Running::default() };
        for screen in [Screen::Favourites, Screen::Sleep, Screen::Alarms, Screen::Queue] {
            assert_eq!(parts(screen, measuring), [Measurement, Status]);
        }
    }

    #[test]
    fn undo_is_on_the_screen_where_the_sliders_are_and_close_to_the_volume() {
        use Part::*;
        for running in [Running::default(), Running { measuring: false, automatic: true, clock: true }] {
            for screen in [Screen::Room, Screen::Sound] {
                assert!(parts(screen, running).contains(&Undo), "{screen:?}: a change made here is undone from here");
            }
            // on the room screen it comes right after the volume, not at the bottom of the long page
            let room = parts(Screen::Room, running);
            let at = |p: Part| room.iter().position(|x| *x == p).unwrap();
            assert_eq!(at(Undo), at(Volume) + 1);
            // and on the sound screen right after the sliders and the modes
            let sound = parts(Screen::Sound, running);
            assert_eq!(sound.iter().position(|x| *x == Undo), sound.iter().position(|x| *x == Modes).map(|i| i + 1));
        }
        // while a measurement runs, only it is shown: it puts the sound back itself
        assert!(!parts(Screen::Sound, Running { measuring: true, ..Running::default() }).contains(&Undo));
    }

    #[test]
    fn the_phones_back_goes_to_the_room_from_every_screen_that_has_a_back_button() {
        let idle = Running::default();
        for screen in [Screen::Sound, Screen::Favourites, Screen::Sleep, Screen::Alarms, Screen::Queue] {
            assert!(has_back_button(Shell::Phone, screen, idle), "{screen:?} has a BACK button, so Back goes to the room");
        }
        assert!(!has_back_button(Shell::Phone, Screen::Room, idle), "Back on the room screen leaves the app");
        // the same with automatic profiles and clock rules on the room screen
        let busy = Running { measuring: false, automatic: true, clock: true };
        assert!(!has_back_button(Shell::Phone, Screen::Room, busy));
        assert!(has_back_button(Shell::Phone, Screen::Sound, busy));
    }

    #[test]
    fn the_phones_back_leaves_where_there_is_no_back_button_to_press() {
        // a measurement takes the window over: no BACK button, so Back leaves as it did
        let measuring = Running { measuring: true, ..Running::default() };
        for screen in [Screen::Sound, Screen::Favourites, Screen::Alarms] {
            assert!(!has_back_button(Shell::Phone, screen, measuring), "{screen:?}");
        }
        // the phone turned sideways: the wide window has no screens and no BACK button, whatever screen was kept
        assert!(!has_back_button(Shell::Wide, Screen::Sound, Running::default()));
    }

    #[test]
    fn one_back_press_on_the_sound_screen_goes_to_the_room_whatever_the_connection_does() {
        let _one_at_a_time = super::super::back::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use super::super::back;
        let mut nav = Nav::default();
        nav.open_sound();
        // the window turns once (the connection may be lost by then: nothing here reads it) and Back comes in
        assert!(!take_back(&mut nav, Shell::Phone, Running::default(), None));
        assert!(back::press(), "the phone's Back is taken");
        assert!(take_back(&mut nav, Shell::Phone, Running::default(), None));
        assert_eq!(nav.screen(), Screen::Room, "one press is enough");
        // the next press has no screen to go back to: the app leaves, as for any app (once the window has turned and knows it)
        assert!(!take_back(&mut nav, Shell::Phone, Running::default(), None));
        assert!(!back::press(), "Back on the room screen is left to the phone");
        assert!(!take_back(&mut nav, Shell::Phone, Running::default(), None));
        assert_eq!(nav.screen(), Screen::Room);
        back::set_can_go_back(false, None);
    }

    #[test]
    fn a_back_press_that_comes_in_before_the_window_turned_is_still_taken_once_the_screen_is_known() {
        let _one_at_a_time = super::super::back::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use super::super::back;
        let mut nav = Nav::default();
        nav.open_sound();
        // the window turned once and knows the screen has a BACK button; the press comes in; the next turn does the work
        take_back(&mut nav, Shell::Phone, Running::default(), None);
        assert!(back::press());
        // the press waits for the window's next turn
        assert_eq!(nav.screen(), Screen::Sound);
        assert!(take_back(&mut nav, Shell::Phone, Running::default(), None));
        assert_eq!(nav.screen(), Screen::Room);
        // the same on a wide window: it has no screens and no BACK button, so Back is not taken
        nav.open_sound();
        take_back(&mut nav, Shell::Wide, Running::default(), None);
        assert!(!back::press());
        back::set_can_go_back(false, None);
    }

    #[test]
    fn a_list_is_left_out_when_the_speaker_has_nothing_for_it() {
        let all = Offer { favourites: true, sleep: true };
        assert_eq!(lists(all), [Screen::Favourites, Screen::Sleep, Screen::Alarms, Screen::Queue]);
        // the demo has no favourites; nothing playing (or a source that turned the timer down) has no sleep timer
        assert_eq!(lists(Offer { favourites: false, sleep: true }), [Screen::Sleep, Screen::Alarms, Screen::Queue]);
        assert_eq!(lists(Offer { favourites: true, sleep: false }), [Screen::Favourites, Screen::Alarms, Screen::Queue]);
        assert_eq!(lists(Offer::default()), [Screen::Alarms, Screen::Queue]);
    }

    #[test]
    fn opening_a_list_and_going_back_returns_to_the_room_and_turning_keeps_the_place() {
        let mut nav = Nav::default();
        for screen in [Screen::Favourites, Screen::Sleep, Screen::Alarms, Screen::Queue] {
            nav.open(screen);
            assert_eq!(nav.screen(), screen);
            let _ = shell_for(900.0);
            assert_eq!(nav.screen(), screen, "turning the phone leaves the person where they were");
            nav.back();
            assert_eq!(nav.screen(), Screen::Room);
        }
    }

    #[test]
    fn a_picture_can_be_asked_for_each_screen_by_name() {
        assert_eq!(screen_named("sound"), Some(Screen::Sound));
        assert_eq!(screen_named("favourites"), Some(Screen::Favourites));
        assert_eq!(screen_named("sleep"), Some(Screen::Sleep));
        assert_eq!(screen_named("alarms"), Some(Screen::Alarms));
        assert_eq!(screen_named("queue"), Some(Screen::Queue));
        assert_eq!(screen_named("room"), None);
        assert_eq!(screen_named(""), None);
    }

    #[test]
    fn every_list_has_its_own_label_and_hover_text() {
        let screens = [Screen::Favourites, Screen::Sleep, Screen::Alarms, Screen::Queue];
        let labels: Vec<_> = screens.iter().map(|s| list_labels(*s)).collect();
        for (i, (label, tip)) in labels.iter().enumerate() {
            assert!(!label.is_empty() && !tip.is_empty());
            assert!(labels.iter().skip(i + 1).all(|(l, _)| l != label), "two lists share the label {label}");
        }
    }

    #[test]
    fn the_buttons_for_the_lists_speak_the_chosen_language() {
        crate::i18n::tests::in_language("xx", || {
            for s in [Screen::Favourites, Screen::Sleep, Screen::Alarms, Screen::Queue] {
                let (label, tip) = list_labels(s);
                assert!(label.starts_with("xx: ") && tip.starts_with("xx: "), "{label} / {tip}");
            }
        });
    }

    #[test]
    fn a_row_of_buttons_shares_the_width_and_never_spills() {
        assert_eq!(share_width(300.0, 2, 8.0), 146.0);
        assert_eq!(share_width(300.0, 1, 8.0), 300.0);
        assert_eq!(share_width(300.0, 0, 8.0), 0.0);
        assert_eq!(share_width(4.0, 3, 8.0), 0.0, "no room: nothing, not a negative width");
        for avail in [136.0, 200.0, 360.0] {
            assert!(2.0 * share_width(avail, 2, 8.0) + 8.0 <= avail.max(8.0));
        }
    }

    #[test]
    fn a_list_button_is_as_wide_as_asked_whatever_its_text_and_the_text_starts_at_the_left() {
        let long = "A text that is much too long for a button on any phone screen, and then some more";
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| {
            list_button(ui, "short", 300.0, false);
            list_button(ui, long, 300.0, true);
            wide_button(ui, "Mid length");
            button_of_width(ui, long, 140.0, false);
        });
        assert_eq!(frame.pressable.len(), 4);
        for (i, want) in [300.0, 300.0, frame.pressable[2].width(), 140.0].into_iter().enumerate() {
            assert!((frame.pressable[i].width() - want).abs() < 0.5, "button {i} is {} wide, not {want}", frame.pressable[i].width());
        }
        assert_eq!(narrow::problem(&frame), None);
        // a text that does not fit ends in "...": it never reaches past its button
        for (i, (word, _)) in frame.words.iter().enumerate() {
            assert!(word.right() <= frame.pressable[i].right() + 0.5, "{word:?} runs out of its button {:?}", frame.pressable[i]);
        }
        // the three list buttons start their text at the same place; the centred one does not have to
        let starts: Vec<f32> = frame.words[..3].iter().map(|(r, _)| r.left() - frame.pressable[0].left()).collect();
        assert!(starts.iter().all(|x| (x - starts[0]).abs() < 0.5), "{starts:?}");
    }

    #[test]
    fn the_buttons_for_a_row_and_the_whole_width_are_as_tall_as_a_finger() {
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| {
            wide_button(ui, "one");
            let half = share_width(ui.available_width(), 2, ui.spacing().item_spacing.x);
            ui.horizontal(|ui| {
                button_of_width(ui, "two", half, false);
                button_of_width(ui, "three", half, true);
            });
        });
        assert_eq!(frame.pressable.len(), 3);
        assert_eq!(narrow::problem(&frame), None);
        assert!(frame.pressable.iter().all(|r| r.height() >= TOUCH));
        // a screen that is too wide is noticed
        let wide = narrow::Frame { pressable: vec![], used: egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(500.0, 10.0)), text: String::new(), texts: vec![], words: vec![], width: narrow::WIDTH, reach: 500.0, cut: vec![], drawn: vec![], nodes: vec![] };
        assert!(narrow::problem(&wide).is_some());
        let small = narrow::Frame { pressable: vec![egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(100.0, 30.0))], used: egui::Rect::NOTHING, text: String::new(), texts: vec![], words: vec![], width: narrow::WIDTH, reach: 130.0, cut: vec![], drawn: vec![], nodes: vec![] };
        assert!(narrow::problem(&small).is_some());
    }

    #[test]
    fn automatic_profiles_can_be_switched_off_while_they_are_on() {
        use Part::*;
        let auto = Running { measuring: false, automatic: true, clock: false };
        assert_eq!(parts(Screen::Room, auto), [Group, NowPlaying, Hud, Volume, Undo, SoundButton, Lists, Profiles, Automatic, Measurement, Status]);
        // off: no switch on the phone, nothing to stop
        assert!(!parts(Screen::Room, Running::default()).contains(&Automatic));
        // the sound screen is only sound
        assert!(!parts(Screen::Sound, auto).contains(&Automatic));
    }

    #[test]
    fn clock_rules_are_on_the_room_screen_only_where_the_phone_has_alarms() {
        use Part::*;
        let clock = Running { measuring: false, automatic: false, clock: true };
        assert_eq!(parts(Screen::Room, clock), [Group, NowPlaying, Hud, Volume, Undo, SoundButton, Lists, Profiles, Clock, Measurement, Status]);
        let both = Running { measuring: false, automatic: true, clock: true };
        assert_eq!(parts(Screen::Room, both), [Group, NowPlaying, Hud, Volume, Undo, SoundButton, Lists, Profiles, Automatic, Clock, Measurement, Status]);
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
        assert_eq!(wanted_scale(), 1.0, "a computer never hears from Java");
        set_text_scale(1.5);
        assert_eq!(wanted_scale(), 1.5);
        set_text_scale(f32::NAN);
        assert_eq!(wanted_scale(), 1.0);
        set_text_scale(1.0);
        assert_eq!(wanted_scale(), 1.0);
    }

    #[test]
    fn the_layout_stops_growing_at_one_and_a_half_and_the_text_takes_the_rest() {
        assert_eq!(layout_zoom_for(1.0), 1.0);
        assert_eq!(layout_zoom_for(1.3), 1.3);
        assert_eq!(layout_zoom_for(1.5), 1.5);
        assert_eq!(layout_zoom_for(2.0), 1.5, "the layout is held at 1.5");
        assert_eq!(layout_zoom_for(9.0), 1.5);
        assert_eq!(layout_zoom_for(0.1), 0.8);
        for (scale, text) in [(1.0, 1.0), (1.3, 1.0), (1.5, 1.0), (2.0, 4.0 / 3.0)] {
            assert!((text_factor_for(scale) - text).abs() < 1e-6, "{scale}");
            // layout and text together are what the person asked for
            assert!((layout_zoom_for(scale) * text_factor_for(scale) - zoom_for(scale)).abs() < 1e-6, "{scale}");
        }
        // 360 dp at the largest text is 240 points wide, not 180
        assert_eq!(360.0 / layout_zoom_for(2.0), 240.0);
    }

    #[test]
    fn the_text_factor_makes_the_text_wider_and_leaves_a_factor_of_one_alone() {
        let width = |factor: f32| {
            let window = narrow::Window::sized(1.0);
            super::super::theme::set_text_factor(window.context(), factor);
            // the fonts take effect from the next pass
            window.frame(vec![], &mut |ui| drop(ui.label("A sentence to measure")));
            let frame = window.frame(vec![], &mut |ui| drop(ui.label("A sentence to measure")));
            frame.texts[0].width()
        };
        let (one, big) = (width(1.0), width(4.0 / 3.0));
        assert!((big / one - 4.0 / 3.0).abs() < 0.02, "{one} then {big}");
    }
}
