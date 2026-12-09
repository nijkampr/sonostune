//! The room-correction curve, drawn by hand: log frequency, ±9 dB, the
//! measured shape as a line, a square per band (accent = a real change,
//! hollow = within the noise), 95 % whiskers, older runs as faint ghosts.

use eframe::egui::{self, pos2, vec2, Align2, FontId, Pos2, Rect, Sense, Stroke, StrokeKind};

use super::theme::{ACCENT, ACCENT_DEEP, DIM, LINE, MUTED, PAPER};
use crate::domain::compare::{BandDiff, Comparison};
use crate::domain::measurement::Curve;
use crate::i18n::msg;

const RANGE_DB: f64 = 9.0;
const F_LO: f64 = 40.0;
const F_HI: f64 = 20_000.0;

struct Axes {
    area: Rect,
}

impl Axes {
    fn x(&self, hz: f64) -> f32 {
        let t = (hz.log10() - F_LO.log10()) / (F_HI.log10() - F_LO.log10());
        self.area.left() + t as f32 * self.area.width()
    }
    fn y(&self, db: f64) -> f32 {
        self.area.center().y - (db.clamp(-RANGE_DB, RANGE_DB) / RANGE_DB) as f32 * self.area.height() / 2.0
    }
}

pub fn curve(ui: &mut egui::Ui, cur: &Curve, ghosts: &[&Curve], height: f32) -> egui::Response {
    let (resp, painter) = ui.allocate_painter(vec2(ui.available_width(), height), Sense::hover());
    let r = resp.rect;
    let ax = Axes { area: Rect::from_min_max(pos2(r.left() + 28.0, r.top() + 18.0), pos2(r.right() - 4.0, r.bottom() - 18.0)) };
    let a = ax.area;
    let small = FontId::monospace(9.5);

    // grid: hairlines every 3 dB, 0 dB a step brighter
    for db in [-6.0, -3.0, 3.0, 6.0] {
        painter.hline(a.x_range(), ax.y(db), Stroke::new(1.0, LINE));
    }
    painter.hline(a.x_range(), ax.y(0.0), Stroke::new(1.0, DIM));
    for (db, s) in [(6.0, "+6"), (0.0, "0"), (-6.0, "-6")] {
        painter.text(pos2(a.left() - 6.0, ax.y(db)), Align2::RIGHT_CENTER, s, small.clone(), MUTED);
    }
    for (hz, s) in ticks() {
        let x = ax.x(hz);
        painter.vline(x, a.y_range(), Stroke::new(1.0, LINE));
        painter.text(pos2(x, a.bottom() + 5.0), Align2::CENTER_TOP, s, small.clone(), MUTED);
    }
    painter.text(pos2(a.right(), a.bottom() + 5.0), Align2::RIGHT_TOP, msg!("window-plot-axis-hz").to_uppercase(), small.clone(), MUTED);

    // older runs
    for g in ghosts {
        let pts: Vec<Pos2> = g.bands.iter().map(|b| pos2(ax.x(b.hz), ax.y(g.shape(b)))).collect();
        painter.line(pts, Stroke::new(1.0, DIM));
    }

    // this run: whiskers, line, markers
    for b in &cur.bands {
        let (s, x) = (cur.shape(b), ax.x(b.hz));
        painter.line_segment([pos2(x, ax.y(s - b.ci_db)), pos2(x, ax.y(s + b.ci_db))], Stroke::new(1.0, DIM));
    }
    let pts: Vec<Pos2> = cur.bands.iter().map(|b| pos2(ax.x(b.hz), ax.y(cur.shape(b)))).collect();
    painter.line(pts, Stroke::new(1.5, PAPER));
    for b in &cur.bands {
        let p = pos2(ax.x(b.hz), ax.y(cur.shape(b)));
        if b.significant(cur.offset_db) {
            painter.rect_filled(Rect::from_center_size(p, vec2(5.0, 5.0)), 0, ACCENT);
        } else {
            painter.rect_filled(Rect::from_center_size(p, vec2(5.0, 5.0)), 0, egui::Color32::from_rgb(0x0A, 0x0B, 0x0D));
            painter.rect_stroke(Rect::from_center_size(p, vec2(4.0, 4.0)), 0, Stroke::new(1.0, MUTED), StrokeKind::Middle);
        }
    }

    // readout: the band under the pointer, or the legend when there isn't one
    let hovered = resp.hover_pos().filter(|p| a.x_range().contains(p.x)).and_then(|p| {
        cur.bands.iter().min_by(|m, n| (ax.x(m.hz) - p.x).abs().total_cmp(&(ax.x(n.hz) - p.x).abs()))
    });
    let label = FontId::monospace(10.5);
    match hovered {
        Some(b) => {
            let x = ax.x(b.hz);
            painter.vline(x, a.y_range(), Stroke::new(1.0, ACCENT_DEEP));
            let real = b.significant(cur.offset_db);
            let txt = readout(b.hz, cur.shape(b), b.ci_db, band_note(b.snr_db, real));
            painter.text(pos2(a.right(), r.top()), Align2::RIGHT_TOP, txt, label, if real { ACCENT } else { PAPER });
        }
        None => {
            painter.text(pos2(a.left(), r.top()), Align2::LEFT_TOP, legend(cur).to_uppercase(), label.clone(), MUTED);
            let noise = painter.text(pos2(a.right(), r.top()), Align2::RIGHT_TOP, msg!("window-plot-noise").to_uppercase(), label.clone(), MUTED);
            let real = painter.text(pos2(noise.left() - 14.0, r.top()), Align2::RIGHT_TOP, msg!("window-plot-real").to_uppercase(), label.clone(), MUTED);
            painter.text(pos2(real.left() - 6.0, r.top()), Align2::RIGHT_TOP, "■", label, ACCENT);
        }
    }
    resp
}

/// What the chart shows the difference of: Trueplay on against off, or the second value of a setting against the first.
fn legend(c: &Curve) -> String {
    crate::ui::picture::legend(c)
}

/// Two measurements of the same room on one chart: the older one faint, the
/// newer one bright, with a filled square on the bands that really differ
/// (more than the wobble of both). Both are centred on the older one's
/// average, so only the shape is compared.
pub fn compare(ui: &mut egui::Ui, cmp: &Comparison, height: f32) -> egui::Response {
    let (resp, painter) = ui.allocate_painter(vec2(ui.available_width(), height), Sense::hover());
    let r = resp.rect;
    let ax = Axes { area: Rect::from_min_max(pos2(r.left() + 28.0, r.top() + 18.0), pos2(r.right() - 4.0, r.bottom() - 18.0)) };
    let a = ax.area;
    let small = FontId::monospace(9.5);
    for db in [-6.0, -3.0, 3.0, 6.0] {
        painter.hline(a.x_range(), ax.y(db), Stroke::new(1.0, LINE));
    }
    painter.hline(a.x_range(), ax.y(0.0), Stroke::new(1.0, DIM));
    for (hz, s) in ticks() {
        let x = ax.x(hz);
        painter.vline(x, a.y_range(), Stroke::new(1.0, LINE));
        painter.text(pos2(x, a.bottom() + 5.0), Align2::CENTER_TOP, s, small.clone(), MUTED);
    }
    let mid = cmp.bands.iter().map(|b| b.before_db).sum::<f64>() / cmp.bands.len().max(1) as f64;
    let line = |f: &dyn Fn(&BandDiff) -> f64| -> Vec<Pos2> { cmp.bands.iter().map(|b| pos2(ax.x(b.hz), ax.y(f(b) - mid))).collect() };
    painter.line(line(&|b| b.before_db), Stroke::new(1.0, MUTED));
    painter.line(line(&|b| b.after_db), Stroke::new(1.5, PAPER));
    for b in cmp.bands.iter().filter(|b| b.counts) {
        painter.rect_filled(Rect::from_center_size(pos2(ax.x(b.hz), ax.y(b.after_db - mid)), vec2(5.0, 5.0)), 0, ACCENT);
    }
    let label = FontId::monospace(10.5);
    painter.text(pos2(a.left(), r.top()), Align2::LEFT_TOP, msg!("window-plot-compare-title").to_uppercase(), label.clone(), MUTED);
    let real = painter.text(pos2(a.right(), r.top()), Align2::RIGHT_TOP, msg!("window-plot-compare-marked").to_uppercase(), label.clone(), MUTED);
    painter.text(pos2(real.left() - 6.0, r.top()), Align2::RIGHT_TOP, "■", label, ACCENT);
    resp
}

/// The colours of the lines on a chart with several: told apart by the legend under the chart too, never by colour alone.
const LINE_COLOURS: [egui::Color32; 6] = [
    ACCENT,
    egui::Color32::from_rgb(0xFF, 0xB4, 0x4D),
    egui::Color32::from_rgb(0x7B, 0xE0, 0x8B),
    egui::Color32::from_rgb(0xFF, 0x7B, 0xA8),
    egui::Color32::from_rgb(0xB9, 0x9B, 0xFF),
    PAPER,
];

/// One line of a chart with several: its name, the level in each band, and whether it is drawn thick (the one to look at).
pub struct Line<'a> {
    pub name: String,
    pub db: &'a [f64],
    pub bold: bool,
}

/// The most the chart shows either side of the middle: whole steps of 3 dB, at least 3 and at most 15.
pub fn range_for(lines: &[Line]) -> f64 {
    let top = lines.iter().flat_map(|l| l.db.iter()).filter(|d| d.is_finite()).fold(0.0_f64, |m, d| m.max(d.abs()));
    ((top / 3.0).ceil() * 3.0).clamp(3.0, 15.0)
}

/// The frequencies marked along the bottom of a chart from `lo` to `hi` Hz: round numbers inside it, at most 6, so the
/// words never run into each other.
pub fn ticks_between(lo: f64, hi: f64) -> Vec<f64> {
    const ROUND: [f64; 17] = [20.0, 31.5, 40.0, 50.0, 63.0, 80.0, 100.0, 125.0, 160.0, 200.0, 250.0, 400.0, 500.0, 1000.0, 2000.0, 5000.0, 10000.0];
    let inside: Vec<f64> = ROUND.iter().copied().filter(|h| *h >= lo && *h <= hi).collect();
    let step = inside.len().div_ceil(6).max(1);
    inside.into_iter().step_by(step).collect()
}

/// Several lines on one chart (the seats side by side, the sub at each level): log frequency across, dB up, the lines
/// in their own colours with a legend under the chart. Every line is on the same scale as `hz`.
pub fn lines(ui: &mut egui::Ui, hz: &[f64], lines: &[Line], height: f32) -> egui::Response {
    let (resp, painter) = ui.allocate_painter(vec2(ui.available_width(), height), Sense::hover());
    let r = resp.rect;
    let a = Rect::from_min_max(pos2(r.left() + 28.0, r.top() + 6.0), pos2(r.right() - 6.0, r.bottom() - 18.0));
    let (lo, hi) = (hz.iter().copied().fold(f64::MAX, f64::min), hz.iter().copied().fold(0.0_f64, f64::max));
    // a single band has no width: give it some, so the chart still has a place to draw
    let (lo, hi) = if hi > lo { (lo, hi) } else { (lo / 1.2, lo * 1.2) };
    let range = range_for(lines);
    let x = |h: f64| a.left() + ((h.log10() - lo.log10()) / (hi.log10() - lo.log10())) as f32 * a.width();
    let y = |db: f64| a.center().y - (db.clamp(-range, range) / range) as f32 * a.height() / 2.0;
    let small = FontId::monospace(9.5);
    for k in [-2.0, -1.0, 1.0, 2.0] {
        painter.hline(a.x_range(), y(k * range / 3.0), Stroke::new(1.0, LINE));
    }
    painter.hline(a.x_range(), y(0.0), Stroke::new(1.0, DIM));
    painter.text(pos2(a.left() - 4.0, y(range)), Align2::RIGHT_TOP, format!("+{range:.0}"), small.clone(), MUTED);
    painter.text(pos2(a.left() - 4.0, y(-range)), Align2::RIGHT_BOTTOM, format!("-{range:.0}"), small.clone(), MUTED);
    for h in ticks_between(lo, hi) {
        painter.vline(x(h), a.y_range(), Stroke::new(1.0, LINE));
        painter.text(pos2(x(h), a.bottom() + 5.0), Align2::CENTER_TOP, format!("{h:.0}"), small.clone(), MUTED);
    }
    for (i, l) in lines.iter().enumerate() {
        let points: Vec<Pos2> = hz.iter().zip(l.db).map(|(h, d)| pos2(x(*h), y(*d))).collect();
        painter.line(points, Stroke::new(if l.bold { 2.5 } else { 1.5 }, LINE_COLOURS[i % LINE_COLOURS.len()]));
    }
    resp
}

/// The legend under a chart of `lines`: a square in each line's colour, then its name.
pub fn legend_for(ui: &mut egui::Ui, lines: &[Line]) {
    ui.horizontal_wrapped(|ui| {
        for (i, l) in lines.iter().enumerate() {
            ui.label(egui::RichText::new("■").color(LINE_COLOURS[i % LINE_COLOURS.len()]));
            ui.label(super::theme::mono(&l.name));
        }
    });
}

/// A frequency with its unit: `99 Hz`, `6.3 kHz`.
pub fn hz_label(hz: f64) -> String {
    if hz >= 1000.0 {
        msg!("window-khz", khz = format!("{:.1}", hz / 1000.0))
    } else {
        msg!("window-hz", hz = format!("{hz:.0}"))
    }
}

/// The frequencies marked along the bottom, and what is written at each. The chart shows them in capitals.
fn ticks() -> Vec<(f64, String)> {
    let plain = |hz: f64| (hz, format!("{hz:.0}"));
    let thousands = |n: i64| ((n * 1000) as f64, msg!("window-plot-tick-k", number = n).to_uppercase());
    vec![plain(50.0), plain(100.0), plain(200.0), plain(500.0), thousands(1), thousands(2), thousands(5), thousands(10)]
}

/// Which note goes with a band under the pointer: it is a key for the message, not a word.
fn band_note(snr_db: f64, real: bool) -> &'static str {
    if snr_db < 6.0 {
        "buried"
    } else if real {
        "real"
    } else {
        "noise"
    }
}

/// What shows when the pointer is on a band, in capitals.
fn readout(hz: f64, db: f64, range: f64, note: &str) -> String {
    msg!("window-plot-readout", hz = hz_label(hz), db = format!("{db:+.1}"), range = format!("{range:.1}"), note = note).to_uppercase()
}

/// (frequency, dB) of one band.
pub type Point = (f64, f64);

/// The two numbers a person wants: the deepest real cut and the biggest real lift.
pub fn extremes(c: &Curve) -> (Option<Point>, Option<Point>) {
    let real: Vec<Point> = c.bands.iter().filter(|b| b.significant(c.offset_db)).map(|b| (b.hz, c.shape(b))).collect();
    let cut = real.iter().copied().filter(|x| x.1 < 0.0).min_by(|a, b| a.1.total_cmp(&b.1));
    let lift = real.iter().copied().filter(|x| x.1 > 0.0).max_by(|a, b| a.1.total_cmp(&b.1));
    (cut, lift)
}

/// `07 Dec 09:40` in local time. `offset_s` comes from the OS once at startup
/// (no timezone crate for one label).
pub fn when_label(unix: u64, offset_s: i64) -> String {
    let t = unix as i64 + offset_s;
    let (days, secs) = (t.div_euclid(86_400), t.rem_euclid(86_400));
    // days since 1970-01-01 -> civil date (Howard Hinnant's algorithm)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    const MONTHS: [&str; 12] = ["m1", "m2", "m3", "m4", "m5", "m6", "m7", "m8", "m9", "m10", "m11", "m12"];
    let month = msg!("window-month", month = MONTHS[(m - 1) as usize]);
    msg!("window-when", day = format!("{d:02}"), month = month, time = format!("{:02}:{:02}", secs / 3600, secs % 3600 / 60))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::tests::in_language;

    #[test]
    fn dates_come_out_right() {
        assert_eq!(when_label(0, 0), "01 Jan 00:00");
        // 2026-12-07 08:40:00 UTC, shown at UTC+1
        assert_eq!(when_label(1_796_632_800, 3600), "07 Dec 09:40");
        // leap day
        assert_eq!(when_label(1_709_164_800, 0), "29 Feb 00:00");
        // every month has a name (the middle of each month of 2026)
        for (i, day) in [15, 46, 74, 105, 135, 166, 196, 227, 258, 288, 319, 349].iter().enumerate() {
            let said = when_label(1_767_225_600 + day * 86_400, 0);
            assert!(!said.contains('?'), "month {}: {said}", i + 1);
        }
    }

    #[test]
    fn the_chart_range_grows_in_whole_steps_and_stops_at_fifteen() {
        let line = |db: &'static [f64]| Line { name: String::new(), db, bold: false };
        assert_eq!(range_for(&[]), 3.0, "an empty chart still has a scale");
        assert_eq!(range_for(&[line(&[0.4, -1.0])]), 3.0);
        assert_eq!(range_for(&[line(&[0.0, 3.1])]), 6.0);
        assert_eq!(range_for(&[line(&[1.0]), line(&[-7.0])]), 9.0, "the biggest of any line, either way up");
        assert_eq!(range_for(&[line(&[40.0])]), 15.0);
        assert_eq!(range_for(&[line(&[f64::NAN, 2.0])]), 3.0, "a number that is not one is left out");
    }

    #[test]
    fn the_ticks_stay_inside_the_chart_and_never_crowd() {
        assert_eq!(ticks_between(50.0, 150.0), vec![50.0, 63.0, 80.0, 100.0, 125.0]);
        assert!(ticks_between(40.0, 20_000.0).len() <= 6);
        assert!(ticks_between(40.0, 20_000.0).windows(2).all(|w| w[0] < w[1]));
        assert!(ticks_between(60.0, 62.0).is_empty(), "nothing round inside: no ticks, no crash");
    }

    #[test]
    fn hz_labels() {
        assert_eq!(hz_label(99.2), "99 Hz");
        assert_eq!(hz_label(6349.6), "6.3 kHz");
    }

    #[test]
    fn the_charts_words_come_out_in_the_chosen_language() {
        // English, as it was drawn before: capitals, in the same places
        assert_eq!(readout(120.0, -3.24, 0.84, band_note(12.0, true)), "120 HZ  -3.2 DB  ±0.8");
        assert_eq!(readout(6349.6, 1.0, 2.0, band_note(12.0, false)), "6.3 KHZ  +1.0 DB  ±2.0  · WITHIN NOISE");
        assert_eq!(readout(50.0, 0.5, 4.0, band_note(3.0, true)), "50 HZ  +0.5 DB  ±4.0  · BURIED IN ROOM NOISE");
        assert_eq!(ticks().iter().map(|t| t.1.clone()).collect::<Vec<_>>(), ["50", "100", "200", "500", "1K", "2K", "5K", "10K"]);
        in_language("xx", || {
            assert_eq!(hz_label(99.2), "xx: 99 Hz");
            assert_eq!(readout(120.0, -3.24, 0.84, "real"), "XX: XX: 120 HZ  -3.2 DB  ±0.8");
            assert_eq!(readout(120.0, -3.24, 0.84, "noise"), "XX: XX: 120 HZ  -3.2 DB  ±0.8  · WITHIN NOISE");
            assert_eq!(ticks().last().unwrap().1, "XX: 10K");
            assert_eq!(when_label(1_796_632_800, 3600), "xx: 07 xx: Dec 09:40");
            assert_eq!(msg!("window-plot-compare-marked"), "xx: marked as different");
        });
    }
}
