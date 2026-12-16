//! The phone's on-screen keyboard. The activity's text input (GameActivity) takes every key the keyboard sends and builds up
//! a text buffer from them. winit 0.30 shows the keyboard but never reads that buffer, so nothing typed reached a box (#205).
//! The keyboard's Enter and Done keys never reach the buffer: the activity sends them as an editor action, which winit drops, and
//! `MainActivity.onEditorAction` turns them into the Enter key (#298). Here the buffer is read on each turn while a box wants typing, and what changed becomes the events a computer's keyboard
//! gives egui: text, a backspace for each character taken away, and Enter.
//!
//! The buffer is never allowed to be empty: the library behind it reads an empty one wrongly (a null pointer, which aborts the
//! debug build). It starts with a guard of spaces, and is topped up again when typing has eaten most of it.

use eframe::egui;

/// What changed between two looks at the buffer: how many characters were taken off the end, and the text then put on. The
/// first part both share is kept (a word the keyboard corrects loses its tail and gets the new one).
pub fn changes(before: &str, after: &str) -> (usize, String) {
    let shared = before.chars().zip(after.chars()).take_while(|(a, b)| a == b).count();
    (before.chars().count() - shared, after.chars().skip(shared).collect())
}

/// The events for a change: a backspace (pressed and let go) for each character taken away, then the new text, where a new line
/// is the Enter key (the keyboard's Enter key puts one in the buffer).
pub fn events(removed: usize, added: &str) -> Vec<egui::Event> {
    let key = |key, pressed| egui::Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers: egui::Modifiers::NONE };
    let mut out = Vec::new();
    for _ in 0..removed {
        out.push(key(egui::Key::Backspace, true));
        out.push(key(egui::Key::Backspace, false));
    }
    let mut text = String::new();
    for c in added.chars() {
        if c == '\n' {
            if !text.is_empty() {
                out.push(egui::Event::Text(std::mem::take(&mut text)));
            }
            out.push(key(egui::Key::Enter, true));
            out.push(key(egui::Key::Enter, false));
        } else {
            text.push(c);
        }
    }
    if !text.is_empty() {
        out.push(egui::Event::Text(text));
    }
    out
}

/// The spaces the buffer starts with, so that it is never empty.
const GUARD: &str = "                ";
/// Typing has eaten the guard down to this many characters: put it back.
const LOW: usize = 8;

/// The text to put in the buffer when it has run low: the guard again, then what is left.
pub fn topped_up(now: &str) -> Option<String> {
    (now.chars().count() < LOW).then(|| format!("{GUARD}{now}"))
}

/// How long after the last typed change the buffer is still read ten times a second.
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

/// The buffer as the window last saw it, and whether a box was asking for typing.
#[cfg(target_os = "android")]
pub struct Keyboard {
    app: android_activity::AndroidApp,
    seen: String,
    typing: bool,
    /// When the buffer last changed, or the box was tapped.
    changed: std::time::Instant,
}

#[cfg(target_os = "android")]
impl Keyboard {
    pub fn new(app: android_activity::AndroidApp) -> Self {
        app.set_text_input_state(Self::state(GUARD.to_string()));
        Keyboard { app, seen: GUARD.to_string(), typing: false, changed: std::time::Instant::now() }
    }

    fn state(text: String) -> android_activity::input::TextInputState {
        let end = text.len();
        android_activity::input::TextInputState {
            text,
            selection: android_activity::input::TextSpan { start: end, end },
            compose_region: None,
        }
    }

    /// Called before each turn of the window. While a box wants typing the buffer is read about ten times a second, since the
    /// keyboard does not wake the window by itself.
    pub fn feed(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        let wants = ctx.egui_wants_keyboard_input();
        let now = if wants { Some(self.app.text_input_state().text) } else { None };
        let was_typing = std::mem::replace(&mut self.typing, wants);
        let Some(now) = now else { return };
        if !was_typing {
            // a box was just tapped: what the buffer holds belongs to the last one
            self.seen = now;
            self.changed = std::time::Instant::now();
        } else if now != self.seen {
            let (removed, added) = changes(&self.seen, &now);
            input.events.extend(events(removed, &added));
            self.seen = now;
            self.changed = std::time::Instant::now();
        }
        if let Some(more) = topped_up(&self.seen) {
            self.app.set_text_input_state(Self::state(more.clone()));
            self.seen = more;
        }
        ctx.request_repaint_after(poll_after(self.changed.elapsed()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a one-line box does with what the keyboard's buffer gave: the way from the buffer to egui's text box, as the Sound page's box
    /// reads it (`lost_focus` and Enter pressed in the same pass).
    fn typed_into_a_box(events_in_passes: Vec<Vec<egui::Event>>) -> (String, bool) {
        use crate::ui::gui::phone::narrow;
        let window = narrow::Window::new();
        let mut text = String::new();
        let mut entered = false;
        let pass = |events: Vec<egui::Event>, text: &mut String, entered: &mut bool| {
            window.frame(events, &mut |ui| {
                let field = ui.add(crate::ui::gui::theme::line_edit(text).id_salt("name"));
                if *entered || (field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                    *entered = true;
                }
            });
        };
        // the box is tapped (it takes focus), then the passes come
        let tap = |pressed| egui::Event::PointerButton { pos: egui::pos2(40.0, 20.0), button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        pass(vec![egui::Event::PointerMoved(egui::pos2(40.0, 20.0))], &mut text, &mut entered);
        pass(vec![tap(true)], &mut text, &mut entered);
        pass(vec![tap(false)], &mut text, &mut entered);
        pass(vec![], &mut text, &mut entered);
        for events in events_in_passes {
            pass(events, &mut text, &mut entered);
        }
        (text, entered)
    }

    #[test]
    fn text_and_a_new_line_in_one_pass_type_the_name_and_press_enter_in_the_box() {
        let (changed, added) = changes(GUARD, &format!("{GUARD}Quiet\n"));
        assert_eq!(changed, 0);
        let (text, entered) = typed_into_a_box(vec![events(changed, &added)]);
        assert_eq!(text, "Quiet");
        assert!(entered, "Enter after the letters ended the box's focus with Enter pressed");
    }

    #[test]
    fn a_new_line_in_a_pass_of_its_own_presses_enter_in_the_box_too() {
        let (text, entered) = typed_into_a_box(vec![events(0, "Quiet"), events(0, "\n")]);
        assert_eq!(text, "Quiet");
        assert!(entered);
        let (_, entered) = typed_into_a_box(vec![events(0, "Quiet")]);
        assert!(!entered, "no Enter, nothing entered");
    }

    #[test]
    fn typing_adds_to_the_end() {
        assert_eq!(changes("", "10"), (0, "10".to_string()));
        assert_eq!(changes("10", "10."), (0, ".".to_string()));
        assert_eq!(changes("10.0", "10.0.2.2:1400"), (0, ".2.2:1400".to_string()));
    }

    #[test]
    fn nothing_changed_is_nothing() {
        assert_eq!(changes("10.0", "10.0"), (0, String::new()));
        assert_eq!(changes("", ""), (0, String::new()));
    }

    #[test]
    fn a_backspace_takes_one_character_off() {
        assert_eq!(changes("10.0.2.2:14009", "10.0.2.2:1400"), (1, String::new()));
    }

    #[test]
    fn a_corrected_word_loses_its_tail_and_gets_the_new_one() {
        assert_eq!(changes("teh", "the"), (2, "he".to_string()));
    }

    #[test]
    fn characters_count_not_bytes() {
        assert_eq!(changes("café", "caf"), (1, String::new()));
        assert_eq!(changes("caf", "café"), (0, "é".to_string()));
    }

    #[test]
    fn the_events_are_a_backspace_for_each_character_then_the_text() {
        let e = events(2, "he");
        assert_eq!(e.len(), 5);
        assert!(matches!(&e[0], egui::Event::Key { key: egui::Key::Backspace, pressed: true, .. }));
        assert!(matches!(&e[1], egui::Event::Key { key: egui::Key::Backspace, pressed: false, .. }));
        assert!(matches!(&e[4], egui::Event::Text(t) if t == "he"));
        assert!(events(0, "").is_empty(), "no change, no events");
    }

    #[test]
    fn a_new_line_is_the_enter_key_and_never_text() {
        let e = events(0, "ab\ncd\n");
        assert!(matches!(&e[0], egui::Event::Text(t) if t == "ab"));
        assert!(matches!(&e[1], egui::Event::Key { key: egui::Key::Enter, pressed: true, .. }));
        assert!(matches!(&e[3], egui::Event::Text(t) if t == "cd"));
        assert_eq!(e.len(), 6);
        assert!(!e.iter().any(|x| matches!(x, egui::Event::Text(t) if t.contains('\n'))));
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
    fn the_buffer_is_topped_up_before_it_can_run_empty() {
        assert_eq!(topped_up(GUARD), None);
        assert_eq!(topped_up("1234567890"), None);
        assert_eq!(topped_up("1234567").unwrap(), format!("{GUARD}1234567"));
        assert!(!topped_up("").unwrap().is_empty());
    }
}
