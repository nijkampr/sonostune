//! The phone's clipboard and keyboard, behind the `PhoneText` port, like `phone_voice` for the voice. Java holds what Android
//! owns (the clipboard, the keyboard's restart); this file says what Rust asks of it. On a computer none is installed and the
//! window's own clipboard does the work.
//!
//! What a person types, copies or pastes goes through here and nowhere else: nothing in this file or its callers logs it.

use std::sync::{Arc, OnceLock};

/// What the phone does for the text boxes.
pub trait PhoneText: Send + Sync {
    /// Put `text` on the phone's clipboard. True only when the phone took it: a caller says "copied" and cuts text out of a box on that.
    fn copy(&self, text: &str) -> bool;
    /// The text on the phone's clipboard, or None when there is none (nothing on it, or something that is not text, like a picture). Android tells the person each time an app reads the clipboard,
    /// so this is asked only when the person asked to paste.
    fn paste(&self) -> Option<String>;
    /// Make the keyboard read the box again: its type changed, or another box took the focus.
    fn restart_keyboard(&self);
}

static PHONE: OnceLock<Arc<dyn PhoneText>> = OnceLock::new();

/// The Android build calls this once, as the window starts. Later calls change nothing.
pub fn install(phone: Arc<dyn PhoneText>) {
    let _ = PHONE.set(phone);
}

/// The phone's clipboard and keyboard, when this runs on a phone.
pub fn phone() -> Option<&'static Arc<dyn PhoneText>> {
    PHONE.get()
}

/// The most text taken off the clipboard in one paste, in characters. A box is one line of a name or a message.
pub const LONGEST_PASTE: usize = 10_000;

/// Text for a box of one line: every line break (and a tab) becomes one space, so a paste never presses Enter and never makes a second line.
pub fn one_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push(' ');
            }
            '\n' | '\t' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' | '\u{2029}' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_paste_with_lines_becomes_one_line() {
        assert_eq!(one_line("one\ntwo"), "one two");
        assert_eq!(one_line("one\r\ntwo\rthree"), "one two three");
        assert_eq!(one_line("a\n\nb"), "a  b");
        assert_eq!(one_line("tab\there"), "tab here");
        assert_eq!(one_line("x\u{2028}y\u{2029}z"), "x y z");
    }

    #[test]
    fn a_line_without_breaks_is_left_alone() {
        assert_eq!(one_line("  Hello, wörld 🎵 "), "  Hello, wörld 🎵 ");
        assert_eq!(one_line(""), "");
    }
}
