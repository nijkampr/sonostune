//! The look: ink and paper, one blue used sparingly, 1px hairlines, square corners, no shadows,
//! no gradients. Three voices: Archivo expanded for the big stuff, Inter for
//! reading, JetBrains Mono uppercase for labels and numbers.
//!
//! Fonts are embedded (SIL OFL 1.1, licences in assets/fonts/).

use std::sync::Arc;

use eframe::egui::{
    self, epaint::text::{FontTweak, VariationCoords}, Color32, CornerRadius, FontData, FontDefinitions, FontFamily,
    FontId, RichText, Shadow, Stroke, TextStyle,
};

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub const INK: Color32 = rgb(0x0A, 0x0B, 0x0D);
pub const INK_2: Color32 = rgb(0x12, 0x14, 0x17);
pub const LINE: Color32 = rgb(0x23, 0x26, 0x2B);
pub const PAPER: Color32 = rgb(0xF2, 0xF3, 0xF5);
pub const MUTED: Color32 = rgb(0x8A, 0x90, 0x99);
/// The accent. Scarce on purpose: live state, the thing you can press, a real measurement.
pub const ACCENT: Color32 = rgb(0x4D, 0xD6, 0xFF);
/// A warning: the amber the plots already use for a curve. Always with words, never the colour alone (a low battery that is not charging).
pub const WARN: Color32 = rgb(0xFF, 0xB4, 0x4D);
/// The accent for large fills.
pub const ACCENT_DEEP: Color32 = rgb(0x1E, 0x7F, 0xA6);
/// Between LINE and MUTED: hover rails, old curves.
pub const DIM: Color32 = rgb(0x3A, 0x3F, 0x47);
/// The line of a control whose outline or rail is its only edge (a slider's rail, a choice, a button on the phone). LINE (1.30 to 1)
/// and DIM (1.86 to 1) are too faint on INK for that; this is 3.40 to 1, and 3.18 to 1 on INK_2, over the 3 to 1 a control needs.
pub const EDGE: Color32 = rgb(0x5F, 0x66, 0x70);

pub fn display() -> FontFamily {
    FontFamily::Name("display".into())
}

pub fn install(ctx: &egui::Context) {
    install_at(ctx, 1.0);
    set_text_style(ctx);
}

/// Draw every text `factor` times as big, with the layout as it is (the phone's text size beyond what the layout grows
/// with, see `phone::text_factor_for`). It is done in the fonts, so no size in the code has to know about it, and a window
/// with factor 1 is exactly what it was.
pub fn set_text_factor(ctx: &egui::Context, factor: f32) {
    install_at(ctx, factor);
}

fn install_at(ctx: &egui::Context, factor: f32) {
    let mut fonts = FontDefinitions::default();
    // Archivo at 125% width, weight 900
    let archivo = FontData::from_static(include_bytes!("../../../assets/fonts/Archivo-Variable.ttf")).tweak(FontTweak {
        coords: VariationCoords::new([("wdth", 125.0), ("wght", 900.0)]),
        ..Default::default()
    });
    fonts.font_data.insert("archivo".into(), Arc::new(archivo));
    fonts
        .font_data
        .insert("inter".into(), Arc::new(FontData::from_static(include_bytes!("../../../assets/fonts/Inter-Regular.ttf"))));
    fonts.font_data.insert(
        "jetbrains-mono".into(),
        Arc::new(FontData::from_static(include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf"))),
    );
    // In front of egui's own fonts, not instead of them: those stay as fallbacks
    // for whatever a track title throws at us (emoji, CJK, symbols).
    fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "inter".into());
    fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "jetbrains-mono".into());
    let mut disp = vec!["archivo".to_string()];
    disp.extend(fonts.families[&FontFamily::Proportional].iter().cloned());
    fonts.families.insert(display(), disp);
    if (factor - 1.0).abs() > f32::EPSILON {
        for data in fonts.font_data.values_mut() {
            let mut scaled = (**data).clone();
            scaled.tweak.scale *= factor;
            *data = Arc::new(scaled);
        }
    }
    ctx.set_fonts(fonts);
}

fn set_text_style(ctx: &egui::Context) {
    // always dark, whatever macOS is doing
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.style_mut_of(egui::Theme::Dark, |s| {
        s.text_styles = [
            (TextStyle::Small, FontId::monospace(10.5)),
            (TextStyle::Body, FontId::proportional(14.0)),
            (TextStyle::Monospace, FontId::monospace(12.0)),
            (TextStyle::Button, FontId::monospace(12.0)),
            (TextStyle::Heading, FontId::new(22.0, display())),
        ]
        .into();
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(12.0, 6.0);
        s.spacing.slider_rail_height = 2.0;
        s.spacing.interact_size.y = 26.0;
        s.visuals = visuals();
    });
}

fn visuals() -> egui::Visuals {
    let mut v = egui::Visuals::dark();
    let r2 = CornerRadius::same(2);
    v.panel_fill = INK;
    v.window_fill = INK_2;
    v.window_stroke = Stroke::new(1.0, LINE);
    v.extreme_bg_color = INK_2;
    v.faint_bg_color = INK_2;
    v.window_corner_radius = r2;
    v.menu_corner_radius = r2;
    v.window_shadow = Shadow::NONE;
    v.popup_shadow = Shadow::NONE;
    v.selection.bg_fill = ACCENT_DEEP;
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.hyperlink_color = ACCENT;
    v.handle_shape = egui::style::HandleShape::Rect { aspect_ratio: 0.5 };
    v.slider_trailing_fill = false;

    let w = &mut v.widgets;
    // labels, hairlines
    w.noninteractive.bg_fill = INK_2;
    w.noninteractive.weak_bg_fill = INK_2;
    w.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    w.noninteractive.fg_stroke = Stroke::new(1.0, PAPER);
    // at rest: rails are LINE, buttons are outlines
    w.inactive.bg_fill = LINE;
    w.inactive.weak_bg_fill = INK;
    w.inactive.bg_stroke = Stroke::new(1.0, LINE);
    w.inactive.fg_stroke = Stroke::new(1.0, PAPER);
    // hover: the outline wakes up, nothing grows
    w.hovered.bg_fill = DIM;
    w.hovered.weak_bg_fill = INK_2;
    w.hovered.bg_stroke = Stroke::new(1.0, MUTED);
    w.hovered.fg_stroke = Stroke::new(1.0, PAPER);
    // pressed / dragging: the accent
    w.active.bg_fill = ACCENT;
    w.active.weak_bg_fill = INK_2;
    w.active.bg_stroke = Stroke::new(1.0, ACCENT);
    w.active.fg_stroke = Stroke::new(1.0, PAPER);
    w.open = w.hovered;
    for s in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        s.corner_radius = r2;
        s.expansion = 0.0;
    }
    v
}

/// Labels: JetBrains Mono, uppercase, +0.08em letter spacing, muted.
pub fn mono(text: impl AsRef<str>) -> RichText {
    mono_sized(text, 11.0)
}

pub fn mono_sized(text: impl AsRef<str>, size: f32) -> RichText {
    RichText::new(text.as_ref().to_uppercase())
        .family(FontFamily::Monospace)
        .size(size)
        .extra_letter_spacing(size * 0.08)
        .color(MUTED)
}

/// A full sentence: Inter in capitals and small letters, muted. The label font (`mono`) is for short labels, buttons and
/// values; anything a person reads as a sentence uses this, so it reads the same on a phone and on a computer.
pub fn prose(text: impl AsRef<str>) -> RichText {
    prose_sized(text, 13.0)
}

pub fn prose_sized(text: impl AsRef<str>, size: f32) -> RichText {
    RichText::new(capitalised(text.as_ref())).family(FontFamily::Proportional).size(size).color(MUTED)
}

/// The text with its first letter a capital. Many messages are written in small letters because the label font shows
/// everything in capitals; a sentence in the text font starts with a capital, whatever message it comes from.
pub fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// Headlines: Archivo expanded, weight 900, uppercase, tight.
pub fn big(text: impl AsRef<str>, size: f32) -> RichText {
    RichText::new(text.as_ref().to_uppercase())
        .family(display())
        .size(size)
        .extra_letter_spacing(-size * 0.02)
        .color(PAPER)
}

/// The size for a heading of Archivo that is as big as it can be, from `size` down to `least`, and still has its longest word in `width` (a
/// word is never broken in two). The bool says whether it does: when even `least` is too big, the caller cuts that word short with "...".
pub(super) fn heading_size(ui: &egui::Ui, text: &str, size: f32, least: f32, width: f32) -> (f32, bool) {
    let mut at = size;
    loop {
        let widest = text.split_whitespace().map(|w| width_of(ui, big(w, at))).fold(0.0, f32::max);
        // room for the space after the widest word too: when the word fills the line, egui puts the space on a line of its own,
        // which shows as an empty line in the heading
        let space = if text.split_whitespace().nth(1).is_some() { width_of(ui, big("\u{a0}", at)) } else { 0.0 };
        if widest + space <= width {
            return (at, true);
        }
        if at <= least {
            return (least, false);
        }
        at = (at - 1.0).max(least);
    }
}

/// How wide a text is when it is not wrapped.
pub(super) fn width_of(ui: &egui::Ui, text: RichText) -> f32 {
    egui::WidgetText::from(text).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, TextStyle::Body).size().x
}

/// What `heading` drew: the arrow of a part that folds (if it has one) and the title.
struct Heading {
    arrow: Option<egui::Response>,
    title: egui::Response,
}

/// The line every heading is drawn with: the title, an arrow in front of it when `fold` says the part folds (`Some(open)`),
/// and a text on the right. When the title and the text do not both fit on the line, the text goes on a line of its own
/// below the title and wraps there; a title that is too long wraps too. Nothing is wider than the line, so nothing pushes the
/// right edge of the screen out or lands on top of another text.
fn heading(ui: &mut egui::Ui, fold: Option<bool>, title: &str, right: Option<RichText>, title_sense: egui::Sense) -> Heading {
    let gap = ui.spacing().item_spacing.x;
    let lead = if fold.is_some() { ARROW + gap } else { 0.0 };
    let side_by_side = right.as_ref().is_none_or(|r| lead + width_of(ui, mono(title)) + 2.0 * gap + width_of(ui, r.clone()) <= ui.available_width());
    let mut arrow = None;
    let mut name = None;
    let mut show_title = |ui: &mut egui::Ui| {
        if let Some(open) = fold {
            let (rect, response) = ui.allocate_exact_size(egui::vec2(ARROW, ARROW), egui::Sense::click());
            egui::collapsing_header::paint_default_icon(ui, if open { 1.0 } else { 0.0 }, &response.clone().with_new_rect(rect));
            arrow = Some(response);
        }
        name = Some(ui.add(egui::Label::new(mono(title)).wrap().sense(title_sense)));
    };
    // a heading that only names a part is as tall as a line of text, also on the phone where every control is 48: the empty band of a touch
    // sized row above and below it made a large gap after it. One that folds is pressed, and keeps the room for a finger.
    let line = if fold.is_none() { ui.spacing().interact_size.y.min(26.0) } else { ui.spacing().interact_size.y };
    if side_by_side {
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size.y = line;
            show_title(ui);
            if let Some(r) = right {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(r);
                });
            }
        });
    } else {
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size.y = line;
            show_title(ui);
        });
        if let Some(r) = right {
            ui.add(egui::Label::new(r).wrap());
        }
    }
    Heading { arrow, title: name.expect("the title was drawn") }
}

/// The width of the arrow in front of a title that folds.
const ARROW: f32 = 14.0;

/// The next section head is the first thing in its block (the top of a tab): it has no hairline over it and no space before it.
pub fn first_section(ui: &egui::Ui) {
    ui.data_mut(|d| d.insert_temp(egui::Id::NULL.with("first-section"), true));
}

/// Is the section head about to be drawn the first one (see [first_section])? Taken once.
fn is_first_section(ui: &egui::Ui) -> bool {
    let key = egui::Id::NULL.with("first-section");
    ui.data_mut(|d| d.remove_temp::<bool>(key)).unwrap_or(false)
}

/// A section head: a plain label on a hairline.
pub fn section(ui: &mut egui::Ui, title: &str, right: Option<RichText>) {
    if !is_first_section(ui) {
        ui.add_space(14.0);
        hairline(ui);
        ui.add_space(8.0);
    }
    heading(ui, None, title, right, egui::Sense::hover());
    ui.add_space(6.0);
}

/// A section heading that leaves exactly `below` points under it (`section` leaves its own 6 and the spacing of the page): for a block whose
/// first row has room of its own at the top.
pub fn section_with_gap(ui: &mut egui::Ui, title: &str, right: Option<RichText>, below: f32) {
    if !is_first_section(ui) {
        ui.add_space(14.0);
        hairline(ui);
        ui.add_space(8.0);
    }
    let between = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, 0.0);
    heading(ui, None, title, right, egui::Sense::hover());
    ui.spacing_mut().item_spacing.y = between;
    ui.add_space(below);
}

pub fn hairline(ui: &mut egui::Ui) {
    let r = ui.available_rect_before_wrap();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(r.width(), 1.0), egui::Sense::hover());
    ui.painter().hline(rect.x_range(), rect.center().y, Stroke::new(1.0, LINE));
}

/// The room a button made by `toggle` or `primary` with this label takes on a row, and the space before it. A box that shares the row
/// with it is as wide as what is left, so a longer label (in Dutch, say) does not push the row past the edge.
pub fn button_room(ui: &egui::Ui, label: &str) -> f32 {
    width_of(ui, mono_sized(label, 11.5)) + 2.0 * ui.spacing().button_padding.x + ui.spacing().item_spacing.x
}

/// A box for a time of day (`21:00`), wide enough for the whole time and not only for its first characters, whatever the padding
/// of a phone makes of the box. The time is centred in the box when the box is taller than the text.
pub fn time_box(ui: &mut egui::Ui, time: &mut String, hint: &str) -> egui::Response {
    // the widest digits, since the digits of a font are not all as wide as each other
    let width = ["00:00", "08:08", "23:59"].iter().map(|t| width_of(ui, RichText::new(*t))).fold(0.0, f32::max) + 2.0 * ui.spacing().button_padding.x + 8.0;
    ui.add(line_edit(time).kind(super::field::Kind::Time).hint_text(hint).desired_width(width))
}

/// A box for one line of text. The text sits in the middle of the box, whatever its height: on a phone every box is as tall as a finger,
/// and without this the text sticks to the top of it. Every one-line box in the window is made here.
pub fn line_edit(text: &mut String) -> super::field::Line<'_> {
    super::field::Line::new(text)
}

/// How wide a one-line box has to be to show its hint whole.
pub fn hint_room(ui: &egui::Ui, hint: &str) -> f32 {
    // the box has the padding of a button on both sides
    width_of(ui, RichText::new(hint)) + 2.0 * ui.spacing().button_padding.x + 8.0
}

/// A one-line box with a hint, in a row that wraps (`horizontal_wrapped`): `wanted` wide, but wide enough for its hint and no wider than
/// `row` (the width of a whole row). It starts a row of its own when what is left of this one is too little, so its hint is never cut short.
pub fn hinted_edit(ui: &mut egui::Ui, text: &mut String, hint: &str, wanted: f32, row: f32) -> egui::Response {
    let width = wanted.max(hint_room(ui, hint)).min(row);
    if ui.available_width() < width {
        ui.end_row();
    }
    ui.add(line_edit(text).hint_text(hint).desired_width(width))
}

/// The text next to a check box: one look for all of them. It is a sentence or a name, so it is in the text font with a capital
/// letter, like every other sentence (see `prose`), and in the colour of a button's text.
#[cfg(any(feature = "measure", test))]
pub fn checkbox_text(text: impl AsRef<str>) -> RichText {
    prose_sized(text, 13.0).color(PAPER)
}

/// An outlined mono button; `on` lights it in the accent.
pub fn toggle(ui: &mut egui::Ui, label: &str, on: bool) -> egui::Response {
    let text = mono_sized(label, 11.5).color(if on { ACCENT } else { PAPER });
    let mut b = egui::Button::new(text).fill(INK).corner_radius(2);
    if on {
        b = b.stroke(Stroke::new(1.0, ACCENT));
    }
    ui.add(b)
}

/// A choice that is picked or not, in white and grey: blue means "this is playing" on the phone's screens, so a picked choice there is white.
pub fn choice(ui: &mut egui::Ui, label: &str, on: bool) -> egui::Response {
    let text = mono_sized(label, 11.5).color(if on { PAPER } else { MUTED });
    let mut b = egui::Button::new(text).fill(INK).corner_radius(2);
    if on {
        b = b.stroke(Stroke::new(1.0, PAPER));
    }
    ui.add(b)
}

/// The accent button. `solid` fills it (for the one thing that makes noise).
pub fn primary(ui: &mut egui::Ui, label: &str, solid: bool) -> egui::Response {
    let text = mono_sized(label, 11.5).color(if solid { INK } else { ACCENT });
    ui.add(
        egui::Button::new(text)
            .fill(if solid { ACCENT } else { INK })
            .stroke(Stroke::new(1.0, ACCENT))
            .corner_radius(2)
            .min_size(egui::vec2(0.0, 30.0)),
    )
}

fn fold_id(key: &str) -> egui::Id {
    egui::Id::unique(("folded", key))
}

/// Is the part with this key open? Every folded part starts closed, and stays as the person left it while the window is open.
pub fn is_open(ctx: &egui::Context, key: &str) -> bool {
    ctx.data(|d| d.get_temp::<bool>(fold_id(key))).unwrap_or(false)
}

pub fn set_open(ctx: &egui::Context, key: &str, open: bool) {
    ctx.data_mut(|d| d.insert_temp(fold_id(key), open));
}

/// The arrow and the title of a part that folds away, with the room for `right` at the end of the line. True when it is open.
fn fold_row(ui: &mut egui::Ui, key: &str, title: &str, right: Option<RichText>) -> bool {
    let open = is_open(ui.ctx(), key);
    let head = heading(ui, Some(open), title, right, egui::Sense::click());
    let name = head.title.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(crate::i18n::msg!("window-fold-tip"));
    let flip = head.arrow.is_some_and(|a| a.clicked()) || name.clicked();
    if flip {
        set_open(ui.ctx(), key, !open);
    }
    open != flip
}

/// A section head like `section`, but the part below it is folded away until the head is pressed. Draw the part only when
/// this says it is open.
pub fn folded(ui: &mut egui::Ui, key: &str, title: &str, right: Option<RichText>) -> bool {
    ui.add_space(14.0);
    hairline(ui);
    ui.add_space(8.0);
    let open = fold_row(ui, key, title, right);
    ui.add_space(6.0);
    open
}

/// The same for a part inside a section: only a small line, no hairline.
pub fn folded_line(ui: &mut egui::Ui, key: &str, title: &str) -> bool {
    ui.add_space(6.0);
    fold_row(ui, key, title, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Draw `folded` once in a bare context and say whether it came out open.
    fn drawn(ctx: &egui::Context, key: &str) -> bool {
        let mut open = None;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            open = Some(folded(ui, key, "title", None));
        });
        out.textures_delta.clear();
        open.unwrap()
    }

    #[test]
    fn a_folded_part_starts_closed_and_stays_as_it_was_left() {
        let ctx = egui::Context::default();
        assert!(!drawn(&ctx, "alarms"), "closed until someone opens it");
        set_open(&ctx, "alarms", true);
        assert!(drawn(&ctx, "alarms"));
        assert!(!drawn(&ctx, "history"), "each part has its own state");
        set_open(&ctx, "alarms", false);
        assert!(!drawn(&ctx, "alarms"));
    }

    use crate::i18n::tests::in_language;
    use crate::ui::gui::phone::narrow;

    fn blue_in(draw: impl FnOnce(&mut egui::Ui)) -> bool {
        fn uses(s: &egui::epaint::Shape) -> bool {
            use egui::epaint::Shape;
            match s {
                Shape::Rect(r) => r.fill == ACCENT || r.stroke.color == ACCENT,
                Shape::Text(t) => t.galley.job.sections.iter().any(|x| x.format.color == ACCENT),
                Shape::Vec(v) => v.iter().any(uses),
                _ => false,
            }
        }
        let ctx = egui::Context::default();
        let mut draw = Some(draw);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| (draw.take().unwrap())(ui));
        out.textures_delta.clear();
        out.shapes.iter().any(|c| uses(&c.shape))
    }

    #[test]
    fn a_picked_choice_on_the_phone_is_white_and_the_old_toggle_is_still_blue() {
        assert!(!blue_in(|ui| {
            choice(ui, "30 min", true);
            choice(ui, "1 hour", false);
        }), "white, not blue: blue means playing");
        assert!(blue_in(|ui| {
            toggle(ui, "30 min", true);
        }), "the computer's toggle is as it was");
    }

    #[test]
    fn the_text_of_a_box_sits_in_the_middle_of_a_box_as_tall_as_a_finger() {
        let window = narrow::Window::new();
        // an empty box shows its hint, which is what a person sees in a new alarm or a new profile
        let (mut text, mut plain) = (String::new(), String::new());
        let frame = window.frame(vec![], &mut |ui| {
            ui.add(line_edit(&mut text).hint_text("07:30").min_size(egui::vec2(200.0, 48.0)));
            // what egui does by itself, to show the test can tell
            ui.add(egui::TextEdit::singleline(&mut plain).hint_text("07:30").min_size(egui::vec2(200.0, 48.0)));
        });
        assert_eq!(frame.pressable.len(), 2);
        // the hint of each box (the box itself has no text)
        let hints: Vec<egui::Rect> = frame.words.iter().filter(|(_, t)| t == "07:30").map(|(r, _)| *r).collect();
        assert_eq!(hints.len(), 2, "{:?}", frame.words);
        let off = |i: usize| (hints[i].center().y - frame.pressable[i].center().y).abs();
        assert!(off(0) < 2.0, "the text is {} points off the middle of the box", off(0));
        assert!(off(1) > 6.0, "egui's own box leaves the text at the top: {}", off(1));
    }

    #[test]
    fn the_text_of_every_check_box_is_a_sentence_in_the_text_font_with_a_capital() {
        let window = narrow::Window::new();
        let (mut on, mut off) = (true, false);
        let frame = window.frame(vec![], &mut |ui| {
            ui.checkbox(&mut on, checkbox_text("fade out over the last 5 min"));
            ui.checkbox(&mut off, checkbox_text("start soft, over 10 min"));
        });
        // the label font would print capitals: "FADE OUT OVER"
        assert!(frame.text.contains("Fade out over the last 5 min") && frame.text.contains("Start soft, over 10 min"), "{}", frame.text);
        assert_eq!(checkbox_text("x").text(), "X");
    }

    /// Every one-line box and every check box of the window is made in this file's two functions: a box made by hand has its text at
    /// the top of the box on a phone, and a check box with its own text is in another look than the others.
    #[test]
    fn no_screen_makes_its_own_one_line_box_or_check_box() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui/gui");
        let mut found = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "rs") || path.file_name().is_some_and(|n| n == "theme.rs" || n == "field.rs") {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            // the tests of a file may draw what they like
            let code = source.split("#[cfg(test)]\nmod tests").next().unwrap_or_default();
            for (n, line) in code.lines().enumerate() {
                let own_box = line.contains("TextEdit::singleline(");
                let own_check = (line.contains("Checkbox::new(") || line.contains(".checkbox(")) && !line.contains("checkbox_text(");
                if !line.trim_start().starts_with("//") && (own_box || own_check) {
                    found.push(format!("{}:{}", path.file_name().unwrap().to_string_lossy(), n + 1));
                }
            }
        }
        assert!(found.is_empty(), "use theme::line_edit and theme::checkbox_text instead: {found:?}");
    }

    const RIGHT: &str = "Which sounds better, without knowing which is which";

    /// A heading, one frame at phone width. `fold` draws it as a part that folds.
    fn heading_frame(title: &str, right: Option<&str>, fold: bool) -> narrow::Frame {
        let window = narrow::Window::new();
        let mut frame = window.frame(vec![], &mut |ui| {
            let right = right.map(prose);
            if fold {
                folded(ui, "heading-test", title, right);
            } else {
                section(ui, title, right);
            }
        });
        // a heading is a line of text, not a button: the size of a finger is not asked of it
        frame.pressable.clear();
        frame
    }

    #[test]
    fn a_heading_with_a_long_text_on_the_right_puts_it_on_its_own_line() {
        for fold in [false, true] {
            let frame = heading_frame("blind test", Some(RIGHT), fold);
            assert_eq!(narrow::problem(&frame), None, "fold {fold}");
            assert!(frame.text.contains(RIGHT), "the text is there, whole: {}", frame.text);
            // the title and the text are on two lines, not side by side
            let (title, right) = (frame.texts[0], frame.texts[1]);
            assert!(right.top() >= title.bottom() - 1.0, "{title:?} {right:?}");
        }
    }

    #[test]
    fn a_heading_with_a_short_text_keeps_it_on_the_right_of_the_same_line() {
        let frame = heading_frame("eq", Some("0 = flat"), false);
        assert_eq!(narrow::problem(&frame), None);
        let (title, right) = (frame.texts[0], frame.texts[1]);
        assert!(right.left() > title.right() && (right.center().y - title.center().y).abs() < 2.0, "{title:?} {right:?}");
        assert!(right.right() > narrow::WIDTH - 40.0, "pushed to the right edge: {right:?}");
    }

    #[test]
    fn a_heading_that_is_too_long_wraps_and_stays_inside() {
        let long = "share a profile (copies its text and shows a code) and a lot more words after it";
        for fold in [false, true] {
            let frame = heading_frame(long, None, fold);
            assert_eq!(narrow::problem(&frame), None, "fold {fold}");
            assert!(frame.used.right() <= narrow::WIDTH);
        }
    }

    #[test]
    fn every_heading_of_the_window_fits_a_phone_in_english_and_in_dutch() {
        // the real titles with the real texts beside them; Dutch is longer
        use crate::i18n::msg;
        for lang in ["en", "nl"] {
            in_language(lang, || {
                let pairs = [
                    (msg!("window-section-blind"), Some(msg!("window-blind-what"))),
                    (msg!("window-section-seats"), Some(msg!("window-seats-what"))),
                    (msg!("window-section-measure"), Some(msg!("window-measure-what-changed"))),
                    (msg!("window-section-profiles"), Some(msg!("window-profiles-undo"))),
                    (msg!("window-section-eq"), Some(msg!("window-eq-flat"))),
                    (msg!("window-section-music"), Some(msg!("window-music-on-network"))),
                    (msg!("window-section-favourites"), Some(msg!("window-favourites-source"))),
                    (msg!("window-section-auto"), None),
                ];
                for (title, right) in pairs {
                    for fold in [false, true] {
                        let frame = heading_frame(&title, right.as_deref(), fold);
                        assert_eq!(narrow::problem(&frame), None, "{lang} {title} {right:?} fold {fold}");
                    }
                }
            });
        }
    }

    #[test]
    fn a_time_box_is_wide_enough_for_the_whole_time_on_a_phone() {
        let window = narrow::Window::new();
        let (mut from, mut to) = ("21:30".to_string(), String::new());
        let frame = window.frame(vec![], &mut |ui| {
            ui.horizontal(|ui| {
                time_box(ui, &mut from, "21:00");
                time_box(ui, &mut to, "23:00");
            });
        });
        assert_eq!(narrow::problem(&frame), None);
        assert!(frame.text.contains("21:30") && frame.text.contains("23:00"), "{}", frame.text);
        assert!(!frame.text.contains('…') && !frame.text.contains("..."), "cut off: {}", frame.text);
        // the box is wider than the five characters inside it, the margins included
        let (box1, text1) = (frame.pressable[0], frame.texts[0]);
        assert!(box1.width() >= text1.width() + 16.0, "{box1:?} {text1:?}");
    }

    #[test]
    fn a_time_box_shows_03_00_in_full_and_the_row_fits_at_the_largest_text_size() {
        use crate::i18n::msg;
        for lang in ["en", "nl"] {
            in_language(lang, || {
                for (width, zoom) in [(360.0, 1.0), (240.0, 2.0)] {
                    let window = narrow::Window::sized(zoom);
                    let (mut from, mut to) = ("03:00".to_string(), "23:59".to_string());
                    let frame = window.frame_at(width, vec![], &mut |ui| {
                        // the row of the phone's clock rule form
                        ui.horizontal_wrapped(|ui| {
                            ui.label(mono(msg!("window-auto-between")));
                            time_box(ui, &mut from, "21:00");
                            ui.label(mono(msg!("window-auto-and")));
                            time_box(ui, &mut to, "23:00");
                        });
                    });
                    assert!(frame.text.contains("03:00") && frame.text.contains("23:59"), "{lang} {width}: {}", frame.text);
                    assert!(frame.used.right() <= width + 0.5, "{lang} {width}: reaches {}", frame.used.right());
                    assert!(frame.texts.iter().all(|t| t.right() <= width + 0.5), "{lang} {width}: a text leaves the window");
                    for (i, a) in frame.texts.iter().enumerate() {
                        assert!(!frame.texts[i + 1..].iter().any(|b| a.shrink(1.5).intersects(b.shrink(1.5))), "{lang} {width}: texts over each other");
                    }
                }
            });
        }
        // an empty box shows its hint in full too
        let window = narrow::Window::new();
        let mut empty = String::new();
        let frame = window.frame_at(180.0, vec![], &mut |ui| {
            time_box(ui, &mut empty, "03:00");
        });
        assert!(frame.text.contains("03:00"), "{}", frame.text);
    }

    #[test]
    fn a_sentence_starts_with_a_capital_in_the_text_font_and_is_not_all_capitals() {
        assert_eq!(capitalised("can't read the queue right now."), "Can't read the queue right now.");
        assert_eq!(capitalised("Already fine"), "Already fine");
        assert_eq!(capitalised("3 rooms"), "3 rooms");
        assert_eq!(capitalised("élan"), "Élan");
        assert_eq!(capitalised(""), "");
        assert_eq!(prose("put back the sound").text(), "Put back the sound");
        assert_eq!(mono("put back the sound").text(), "PUT BACK THE SOUND", "the label font keeps its capitals");
    }

    /// The message ids named inside the calls of `mono` and `mono_sized` in one source file (the whole call, to its closing bracket).
    fn ids_in_label_font(source: &str) -> Vec<String> {
        let mut ids = Vec::new();
        for opener in ["mono(", "mono_sized("] {
            for (at, _) in source.match_indices(opener) {
                if source[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_') {
                    continue; // the end of another name
                }
                let (mut depth, mut in_string) = (1, false);
                let mut call = String::new();
                for c in source[at + opener.len()..].chars() {
                    match c {
                        '"' => in_string = !in_string,
                        '(' if !in_string => depth += 1,
                        ')' if !in_string => depth -= 1,
                        _ => {}
                    }
                    if depth == 0 {
                        break;
                    }
                    call.push(c);
                }
                let mut rest = call.as_str();
                while let Some(i) = rest.find("msg!(\"") {
                    rest = &rest[i + 6..];
                    if let Some(end) = rest.find('"') {
                        ids.push(rest[..end].to_string());
                    }
                }
            }
        }
        ids
    }

    #[test]
    fn the_label_font_is_only_for_short_labels_every_sentence_is_in_the_text_font() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let ftl = std::fs::read_to_string(root.join("i18n/en/sonostune.ftl")).unwrap();
        let message = |id: &str| -> String {
            let start = ftl.lines().position(|l| l.starts_with(&format!("{id} = "))).unwrap_or_else(|| panic!("no message {id}"));
            ftl.lines().nth(start).unwrap().split_once(" = ").unwrap().1.to_string()
        };
        let mut sentences = Vec::new();
        for entry in std::fs::read_dir(root.join("src/ui/gui")).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "rs") || path.ends_with("theme.rs") {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            for id in ids_in_label_font(&source) {
                let text = message(&id);
                // the words around the values, not the values
                let (mut bare, mut inside) = (String::new(), false);
                for c in text.chars() {
                    match c {
                        '{' => inside = true,
                        '}' => inside = false,
                        _ if !inside => bare.push(c),
                        _ => {}
                    }
                }
                let words = bare.split_whitespace().count();
                // a full stop in the middle or at the end, or a long run of words: a sentence
                let sentence = (text.trim_end().ends_with('.') && !text.trim_end().ends_with("...")) || text.contains(". ") || words > 7;
                if sentence {
                    sentences.push(format!("{}: {id} = {text}", path.file_name().unwrap().to_string_lossy()));
                }
            }
        }
        assert!(sentences.is_empty(), "these are sentences in the label font, use prose(): {sentences:#?}");
        // the scan sees what it is meant to see
        assert_eq!(ids_in_label_font("ui.label(mono(msg!(\"a-b\")).color(X));\nmono_sized(msg!(\"c-d\", n = 1), 10.0)"), ["a-b", "c-d"]);
    }

    #[test]
    fn a_box_next_to_a_button_leaves_room_for_the_whole_button_in_english_and_dutch() {
        use crate::i18n::msg;
        for lang in ["en", "nl"] {
            in_language(lang, || {
                for width in [360.0, 440.0] {
                    let window = narrow::Window::new();
                    let mut link = String::new();
                    let frame = window.frame_at(width, vec![], &mut |ui| {
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut link).desired_width((ui.available_width() - button_room(ui, &msg!("window-play-link"))).max(120.0)));
                            toggle(ui, &msg!("window-play-link"), false);
                        });
                    });
                    assert!(frame.used.right() <= width + 0.5, "{lang} {width}: the row reaches {}", frame.used.right());
                }
            });
        }
    }

    #[test]
    fn a_folded_line_has_its_own_state_too() {
        let ctx = egui::Context::default();
        let line = |key: &str| {
            let mut open = None;
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| open = Some(folded_line(ui, key, "title")));
            out.textures_delta.clear();
            open.unwrap()
        };
        assert!(!line("share") && !line("tag"), "closed until someone opens it");
        set_open(&ctx, "share", true);
        assert!(line("share"));
        assert!(!line("tag"), "the other line stays closed");
    }
}
