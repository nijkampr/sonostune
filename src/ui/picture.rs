//! A saved measurement as a picture (PNG), for sharing. Reads a measurement that is already
//! saved: nothing plays and no speaker is asked anything. The picture holds the chart, the date,
//! what was compared and how it was measured. It never holds the room's name, the microphone's
//! name, a file path or anything about the person: a measurement file doesn't keep the room, and
//! the microphone's name (which can carry a person's name) is left out on purpose.
//!
//! The picture is drawn by hand with a small built-in font and encoded with the png crate (already
//! in the tree for the window's album art), so the command line makes it too, with no window.
//! The built-in font has the letters, digits and signs of English; any other letter shows as "?".

use std::path::Path;

use crate::domain::measurement::Curve;
use crate::i18n::msg;
use crate::R;

const W: usize = 1100;
const H: usize = 660;

type Rgb = [u8; 3];
const INK: Rgb = [0x0A, 0x0B, 0x0D];
const LINE: Rgb = [0x23, 0x26, 0x2B];
const PAPER: Rgb = [0xF2, 0xF3, 0xF5];
const MUTED: Rgb = [0x8A, 0x90, 0x99];
const ACCENT: Rgb = [0x4D, 0xD6, 0xFF];
const DIM: Rgb = [0x3A, 0x3F, 0x47];

const RANGE_DB: f64 = 9.0;
const F_LO: f64 = 40.0;
const F_HI: f64 = 20_000.0;

/// What the chart shows the difference of: Trueplay on against off, or the second value of a setting against the first.
pub fn legend(c: &Curve) -> String {
    if c.change.is_trueplay() {
        msg!("window-plot-title")
    } else {
        msg!("window-plot-title-change", name = c.change.setting.name(), first = c.change.shown(c.change.first), second = c.change.shown(c.change.second))
    }
}

/// How many bands really changed in this run, and how it was measured.
pub fn summary(c: &Curve) -> String {
    let real = c.bands.iter().filter(|b| b.significant(c.offset_db)).count();
    let bands = msg!("window-chart-summary", real = (real as i64), bands = (c.bands.len() as i64), noise = format!("{:.1}", c.typical_null_db()));
    let run = msg!("window-chart-summary-run", pairs = (c.pairs as i64), secs = format!("{:.0}", c.secs), volume = c.vol);
    format!("{bands} {run}")
}

/// "2026-12-07 09:40" in local time (numbers only, so it reads the same in every language).
/// `offset_s` is the computer's offset from UTC in seconds.
pub fn date_label(unix: u64, offset_s: i64) -> String {
    let t = unix as i64 + offset_s;
    let (days, secs) = (t.div_euclid(86_400), t.rem_euclid(86_400));
    // days since 1970-01-01 to a calendar date (Howard Hinnant's algorithm)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}", secs / 3600, secs % 3600 / 60)
}

/// The name offered for the file: the setting and the day, like "sonostune-trueplay-2026-12-07.png".
pub fn file_name(c: &Curve, offset_s: i64) -> String {
    let day = date_label(c.when, offset_s);
    format!("sonostune-{}-{}.png", c.change.setting.key(), day.split(' ').next().unwrap_or_default())
}

/// The picture as the bytes of a PNG file.
pub fn png(c: &Curve, offset_s: i64) -> R<Vec<u8>> {
    let canvas = draw(c, offset_s);
    let mut out = Vec::new();
    {
        let mut enc = ::png::Encoder::new(&mut out, W as u32, H as u32);
        enc.set_color(::png::ColorType::Rgb);
        enc.set_depth(::png::BitDepth::Eight);
        let mut w = enc.write_header()?;
        w.write_image_data(&canvas.px)?;
    }
    Ok(out)
}

/// Make the picture and write it to `path`, which must end in .png. The error says what to do next.
pub fn save(c: &Curve, offset_s: i64, path: &Path) -> R<()> {
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) {
        return Err(msg!("picture-needs-png", example = "room.png").into());
    }
    let bytes = png(c, offset_s)?;
    std::fs::write(path, bytes).map_err(|e| msg!("picture-write-failed", file = path.display().to_string(), why = e.to_string()))?;
    Ok(())
}

// ------------------------------------------------------------------ drawing

struct Canvas {
    px: Vec<u8>,
}

impl Canvas {
    fn new(bg: Rgb) -> Canvas {
        Canvas { px: bg.iter().copied().cycle().take(W * H * 3).collect() }
    }
    fn set(&mut self, x: i64, y: i64, c: Rgb) {
        if (0..W as i64).contains(&x) && (0..H as i64).contains(&y) {
            let i = (y as usize * W + x as usize) * 3;
            self.px[i..i + 3].copy_from_slice(&c);
        }
    }
    fn fill(&mut self, x: i64, y: i64, w: i64, h: i64, c: Rgb) {
        for yy in y..y + h {
            for xx in x..x + w {
                self.set(xx, yy, c);
            }
        }
    }
    fn frame(&mut self, x: i64, y: i64, w: i64, h: i64, c: Rgb) {
        self.fill(x, y, w, 1, c);
        self.fill(x, y + h - 1, w, 1, c);
        self.fill(x, y, 1, h, c);
        self.fill(x + w - 1, y, 1, h, c);
    }
    /// A line two pixels thick.
    fn line(&mut self, (x0, y0): (f64, f64), (x1, y1): (f64, f64), c: Rgb) {
        let steps = ((x1 - x0).abs().max((y1 - y0).abs()).ceil() as i64).max(1);
        for i in 0..=steps {
            let t = i as f64 / steps as f64;
            self.fill((x0 + (x1 - x0) * t).round() as i64, (y0 + (y1 - y0) * t).round() as i64, 2, 2, c);
        }
    }
    /// Text in capitals, `scale` pixels per dot. Returns the width drawn.
    fn text(&mut self, x: i64, y: i64, scale: i64, c: Rgb, s: &str) -> i64 {
        let mut cx = x;
        for ch in s.chars().flat_map(simple) {
            for (col, bits) in glyph(ch).iter().enumerate() {
                for row in 0..7 {
                    if bits >> row & 1 == 1 {
                        self.fill(cx + col as i64 * scale, y + row * scale, scale, scale, c);
                    }
                }
            }
            cx += 6 * scale;
        }
        cx - x
    }
}

fn text_width(s: &str, scale: i64) -> i64 {
    s.chars().flat_map(simple).count() as i64 * 6 * scale
}

/// Words that fit in `width` pixels, line by line.
fn wrap(s: &str, scale: i64, width: i64) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in s.split_whitespace() {
        match lines.last_mut() {
            Some(l) if text_width(&format!("{l} {word}"), scale) <= width => {
                l.push(' ');
                l.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    lines
}

/// Signs the built-in font doesn't have, as ones it does; capitals for letters.
fn simple(c: char) -> Vec<char> {
    match c {
        '\u{2212}' | '\u{2013}' | '\u{2014}' => vec!['-'],
        '\u{00B1}' => vec!['+', '/', '-'],
        '\u{00B7}' | '\u{2022}' => vec!['.'],
        '\u{2018}' | '\u{2019}' => vec!['\''],
        '\u{201C}' | '\u{201D}' => vec!['"'],
        c if c.is_ascii() => vec![c.to_ascii_uppercase()],
        _ => vec!['?'],
    }
}

fn draw(c: &Curve, offset_s: i64) -> Canvas {
    let mut cv = Canvas::new(INK);
    let (left, right, top, bottom) = (70i64, W as i64 - 30, 150i64, 470i64);
    let (aw, ah) = ((right - left) as f64, (bottom - top) as f64);
    let x = |hz: f64| left as f64 + (hz.log10() - F_LO.log10()) / (F_HI.log10() - F_LO.log10()) * aw;
    let y = |db: f64| top as f64 + ah / 2.0 - db.clamp(-RANGE_DB, RANGE_DB) / RANGE_DB * ah / 2.0;

    // what was compared, and when
    cv.text(30, 24, 3, PAPER, &legend(c));
    cv.text(30, 62, 2, MUTED, &date_label(c.when, offset_s));
    // the key to the squares
    let key_y = 100;
    let mut kx = 30;
    cv.fill(kx, key_y, 10, 10, ACCENT);
    kx += 18;
    kx += cv.text(kx, key_y - 2, 2, MUTED, &msg!("picture-real")) + 30;
    cv.frame(kx, key_y, 10, 10, MUTED);
    kx += 18;
    cv.text(kx, key_y - 2, 2, MUTED, &msg!("picture-noise"));

    // grid
    for db in [-6.0, -3.0, 3.0, 6.0] {
        cv.fill(left, y(db) as i64, right - left, 1, LINE);
    }
    cv.fill(left, y(0.0) as i64, right - left, 1, DIM);
    for (db, s) in [(6.0, "+6"), (0.0, "0"), (-6.0, "-6")] {
        let w = text_width(s, 2);
        cv.text(left - 10 - w, y(db) as i64 - 7, 2, MUTED, s);
    }
    for (hz, s) in [(50.0, "50"), (100.0, "100"), (200.0, "200"), (500.0, "500"), (1000.0, "1K"), (2000.0, "2K"), (5000.0, "5K"), (10_000.0, "10K")] {
        let px = x(hz) as i64;
        cv.fill(px, top, 1, bottom - top, LINE);
        cv.text(px - text_width(s, 2) / 2, bottom + 8, 2, MUTED, s);
    }
    let hz = msg!("window-plot-axis-hz");
    cv.text(right - text_width(&hz, 2), bottom + 28, 2, MUTED, &hz);
    cv.text(left - 40, top - 26, 2, MUTED, &msg!("picture-axis-db"));

    // the measurement: whiskers, line, squares
    for b in &c.bands {
        let (s, px) = (c.shape(b), x(b.hz));
        if b.ci_db.is_finite() {
            cv.fill(px as i64, y(s + b.ci_db) as i64, 1, ((y(s - b.ci_db) - y(s + b.ci_db)) as i64).max(1), DIM);
        }
    }
    for pair in c.bands.windows(2) {
        cv.line((x(pair[0].hz), y(c.shape(&pair[0]))), (x(pair[1].hz), y(c.shape(&pair[1]))), PAPER);
    }
    for b in &c.bands {
        let (px, py) = (x(b.hz) as i64 - 3, y(c.shape(b)) as i64 - 3);
        if b.significant(c.offset_db) {
            cv.fill(px, py, 7, 7, ACCENT);
        } else {
            cv.fill(px, py, 7, 7, INK);
            cv.frame(px, py, 7, 7, MUTED);
        }
    }

    // what it means, in words
    let mut ty = bottom + 62;
    for line in wrap(&summary(c), 2, W as i64 - 60) {
        cv.text(30, ty, 2, PAPER, &line);
        ty += 24;
    }
    cv.text(30, H as i64 - 34, 2, MUTED, &msg!("picture-footer"));
    cv
}

/// The 5 by 7 dots of a character: five columns, the top dot is the lowest bit.
fn glyph(c: char) -> [u8; 5] {
    match c {
        ' ' => [0x00, 0x00, 0x00, 0x00, 0x00],
        '!' => [0x00, 0x00, 0x5F, 0x00, 0x00],
        '"' => [0x00, 0x07, 0x00, 0x07, 0x00],
        '#' => [0x14, 0x7F, 0x14, 0x7F, 0x14],
        '%' => [0x23, 0x13, 0x08, 0x64, 0x62],
        '\'' => [0x00, 0x00, 0x07, 0x00, 0x00],
        '(' => [0x00, 0x1C, 0x22, 0x41, 0x00],
        ')' => [0x00, 0x41, 0x22, 0x1C, 0x00],
        '*' => [0x2A, 0x1C, 0x7F, 0x1C, 0x2A],
        '+' => [0x08, 0x08, 0x3E, 0x08, 0x08],
        ',' => [0x00, 0x50, 0x30, 0x00, 0x00],
        '-' => [0x08, 0x08, 0x08, 0x08, 0x08],
        '.' => [0x00, 0x60, 0x60, 0x00, 0x00],
        '/' => [0x20, 0x10, 0x08, 0x04, 0x02],
        '0' => [0x3E, 0x51, 0x49, 0x45, 0x3E],
        '1' => [0x00, 0x42, 0x7F, 0x40, 0x00],
        '2' => [0x72, 0x49, 0x49, 0x49, 0x46],
        '3' => [0x21, 0x41, 0x49, 0x4D, 0x33],
        '4' => [0x18, 0x14, 0x12, 0x7F, 0x10],
        '5' => [0x27, 0x45, 0x45, 0x45, 0x39],
        '6' => [0x3C, 0x4A, 0x49, 0x49, 0x31],
        '7' => [0x41, 0x21, 0x11, 0x09, 0x07],
        '8' => [0x36, 0x49, 0x49, 0x49, 0x36],
        '9' => [0x46, 0x49, 0x49, 0x29, 0x1E],
        ':' => [0x00, 0x00, 0x14, 0x00, 0x00],
        ';' => [0x00, 0x40, 0x34, 0x00, 0x00],
        '<' => [0x00, 0x08, 0x14, 0x22, 0x41],
        '=' => [0x14, 0x14, 0x14, 0x14, 0x14],
        '>' => [0x00, 0x41, 0x22, 0x14, 0x08],
        'A' => [0x7C, 0x12, 0x11, 0x12, 0x7C],
        'B' => [0x7F, 0x49, 0x49, 0x49, 0x36],
        'C' => [0x3E, 0x41, 0x41, 0x41, 0x22],
        'D' => [0x7F, 0x41, 0x41, 0x41, 0x3E],
        'E' => [0x7F, 0x49, 0x49, 0x49, 0x41],
        'F' => [0x7F, 0x09, 0x09, 0x09, 0x01],
        'G' => [0x3E, 0x41, 0x41, 0x51, 0x73],
        'H' => [0x7F, 0x08, 0x08, 0x08, 0x7F],
        'I' => [0x00, 0x41, 0x7F, 0x41, 0x00],
        'J' => [0x20, 0x40, 0x41, 0x3F, 0x01],
        'K' => [0x7F, 0x08, 0x14, 0x22, 0x41],
        'L' => [0x7F, 0x40, 0x40, 0x40, 0x40],
        'M' => [0x7F, 0x02, 0x1C, 0x02, 0x7F],
        'N' => [0x7F, 0x04, 0x08, 0x10, 0x7F],
        'O' => [0x3E, 0x41, 0x41, 0x41, 0x3E],
        'P' => [0x7F, 0x09, 0x09, 0x09, 0x06],
        'Q' => [0x3E, 0x41, 0x51, 0x21, 0x5E],
        'R' => [0x7F, 0x09, 0x19, 0x29, 0x46],
        'S' => [0x26, 0x49, 0x49, 0x49, 0x32],
        'T' => [0x03, 0x01, 0x7F, 0x01, 0x03],
        'U' => [0x3F, 0x40, 0x40, 0x40, 0x3F],
        'V' => [0x1F, 0x20, 0x40, 0x20, 0x1F],
        'W' => [0x3F, 0x40, 0x38, 0x40, 0x3F],
        'X' => [0x63, 0x14, 0x08, 0x14, 0x63],
        'Y' => [0x03, 0x04, 0x78, 0x04, 0x03],
        'Z' => [0x61, 0x59, 0x49, 0x4D, 0x43],
        '_' => [0x40, 0x40, 0x40, 0x40, 0x40],
        // anything else: a question mark
        _ => [0x02, 0x01, 0x59, 0x09, 0x06],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::measurement::Band;
    use crate::domain::{Change, Setting};
    use crate::i18n::tests::in_language;

    fn curve() -> Curve {
        let band = |hz: f64, diff: f64, snr: f64| {
            let raw = -10.0 * (hz / 1000.0).log10();
            Band { hz, on_db: raw + diff, off_db: raw, diff_db: diff, null_db: 0.3, ci_db: 0.6, snr_db: snr }
        };
        let bands = [(50.0, -4.0, 20.0), (80.0, -2.5, 20.0), (125.0, -0.2, 20.0), (250.0, 0.1, 20.0), (500.0, 1.5, 20.0), (1000.0, 3.0, 20.0), (2000.0, 0.3, 20.0), (4000.0, -1.0, 3.0), (8000.0, 0.0, 20.0)];
        Curve {
            bands: bands.iter().map(|&(hz, d, s)| band(hz, d, s)).collect(),
            offset_db: 0.0,
            pairs: 3,
            secs: 10.0,
            vol: 25,
            mic: "Rene's MacBook Microphone".into(),
            mic_sr: 48_000,
            // 2026-12-07 08:40:00 UTC
            when: 1_796_632_800,
            change: Change::trueplay(),
            file: Some("/home/rene/measurements/room.csv".into()),
        }
    }

    fn pixels(png_bytes: &[u8]) -> (u32, u32, Vec<u8>) {
        let mut reader = ::png::Decoder::new(std::io::Cursor::new(png_bytes)).read_info().unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).unwrap();
        assert_eq!((info.color_type, info.bit_depth), (::png::ColorType::Rgb, ::png::BitDepth::Eight));
        buf.truncate(info.buffer_size());
        (info.width, info.height, buf)
    }

    /// FNV-1a: a small fingerprint of the pixels.
    fn fingerprint(bytes: &[u8]) -> u64 {
        bytes.iter().fold(0xcbf29ce484222325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100000001b3))
    }

    #[test]
    fn dates_come_out_right() {
        assert_eq!(date_label(0, 0), "1970-01-01 00:00");
        // 2026-12-07 08:40:00 UTC, shown at UTC+1
        assert_eq!(date_label(1_796_632_800, 3600), "2026-12-07 09:40");
        // leap day, and the day before a new year seen from the east
        assert_eq!(date_label(1_709_164_800, 0), "2024-02-29 00:00");
        assert_eq!(date_label(1_767_225_600 - 60, 7200), "2026-01-01 01:59");
        // a zone behind UTC goes back a day
        assert_eq!(date_label(1_767_225_600, -3600), "2025-12-31 23:00");
    }

    #[test]
    fn the_file_is_offered_with_the_setting_and_the_day() {
        assert_eq!(file_name(&curve(), 0), "sonostune-trueplay-2026-12-07.png");
        let sub = Curve { change: Change::levels(Setting::Sub, 0, 4).unwrap(), ..curve() };
        assert_eq!(file_name(&sub, 0), "sonostune-sub-2026-12-07.png");
    }

    #[test]
    fn the_picture_is_a_png_of_the_set_size() {
        let bytes = png(&curve(), 0).unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        let (w, h, px) = pixels(&bytes);
        assert_eq!((w as usize, h as usize, px.len()), (W, H, W * H * 3));
        // the chart is drawn: more than the background is in it
        assert!(px.chunks(3).any(|p| p == ACCENT), "a real change is marked in the accent colour");
        assert!(px.chunks(3).any(|p| p == PAPER), "the line and the title are drawn");
    }

    /// The snapshot: the same measurement gives the same picture, pixel for pixel. If you changed the
    /// look on purpose, look at the picture (write it with "sonostune measure --show <csv> --picture x.png"),
    /// then put the new number here.
    #[test]
    fn the_picture_of_a_saved_measurement_does_not_change_by_itself() {
        let (_, _, px) = pixels(&png(&curve(), 3600).unwrap());
        assert_eq!(fingerprint(&px), 7_938_961_762_546_472_641, "the picture changed: see the note above this test");
    }

    #[test]
    fn nothing_that_names_a_person_or_a_place_is_in_the_picture() {
        let plain = png(&curve(), 0).unwrap();
        // the microphone's name and where the file lies are left out
        let other = Curve { mic: "Somebody Else's Headset".into(), file: None, ..curve() };
        assert_eq!(plain, png(&other, 0).unwrap());
        // and neither is in the bytes of the file, not even as a text chunk
        for needle in ["Rene", "MacBook", "rene", "measurements"] {
            assert!(!plain.windows(needle.len()).any(|w| w == needle.as_bytes()), "{needle} is in the picture file");
        }
    }

    #[test]
    fn the_picture_follows_the_measurement() {
        let base = png(&curve(), 0).unwrap();
        // another day, another setting, another result: each is a different picture
        assert_ne!(base, png(&Curve { when: curve().when + 86_400, ..curve() }, 0).unwrap());
        assert_ne!(base, png(&Curve { change: Change::levels(Setting::Sub, 0, 4).unwrap(), ..curve() }, 0).unwrap());
        let mut louder = curve();
        louder.bands[5].diff_db = -3.0;
        assert_ne!(base, png(&louder, 0).unwrap());
        // a run with no bands at all still makes a picture
        assert!(png(&Curve { bands: vec![], ..curve() }, 0).is_ok());
        // a band with no interval (one pass) does not break the drawing
        let mut open = curve();
        open.bands[2].ci_db = f64::NAN;
        assert!(png(&open, 0).is_ok());
    }

    #[test]
    fn the_words_on_the_picture_come_out_in_the_chosen_language() {
        let english = png(&curve(), 0).unwrap();
        in_language("xx", || {
            assert_ne!(english, png(&curve(), 0).unwrap());
            assert_eq!(legend(&curve()), "xx: Trueplay on − off");
        });
        assert_eq!(legend(&curve()), "Trueplay on − off");
    }

    #[test]
    fn long_text_wraps_and_unknown_letters_are_a_question_mark() {
        let lines = wrap("one two three four five six seven", 2, 12 * 6 * 2);
        assert_eq!(lines, ["one two", "three four", "five six", "seven"]);
        assert!(lines.iter().all(|l| text_width(l, 2) <= 12 * 6 * 2));
        assert_eq!(simple('é'), vec!['?']);
        assert_eq!(simple('−'), vec!['-']);
        assert_eq!(simple('±'), vec!['+', '/', '-']);
        assert_eq!(simple('q'), vec!['Q']);
        assert_eq!(glyph('é'), glyph('?'));
    }

    #[test]
    fn saving_writes_a_png_and_says_what_to_do_when_it_cannot() {
        let dir = std::env::temp_dir().join(format!("sonostune-picture-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("room.png");
        save(&curve(), 0, &file).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), png(&curve(), 0).unwrap());
        // a capital .PNG is fine
        save(&curve(), 0, &dir.join("ROOM.PNG")).unwrap();
        // not a .png: nothing is written, and the message says what to type
        let e = save(&curve(), 0, &dir.join("room.csv")).unwrap_err().to_string();
        assert!(e.contains(".png") && e.contains("try again"), "{e}");
        assert!(!dir.join("room.csv").exists());
        let e = save(&curve(), 0, &dir.join("room")).unwrap_err().to_string();
        assert!(e.contains(".png"), "{e}");
        // a folder that is not there
        let e = save(&curve(), 0, &dir.join("nope").join("room.png")).unwrap_err().to_string();
        assert!(e.contains("Could not save the picture") && e.contains("try again"), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
