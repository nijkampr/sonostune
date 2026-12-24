//! A saved measurement as a picture (PNG), for sharing. Reads a measurement that is already
//! saved: nothing plays and no speaker is asked anything. The picture holds the chart, the date,
//! what was compared and how it was measured. It never holds the room's name, the microphone's
//! name, a file path or anything about the person: a measurement file doesn't keep the room, and
//! the microphone's name (which can carry a person's name) is left out on purpose.
//!
//! The picture is drawn by hand with Inter (the same font file the window carries, SIL OFL, see
//! assets/fonts/) through ab_glyph, and encoded with the png crate, so the command line makes it
//! too, with no window, and both make the same picture. Inter covers Latin, Greek and Cyrillic.
//! Scripts that need shaping (Arabic, Hindi) or a larger alphabet (Chinese) show the font's empty
//! box for now.

use std::path::Path;
use std::sync::OnceLock;

use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont};

use crate::domain::measurement::{Band, Curve};
use crate::i18n::msg;
use crate::R;

const W: usize = 1100;
const H: usize = 700;
/// The chart area, in pixels.
const LEFT: i64 = 70;
const RIGHT: i64 = W as i64 - 30;
const TOP: i64 = 200;
const BOTTOM: i64 = 500;
/// The margin on both sides of the text.
const MARGIN: i64 = 30;
const FONT: &[u8] = include_bytes!("../../assets/fonts/Inter-Regular.ttf");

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
    let (real, reading) = c.bands_changed();
    let noise = format!("{:.1}", c.typical_null_db());
    let bands = match reading {
        crate::domain::chance::BandsChanged::Chance => msg!("window-chart-summary-chance", real = (real as i64), bands = (c.bands.len() as i64), noise = noise),
        _ => msg!("window-chart-summary", real = (real as i64), bands = (c.bands.len() as i64), noise = noise),
    };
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

/// Make the picture and write it to `path`, which must end in .png. A file that is already there is only
/// replaced when `replace` is true (the window's save box has already asked); otherwise it is left alone.
/// The error says what to do next.
pub fn save(c: &Curve, offset_s: i64, path: &Path, replace: bool) -> R<()> {
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) {
        return Err(msg!("picture-needs-png", example = "room.png").into());
    }
    let bytes = png(c, offset_s)?;
    write_file(path, &bytes, replace, |out, bytes| std::io::Write::write_all(out, bytes))
}

/// Write `bytes` to `path`, with `write` doing the writing (a test makes it fail halfway). A file that is only partly written is taken
/// away again, so the person is never left with a picture that does not open.
fn write_file(path: &Path, bytes: &[u8], replace: bool, write: impl FnOnce(&mut std::fs::File, &[u8]) -> std::io::Result<()>) -> R<()> {
    let file = path.display().to_string();
    let mut open = std::fs::OpenOptions::new();
    open.write(true);
    if replace {
        open.create(true).truncate(true);
    } else {
        // create_new: no gap between looking and writing in which another file could appear
        open.create_new(true);
    }
    let mut out = open.open(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::AlreadyExists => msg!("picture-exists", file = file.as_str()),
        _ => msg!("picture-write-failed", file = file.as_str(), why = crate::i18n::io_reason(&e)),
    })?;
    if let Err(e) = write(&mut out, bytes) {
        drop(out);
        // the file is ours here: made new, or emptied to be replaced
        let _ = std::fs::remove_file(path);
        return Err(msg!("picture-write-failed", file = file.as_str(), why = crate::i18n::io_reason(&e)).into());
    }
    Ok(())
}

// ------------------------------------------------------------------ drawing

fn font() -> &'static FontRef<'static> {
    static F: OnceLock<FontRef<'static>> = OnceLock::new();
    F.get_or_init(|| FontRef::try_from_slice(FONT).expect("the font in the program is a font"))
}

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
    /// Colour `c` laid over what is there, `cover` (0 to 1) of the way.
    fn blend(&mut self, x: i64, y: i64, c: Rgb, cover: f32) {
        if (0..W as i64).contains(&x) && (0..H as i64).contains(&y) {
            let i = (y as usize * W + x as usize) * 3;
            for k in 0..3 {
                self.px[i + k] = (f32::from(self.px[i + k]) * (1.0 - cover) + f32::from(c[k]) * cover).round() as u8;
            }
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
    /// One line of text, `px` pixels tall, its top at `y`. It is not cut: fit it first. Returns the width drawn.
    fn text(&mut self, x: i64, y: i64, px: f32, c: Rgb, s: &str) -> i64 {
        let scaled = font().as_scaled(PxScale::from(px));
        let baseline = y as f32 + scaled.ascent();
        let mut pen = x as f32;
        let mut last = None;
        for ch in s.chars() {
            let id = font().glyph_id(ch);
            if let Some(prev) = last {
                pen += scaled.kern(prev, id);
            }
            let glyph = id.with_scale_and_position(PxScale::from(px), point(pen, baseline));
            if let Some(outline) = font().outline_glyph(glyph) {
                let at = outline.px_bounds().min;
                outline.draw(|gx, gy, cover| self.blend(at.x as i64 + i64::from(gx), at.y as i64 + i64::from(gy), c, cover));
            }
            pen += scaled.h_advance(id);
            last = Some(id);
        }
        (pen - x as f32).round() as i64
    }
}

/// How wide `s` is when drawn `px` pixels tall.
fn text_width(s: &str, px: f32) -> i64 {
    let scaled = font().as_scaled(PxScale::from(px));
    let (mut w, mut last) = (0.0f32, None);
    for ch in s.chars() {
        let id = font().glyph_id(ch);
        if let Some(prev) = last {
            w += scaled.kern(prev, id);
        }
        w += scaled.h_advance(id);
        last = Some(id);
    }
    w.round() as i64
}

/// `s` as at most `max_lines` lines of at most `width` pixels: broken between words, a word that is
/// longer than a line broken inside it, and when there is still too much, the last line ends in "…".
fn fit(s: &str, px: f32, width: i64, max_lines: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in s.split_whitespace() {
        let joined = lines.last().map(|l| format!("{l} {word}"));
        match joined {
            Some(j) if text_width(&j, px) <= width => *lines.last_mut().unwrap() = j,
            _ => {
                // a word wider than the line goes on in pieces
                let mut rest = word.to_string();
                while text_width(&rest, px) > width {
                    let mut cut = rest.chars().count().saturating_sub(1).max(1);
                    while cut > 1 && text_width(&rest.chars().take(cut).collect::<String>(), px) > width {
                        cut -= 1;
                    }
                    lines.push(rest.chars().take(cut).collect());
                    rest = rest.chars().skip(cut).collect();
                }
                lines.push(rest);
            }
        }
    }
    if lines.len() > max_lines {
        lines.truncate(max_lines);
        if let Some(last) = lines.last_mut() {
            while !last.is_empty() && text_width(&format!("{last}…"), px) > width {
                last.pop();
            }
            last.push('…');
        }
    }
    lines
}

/// Text that has to be on one line, cut with "…" when it does not fit.
fn one_line(s: &str, px: f32, width: i64) -> String {
    fit(s, px, width, 1).into_iter().next().unwrap_or_default()
}

fn draw(c: &Curve, offset_s: i64) -> Canvas {
    let mut cv = Canvas::new(INK);
    let (aw, ah) = ((RIGHT - LEFT) as f64, (BOTTOM - TOP) as f64);
    let x = |hz: f64| LEFT as f64 + (hz.log10() - F_LO.log10()) / (F_HI.log10() - F_LO.log10()) * aw;
    let y = |db: f64| TOP as f64 + ah / 2.0 - db.clamp(-RANGE_DB, RANGE_DB) / RANGE_DB * ah / 2.0;
    let full = W as i64 - 2 * MARGIN;

    // what was compared (two lines at most), and when
    let mut ty = 18;
    for line in fit(&legend(c), 34.0, full, 2) {
        cv.text(MARGIN, ty, 34.0, PAPER, &line);
        ty += 42;
    }
    cv.text(MARGIN, 108, 22.0, MUTED, &date_label(c.when, offset_s));
    // the key to the squares
    let key_y = 140;
    let mut kx = MARGIN;
    cv.fill(kx, key_y + 5, 11, 11, ACCENT);
    kx += 20;
    kx += cv.text(kx, key_y, 20.0, MUTED, &one_line(&msg!("picture-real"), 20.0, 400)) + 36;
    cv.frame(kx, key_y + 5, 11, 11, MUTED);
    kx += 20;
    cv.text(kx, key_y, 20.0, MUTED, &one_line(&msg!("picture-noise"), 20.0, W as i64 - MARGIN - kx));

    // grid
    for db in [-6.0, -3.0, 3.0, 6.0] {
        cv.fill(LEFT, y(db) as i64, RIGHT - LEFT, 1, LINE);
    }
    cv.fill(LEFT, y(0.0) as i64, RIGHT - LEFT, 1, DIM);
    for (db, s) in [(6.0, "+6"), (0.0, "0"), (-6.0, "-6")] {
        cv.text(LEFT - 10 - text_width(s, 18.0), y(db) as i64 - 11, 18.0, MUTED, s);
    }
    let thousands = |n: i64| ((n * 1000) as f64, msg!("window-plot-tick-k", number = n));
    for (hz, s) in [(50.0, "50".to_string()), (100.0, "100".into()), (200.0, "200".into()), (500.0, "500".into()), thousands(1), thousands(2), thousands(5), thousands(10)] {
        let px = x(hz) as i64;
        cv.fill(px, TOP, 1, BOTTOM - TOP, LINE);
        cv.text(px - text_width(&s, 18.0) / 2, BOTTOM + 8, 18.0, MUTED, &s);
    }
    let hz = one_line(&msg!("window-plot-axis-hz"), 18.0, 200);
    cv.text(RIGHT - text_width(&hz, 18.0), BOTTOM + 32, 18.0, MUTED, &hz);
    cv.text(LEFT - 40, TOP - 28, 18.0, MUTED, &one_line(&msg!("picture-axis-db"), 18.0, 200));

    // the measurement: whiskers, line, squares. A band with no number to draw is left out.
    let points: Vec<(&Band, f64, f64)> = c.bands.iter().filter(|b| b.hz.is_finite() && b.hz > 0.0 && c.shape(b).is_finite()).map(|b| (b, x(b.hz), y(c.shape(b)))).collect();
    for (b, px, _) in &points {
        let s = c.shape(b);
        if b.ci_db.is_finite() {
            cv.fill(*px as i64, y(s + b.ci_db) as i64, 1, ((y(s - b.ci_db) - y(s + b.ci_db)) as i64).max(1), DIM);
        }
    }
    for pair in points.windows(2) {
        cv.line((pair[0].1, pair[0].2), (pair[1].1, pair[1].2), PAPER);
    }
    for (b, px, py) in &points {
        let (px, py) = (*px as i64 - 3, *py as i64 - 3);
        if b.significant(c.offset_db) {
            cv.fill(px, py, 7, 7, ACCENT);
        } else {
            cv.fill(px, py, 7, 7, INK);
            cv.frame(px, py, 7, 7, MUTED);
        }
    }

    // what it means, in words (three lines at most)
    let mut ty = BOTTOM + 68;
    for line in fit(&summary(c), 22.0, full, 3) {
        cv.text(MARGIN, ty, 22.0, PAPER, &line);
        ty += 30;
    }
    cv.text(MARGIN, H as i64 - 40, 20.0, MUTED, &one_line(&msg!("picture-footer"), 20.0, full));
    cv
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Change, Setting};
    use crate::i18n::tests::in_language;

    #[test]
    fn a_picture_that_fails_halfway_leaves_no_file_behind() {
        let dir = std::env::temp_dir().join(format!("sonostune-picture-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let half = |out: &mut std::fs::File, bytes: &[u8]| -> std::io::Result<()> {
            std::io::Write::write_all(out, &bytes[..bytes.len() / 2])?;
            Err(std::io::Error::from(std::io::ErrorKind::StorageFull))
        };
        for replace in [false, true] {
            let path = dir.join(format!("half-{replace}.png"));
            let said = write_file(&path, b"not a whole picture", replace, half).unwrap_err().to_string();
            assert!(said.contains("Could not save the picture") && said.contains("the disk is full"), "{said}");
            assert!(!path.exists(), "a half written picture stayed (replace {replace})");
        }
        // a write that works leaves the whole file, and a file that is already there is left alone when it may not be replaced
        let path = dir.join("whole.png");
        write_file(&path, b"whole", false, |out, b| std::io::Write::write_all(out, b)).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"whole");
        let said = write_file(&path, b"other", false, half).unwrap_err().to_string();
        assert!(said.contains("already") || said.contains("exists"), "{said}");
        assert_eq!(std::fs::read(&path).unwrap(), b"whole", "the file that was there stays when it may not be replaced");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_count_that_luck_gives_is_not_called_a_change() {
        // 60 bands, two of them over their interval: that happens by chance alone
        let band = |i: usize| Band { hz: 100.0 + i as f64, on_db: 0.0, off_db: 0.0, diff_db: if i < 2 { 1.2 } else { 0.0 }, null_db: 0.3, ci_db: 0.5, snr_db: 20.0 };
        let c = Curve { bands: (0..60).map(band).collect(), ..curve() };
        let said = summary(&c);
        assert!(said.starts_with("No clear change.") && said.contains("2 of 60 bands") && !said.contains("for real"), "{said}");
        // twelve of them are not luck
        let band = |i: usize| Band { hz: 100.0 + i as f64, on_db: 0.0, off_db: 0.0, diff_db: if i < 12 { 1.2 } else { 0.0 }, null_db: 0.3, ci_db: 0.5, snr_db: 20.0 };
        let c = Curve { bands: (0..60).map(band).collect(), ..curve() };
        assert!(summary(&c).starts_with("12 of 60 bands changed for real."), "{}", summary(&c));
        // none is still said as it was
        let c = Curve { bands: (0..60).map(|i| Band { hz: 100.0 + i as f64, on_db: 0.0, off_db: 0.0, diff_db: 0.0, null_db: 0.3, ci_db: 0.5, snr_db: 20.0 }).collect(), ..curve() };
        assert!(summary(&c).starts_with("0 of 60 bands changed for real."), "{}", summary(&c));
        crate::i18n::tests::in_language("xx", || assert!(summary(&Curve { bands: (0..60).map(band).collect(), ..curve() }).starts_with("xx: ")));
    }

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
            software: String::new(),
            dials: Vec::new(),
            room: String::new(),
            seat: String::new(),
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

    fn picture_pixels(c: &Curve) -> Vec<u8> {
        pixels(&png(c, 0).unwrap()).2
    }

    /// The pixels of the chart itself: grid, line and squares, no text.
    fn chart_area(px: &[u8]) -> Vec<u8> {
        (TOP..BOTTOM).flat_map(|y| (LEFT..RIGHT).flat_map(move |x| (0..3).map(move |k| (y, x, k)))).map(|(y, x, k)| px[(y as usize * W + x as usize) * 3 + k]).collect()
    }

    /// How many pixels differ: a failing snapshot says by how much.
    fn differing(a: &[u8], b: &[u8]) -> usize {
        a.chunks(3).zip(b.chunks(3)).filter(|(p, q)| p != q).count()
    }

    /// Pixels that are not the background.
    fn ink(px: &[u8]) -> usize {
        px.chunks(3).filter(|p| *p != INK).count()
    }

    /// The pixels of a short text drawn on its own.
    fn drawn(s: &str, px: f32) -> usize {
        let mut cv = Canvas::new(INK);
        cv.text(10, 10, px, PAPER, s);
        ink(&cv.px)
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

    /// The snapshot, kept loose on purpose: a log10 that differs in its last digit on another system can move a
    /// square by a pixel, and smoothed letters differ a pixel too. So it counts instead of comparing every pixel:
    /// each band that really changed has one filled square near where it belongs, nothing else is filled, the
    /// 0 dB line is where it should be, and the text makes about as much ink as before.
    /// If you changed the look on purpose, look at the picture (make one with
    /// "sonostune measure --show <csv> --picture x.png"), then put the new numbers here.
    #[test]
    fn the_picture_of_a_saved_measurement_does_not_change_by_itself() {
        const INK_PIXELS: usize = 20_981;
        let c = curve();
        let px = picture_pixels(&c);
        let at = |x: i64, y: i64| [px[(y as usize * W + x as usize) * 3], px[(y as usize * W + x as usize) * 3 + 1], px[(y as usize * W + x as usize) * 3 + 2]];
        let in_box = |cx: i64, cy: i64, r: i64, colour: Rgb| (cy - r..=cy + r).flat_map(|y| (cx - r..=cx + r).map(move |x| (x, y))).filter(|&(x, y)| at(x, y) == colour).count();
        // the squares: 4 bands changed for real (50, 80, 500 and 1000 Hz), each a filled 7 by 7
        let (aw, ah) = ((RIGHT - LEFT) as f64, (BOTTOM - TOP) as f64);
        let mut real = 0;
        for b in c.bands.iter().filter(|b| b.significant(c.offset_db)) {
            let cx = LEFT as f64 + (b.hz.log10() - F_LO.log10()) / (F_HI.log10() - F_LO.log10()) * aw;
            let cy = TOP as f64 + ah / 2.0 - c.shape(b) / RANGE_DB * ah / 2.0;
            assert_eq!(in_box(cx.round() as i64, cy.round() as i64, 6, ACCENT), 49, "the square of {} Hz is not where it belongs", b.hz);
            real += 1;
        }
        assert_eq!(real, 4);
        // the chart area has those squares and nothing else in the accent colour
        let area: Vec<u8> = chart_area(&px);
        assert_eq!(area.chunks(3).filter(|p| *p == ACCENT).count(), real * 49);
        // the 0 dB line runs along the left of the chart
        assert_eq!(at(LEFT + 2, TOP + (BOTTOM - TOP) / 2), DIM);
        let n = ink(&px);
        assert!(n.abs_diff(INK_PIXELS) * 50 < INK_PIXELS, "the text changed: {n} pixels have ink, it was {INK_PIXELS}");
    }

    #[test]
    fn nothing_that_names_a_person_or_a_place_is_in_the_picture() {
        let plain = png(&curve(), 0).unwrap();
        // the microphone's name and where the file lies are left out
        let other = Curve { mic: "Somebody Else's Headset".into(), file: None, room: String::new(), software: String::new(), ..curve() };
        assert_eq!(plain, png(&other, 0).unwrap());
        // and neither is in the bytes of the file, not even as a text chunk
        for needle in ["Rene", "MacBook", "rene", "measurements", "RINCON", "Sonos 17"] {
            assert!(!plain.windows(needle.len()).any(|w| w == needle.as_bytes()), "{needle} is in the picture file");
        }
    }

    #[test]
    fn the_picture_follows_the_measurement() {
        let base = picture_pixels(&curve());
        // another day, another setting, another result: each is a different picture
        assert!(differing(&base, &picture_pixels(&Curve { when: curve().when + 86_400, ..curve() })) > 0);
        assert!(differing(&base, &picture_pixels(&Curve { change: Change::levels(Setting::Sub, 0, 4).unwrap(), ..curve() })) > 0);
        let mut louder = curve();
        louder.bands[5].diff_db = -3.0;
        assert!(differing(&chart_area(&base), &chart_area(&picture_pixels(&louder))) > 0);
        // a run with no bands at all still makes a picture
        assert!(png(&Curve { bands: vec![], ..curve() }, 0).is_ok());
    }

    #[test]
    fn a_band_with_no_number_is_left_out_not_drawn_wrong() {
        let mut open = curve();
        open.bands[2].ci_db = f64::NAN;
        assert!(png(&open, 0).is_ok(), "a missing interval does not stop the picture");
        // no number for the band: no point, no whisker, and the line goes on to the next band
        let mut nan = curve();
        nan.bands[3].diff_db = f64::NAN;
        let mut gone = curve();
        gone.bands.remove(3);
        assert_eq!(chart_area(&picture_pixels(&nan)), chart_area(&picture_pixels(&gone)));
        let mut inf = curve();
        inf.bands[3].diff_db = f64::INFINITY;
        inf.bands[4].hz = f64::NAN;
        assert!(png(&inf, 0).is_ok());
    }

    #[test]
    fn the_words_on_the_picture_come_out_in_the_chosen_language() {
        let english = picture_pixels(&curve());
        in_language("xx", || {
            assert_ne!(english, picture_pixels(&curve()));
            assert_eq!(legend(&curve()), "xx: Trueplay on − off");
        });
        assert_eq!(legend(&curve()), "Trueplay on − off");
    }

    #[test]
    fn the_dutch_picture_has_every_word_in_the_font_and_is_not_the_english_one() {
        let sub = Curve { change: Change::levels(Setting::Sub, 0, 4).unwrap(), ..curve() };
        let english = picture_pixels(&curve());
        in_language("nl", || {
            assert_eq!(legend(&curve()), "Trueplay aan − uit");
            assert_ne!(english, picture_pixels(&curve()));
            assert!(png(&sub, 0).is_ok());
            let mut said = vec![msg!("picture-real"), msg!("picture-noise"), msg!("picture-axis-db"), msg!("picture-footer"), msg!("window-plot-axis-hz")];
            for c in [curve(), sub.clone()] {
                said.extend([legend(&c), summary(&c), date_label(c.when, 0)]);
            }
            for s in &said {
                assert!(!s.contains('?'), "{s}");
                for ch in s.chars() {
                    assert_ne!(font().glyph_id(ch).0, 0, "{ch:?} in {s:?} is not in the font");
                }
            }
        });
    }

    #[test]
    fn letters_with_marks_and_other_alphabets_are_drawn_not_replaced() {
        let font = font();
        for word in ["é", "ü", "ß", "ø", "ñ", "Привет", "ЖжЩщЫы", "αβγΩ", "±−…"] {
            for ch in word.chars() {
                assert_ne!(font.glyph_id(ch).0, 0, "{ch} is not in the font");
                assert!(drawn(&ch.to_string(), 30.0) > 20, "{ch} leaves no ink");
            }
        }
        // the empty box the font uses for a letter it lacks is drawn, and is not what any of those look like
        let blank = |s: &str| {
            let mut cv = Canvas::new(INK);
            cv.text(10, 10, 30.0, PAPER, s);
            cv.px
        };
        let missing = blank("\u{10FFFF}");
        assert!(ink(&missing) > 0, "the empty box has to show");
        for ch in "éüßøñПривет".chars() {
            assert_ne!(blank(&ch.to_string()), missing, "{ch} came out as the empty box");
        }
        // capitals and small letters stay as they are: dB is not DB, Hz is not HZ
        assert_ne!(drawn("dB", 30.0), drawn("DB", 30.0));
        assert_ne!(drawn("Hz", 30.0), drawn("HZ", 30.0));
    }

    #[test]
    fn every_word_on_the_english_picture_is_in_the_font_and_has_no_question_mark() {
        let sub = Curve { change: Change::levels(Setting::Sub, 0, 4).unwrap(), ..curve() };
        let night = Curve { change: Change::parse(Setting::Night, None).unwrap(), ..curve() };
        let mut said = vec![msg!("picture-real"), msg!("picture-noise"), msg!("picture-axis-db"), msg!("picture-footer"), msg!("window-plot-axis-hz")];
        for c in [curve(), sub, night] {
            said.extend([legend(&c), summary(&c), date_label(c.when, 0)]);
        }
        for s in &said {
            assert!(!s.contains('?'), "{s}");
            for ch in s.chars() {
                assert_ne!(font().glyph_id(ch).0, 0, "{ch:?} in {s:?} is not in the font");
            }
        }
        // the made-up language too
        in_language("xx", || assert!(!legend(&curve()).contains('?') && !summary(&curve()).contains('?')));
    }

    #[test]
    fn text_that_is_too_long_is_wrapped_split_or_cut_with_dots() {
        let wide = 150;
        // words break between words
        let lines = fit("the quick brown fox jumps over the lazy dog again and again", 20.0, wide, 10);
        assert!(lines.len() > 1 && lines.iter().all(|l| text_width(l, 20.0) <= wide), "{lines:?}");
        assert_eq!(lines.join(" "), "the quick brown fox jumps over the lazy dog again and again");
        // a word longer than the line is split inside, and nothing is lost
        let long = "Donaudampfschifffahrtsgesellschaftskapitaensmuetze";
        let lines = fit(long, 20.0, wide, 10);
        assert!(lines.len() > 1 && lines.iter().all(|l| text_width(l, 20.0) <= wide), "{lines:?}");
        assert_eq!(lines.concat(), long);
        // too many lines: the last one ends in dots and still fits
        let lines = fit("the quick brown fox jumps over the lazy dog again and again", 20.0, wide, 2);
        assert_eq!(lines.len(), 2);
        assert!(lines[1].ends_with('…') && lines.iter().all(|l| text_width(l, 20.0) <= wide), "{lines:?}");
        // one line only
        let one = one_line("a very long sentence that cannot fit on one short line at all", 20.0, wide);
        assert!(one.ends_with('…') && text_width(&one, 20.0) <= wide, "{one}");
        assert_eq!(one_line("short", 20.0, wide), "short");
        // nothing to say, nothing drawn; a width smaller than a letter does not loop for ever
        assert!(fit("", 20.0, wide, 2).is_empty());
        assert!(!fit("WWWW", 20.0, 3, 2).is_empty());
    }

    #[test]
    fn a_very_long_title_stays_on_the_picture() {
        // a setting name as long as a sentence, in a language with long words: it wraps to two lines
        let mut long = curve();
        long.change = Change::levels(Setting::Sub, 0, 4).unwrap();
        in_language("xx", || {
            let title = legend(&long);
            let lines = fit(&format!("{title} {title} {title} {title}"), 34.0, W as i64 - 2 * MARGIN, 2);
            assert_eq!(lines.len(), 2);
            assert!(lines.iter().all(|l| text_width(l, 34.0) <= W as i64 - 2 * MARGIN));
            assert!(png(&long, 0).is_ok());
        });
    }

    #[test]
    fn saving_writes_a_png_and_says_what_to_do_when_it_cannot() {
        let dir = std::env::temp_dir().join(format!("sonostune-picture-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("room.png");
        save(&curve(), 0, &file, false).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), png(&curve(), 0).unwrap());
        // a capital .PNG is fine
        save(&curve(), 0, &dir.join("OTHER.PNG"), false).unwrap();
        // a file that is already there is not replaced unless the person said so
        std::fs::write(dir.join("mine.png"), b"mine").unwrap();
        let e = save(&curve(), 0, &dir.join("mine.png"), false).unwrap_err().to_string();
        assert!(e.contains("already") && e.contains("another name") && e.contains("delete"), "{e}");
        assert_eq!(std::fs::read(dir.join("mine.png")).unwrap(), b"mine");
        save(&curve(), 0, &dir.join("mine.png"), true).unwrap();
        assert_eq!(std::fs::read(dir.join("mine.png")).unwrap(), png(&curve(), 0).unwrap());
        // not a .png: nothing is written, and the message says what to type
        let e = save(&curve(), 0, &dir.join("room.csv"), false).unwrap_err().to_string();
        assert!(e.contains(".png") && e.contains("try again"), "{e}");
        assert!(!dir.join("room.csv").exists());
        let e = save(&curve(), 0, &dir.join("room"), false).unwrap_err().to_string();
        assert!(e.contains(".png"), "{e}");
        // a folder that is not there
        let e = save(&curve(), 0, &dir.join("nope").join("room.png"), false).unwrap_err().to_string();
        assert!(e.contains("Could not save the picture") && e.contains("try again"), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
