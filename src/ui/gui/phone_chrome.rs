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
/// The line over the place that is open.
const MARK: f32 = 2.0;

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
    let mut tapped = None;
    for (i, tab) in Tab::ALL.iter().enumerate() {
        let item = Rect::from_min_size(egui::pos2(from + i as f32 * each, area.top()), egui::vec2(each, BAR));
        let r = ui.interact(item, ui.scope_id().with(("phone-bar", i)), Sense::click());
        let (label, tip) = tab.labels();
        let on = *tab == open;
        let colour = if on { PAPER } else { MUTED };
        // the largest the word can be and still fit its place
        let mut size = size_for(LABEL, factor);
        let galley = loop {
            let g = ui.painter().layout_no_wrap(label.to_uppercase(), egui::FontId::monospace(size), colour);
            if g.size().x <= each - 4.0 || size <= size_for(LABEL_LEAST, factor) {
                break g;
            }
            size -= 0.5;
        };
        if on {
            ui.painter().rect_filled(Rect::from_min_size(item.min, egui::vec2(item.width(), MARK)), 0, PAPER);
        }
        ui.painter().galley(egui::pos2(item.center().x - galley.size().x / 2.0, item.center().y - galley.size().y / 2.0 + MARK / 2.0), galley, colour);
        focus_ring(ui, &r, item);
        r.widget_info(|| WidgetInfo::labeled(Role::Tab, true, &label));
        ui.ctx().accesskit_node_builder(r.id, |b| b.set_selected(on));
        r.clone().on_hover_text(tip);
        if r.clicked() {
            tapped = Some(*tab);
        }
    }
    tapped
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

const COVER: f32 = 40.0;
const SIDE: f32 = 16.0;
const BUTTON: f32 = 48.0;

/// The small player in `rect` (56 points tall, clear of the sides that the camera hole takes). `enabled` is false while the speaker must not be
/// touched (a measurement, putting the sound back, an announcement); the button is then dimmed and does nothing.
pub fn mini_player(ui: &mut egui::Ui, rect: Rect, mini: &Mini, enabled: bool) -> MiniReply {
    ui.painter().rect_filled(rect, 0, INK_2);
    ui.painter().hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, LINE));
    let button = Rect::from_center_size(egui::pos2(rect.right() - SIDE / 2.0 - BUTTON / 2.0, rect.center().y), egui::vec2(BUTTON, BUTTON));
    // the whole of it that is not the button opens Playing
    let body = Rect::from_min_max(rect.min, egui::pos2(button.left(), rect.max.y));
    let open = ui.interact(body, ui.scope_id().with("phone-mini-open"), Sense::click());
    let name = msg!("window-mini-open");
    open.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
    open.clone().on_hover_text(msg!("window-mini-open-tip"));
    focus_ring(ui, &open, body);

    let cover = Rect::from_min_size(egui::pos2(rect.left() + SIDE, rect.center().y - COVER / 2.0), egui::vec2(COVER, COVER));
    match mini.cover {
        Some(id) => {
            egui::Image::new((id, cover.size())).corner_radius(2).paint_at(ui, cover);
        }
        None => {
            ui.painter().rect_filled(cover, 2, DIM);
        }
    }
    let text = Rect::from_min_max(egui::pos2(cover.right() + 12.0, rect.top() + 4.0), egui::pos2((button.left() - 8.0).max(cover.right() + 12.0), rect.bottom() - 4.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(text).layout(egui::Layout::top_down(egui::Align::Min)));
    child.spacing_mut().item_spacing.y = 0.0;
    child.add(egui::Label::new(egui::RichText::new(&mini.title).size(14.0).color(PAPER)).truncate().selectable(false));
    if !mini.by.is_empty() {
        child.add(egui::Label::new(egui::RichText::new(&mini.by).size(12.0).color(MUTED)).truncate().selectable(false));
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
    if mini.playing {
        for dx in [-5.0, 5.0] {
            painter.rect_filled(Rect::from_center_size(egui::pos2(c.x + dx, c.y), egui::vec2(4.0, 16.0)), 0, ink);
        }
    } else {
        painter.add(egui::Shape::convex_polygon(vec![egui::pos2(c.x - 5.0, c.y - 9.0), egui::pos2(c.x - 5.0, c.y + 9.0), egui::pos2(c.x + 8.0, c.y)], ink, Stroke::NONE));
    }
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

/// The name of a screen at the top of its page: Archivo, 24, and a heading for a screen reader (and for the emulator test, which knows
/// a screen by it).
pub fn screen_title(ui: &mut egui::Ui, text: &str) -> Response {
    ui.add_space(4.0);
    let r = ui.add(egui::Label::new(super::theme::big(text, 24.0)).wrap().selectable(false));
    r.widget_info(|| WidgetInfo::labeled(Role::Heading, true, text));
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
    fn the_small_player_opens_playing_beside_the_button_and_toggles_on_the_button() {
        let window = narrow::Window::new();
        let rect = Rect::from_min_size(egui::pos2(0.0, 100.0), egui::vec2(360.0, 56.0));
        let mini = Mini { title: "A song".into(), by: "An artist".into(), cover: None, playing: true, can_toggle: true };
        let tap = |at: egui::Pos2, enabled: bool, mini: &Mini| {
            let mut got = MiniReply::Nothing;
            window.tap(at, &mut |ui| {
                let r = mini_player(ui, rect, mini, enabled);
                if r != MiniReply::Nothing {
                    got = r;
                }
            });
            got
        };
        assert_eq!(tap(egui::pos2(120.0, 128.0), true, &mini), MiniReply::Open, "beside the button");
        assert_eq!(tap(egui::pos2(30.0, 128.0), true, &mini), MiniReply::Open, "on the cover");
        assert_eq!(tap(egui::pos2(360.0 - 16.0 - 24.0, 128.0), true, &mini), MiniReply::Toggle, "on the button");
        // the speaker is busy (a measurement, an announcement): the button does nothing, and the rest still opens Playing
        assert_eq!(tap(egui::pos2(360.0 - 40.0, 128.0), false, &mini), MiniReply::Nothing);
        assert_eq!(tap(egui::pos2(120.0, 128.0), false, &mini), MiniReply::Open);
        // a source that can't be paused
        let fixed = Mini { can_toggle: false, ..mini.clone() };
        assert_eq!(tap(egui::pos2(360.0 - 40.0, 128.0), true, &fixed), MiniReply::Nothing);
    }

    #[test]
    fn the_small_players_button_says_pause_while_it_plays_and_play_while_it_waits() {
        let window = narrow::Window::new();
        open_tree(&window);
        let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(360.0, 56.0));
        for (playing, word, other) in [(true, msg!("window-strip-pause"), msg!("window-strip-play")), (false, msg!("window-strip-play"), msg!("window-strip-pause"))] {
            let mini = Mini { title: "A song".into(), by: String::new(), cover: None, playing, can_toggle: true };
            let frame = narrow::settled(&window, 360.0, &mut |ui| {
                mini_player(ui, rect, &mini, true);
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
            mini_player(ui, rect, &mini, true);
        });
        let button_left = 360.0 - 16.0 - 48.0;
        for (r, text) in &frame.words {
            assert!(r.right() <= button_left, "{text:?} reaches {r:?} into the button");
        }
        assert!(!frame.cut.is_empty(), "it was cut short");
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
