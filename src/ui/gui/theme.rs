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
/// The accent for large fills.
pub const ACCENT_DEEP: Color32 = rgb(0x1E, 0x7F, 0xA6);
/// Between LINE and MUTED: hover rails, old curves.
pub const DIM: Color32 = rgb(0x3A, 0x3F, 0x47);

pub fn display() -> FontFamily {
    FontFamily::Name("display".into())
}

pub fn install(ctx: &egui::Context) {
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
    ctx.set_fonts(fonts);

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

/// Headlines: Archivo expanded, weight 900, uppercase, tight.
pub fn big(text: impl AsRef<str>, size: f32) -> RichText {
    RichText::new(text.as_ref().to_uppercase())
        .family(display())
        .size(size)
        .extra_letter_spacing(-size * 0.02)
        .color(PAPER)
}

/// A section head: a plain label on a hairline.
pub fn section(ui: &mut egui::Ui, title: &str, right: Option<RichText>) {
    ui.add_space(14.0);
    hairline(ui);
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(mono(title));
        if let Some(r) = right {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(r);
            });
        }
    });
    ui.add_space(6.0);
}

pub fn hairline(ui: &mut egui::Ui) {
    let r = ui.available_rect_before_wrap();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(r.width(), 1.0), egui::Sense::hover());
    ui.painter().hline(rect.x_range(), rect.center().y, Stroke::new(1.0, LINE));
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
    let mut flip = false;
    ui.horizontal(|ui| {
        let (rect, arrow) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::click());
        egui::collapsing_header::paint_default_icon(ui, if open { 1.0 } else { 0.0 }, &arrow.clone().with_new_rect(rect));
        let name = ui
            .add(egui::Label::new(mono(title)).sense(egui::Sense::click()))
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(crate::i18n::msg!("window-fold-tip"));
        flip = arrow.clicked() || name.clicked();
        if let Some(r) = right {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(r);
            });
        }
    });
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
