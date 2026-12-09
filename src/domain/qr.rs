//! A QR code for a short text (#213): the modules of the code, and a drawing of it for the terminal. The maths is the
//! `qrcode` crate's; this file picks how much error correction to use and keeps the crate out of the rest of the program.
//! Nothing here reads or writes anything.

use qrcode::{Color, EcLevel, QrCode};

use crate::i18n::msg;

/// The empty border around a code, in modules. The QR standard asks for four: a phone reads a code without it less often.
const QUIET: usize = 4;

/// A code that is drawn: a square of dark and light modules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Code {
    width: usize,
    dark: Vec<bool>,
}

impl Code {
    /// The code for a text. Medium error correction: a code on a screen is clean, and the smaller code is the one a phone reads from
    /// further away. A text that does not fit in the biggest code says so.
    pub fn of(text: &str) -> Result<Code, String> {
        let qr = QrCode::with_error_correction_level(text.as_bytes(), EcLevel::M).map_err(|_| msg!("qr-too-long"))?;
        Ok(Code { width: qr.width(), dark: qr.to_colors().into_iter().map(|c| c == Color::Dark).collect() })
    }

    /// How many modules wide (and high) the code is, without the border.
    pub fn width(&self) -> usize {
        self.width
    }

    /// The size class of the code, 1 to 40. A bigger one has smaller modules on the same screen.
    pub fn version(&self) -> usize {
        (self.width - 17) / 4
    }

    /// Is this module dark? Outside the code (the border) it is light.
    pub fn is_dark(&self, x: isize, y: isize) -> bool {
        let w = self.width as isize;
        x >= 0 && y >= 0 && x < w && y < w && self.dark[(y * w + x) as usize]
    }

    /// The code as text for a terminal, with its border, two rows of modules to a line. `ink_is_text` is true when the terminal paints
    /// the characters dark on a light background (the caller sets those colours): then a dark module is a filled half. When it is false
    /// the terminal's own colours are used as they are, and the code is drawn the other way round, which reads right on a dark terminal.
    pub fn lines(&self, ink_is_text: bool) -> Vec<String> {
        let side = (self.width + 2 * QUIET) as isize;
        let at = |x: isize, y: isize| self.is_dark(x - QUIET as isize, y - QUIET as isize);
        let mut out = Vec::new();
        let mut y = 0;
        while y < side {
            let mut line = String::new();
            for x in 0..side {
                let (top, bottom) = (at(x, y), at(x, y + 1));
                // the dark half is the text colour when the ink is the text; otherwise the light half is
                let (top, bottom) = if ink_is_text { (top, bottom) } else { (!top, !bottom) };
                line.push(match (top, bottom) {
                    (true, true) => '\u{2588}',
                    (true, false) => '\u{2580}',
                    (false, true) => '\u{2584}',
                    (false, false) => ' ',
                });
            }
            out.push(line);
            y += 2;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_code_is_square_and_has_the_finder_squares() {
        let code = Code::of("sonostune").unwrap();
        assert_eq!(code.dark.len(), code.width() * code.width());
        assert!(code.version() >= 1 && code.width() == 17 + 4 * code.version());
        // the three corners every code has: a dark ring with a dark middle, and none in the fourth corner
        let w = code.width() as isize;
        for (x, y) in [(0, 0), (w - 7, 0), (0, w - 7)] {
            assert!(code.is_dark(x, y) && code.is_dark(x + 6, y + 6) && code.is_dark(x + 3, y + 3));
            assert!(!code.is_dark(x + 1, y + 1) && !code.is_dark(x + 5, y + 5));
        }
    }

    #[test]
    fn outside_the_code_is_light() {
        let code = Code::of("sonostune").unwrap();
        let w = code.width() as isize;
        assert!(!code.is_dark(-1, 0) && !code.is_dark(0, -1) && !code.is_dark(w, 0) && !code.is_dark(0, w));
    }

    #[test]
    fn the_same_text_gives_the_same_code_and_another_text_another() {
        assert_eq!(Code::of("a").unwrap(), Code::of("a").unwrap());
        assert_ne!(Code::of("a").unwrap(), Code::of("b").unwrap());
    }

    #[test]
    fn a_text_that_cannot_fit_says_so_and_what_to_do() {
        let e = Code::of(&"x".repeat(3000)).unwrap_err();
        assert!(e.contains("text"), "{e}");
    }

    #[test]
    fn the_drawing_has_a_border_and_every_line_is_as_wide() {
        let code = Code::of("sonostune").unwrap();
        for ink in [true, false] {
            let lines = code.lines(ink);
            let side = code.width() + 8;
            assert_eq!(lines.len(), side.div_ceil(2));
            assert!(lines.iter().all(|l| l.chars().count() == side));
        }
        // the border is light: with dark ink on a light screen the first line is blank, the other way round it is solid
        assert!(code.lines(true)[0].chars().all(|c| c == ' '));
        assert!(code.lines(false)[0].chars().all(|c| c == '\u{2588}'));
    }

    #[test]
    fn the_drawing_shows_the_same_modules_as_the_code() {
        let code = Code::of("sonostune").unwrap();
        let lines = code.lines(true);
        let (side, quiet) = (code.width() as isize + 8, 4);
        for y in 0..code.width() as isize {
            for x in 0..code.width() as isize {
                let (row, col) = ((y + quiet) as usize / 2, (x + quiet) as usize);
                let ch = lines[row].chars().nth(col).unwrap();
                let upper = (y + quiet) % 2 == 0;
                let shows_dark = match ch {
                    '\u{2588}' => true,
                    '\u{2580}' => upper,
                    '\u{2584}' => !upper,
                    _ => false,
                };
                assert_eq!(shows_dark, code.is_dark(x, y), "at {x},{y} of {side}");
            }
        }
    }
}
