//! What luck can do: the chance of seeing at least this many hits when each try hits by luck alone. A plain binomial
//! sum, no speaker and no microphone. The measurement and the blind test use it to say when a result can be luck.

/// A result is called more than luck when luck alone would give it less often than this.
pub const ALPHA: f64 = 0.05;

/// The chance of this many hits or more out of `n` tries, when each try hits with chance `p` by luck alone.
pub fn at_least(n: usize, k: usize, p: f64) -> f64 {
    if k == 0 {
        return 1.0;
    }
    if k > n || !p.is_finite() || p <= 0.0 {
        return 0.0;
    }
    if p >= 1.0 {
        return 1.0;
    }
    // each term from the one before: C(n, j + 1) p^(j + 1) q^(n - j - 1) = C(n, j) p^j q^(n - j) * (n - j) / (j + 1) * p / q
    let q = 1.0 - p;
    let mut term = q.powi(n as i32);
    let mut sum = 0.0;
    for j in 0..=n {
        if j >= k {
            sum += term;
        }
        term *= (n - j) as f64 / (j + 1) as f64 * p / q;
    }
    sum.min(1.0)
}

/// Is this many hits or more at ALPHA or rarer under luck alone? The boundary is strict: a result exactly as rare as
/// ALPHA is still called luck.
pub fn beyond_luck(n: usize, k: usize, p: f64) -> bool {
    at_least(n, k, p) < ALPHA - 1e-12
}

/// Each band of a measurement has a 95 % interval, so by luck alone about one band in twenty looks changed. That is the
/// conservative end: measured on silent rooms the rate is 1 to 3 per cent.
pub const BAND_LUCK: f64 = 0.05;

/// The shortest run of neighbouring bands that moved the same way which is taken as a change however few bands that is: one
/// stray band is luck, three in a row (half an octave) are a bump. See `bands_changed`.
pub const RUN: usize = 3;

/// What a measurement's changed bands say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BandsChanged {
    /// No band changed.
    None,
    /// Some did, but spread out and not more than luck gives with this many bands: no clear change.
    Chance,
    /// Neighbouring bands moved the same way, or more bands moved than luck gives.
    Clear,
}

/// Read the bands in order of frequency: `signs` is +1 for a band that rose by more than the noise, -1 for one that fell and 0
/// for one that did not count. `total` is the number of bands that could be judged. A change is clear when RUN or more
/// neighbours moved the same way (they are not independent chances), or when more bands moved than luck gives (a binomial on
/// BAND_LUCK, beyond ALPHA). The maths of each band stays as it is; this only says whether the picture is more than luck.
/// Returns how many bands moved, too. Without a change this calls a change in about one measurement in twenty or fewer.
pub fn bands_changed(signs: &[i8], total: usize) -> (usize, BandsChanged) {
    let changed = signs.iter().filter(|s| **s != 0).count();
    if changed == 0 {
        return (0, BandsChanged::None);
    }
    let mut run = 0;
    let mut longest = 0;
    let mut last = 0;
    for &s in signs {
        run = if s != 0 && s == last { run + 1 } else if s != 0 { 1 } else { 0 };
        last = s;
        longest = longest.max(run);
    }
    let clear = longest >= RUN || beyond_luck(total, changed, BAND_LUCK);
    (changed, if clear { BandsChanged::Clear } else { BandsChanged::Chance })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sums_match_known_values() {
        assert!((at_least(5, 5, 0.5) - 1.0 / 32.0).abs() < 1e-12);
        assert!((at_least(5, 4, 0.5) - 6.0 / 32.0).abs() < 1e-12);
        assert!((at_least(5, 3, 0.5) - 16.0 / 32.0).abs() < 1e-12);
        assert!((at_least(10, 0, 0.3) - 1.0).abs() < 1e-12);
        assert!((at_least(1, 1, 0.05) - 0.05).abs() < 1e-12);
        assert_eq!(at_least(4, 5, 0.5), 0.0);
        // all the hits together are everything
        let total: f64 = (0..=7).map(|k| at_least(7, k, 0.3) - at_least(7, k + 1, 0.3)).sum();
        assert!((total - 1.0).abs() < 1e-12);
    }

    #[test]
    fn five_of_five_is_hardly_luck_and_three_of_five_can_be() {
        assert!(beyond_luck(5, 5, 0.5));
        assert!(!beyond_luck(5, 4, 0.5));
        assert!(!beyond_luck(5, 3, 0.5));
        assert!(beyond_luck(10, 9, 0.5));
        assert!(!beyond_luck(10, 8, 0.5));
    }

    #[test]
    fn the_boundary_is_strict() {
        // one band in one, at 5 %: exactly as rare as the limit, so still luck
        assert!(!beyond_luck(1, 1, 0.05));
        assert!(beyond_luck(2, 2, 0.05));
    }

    /// Bands in order with the given positions moved (+1), the rest not.
    fn moved(n: usize, at: &[usize]) -> Vec<i8> {
        (0..n).map(|i| if at.contains(&i) { 1 } else { 0 }).collect()
    }

    #[test]
    fn stray_bands_are_chance_and_neighbours_that_move_together_are_not() {
        assert_eq!(bands_changed(&moved(60, &[]), 60), (0, BandsChanged::None));
        // up to a handful of bands spread out over sixty: luck
        for at in [vec![5], vec![5, 20], vec![5, 20, 40], vec![3, 9, 15, 21, 27], vec![3, 9, 15, 21, 27, 33]] {
            assert_eq!(bands_changed(&moved(60, &at), 60).1, BandsChanged::Chance, "{at:?}");
        }
        // three neighbours: a bump, even though that is only three bands of sixty
        for start in [0, 7, 30, 57] {
            let at = [start, start + 1, start + 2];
            assert_eq!(bands_changed(&moved(60, &at), 60), (3, BandsChanged::Clear), "{at:?}");
        }
        // two neighbours are not enough, and a gap breaks the run
        assert_eq!(bands_changed(&moved(60, &[10, 11]), 60).1, BandsChanged::Chance);
        assert_eq!(bands_changed(&moved(60, &[10, 11, 13]), 60).1, BandsChanged::Chance);
        // neighbours that moved opposite ways are not a run
        let mut mixed = moved(60, &[10, 11, 12]);
        mixed[11] = -1;
        assert_eq!(bands_changed(&mixed, 60).1, BandsChanged::Chance);
        // very many bands, however spread out, are more than luck
        let many: Vec<usize> = (0..60).step_by(4).collect();
        assert_eq!(bands_changed(&moved(60, &many), 60).1, BandsChanged::Clear);
        // few bands: three of twelve spread out is more than luck, one of twelve is not
        assert_eq!(bands_changed(&moved(12, &[0, 4, 8]), 12).1, BandsChanged::Clear);
        assert_eq!(bands_changed(&moved(12, &[4]), 12).1, BandsChanged::Chance);
    }

    /// A small fixed-seed generator.
    fn next(s: &mut u64) -> f64 {
        *s ^= *s << 13;
        *s ^= *s >> 7;
        *s ^= *s << 17;
        (*s >> 11) as f64 / (1u64 << 53) as f64
    }

    #[test]
    fn without_a_change_a_change_is_claimed_in_about_one_measurement_in_twenty_at_most() {
        // each of 60 bands looks changed with the 5 % that a 95 % interval leaves, in either direction
        let mut seed = 0x2545_F491_4F6C_DD1D;
        let trials = 20_000;
        let mut claimed = 0;
        for _ in 0..trials {
            let signs: Vec<i8> = (0..60).map(|_| if next(&mut seed) < BAND_LUCK { if next(&mut seed) < 0.5 { 1 } else { -1 } } else { 0 }).collect();
            if bands_changed(&signs, 60).1 == BandsChanged::Clear {
                claimed += 1;
            }
        }
        let rate = claimed as f64 / trials as f64;
        assert!(rate <= 0.055, "{claimed} of {trials} claimed a change with none there: {rate:.4}");
        // and the rate is not so low that the rule never fires
        assert!(rate > 0.01, "{rate:.4}");
    }

    #[test]
    fn a_real_bump_of_three_neighbouring_bands_is_reported_among_the_chance_of_the_others() {
        let mut seed = 0x9E37_79B9_7F4A_7C15;
        for trial in 0..2_000 {
            let mut signs: Vec<i8> = (0..60).map(|_| if next(&mut seed) < BAND_LUCK { if next(&mut seed) < 0.5 { 1 } else { -1 } } else { 0 }).collect();
            let start = (next(&mut seed) * 57.0) as usize;
            for s in &mut signs[start..start + 3] {
                *s = -1;
            }
            assert_eq!(bands_changed(&signs, 60).1, BandsChanged::Clear, "trial {trial}");
        }
    }
}
