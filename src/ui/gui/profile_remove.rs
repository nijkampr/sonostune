//! Removing a profile you saved, from the computer window: a small x kept with each saved name, and the question before it goes.
//! The phone's Sound screen has its own place for this (a Remove beside each saved name, which opens the same question with `ask`),
//! so the x is only drawn from the width where the computer's layout starts. What removing does (and refuses) is all in
//! `control::remove_profile`; this file only asks and shows.

use eframe::egui;

use super::phone::{self, Shell};
use super::phone_widgets;
use super::theme::toggle;
#[cfg(test)]
use super::theme::{button_room, mono_sized, MUTED};
use crate::i18n::msg;

/// The space between a name and its x, and after the pair: the x must clearly belong to the name, and a press just beside it must
/// not land on the next name.
#[cfg(test)]
const INNER: f32 = 3.0;
#[cfg(test)]
const GAP: f32 = 18.0;
/// The width of the x, so it is easy to hit.
#[cfg(test)]
const CROSS: f32 = 22.0;

struct Ask {
    name: String,
    /// The title of the question, and the sentence made from a name (a profile's or a track's): the phone cuts a very long name short to
    /// keep the buttons in view, so the sentence is made again from the part that fits.
    title: String,
    shown: String,
    /// The name a screen reader hears when it is more than `shown` (a track: the title is shown, title and artist are heard).
    heard: String,
    question: Box<dyn Fn(&str) -> String>,
    /// The x that opened the question: focus goes back to it when the question is closed with Keep.
    back_to: egui::Id,
    /// Focus has been put on Keep.
    focused: bool,
    /// The words on the two answers when they are not Remove and Keep: the yes first, then the no, which is the safe one.
    answers: Option<(String, String)>,
    /// Lines taken off the name's room because the words, as drawn, did not fit their area (the lines are measured before they are drawn; a
    /// font that is taller than it measured makes up the difference here, one line at a time).
    shave: Shave,
}

/// How many lines the name gives up because the words did not fit, for the room the question had when it was counted. A question that stays
/// open while the room changes (the phone turned, the text size changed) counts again from nothing: the lines taken off for the old room
/// would cut the name short in the new one.
#[derive(Default, Debug, PartialEq, Eq)]
struct Shave {
    lines: usize,
    /// The width and the height (in whole points) the lines were counted for.
    room: Option<(i32, i32)>,
}

impl Shave {
    /// The most lines that are taken off.
    const MOST: usize = 8;

    /// The lines to take off now, for this room: none when the room is not the one they were counted for.
    fn for_room(&mut self, width: f32, height: f32) -> usize {
        let room = (width.round() as i32, height.round() as i32);
        if self.room != Some(room) {
            *self = Shave { lines: 0, room: Some(room) };
        }
        self.lines
    }

    /// The words did not fit: one more line off. False when it is at the most.
    fn more(&mut self) -> bool {
        if self.lines >= Shave::MOST {
            return false;
        }
        self.lines += 1;
        true
    }
}

/// The page's margin at the left and right of its text, and the card's own padding.
const PAGE_MARGIN: f32 = 22.0;
const CARD_MARGIN: f32 = 18.0;
/// The most lines the name itself takes in the question.
const NAME_ROWS: usize = 3;
/// Points left over when the words are fitted to their room, for what the scroll area adds to its content.
const WORDS_SLACK: f32 = 2.0;
/// The least of a long name that is left when it is cut.
const SHORTEST_CUT: usize = 8;
/// A name this short is never cut.
const KEEP_CHARS: usize = 24;

/// The sentence of the question with the name cut short (ending in "…") until the sentence takes at most `rows` lines and `height` points
/// of `width` (the height as drawn: a line with an ellipsis may be taller than one without). A name that fits is left whole.
fn fit_name(ui: &egui::Ui, sentence: &dyn Fn(&str) -> String, name: &str, width: f32, rows: usize, height: f32) -> String {
    let rows_of = |text: &str| {
        let galley = phone_widgets::galley(ui, egui::RichText::new(text), Some(width));
        // more lines than there is room for, whichever way it is counted
        if galley.size().y > height { usize::MAX } else { galley.rows.len() }
    };
    let whole = sentence(name);
    if rows_of(&whole) <= rows {
        return whole;
    }
    let chars: Vec<char> = name.chars().collect();
    // a short name is not cut: when even that leaves no room the words scroll and the buttons stay
    if chars.len() <= KEEP_CHARS {
        return whole;
    }
    // the cut falls between words when the name has a space before it: a word is never cut in two (a name of one long word is)
    let cut = |k: usize| {
        let mut end = k;
        if end < chars.len() && !chars[end].is_whitespace() && !chars[end - 1].is_whitespace() {
            if let Some(space) = chars[..end].iter().rposition(|c| c.is_whitespace()) {
                end = space;
            }
        }
        format!("{}…", chars[..end].iter().collect::<String>().trim_end())
    };
    // the most characters of the name that still fit (the sentence only grows with the name)
    let (mut low, mut high) = (SHORTEST_CUT, chars.len());
    while low < high {
        let mid = (low + high).div_ceil(2);
        if rows_of(&sentence(&cut(mid))) <= rows {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    if low >= chars.len() {
        return whole;
    }
    sentence(&cut(low))
}

impl Ask {
    fn profile(name: &str, back_to: egui::Id) -> Ask {
        Ask { name: name.to_string(), title: msg!("window-profile-remove-title"), shown: name.to_string(), heard: name.to_string(), question: Box::new(|n| msg!("window-profile-remove-question", name = n)), back_to, focused: false, answers: None, shave: Shave::default() }
    }
}

/// The profile the person pressed the x of, while the question about it is up.
#[derive(Default)]
pub struct Remove {
    asking: Option<Ask>,
    /// The x to give focus back to, in the next frame (a widget is asked for focus where it is drawn).
    refocus: Option<egui::Id>,
}

impl Remove {
    /// (Only the tests draw this now: the computer's Sound tab lists your profiles with Remove, as the phone does, and the player has the buttons.)
    /// A saved profile's name with its x. True when the name was pressed (the profile is to be applied). The x only opens the
    /// question: nothing is removed by pressing it. The pair stays on one line when the row wraps.
    #[cfg(test)]
    pub fn pair(&mut self, ui: &mut egui::Ui, name: &str) -> bool {
        if phone::shell_in(ui.ctx()) == Shell::Phone {
            return toggle(ui, name, false).clicked();
        }
        let need = button_room(ui, name) + INNER + CROSS;
        // the room left on this row (a wrapping row's available width is the whole row)
        let left = ui.max_rect().right() - ui.cursor().left();
        if left < need && ui.cursor().left() > ui.max_rect().left() + 1.0 {
            ui.end_row();
        }
        let spacing = ui.spacing().item_spacing.x;
        ui.spacing_mut().item_spacing.x = INNER;
        let picked = toggle(ui, name, false).clicked();
        let tip = msg!("window-profile-remove-tip", name = name);
        // quieter than the name: no frame until the pointer is on it
        let cross = ui.add(egui::Button::new(mono_sized("×", 13.0).color(MUTED)).frame(false).min_size(egui::vec2(CROSS, 0.0)));
        cross.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &tip));
        let cross = cross.on_hover_text(&tip);
        if self.refocus == Some(cross.id) {
            cross.request_focus();
            self.refocus = None;
        }
        ui.spacing_mut().item_spacing.x = spacing;
        ui.add_space(GAP);
        if cross.clicked() {
            self.asking = Some(Ask::profile(name, cross.id));
        }
        picked
    }

    /// Open the question for this name from somewhere else (the phone's Remove). `back_to` is the widget that gets the focus back when
    /// the question is closed with Keep.
    pub fn ask(&mut self, name: &str, back_to: egui::Id) {
        self.asking = Some(Ask::profile(name, back_to));
    }

    /// The same question about something else (the phone's queue asks it about a track): its own title and sentence, Keep first.
    pub fn ask_about(&mut self, key: &str, title: String, name: &str, question: impl Fn(&str) -> String + 'static, back_to: egui::Id) {
        self.asking = Some(Ask { name: key.to_string(), title, shown: name.to_string(), heard: name.to_string(), question: Box::new(question), back_to, focused: false, answers: None, shave: Shave::default() });
    }

    /// The same question with its own words on the two answers (`yes` does it, `no` leaves everything as it is): the favourite that replaces
    /// the queue asks it with "Replace and play" and "Keep the queue".
    pub fn ask_about_with(&mut self, key: &str, title: String, name: &str, question: impl Fn(&str) -> String + 'static, back_to: egui::Id, answers: (String, String)) {
        self.ask_about(key, title, name, question, back_to);
        if let Some(ask) = &mut self.asking {
            ask.answers = Some(answers);
        }
    }

    /// What a screen reader hears of the name when it is more than what is shown (call after `ask_about`).
    pub fn also_hear(&mut self, full: &str) {
        if let Some(ask) = &mut self.asking {
            ask.heard = full.to_string();
        }
    }

    /// Is the question up? Back closes it (the answer is Keep).
    pub fn is_open(&self) -> bool {
        self.asking.is_some()
    }

    /// Close the question with the answer Keep, as the phone's Back does.
    pub fn close(&mut self) {
        if let Some(ask) = self.asking.take() {
            self.refocus = Some(ask.back_to);
        }
    }

    /// The question while there is one, over a backdrop that takes every press: nothing behind it can be reached. The name of
    /// the profile when the answer is Remove. Keep, Escape and a press outside all keep it. Focus starts on Keep, so Enter is safe,
    /// and goes back to the x when the question closes.
    pub fn dialog(&mut self, ctx: &egui::Context) -> Option<String> {
        let ask = self.asking.as_mut()?;
        let name = ask.name.clone();
        let title = ask.title.clone();
        let (yes_word, no_word) = ask.answers.clone().unwrap_or_else(|| (msg!("window-profile-remove-it"), msg!("window-profile-keep-it")));
        let full = (ask.question)(&ask.shown);
        let heard = (ask.question)(&ask.heard);
        let mut answer = None;
        let phone = phone::shell_in(&ctx) == Shell::Phone;
        let id = egui::Id::unique(egui::IdSalt::new("remove-saved-profile"));
        let mut modal = egui::Modal::new(id);
        if phone {
            // room inside the card, and the card sits above the small player and the bar when it fits there
            let shift = ((super::shell::BAR + super::shell::MINI + super::shell::insets(ctx).bottom - super::shell::insets(ctx).top) / 2.0).max(0.0);
            modal = modal.frame(egui::Frame::popup(&ctx.global_style()).inner_margin(egui::Margin::same(CARD_MARGIN as i8))).area(egui::Modal::default_area(id).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, -shift)));
        }
        let modal = modal.show(ctx, |ui| {
            if phone {
                // the card is as wide as the page's text plus the page's own margin: its edges line up with the page's
                ui.set_width((ctx.content_rect().width() - 2.0 * PAGE_MARGIN - 2.0 * CARD_MARGIN - 2.0).max(120.0));
                let width = ui.available_width();
                // a word of the title that is wider than the card makes the title smaller, never broken inside the word
                let widest = title.split_whitespace().map(|w| egui::WidgetText::from(egui::RichText::new(w).heading()).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Heading).size().x).fold(0.0, f32::max);
                let base = ui.style().text_styles.get(&egui::TextStyle::Heading).map_or(20.0, |f| f.size);
                let smaller = (widest > width - 2.0).then(|| (base * (width - 2.0) / widest).floor().max(12.0));
                let make = |text: &str| match smaller {
                    Some(size) => egui::RichText::new(text).heading().size(size),
                    None => egui::RichText::new(text).heading(),
                };
                let heading = make(title.as_str());
                let title_galley = egui::WidgetText::from(heading.clone()).into_galley(ui, Some(egui::TextWrapMode::Wrap), width, egui::TextStyle::Heading);
                // a word that fits with no room left for the space after it would start the next line with that space: the title is
                // drawn in the lines the galley made, each one from its first letter
                let title_lines = title_galley.rows.iter().map(|r| r.text().trim().to_string()).filter(|r| !r.is_empty()).collect::<Vec<_>>().join("\n");
                let heading = if title_galley.rows.iter().any(|r| r.text().starts_with(char::is_whitespace)) { make(&title_lines) } else { heading };
                let title_height = egui::WidgetText::from(heading.clone()).into_galley(ui, Some(egui::TextWrapMode::Wrap), width, egui::TextStyle::Heading).size().y;
                // the name is cut so that the sentence, the title and both buttons fit above the small player and the bar, whatever the text size
                let insets = super::shell::insets(ctx);
                let room = ctx.content_rect().height() - insets.top - insets.bottom - super::shell::BAR - super::shell::MINI - 2.0 * CARD_MARGIN - 6.0;
                // under the words: the gaps around the 8 point spaces and between the buttons, and the buttons
                let gap = ui.spacing().item_spacing.y;
                let buttons = 2.0 * phone::TOUCH + 16.0 + 4.0 * gap;
                // the words' own height: the title, the 4 point space, the sentence, and the gaps between them
                let beside = title_height + 4.0 + 2.0 * gap + WORDS_SLACK;
                let line = phone_widgets::galley(ui, egui::RichText::new("Ag"), Some(width)).size().y.max(1.0);
                // three lines for the name is plenty: the rest of the sentence takes the lines it takes without one
                let rest = phone_widgets::galley(ui, egui::RichText::new((ask.question)("")), Some(width)).rows.len();
                let shave = ask.shave.for_room(width, room);
                let rows = (((room - buttons - beside) / line).floor() as usize).clamp(1, rest.saturating_sub(1) + NAME_ROWS).saturating_sub(shave).max(1);
                let sentence = fit_name(ui, &ask.question, &ask.shown, width, rows, (room - buttons - beside).max(line));
                // the words scroll when even one line of the name and the title leave no room for the buttons: the buttons are never pushed out
                let shown = egui::ScrollArea::vertical().id_salt("remove-question-words").max_height((room - buttons).max(40.0)).auto_shrink([false, true]).show(ui, |ui| {
                    ui.add(egui::Label::new(heading).wrap());
                    ui.add_space(4.0);
                    let said = ui.add(egui::Label::new(sentence.as_str()).wrap());
                    if sentence != heard {
                        // a screen reader hears the whole name
                        said.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, heard.as_str()));
                    }
                });
                // the words did not fit what was made for them: one line less next time
                if shown.content_size.y > shown.inner_rect.height() + 0.5 && rows > 1 && ask.shave.more() {
                    ctx.request_repaint();
                }
            } else {
                ui.heading(title.as_str());
                ui.add_space(4.0);
                ui.label(full.as_str());
            }
            ui.add_space(8.0);
            if phone {
                // a finger: two buttons as wide as the question, 48 tall, Keep first and filled (the safe answer), Remove an outline (no key goes
                // to a button here, so nothing is focused)
                if phone_widgets::button_filled(ui, &no_word).clicked() {
                    answer = Some(false);
                }
                ui.add_space(8.0);
                if phone_widgets::button(ui, &yes_word).clicked() {
                    answer = Some(true);
                }
                return;
            }
            ui.horizontal(|ui| {
                if toggle(ui, &yes_word, false).clicked() {
                    answer = Some(true);
                }
                let keep = toggle(ui, &no_word, false);
                if !ask.focused {
                    keep.request_focus();
                    ask.focused = true;
                }
                if keep.clicked() {
                    answer = Some(false);
                }
            });
        });
        let yes = match answer {
            Some(yes) => yes,
            None if modal.should_close() => false,
            None => return None,
        };
        if let Some(ask) = self.asking.take() {
            if !yes {
                self.refocus = Some(ask.back_to);
            }
        }
        yes.then_some(name)
    }

    #[cfg(test)]
    fn asking(&self) -> Option<&str> {
        self.asking.as_ref().map(|a| a.name.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::tests::in_language;
    use crate::ui::gui::phone::narrow;

    fn row(ui: &mut egui::Ui, r: &mut Remove, names: &[&str], applied: &mut Vec<String>) {
        ui.horizontal_wrapped(|ui| {
            for n in names {
                if r.pair(ui, n) {
                    applied.push(n.to_string());
                }
            }
        });
    }

    /// Draw a few frames with these events, one after the other, and say what the question answered and what was applied.
    fn run(window: &narrow::Window, width: f32, r: &mut Remove, names: &[&str], frames: Vec<Vec<egui::Event>>) -> (Option<String>, Vec<String>) {
        let (mut answered, mut applied) = (None, Vec::new());
        for events in frames {
            window.frame_at(width, events, &mut |ui| {
                row(ui, r, names, &mut applied);
                answered = answered.take().or_else(|| r.dialog(ui.ctx()));
            });
        }
        (answered, applied)
    }

    fn press(at: egui::Pos2) -> Vec<Vec<egui::Event>> {
        let b = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        vec![vec![egui::Event::PointerMoved(at)], vec![b(true)], vec![b(false)], vec![]]
    }

    fn key(k: egui::Key) -> Vec<Vec<egui::Event>> {
        let e = |pressed| egui::Event::Key { key: k, physical_key: Some(k), pressed, repeat: false, modifiers: egui::Modifiers::NONE };
        vec![vec![e(true)], vec![e(false)], vec![]]
    }

    fn settle(window: &narrow::Window, width: f32, r: &mut Remove, names: &[&str]) -> narrow::Frame {
        let mut frame = None;
        for _ in 0..4 {
            frame = Some(window.frame_at(width, vec![], &mut |ui| {
                row(ui, r, names, &mut Vec::new());
                r.dialog(ui.ctx());
            }));
        }
        frame.unwrap()
    }

    const NAMES: [&str; 2] = ["Evening", "Quiet"];

    /// The question open for "Quiet", settled.
    fn open(window: &narrow::Window, width: f32) -> Remove {
        let mut r = Remove::default();
        let frame = settle(window, width, &mut r, &NAMES);
        run(window, width, &mut r, &NAMES, press(frame.pressable[3].center()));
        assert_eq!(r.asking(), Some("Quiet"));
        r
    }

    /// The question drawn alone in a phone window `width` wide and `height` tall, settled.
    fn question_in(window: &narrow::Window, r: &mut Remove, width: f32, height: f32) -> narrow::Frame {
        window.context().enable_accesskit();
        let mut frame = None;
        for _ in 0..4 {
            frame = Some(window.frame_in(width, height, vec![], &mut |ui| {
                r.dialog(ui.ctx());
            }));
        }
        frame.unwrap()
    }

    #[test]
    fn no_line_of_the_question_starts_with_a_space() {
        for (language, track) in [("en", true), ("en", false), ("nl", true), ("nl", false)] {
            in_language(language, || {
                for (zoom, width) in [(2.0, 240.0), (2.0, 200.0), (1.0, 360.0)] {
                    let window = narrow::Window::sized(zoom);
                    let mut r = Remove::default();
                    if track {
                        r.ask_about("track", msg!("window-queue-remove-title"), "Evening", |t| msg!("window-queue-remove-question", track = t), egui::Id::NULL.with("t"));
                    } else {
                        r.ask("Evening", egui::Id::NULL.with("p"));
                    }
                    let frame = question_in(&window, &mut r, width, 700.0);
                    // a line that starts with a space starts to the right of the others
                    assert!(frame.rows.iter().all(|r| !r.starts_with(char::is_whitespace)), "{language} track {track} zoom {zoom} width {width}: {:?}", frame.rows);
                    assert!(zoom < 2.0 || frame.rows.len() > 4, "the title is broken into lines at this size: {:?}", frame.rows);
                }
            });
        }
    }

    #[test]
    fn a_question_that_fits_is_never_cut_at_its_foot_at_any_height() {
        let long_words = "word ".repeat(60);
        for track in [false, true] {
            // the gap from the last line to Keep in a window with room to spare
            let mut roomy = Remove::default();
            roomy.ask("Evening", egui::Id::NULL.with("p"));
            let roomy = question_in(&narrow::Window::sized(2.0), &mut roomy, 240.0, 3000.0);
            let at = roomy.words.iter().position(|(_, t)| t.eq_ignore_ascii_case(&msg!("window-profile-keep-it"))).expect("Keep");
            let spare = roomy.words[at].0.top() - roomy.words[at - 1].0.bottom();
            for height in (360..=700).step_by(2) {
                let window = narrow::Window::sized(2.0);
                let mut r = Remove::default();
                if track {
                    r.ask_about("track", msg!("window-queue-remove-title"), long_words.trim(), |t| msg!("window-queue-remove-question", track = t), egui::Id::NULL.with("t"));
                } else {
                    r.ask(long_words.trim(), egui::Id::NULL.with("p"));
                }
                let frame = question_in(&window, &mut r, 240.0, height as f32);
                let at = frame.words.iter().position(|(_, t)| t.eq_ignore_ascii_case(&msg!("window-profile-keep-it"))).expect("Keep");
                // (a window so short that the sentence has scrolled out of the little room there is draws only the title)
                if at < 2 {
                    continue;
                }
                let gap = frame.words[at].0.top() - frame.words[at - 1].0.bottom();
                // less room than that between the last line and Keep means the words overflow their scroll area, which is only right when the name is already down to its least (a window too short for more)
                assert!(gap >= spare - 0.5 || frame.text.contains("Remove word…") || frame.text.contains("Take word…"), "track {track} height {height}: {gap} from the last line to Keep, {:?}", frame.words);
            }
        }
    }

    #[test]
    fn a_long_name_takes_three_lines_at_most_even_when_there_is_room_for_more() {
        let long_words = "word ".repeat(60);
        for language in ["en", "nl"] {
            in_language(language, || {
                for (zoom, width, height) in [(1.0, 360.0, 780.0), (2.0, 240.0, 700.0)] {
                    let window = narrow::Window::sized(zoom);
                    let mut r = Remove::default();
                    r.ask(long_words.trim(), egui::Id::NULL.with("p"));
                    let frame = question_in(&window, &mut r, width, height);
                    let with_name = frame.rows.iter().filter(|row| row.contains("word")).count();
                    assert!((1..=NAME_ROWS).contains(&with_name), "{language} zoom {zoom}: the name takes {with_name} lines: {:?}", frame.rows);
                }
            });
        }
    }

    #[test]
    fn the_question_keeps_keep_and_remove_in_view_whatever_the_name_the_language_or_the_text() {
        let long_words = "word ".repeat(60);
        let one_word = "x".repeat(300);
        for language in ["en", "nl"] {
            in_language(language, || {
                for (zoom, width, height) in [(2.0, 240.0, 520.0), (1.0, 360.0, 780.0), (2.0, 240.0, 380.0)] {
                    for name in [long_words.trim(), one_word.as_str(), "Evening"] {
                        for track in [false, true] {
                            let window = narrow::Window::sized(zoom);
                            let mut r = Remove::default();
                            if track {
                                r.ask_about("track", msg!("window-queue-remove-title"), name, |t| msg!("window-queue-remove-question", track = t), egui::Id::NULL.with("t"));
                            } else {
                                r.ask(name, egui::Id::NULL.with("p"));
                            }
                            let frame = question_in(&window, &mut r, width, height);
                            // the small player and the bar take the foot of the window
                            let floor = height - crate::ui::gui::shell::BAR - crate::ui::gui::shell::MINI;
                            let who = format!("{language} {width}x{height} zoom {zoom} {} name of {} characters", if track { "track" } else { "profile" }, name.len());
                            for word in [msg!("window-profile-keep-it"), msg!("window-profile-remove-it")] {
                                let found = frame.words.iter().filter(|(_, t)| t.eq_ignore_ascii_case(&word)).map(|(rect, _)| *rect).next();
                                let Some(rect) = found else { panic!("{who}: no {word} in {}", frame.text) };
                                assert!(rect.top() >= 0.0 && rect.bottom() <= floor && rect.left() >= 0.0 && rect.right() <= width, "{who}: {word} is at {rect:?}, the floor is {floor}");
                            }
                            // a question that fits is shown whole: the scroll area is as tall as the words, so no line is cut at its foot (the gap
                            // from the last line to Keep is the one a window with room to spare has)
                            // (not Dutch at the largest text: its title alone takes four lines there, and the words scroll)
                            if height >= 500.0 && (language == "en" || zoom < 2.0) {
                                let gap = |frame: &narrow::Frame| {
                                    let at = frame.words.iter().position(|(_, t)| t.eq_ignore_ascii_case(&msg!("window-profile-keep-it"))).expect("Keep");
                                    frame.words[at].0.top() - frame.words[at - 1].0.bottom()
                                };
                                let mut roomy = Remove::default();
                                roomy.ask("Evening", egui::Id::NULL.with("p"));
                                let spare = gap(&question_in(&narrow::Window::sized(zoom), &mut roomy, width, 3000.0));
                                assert!(gap(&frame) >= spare - 0.5, "{who}: the last line is cut, {} from Keep where {spare} is whole", gap(&frame));
                            }
                            // a long name is cut with an ellipsis, a screen reader hears all of it
                            // (a window so short that the words scroll shows only the first of them: the buttons are what must be in view there)
                            if name.len() > 100 && height >= 500.0 {
                                assert!(frame.text.contains('…'), "{who}: the name is not cut: {}", frame.text);
                                let sentence = if track { msg!("window-queue-remove-question", track = name) } else { msg!("window-profile-remove-question", name = name) };
                                assert!(frame.nodes.iter().any(|n| n.label() == Some(sentence.as_str()) || n.value() == Some(sentence.as_str())), "{who}: a screen reader does not hear the whole name: {:?}", frame.nodes.iter().map(|n| (n.role(), n.label().map(|l| l.len()), n.value().map(|l| l.len()))).collect::<Vec<_>>());
                            } else if name.len() <= 100 {
                                assert!(!frame.text.contains('…'), "{who}: a short name was cut");
                            }
                        }
                    }
                }
            });
        }
    }

    #[test]
    fn the_question_on_the_phone_has_a_filled_keep_and_no_other_filled_button() {
        use egui::epaint::Shape;
        fn filled(shape: &Shape, n: &mut usize) {
            match shape {
                Shape::Rect(r) if r.fill == crate::ui::gui::theme::PAPER => *n += 1,
                Shape::Vec(v) => v.iter().for_each(|s| filled(s, n)),
                _ => {}
            }
        }
        for width in [300.0, 900.0] {
            let ctx = egui::Context::default();
            // (the card fades in: without that the colours are not yet whole)
            ctx.global_style_mut(|s| s.animation_time = 0.0);
            let mut r = Remove::default();
            r.ask("Evening", egui::Id::NULL.with("p"));
            let mut count = 0;
            for _ in 0..3 {
                let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 600.0))), ..Default::default() };
                let mut out = ctx.run_ui(input, |ui| {
                    r.dialog(ui.ctx());
                });
                out.textures_delta.clear();
                count = 0;
                out.shapes.iter().for_each(|c| filled(&c.shape, &mut count));
            }
            // the computer's window keeps its own look for the question
            assert_eq!(count, if width < 400.0 { 1 } else { 0 }, "width {width}");
        }
    }

    #[test]
    fn the_phone_question_fills_keep_and_leaves_remove_an_outline() {
        use egui::epaint::Shape;
        fn rects(shape: &Shape, out: &mut Vec<egui::epaint::RectShape>) {
            match shape {
                Shape::Rect(r) => out.push(r.clone()),
                Shape::Vec(v) => v.iter().for_each(|s| rects(s, out)),
                _ => {}
            }
        }
        let ctx = egui::Context::default();
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(300.0, 300.0))), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            phone_widgets::button_filled(ui, "Keep");
            phone_widgets::button(ui, "Remove");
        });
        out.textures_delta.clear();
        let mut all = Vec::new();
        out.shapes.iter().for_each(|c| rects(&c.shape, &mut all));
        let buttons: Vec<_> = all.iter().filter(|r| r.stroke.width == 1.0).collect();
        assert_eq!(buttons.len(), 2, "{all:?}");
        assert_eq!(buttons[0].fill, crate::ui::gui::theme::PAPER, "Keep is filled");
        assert_ne!(buttons[1].fill, crate::ui::gui::theme::PAPER, "Remove is an outline");
    }

    #[test]
    fn an_x_by_each_saved_name_on_the_computer_and_none_on_the_phone() {
        let window = narrow::Window::new();
        let wide = settle(&window, 640.0, &mut Remove::default(), &NAMES);
        assert_eq!(wide.pressable.len(), 4, "a name and an x, twice");
        let phone = settle(&window, 360.0, &mut Remove::default(), &NAMES);
        assert_eq!(phone.pressable.len(), 2, "the phone keeps its own layout");
    }

    #[test]
    fn remove_gives_the_name_keep_gives_nothing_and_asking_removes_nothing() {
        for language in ["en", "nl"] {
            in_language(language, || {
                let window = narrow::Window::new();
                let mut r = Remove::default();
                let frame = settle(&window, 640.0, &mut r, &NAMES);
                let (said, applied) = run(&window, 640.0, &mut r, &NAMES, press(frame.pressable[3].center()));
                assert_eq!((said, applied), (None, vec![]), "{language}: pressing the x only asks");
                assert_eq!(r.asking(), Some("Quiet"));
                let asked = settle(&window, 640.0, &mut r, &NAMES);
                let shown = asked.text.to_lowercase();
                let (question, remove, keep) = if language == "en" { ("remove quiet? you can't get it back.", "remove", "keep") } else { ("quiet verwijderen? dit kun je niet terugdraaien.", "verwijderen", "houden") };
                assert!(shown.contains(question) && shown.contains(keep), "{shown}");
                let find = |word: &str| asked.words.iter().find(|(_, t)| t.to_lowercase() == word).map(|(r, _)| r.center()).unwrap_or_else(|| panic!("no {word} in {shown}"));
                let mut again = Remove { asking: r.asking.take(), refocus: None };
                let (said, _) = run(&window, 640.0, &mut again, &NAMES, press(find(keep)));
                assert_eq!((said, again.asking()), (None, None), "keeping asks for nothing and closes");
                let mut r = open(&window, 640.0);
                settle(&window, 640.0, &mut r, &NAMES);
                let (said, _) = run(&window, 640.0, &mut r, &NAMES, press(find(remove)));
                assert_eq!(said.as_deref(), Some("Quiet"));
                assert_eq!(r.asking(), None);
            });
        }
    }

    #[test]
    fn escape_and_enter_keep_the_profile_and_focus_goes_back_to_the_x() {
        let window = narrow::Window::new();
        let mut r = open(&window, 640.0);
        settle(&window, 640.0, &mut r, &NAMES);
        let back = r.asking.as_ref().unwrap().back_to;
        let (said, _) = run(&window, 640.0, &mut r, &NAMES, key(egui::Key::Escape));
        assert_eq!((said, r.asking()), (None, None), "Escape keeps it and closes the question");
        settle(&window, 640.0, &mut r, &NAMES);
        assert_eq!(window.context().memory(|m| m.focused()), Some(back), "focus is back on the x that opened it");
        // Enter right after the question opens presses the button that has focus: that is Keep, never Remove
        let mut r = open(&window, 640.0);
        settle(&window, 640.0, &mut r, &NAMES);
        let (said, _) = run(&window, 640.0, &mut r, &NAMES, key(egui::Key::Enter));
        assert_eq!((said, r.asking()), (None, None), "Enter on the starting focus keeps it");
    }

    #[test]
    fn a_press_outside_the_question_keeps_the_profile_and_reaches_nothing_behind_it() {
        let window = narrow::Window::new();
        let mut r = open(&window, 640.0);
        let frame = settle(&window, 640.0, &mut r, &NAMES);
        // on the first name, behind the question's backdrop: it must not be applied, and nothing is removed
        let (said, applied) = run(&window, 640.0, &mut r, &NAMES, press(frame.pressable[0].center()));
        assert_eq!((said, applied), (None, vec![]), "the name behind the backdrop was not pressed");
        assert_eq!(r.asking(), None, "a press outside closes the question without removing anything");
        // anywhere else on the page too
        let mut r = open(&window, 640.0);
        settle(&window, 640.0, &mut r, &NAMES);
        let (said, applied) = run(&window, 640.0, &mut r, &NAMES, press(egui::pos2(630.0, 700.0)));
        assert_eq!((said, applied), (None, vec![]));
        assert_eq!(r.asking(), None);
    }

    #[test]
    fn the_x_is_a_button_with_the_name_of_what_it_removes_for_a_screen_reader() {
        for (language, label) in [("en", "Remove Quiet"), ("nl", "Verwijder Quiet")] {
            in_language(language, || {
                let window = narrow::Window::new();
                let frame = settle(&window, 640.0, &mut Remove::default(), &NAMES);
                let at = frame.pressable[3].center();
                let mut r = Remove::default();
                let mut labels = Vec::new();
                let b = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
                for events in [vec![egui::Event::PointerMoved(at)], vec![b(true)], vec![b(false)], vec![]] {
                    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 8000.0))), events, ..Default::default() };
                    let out = window.context().run_ui(input, |ui| row(ui, &mut r, &NAMES, &mut Vec::new()));
                    for e in out.platform_output.events {
                        if let egui::output::OutputEvent::Clicked(info) = e {
                            labels.push((info.role, info.label));
                        }
                    }
                }
                // the button's own text comes first and the name for a screen reader after it, which is the one that is kept
                assert_eq!(labels.last(), Some(&(egui::Role::Button, Some(label.to_string()))), "{language}: {labels:?}");
            });
        }
    }

    #[test]
    fn each_name_keeps_its_x_on_its_line_with_a_clear_gap_to_the_next_pair() {
        let names = ["Evening", "Movie night", "Evening with the whole family", "Another long profile name here"];
        for language in ["en", "nl"] {
            in_language(language, || {
                let window = narrow::Window::new();
                for width in (600..=900).step_by(3).map(|w| w as f32) {
                    let frame = settle(&window, width, &mut Remove::default(), &names);
                    assert_eq!(frame.pressable.len(), 8);
                    for i in 0..4 {
                        let (name, cross) = (frame.pressable[2 * i], frame.pressable[2 * i + 1]);
                        assert!((name.center().y - cross.center().y).abs() < 1.0, "{width}: the x is on its name's line");
                        let inner = cross.left() - name.right();
                        assert!((0.0..=6.0).contains(&inner), "{width}: the x sits against its name, {inner}");
                        assert!(cross.width() < name.width(), "{width}: the x is the smaller thing");
                        if let Some(next) = frame.pressable.get(2 * i + 2) {
                            if (next.center().y - cross.center().y).abs() < 1.0 {
                                let gap = next.left() - cross.right();
                                assert!(gap >= 14.0 && gap > 3.0 * inner, "{width}: a clear gap to the next pair, {gap} against {inner}");
                            }
                        }
                    }
                    if width == 600.0 {
                        let lines: std::collections::BTreeSet<i32> = (0..4).map(|i| frame.pressable[2 * i].center().y as i32).collect();
                        assert!(lines.len() > 1, "the row wraps here, so the pairs are tested across lines");
                    }
                }
            });
        }
    }

    #[test]
    fn lines_taken_off_the_name_stop_at_the_most_and_start_again_when_the_room_changes() {
        let mut shave = Shave::default();
        assert_eq!(shave.for_room(300.0, 400.0), 0, "nothing is taken off at first");
        for _ in 0..Shave::MOST {
            assert!(shave.more());
        }
        assert!(!shave.more(), "there is a most");
        assert_eq!(shave.for_room(300.0, 400.0), Shave::MOST, "the same room keeps what was taken off");
        assert_eq!(shave.for_room(300.4, 399.6), Shave::MOST, "a fraction of a point is the same room");
        // the phone turned, or the text size changed, while the question stayed open
        assert_eq!(shave.for_room(400.0, 300.0), 0, "another room counts again from nothing");
        assert!(shave.more());
        assert_eq!(shave.for_room(400.0, 301.0), 0, "a room that is one point lower is another room");
    }

    #[test]
    fn the_lines_a_question_took_off_its_name_are_used_while_its_room_stays_and_dropped_when_it_changes() {
        let long_words = "word ".repeat(60);
        let window = narrow::Window::sized(1.0);
        let mut r = Remove::default();
        r.ask(long_words.trim(), egui::Id::NULL.with("p"));
        let lines = |r: &Remove| r.asking.as_ref().map(|a| (a.shave.lines, a.shave.room)).expect("the question is open");
        assert_eq!(lines(&r), (0, None), "nothing is taken off before it is drawn");
        let draw = |r: &mut Remove, height: f32| {
            let mut frame = None;
            for _ in 0..3 {
                frame = Some(window.frame_in(360.0, height, vec![], &mut |ui| {
                    r.dialog(ui.ctx());
                }));
            }
            frame.unwrap().rows.iter().filter(|row| row.contains("word")).count()
        };
        let whole = draw(&mut r, 780.0);
        assert_eq!((whole, lines(&r).0), (NAME_ROWS, 0), "a name with room is cut at its most, and nothing is taken off");
        // the words did not fit once (the font is taller than measured): a line of the name goes, and it stays gone while the room is the same
        assert!(r.asking.as_mut().unwrap().shave.more());
        assert_eq!(draw(&mut r, 780.0), NAME_ROWS - 1);
        assert_eq!(draw(&mut r, 780.0), NAME_ROWS - 1);
        // the window changed under the open question: the old count does not cut the name in the new room
        let new_room = draw(&mut r, 760.0);
        assert_eq!((new_room, lines(&r).0), (NAME_ROWS, 0));
    }
}
