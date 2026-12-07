//! The room-correction curve, drawn by hand: log frequency, ±9 dB, the
//! measured shape as a line, a square per band (accent = a real change,
//! hollow = within the noise), 95 % whiskers, older runs as faint ghosts.

use eframe::egui::{self, pos2, vec2, Align2, FontId, Pos2, Rect, Sense, Stroke, StrokeKind};

use super::theme::{ACCENT, ACCENT_DEEP, DIM, LINE, MUTED, PAPER};
use crate::domain::compare::{BandDiff, Comparison};
use crate::domain::measurement::Curve;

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
    for (hz, s) in [(50.0, "50"), (100.0, "100"), (200.0, "200"), (500.0, "500"), (1e3, "1K"), (2e3, "2K"), (5e3, "5K"), (1e4, "10K")] {
        let x = ax.x(hz);
        painter.vline(x, a.y_range(), Stroke::new(1.0, LINE));
        painter.text(pos2(x, a.bottom() + 5.0), Align2::CENTER_TOP, s, small.clone(), MUTED);
    }
    painter.text(pos2(a.right(), a.bottom() + 5.0), Align2::RIGHT_TOP, "HZ", small.clone(), MUTED);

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
            let txt = format!(
                "{}  {:+.1} DB  ±{:.1}{}",
                hz_label(b.hz),
                cur.shape(b),
                b.ci_db,
                if b.snr_db < 6.0 { "  · BURIED IN ROOM NOISE" } else if real { "" } else { "  · WITHIN NOISE" }
            );
            painter.text(pos2(a.right(), r.top()), Align2::RIGHT_TOP, txt, label, if real { ACCENT } else { PAPER });
        }
        None => {
            painter.text(pos2(a.left(), r.top()), Align2::LEFT_TOP, "TRUEPLAY ON − OFF", label.clone(), MUTED);
            let noise = painter.text(pos2(a.right(), r.top()), Align2::RIGHT_TOP, "□ NOISE", label.clone(), MUTED);
            let real = painter.text(pos2(noise.left() - 14.0, r.top()), Align2::RIGHT_TOP, "REAL", label.clone(), MUTED);
            painter.text(pos2(real.left() - 6.0, r.top()), Align2::RIGHT_TOP, "■", label, ACCENT);
        }
    }
    resp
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
    for (hz, s) in [(50.0, "50"), (100.0, "100"), (200.0, "200"), (500.0, "500"), (1e3, "1K"), (2e3, "2K"), (5e3, "5K"), (1e4, "10K")] {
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
    painter.text(pos2(a.left(), r.top()), Align2::LEFT_TOP, "OLDER (GREY) AND NEWEST", label.clone(), MUTED);
    let real = painter.text(pos2(a.right(), r.top()), Align2::RIGHT_TOP, "MARKED AS DIFFERENT", label.clone(), MUTED);
    painter.text(pos2(real.left() - 6.0, r.top()), Align2::RIGHT_TOP, "■", label, ACCENT);
    resp
}

pub fn hz_label(hz: f64) -> String {
    if hz >= 1000.0 {
        format!("{:.1} KHZ", hz / 1000.0)
    } else {
        format!("{hz:.0} HZ")
    }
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

/// `07 DEC 09:40` in local time. `offset_s` comes from the OS once at startup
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
    const MON: [&str; 12] = ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"];
    format!("{d:02} {} {:02}:{:02}", MON[(m - 1) as usize], secs / 3600, secs % 3600 / 60)
}

/// The local UTC offset in seconds, from `date +%z` (e.g. +0100). 0 if that fails.
pub fn local_offset() -> i64 {
    std::process::Command::new("date")
        .arg("+%z")
        .output()
        .ok()
        .and_then(|o| parse_offset(String::from_utf8_lossy(&o.stdout).trim()))
        .unwrap_or(0)
}

fn parse_offset(s: &str) -> Option<i64> {
    let (sign, rest) = match s.as_bytes().first()? {
        b'+' => (1, &s[1..]),
        b'-' => (-1, &s[1..]),
        _ => return None,
    };
    if rest.len() != 4 {
        return None;
    }
    let h: i64 = rest[..2].parse().ok()?;
    let m: i64 = rest[2..].parse().ok()?;
    Some(sign * (h * 3600 + m * 60))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_come_out_right() {
        assert_eq!(when_label(0, 0), "01 JAN 00:00");
        // 2026-12-07 08:40:00 UTC, shown at UTC+1
        assert_eq!(when_label(1_796_632_800, 3600), "07 DEC 09:40");
        // leap day
        assert_eq!(when_label(1_709_164_800, 0), "29 FEB 00:00");
    }

    #[test]
    fn offsets_parse() {
        assert_eq!(parse_offset("+0100"), Some(3600));
        assert_eq!(parse_offset("-0530"), Some(-(5 * 3600 + 30 * 60)));
        assert_eq!(parse_offset("CET"), None);
        assert_eq!(parse_offset(""), None);
    }

    #[test]
    fn hz_labels() {
        assert_eq!(hz_label(99.2), "99 HZ");
        assert_eq!(hz_label(6349.6), "6.3 KHZ");
    }
}
