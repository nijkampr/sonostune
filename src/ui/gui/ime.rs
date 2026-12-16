//! The phone's on-screen keyboard (#205, #298, #311). The activity's text input (GameActivity) keeps a buffer of what the keyboard
//! says, and winit 0.30 shows the keyboard but never reads that buffer. Here the buffer is the keyboard's own copy of the box that has
//! the focus: the box's text, its selection, behind a guard of spaces. Every look at the buffer is compared with the last one, and what
//! the keyboard changed (a word it corrected, a suggestion picked, a swiped word, a selection replaced, a paste from its clipboard)
//! becomes one edit of the box, made by the box itself (`field::Line`) at the start of its turn. So a word still being composed is in the box in
//! the turn it is read, and an Enter or a tap on a button in that turn finds it there. Enter and Done are not in the buffer: `MainActivity.onEditorAction`
//! turns them into the Enter key (#298). When something else changes the box (a tap that moves the cursor, a paste from the menu, the
//! page clearing it), the box wins and the buffer is set to it again.
//!
//! The buffer is never allowed to be empty: the library behind it reads an empty one wrongly (a null pointer, which aborts the
//! debug build). It starts with a guard of spaces in front of the box's text, which the box never sees. The guard is only spaces, so the
//! keyboard still counts the start of the box as the start of a sentence and puts a capital there.
//!
//! The buffer's places are in UTF-16 units (Java's), the box's in characters: a letter outside the basic plane, an emoji, is two units.

#![cfg_attr(not(target_os = "android"), allow(dead_code))]

use eframe::egui;

use super::field::{apply, Edit, Kind, Report, View};

/// The spaces the buffer starts with, so that it is never empty.
pub const GUARD: &str = "                ";
/// The guard's length in characters.
const LEAD: usize = 16;

/// What the keyboard's buffer holds when asked: the whole text (guard included) and the selection, in characters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raw {
    pub text: String,
    pub from: usize,
    pub to: usize,
}

/// Java's places (UTF-16 units) to characters. A place in the middle of a pair counts the pair whole.
pub fn chars_at(text: &str, units: usize) -> usize {
    let (mut seen, mut chars) = (0, 0);
    for c in text.chars() {
        if seen >= units {
            break;
        }
        seen += c.len_utf16();
        chars += 1;
    }
    chars
}

/// Characters to Java's places (UTF-16 units).
pub fn units_at(text: &str, chars: usize) -> usize {
    text.chars().take(chars).map(char::len_utf16).sum()
}

/// What the keyboard's buffer says, from its text and its selection in Java's places.
pub fn raw_of(text: String, start: usize, end: usize) -> Raw {
    let (a, b) = (chars_at(&text, start), chars_at(&text, end));
    Raw { from: a.min(b), to: a.max(b), text }
}

/// What to put in the keyboard's buffer for a box: the text with the guard in front, and the selection in Java's places.
pub fn buffer_of(view: &View) -> (String, usize, usize) {
    let text = format!("{GUARD}{}", view.text);
    let (a, b) = (units_at(&text, LEAD + view.from), units_at(&text, LEAD + view.to));
    (text, a, b)
}

/// The smallest change from `old` to `new`: the characters `from..to` of `old` are replaced by `with`.
pub fn diff(old: &str, new: &str) -> (usize, usize, String) {
    let (o, n): (Vec<char>, Vec<char>) = (old.chars().collect(), new.chars().collect());
    let most = o.len().min(n.len());
    let start = o.iter().zip(&n).take_while(|(a, b)| a == b).count();
    let end = o.iter().rev().zip(n.iter().rev()).take(most - start).take_while(|(a, b)| a == b).count();
    (start, o.len() - end, n[start..n.len() - end].iter().collect())
}

/// What the window does about the keyboard's buffer on a turn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Move {
    Nothing,
    /// Put this box in the buffer (it took the focus, or something other than the keyboard changed it).
    Push(View),
    /// The keyboard changed the box: make this edit in it.
    Edit(Edit),
}

/// The keyboard's copy of the focused box, as the window last knew it.
#[derive(Default)]
pub struct Mirror {
    id: Option<u64>,
    /// The box as the window last saw it (and as it will be once the last edit is made).
    boxed: View,
    /// The buffer as the window last saw it, in the box's places (without the guard).
    buffer: View,
    /// The buffer is not what it should be (the keyboard reached into the guard, or a line break was turned into a space): put it right on the next turn.
    resync: bool,
    /// Until when a buffer without the guard is a reset (see `distrust`).
    distrust_until: Option<std::time::Instant>,
}

/// How long after our own restart of the keyboard, a turn of the screen or the window coming back, an empty or guardless buffer is read as
/// "the keyboard's buffer was reset" and not as "the person selected everything and deleted it".
pub const DISTRUST: std::time::Duration = std::time::Duration::from_millis(2500);

impl Mirror {
    /// Something that can reset the keyboard's buffer behind our back just happened (we restarted the keyboard, the screen turned, the
    /// window came back to the front). For a short while a buffer that has lost its guard is a reset: the box is put in it again and
    /// is not emptied. A person cannot select all and delete within that time, and outside it they can.
    pub fn distrust(&mut self, for_: std::time::Duration) {
        self.distrust_until = Some(std::time::Instant::now() + for_);
    }

    fn distrusting(&self) -> bool {
        self.distrust_until.is_some_and(|t| std::time::Instant::now() < t)
    }

    /// The box the buffer was last set for.
    pub fn id(&self) -> Option<u64> {
        self.id
    }

    /// No box has the focus any more.
    pub fn forget(&mut self) {
        self.id = None;
    }

    /// One turn: `id` is the box with the focus, `now` what it holds now and `raw` the buffer.
    pub fn step(&mut self, id: u64, now: &View, raw: &Raw) -> Move {
        let resync = std::mem::take(&mut self.resync);
        if self.id != Some(id) || resync || *now != self.boxed {
            // a box took the focus, or something other than the keyboard changed it: the box is right
            self.id = Some(id);
            self.boxed = now.clone();
            self.buffer = now.clone();
            return Move::Push(now.clone());
        }
        if self.distrusting() && !raw.text.starts_with(GUARD) {
            // the buffer lost its guard (it is empty, or only part of it is left) just after something that resets it: that is a reset, the box is right
            self.buffer = self.boxed.clone();
            return Move::Push(self.boxed.clone());
        }
        let was = format!("{GUARD}{}", self.buffer.text);
        let same_text = raw.text == was;
        let mut sel = (raw.from.saturating_sub(LEAD), raw.to.saturating_sub(LEAD));
        if same_text && sel == (self.buffer.from, self.buffer.to) {
            return Move::Nothing;
        }
        let (mut from, mut to, with) = if same_text { (LEAD, LEAD, String::new()) } else { diff(&was, &raw.text) };
        if from < LEAD && to <= LEAD {
            // the keyboard only touched the guard: put it back
            self.resync = true;
            return Move::Nothing;
        }
        let one = crate::app::phone_text::one_line(&with);
        if one != with {
            self.resync = true;
        }
        if from < LEAD {
            // it reached from the guard into the text (a select all and a replace): the text is what counts, the guard is put back, and
            // the cursor goes after what was put in (the keyboard counted its places with the guard gone)
            self.resync = true;
            from = LEAD;
            sel = (from - LEAD + one.chars().count(), from - LEAD + one.chars().count());
        }
        to = to.max(from);
        let mut text = self.boxed.text.clone();
        let edit = Edit { from: from - LEAD, to: to - LEAD, with: one, sel };
        let sel = apply(&mut text, &edit, None);
        let edit = Edit { sel, ..edit };
        self.boxed = View::new(&text, sel.0, sel.1);
        self.buffer = self.boxed.clone();
        Move::Edit(edit)
    }
}

/// The keyboard to ask for: Android's `InputType` bits, and the editor's options (no full screen keyboard in a sideways phone, no
/// extra box above it). The action key is always Done, which MainActivity turns into Enter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    pub input_type: u32,
    pub options: u32,
}

const TYPE_CLASS_TEXT: u32 = 0x1;
const TYPE_CLASS_NUMBER: u32 = 0x2;
const TYPE_CLASS_DATETIME: u32 = 0x4;
const TYPE_TEXT_FLAG_CAP_SENTENCES: u32 = 0x4000;
const TYPE_TEXT_FLAG_AUTO_CORRECT: u32 = 0x8000;
const TYPE_TEXT_FLAG_NO_SUGGESTIONS: u32 = 0x80000;
const TYPE_TEXT_VARIATION_URI: u32 = 0x10;
const TYPE_DATETIME_VARIATION_TIME: u32 = 0x20;
const IME_FLAG_NO_FULLSCREEN: u32 = 0x0200_0000;
const IME_FLAG_NO_EXTRACT_UI: u32 = 0x1000_0000;

/// The keyboard a kind of box asks for.
pub fn spec(kind: Kind) -> Spec {
    {
        let input_type = match kind {
            Kind::Text => TYPE_CLASS_TEXT | TYPE_TEXT_FLAG_CAP_SENTENCES | TYPE_TEXT_FLAG_AUTO_CORRECT,
            Kind::Address => TYPE_CLASS_TEXT | TYPE_TEXT_VARIATION_URI | TYPE_TEXT_FLAG_NO_SUGGESTIONS,
            Kind::Number => TYPE_CLASS_NUMBER,
            Kind::Time => TYPE_CLASS_DATETIME | TYPE_DATETIME_VARIATION_TIME,
        };
        Spec { input_type, options: IME_FLAG_NO_FULLSCREEN | IME_FLAG_NO_EXTRACT_UI }
    }
}

/// What the focused box said last, once: a box that is gone or lost the focus says nothing, and then there is nothing.
pub fn take_report(ctx: &egui::Context) -> Option<Report> {
    ctx.data_mut(|d| d.get_temp::<Report>(super::field::note_key()).inspect(|_| d.remove::<Report>(super::field::note_key())))
}

/// The edit the keyboard made, for the box `id` to take at its next turn.
pub fn send_edit(ctx: &egui::Context, id: egui::Id, edit: Edit) {
    ctx.data_mut(|d| d.insert_temp(super::field::note_key(), (id, edit)));
}

/// Say a report again (for a test that looks at it and wants it left).
#[cfg(test)]
pub fn report_back(ctx: &egui::Context, report: Report) {
    ctx.data_mut(|d| d.insert_temp(super::field::note_key(), report));
}

/// Drop an edit nobody took (its box was gone).
pub fn drop_edit(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<(egui::Id, Edit)>(super::field::note_key()));
}

/// How long after the last change the buffer is still read ten times a second.
const BUSY_FOR: std::time::Duration = std::time::Duration::from_secs(5);

/// How soon to look at the buffer again: quickly while a person is typing, slowly once nothing has changed for a few seconds
/// (the keyboard may be hidden by then while the box still has focus, and the window should not wake ten times a second for it).
pub fn poll_after(quiet_for: std::time::Duration) -> std::time::Duration {
    if quiet_for < BUSY_FOR {
        std::time::Duration::from_millis(100)
    } else {
        std::time::Duration::from_millis(500)
    }
}

/// The keyboard on the phone: reads the buffer on each turn while a box has the focus.
#[cfg(target_os = "android")]
pub struct Keyboard {
    app: android_activity::AndroidApp,
    mirror: Mirror,
    kind: Option<Kind>,
    /// When the keyboard last changed something, or a box took the focus.
    changed: std::time::Instant,
    /// Whether the window had the focus on the last turn, and how wide it was: a window that comes back, or turns, may find the buffer reset.
    focused: bool,
    width: f32,
}

#[cfg(target_os = "android")]
impl Keyboard {
    pub fn new(app: android_activity::AndroidApp) -> Self {
        let keyboard = Keyboard { app, mirror: Mirror::default(), kind: None, changed: std::time::Instant::now(), focused: true, width: 0.0 };
        keyboard.set(&View::default());
        keyboard
    }

    /// Put a box in the keyboard's buffer.
    fn set(&self, view: &View) {
        let (text, start, end) = buffer_of(view);
        self.app.set_text_input_state(android_activity::input::TextInputState {
            text,
            selection: android_activity::input::TextSpan { start, end },
            compose_region: None,
        });
    }

    /// Ask for the keyboard that fits the box.
    pub fn ask_for(app: &android_activity::AndroidApp, kind: Kind) {
        let spec = spec(kind);
        app.set_ime_editor_info(
            android_activity::input::InputType::from_bits_retain(spec.input_type),
            android_activity::input::TextInputAction::Done,
            android_activity::input::ImeOptions::from_bits_retain(spec.options),
        );
    }

    /// Called before each turn of the window. While a box has the focus the buffer is read about ten times a second, since the
    /// keyboard does not wake the window by itself. Nothing read here is logged.
    pub fn feed(&mut self, ctx: &egui::Context) {
        drop_edit(ctx);
        let Some(report) = take_report(ctx) else {
            self.mirror.forget();
            self.kind = None;
            return;
        };
        let (focused, width) = ctx.input(|i| (i.focused, i.content_rect().width()));
        if (focused && !self.focused) || (self.width != 0.0 && (width - self.width).abs() > 1.0) {
            self.mirror.distrust(DISTRUST);
        }
        (self.focused, self.width) = (focused, width);
        let state = self.app.text_input_state();
        let raw = raw_of(state.text, state.selection.start, state.selection.end);
        let before = self.mirror_id();
        let id = report.id.value();
        let moved = before != Some(id);
        match self.mirror.step(id, &report.view, &raw) {
            Move::Nothing => {}
            Move::Push(view) => {
                if self.kind != Some(report.kind) {
                    Self::ask_for(&self.app, report.kind);
                    self.kind = Some(report.kind);
                }
                self.set(&view);
                if moved {
                    if let Some(phone) = crate::app::phone_text::phone() {
                        phone.restart_keyboard();
                        // the restart may hand the keyboard a new, empty buffer; ours is put in it again, not read as an emptied box
                        self.mirror.distrust(DISTRUST);
                    }
                }
                self.changed = std::time::Instant::now();
            }
            Move::Edit(edit) => {
                send_edit(ctx, report.id, edit);
                self.changed = std::time::Instant::now();
            }
        }
        ctx.request_repaint_after(poll_after(self.changed.elapsed()));
    }

    fn mirror_id(&self) -> Option<u64> {
        self.mirror.id()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(text: &str, at: usize) -> View {
        View::new(text, at, at)
    }

    /// The keyboard's buffer for a box, as it was set.
    fn raw(v: &View) -> Raw {
        Raw { text: format!("{GUARD}{}", v.text), from: LEAD + v.from, to: LEAD + v.to }
    }

    /// The keyboard replaces the characters `a..b` of the box's text with `with` and puts the cursor after it.
    fn keyboard_replaces(v: &View, a: usize, b: usize, with: &str) -> Raw {
        let mut text: Vec<char> = v.text.chars().collect();
        text.splice(a..b, with.chars());
        let at = LEAD + a + with.chars().count();
        Raw { text: format!("{GUARD}{}", text.into_iter().collect::<String>()), from: at, to: at }
    }

    /// A box with a keyboard: what the window does on each turn, with the edit made as the box makes it.
    struct Pair {
        mirror: Mirror,
        boxed: View,
    }

    impl Pair {
        /// A box that has just taken the focus, and its first turn.
        fn focused(text: &str, at: usize) -> Pair {
            let mut p = Pair { mirror: Mirror::default(), boxed: view(text, at) };
            assert_eq!(p.turn(&raw(&p.boxed.clone())), Move::Push(p.boxed.clone()), "a box that takes the focus is put in the buffer");
            p
        }

        fn turn(&mut self, raw: &Raw) -> Move {
            let m = self.mirror.step(7, &self.boxed, raw);
            if let Move::Edit(e) = &m {
                let mut t = self.boxed.text.clone();
                let sel = apply(&mut t, e, None);
                self.boxed = View::new(&t, sel.0, sel.1);
            }
            m
        }
    }

    #[test]
    fn typing_in_an_empty_box_adds_the_letters() {
        let mut p = Pair::focused("", 0);
        let r = keyboard_replaces(&p.boxed, 0, 0, "H");
        assert!(matches!(p.turn(&r), Move::Edit(_)));
        assert_eq!((p.boxed.text.as_str(), p.boxed.from), ("H", 1));
        let r = keyboard_replaces(&p.boxed, 1, 1, "i");
        p.turn(&r);
        assert_eq!(p.boxed.text, "Hi");
    }

    #[test]
    fn a_look_at_an_unchanged_buffer_changes_nothing_and_a_change_is_made_once() {
        let mut p = Pair::focused("Dinner", 6);
        let r = keyboard_replaces(&p.boxed, 6, 6, " is");
        assert!(matches!(p.turn(&r), Move::Edit(_)));
        assert_eq!(p.turn(&r), Move::Nothing, "the same buffer again is no new change");
        assert_eq!(p.turn(&r), Move::Nothing);
        assert_eq!(p.boxed.text, "Dinner is");
    }

    #[test]
    fn a_word_corrected_in_the_middle_of_the_text_is_corrected_in_the_box() {
        let mut p = Pair::focused("hello wrld there", 10);
        let r = keyboard_replaces(&p.boxed, 6, 10, "world");
        p.turn(&r);
        assert_eq!(p.boxed.text, "hello world there");
        assert_eq!((p.boxed.from, p.boxed.to), (11, 11), "the cursor is after the corrected word, not at the end");
    }

    #[test]
    fn a_suggestion_picked_at_the_start_and_one_at_the_end() {
        let mut p = Pair::focused("teh cat", 3);
        let r = keyboard_replaces(&p.boxed, 0, 3, "the");
        p.turn(&r);
        assert_eq!(p.boxed.text, "the cat");
        let r = keyboard_replaces(&p.boxed, 4, 7, "cats");
        p.turn(&r);
        assert_eq!(p.boxed.text, "the cats");
    }

    #[test]
    fn a_selection_that_is_replaced_or_deleted() {
        let mut p = Pair::focused("", 0);
        p.boxed = View::new("hello world", 6, 11);
        p.turn(&raw(&p.boxed.clone())); // the box changed under the keyboard: set again
        let r = keyboard_replaces(&p.boxed, 6, 11, "there");
        p.turn(&r);
        assert_eq!(p.boxed.text, "hello there");
        // deleting a selection
        p.boxed = View::new("hello there", 5, 11);
        p.turn(&raw(&p.boxed.clone()));
        let r = keyboard_replaces(&p.boxed, 5, 11, "");
        p.turn(&r);
        assert_eq!((p.boxed.text.as_str(), p.boxed.from), ("hello", 5));
    }

    #[test]
    fn emoji_and_accents_count_as_one_character_each() {
        let mut p = Pair::focused("café 🎵 x", 8);
        let r = keyboard_replaces(&p.boxed, 7, 8, "y");
        p.turn(&r);
        assert_eq!(p.boxed.text, "café 🎵 y");
        let r = keyboard_replaces(&p.boxed, 5, 6, "🎶🎶");
        p.turn(&r);
        assert_eq!(p.boxed.text, "café 🎶🎶 y");
        let r = keyboard_replaces(&p.boxed, 3, 4, "e");
        p.turn(&r);
        assert_eq!(p.boxed.text, "cafe 🎶🎶 y");
    }

    #[test]
    fn places_in_the_buffer_are_utf16_units_and_the_box_counts_characters() {
        assert_eq!(chars_at("a🎵b", 0), 0);
        assert_eq!(chars_at("a🎵b", 1), 1);
        assert_eq!(chars_at("a🎵b", 3), 2, "after the emoji, which is two units");
        assert_eq!(chars_at("a🎵b", 2), 2, "the middle of a pair counts the pair whole");
        assert_eq!(chars_at("é", 1), 1);
        assert_eq!(chars_at("ab", 99), 2);
        assert_eq!(units_at("a🎵b", 2), 3);
        let (text, a, b) = buffer_of(&View::new("a🎵b", 2, 3));
        assert_eq!(text, format!("{GUARD}a🎵b"));
        assert_eq!((a, b), (LEAD + 3, LEAD + 4));
        assert_eq!(raw_of(text, a, b), Raw { text: format!("{GUARD}a🎵b"), from: LEAD + 2, to: LEAD + 3 });
    }

    #[test]
    fn a_cursor_moved_by_the_keyboard_moves_the_cursor_of_the_box() {
        let mut p = Pair::focused("hello", 5);
        let mut r = raw(&view("hello", 2));
        r.from = LEAD + 2;
        r.to = LEAD + 2;
        assert_eq!(p.turn(&r), Move::Edit(Edit { from: 0, to: 0, with: String::new(), sel: (2, 2) }));
        assert_eq!((p.boxed.text.as_str(), p.boxed.from), ("hello", 2));
        assert_eq!(p.turn(&r), Move::Nothing);
    }

    #[test]
    fn a_box_changed_by_something_else_wins_over_what_the_keyboard_was_composing() {
        let mut p = Pair::focused("Quiet", 5);
        // the keyboard is partway through a word, but the page cleared the box (a save) before the look
        let r = keyboard_replaces(&p.boxed, 5, 5, "x");
        p.boxed = view("", 0);
        assert_eq!(p.turn(&r), Move::Push(view("", 0)), "the composing word is not made in the box that was cleared");
        assert_eq!(p.boxed.text, "");
        // and a tap that moves the cursor
        let mut p = Pair::focused("hello", 5);
        p.boxed = view("hello", 1);
        assert_eq!(p.turn(&raw(&view("hello", 5))), Move::Push(view("hello", 1)));
    }

    #[test]
    fn another_box_taking_the_focus_is_put_in_the_buffer_whatever_the_buffer_holds() {
        let mut p = Pair::focused("one", 3);
        let other = view("two", 0);
        assert_eq!(p.mirror.step(8, &other, &raw(&view("one", 3))), Move::Push(other));
    }

    #[test]
    fn the_guard_is_never_part_of_the_box_and_is_put_back_when_the_keyboard_ate_it() {
        let mut p = Pair::focused("", 0);
        // a backspace in an empty box eats a space of the guard
        let eaten = Raw { text: " ".repeat(LEAD - 1), from: LEAD - 1, to: LEAD - 1 };
        assert_eq!(p.turn(&eaten), Move::Nothing);
        assert_eq!(p.boxed.text, "");
        assert_eq!(p.turn(&eaten), Move::Push(view("", 0)), "the next turn sets the buffer right");
        // a select all and a replace takes the guard and the text with it: the text is replaced, the guard is not part of it
        let mut p = Pair::focused("hello", 5);
        let r = Raw { text: "bye".to_string(), from: 3, to: 3 };
        assert!(matches!(p.turn(&r), Move::Edit(_)));
        assert_eq!(p.boxed.text, "bye");
        assert!(matches!(p.turn(&r), Move::Push(_)));
    }

    #[test]
    fn a_box_never_sees_the_guard_when_the_keyboard_deletes_everything() {
        let mut p = Pair::focused("ab", 2);
        let r = keyboard_replaces(&p.boxed, 0, 2, "");
        p.turn(&r);
        assert_eq!(p.boxed.text, "");
    }

    #[test]
    fn text_pasted_with_new_lines_is_one_line_and_the_buffer_is_set_right_afterwards() {
        let mut p = Pair::focused("", 0);
        let r = keyboard_replaces(&p.boxed, 0, 0, "line one\nline two\r\nthree");
        assert!(matches!(p.turn(&r), Move::Edit(_)));
        assert_eq!(p.boxed.text, "line one line two three");
        assert!(!p.boxed.text.contains(['\n', '\r']));
        assert!(matches!(p.turn(&r), Move::Push(_)), "the buffer still has the line breaks: it is set to the box");
        // and now it is quiet
        assert_eq!(p.turn(&raw(&p.boxed.clone())), Move::Nothing);
    }

    #[test]
    fn an_edit_over_the_limit_leaves_off_what_does_not_fit() {
        let mut text = "abcd".to_string();
        let sel = apply(&mut text, &Edit { from: 4, to: 4, with: "efgh".into(), sel: (8, 8) }, Some(6));
        assert_eq!(text, "abcdef");
        assert_eq!(sel, (6, 6));
        let mut text = "abcd".to_string();
        apply(&mut text, &Edit { from: 1, to: 3, with: "XYZ".into(), sel: (4, 4) }, Some(5));
        assert_eq!(text, "aXYZd");
        let mut text = "é🎵".to_string();
        apply(&mut text, &Edit { from: 1, to: 2, with: "🎶".into(), sel: (2, 2) }, Some(2));
        assert_eq!(text, "é🎶");
    }

    #[test]
    fn an_edit_outside_the_text_is_kept_inside_it() {
        let mut text = "ab".to_string();
        let sel = apply(&mut text, &Edit { from: 9, to: 12, with: "c".into(), sel: (50, 50) }, None);
        assert_eq!(text, "abc");
        assert_eq!(sel, (3, 3));
    }

    #[test]
    fn the_smallest_change_between_two_texts() {
        assert_eq!(diff("teh", "the"), (1, 3, "he".to_string()));
        assert_eq!(diff("ab", "ab"), (2, 2, String::new()));
        assert_eq!(diff("", "x"), (0, 0, "x".to_string()));
        assert_eq!(diff("aa", "aaa"), (2, 2, "a".to_string()));
        assert_eq!(diff("café", "caf"), (3, 4, String::new()));
        assert_eq!(diff("a🎵b", "a🎶b"), (1, 2, "🎶".to_string()));
    }

    #[test]
    fn each_kind_of_box_asks_for_its_own_keyboard() {
        let text = spec(Kind::Text).input_type;
        assert_eq!(text & 0xF, 1, "text");
        assert_ne!(text & 0x4000, 0, "a capital at the start of a sentence");
        assert_ne!(text & 0x8000, 0, "corrections");
        assert_eq!(text & 0x80000, 0, "suggestions are not switched off");
        let address = spec(Kind::Address).input_type;
        assert_eq!(address & 0xF, 1);
        assert_eq!(address & 0xFF0, 0x10, "the keyboard for addresses");
        assert_ne!(address & 0x80000, 0, "no suggestions");
        assert_eq!(address & 0x8000, 0, "no corrections");
        assert_eq!(address & 0x4000, 0, "no capital");
        assert_eq!(spec(Kind::Number).input_type, 2);
        assert_eq!(spec(Kind::Time).input_type, 0x24, "date and time, the time variation");
        assert_eq!(Kind::default(), Kind::Text);
        for kind in [Kind::Text, Kind::Address, Kind::Number, Kind::Time] {
            assert_eq!(spec(kind).input_type & 0x20000, 0, "no box takes a second line");
        }
    }

    #[test]
    fn the_buffer_is_read_fast_while_typing_and_slowly_when_nothing_changes() {
        use std::time::Duration;
        assert_eq!(poll_after(Duration::ZERO), Duration::from_millis(100));
        assert_eq!(poll_after(BUSY_FOR - Duration::from_millis(1)), Duration::from_millis(100));
        assert_eq!(poll_after(BUSY_FOR), Duration::from_millis(500));
        assert_eq!(poll_after(Duration::from_secs(3600)), Duration::from_millis(500));
    }

    #[test]
    fn a_buffer_reset_after_a_restart_is_filled_again_and_does_not_empty_the_box() {
        let reset = Raw { text: String::new(), from: 0, to: 0 };
        let mut p = Pair::focused("hello", 5);
        // our own restart, a turn of the screen or the window coming back: the keyboard may hand us an empty buffer
        p.mirror.distrust(std::time::Duration::from_secs(60));
        assert_eq!(p.turn(&reset), Move::Push(view("hello", 5)), "the box is put back in the buffer");
        assert_eq!(p.boxed.text, "hello", "and is not emptied");
        // a buffer that kept only some of the guard is a reset too
        p.mirror.distrust(std::time::Duration::from_secs(60));
        let part = Raw { text: " ".repeat(4), from: 4, to: 4 };
        assert_eq!(p.turn(&part), Move::Push(view("hello", 5)));
        // the keyboard still works inside that time: a typed letter is an edit
        let typed = keyboard_replaces(&p.boxed, 5, 5, "!");
        assert!(matches!(p.turn(&typed), Move::Edit(_)));
        assert_eq!(p.boxed.text, "hello!");
    }

    #[test]
    fn a_person_who_selects_everything_and_deletes_it_still_empties_the_box() {
        let mut p = Pair::focused("hello", 5);
        // no restart just now: the keyboard's empty buffer is the person's doing
        let gone = Raw { text: String::new(), from: 0, to: 0 };
        assert!(matches!(p.turn(&gone), Move::Edit(_)));
        assert_eq!(p.boxed.text, "");
        // and a distrust that has run out does not stop it either
        let mut p = Pair::focused("hello", 5);
        p.mirror.distrust(std::time::Duration::ZERO);
        assert!(matches!(p.turn(&gone), Move::Edit(_)));
        assert_eq!(p.boxed.text, "");
    }

    #[test]
    fn the_guard_is_never_empty_and_only_spaces() {
        assert_eq!(GUARD.chars().count(), LEAD);
        assert!(GUARD.chars().all(|c| c == ' '));
        assert!(!buffer_of(&View::default()).0.is_empty());
    }
}
