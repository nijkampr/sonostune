//! What a phone's maker says about its own microphones: how sensitive each one is and how it hears low and high tones.
//! Android has these numbers (`MicrophoneInfo`), and every one of them may be missing. Shown under the stats for nerds.

use crate::i18n::msg;

/// The tones shown of a curve. A phone can give a hundred points, and nobody reads those.
const TONES: [f64; 10] = [31.0, 63.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
/// More microphones than any phone has.
const MOST: usize = 16;

#[derive(Clone, Debug, PartialEq)]
pub struct PhoneMicFacts {
    /// Android's number for where it sits (1 in the phone, 2 in a part that moves, 3 plugged in or wireless).
    place: i32,
    /// The level in dBFS a 1000 Hz tone at 94 dB gives. Nothing is louder than 0 dBFS, so a number above it is left out: some
    /// phones give +37 for a microphone next to one that says -37, and we don't guess that the sign is wrong.
    sensitivity: Option<f64>,
    quietest: Option<f64>,
    loudest: Option<f64>,
    /// Hz and dB, from low to high.
    curve: Vec<(f64, f64)>,
}

fn number(s: &str) -> Option<f64> {
    s.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// The lines `MicFacts.java` makes, one per microphone. A line that is not one of those is left out.
pub fn read(lines: &str) -> Vec<PhoneMicFacts> {
    lines.lines().filter_map(read_one).take(MOST).collect()
}

fn read_one(line: &str) -> Option<PhoneMicFacts> {
    let parts: Vec<&str> = line.split('|').collect();
    let [place, sensitivity, quietest, loudest, curve] = parts[..] else { return None };
    let mut curve: Vec<(f64, f64)> = curve
        .split(',')
        .filter_map(|p| p.split_once(':'))
        .filter_map(|(hz, db)| Some((number(hz).filter(|hz| *hz > 0.0)?, number(db)?)))
        .collect();
    curve.sort_by(|a, b| a.0.total_cmp(&b.0));
    Some(PhoneMicFacts { place: place.parse().ok()?, sensitivity: number(sensitivity).filter(|v| *v <= 0.0), quietest: number(quietest), loudest: number(loudest), curve })
}

/// The curve at one tone, on a straight line between the two points around it (tones by their ratio, as we hear them).
/// None outside the curve: the phone said nothing about it.
fn at(curve: &[(f64, f64)], hz: f64) -> Option<f64> {
    if let Some(p) = curve.iter().find(|p| p.0 == hz) {
        return Some(p.1);
    }
    let above = curve.iter().position(|p| p.0 > hz)?;
    let (low, high) = (curve.get(above.checked_sub(1)?)?, curve[above]);
    let part = (hz / low.0).ln() / (high.0 / low.0).ln();
    Some(low.1 + (high.1 - low.1) * part)
}

/// One decimal, and never "-0.0".
fn one(v: f64) -> String {
    format!("{:.1}", (v * 10.0).round() / 10.0 + 0.0)
}

impl PhoneMicFacts {
    /// `numbers`: a number was printed for it. Some phones list a microphone "outside" with nothing plugged in and no
    /// numbers, so without numbers it is not said where it sits.
    fn title(&self, count: usize, numbers: bool) -> String {
        let place = match self.place {
            1 | 2 => "phone",
            3 if numbers => "outside",
            _ => "other",
        };
        msg!("nerds-mic-title", number = count, place = place)
    }

    /// What is printed for this microphone, and which explaining lines that makes needed. The one place that decides it: a
    /// line that explains a word is shown when, and only when, a line with that word was printed.
    fn shown(&self) -> Shown {
        let mut lines = Vec::new();
        let level = self.sensitivity.is_some();
        if let Some(v) = self.sensitivity {
            lines.push(msg!("nerds-mic-sensitivity", level = one(v)));
        }
        if let Some(v) = self.quietest {
            lines.push(msg!("nerds-mic-quietest", level = one(v)));
        }
        if let Some(v) = self.loudest {
            lines.push(msg!("nerds-mic-loudest", level = one(v)));
        }
        let points: Vec<String> = TONES.iter().filter_map(|hz| at(&self.curve, *hz).map(|db| msg!("nerds-mic-point", tone = format!("{hz:.0}"), level = one(db)))).collect();
        let curve = !points.is_empty();
        if curve {
            lines.push(msg!("nerds-mic-curve", points = crate::i18n::list_comma(&points)));
        }
        let numbers = !lines.is_empty();
        if !numbers {
            lines.push(msg!("nerds-mic-nothing"));
        }
        Shown { lines, numbers, level, curve }
    }
}

struct Shown {
    lines: Vec<String>,
    /// There was a number to print.
    numbers: bool,
    /// The "dBFS" line was printed.
    level: bool,
    /// The "Curve:" line was printed.
    curve: bool,
}

/// The part of the report about the phone's microphones. None in `mics`: the phone gave nothing at all.
pub fn text(mics: &[PhoneMicFacts]) -> String {
    let mut out = vec![msg!("nerds-mics-title")];
    if mics.is_empty() {
        out.push(format!("  {}", msg!("nerds-mics-none")));
        return out.join("\n");
    }
    out.push(msg!("nerds-mics-note"));
    let (mut level, mut curve) = (false, false);
    for (i, m) in mics.iter().enumerate() {
        let shown = m.shown();
        out.push(m.title(i + 1, shown.numbers));
        level |= shown.level;
        curve |= shown.curve;
        out.extend(shown.lines.into_iter().map(|l| format!("  {l}")));
    }
    // the two words nobody knows, each only when it was printed
    if level {
        out.push(msg!("nerds-mics-legend-level"));
    }
    if curve {
        out.push(msg!("nerds-mics-legend-curve"));
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_microphone_with_every_number_shows_them_all() {
        let t = text(&read("1|-37.0|28.5|120.0|20.0:-6.0,1000.0:0.0,20000.0:4.0"));
        assert!(t.contains("Microphone 1, in the phone"), "{t}");
        assert!(t.contains("-37.0 dBFS") && t.contains("28.5 dB") && t.contains("120.0 dB"), "{t}");
        assert!(t.contains("1000 Hz 0.0 dB") && !t.contains("-0.0"), "{t}");
        assert_eq!((one(-0.04), one(-0.05), one(0.0)), ("0.0".to_string(), "-0.1".to_string(), "0.0".to_string()));
        // which number is which: the quietest is not the loudest
        assert!(t.find("28.5").unwrap() < t.find("120.0").unwrap(), "{t}");
    }

    #[test]
    fn a_number_the_phone_does_not_know_has_no_line_of_its_own() {
        let t = text(&read("1|-|-|118.0|"));
        assert!(t.contains("118.0 dB") && !t.contains("dBFS") && !t.contains("Curve"), "{t}");
        let t = text(&read("3|-36.0|-|-|"));
        assert!(t.contains("Microphone 1, plugged in or wireless"), "{t}");
        // listed as outside the phone with no numbers at all: some phones do that with nothing plugged in
        let t = text(&read("3|-|-|-|"));
        assert!(t.contains("Microphone 1\n") && !t.contains("plugged in") && t.contains("no numbers for this microphone"), "{t}");
    }

    #[test]
    fn a_sensitivity_above_the_loudest_level_there_is_cannot_be_right_and_is_left_out() {
        let t = text(&read("1|37.0|28.5|-|\n2|-37.0|-|-|"));
        assert!(!t.contains(" 37.0") && t.contains("28.5 dB") && t.contains("-37.0 dBFS"), "{t}");
        // on its own it leaves nothing to show, and no word to explain
        let t = text(&read("1|0.1|-|-|"));
        assert!(t.contains("no numbers for this microphone") && !t.contains("dBFS"), "{t}");
        assert!(text(&read("1|0.0|-|-|")).contains("0.0 dBFS"));
    }

    #[test]
    fn the_unit_and_the_curve_are_explained_once_and_only_when_they_are_there() {
        let (level, curve) = ("0 is the loudest a recording can hold", "it hears that tone louder");
        let t = text(&read("1|-37.0|-|-|1000.0:0.0\n1|-36.0|-|-|1000.0:0.0"));
        assert_eq!((t.matches(level).count(), t.matches(curve).count()), (1, 1), "{t}");
        let t = text(&read("1|-37.0|-|-|"));
        assert!(t.contains(level) && !t.contains(curve), "{t}");
        let t = text(&read("1|-|-|-|1000.0:0.0"));
        assert!(!t.contains(level) && t.contains(curve), "{t}");
        // points that cover none of the ten tones print no Curve line, so nothing explains it
        let t = text(&read("1|-37.0|-|-|1500.0:2.0"));
        assert!(!t.contains("Curve:") && !t.contains(curve) && t.contains(level), "{t}");
        let t = text(&read("1|-|-|-|1500.0:2.0"));
        assert!(!t.contains("Curve:") && !t.contains(curve) && !t.contains(level) && t.contains("no numbers for this microphone"), "{t}");
        // one microphone with a curve, another whose points print nothing: still explained once
        let t = text(&read("1|-|-|-|1000.0:0.0\n1|-|-|-|1500.0:2.0"));
        assert_eq!(t.matches(curve).count(), 1, "{t}");
    }

    #[test]
    fn a_phone_that_says_nothing_says_so() {
        let t = text(&read(""));
        assert!(t.contains("does not tell apps") && !t.contains("Microphone 1"), "{t}");
    }

    #[test]
    fn a_tone_between_two_points_lies_between_them_and_one_outside_is_not_made_up() {
        let curve = [(100.0, 0.0), (400.0, 6.0)];
        assert!((at(&curve, 200.0).unwrap() - 3.0).abs() < 1e-9, "an octave up of two is halfway");
        assert_eq!(at(&curve, 100.0), Some(0.0));
        assert_eq!(at(&curve, 400.0), Some(6.0));
        assert_eq!((at(&curve, 63.0), at(&curve, 500.0)), (None, None));
        let t = text(&read("1|-|-|-|400.0:6.0,100.0:0.0"));
        assert!(t.contains("125 Hz") && t.contains("250 Hz") && !t.contains("63 Hz") && !t.contains("500 Hz"), "in any order: {t}");
    }

    #[test]
    fn lines_that_are_not_ours_and_numbers_that_are_none_are_left_out() {
        assert!(read("hello\n1|2\nx|1|2|3|\n1|1|2|3|4|5").is_empty());
        let t = text(&read("1|NaN|inf|-|0.0:1.0,-5.0:1.0,a:b,1000.0:NaN"));
        assert!(t.contains("no numbers for this microphone"), "{t}");
        assert_eq!(read(&"1|-|-|-|\n".repeat(40)).len(), MOST);
        // a point at 0 Hz has no place on a scale of ratios
        let t = text(&read("1|-|-|-|0.0:1.0,100.0:2.0,200.0:3.0"));
        assert!(t.contains("125 Hz") && !t.contains("63 Hz") && !t.contains("NaN") && !t.contains("inf"), "{t}");
    }

    #[test]
    fn several_microphones_are_numbered() {
        let t = text(&read("1|-37.0|-|-|\n2|-36.0|-|-|\n0|-35.0|-|-|"));
        assert!(t.contains("Microphone 1, in the phone") && t.contains("Microphone 2, in the phone") && t.contains("Microphone 3\n"), "{t}");
    }
}
