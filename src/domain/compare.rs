//! Comparing two saved measurements: did moving the couch change anything?
//! Pure maths on two curves. No files in here.
//!
//! Each curve holds, per band, the level with Trueplay on and off and
//! `ci_db`, the measurement's own wobble (from playing the same setting
//! twice). A band only counts as changed under the same rule as a Trueplay
//! change (`Band::significant`): both measurements clearly above the room
//! noise, and a difference that is bigger than the two wobbles put together
//! (square root of the sum of squares) and at least 0.5 dB.
//!
//! The levels are the room's response (`room_db`), so a flat room is a flat
//! line, and the overall level difference (a different volume or microphone
//! position) is taken out first, the same way the Trueplay chart does.

use std::collections::HashMap;

use super::measurement::{median, room_db, Band, Curve};
use crate::i18n::{list_and, msg};

/// What the wobble is and what the comparison can't tell, one idea per line, for everywhere it is shown.
pub fn wobble_lines() -> [String; 8] {
    [
        msg!("compare-wobble-1"),
        msg!("compare-wobble-2"),
        msg!("compare-wobble-3"),
        msg!("compare-wobble-4"),
        msg!("compare-wobble-5"),
        msg!("compare-wobble-6"),
        msg!("compare-wobble-7"),
        msg!("compare-wobble-8"),
    ]
}

/// Said when two measurements come from different software versions: a difference may come from the update.
/// Nothing when either file doesn't know its version (files saved before it was kept), or the versions are the same.
pub fn software_note(before: &Curve, after: &Curve) -> Option<String> {
    let (b, a) = (before.software.trim(), after.software.trim());
    (!b.is_empty() && !a.is_empty() && !software_same(b, a)).then(|| msg!("compare-software-changed", before = b, after = a))
}

/// The main part of a software version: "98.1-83231" for "98.1-83231 (16.2)". The speaker gives the build and the
/// name the Sonos app shows; the same build is the same software whichever of them a file has.
pub fn software_main(version: &str) -> &str {
    let v = version.trim();
    v.split_once(" (").map_or(v, |(main, _)| main).trim()
}

/// The same software, by its main part.
pub fn software_same(a: &str, b: &str) -> bool {
    software_main(a) == software_main(b)
}

/// True when software version `now` is plainly older than `last`: both are made of numbers and `now` comes first.
/// Anything that can't be told (no numbers, one side without) is not older, so a change is still announced.
pub fn software_is_older(now: &str, last: &str) -> bool {
    let numbers = |v: &str| -> Vec<u64> { v.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).map(|p| p.parse().unwrap_or(u64::MAX)).collect() };
    let (n, l) = (numbers(software_main(now)), numbers(software_main(last)));
    !n.is_empty() && !l.is_empty() && n < l
}

/// A difference smaller than this is never worth mentioning.
const MIN_DIFF_DB: f64 = 0.5;
/// Quieter than this above the room noise and a band can't be trusted.
pub const MIN_SNR_DB: f64 = 6.0;

/// What to compare.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    /// The levels with Trueplay on: what you hear now.
    TrueplayOn,
    /// The levels with Trueplay off: the room itself.
    RoomOnly,
}

impl Which {
    pub fn level(self, b: &Band) -> f64 {
        room_db(b.hz, match self {
            Which::TrueplayOn => b.on_db,
            Which::RoomOnly => b.off_db,
        })
    }

    /// What is being compared, in words.
    pub fn describe(self) -> String {
        match self {
            Which::TrueplayOn => msg!("compare-which-on"),
            Which::RoomOnly => msg!("compare-which-off"),
        }
    }
}

/// One band in both measurements.
#[derive(Clone, Debug)]
pub struct BandDiff {
    pub hz: f64,
    /// Levels in dB, the overall level difference already taken out of `after_db`.
    pub before_db: f64,
    pub after_db: f64,
    /// After minus before: positive is louder.
    pub diff_db: f64,
    /// Both measurements' wobble combined; NaN when one of them has none.
    pub wobble_db: f64,
    /// Bigger than the wobble, so it is a real change.
    pub counts: bool,
}

#[derive(Clone, Debug)]
pub struct Comparison {
    pub which: Which,
    pub bands: Vec<BandDiff>,
    /// How much louder the whole sound is in the second measurement (not a change of the room).
    pub overall_db: f64,
    /// False when no trusted band between 100 Hz and 10 kHz was there to work the overall level out from.
    pub level_corrected: bool,
    /// Bands in both measurements that are too close to the room's own noise to judge.
    pub too_quiet: usize,
    /// Bands where one of the files has no wobble to judge by (they can't count).
    pub no_wobble: usize,
    /// Bands that are in only one of the two files (not compared).
    pub only_in_one: usize,
    /// Bands that could be judged at all: loud enough in both files and with a wobble.
    pub judged: usize,
}

/// A run of neighbouring bands that moved the same way.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub from_hz: f64,
    pub to_hz: f64,
    /// The biggest difference in the run (its sign says louder or quieter).
    pub db: f64,
    pub louder: bool,
}

/// Does this band's difference count? The boundary is strict: a difference exactly as big as the wobble does not.
pub fn counts(diff_db: f64, wobble_db: f64, snr_before: f64, snr_after: f64) -> bool {
    snr_before >= MIN_SNR_DB && snr_after >= MIN_SNR_DB && diff_db.abs() > wobble_db && diff_db.abs() >= MIN_DIFF_DB
}

/// Which band a frequency is. The same band has the same centre in both files; a hundredth of an
/// octave of slack absorbs rounding, and bands are a sixth of an octave apart.
pub fn band_key(hz: f64) -> i64 {
    (hz.log2() * 100.0).round() as i64
}

/// `before` and `after` are two measurements of the same room, in the order they were made.
pub fn compare(before: &Curve, after: &Curve, which: Which) -> Comparison {
    let key = band_key;
    let usable = |b: &&Band| b.hz.is_finite() && b.hz > 0.0;
    let later: HashMap<i64, &Band> = after.bands.iter().filter(usable).map(|a| (key(a.hz), a)).collect();
    let mut pairs: Vec<(&Band, &Band)> = before.bands.iter().filter(usable).filter_map(|b| later.get(&key(b.hz)).map(|a| (b, *a))).collect();
    pairs.sort_by(|x, y| x.0.hz.total_cmp(&y.0.hz));
    let quiet = |b: &Band, a: &Band| !(b.snr_db >= MIN_SNR_DB && a.snr_db >= MIN_SNR_DB);
    // the overall level comes from the bands that can be trusted
    let mut mid: Vec<f64> =
        pairs.iter().filter(|(b, a)| (100.0..=10_000.0).contains(&b.hz) && !quiet(b, a)).map(|(b, a)| which.level(a) - which.level(b)).collect();
    let level_corrected = mid.iter().any(|x| x.is_finite());
    let overall_db = median(&mut mid);
    let too_quiet = pairs.iter().filter(|(b, a)| quiet(b, a)).count();
    let no_wobble = pairs.iter().filter(|(b, a)| !b.ci_db.hypot(a.ci_db).is_finite()).count();
    let judged = pairs.iter().filter(|(b, a)| !quiet(b, a) && b.ci_db.hypot(a.ci_db).is_finite()).count();
    // counted directly, so repeated frequencies in a file can't make this go below zero
    let before_keys: std::collections::HashSet<i64> = before.bands.iter().filter(usable).map(|b| key(b.hz)).collect();
    let only_in_one = before.bands.iter().filter(usable).filter(|b| !later.contains_key(&key(b.hz))).count()
        + after.bands.iter().filter(usable).filter(|a| !before_keys.contains(&key(a.hz))).count();
    let bands = pairs
        .into_iter()
        .map(|(b, a)| {
            let (before_db, after_db) = (which.level(b), which.level(a) - overall_db);
            let diff_db = after_db - before_db;
            let wobble_db = b.ci_db.hypot(a.ci_db);
            BandDiff { hz: b.hz, before_db, after_db, diff_db, wobble_db, counts: counts(diff_db, wobble_db, b.snr_db, a.snr_db) }
        })
        .collect();
    Comparison { which, bands, overall_db, level_corrected, too_quiet, no_wobble, only_in_one, judged }
}

impl Comparison {
    /// The bands that count, neighbours that moved the same way joined together.
    pub fn changes(&self) -> Vec<Change> {
        let mut out: Vec<Change> = Vec::new();
        let mut run_open = false;
        for b in &self.bands {
            if !b.counts {
                run_open = false;
                continue;
            }
            let louder = b.diff_db > 0.0;
            match out.last_mut() {
                Some(c) if run_open && c.louder == louder => {
                    c.to_hz = b.hz;
                    if b.diff_db.abs() > c.db.abs() {
                        c.db = b.diff_db;
                    }
                }
                _ => out.push(Change { from_hz: b.hz, to_hz: b.hz, db: b.diff_db, louder }),
            }
            run_open = true;
        }
        out
    }

    /// True when some bands count but too few to rule out luck: no three neighbours, none far beyond its noise, and no more than luck gives among the bands that could be judged.
    pub fn changes_within_chance(&self) -> bool {
        self.bands_changed().1 == super::chance::BandsChanged::Chance
    }

    /// How many bands changed and whether that picture is more than luck: the same rule as the summary of a measurement.
    pub fn bands_changed(&self) -> (usize, super::chance::BandsChanged) {
        let moved: Vec<super::chance::Moved> = self
            .bands
            .iter()
            .map(|b| if !b.counts { super::chance::Moved::NOT } else { super::chance::Moved { sign: if b.diff_db > 0.0 { 1 } else { -1 }, far: super::chance::is_far(b.diff_db.abs(), b.wobble_db) } })
            .collect();
        super::chance::bands_changed(&moved, self.judged)
    }

    /// True when no band has a wobble to judge by (a file from the first version): nothing can count.
    pub fn cannot_judge(&self) -> bool {
        self.bands.iter().all(|b| !b.wobble_db.is_finite())
    }

    /// A note when the whole sound is louder or quieter in the second measurement (1 dB or more).
    pub fn overall_note(&self) -> Option<String> {
        if !self.level_corrected && !self.bands.is_empty() {
            return Some(msg!("compare-no-correction"));
        }
        (self.overall_db.abs() >= 1.0).then(|| {
            let how = if self.overall_db > 0.0 { "louder" } else { "quieter" };
            msg!("compare-overall", how = how, db = format!("{:.0}", self.overall_db.abs()))
        })
    }

    /// "3 bands were too quiet to judge (...)." or nothing.
    fn quiet_note(&self) -> Option<String> {
        (self.too_quiet > 0).then(|| msg!("compare-too-quiet", count = (self.too_quiet as i64), db = format!("{MIN_SNR_DB:.0}")))
    }

    /// What else limits the result: bands without a wobble, bands in only one file.
    fn other_notes(&self) -> Vec<String> {
        let mut notes = Vec::new();
        if self.no_wobble > 0 {
            notes.push(msg!("compare-no-wobble", count = (self.no_wobble as i64)));
        }
        if self.only_in_one > 0 {
            notes.push(msg!("compare-only-in-one", count = (self.only_in_one as i64)));
        }
        notes
    }

    /// One line for people: whole sentences, one after another.
    pub fn summary(&self) -> String {
        if self.bands.is_empty() {
            return msg!("compare-nothing-in-common");
        }
        if self.cannot_judge() {
            return msg!("compare-old-file");
        }
        if self.too_quiet == self.bands.len() {
            let mut out = vec![msg!("compare-all-too-quiet", db = format!("{MIN_SNR_DB:.0}"))];
            out.extend(self.other_notes());
            return out.join(" ");
        }
        // most bands can't be judged: say so before anything reassuring
        let mut out = Vec::new();
        if self.judged * 2 < self.bands.len() {
            out.push(msg!("compare-judged", judged = (self.judged as i64), bands = (self.bands.len() as i64)));
        }
        let changes = self.changes();
        if changes.is_empty() {
            out.push(msg!("compare-no-change"));
        } else {
            let parts: Vec<String> = changes.iter().map(describe).collect();
            out.push(msg!("compare-changes", list = list_and(&parts)));
            if self.changes_within_chance() {
                out.push(msg!("compare-chance-note"));
            }
        }
        out.extend(self.quiet_note());
        out.extend(self.other_notes());
        out.join(" ")
    }
}

/// "Bass around 60 Hz is 4 dB louder"
fn describe(c: &Change) -> String {
    let region = match c.from_hz {
        hz if hz < 250.0 => "bass",
        hz if hz < 2000.0 => "middle",
        _ => "treble",
    };
    let hz = |v: f64| if v >= 1000.0 { msg!("compare-khz", value = format!("{:.1}", v / 1000.0).replace(".0", "")) } else { msg!("compare-hz", value = format!("{v:.0}")) };
    let size = if c.db.abs() < 1.0 { format!("{:.1}", c.db.abs()) } else { format!("{:.0}", c.db.abs()) };
    let dir = if c.louder { "louder" } else { "quieter" };
    if (c.to_hz / c.from_hz - 1.0).abs() < 0.005 {
        msg!("compare-change-around", region = region, dir = dir, hz = hz(c.from_hz), size = size)
    } else {
        msg!("compare-change-between", region = region, dir = dir, from = hz(c.from_hz), to = hz(c.to_hz), size = size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A curve with one band per entry: (hz, on_db, off_db, ci_db).
    fn curve(bands: &[(f64, f64, f64, f64)]) -> Curve {
        Curve {
            bands: bands
                .iter()
                .map(|&(hz, on_db, off_db, ci_db)| Band { hz, on_db, off_db, diff_db: on_db - off_db, null_db: ci_db, ci_db, snr_db: 20.0 })
                .collect(),
            offset_db: 0.0,
            pairs: 3,
            secs: 10.0,
            vol: 12,
            mic: "Test".into(),
            mic_sr: 48_000,
            when: 1,
            change: crate::domain::Change::trueplay(),
            software: String::new(), room: String::new(),
            dials: Vec::new(), seat: String::new(), file: None,
        }
    }

    /// Levels that read as the room's response `level` at `hz` (undoes the 3 dB per octave).
    fn raw(hz: f64, level: f64) -> f64 {
        level - 10.0 * (hz / 1000.0).log10()
    }

    /// Six bands from 100 Hz to 3.2 kHz, flat (0 dB) except for what `f` adds.
    fn room(f: impl Fn(f64) -> f64) -> Curve {
        let hz = [63.0, 100.0, 200.0, 400.0, 800.0, 1600.0, 3200.0];
        let rows: Vec<_> = hz.iter().map(|&h| (h, raw(h, f(h)), raw(h, f(h)), 0.5)).collect();
        curve(&rows)
    }

    #[test]
    fn a_small_stray_change_says_it_can_be_chance_and_one_far_beyond_the_noise_does_not() {
        let before = room(|_| 0.0);
        // 1.8 dB against a wobble of 0.71: counts, but is not far beyond the noise
        let small = compare(&before, &room(|h| if h < 70.0 { 1.8 } else { 0.0 }), Which::TrueplayOn);
        assert!(small.changes_within_chance());
        let said = small.summary();
        assert!(said.starts_with("Bass around 63 Hz is 2 dB louder") && said.ends_with("Too few bands changed to rule out chance. Measure again: if the same bands change again, the change is real."), "{said}");
        assert!(!said.contains("no clear change"), "the note must not contradict the sentence before it: {said}");
        // 4 dB is more than five times the wobble: a change on its own
        let big = compare(&before, &room(|h| if h < 70.0 { 4.0 } else { 0.0 }), Which::TrueplayOn);
        assert!(!big.changes_within_chance());
        assert!(!big.summary().contains("chance"), "{}", big.summary());
        // three neighbours that moved the same small way are not chance either
        let bump = compare(&before, &room(|h| if h < 300.0 { 1.8 } else { 0.0 }), Which::TrueplayOn);
        assert!(!bump.changes_within_chance() && !bump.summary().contains("chance"), "{}", bump.summary());
    }

    #[test]
    fn a_boost_in_the_bass_counts_and_the_rest_does_not() {
        let before = room(|_| 0.0);
        let after = room(|h| if h < 70.0 { 4.0 } else { 0.0 });
        let c = compare(&before, &after, Which::TrueplayOn);
        let counted: Vec<f64> = c.bands.iter().filter(|b| b.counts).map(|b| b.hz).collect();
        assert_eq!(counted, vec![63.0]);
        assert_eq!(c.summary(), "Bass around 63 Hz is 4 dB louder, and no other band changed enough to count.");
    }

    #[test]
    fn quieter_and_louder_are_told_apart_and_neighbours_join() {
        let before = room(|_| 0.0);
        let after = room(|h| if h == 63.0 || h == 100.0 { -3.0 } else if h == 3200.0 { 2.0 } else { 0.0 });
        let c = compare(&before, &after, Which::TrueplayOn);
        assert_eq!(
            c.changes(),
            vec![
                Change { from_hz: 63.0, to_hz: 100.0, db: -3.0, louder: false },
                Change { from_hz: 3200.0, to_hz: 3200.0, db: 2.0, louder: true }
            ]
        );
        assert_eq!(c.summary(), "Bass from 63 Hz to 100 Hz is 3 dB quieter and Treble around 3.2 kHz is 2 dB louder, and no other band changed enough to count.");
    }

    #[test]
    fn nothing_counts_when_nothing_changed() {
        let a = room(|_| 0.0);
        let c = compare(&a, &a, Which::TrueplayOn);
        assert!(c.changes().is_empty());
        assert!(c.summary().starts_with("No band changed enough to count"));
    }

    #[test]
    fn exactly_the_wobble_does_not_count_just_over_does() {
        // wobbles of 1.5 and 2.0 combine to exactly 2.5
        assert!(!counts(2.5, 1.5f64.hypot(2.0), 20.0, 20.0));
        assert!(!counts(-2.5, 1.5f64.hypot(2.0), 20.0, 20.0));
        assert!(counts(2.51, 1.5f64.hypot(2.0), 20.0, 20.0));
        assert!(counts(-2.51, 1.5f64.hypot(2.0), 20.0, 20.0));
    }

    #[test]
    fn a_tiny_wobble_still_needs_half_a_decibel() {
        assert!(!counts(0.49, 0.01, 20.0, 20.0));
        assert!(counts(0.5, 0.01, 20.0, 20.0));
    }

    #[test]
    fn a_band_buried_in_room_noise_never_counts() {
        assert!(!counts(6.0, 0.1, 5.9, 20.0));
        assert!(!counts(6.0, 0.1, 20.0, 5.9));
        assert!(!counts(6.0, 0.1, f64::NAN, 20.0));
    }

    #[test]
    fn the_wobbles_of_both_measurements_are_combined() {
        // 2 dB apart: one wobble of 1.5 alone would let it count, 1.5 and 2.0 together (2.5) do not
        let mut before = room(|_| 0.0);
        let mut after = room(|h| if h == 400.0 { 2.0 } else { 0.0 });
        let at = |c: &mut Curve, ci: f64| c.bands.iter_mut().for_each(|b| b.ci_db = ci);
        at(&mut before, 1.5);
        at(&mut after, 2.0);
        assert!(compare(&before, &after, Which::TrueplayOn).bands.iter().all(|b| !b.counts));
        at(&mut before, 0.5);
        at(&mut after, 0.5);
        assert!(compare(&before, &after, Which::TrueplayOn).bands.iter().any(|b| b.counts));
    }

    #[test]
    fn a_louder_second_run_is_not_a_change_of_the_room() {
        let before = room(|_| 0.0);
        let after = room(|_| 5.0);
        let c = compare(&before, &after, Which::TrueplayOn);
        assert!((c.overall_db - 5.0).abs() < 1e-9);
        assert!(c.changes().is_empty());
    }

    #[test]
    fn the_room_only_choice_looks_at_the_trueplay_off_levels() {
        let before = room(|_| 0.0);
        let mut after = room(|_| 0.0);
        // only the Trueplay-on level of the 400 Hz band moves
        for b in after.bands.iter_mut().filter(|b| b.hz == 400.0) {
            b.on_db += 4.0;
        }
        assert_eq!(compare(&before, &after, Which::TrueplayOn).changes().len(), 1);
        assert!(compare(&before, &after, Which::RoomOnly).changes().is_empty());
    }

    #[test]
    fn a_file_without_a_noise_check_cannot_be_judged() {
        let before = room(|_| 0.0);
        let mut after = room(|h| if h == 400.0 { 6.0 } else { 0.0 });
        after.bands.iter_mut().for_each(|b| b.ci_db = f64::NAN);
        let c = compare(&before, &after, Which::TrueplayOn);
        assert!(c.cannot_judge());
        assert!(c.changes().is_empty());
        assert!(c.summary().contains("older version"));
    }

    #[test]
    fn a_band_that_isnt_a_number_doesnt_break_the_comparison() {
        let before = room(|_| 0.0);
        let mut after = room(|_| 0.0);
        after.bands[2].on_db = f64::NAN;
        after.bands[3].on_db = f64::NAN;
        let c = compare(&before, &after, Which::TrueplayOn);
        assert!(c.overall_db.is_finite());
        assert!(c.changes().is_empty());
    }

    #[test]
    fn the_overall_note_only_shows_from_one_decibel() {
        let before = room(|_| 0.0);
        assert!(compare(&before, &room(|_| 0.9), Which::TrueplayOn).overall_note().is_none());
        assert!(compare(&before, &room(|_| 3.0), Which::TrueplayOn).overall_note().unwrap().contains("3 dB louder"));
        assert!(compare(&room(|_| 3.0), &before, Which::TrueplayOn).overall_note().unwrap().contains("3 dB quieter"));
    }

    #[test]
    fn without_a_trusted_middle_band_the_level_is_not_corrected_and_it_is_said() {
        let before = room(|_| 0.0);
        let mut after = room(|_| 5.0);
        // only 63 Hz (outside 100 Hz to 10 kHz) stays trusted
        after.bands.iter_mut().filter(|b| b.hz >= 100.0).for_each(|b| b.snr_db = 1.0);
        let c = compare(&before, &after, Which::TrueplayOn);
        assert!(!c.level_corrected);
        assert!(c.overall_note().unwrap().starts_with("No overall level correction was made"));
        assert!(compare(&before, &room(|_| 5.0), Which::TrueplayOn).level_corrected);
    }

    #[test]
    fn bands_too_quiet_to_judge_are_counted_and_said() {
        let before = room(|_| 0.0);
        let mut after = room(|h| if h == 400.0 || h == 800.0 { 6.0 } else { 0.0 });
        after.bands.iter_mut().filter(|b| b.hz == 400.0 || b.hz == 800.0).for_each(|b| b.snr_db = 3.0);
        let c = compare(&before, &after, Which::TrueplayOn);
        assert_eq!(c.too_quiet, 2);
        assert_eq!(
            c.summary(),
            "No band changed enough to count. 2 bands were too quiet to judge (less than 6 dB above the room's own noise)."
        );
        after.bands.iter_mut().filter(|b| b.hz == 800.0).for_each(|b| b.snr_db = 20.0);
        let one = compare(&before, &after, Which::TrueplayOn);
        assert!(one.summary().contains("1 band was too quiet to judge"), "{}", one.summary());
        // and next to a real change
        let mut loud = room(|h| if h == 63.0 { 4.0 } else { 0.0 });
        loud.bands[3].snr_db = 1.0;
        assert_eq!(
            compare(&before, &loud, Which::TrueplayOn).summary(),
            "Bass around 63 Hz is 4 dB louder, and no other band changed enough to count. 1 band was too quiet to judge (less than 6 dB above the room's own noise)."
        );
        assert_eq!(compare(&before, &before, Which::TrueplayOn).too_quiet, 0);
    }

    #[test]
    fn bands_are_paired_by_frequency_not_by_position() {
        let before = room(|_| 0.0);
        let mut after = room(|h| if h == 63.0 { 4.0 } else { 0.0 });
        after.bands.reverse();
        let c = compare(&before, &after, Which::TrueplayOn);
        assert_eq!(c.bands.len(), 7);
        assert!(c.bands.windows(2).all(|w| w[0].hz < w[1].hz));
        assert_eq!(c.changes().len(), 1);
    }

    #[test]
    fn when_every_band_is_too_quiet_nothing_could_be_judged() {
        let before = room(|_| 0.0);
        let mut after = room(|_| 0.0);
        after.bands.iter_mut().for_each(|b| b.snr_db = 2.0);
        let s = compare(&before, &after, Which::TrueplayOn).summary();
        assert!(s.starts_with("Nothing could be judged: every band was too quiet (less than 6 dB above the room's own noise)."), "{s}");
        assert!(!s.contains("No band changed"), "{s}");
    }

    #[test]
    fn bands_without_a_wobble_and_bands_in_one_file_are_said() {
        let before = room(|_| 0.0);
        let mut after = room(|_| 0.0);
        after.bands[3].ci_db = f64::NAN;
        after.bands.retain(|b| b.hz != 63.0);
        let c = compare(&before, &after, Which::TrueplayOn);
        assert_eq!((c.no_wobble, c.only_in_one), (1, 1));
        assert_eq!(
            c.summary(),
            "No band changed enough to count. 1 band had no noise check in one of the files, so could not count. 1 band was in only one of the two files and was left out."
        );
    }

    #[test]
    fn the_overall_level_comes_from_bands_that_pass_the_noise_gate() {
        let before = room(|_| 0.0);
        let mut after = room(|_| 5.0);
        // four of the six middle bands are buried in noise and read 0 instead of 5
        for b in after.bands.iter_mut().filter(|b| [200.0, 400.0, 800.0, 1600.0].contains(&b.hz)) {
            b.snr_db = 1.0;
            b.on_db = raw(b.hz, 0.0);
            b.off_db = raw(b.hz, 0.0);
        }
        let c = compare(&before, &after, Which::TrueplayOn);
        assert!((c.overall_db - 5.0).abs() < 1e-9, "{}", c.overall_db);
    }

    #[test]
    fn repeated_frequencies_dont_underflow_the_count() {
        let mut before = room(|_| 0.0);
        before.bands = vec![before.bands[1].clone(), before.bands[1].clone()];
        let mut after = room(|_| 0.0);
        after.bands = vec![after.bands[1].clone()];
        let c = compare(&before, &after, Which::TrueplayOn);
        assert_eq!(c.only_in_one, 0);
        // and the other way round, plus a band that is only on one side
        let c = compare(&after, &before, Which::TrueplayOn);
        assert_eq!(c.only_in_one, 0);
        let mut extra = room(|_| 0.0);
        extra.bands.truncate(2);
        let c = compare(&room(|_| 0.0), &extra, Which::TrueplayOn);
        assert_eq!(c.only_in_one, 5);
    }

    #[test]
    fn when_most_bands_cannot_be_judged_the_summary_starts_with_that() {
        let before = room(|_| 0.0);
        let mut after = room(|_| 0.0);
        // 5 of 7 bands too quiet
        after.bands.iter_mut().take(5).for_each(|b| b.snr_db = 2.0);
        let c = compare(&before, &after, Which::TrueplayOn);
        assert_eq!(c.judged, 2);
        assert!(c.summary().starts_with("Only 2 of 7 bands could be judged. No band changed enough to count."), "{}", c.summary());
        // half or more can be judged: no warning
        let mut half = room(|_| 0.0);
        half.bands.iter_mut().take(3).for_each(|b| b.snr_db = 2.0);
        assert!(!compare(&before, &half, Which::TrueplayOn).summary().starts_with("Only"));
    }

    #[test]
    fn the_note_is_short_lines_with_one_idea_each() {
        let lines = wobble_lines();
        assert!(lines.iter().all(|l| l.len() < 120 && l.matches(". ").count() == 0), "{lines:?}");
        assert!(lines.iter().any(|l| l.contains("by chance")) && lines.iter().any(|l| l.contains("same seat")));
    }

    #[test]
    fn a_run_of_one_band_names_that_band() {
        let c = Change { from_hz: 100.0, to_hz: 100.0, db: 2.0, louder: true };
        assert_eq!(describe(&c), "Bass around 100 Hz is 2 dB louder");
    }

    #[test]
    fn only_bands_in_both_are_compared() {
        let before = room(|_| 0.0);
        let mut after = room(|_| 0.0);
        after.bands.retain(|b| b.hz != 63.0);
        let c = compare(&before, &after, Which::TrueplayOn);
        assert_eq!(c.bands.len(), 6);
        let none = compare(&before, &curve(&[(5000.0, 0.0, 0.0, 0.5)]), Which::TrueplayOn);
        assert!(none.summary().contains("nothing to compare"));
    }
}
