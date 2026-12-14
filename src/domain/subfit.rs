//! Which sub level is flattest where the sub and the bar meet. Pure maths on measured curves: no speaker, no microphone.
//!
//! Each step is one measurement of the room with the sub at its current level (the baseline, `off_db`) and at one other
//! level (`diff_db` louder or quieter than the baseline, with its own confidence band). Levels from separate runs are
//! never compared raw: they drift between runs. Every candidate is the one baseline plus the difference its own run saw.
//!
//! The microphone is not to be trusted in this range (a laptop or phone microphone rolls off in the bass, the same at every
//! level), and a roll-off is a slope. A level is judged on what is left when the average and the slope of the zone are taken
//! out, so a level cannot win by cancelling the microphone's roll-off.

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

/// One sub level in the result.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub level: i64,
    /// The level the sub was at when we started.
    pub now: bool,
    /// The response in each band of the zone, the zone's own average and slope taken out (dB).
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
    /// The differences are inside what the measurement can tell apart.
    NoClear,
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

    // The shape of a level: its average and its overall slope (against the octave) taken out, and what is left is how
    // uneven it is. The microphone of a computer or phone rolls off in this range, the same at every level, and it reads as
    // a slope. A slope is not the microphone's to tell, so it is not judged: a level wins by its bumps and dips.
    let octave: Vec<f64> = hz.iter().map(|h| h.log2()).collect();
    let spread = |xs: &[f64]| -> (Vec<f64>, f64) {
        let n = xs.len().max(1) as f64;
        let (mean_x, mean_y) = (octave.iter().sum::<f64>() / n, xs.iter().sum::<f64>() / n);
        let (mut sxy, mut sxx) = (0.0, 0.0);
        for (x, y) in octave.iter().zip(xs) {
            sxy += (x - mean_x) * (y - mean_y);
            sxx += (x - mean_x) * (x - mean_x);
        }
        let slope = if sxx > 0.0 { sxy / sxx } else { 0.0 };
        let shape: Vec<f64> = octave.iter().zip(xs).map(|(x, y)| y - mean_y - slope * (x - mean_x)).collect();
        let sd = (shape.iter().map(|d| d * d).sum::<f64>() / n).sqrt();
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
    let verdict = if hz.len() < MIN_BANDS { Verdict::TooFew } else { verdict(&rows) };
    Report { hz, rows, verdict }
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
        let bands = band_centres(48_000)
            .into_iter()
            .filter(|hz| *hz < 400.0)
            .map(|hz| {
                // a flat room reads as `-10 log10(hz/1000)` in raw band levels: room_db takes the slope out
                let flat = -10.0 * (hz / 1000.0).log10();
                let low = hz < 90.0;
                Band { hz, on_db: flat, off_db: flat + if low { bump } else { 0.0 }, diff_db: if low { diff_low } else { 0.0 }, null_db: 0.2, ci_db: ci, snr_db: snr }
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
            let m = -10.0 * (1.0 + (corner / b.hz).powi(4)).log10();
            b.on_db += m;
            b.off_db += m;
        }
        c
    }

    #[test]
    fn a_level_that_only_cancels_the_microphones_roll_off_is_not_a_winner() {
        // a flat room at the starting level (0); the other levels are 4 dB apart, each moving the bass 4 dB per step
        let steps = [-8, -4, 4, 8];
        for corner in [60.0, 100.0, 150.0] {
            let runs: Vec<(i64, Curve)> = steps.iter().map(|&l| (l, rolled(corner, curve(0.0, l as f64, 0.2, 20.0)))).collect();
            let v = judge(0, &runs).verdict;
            assert!(!matches!(v, Verdict::Clear { index, .. } if judge(0, &runs).rows[index].level != 0), "corner {corner}: {v:?}");
        }
    }

    #[test]
    fn a_real_difference_is_still_found_through_a_rolled_off_microphone() {
        // the sub sits 8 dB high at the starting level; at -8 it is right. The microphone rolls off, and still -8 wins.
        let steps = [-8, -4, 4, 8];
        for corner in [0.0, 60.0, 100.0] {
            let make = |l: i64| {
                let c = curve(8.0, l as f64, 0.2, 20.0);
                if corner > 0.0 { rolled(corner, c) } else { c }
            };
            let runs: Vec<(i64, Curve)> = steps.iter().map(|&l| (l, make(l))).collect();
            let r = judge(0, &runs);
            match r.verdict {
                Verdict::Clear { index, .. } => assert_eq!(r.rows[index].level, -8, "corner {corner}"),
                v => panic!("corner {corner}: {v:?}"),
            }
        }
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
