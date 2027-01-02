//! Our own room tuning: filters per channel that a person writes down (or a program makes), the maths that turns them into
//! the coefficients a speaker takes, and the rules a tuning must keep before anything is sent. Pure: no network, no disk.
//!
//! A tuning is a name and, for each channel, up to 16 filters (a type, a frequency in Hz, a gain in dB and a Q). The
//! speaker takes each filter as a biquad: five numbers at 44100 Hz. How they are sent is in `tuning_wire`.
//!
//! The file a person writes is plain text, one filter per line:
//!
//! ~~~text
//! # a comment
//! name Evening
//! L peak 125 -1.5 1.4
//! R lowshelf 80 -2 0.7
//! SUB peak 56 -4 1
//! ~~~
//!
//! The channel is a name from `CHANNELS`. The type is `peak`, `lowshelf` or `highshelf`. Nothing else is allowed and
//! every mistake names its line.

use std::collections::BTreeMap;

use super::now::clean_text;
use crate::i18n::msg;
use crate::R;

/// The speakers work at this rate.
pub const RATE: f64 = 44100.0;
/// A channel takes this many filters at most, and always gets exactly this many (the rest are neutral).
pub const MAX_FILTERS: usize = 16;
/// A message to one speaker can be this big at most.
pub const MAX_MESSAGE: usize = 8192;
/// The most a tuning may lift the sound, at any frequency, in dB. For now a tuning only cuts: a little room for rounding.
pub const MAX_BOOST_DB: f64 = 0.01;
/// A tuning file is read up to this size.
pub const MAX_FILE: usize = 64 * 1024;
/// The longest name of a tuning, in characters.
pub const MAX_NAME: usize = 60;
/// A calibration ID can be this long at most.
pub const MAX_ID: usize = 128;
/// The firmware generation the Sonos app writes into the ID. The speaker was never seen to check it.
const ID_VERSION: &str = "6.2.7.0";

/// The channels a speaker can have, by the number the speaker uses and the name used in the file.
pub const CHANNELS: [(u32, &str); 15] = [
    (1, "L"),
    (2, "R"),
    (3, "C"),
    (4, "SUB"),
    (5, "LS"),
    (6, "RS"),
    (7, "LRS"),
    (8, "RRS"),
    (9, "LTM"),
    (10, "RTM"),
    (11, "LW"),
    (12, "RW"),
    (13, "MONO"),
    (14, "LTR"),
    (15, "RTR"),
];

pub fn channel_name(number: u32) -> Option<&'static str> {
    CHANNELS.iter().find(|(n, _)| *n == number).map(|(_, name)| *name)
}

pub fn channel_number(name: &str) -> Option<u32> {
    CHANNELS.iter().find(|(_, n)| n.eq_ignore_ascii_case(name)).map(|(n, _)| *n)
}

/// The name of a channel for a message: the file's name, or its number when the speaker has a channel we have no name for.
pub fn channel_text(number: u32) -> String {
    channel_name(number).map_or_else(|| number.to_string(), str::to_string)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Peak,
    LowShelf,
    HighShelf,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Peak, Kind::LowShelf, Kind::HighShelf];

    /// The word in the file. Fixed, never translated.
    pub fn word(self) -> &'static str {
        match self {
            Kind::Peak => "peak",
            Kind::LowShelf => "lowshelf",
            Kind::HighShelf => "highshelf",
        }
    }

    pub fn parse(word: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.word().eq_ignore_ascii_case(word))
    }
}

/// One filter as a person gives it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Filter {
    pub kind: Kind,
    pub hz: f64,
    pub db: f64,
    pub q: f64,
}

/// What a filter may be: wide enough for any room, narrow enough that nothing rings or blows up.
pub const HZ_RANGE: (f64, f64) = (10.0, 20_000.0);
pub const DB_RANGE: (f64, f64) = (-30.0, 30.0);
pub const Q_RANGE: (f64, f64) = (0.1, 20.0);

/// The five numbers of a biquad, as the speaker takes them (a0 is 1 and not sent). Single precision, like the message.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Biquad {
    pub b0: f32,
    pub b1: f32,
    pub b2: f32,
    pub a1: f32,
    pub a2: f32,
}

/// Lets a signal through unchanged: how an unused slot is filled.
pub const NEUTRAL: Biquad = Biquad { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0 };

impl Biquad {
    pub fn numbers(&self) -> [f32; 5] {
        [self.b0, self.b1, self.b2, self.a1, self.a2]
    }

    /// Stable: both poles inside the unit circle, judged on the numbers as sent.
    pub fn stable(&self) -> bool {
        let (a1, a2) = (f64::from(self.a1), f64::from(self.a2));
        self.numbers().iter().all(|x| x.is_finite()) && a2.abs() < 1.0 && a1.abs() < 1.0 + a2
    }

    /// How much this filter lifts or cuts at `hz`, in dB (the numbers as sent, in double precision).
    fn response(&self, hz: f64) -> num::Complex {
        let w = -2.0 * std::f64::consts::PI * hz / RATE;
        let z1 = num::Complex::new(w.cos(), w.sin());
        let z2 = z1.times(z1);
        let top = num::Complex::new(f64::from(self.b0), 0.0).plus(z1.scale(f64::from(self.b1))).plus(z2.scale(f64::from(self.b2)));
        let bottom = num::Complex::new(1.0, 0.0).plus(z1.scale(f64::from(self.a1))).plus(z2.scale(f64::from(self.a2)));
        top.over(bottom)
    }
}

/// Just enough complex arithmetic for a frequency response.
mod num {
    #[derive(Clone, Copy)]
    pub struct Complex {
        pub re: f64,
        pub im: f64,
    }
    impl Complex {
        pub fn new(re: f64, im: f64) -> Complex {
            Complex { re, im }
        }
        pub fn plus(self, o: Complex) -> Complex {
            Complex::new(self.re + o.re, self.im + o.im)
        }
        pub fn times(self, o: Complex) -> Complex {
            Complex::new(self.re * o.re - self.im * o.im, self.re * o.im + self.im * o.re)
        }
        pub fn scale(self, k: f64) -> Complex {
            Complex::new(self.re * k, self.im * k)
        }
        pub fn over(self, o: Complex) -> Complex {
            let d = o.re * o.re + o.im * o.im;
            Complex::new((self.re * o.re + self.im * o.im) / d, (self.im * o.re - self.re * o.im) / d)
        }
        pub fn magnitude(self) -> f64 {
            self.re.hypot(self.im)
        }
    }
}

impl Filter {
    /// The biquad for this filter (the well-known audio EQ cookbook forms), worked out in double precision and rounded once
    /// to the single precision that is sent.
    pub fn biquad(&self) -> Biquad {
        let a = 10f64.powf(self.db / 40.0);
        let w = 2.0 * std::f64::consts::PI * self.hz / RATE;
        let (sin, cos) = w.sin_cos();
        let alpha = sin / (2.0 * self.q);
        let root = 2.0 * a.sqrt() * alpha;
        let (b0, b1, b2, a0, a1, a2) = match self.kind {
            Kind::Peak => (1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a, 1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a),
            Kind::LowShelf => (
                a * ((a + 1.0) - (a - 1.0) * cos + root),
                2.0 * a * ((a - 1.0) - (a + 1.0) * cos),
                a * ((a + 1.0) - (a - 1.0) * cos - root),
                (a + 1.0) + (a - 1.0) * cos + root,
                -2.0 * ((a - 1.0) + (a + 1.0) * cos),
                (a + 1.0) + (a - 1.0) * cos - root,
            ),
            Kind::HighShelf => (
                a * ((a + 1.0) + (a - 1.0) * cos + root),
                -2.0 * a * ((a - 1.0) + (a + 1.0) * cos),
                a * ((a + 1.0) + (a - 1.0) * cos - root),
                (a + 1.0) - (a - 1.0) * cos + root,
                2.0 * ((a - 1.0) - (a + 1.0) * cos),
                (a + 1.0) - (a - 1.0) * cos - root,
            ),
        };
        Biquad { b0: (b0 / a0) as f32, b1: (b1 / a0) as f32, b2: (b2 / a0) as f32, a1: (a1 / a0) as f32, a2: (a2 / a0) as f32 }
    }
}

/// The biquads of a channel as they are sent: its filters, then neutral ones up to 16.
pub fn biquads(filters: &[Filter]) -> Vec<Biquad> {
    let mut all: Vec<Biquad> = filters.iter().map(Filter::biquad).collect();
    all.resize(MAX_FILTERS.max(all.len()), NEUTRAL);
    all
}

/// The frequencies the boost check looks at: 601 points from 20 Hz to 20 kHz, evenly spaced on a log scale.
fn grid() -> impl Iterator<Item = f64> {
    (0..=600).map(|k| 20.0 * 1000f64.powf(f64::from(k) / 600.0))
}

/// The loudest point of the channel's combined response, in dB (0 for a channel with no filters), from the numbers as sent.
pub fn loudest_db(filters: &[Filter]) -> f64 {
    let all: Vec<Biquad> = filters.iter().map(Filter::biquad).collect();
    if all.is_empty() {
        return 0.0;
    }
    grid().map(|hz| 20.0 * all.iter().fold(num::Complex::new(1.0, 0.0), |h, b| h.times(b.response(hz))).magnitude().log10()).fold(f64::NEG_INFINITY, f64::max)
}

/// The combined response of the filters at one frequency, in dB.
pub fn response_db(filters: &[Filter], hz: f64) -> f64 {
    20.0 * filters.iter().map(Filter::biquad).fold(num::Complex::new(1.0, 0.0), |h, b| h.times(b.response(hz))).magnitude().log10()
}

/// A tuning: filters for the channels it changes. A channel that is not here is left neutral.
#[derive(Clone, Debug, PartialEq)]
pub struct Tuning {
    pub name: String,
    pub filters: BTreeMap<u32, Vec<Filter>>,
}

impl Tuning {
    pub fn new(name: &str) -> Tuning {
        Tuning { name: clean_name(name), filters: BTreeMap::new() }
    }

    /// The channels with at least one filter, in number order.
    pub fn channels(&self) -> Vec<u32> {
        self.filters.iter().filter(|(_, f)| !f.is_empty()).map(|(c, _)| *c).collect()
    }

    /// Everything a tuning must keep before it may be sent. The first thing wrong is the error, and it says what to do.
    pub fn check(&self) -> R<()> {
        for (channel, filters) in &self.filters {
            let name = channel_text(*channel);
            if channel_name(*channel).is_none() {
                return Err(msg!("own-bad-channel-number", channel = i64::from(*channel)).into());
            }
            if filters.len() > MAX_FILTERS {
                return Err(msg!("own-too-many", channel = name, count = (filters.len() as i64), max = (MAX_FILTERS as i64)).into());
            }
            for f in filters {
                let finite = f.hz.is_finite() && f.db.is_finite() && f.q.is_finite();
                let inside = |v: f64, r: (f64, f64)| (r.0..=r.1).contains(&v);
                if !finite || !inside(f.hz, HZ_RANGE) || !inside(f.db, DB_RANGE) || !inside(f.q, Q_RANGE) {
                    return Err(msg!("own-filter-range", channel = name, hz = f.hz.to_string(), db = f.db.to_string(), q = f.q.to_string()).into());
                }
                // a second guard: the ranges above already keep the filters stable, and this catches what they would miss
                if !f.biquad().stable() {
                    return Err(msg!("own-unstable", channel = name, hz = f.hz.to_string()).into());
                }
            }
            let loudest = loudest_db(filters);
            if loudest > MAX_BOOST_DB {
                return Err(msg!("own-boost", channel = name, db = format!("{loudest:.2}"), max = MAX_BOOST_DB.to_string()).into());
            }
        }
        Ok(())
    }

    /// The tuning as a file a person can read and edit. Numbers are written so that reading them back gives the same numbers.
    pub fn to_text(&self) -> String {
        let mut s = format!("name {}\n", self.name);
        for (channel, filters) in &self.filters {
            for f in filters {
                s += &format!("{} {} {} {} {}\n", channel_text(*channel), f.kind.word(), f.hz, f.db, f.q);
            }
        }
        s
    }

    /// Read a tuning file. Strict: a line that is not a comment, a blank, a name or a filter is an error that names the line,
    /// and so is a number out of range. `default_name` is used when the file gives none.
    pub fn parse(text: &str, default_name: &str) -> R<Tuning> {
        if text.len() > MAX_FILE {
            return Err(msg!("own-file-too-big", max = ((MAX_FILE / 1024) as i64)).into());
        }
        let mut tuning = Tuning::new(default_name);
        let mut named = false;
        for (index, raw) in text.lines().enumerate() {
            let line = (index + 1) as i64;
            let raw = raw.trim();
            if raw.is_empty() || raw.starts_with('#') {
                continue;
            }
            let words: Vec<&str> = raw.split_whitespace().collect();
            if words[0].eq_ignore_ascii_case("name") {
                if named {
                    return Err(msg!("own-line-name-twice", line = line).into());
                }
                let name = clean_name(&words[1..].join(" "));
                if name.is_empty() {
                    return Err(msg!("own-line-name-empty", line = line).into());
                }
                if name.chars().count() > MAX_NAME {
                    return Err(msg!("own-line-name-long", line = line, max = (MAX_NAME as i64)).into());
                }
                tuning.name = name;
                named = true;
                continue;
            }
            if words.len() != 5 {
                return Err(msg!("own-line-fields", line = line, count = (words.len() as i64)).into());
            }
            let channel = channel_number(words[0]).ok_or_else(|| msg!("own-line-channel", line = line, word = shown(words[0]), names = crate::i18n::list_comma(&CHANNELS.iter().map(|(_, n)| n.to_string()).collect::<Vec<_>>())))?;
            let kind = Kind::parse(words[1]).ok_or_else(|| msg!("own-line-kind", line = line, word = shown(words[1]), kinds = crate::i18n::list_comma(&Kind::ALL.iter().map(|k| k.word().to_string()).collect::<Vec<_>>())))?;
            let hz = number(words[2], line, "hz", HZ_RANGE)?;
            let db = number(words[3], line, "db", DB_RANGE)?;
            let q = number(words[4], line, "q", Q_RANGE)?;
            let list = tuning.filters.entry(channel).or_default();
            list.push(Filter { kind, hz, db, q });
            if list.len() > MAX_FILTERS {
                return Err(msg!("own-line-too-many", line = line, channel = channel_text(channel), max = (MAX_FILTERS as i64)).into());
            }
        }
        tuning.check()?;
        Ok(tuning)
    }
}

/// A word from a file, safe to put in a message: short and without control characters.
fn shown(word: &str) -> String {
    clean_text(&word.chars().take(30).collect::<String>())
}

fn clean_name(name: &str) -> String {
    clean_text(name).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A plain decimal number: digits, at most one dot, an optional sign. No exponent, no "inf", no "nan", no comma.
fn number(word: &str, line: i64, field: &str, range: (f64, f64)) -> R<f64> {
    let digits = word.strip_prefix(['+', '-']).unwrap_or(word);
    let plain = !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit() || c == '.') && digits.matches('.').count() <= 1 && digits != ".";
    let value = if plain { word.parse::<f64>().ok().filter(|v| v.is_finite()) } else { None };
    let name = msg!("own-field", field = field.to_string());
    let Some(value) = value else {
        return Err(msg!("own-line-number", line = line, field = name, word = shown(word)).into());
    };
    if !(range.0..=range.1).contains(&value) {
        return Err(msg!("own-line-range", line = line, field = name, word = shown(word), min = range.0.to_string(), max = range.1.to_string()).into());
    }
    Ok(value)
}

/// The ID a speaker is given with a tuning: the Sonos app's form, `trueplay_<unit id without RINCON_>_6.2.7.0_<local date and
/// time>`. `local_unix` is the time in the person's own time zone, counted as if it were UTC. All speakers of a room get the same one.
pub fn calibration_id(main_uuid: &str, local_unix: u64) -> String {
    let (y, mo, d, h, mi, s) = super::tuning::civil(local_unix);
    let unit: String = main_uuid.strip_prefix("RINCON_").unwrap_or(main_uuid).chars().filter(char::is_ascii_alphanumeric).take(40).collect();
    format!("trueplay_{unit}_{ID_VERSION}_{y:04}-{mo:02}-{d:02}_{h:02}-{mi:02}-{s:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peak(hz: f64, db: f64, q: f64) -> Filter {
        Filter { kind: Kind::Peak, hz, db, q }
    }

    #[test]
    fn a_cut_gives_the_numbers_the_reference_script_gives() {
        // worked out by build.py, as f32
        let bits = |b: Biquad| b.numbers().map(f32::to_bits);
        let le = |s: &str| u32::from_le_bytes(<[u8; 4]>::try_from((0..4).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap()).collect::<Vec<_>>()).unwrap());
        let cases = [
            (peak(400.0, -8.0, 1.4), ["f52f7b3f", "fa99f7bf", "25d2743f", "fa99f7bf", "1a02703f"]),
            (peak(56.0, -4.0, 1.0), ["24877f3f", "6fb6febf", "e0e97d3f", "6fb6febf", "05717d3f"]),
            (peak(2500.0, -8.0, 1.4), ["ae99663f", "6d61c8bf", "1500453f", "6d61c8bf", "c3992b3f"]),
        ];
        for (f, hex) in cases {
            assert_eq!(bits(f.biquad()), hex.map(le), "{f:?}");
        }
    }

    #[test]
    fn filters_do_what_their_words_say() {
        let at = |f: Filter, hz: f64| response_db(&[f], hz);
        // a peak moves its own centre by its gain and leaves far away alone
        let p = peak(1000.0, -6.0, 1.0);
        assert!((at(p, 1000.0) + 6.0).abs() < 0.01);
        assert!(at(p, 20.0).abs() < 0.2 && at(p, 20000.0).abs() < 0.6);
        // a low shelf moves everything far below its corner, a high shelf everything far above
        let low = Filter { kind: Kind::LowShelf, hz: 200.0, db: -4.0, q: 0.7 };
        assert!((at(low, 20.0) + 4.0).abs() < 0.1 && at(low, 10000.0).abs() < 0.1);
        assert!((at(low, 200.0) + 2.0).abs() < 0.1, "half the gain at the corner");
        let high = Filter { kind: Kind::HighShelf, hz: 4000.0, db: -3.0, q: 0.7 };
        assert!((at(high, 20000.0) + 3.0).abs() < 0.3 && at(high, 100.0).abs() < 0.1);
        assert!((at(high, 4000.0) + 1.5).abs() < 0.1);
        // a gain of zero is a neutral filter
        assert!(at(peak(500.0, 0.0, 1.0), 500.0).abs() < 1e-6);
    }

    #[test]
    fn a_tuning_that_lifts_the_sound_is_refused_but_a_boost_that_is_cancelled_is_not() {
        let mut t = Tuning::new("x");
        t.filters.insert(1, vec![peak(400.0, 3.0, 1.4)]);
        let e = t.check().unwrap_err().to_string();
        assert!(e.contains('L') && e.contains("3."), "{e}");
        // a boost under a cut of the same shape nets out at the top, within the limit
        t.filters.insert(1, vec![peak(400.0, 3.0, 1.4), peak(400.0, -3.0, 1.4)]);
        assert!(t.check().is_ok());
        // just over the limit
        t.filters.insert(1, vec![peak(400.0, 0.05, 1.4)]);
        assert!(t.check().is_err());
        t.filters.insert(1, vec![peak(400.0, -8.0, 1.4)]);
        assert!(t.check().is_ok());
    }

    #[test]
    fn numbers_out_of_range_and_too_many_filters_are_refused() {
        let mut t = Tuning::new("x");
        for bad in [peak(f64::NAN, -1.0, 1.0), peak(400.0, f64::INFINITY, 1.0), peak(400.0, -1.0, 0.0), peak(5.0, -1.0, 1.0), peak(25000.0, -1.0, 1.0), peak(400.0, -40.0, 1.0), peak(400.0, -1.0, 50.0)] {
            t.filters.insert(1, vec![bad]);
            assert!(t.check().is_err(), "{bad:?}");
        }
        t.filters.insert(1, vec![peak(100.0, -0.1, 1.0); MAX_FILTERS]);
        assert!(t.check().is_ok(), "16 filters are allowed");
        t.filters.insert(1, vec![peak(100.0, -0.1, 1.0); MAX_FILTERS + 1]);
        assert!(t.check().unwrap_err().to_string().contains("16"));
        t.filters.clear();
        t.filters.insert(99, vec![]);
        assert!(t.check().is_err(), "a channel that does not exist");
    }

    #[test]
    fn unstable_numbers_are_told_apart() {
        assert!(NEUTRAL.stable());
        assert!(!Biquad { a1: 0.0, a2: 1.0, ..NEUTRAL }.stable());
        assert!(!Biquad { a1: 2.0, a2: 0.5, ..NEUTRAL }.stable());
        assert!(!Biquad { a1: f32::NAN, ..NEUTRAL }.stable());
        assert!(Biquad { a1: -1.9, a2: 0.95, ..NEUTRAL }.stable());
    }

    #[test]
    fn unused_slots_are_neutral_and_there_are_always_sixteen() {
        let b = biquads(&[peak(400.0, -8.0, 1.4)]);
        assert_eq!(b.len(), 16);
        assert_eq!(b[1], NEUTRAL);
        assert_eq!(biquads(&[]).len(), 16);
    }

    #[test]
    fn the_id_is_the_apps_form_and_in_the_local_time() {
        assert_eq!(calibration_id("RINCON_949F3E00000001400", 1_798_761_600 + 3661), "trueplay_949F3E00000001400_6.2.7.0_2027-01-01_01-01-01");
        assert!(calibration_id("RINCON_", 0).starts_with("trueplay__6.2.7.0_1970"));
        assert!(calibration_id(&format!("RINCON_{}", "A".repeat(500)), 0).len() <= MAX_ID);
        // nothing but letters and digits from the unit id goes in
        assert!(calibration_id("RINCON_A B/../C", 0).starts_with("trueplay_ABC_6.2.7.0_"));
    }

    const FILE: &str = "# evening\nname Evening\nL peak 125 -1.5 1.4\nr lowshelf 80 -2 0.7\nSUB PEAK 56 -4 1\n";

    #[test]
    fn a_file_is_read_and_written_back_the_same() {
        let t = Tuning::parse(FILE, "fallback").unwrap();
        assert_eq!(t.name, "Evening");
        assert_eq!(t.channels(), [1, 2, 4]);
        assert_eq!(t.filters[&2][0], Filter { kind: Kind::LowShelf, hz: 80.0, db: -2.0, q: 0.7 });
        assert_eq!(Tuning::parse(&t.to_text(), "x").unwrap(), t);
        // the name falls back to the one given
        assert_eq!(Tuning::parse("L peak 125 -1.5 1.4\n", "from the file").unwrap().name, "from the file");
        // an empty file is a neutral tuning
        assert!(Tuning::parse("", "none").unwrap().channels().is_empty());
    }

    #[test]
    fn every_mistake_in_a_file_names_its_line() {
        let cases = [
            ("name A\nname B\n", "2"),
            ("name\n", "1"),
            ("\n\nL peak 125 -1.5\n", "3"),
            ("L peak 125 -1.5 1.4 9\n", "1"),
            ("X peak 125 -1.5 1.4\n", "1"),
            ("L bell 125 -1.5 1.4\n", "1"),
            ("\nL peak abc -1.5 1.4\n", "2"),
            ("L peak 125 1e1 1.4\n", "1"),
            ("L peak 125 NaN 1.4\n", "1"),
            ("L peak 125 inf 1.4\n", "1"),
            ("L peak 125,5 -1 1.4\n", "1"),
            ("L peak 125 -1. .\n", "1"),
            ("L peak 5 -1 1.4\n", "1"),
            ("L peak 125 -99 1.4\n", "1"),
            ("L peak 125 -1 0\n", "1"),
        ];
        for (text, line) in cases {
            let e = Tuning::parse(text, "x").unwrap_err().to_string();
            assert!(e.contains(&line.to_string()), "{text:?}: {e}");
        }
        let many: String = (0..17).map(|_| "L peak 125 -0.1 1\n").collect();
        let e = Tuning::parse(&many, "x").unwrap_err().to_string();
        assert!(e.contains("17") && e.contains("16"), "{e}");
        assert!(Tuning::parse(&"#".repeat(MAX_FILE + 1), "x").is_err());
        let long = format!("name {}\n", "n".repeat(MAX_NAME + 1));
        assert!(Tuning::parse(&long, "x").is_err());
        // a boost in a file is refused as a whole, with the channel
        assert!(Tuning::parse("L peak 125 3 1.4\n", "x").unwrap_err().to_string().contains('L'));
    }

    #[test]
    fn a_name_with_control_characters_is_cleaned() {
        let t = Tuning::parse("name  Even\u{1b}[31ming   now\n", "x").unwrap();
        assert!(!t.name.contains('\u{1b}') && !t.name.contains("  "), "{:?}", t.name);
    }
}
