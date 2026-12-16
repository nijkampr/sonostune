//! The box for one line of text. Every one-line box in the window is made here (see `theme::line_edit`). On a phone the box also
//! says to the keyboard (`ime`) what it holds while it has the focus, takes what the keyboard changed in it at the start of its turn,
//! and has a menu after a long press: Paste, and Copy, Cut and Select all when they apply (#311).
//! On a computer the box is egui's own, and its right click menu is not there.

use eframe::egui;

use crate::app::phone_text::{self, PhoneText};
use crate::i18n::msg;

/// A box as the keyboard sees it: the text, and the selection (start and end, in characters; equal for a plain cursor).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub text: String,
    pub from: usize,
    pub to: usize,
}

impl View {
    pub fn new(text: &str, from: usize, to: usize) -> View {
        let n = text.chars().count();
        let (a, b) = (from.min(to).min(n), from.max(to).min(n));
        View { text: text.to_string(), from: a, to: b }
    }
}

/// What the keyboard changed: the characters `from..to` of the box are replaced by `with`, and the selection then is `sel`. A change of
/// the cursor alone has nothing to replace (`from == to`, `with` empty).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub from: usize,
    pub to: usize,
    pub with: String,
    pub sel: (usize, usize),
}

/// Make the edit in `text`, keeping to `limit` characters (what does not fit is left off), and give the selection afterwards.
pub fn apply(text: &mut String, edit: &Edit, limit: Option<usize>) -> (usize, usize) {
    let n = text.chars().count();
    let from = edit.from.min(n);
    let to = edit.to.min(n).max(from);
    let room = limit.map(|l| l.saturating_sub(n - (to - from)));
    let with: String = match room {
        Some(room) => edit.with.chars().take(room).collect(),
        None => edit.with.clone(),
    };
    let byte = |i: usize, text: &str| text.char_indices().nth(i).map_or(text.len(), |(b, _)| b);
    let (a, b) = (byte(from, text), byte(to, text));
    text.replace_range(a..b, &with);
    let len = text.chars().count();
    if with.chars().count() < edit.with.chars().count() {
        // what was left off decides where the cursor is: after what was put in
        let end = (from + with.chars().count()).min(len);
        return (end, end);
    }
    (edit.sel.0.min(len), edit.sel.1.min(len))
}

/// What kind of text a box takes, which decides the keyboard it gets on a phone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// A message or a name: suggestions, corrections and a capital at the start of a sentence.
    #[default]
    Text,
    /// An address or a link: the keyboard for addresses, no corrections.
    Address,
    /// A whole number.
    Number,
    /// A time of day (`21:00`).
    Time,
}

/// The box that has the focus, as it reports itself after each turn. Only the phone's keyboard (`ime`) reads it.
#[derive(Clone, Debug)]
#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
pub struct Report {
    pub id: egui::Id,
    pub view: View,
    pub kind: Kind,
}

// the keyboard and the box leave each other notes in the context's memory, one of each kind at a time (the types tell them apart)
pub(super) fn note_key() -> egui::Id {
    egui::Id::NULL
}

/// A box with the focus says what it holds. Kept for one turn, in memory only.
fn report(ctx: &egui::Context, report: Report) {
    ctx.data_mut(|d| d.insert_temp(note_key(), report));
}

/// The edit waiting for box `id`, once. One for another box is dropped.
fn take_edit(ctx: &egui::Context, id: egui::Id) -> Option<Edit> {
    let waiting = ctx.data_mut(|d| {
        let waiting = d.get_temp::<(egui::Id, Edit)>(note_key());
        d.remove::<(egui::Id, Edit)>(note_key());
        waiting
    });
    waiting.and_then(|(to, edit)| (to == id).then_some(edit))
}

/// A one-line box. The text sits in the middle of the box, whatever its height: on a phone every box is as tall as a finger, and
/// without this the text sticks to the top of it.
pub struct Line<'a> {
    text: &'a mut String,
    kind: Kind,
    hint: Option<egui::WidgetText>,
    width: Option<f32>,
    min_size: Option<egui::Vec2>,
    limit: Option<usize>,
    salt: Option<egui::IdSalt>,
}

impl<'a> Line<'a> {
    pub fn new(text: &'a mut String) -> Self {
        Line { text, kind: Kind::Text, hint: None, width: None, min_size: None, limit: None, salt: None }
    }

    /// The keyboard the box asks for on a phone (a message is the default).
    pub fn kind(mut self, kind: Kind) -> Self {
        self.kind = kind;
        self
    }

    pub fn hint_text(mut self, hint: impl Into<egui::WidgetText>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn desired_width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn min_size(mut self, size: egui::Vec2) -> Self {
        self.min_size = Some(size);
        self
    }

    pub fn char_limit(mut self, limit: usize) -> Self {
        self.limit = Some(limit);
        self
    }

    pub fn id_salt(mut self, salt: impl egui::AsIdSalt) -> Self {
        self.salt = Some(egui::IdSalt::new(salt));
        self
    }
}

/// What the menu after a long press offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Cut,
    Copy,
    Paste,
    SelectAll,
}

impl Item {
    fn label(self) -> String {
        match self {
            Item::Cut => msg!("window-text-cut"),
            Item::Copy => msg!("window-text-copy"),
            Item::Paste => msg!("window-text-paste"),
            Item::SelectAll => msg!("window-text-select-all"),
        }
    }
}

/// What the menu offers for a box holding `text` with the selection `sel`: Paste always (the clipboard is not looked at before the
/// person asks), Cut and Copy when something is selected, Select all when there is text that is not all selected.
pub fn items(text: &str, sel: (usize, usize)) -> Vec<Item> {
    let n = text.chars().count();
    let mut out = Vec::new();
    if sel.0 != sel.1 {
        out.push(Item::Cut);
        out.push(Item::Copy);
    }
    out.push(Item::Paste);
    if n > 0 && sel != (0, n) {
        out.push(Item::SelectAll);
    }
    out
}

/// What an item did: the text that went to the clipboard, and the selection afterwards.
#[derive(Debug, PartialEq, Eq)]
pub struct Done {
    pub copied: Option<String>,
    pub sel: (usize, usize),
}

/// Do one item of the menu on `text`. `clipboard` is asked only for Paste.
pub fn run(item: Item, text: &mut String, sel: (usize, usize), limit: Option<usize>, clipboard: impl FnOnce() -> Option<String>) -> Done {
    let n = text.chars().count();
    let (a, b) = (sel.0.min(sel.1).min(n), sel.0.max(sel.1).min(n));
    let chosen: String = text.chars().skip(a).take(b - a).collect();
    match item {
        Item::Copy => Done { copied: (!chosen.is_empty()).then_some(chosen), sel: (a, b) },
        Item::Cut => {
            let sel = apply(text, &Edit { from: a, to: b, with: String::new(), sel: (a, a) }, limit);
            Done { copied: (!chosen.is_empty()).then_some(chosen), sel }
        }
        Item::Paste => {
            let pasted: String = phone_text::one_line(&clipboard().unwrap_or_default()).chars().take(phone_text::LONGEST_PASTE).collect();
            if pasted.is_empty() {
                return Done { copied: None, sel: (a, b) };
            }
            let end = a + pasted.chars().count();
            let sel = apply(text, &Edit { from: a, to: b, with: pasted, sel: (end, end) }, limit);
            Done { copied: None, sel }
        }
        Item::SelectAll => Done { copied: None, sel: (0, n) },
    }
}

#[cfg(test)]
thread_local! {
    /// A phone for the tests of this thread (the real one is one for the whole program).
    pub(super) static TEST_PHONE: std::cell::RefCell<Option<std::sync::Arc<dyn PhoneText>>> = const { std::cell::RefCell::new(None) };
}

fn phone() -> Option<std::sync::Arc<dyn PhoneText>> {
    #[cfg(test)]
    if let Some(p) = TEST_PHONE.with(|p| p.borrow().clone()) {
        return Some(p);
    }
    phone_text::phone().cloned()
}

/// The selection the menu of a box works on while it is open.
#[derive(Clone, Copy)]
struct MenuSelection((usize, usize));

fn set_selection(ctx: &egui::Context, id: egui::Id, sel: (usize, usize)) {
    let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(sel.0), egui::text::CCursor::new(sel.1))));
    egui::TextEdit::store_state(ctx, id, state);
}

fn selection(ctx: &egui::Context, id: egui::Id, n: usize) -> (usize, usize) {
    let range = egui::TextEdit::load_state(ctx, id).and_then(|s| s.cursor.char_range());
    range.map_or((n, n), |r| {
        let [a, b] = r.sorted_cursors();
        (usize::from(a.index).min(n), usize::from(b.index).min(n))
    })
}

impl egui::Widget for Line<'_> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let Line { text, kind, hint, width, min_size, limit, salt } = self;
        let id = match salt {
            Some(salt) => ui.make_persistent_id(salt),
            None => {
                let id = ui.next_auto_id();
                ui.skip_ahead_auto_ids(1);
                id
            }
        };
        let ctx = ui.ctx().clone();
        // what the keyboard changed since the last turn, made at the start of this one: the page that reads the box after it (Enter, a save) finds it there
        if let Some(edit) = take_edit(&ctx, id) {
            let sel = apply(text, &edit, limit);
            set_selection(&ctx, id, sel);
        }
        let mut edit = egui::TextEdit::singleline(&mut *text).align(egui::Align2::LEFT_CENTER).id(id);
        if let Some(hint) = hint {
            edit = edit.hint_text(hint);
        }
        if let Some(width) = width {
            edit = edit.desired_width(width);
        }
        if let Some(size) = min_size {
            edit = edit.min_size(size);
        }
        if let Some(limit) = limit {
            edit = edit.char_limit(limit);
        }
        let out = edit.show(ui);
        let response = out.response.response;
        let n = text.chars().count();
        if response.has_focus() {
            let sel = out.cursor_range.map_or((n, n), |r| {
                let [a, b] = r.sorted_cursors();
                (usize::from(a.index).min(n), usize::from(b.index).min(n))
            });
            report(&ctx, Report { id, view: View::new(text, sel.0, sel.1), kind });
        }
        if let Some(phone) = phone() {
            // The menu stays open after a click on Select all (a long press puts the cursor down, so Copy and Cut only come after it), and a
            // box that gave up the focus to the menu forgets its selection: the menu keeps its own.
            let shown = egui::Popup::context_menu(&response).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                let sel = ctx.data_mut(|d| d.get_temp::<MenuSelection>(id)).map_or_else(|| selection(&ctx, id, n), |m| m.0);
                ctx.data_mut(|d| d.insert_temp(id, MenuSelection(sel)));
                for item in items(text, sel) {
                    let button = egui::Button::new(item.label()).min_size(egui::vec2(160.0, super::phone::TOUCH));
                    if ui.add(button).clicked() {
                        let done = run(item, text, sel, limit, || phone.paste());
                        if let Some(copied) = done.copied {
                            ctx.copy_text(copied);
                        }
                        set_selection(&ctx, id, done.sel);
                        ctx.data_mut(|d| d.insert_temp(id, MenuSelection(done.sel)));
                        response.request_focus();
                        if item != Item::SelectAll {
                            ui.close();
                        }
                    }
                }
            });
            if shown.is_none() {
                ctx.data_mut(|d| d.remove::<MenuSelection>(id));
            }
        }
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::gui::ime;
    use crate::ui::gui::phone::narrow;

    fn tap(pos: egui::Pos2, pressed: bool, button: egui::PointerButton) -> egui::Event {
        egui::Event::PointerButton { pos, button, pressed, modifiers: egui::Modifiers::NONE }
    }

    fn key(key: egui::Key, pressed: bool) -> egui::Event {
        egui::Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers: egui::Modifiers::NONE }
    }

    /// A one-line box in a phone's window, with a finger on it so it has the focus.
    struct Page {
        window: narrow::Window,
        text: String,
        entered: bool,
        limit: Option<usize>,
        kind: Kind,
        /// What the window asked to copy, in order.
        copied: Vec<String>,
    }

    const AT: egui::Pos2 = egui::pos2(40.0, 20.0);

    impl Page {
        fn new(text: &str) -> Page {
            let mut page = Page { window: narrow::Window::new(), text: text.to_string(), entered: false, limit: None, kind: Kind::Text, copied: Vec::new() };
            page.frame(vec![egui::Event::PointerMoved(AT)]);
            page.frame(vec![tap(AT, true, egui::PointerButton::Primary)]);
            page.frame(vec![tap(AT, false, egui::PointerButton::Primary)]);
            page.frame(vec![]);
            page
        }

        fn frame(&mut self, events: Vec<egui::Event>) -> narrow::Frame {
            let Page { window, text, entered, limit, kind, copied } = self;
            window.frame(events, &mut |ui| {
                let mut line = Line::new(text).id_salt("name").kind(*kind);
                if let Some(limit) = limit {
                    line = line.char_limit(*limit);
                }
                let field = ui.add(line);
                copied.extend(ui.ctx().output(|o| o.commands.iter().filter_map(|c| if let egui::OutputCommand::CopyText(t) = c { Some(t.clone()) } else { None }).collect::<Vec<_>>()));
                if *entered || (field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                    *entered = true;
                }
            })
        }

        fn id(&self) -> egui::Id {
            // the same id as the box made for itself: salt "name" in the window's first ui
            let report = ime::take_report(self.window.context()).expect("the box has the focus and says so");
            ime::report_back(self.window.context(), report.clone());
            report.id
        }

        fn selection(&self) -> (usize, usize) {
            selection(self.window.context(), self.id(), self.text.chars().count())
        }
    }

    #[test]
    fn a_box_with_the_focus_says_what_it_holds_and_where_the_cursor_is() {
        let mut page = Page::new("Quiet");
        page.frame(vec![]);
        let report = ime::take_report(page.window.context()).expect("a focused box reports");
        assert_eq!(report.view.text, "Quiet");
        assert_eq!(report.kind, Kind::Text);
        assert!(report.view.from <= report.view.to && report.view.to <= 5);
    }

    #[test]
    fn a_box_without_the_focus_says_nothing() {
        let window = narrow::Window::new();
        let mut text = "Quiet".to_string();
        window.frame(vec![], &mut |ui| {
            ui.add(Line::new(&mut text));
        });
        assert!(ime::take_report(window.context()).is_none());
    }

    #[test]
    fn the_kind_of_the_box_is_what_it_reports() {
        let mut page = Page::new("");
        page.kind = Kind::Address;
        page.frame(vec![]);
        assert_eq!(ime::take_report(page.window.context()).unwrap().kind, Kind::Address);
    }

    #[test]
    fn a_word_the_keyboard_was_composing_is_in_the_box_when_enter_comes_in_the_same_turn() {
        // a word still being composed, then Enter in the same turn: the word is in the box when Enter ends it, once
        let mut page = Page::new("");
        let id = page.id();
        ime::send_edit(page.window.context(), id, Edit { from: 0, to: 0, with: "Quiet".into(), sel: (5, 5) });
        page.frame(vec![key(egui::Key::Enter, true), key(egui::Key::Enter, false)]);
        assert_eq!(page.text, "Quiet");
        assert!(page.entered, "Enter pressed in the box, after the word");
    }

    #[test]
    fn an_edit_is_made_once() {
        let mut page = Page::new("ab");
        let id = page.id();
        ime::send_edit(page.window.context(), id, Edit { from: 2, to: 2, with: "c".into(), sel: (3, 3) });
        page.frame(vec![]);
        page.frame(vec![]);
        page.frame(vec![]);
        assert_eq!(page.text, "abc");
    }

    #[test]
    fn a_correction_in_the_middle_leaves_the_rest_and_puts_the_cursor_after_it() {
        let mut page = Page::new("hello wrld there");
        let id = page.id();
        ime::send_edit(page.window.context(), id, Edit { from: 7, to: 7, with: "o".into(), sel: (8, 8) });
        page.frame(vec![]);
        assert_eq!(page.text, "hello world there");
        assert_eq!(page.selection(), (8, 8));
        // a cursor moved by the keyboard alone
        ime::send_edit(page.window.context(), id, Edit { from: 0, to: 0, with: String::new(), sel: (2, 5) });
        page.frame(vec![]);
        assert_eq!(page.text, "hello world there");
        assert_eq!(page.selection(), (2, 5));
    }

    #[test]
    fn the_keyboard_cannot_get_past_the_limit_of_the_box() {
        let mut page = Page::new("abc");
        page.limit = Some(5);
        let id = page.id();
        ime::send_edit(page.window.context(), id, Edit { from: 3, to: 3, with: "defgh".into(), sel: (8, 8) });
        page.frame(vec![]);
        assert_eq!(page.text, "abcde");
    }

    #[test]
    fn an_edit_for_another_box_is_not_made_here() {
        let mut page = Page::new("abc");
        let other = egui::Id::unique("another");
        ime::send_edit(page.window.context(), other, Edit { from: 0, to: 0, with: "x".into(), sel: (1, 1) });
        page.frame(vec![]);
        assert_eq!(page.text, "abc");
    }

    #[test]
    fn the_menu_offers_paste_always_and_the_rest_when_they_apply() {
        assert_eq!(items("", (0, 0)), vec![Item::Paste]);
        assert_eq!(items("hello", (5, 5)), vec![Item::Paste, Item::SelectAll]);
        assert_eq!(items("hello", (1, 3)), vec![Item::Cut, Item::Copy, Item::Paste, Item::SelectAll]);
        assert_eq!(items("hello", (0, 5)), vec![Item::Cut, Item::Copy, Item::Paste]);
    }

    #[test]
    fn copy_cut_paste_and_select_all_on_a_text() {
        let nothing = || -> Option<String> { panic!("the clipboard is only read for a paste") };
        let mut text = "hello world".to_string();
        assert_eq!(run(Item::Copy, &mut text, (0, 5), None, nothing), Done { copied: Some("hello".into()), sel: (0, 5) });
        assert_eq!(text, "hello world");
        assert_eq!(run(Item::Cut, &mut text, (5, 11), None, nothing), Done { copied: Some(" world".into()), sel: (5, 5) });
        assert_eq!(text, "hello");
        assert_eq!(run(Item::SelectAll, &mut text, (1, 1), None, nothing).sel, (0, 5));
        let done = run(Item::Paste, &mut text, (0, 5), None, || Some("a\nb".to_string()));
        assert_eq!((text.as_str(), done.sel), ("a b", (3, 3)));
        assert_eq!(done.copied, None);
    }

    #[test]
    fn a_paste_with_lines_is_one_line_inside_the_limit_and_an_empty_clipboard_pastes_nothing() {
        let mut text = "ab".to_string();
        run(Item::Paste, &mut text, (1, 1), Some(6), || Some("1\r\n2\n3\n4".to_string()));
        assert_eq!(text, "a1 2 b".to_string().chars().take(6).collect::<String>());
        let mut text = "ab".to_string();
        assert_eq!(run(Item::Paste, &mut text, (1, 1), None, || None).sel, (1, 1));
        assert_eq!(run(Item::Paste, &mut text, (1, 1), None, || Some(String::new())).sel, (1, 1));
        assert_eq!(text, "ab");
        let mut text = String::new();
        run(Item::Paste, &mut text, (0, 0), None, || Some("x".repeat(phone_text::LONGEST_PASTE + 50)));
        assert_eq!(text.chars().count(), phone_text::LONGEST_PASTE);
    }

    #[test]
    fn copy_of_nothing_copies_nothing() {
        let mut text = "hello".to_string();
        assert_eq!(run(Item::Copy, &mut text, (2, 2), None, || None).copied, None);
        assert_eq!(run(Item::Cut, &mut text, (2, 2), None, || None).copied, None);
        assert_eq!(text, "hello");
    }

    /// A clipboard in memory.
    #[derive(Default)]
    struct Clip(std::sync::Mutex<Option<String>>, std::sync::atomic::AtomicUsize);

    impl PhoneText for Clip {
        fn copy(&self, text: &str) {
            *self.0.lock().unwrap() = Some(text.to_string());
        }
        fn paste(&self) -> Option<String> {
            self.1.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            self.0.lock().unwrap().clone()
        }
        fn restart_keyboard(&self) {}
    }

    /// Press where a text of the menu is drawn.
    fn press(page: &mut Page, word: &str) {
        let frame = page.frame(vec![]);
        let at = frame.words.iter().find(|(_, t)| t == word).unwrap_or_else(|| panic!("no {word:?} in the menu: {:?}", frame.words.iter().map(|(_, t)| t.clone()).collect::<Vec<_>>())).0.center();
        page.frame(vec![egui::Event::PointerMoved(at)]);
        page.frame(vec![tap(at, true, egui::PointerButton::Primary)]);
        page.frame(vec![tap(at, false, egui::PointerButton::Primary)]);
        page.frame(vec![]);
    }

    #[test]
    fn the_menu_after_a_long_press_pastes_what_is_on_the_clipboard_in_one_line() {
        let clip = std::sync::Arc::new(Clip::default());
        TEST_PHONE.with(|p| *p.borrow_mut() = Some(clip.clone()));
        *clip.0.lock().unwrap() = Some("line one\nline two".to_string());
        let mut page = Page::new("");
        // the clipboard is not read until the person asks
        assert_eq!(clip.1.load(std::sync::atomic::Ordering::SeqCst), 0);
        page.frame(vec![tap(AT, true, egui::PointerButton::Secondary)]);
        page.frame(vec![tap(AT, false, egui::PointerButton::Secondary)]);
        assert_eq!(clip.1.load(std::sync::atomic::Ordering::SeqCst), 0, "opening the menu does not read the clipboard");
        press(&mut page, "Paste");
        TEST_PHONE.with(|p| *p.borrow_mut() = None);
        assert_eq!(page.text, "line one line two");
        assert_eq!(clip.1.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert!(!page.entered, "a paste never presses Enter");
    }

    #[test]
    fn select_all_keeps_the_menu_open_and_then_copy_and_cut_work() {
        let clip = std::sync::Arc::new(Clip::default());
        TEST_PHONE.with(|p| *p.borrow_mut() = Some(clip.clone()));
        let mut page = Page::new("hello world");
        // a long press puts the cursor down: Copy is not there yet
        page.frame(vec![tap(AT, true, egui::PointerButton::Secondary)]);
        let frame = page.frame(vec![tap(AT, false, egui::PointerButton::Secondary)]);
        assert!(!frame.words.iter().any(|(_, t)| t == "Copy"), "nothing is selected yet");
        press(&mut page, "Select all");
        // the copy goes out as egui's own copy command, which the window hands to the phone (see `Shared::ui`)
        press(&mut page, "Copy");
        assert_eq!(page.copied, vec!["hello world".to_string()]);
        assert_eq!(page.text, "hello world", "Copy leaves the text alone");
        page.frame(vec![tap(AT, true, egui::PointerButton::Secondary)]);
        page.frame(vec![tap(AT, false, egui::PointerButton::Secondary)]);
        press(&mut page, "Select all");
        press(&mut page, "Cut");
        TEST_PHONE.with(|p| *p.borrow_mut() = None);
        assert_eq!(page.copied.len(), 2);
        assert_eq!(page.text, "");
    }

    #[test]
    fn on_a_computer_there_is_no_menu() {
        let mut page = Page::new("hello");
        page.frame(vec![tap(AT, true, egui::PointerButton::Secondary)]);
        let frame = page.frame(vec![tap(AT, false, egui::PointerButton::Secondary)]);
        assert!(!frame.words.iter().any(|(_, t)| t == "Paste"));
    }
}
