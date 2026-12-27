//! What the phone's window has besides the page: the bar at the bottom (Playing, Sound, Sleep, More) and the small player above it. Each
//! is drawn from a rectangle and a state that its caller gives it (the places come from `shell::layout`), and says what was pressed; neither
//! reads the speaker. The small player takes only its rectangle and its state on purpose: later it grows into the big player.

use eframe::egui::{self, epaint::StrokeKind, Rect, Response, Role, Sense, Stroke, WidgetInfo};

use super::phone::Tab;
use super::shell::BAR;
use super::theme::{DIM, EDGE, INK_2, LINE, MUTED, PAPER};
use crate::i18n::msg;

/// The words on the bar are 12 points whatever the text size is: four of them have to stand side by side in a window 240 points wide.
const LABEL: f32 = 12.0;
/// The least the words are made to shrink to, when even that does not fit (a long word of another language).
const LABEL_LEAST: f32 = 9.0;
/// The room kept free in a place beside its word, in points (half of it at each side).
const SPARE: f32 = 12.0;
/// The line over the place that is open.
const MARK: f32 = 2.0;
/// The words of the places that are not open: 5.7 to 1 on the bar, over the 4.5 to 1 small text needs (a test checks).
const LABEL_OFF: egui::Color32 = MUTED;

/// How much the text is made bigger than its size says (see `phone::text_factor_for`), kept with the window.
pub fn set_text_factor(ctx: &egui::Context, factor: f32) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::NULL.with("sonostune-text-factor"), factor));
}

fn text_factor(ctx: &egui::Context) -> f32 {
    ctx.data(|d| d.get_temp::<f32>(egui::Id::NULL.with("sonostune-text-factor"))).filter(|f| f.is_finite() && *f > 0.0).unwrap_or(1.0)
}

/// The size a word has to be drawn in to look `size` points big once the fonts have made it `factor` times bigger.
fn size_for(size: f32, factor: f32) -> f32 {
    size / factor
}

/// The bar: `area` is all of it, to the edges of the screen, with the space of the gesture bar at the bottom; the four places share the
/// top [BAR] points of it between `from` and `to` (the sides of the screen that are free of the camera hole). `open` is marked with a line and with
/// brighter words, and a screen reader hears it as the place that is selected. Returns the place that was tapped.
pub fn bar(ui: &mut egui::Ui, area: Rect, from: f32, to: f32, open: Tab) -> Option<Tab> {
    let painter = ui.painter();
    painter.rect_filled(area, 0, INK_2);
    painter.hline(area.x_range(), area.top() + 0.5, Stroke::new(1.0, LINE));
    let each = (to - from).max(0.0) / Tab::ALL.len() as f32;
    let factor = text_factor(ui.ctx());
    // one size for all four words, the largest at which the longest still fits its place with room to spare on both sides: words of different
    // sizes leave uneven space, and a long word beside a short one nearly touched its neighbour
    let size = word_size(ui, &Tab::ALL.map(|t| t.labels().0.to_uppercase()), each, factor);
    let mut tapped = None;
    for (i, tab) in Tab::ALL.iter().enumerate() {
        let item = Rect::from_min_size(egui::pos2(from + i as f32 * each, area.top()), egui::vec2(each, BAR));
        let r = ui.interact(item, ui.scope_id().with(("phone-bar", i)), Sense::click());
        let (label, tip) = tab.labels();
        let on = *tab == open;
        let colour = if on { PAPER } else { LABEL_OFF };
        let galley = ui.painter().layout_no_wrap(label.to_uppercase(), egui::FontId::monospace(size), colour);
        ui.painter().galley(egui::pos2(item.center().x - galley.size().x / 2.0, item.center().y - galley.size().y / 2.0 + MARK / 2.0), galley, colour);
        focus_ring(ui, &r, item);
        r.widget_info(|| WidgetInfo::labeled(Role::Tab, true, &label));
        ui.ctx().accesskit_node_builder(r.id, |b| b.set_selected(on));
        r.clone().on_hover_text(tip);
        if r.clicked() {
            tapped = Some(*tab);
        }
    }
    // the line over the open place glides to the next one
    let at = from + Tab::ALL.iter().position(|t| *t == open).unwrap_or(0) as f32 * each;
    let x = super::motion::glide(ui.ctx(), ui.scope_id().with("phone-bar-mark"), at, super::motion::QUICK);
    ui.painter().rect_filled(Rect::from_min_size(egui::pos2(x, area.top()), egui::vec2(each, MARK)), 0, PAPER);
    tapped
}

/// The largest size (up to `LABEL`) at which every word fits `each` less the room kept at both of its sides, and not under `LABEL_LEAST`.
fn word_size(ui: &egui::Ui, words: &[String], each: f32, factor: f32) -> f32 {
    let least = size_for(LABEL_LEAST, factor);
    let mut size = size_for(LABEL, factor);
    while size > least && words.iter().any(|w| ui.painter().layout_no_wrap(w.clone(), egui::FontId::monospace(size), PAPER).size().x > each - SPARE) {
        size -= 0.5;
    }
    size.max(least)
}

fn focus_ring(ui: &egui::Ui, response: &Response, around: Rect) {
    if response.has_focus() && response.focused_via().is_some_and(|via| via != egui::FocusDirection::None) {
        ui.painter().rect_stroke(around.shrink(2.0), 2, Stroke::new(2.0, PAPER), StrokeKind::Inside);
    }
}

/// What the small player shows.
#[derive(Clone, Debug, Default)]
pub struct Mini {
    pub title: String,
    pub by: String,
    pub cover: Option<egui::TextureId>,
    pub playing: bool,
    /// The speaker lets the music be paused or started from here.
    pub can_toggle: bool,
}

/// What a tap on the small player did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MiniReply {
    Nothing,
    /// A tap anywhere but on the button: open Playing.
    Open,
    /// A tap on the button: pause what plays, or play what waits.
    Toggle,
}

/// The room between the edge of the small player and its cover and button, at the sides.
const SIDE: f32 = 16.0;
/// The room above and below the button, and (twice) above and below the cover.
const PAD: f32 = 4.0;
/// The size of the title and of the artist under it.
const MINI_TITLE: f32 = 14.0;
const MINI_BY: f32 = 12.0;

/// The small player's button: a square as tall as the small player less its room above and below (48 in 56), at the right end of `inner`.
pub fn mini_button(inner: Rect) -> Rect {
    let side = inner.height() - 2.0 * PAD;
    Rect::from_center_size(egui::pos2(inner.right() - SIDE / 2.0 - side / 2.0, inner.center().y), egui::vec2(side, side))
}

/// The small player: `ground` is all of it, to the edges of the screen (its colour and its line); `inner` is the part of it clear of the
/// camera hole and the gesture bar's sides, where the cover, the words and the button are. `enabled` is false while the speaker must not be
/// touched (a measurement, putting the sound back, an announcement); the button is then dimmed and does nothing.
pub fn mini_player(ui: &mut egui::Ui, ground: Rect, inner: Rect, mini: &Mini, enabled: bool) -> MiniReply {
    ui.painter().rect_filled(ground, 0, INK_2);
    ui.painter().hline(ground.x_range(), ground.top() + 0.5, Stroke::new(1.0, LINE));
    // what comes next may rise into place; the ground and the line do not
    super::transitions::content_starts(ui.ctx(), ui.layer_id());
    let rect = inner;
    let button = mini_button(inner);
    // the whole of it that is not the button opens Playing, to the edges of the screen
    let body = Rect::from_min_max(ground.min, egui::pos2(button.left(), ground.max.y));
    let open = ui.interact(body, ui.scope_id().with("phone-mini-open"), Sense::click());
    let name = msg!("window-mini-open");
    open.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
    open.clone().on_hover_text(msg!("window-mini-open-tip"));
    focus_ring(ui, &open, body);

    let cover_side = rect.height() - 4.0 * PAD;
    let cover = Rect::from_min_size(egui::pos2(rect.left() + SIDE, rect.center().y - cover_side / 2.0), egui::vec2(cover_side, cover_side));
    match mini.cover {
        Some(id) => {
            super::transitions::paint_cover(ui, cover, id, 2);
        }
        None => {
            ui.painter().rect_filled(cover, 2, DIM);
        }
    }
    // one line (the TV has no artist) or two: the block of them stands at the height of the middle of the cover, or from the top when it does not fit
    let tall = |words: &str, size: f32| ui.painter().layout_no_wrap(words.to_string(), egui::FontId::proportional(size), PAPER).size().y;
    let lines = tall(&mini.title, MINI_TITLE) + if mini.by.is_empty() { 0.0 } else { tall(&mini.by, MINI_BY) };
    let top = (rect.center().y - lines / 2.0).max(rect.top() + PAD);
    let text = Rect::from_min_max(egui::pos2(cover.right() + 12.0, top), egui::pos2((button.left() - 8.0).max(cover.right() + 12.0), rect.bottom() - PAD));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(text).layout(egui::Layout::top_down(egui::Align::Min)));
    child.spacing_mut().item_spacing.y = 0.0;
    child.add(egui::Label::new(egui::RichText::new(&mini.title).size(MINI_TITLE).color(PAPER)).truncate().selectable(false));
    if !mini.by.is_empty() {
        child.add(egui::Label::new(egui::RichText::new(&mini.by).size(MINI_BY).color(MUTED)).truncate().selectable(false));
    }

    let sense = if enabled && mini.can_toggle { Sense::click() } else { Sense::hover() };
    let pause = ui.interact(button, ui.scope_id().with("phone-mini-toggle"), sense);
    // the accent says "it plays": the outline of the button while something does
    let outline = match (enabled && mini.can_toggle, mini.playing) {
        (false, _) => DIM,
        (true, true) => super::theme::ACCENT,
        (true, false) => EDGE,
    };
    let painter = ui.painter();
    painter.rect(button.shrink(4.0), 2, super::theme::INK, Stroke::new(if mini.playing { 2.0 } else { 1.0 }, outline), StrokeKind::Inside);
    let ink = if enabled && mini.can_toggle { PAPER } else { MUTED };
    let c = button.center();
    // play and pause turn into each other
    let t = super::transitions::play_pause(ui.ctx(), ui.scope_id().with("phone-mini-glyph"), mini.playing);
    super::transitions::MINI_MARK.paint(painter, c, t, ink);
    focus_ring(ui, &pause, button);
    let label = if mini.playing { msg!("window-strip-pause") } else { msg!("window-strip-play") };
    let usable = enabled && mini.can_toggle;
    pause.widget_info(|| WidgetInfo::labeled(Role::Button, usable, &label));
    pause.clone().on_hover_text(label.clone());
    if usable && pause.clicked() {
        MiniReply::Toggle
    } else if open.clicked() {
        MiniReply::Open
    } else {
        MiniReply::Nothing
    }
}

/// Tell a screen reader that what is drawn in this ui is cut off at the ui's edges: the page scrolls, and what is scrolled under the bar and the
/// small player is not there to press. The reader then leaves out whatever lies outside (except the next item, so a reader can scroll to it).
pub fn cut_off_at_the_edges(ui: &egui::Ui) {
    let rect = ui.max_rect();
    ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
        node.set_role(Role::ScrollView);
        node.set_clips_children();
        node.set_bounds(egui::accesskit::Rect { x0: rect.min.x.into(), y0: rect.min.y.into(), x1: rect.max.x.into(), y1: rect.max.y.into() });
    });
}

fn back_key() -> egui::Id {
    egui::Id::NULL.with("sonostune-back-arrow")
}

/// The page that is drawn now has a way back at the top, next to its heading: `name` is the arrow's name, a whole message (see `Screen::back_name`). The window
/// says it before it draws the page, and takes the press with [back_pressed] after (the heading is drawn by the page itself).
pub fn set_back(ctx: &egui::Context, page: Option<String>) {
    ctx.data_mut(|d| d.insert_temp(back_key(), page));
}

/// Was the way back at the top of the page pressed this frame? Asking starts the wait again.
pub fn back_pressed(ctx: &egui::Context) -> bool {
    ctx.data_mut(|d| d.remove_temp::<bool>(back_key().with("pressed"))).unwrap_or(false)
}

/// The way back: an arrow in a square [TOUCH] on each side, named for a screen reader by the page it goes to. The arrow itself stands where the
/// page's text starts, and the square reaches [IN_THE_MARGIN] into the margin of the page, so the heading can stand close to it.
fn back_arrow(ui: &mut egui::Ui, page: &str, middle: egui::Pos2) -> Response {
    let rect = Rect::from_center_size(egui::pos2(middle.x + ARROW_AT, middle.y), egui::vec2(super::phone::TOUCH, super::phone::TOUCH));
    // the page clips what is drawn and pressed at its own edge, which is where the margin starts
    ui.set_clip_rect(ui.clip_rect().union(rect));
    let r = ui.interact(rect, ui.auto_id_with("back-arrow"), Sense::click());
    let stroke = Stroke::new(2.0, if r.is_pointer_button_down_on() { MUTED } else { PAPER });
    let c = egui::pos2(middle.x + 4.0, middle.y);
    ui.painter().line_segment([egui::pos2(c.x + 4.0, c.y - 8.0), egui::pos2(c.x - 4.0, c.y)], stroke);
    ui.painter().line_segment([egui::pos2(c.x - 4.0, c.y), egui::pos2(c.x + 4.0, c.y + 8.0)], stroke);
    focus_ring(ui, &r, rect);
    let name = page;
    let enabled = ui.is_enabled();
    r.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
    r.on_hover_text(name.to_string())
}

/// How far the square of the way back reaches into the margin of the page, to the left of where the page's text starts.
const IN_THE_MARGIN: f32 = 12.0;
/// Where the middle of the square is, from the left of the page's text.
const ARROW_AT: f32 = super::phone::TOUCH / 2.0 - IN_THE_MARGIN;
/// The gap between the square of the way back and the heading beside it.
const HEADING_GAP: f32 = 2.0;
/// The size of a screen's name, and the least it shrinks to when its longest word does not fit the width (as the bar's words do).
const TITLE: f32 = 24.0;
const TITLE_LEAST: f32 = 12.0;

/// A heading of a page as many lines as it needs, in the size that keeps every word whole (see [super::theme::heading_size]); a single word
/// that does not fit even at the least size is cut short with "..." and is the only thing that is.
fn heading_in(ui: &mut egui::Ui, rect: Rect, text: &str, size: f32, fits: bool) -> Response {
    let rich = super::theme::big(text, size);
    let label = if fits { egui::Label::new(rich).wrap() } else { egui::Label::new(rich).truncate() };
    // (not `ui.put`: that centres what it puts in the rectangle)
    let r = ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| ui.add(label.selectable(false))).inner;
    r.widget_info(|| WidgetInfo::labeled(Role::Heading, true, text));
    r
}

/// How tall a heading is when it has `width` to wrap in.
fn heading_height(ui: &egui::Ui, text: &str, size: f32, width: f32) -> f32 {
    egui::WidgetText::from(super::theme::big(text, size)).into_galley(ui, Some(egui::TextWrapMode::Wrap), width, egui::TextStyle::Body).size().y
}

/// The name of a screen at the top of its page: Archivo, 24 (less when a word of it would not fit), and a heading for a screen reader (and for
/// the emulator test, which knows a screen by it). A page with a way back (see [set_back]) has the arrow before it, the heading beside it on
/// the same middle line; when the longest word of the heading does not fit beside the arrow (the largest text), the arrow has a row of its own.
pub fn screen_title(ui: &mut egui::Ui, text: &str) -> Response {
    use super::theme::heading_size;
    ui.add_space(4.0);
    let page = ui.ctx().data(|d| d.get_temp::<Option<String>>(back_key())).flatten();
    let width = ui.available_width();
    let left = ui.max_rect().left();
    let touch = super::phone::TOUCH;
        let (size, fits) = heading_size(ui, text, TITLE, TITLE_LEAST, width);
    let r = match page {
        None => {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(width, heading_height(ui, text, size, width)), Sense::hover());
            heading_in(ui, rect, text, size, fits)
        }
        Some(page) => {
            let name = page;
            let beside = width - (touch - IN_THE_MARGIN) - HEADING_GAP;
            let (size_beside, fits_beside) = heading_size(ui, text, TITLE, TITLE_LEAST, beside);
            let pressed = |ui: &mut egui::Ui, middle: egui::Pos2| {
                if back_arrow(ui, &name, middle).clicked() {
                    ui.ctx().data_mut(|d| d.insert_temp(back_key().with("pressed"), true));
                }
            };
            if fits_beside {
                let h = heading_height(ui, text, size_beside, beside).max(touch);
                let (row, _) = ui.allocate_exact_size(egui::vec2(width, h), Sense::hover());
                pressed(ui, egui::pos2(left, row.center().y));
                let hh = heading_height(ui, text, size_beside, beside);
                let rect = Rect::from_min_size(egui::pos2(left + touch - IN_THE_MARGIN + HEADING_GAP, row.center().y - hh / 2.0), egui::vec2(beside, hh));
                heading_in(ui, rect, text, size_beside, true)
            } else {
                let (row, _) = ui.allocate_exact_size(egui::vec2(width, touch), Sense::hover());
                pressed(ui, egui::pos2(left, row.center().y));
                let (rect, _) = ui.allocate_exact_size(egui::vec2(width, heading_height(ui, text, size, width)), Sense::hover());
                heading_in(ui, rect, text, size, fits)
            }
        }
    };
    ui.add_space(6.0);
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::gui::phone::narrow;

    fn open_tree(window: &narrow::Window) {
        window.context().enable_accesskit();
    }

    fn named<'a>(frame: &'a narrow::Frame, name: &str) -> Option<&'a egui::accesskit::Node> {
        frame.nodes.iter().find(|n| n.label() == Some(name))
    }

    #[test]
    fn the_bar_has_four_places_one_is_selected_and_a_screen_reader_hears_which() {
        let window = narrow::Window::new();
        open_tree(&window);
        let mut seen = None;
        let frame = narrow::settled(&window, 360.0, &mut |ui| {
            seen = bar(ui, Rect::from_min_size(egui::pos2(0.0, 100.0), egui::vec2(360.0, BAR + 24.0)), 0.0, 360.0, Tab::Sound);
        });
        assert_eq!(seen, None);
        for tab in Tab::ALL {
            let (label, _) = tab.labels();
            let node = named(&frame, &label).unwrap_or_else(|| panic!("{label} is not in the tree"));
            assert_eq!(node.role(), Role::Tab, "{label}");
            assert_eq!(node.is_selected(), Some(tab == Tab::Sound), "{label} says it is {:?}", node.is_selected());
        }
        // a finger can hit each place
        assert_eq!(frame.pressable.len(), 4);
        assert!(frame.pressable.iter().all(|r| r.height() >= 48.0 && r.width() >= 48.0), "{:?}", frame.pressable);
    }

    #[test]
    fn the_place_that_is_open_is_marked_by_more_than_its_colour() {
        // the line over it is a shape of its own, in the open place only
        let line_over = |open: Tab| {
            let window = narrow::Window::new();
            let frame = narrow::settled(&window, 360.0, &mut |ui| {
                bar(ui, Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(360.0, BAR)), 0.0, 360.0, open);
            });
            // a filled box the width of a place and as tall as the line
            frame.drawn.iter().filter(|(r, text)| text.is_none() && (r.height() - MARK).abs() < 0.1 && (r.width() - 90.0).abs() < 0.1).map(|(r, _)| r.left()).collect::<Vec<_>>()
        };
        for (i, tab) in Tab::ALL.iter().enumerate() {
            assert_eq!(line_over(*tab), vec![i as f32 * 90.0], "{tab:?}");
        }
    }

    /// The least space, in dp, between two neighbouring words of the bar.
    const MIN_GAP: f32 = 24.0;

    #[test]
    fn the_words_of_the_bar_keep_visible_space_between_them_at_the_largest_text() {
        for language in ["en", "nl"] {
            crate::i18n::tests::in_language(language, || {
                for (width, zoom) in [(360.0, 1.0), (360.0, 2.0), (400.0, 2.0)] {
                    let layout = super::super::phone::layout_zoom_for(zoom);
                    let points = width / layout;
                    let window = narrow::Window::sized(zoom);
                    set_text_factor(window.context(), super::super::phone::text_factor_for(zoom));
                    let area = Rect::from_min_size(egui::pos2(0.0, 100.0), egui::vec2(points, BAR));
                    let frame = narrow::settled(&window, points, &mut |ui| {
                        bar(ui, area, 0.0, points, Tab::Playing);
                    });
                    let mut words: Vec<egui::Rect> = Tab::ALL.iter().map(|t| frame.words.iter().find(|(_, w)| *w == t.labels().0.to_uppercase()).expect("the word is drawn").0).collect();
                    words.sort_by(|a, b| a.left().total_cmp(&b.left()));
                    for pair in words.windows(2) {
                        let gap = (pair[1].left() - pair[0].right()) * layout;
                        assert!(gap >= MIN_GAP, "{language} {width} {zoom}: {gap} dp between two words, {words:?}");
                    }
                }
            });
        }
    }

    #[test]
    fn a_tap_on_a_place_says_which_and_the_words_fit_in_both_languages_at_the_largest_text() {
        for language in ["en", "nl"] {
            crate::i18n::tests::in_language(language, || {
                for (width, zoom) in [(360.0, 1.0), (360.0, 2.0)] {
                    let points = width / super::super::phone::layout_zoom_for(zoom);
                    let window = narrow::Window::sized(zoom);
                    set_text_factor(window.context(), super::super::phone::text_factor_for(zoom));
                    let area = Rect::from_min_size(egui::pos2(0.0, 100.0), egui::vec2(points, BAR));
                    let frame = narrow::settled(&window, points, &mut |ui| {
                        bar(ui, area, 0.0, points, Tab::Playing);
                    });
                    assert!(frame.cut.is_empty(), "{language} {zoom}: cut {:?}", frame.cut);
                    // every word is inside its own place, at about 12 points
                    for (i, tab) in Tab::ALL.iter().enumerate() {
                        let (label, _) = tab.labels();
                        let (rect, _) = frame.words.iter().find(|(_, t)| *t == label.to_uppercase()).unwrap_or_else(|| panic!("{label}"));
                        let place = points / 4.0;
                        assert!(rect.left() >= i as f32 * place - 0.5 && rect.right() <= (i as f32 + 1.0) * place + 0.5, "{language} {zoom}: {label} {rect:?} is not inside place {i} of {place}");
                        assert!(rect.height() * super::super::phone::text_factor_for(zoom) <= 16.0, "{label} is {} tall", rect.height());
                    }
                    // a tap on the third place is the third place
                    let at = egui::pos2(points / 4.0 * 2.5, 100.0 + BAR / 2.0);
                    let mut got = None;
                    window.tap(at, &mut |ui| {
                        got = got.or(bar(ui, area, 0.0, points, Tab::Playing));
                    });
                    assert_eq!(got, Some(Tab::Sleep), "{language} {zoom}");
                }
            });
        }
    }

    #[test]
    fn the_line_over_the_open_place_glides_to_the_next_one_and_then_asks_for_nothing() {
        let window = narrow::Window::new();
        let ctx = window.context().clone();
        super::super::motion::set_on(&ctx, true);
        let area = Rect::from_min_size(egui::pos2(0.0, 100.0), egui::vec2(360.0, BAR + 24.0));
        let line_at = |time: f64, open: Tab| {
            let input = egui::RawInput { time: Some(time), screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(360.0, 400.0))), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                bar(ui, area, 0.0, 360.0, open);
            });
            out.textures_delta.clear();
            let line = out.shapes.iter().filter_map(|c| if let egui::epaint::Shape::Rect(r) = &c.shape { Some(r.rect) } else { None }).find(|r| r.height() == MARK && r.width() == 90.0).expect("the line");
            (line.left(), out.viewport_output.values().any(|v| v.repaint_delay < std::time::Duration::from_secs(1)))
        };
        for t in [0.0, 1.0, 2.0] {
            line_at(t, Tab::Playing);
        }
        assert_eq!(line_at(3.0, Tab::Playing), (0.0, false));
        assert_eq!(line_at(4.0, Tab::Sleep), (0.0, true), "it starts where it was");
        let (half, asked) = line_at(4.075, Tab::Sleep);
        assert!(half > 0.0 && half < 180.0 && asked, "{half}");
        assert_eq!(line_at(4.2, Tab::Sleep).0, 180.0, "arrived on time");
        line_at(5.0, Tab::Sleep);
        assert_eq!(line_at(6.0, Tab::Sleep), (180.0, false), "and then nothing is asked for");
        super::super::motion::set_on(&ctx, false);
        assert_eq!(line_at(7.0, Tab::Sound).0, 90.0, "with animations off it is at the next place at once");
    }

    #[test]
    fn the_small_player_opens_playing_beside_the_button_and_toggles_on_the_button() {
        let window = narrow::Window::new();
        let rect = Rect::from_min_size(egui::pos2(0.0, 100.0), egui::vec2(360.0, 56.0));
        let mini = Mini { title: "A song".into(), by: "An artist".into(), cover: None, playing: true, can_toggle: true };
        let tap = |at: egui::Pos2, enabled: bool, mini: &Mini| {
            let mut got = MiniReply::Nothing;
            window.tap(at, &mut |ui| {
                let r = mini_player(ui, rect, rect, mini, enabled);
                if r != MiniReply::Nothing {
                    got = r;
                }
            });
            got
        };
        assert_eq!(tap(egui::pos2(120.0, 128.0), true, &mini), MiniReply::Open, "beside the button");
        assert_eq!(tap(egui::pos2(30.0, 128.0), true, &mini), MiniReply::Open, "on the cover");
        let on_button = mini_button(rect).center();
        assert_eq!(on_button, egui::pos2(360.0 - 8.0 - 24.0, 128.0), "a 56 tall small player has a 48 button, its outline 12 from the edge");
        assert_eq!(tap(on_button, true, &mini), MiniReply::Toggle, "on the button");
        // the speaker is busy (a measurement, an announcement): the button does nothing, and the rest still opens Playing
        assert_eq!(tap(on_button, false, &mini), MiniReply::Nothing);
        assert_eq!(tap(egui::pos2(120.0, 128.0), false, &mini), MiniReply::Open);
        // a source that can't be paused
        let fixed = Mini { can_toggle: false, ..mini.clone() };
        assert_eq!(tap(on_button, true, &fixed), MiniReply::Nothing);
    }

    #[test]
    fn the_small_players_button_says_pause_while_it_plays_and_play_while_it_waits() {
        let window = narrow::Window::new();
        open_tree(&window);
        let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(360.0, 56.0));
        for (playing, word, other) in [(true, msg!("window-strip-pause"), msg!("window-strip-play")), (false, msg!("window-strip-play"), msg!("window-strip-pause"))] {
            let mini = Mini { title: "A song".into(), by: String::new(), cover: None, playing, can_toggle: true };
            let frame = narrow::settled(&window, 360.0, &mut |ui| {
                mini_player(ui, rect, rect, &mini, true);
            });
            assert_eq!(named(&frame, &word).map(|n| n.role()), Some(Role::Button));
            assert!(named(&frame, &other).is_none());
            assert!(named(&frame, &msg!("window-mini-open")).is_some(), "the rest of it is a button that opens Playing");
        }
    }

    #[test]
    fn a_long_title_is_cut_inside_the_small_player_and_never_reaches_the_button() {
        let window = narrow::Window::new();
        let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(360.0, 56.0));
        let long = "A song with a name that goes on and on and then some more, much longer than any small player".to_string();
        let mini = Mini { title: long.clone(), by: long, cover: None, playing: true, can_toggle: true };
        let frame = narrow::settled(&window, 360.0, &mut |ui| {
            mini_player(ui, rect, rect, &mini, true);
        });
        let button_left = mini_button(rect).left();
        for (r, text) in &frame.words {
            assert!(r.right() <= button_left, "{text:?} reaches {r:?} into the button");
        }
        assert!(!frame.cut.is_empty(), "it was cut short");
    }

    #[test]
    fn the_words_stand_in_the_middle_of_the_small_player_with_one_line_or_two() {
        let window = narrow::Window::new();
        let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(360.0, 56.0));
        for (by, lines) in [("", 1), ("An artist", 2)] {
            let mini = Mini { title: "TV".into(), by: by.into(), cover: None, playing: true, can_toggle: true };
            let frame = narrow::settled(&window, 360.0, &mut |ui| {
                mini_player(ui, rect, rect, &mini, true);
            });
            assert_eq!(frame.words.len(), lines, "{:?}", frame.words);
            let all = frame.words.iter().map(|(r, _)| *r).reduce(|a, b| a.union(b)).unwrap();
            assert!((all.center().y - rect.center().y).abs() <= 1.5, "{lines} lines stand at {all:?}, the middle is {}", rect.center().y);
        }
    }

    #[test]
    fn with_side_insets_the_ground_is_full_width_and_the_controls_are_inside_them() {
        // landscape with the camera hole on the left: the ground reaches both edges, the cover and the button stay clear of the hole
        let window = narrow::Window::new();
        let ground = Rect::from_min_size(egui::pos2(0.0, 100.0), egui::vec2(780.0, 56.0));
        let inner = Rect::from_min_max(egui::pos2(48.0, 100.0), egui::pos2(756.0, 156.0));
        let mini = Mini { title: "A song".into(), by: "An artist".into(), cover: None, playing: true, can_toggle: true };
        let frame = narrow::settled(&window, 780.0, &mut |ui| {
            mini_player(ui, ground, inner, &mini, true);
        });
        assert!(frame.drawn.iter().any(|(r, t)| t.is_none() && (r.left() - 0.0).abs() < 0.5 && (r.right() - 780.0).abs() < 0.5 && r.height() >= 55.0), "the ground reaches both edges: {:?}", frame.drawn);
        let button = mini_button(inner);
        assert_eq!(button.right(), 756.0 - SIDE / 2.0, "the button is clear of the right inset");
        for (r, text) in &frame.words {
            assert!(r.left() >= 48.0 + SIDE - 0.5 && r.right() <= button.left(), "{text:?} at {r:?} is not between the left inset and the button");
        }
        let mut got = MiniReply::Nothing;
        window.tap(egui::pos2(20.0, 128.0), &mut |ui| {
            let r = mini_player(ui, ground, inner, &mini, true);
            if r != MiniReply::Nothing {
                got = r;
            }
        });
        // (the harness window is 360 wide, so this tap is in the part of the ground that is under the left inset)
        assert_eq!(got, MiniReply::Open, "a tap in the part under the inset still opens Playing");
    }

    #[test]
    fn the_button_and_the_cover_follow_the_height_of_the_small_player() {
        let tall = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(360.0, 64.0));
        assert_eq!(mini_button(tall).size(), egui::vec2(56.0, 56.0));
        let normal = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(360.0, 56.0));
        assert_eq!(mini_button(normal).size(), egui::vec2(48.0, 48.0), "a finger needs 48");
    }

    /// The contrast of two colours as the web's rule gives it: 1 to 21.
    fn contrast(a: egui::Color32, b: egui::Color32) -> f32 {
        let luminance = |c: egui::Color32| {
            let f = |v: u8| {
                let v = v as f32 / 255.0;
                if v <= 0.03928 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
        };
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    #[test]
    fn the_words_on_the_bar_can_be_read_on_its_ground() {
        // small text needs 4.5 to 1, for the places that are not open as much as for the one that is
        assert!(contrast(LABEL_OFF, INK_2) >= 4.5, "the places that are not open: {}", contrast(LABEL_OFF, INK_2));
        assert!(contrast(PAPER, INK_2) >= 4.5);
        // the artist under the song in the small player is drawn in MUTED too
        assert!(contrast(MUTED, INK_2) >= 4.5);
        // the line of a button's outline needs 3 to 1 (see EDGE)
        assert!(contrast(EDGE, INK_2) >= 3.0);
    }

    /// The pages that have a title of their own at the top, and so go through `screen_title`.
    fn titles() -> Vec<String> {
        use super::super::phone::Screen;
        [Screen::Sound, Screen::Sleep, Screen::More, Screen::Rooms, Screen::Favourites, Screen::Alarms, Screen::Automatic, Screen::Measure, Screen::Queue].iter().map(|s| s.title()).collect()
    }

    /// A title as the page draws it: inside the margin of the page, in a window `points` wide.
    fn title_in(window: &narrow::Window, points: f32, text: &str) -> narrow::Frame {
        narrow::settled(window, points, &mut |ui| {
            egui::Frame::new().inner_margin(22).show(ui, |ui| {
                screen_title(ui, text);
            });
        })
    }

    #[test]
    fn a_page_with_a_way_back_has_an_arrow_named_for_where_it_goes_and_a_tap_on_it_says_so() {
        let window = narrow::Window::new();
        open_tree(&window);
        let ctx = window.context().clone();
        let name = msg!("window-phone-back-to-more");
        set_back(&ctx, Some(name.clone()));
        let frame = title_in(&window, 360.0, "Alarms");
        let node = named(&frame, &name).expect("the arrow is in the tree");
        assert_eq!(node.role(), Role::Button);
        assert_eq!(named(&frame, "Alarms").map(|n| n.role()), Some(Role::Heading), "and the heading is still a heading, next to it");
        assert!(frame.pressable.iter().all(|r| r.height() >= 48.0 && r.width() >= 48.0), "a finger can hit it: {:?}", frame.pressable);
        // a tap on it is the way back; nothing is pressed until then
        let arrow = frame.pressable[0];
        assert!(!back_pressed(&ctx));
        window.tap(arrow.center(), &mut |ui| {
            egui::Frame::new().inner_margin(22).show(ui, |ui| {
                screen_title(ui, "Alarms");
            });
        });
        assert!(back_pressed(&ctx), "the tap was taken");
        assert!(!back_pressed(&ctx), "once");
        // a tap on the part of its square that is in the margin of the page is the way back too (the page clips at the margin, as a scroll area does)
        window.tap(egui::pos2(arrow.left() + 2.0, arrow.center().y), &mut |ui| {
            egui::Frame::new().inner_margin(22).show(ui, |ui| {
                ui.set_clip_rect(ui.max_rect());
                screen_title(ui, "Alarms");
            });
        });
        assert!(back_pressed(&ctx), "a tap in the margin, where the square reaches, was not taken");
        // a page that does not have one draws no arrow
        set_back(&ctx, None);
        let frame = title_in(&window, 360.0, "Sound");
        assert!(frame.pressable.is_empty(), "{:?}", frame.pressable);
    }

    #[test]
    fn the_arrow_and_the_heading_stand_on_one_middle_line_and_the_heading_is_close_to_the_arrow() {
        let window = narrow::Window::new();
        for text in ["Alarms", "Automatic profiles and everything else that can be set there"] {
            set_back(window.context(), None);
            let plain = title_in(&window, 360.0, text);
            let (start, _) = plain.words.iter().find(|(_, t)| t.to_lowercase().starts_with(&text.to_lowercase()[..4])).expect("the heading is drawn");
            set_back(window.context(), Some(msg!("window-phone-back-to-more")));
            let frame = title_in(&window, 360.0, text);
            let arrow = frame.pressable[0];
            let (heading, _) = frame.words.iter().find(|(_, t)| t.to_lowercase().starts_with(&text.to_lowercase()[..4])).expect("the heading is drawn");
            assert!((heading.center().y - arrow.center().y).abs() <= 1.5, "{text:?}: the heading's middle {} and the arrow's {}", heading.center().y, arrow.center().y);
            assert!(heading.left() - start.left() <= 40.0, "{text:?}: the heading starts {} from where the page's text starts", heading.left() - start.left());
            assert!(heading.left() >= arrow.right() - 0.5, "{text:?}: the heading is under the arrow's square");
            // the square is a finger wide and reaches into the margin, so the arrow itself stands where the page's text starts
            assert!(arrow.width() >= 48.0 && arrow.height() >= 48.0 && arrow.left() < start.left() && arrow.left() >= start.left() - 14.0, "{text:?}: {arrow:?} next to {start:?}");
        }
    }

    #[test]
    fn at_the_largest_text_no_title_breaks_inside_a_word_in_english_or_dutch() {
        for language in ["en", "nl"] {
            crate::i18n::tests::in_language(language, || {
                let window = narrow::Window::sized(2.0);
                // 360 points of the phone at the largest text size
                let points = 360.0 / super::super::phone::layout_zoom_for(2.0);
                for with_arrow in [false, true] {
                    set_back(window.context(), with_arrow.then(|| msg!("window-phone-back-to-more")));
                    for title in titles() {
                        let frame = title_in(&window, points, &title);
                        let heading_rows: Vec<&String> = frame.rows.iter().filter(|r| title.to_uppercase().contains(r.as_str())).collect();
                        for word in title.to_uppercase().split_whitespace() {
                            assert!(heading_rows.iter().any(|r| r.split_whitespace().any(|w| w == word)), "{language} {title:?} (arrow {with_arrow}): {word} is broken inside, the rows are {:?}", frame.rows);
                        }
                        assert!(frame.cut.is_empty(), "{language} {title:?}: cut {:?}", frame.cut);
                        assert!(frame.reach <= points + 0.5, "{language} {title:?}: reaches {} of {points}", frame.reach);
                    }
                }
            });
        }
    }

    #[test]
    fn a_heading_shrinks_before_it_breaks_a_word_and_only_a_word_that_never_fits_is_cut() {
        let window = narrow::Window::sized(2.0);
        let points = 360.0 / super::super::phone::layout_zoom_for(2.0);
        set_back(window.context(), None);
        // a word of ordinary length: whole, uncut, and a smaller heading than at the normal text size
        let ordinary = title_in(&window, points, "Measure");
        assert!(ordinary.cut.is_empty() && ordinary.rows.iter().any(|r| r == "MEASURE"), "{:?} {:?}", ordinary.cut, ordinary.rows);
        // two words wrap between the words
        let two = title_in(&window, points, "Automatic profiles");
        assert!(two.cut.is_empty() && two.rows.iter().all(|r| r.split_whitespace().all(|w| w == "AUTOMATIC" || w == "PROFILES")), "{:?}", two.rows);
        // one word that does not fit even at the least size is cut short with the ellipsis, and it is the only thing that is
        let never = title_in(&window, points, "Supercalifragilisticexpialidocious");
        assert_eq!(never.cut.len(), 1, "{:?}", never.cut);
        assert!(never.reach <= points + 0.5, "reaches {} of {points}", never.reach);
    }

    #[test]
    fn a_screen_title_is_a_heading() {
        let window = narrow::Window::new();
        open_tree(&window);
        let frame = narrow::settled(&window, 360.0, &mut |ui| {
            screen_title(ui, "Sound");
        });
        assert_eq!(named(&frame, "Sound").map(|n| n.role()), Some(Role::Heading));
    }
}
