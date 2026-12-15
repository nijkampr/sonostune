//! Which sub level is flattest where the sub and the bar meet. Pure maths on measured curves: no speaker, no microphone.
//!
//! Each step is one measurement of the room with the sub at its current level (the baseline, `off_db`) and at one other
//! level (`diff_db` louder or quieter than the baseline, with its own confidence band). Levels from separate runs are
//! never compared raw: they drift between runs. Every candidate is the one baseline plus the difference its own run saw.
//!
//! The microphone is not to be trusted in this range: a laptop or phone microphone rolls off in the bass, and that roll-off is
//! the same unknown at every level. So the best level is worked out for a whole range of roll-offs (see `ROLL_OFF_CORNERS_HZ`).
//! The same level winning over all of them is named; a winner that moves with the roll-off is said to be the microphone's
//! to explain, with the levels it lies between.

use std::collections::HashMap;

use super::compare::band_key;
use super::measurement::{room_db, Curve};

/// The meeting zone of a sub and a bar, in Hz.
pub const FROM_HZ: f64 = 50.0;
pub const TO_HZ: f64 = 150.0;
/// Fewer bands than this heard clearly in every run is not enough to judge a shape.
pub const MIN_BANDS: usize = 5;
/// A level wins only when it is smoother than every other by more than this (dB) and by more than the wobble of both.
pub const MIN_MARGIN_DB: f64 = 0.5;
/// A band heard less than this far above the room noise is left out.
const MIN_SNR_DB: f64 = 6.0;
/// The roll-offs of the microphone that a level is judged against, as the corner of a second-order high-pass (12 dB an octave,
/// which is what the small microphones of laptops and phones do): 0 is no roll-off. The top, 150 Hz, is where
/// `TRUSTED_FLOOR_HZ` says the microphone starts to be believed: there such a microphone is 3 dB down and falls from there to
/// 19 dB down at 50 Hz, the steepest this tool allows for. Nothing steeper is taken seriously, so a winner that holds over
/// the whole range does not depend on a microphone that is worse than that.
pub const ROLL_OFF_CORNERS_HZ: [f64; 6] = [0.0, 50.0, 75.0, 100.0, 125.0, 150.0];

/// What a microphone with its roll-off at `corner` Hz does to the level at `hz` (dB, never above 0).
fn roll_off_db(corner: f64, hz: f64) -> f64 {
    if corner <= 0.0 {
        0.0
    } else {
        -10.0 * (1.0 + (corner / hz).powi(4)).log10()
    }
}

/// One sub level in the result.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub level: i64,
    /// The level the sub was at when we started.
    pub now: bool,
    /// The response in each band of the zone, the zone's own average taken out (dB).
    pub shape_db: Vec<f64>,
    /// The confidence band of each of those, the same one the measurement shows (dB).
    pub wobble_db: Vec<f64>,
    /// How uneven the zone is: the spread of the levels (dB). Lower is flatter. It is a spread of the whole zone, so it
    /// is not judged band by band against each band's confidence band: `wobble` (the typical band) sets the margin
    /// a win has to clear instead.
    pub uneven_db: f64,
    /// The typical confidence band over the zone (dB).
    pub wobble: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    /// The row at `index` is smoother than every other by `better_db`, more than the noise can explain.
    Clear { index: usize, better_db: f64 },
    /// The differences are inside what the measurement can tell apart. More rounds can narrow that.
    NoClear,
    /// The flattest level moves with how much the microphone is taken to roll off in the bass: it lies between the rows at
    /// `from` and `to` (indices into the rows, lowest level first), and the microphone may explain the difference.
    /// More rounds do not help.
    Mic { from: usize, to: usize },
    /// Too few bands of the zone were heard well enough in every run.
    TooFew,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    /// The band centres the rows are about.
    pub hz: Vec<f64>,
    /// In order of sub level, lowest first.
    pub rows: Vec<Row>,
    pub verdict: Verdict,
}

/// The bands of one curve by band key: (hz, level with the setting at the first value, difference, confidence band).
type Bands = HashMap<i64, (f64, f64, f64, f64)>;

/// Judge the runs. `now` is the level the sub was at; every curve was measured with it as the first value and one other
/// level as the second. The baseline is taken from the first run.
pub fn judge(now: i64, runs: &[(i64, Curve)]) -> Report {
    if runs.is_empty() {
        return Report { hz: Vec::new(), rows: Vec::new(), verdict: Verdict::TooFew };
    }
    let by_key = |c: &Curve| -> Bands {
        c.bands.iter().filter(|b| b.hz.is_finite() && b.hz > 0.0).map(|b| (band_key(b.hz), (b.hz, b.off_db, b.diff_db, b.ci_db))).collect()
    };
    let snr_by_key = |c: &Curve| -> HashMap<i64, f64> { c.bands.iter().filter(|b| b.hz.is_finite() && b.hz > 0.0).map(|b| (band_key(b.hz), b.snr_db)).collect() };
    let maps: Vec<(Bands, HashMap<i64, f64>)> = runs.iter().map(|(_, c)| (by_key(c), snr_by_key(c))).collect();
    let base = &maps[0].0;
    // the bands of the zone that every run heard clearly, with a confidence band we can use
    let mut keys: Vec<i64> = base
        .iter()
        .filter(|(_, v)| (FROM_HZ * 0.99..=TO_HZ * 1.01).contains(&v.0))
        .filter(|(k, v)| v.1.is_finite() && maps.iter().all(|(m, snr)| m.get(k).is_some_and(|b| b.2.is_finite() && b.3.is_finite()) && snr.get(k).is_some_and(|s| *s >= MIN_SNR_DB)))
        .map(|(k, _)| *k)
        .collect();
    keys.sort_by(|a, b| base[a].0.total_cmp(&base[b].0));
    let hz: Vec<f64> = keys.iter().map(|k| base[k].0).collect();

    let spread = |xs: &[f64]| -> (Vec<f64>, f64) {
        let mean = xs.iter().sum::<f64>() / xs.len().max(1) as f64;
        let shape: Vec<f64> = xs.iter().map(|x| x - mean).collect();
        let sd = (shape.iter().map(|d| d * d).sum::<f64>() / xs.len().max(1) as f64).sqrt();
        (shape, sd)
    };
    let typical = |xs: &[f64]| (xs.iter().map(|x| x * x).sum::<f64>() / xs.len().max(1) as f64).sqrt();
    let base_level = |k: &i64| room_db(base[k].0, base[k].1);
    let mut rows: Vec<Row> = Vec::new();
    if !hz.is_empty() {
        // the level we started at: the baseline of the first run, with the confidence band of that run's difference
        let levels: Vec<f64> = keys.iter().map(base_level).collect();
        let wobble: Vec<f64> = keys.iter().map(|k| base[k].3).collect();
        let (shape, sd) = spread(&levels);
        rows.push(Row { level: now, now: true, shape_db: shape, wobble: typical(&wobble), wobble_db: wobble, uneven_db: sd });
        for (i, (level, _)) in runs.iter().enumerate() {
            let m = &maps[i].0;
            let levels: Vec<f64> = keys.iter().map(|k| base_level(k) + m[k].2).collect();
            let wobble: Vec<f64> = keys.iter().map(|k| m[k].3).collect();
            let (shape, sd) = spread(&levels);
            rows.push(Row { level: *level, now: false, shape_db: shape, wobble: typical(&wobble), wobble_db: wobble, uneven_db: sd });
        }
        rows.sort_by_key(|r| r.level);
    }
    let (verdict, shown) = if hz.len() < MIN_BANDS { (Verdict::TooFew, None) } else { verdict_over_roll_offs(&hz, &rows) };
    if let Some(corner) = shown {
        // the table shows the unevenness the named win was measured on
        let at_corner = unrolled(&hz, &rows, ROLL_OFF_CORNERS_HZ[corner]);
        for (row, u) in rows.iter_mut().zip(at_corner) {
            row.uneven_db = u.uneven_db;
        }
    }
    Report { hz, rows, verdict }
}

/// The rows as they would be if the microphone rolled off like this: its roll-off taken back out of every shape.
fn unrolled(hz: &[f64], rows: &[Row], corner: f64) -> Vec<Row> {
    rows.iter()
        .map(|r| {
            let levels: Vec<f64> = r.shape_db.iter().zip(hz).map(|(s, h)| s - roll_off_db(corner, *h)).collect();
            let mean = levels.iter().sum::<f64>() / levels.len().max(1) as f64;
            let uneven = (levels.iter().map(|l| (l - mean) * (l - mean)).sum::<f64>() / levels.len().max(1) as f64).sqrt();
            Row { uneven_db: uneven, ..r.clone() }
        })
        .collect()
}

/// The verdict for every roll-off of the microphone in the range, put together. One level that is clearly flattest under all of
/// them is named. When a clear winner is there under some roll-off but the flattest level moves with it, the microphone may
/// explain the difference. When no roll-off gives a clear winner, the measurement is simply too wobbly. With a named level
/// comes the corner (an index into `ROLL_OFF_CORNERS_HZ`) whose win is the narrowest: that is where `better_db` comes
/// from, so the table shows the unevenness of that roll-off too.
fn verdict_over_roll_offs(hz: &[f64], rows: &[Row]) -> (Verdict, Option<usize>) {
    let mut results: Vec<(Verdict, usize)> = Vec::new();
    for corner in ROLL_OFF_CORNERS_HZ {
        let unrolled = unrolled(hz, rows, corner);
        let best = unrolled.iter().enumerate().min_by(|a, b| a.1.uneven_db.total_cmp(&b.1.uneven_db)).map(|(i, _)| i).unwrap_or(0);
        results.push((verdict(&unrolled), best));
    }
    let clear: Vec<usize> = results.iter().filter_map(|(v, _)| if let Verdict::Clear { index, .. } = v { Some(*index) } else { None }).collect();
    if clear.len() == results.len() && clear.windows(2).all(|w| w[0] == w[1]) {
        let mut narrowest = (f64::INFINITY, 0);
        for (c, (v, _)) in results.iter().enumerate() {
            if let Verdict::Clear { better_db, .. } = v {
                if *better_db < narrowest.0 {
                    narrowest = (*better_db, c);
                }
            }
        }
        return (Verdict::Clear { index: clear[0], better_db: narrowest.0 }, Some(narrowest.1));
    }
    if clear.is_empty() {
        return (Verdict::NoClear, None);
    }
    let (from, to) = results.iter().fold((usize::MAX, 0), |(lo, hi), (_, best)| (lo.min(*best), hi.max(*best)));
    if from == to {
        // the same level is the flattest every time, but not clearly so under every roll-off: too close to call
        return (Verdict::NoClear, None);
    }
    (Verdict::Mic { from, to }, None)
}

fn verdict(rows: &[Row]) -> Verdict {
    let Some((best, _)) = rows.iter().enumerate().min_by(|a, b| a.1.uneven_db.total_cmp(&b.1.uneven_db)) else { return Verdict::NoClear };
    let mut better = f64::INFINITY;
    for other in rows.iter().enumerate().filter(|(i, _)| *i != best).map(|(_, r)| r) {
        let gap = other.uneven_db - rows[best].uneven_db;
        let margin = MIN_MARGIN_DB.max(rows[best].wobble.hypot(other.wobble));
        // the boundary is strict, like the rest of the measurement: a gap exactly as big as the wobble is not a win
        if gap.is_nan() || margin.is_nan() || gap <= margin {
            return Verdict::NoClear;
        }
        better = better.min(gap);
    }
    if better.is_finite() {
        Verdict::Clear { index: best, better_db: better }
    } else {
        Verdict::NoClear
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::measurement::{band_centres, Band};
    use crate::domain::Change;

    /// A curve of a room whose sub sits `bump` dB high below 90 Hz at the starting level, and `diff_low` dB moves it at this
    /// run's level. `snr` and `ci` are the same everywhere.
    fn curve(bump: f64, diff_low: f64, ci: f64, snr: f64) -> Curve {
        shaped(|hz| if hz < 90.0 { 1.0 } else { 0.0 }, bump, diff_low, ci, snr)
    }

    /// The same, with the sub's reach in each band given by `reach` (0 to 1) instead of a step at 90 Hz.
    fn shaped(reach: impl Fn(f64) -> f64, bump: f64, diff_low: f64, ci: f64, snr: f64) -> Curve {
        let bands = band_centres(48_000)
            .into_iter()
            .filter(|hz| *hz < 400.0)
            .map(|hz| {
                // a flat room reads as `-10 log10(hz/1000)` in raw band levels: room_db takes the slope out
                let flat = -10.0 * (hz / 1000.0).log10();
                let r = reach(hz);
                Band { hz, on_db: flat, off_db: flat + r * bump, diff_db: r * diff_low, null_db: 0.2, ci_db: ci, snr_db: snr }
            })
            .collect();
        Curve {
            bands,
            offset_db: 0.0,
            pairs: 3,
            secs: 8.0,
            vol: 20,
            mic: "Fake Mic".into(),
            mic_sr: 48_000,
            when: 1,
            change: Change::trueplay(),
            software: String::new(),
            room: String::new(),
            seat: String::new(),
            dials: Vec::new(), file: None,
        }
    }

    #[test]
    fn the_level_that_cancels_the_bump_wins_clearly() {
        // at +2 the low end sits 4 dB high; the run at 0 takes it down by 4 dB, the run at +4 takes it up by 3
        let runs = vec![(0, curve(4.0, -4.0, 0.4, 20.0)), (4, curve(4.0, 3.0, 0.4, 20.0))];
        let r = judge(2, &runs);
        assert!(r.hz.len() >= MIN_BANDS && r.hz.iter().all(|h| (49.0..=151.5).contains(h)), "{:?}", r.hz);
        assert_eq!(r.rows.iter().map(|x| (x.level, x.now)).collect::<Vec<_>>(), [(0, false), (2, true), (4, false)]);
        match r.verdict {
            Verdict::Clear { index, better_db } => {
                assert_eq!(r.rows[index].level, 0);
                assert!(better_db > MIN_MARGIN_DB, "{better_db}");
            }
            v => panic!("{v:?}"),
        }
        // the shape has the zone's average taken out
        for row in &r.rows {
            assert!(row.shape_db.iter().sum::<f64>().abs() < 1e-9);
        }
    }

    /// The same curve as heard by a microphone that rolls off below `corner` Hz (second order), the same at every level.
    fn rolled(corner: f64, mut c: Curve) -> Curve {
        for b in c.bands.iter_mut() {
            let m = roll_off_db(corner, b.hz);
            b.on_db += m;
            b.off_db += m;
        }
        c
    }

    /// Three smooth shelves falling from 50 to 150 Hz, and the step the other tests use.
    type Shelf = (&'static str, fn(f64) -> f64);

    fn shelves() -> Vec<Shelf> {
        fn t(hz: f64) -> f64 {
            ((hz / 50.0).log2() / 3f64.log2()).clamp(0.0, 1.0)
        }
        vec![
            ("straight", |hz| 1.0 - t(hz)),
            ("cosine", |hz| 0.5 * (1.0 + (std::f64::consts::PI * t(hz)).cos())),
            ("exponential", |hz| (-(hz - 50.0) / 35.0).exp()),
            ("step", |hz| if hz < 90.0 { 1.0 } else { 0.0 }),
        ]
    }

    /// Levels -8, -4, 4 and 8 against the starting level 0, in a room where the sub is `bump` dB too loud at 0, as heard by a
    /// microphone that rolls off from `corner` Hz.
    fn heard(reach: fn(f64) -> f64, bump: f64, corner: f64) -> Report {
        let runs: Vec<(i64, Curve)> = [-8i64, -4, 4, 8].iter().map(|&l| (l, rolled(corner, shaped(reach, bump, l as f64, 0.2, 20.0)))).collect();
        judge(0, &runs)
    }

    fn level_of(r: &Report, index: usize) -> i64 {
        r.rows[index].level
    }

    #[test]
    fn a_sub_8_db_too_loud_is_named_when_the_microphone_does_not_roll_off() {
        for (name, reach) in shelves() {
            let r = heard(reach, 8.0, 0.0);
            match r.verdict {
                Verdict::Clear { index, .. } => assert_eq!(level_of(&r, index), -8, "{name}"),
                v => panic!("{name}: {v:?}"),
            }
        }
    }

    #[test]
    fn a_sub_8_db_too_loud_behind_a_rolling_off_microphone_is_not_named_but_the_range_holds_the_right_level() {
        // the levels it lies between: from -8 (the sub is right) up to where the microphone's own roll-off would be cancelled
        for (name, reach) in shelves() {
            for corner in [60.0, 100.0, 150.0] {
                let r = heard(reach, 8.0, corner);
                match r.verdict {
                    Verdict::Mic { from, to } => {
                        let (lo, hi) = (level_of(&r, from), level_of(&r, to));
                        assert!(lo == -8 && hi > -8, "{name} at {corner} Hz: {lo}..{hi}");
                    }
                    v => panic!("{name} at {corner} Hz: {v:?}"),
                }
            }
        }
    }

    #[test]
    fn six_clear_verdicts_that_name_different_levels_are_not_a_winner() {
        // row k is a flat room as heard through a microphone that rolls off at corner k: under that corner it is the only
        // flat one, clearly, so every corner has a clear winner, and each names another level
        let hz: Vec<f64> = (0..13).map(|i| 50.0 * 2f64.powf(i as f64 / 11.0 * 1.585)).collect();
        let rows: Vec<Row> = ROLL_OFF_CORNERS_HZ
            .iter()
            .enumerate()
            .map(|(k, c)| {
                let raw: Vec<f64> = hz.iter().map(|h| roll_off_db(*c, *h)).collect();
                let mean = raw.iter().sum::<f64>() / raw.len() as f64;
                Row { level: k as i64, now: k == 0, shape_db: raw.iter().map(|x| x - mean).collect(), wobble_db: vec![0.01; hz.len()], uneven_db: 0.0, wobble: 0.01 }
            })
            .collect();
        for (k, corner) in ROLL_OFF_CORNERS_HZ.iter().enumerate() {
            assert!(matches!(verdict(&unrolled(&hz, &rows, *corner)), Verdict::Clear { index, .. } if index == k), "corner {corner}");
        }
        assert_eq!(verdict_over_roll_offs(&hz, &rows).0, Verdict::Mic { from: 0, to: 5 });
    }

    #[test]
    fn the_table_and_the_margin_come_from_the_same_roll_off() {
        for (name, reach) in shelves() {
            let r = heard(reach, 8.0, 0.0);
            let Verdict::Clear { index, better_db } = r.verdict else { panic!("{name}: {:?}", r.verdict) };
            let best = r.rows[index].uneven_db;
            let next = r.rows.iter().enumerate().filter(|(i, _)| *i != index).map(|(_, x)| x.uneven_db).fold(f64::INFINITY, f64::min);
            assert!((next - best - better_db).abs() < 1e-9, "{best} {next} {better_db}");
        }
    }

    #[test]
    fn a_flat_room_never_names_a_level_that_only_cancels_the_microphone() {
        for (name, reach) in shelves() {
            for corner in [0.0, 60.0, 100.0, 150.0] {
                let r = heard(reach, 0.0, corner);
                if let Verdict::Clear { index, .. } = r.verdict {
                    assert_eq!(level_of(&r, index), 0, "{name} at {corner} Hz named {}", level_of(&r, index));
                }
            }
        }
        // the roll-off of the old false winner: levels 4 apart, a microphone at 100 Hz
        let r = heard(shelves()[3].1, 0.0, 100.0);
        assert!(!matches!(r.verdict, Verdict::Clear { .. }), "{:?}", r.verdict);
    }

    #[test]
    fn the_range_is_a_microphone_that_is_3_db_down_at_150_hz_and_nothing_milder_than_none() {
        assert_eq!(ROLL_OFF_CORNERS_HZ[0], 0.0);
        assert_eq!(*ROLL_OFF_CORNERS_HZ.last().unwrap(), 150.0);
        assert_eq!(roll_off_db(0.0, 50.0), 0.0);
        assert!((roll_off_db(150.0, 150.0) + 3.01).abs() < 0.01);
        assert!((roll_off_db(150.0, 50.0) + 19.1).abs() < 0.1);
    }

    #[test]
    fn a_gap_inside_the_wobble_is_no_clear_winner() {
        // the same rooms, but the bands wobble by more than the difference between the levels
        let runs = vec![(0, curve(4.0, -4.0, 6.0, 20.0)), (4, curve(4.0, 3.0, 6.0, 20.0))];
        assert_eq!(judge(2, &runs).verdict, Verdict::NoClear);
    }

    #[test]
    fn a_gap_exactly_as_big_as_the_wobble_does_not_count() {
        let rows = |gap: f64, wobble: f64| {
            vec![
                Row { level: 0, now: false, shape_db: vec![], wobble_db: vec![], uneven_db: 1.0, wobble },
                Row { level: 2, now: true, shape_db: vec![], wobble_db: vec![], uneven_db: 1.0 + gap, wobble },
            ]
        };
        // wobble of both is 1.0 * sqrt(2)
        let w = 1.0;
        let exact = 2f64.sqrt() * w;
        assert_eq!(verdict(&rows(exact, w)), Verdict::NoClear);
        assert!(matches!(verdict(&rows(exact + 0.01, w)), Verdict::Clear { index: 0, .. }));
        // below the least gap we ever call a win
        assert_eq!(verdict(&rows(MIN_MARGIN_DB, 0.0)), Verdict::NoClear);
        assert!(matches!(verdict(&rows(MIN_MARGIN_DB + 0.01, 0.0)), Verdict::Clear { .. }));
    }

    #[test]
    fn the_best_level_has_to_beat_every_other_not_just_the_runner_up_it_chose() {
        let row = |level, uneven_db| Row { level, now: false, shape_db: vec![], wobble_db: vec![], uneven_db, wobble: 0.1 };
        // 0 beats +4 by a mile but is level with +2: no winner
        assert_eq!(verdict(&[row(0, 1.0), row(2, 1.2), row(4, 5.0)]), Verdict::NoClear);
        assert!(matches!(verdict(&[row(0, 1.0), row(2, 3.0), row(4, 5.0)]), Verdict::Clear { index: 0, .. }));
    }

    #[test]
    fn bands_the_microphone_barely_heard_are_left_out_and_too_few_is_said() {
        let runs = vec![(0, curve(4.0, -4.0, 0.4, 3.0)), (4, curve(4.0, 3.0, 0.4, 20.0))];
        let r = judge(2, &runs);
        assert_eq!(r.verdict, Verdict::TooFew);
        assert!(r.hz.is_empty(), "a band quiet in one run is out of all of them");
        assert_eq!(judge(2, &[]).verdict, Verdict::TooFew);
    }

    #[test]
    fn a_band_with_no_confidence_band_is_never_judged() {
        let mut loud = curve(4.0, -4.0, 0.4, 20.0);
        for b in loud.bands.iter_mut() {
            b.ci_db = f64::NAN;
        }
        let r = judge(2, &[(0, loud)]);
        assert_eq!(r.verdict, Verdict::TooFew);
    }

    #[test]
    fn only_the_meeting_zone_counts() {
        let r = judge(2, &[(0, curve(4.0, -4.0, 0.4, 20.0))]);
        assert!(r.hz.iter().all(|h| *h >= 49.0 && *h <= 152.0));
        assert!(r.hz.windows(2).all(|w| w[0] < w[1]), "in order");
    }
}
