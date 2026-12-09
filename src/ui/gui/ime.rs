//! The phone's on-screen keyboard. winit 0.30 shows the keyboard on Android but never passes on what it types: the
//! keyboard (Gboard and the others) edits a text buffer in the activity, and nothing reads it. So the text never reached
//! the box (#205). Here the window reads that buffer on each turn while a box wants typing, and turns what changed into
//! the same events a computer's keyboard gives egui: text, and a backspace for each character taken away.

use eframe::egui;

/// What changed between two looks at the keyboard's buffer: how many characters were taken off the end, and the text then
/// put on. The first part both share is kept (a word the keyboard corrects loses its tail and gets the new one).
pub fn changes(before: &str, after: &str) -> (usize, String) {
    let shared = before.chars().zip(after.chars()).take_while(|(a, b)| a == b).count();
    (before.chars().count() - shared, after.chars().skip(shared).collect())
}

/// The events for a change: a backspace (pressed and let go) for each character taken away, then the new text.
pub fn events(removed: usize, added: &str) -> Vec<egui::Event> {
    let backspace = |pressed| egui::Event::Key {
        key: egui::Key::Backspace,
        physical_key: Some(egui::Key::Backspace),
        pressed,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let mut out = Vec::new();
    for _ in 0..removed {
        out.push(backspace(true));
        out.push(backspace(false));
    }
    if !added.is_empty() {
        out.push(egui::Event::Text(added.to_string()));
    }
    out
}

/// The keyboard's buffer as the window last saw it, and whether a box was asking for typing.
#[cfg(target_os = "android")]
pub struct Keyboard {
    app: android_activity::AndroidApp,
    seen: String,
    typing: bool,
}

#[cfg(target_os = "android")]
impl Keyboard {
    pub fn new(app: android_activity::AndroidApp) -> Self {
        Keyboard { app, seen: String::new(), typing: false }
    }

    /// Called before each turn of the window. While a box wants typing the buffer is read about ten times a second, since the
    /// keyboard does not wake the window by itself.
    pub fn feed(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        let wants = ctx.egui_wants_keyboard_input();
        if wants && !self.typing {
            // a box was just tapped: what the buffer held belongs to the last one
            self.app.set_text_input_state(android_activity::input::TextInputState::default());
            self.seen.clear();
        }
        self.typing = wants;
        if !wants {
            return;
        }
        let now = self.app.text_input_state().text;
        if now != self.seen {
            let (removed, added) = changes(&self.seen, &now);
            input.events.extend(events(removed, &added));
            self.seen = now;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(changes("kitchen", "kitchens"), (0, "s".to_string()));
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
}
