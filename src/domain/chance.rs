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

/// A band that moved by more than this many times its own 95 % interval is a change on its own. A stray band can be that far
/// out only now and then, and then mostly when there are only two pairs of passes, where the interval is itself a guess from
/// two numbers. Worked out by running the program's own analysis on measurements in which nothing changed (3 second passes,
/// the shortest, and 6 second ones, with room noise on top; 1500 measurements for each of 2, 3 and 4 pairs): the three rules together claimed a
/// change in 4.3 % (2 pairs), 1.0 % (3 pairs) and 0.07 % (4 pairs) of the noisiest ones (room noise as loud as the sound), in
/// 1.1 %, 0.2 % and 0 % with less noise, and `compare` of two such runs in at most 0.07 %. So at most about 1 in 20, and the
/// limit only matters with two pairs. The test is `claims_without_a_change_in_1500_runs_of_each_kind` in `measurement.rs`.
pub const FAR_FACTOR: f64 = 5.0;

/// Did a band move by more than FAR_FACTOR times its own interval? `moved` is how far it moved (dB, no sign) and `wobble` its
/// 95 % interval (dB). A band with no interval to judge by is never far.
pub fn is_far(moved: f64, wobble: f64) -> bool {
    wobble.is_finite() && moved > FAR_FACTOR * wobble
}

/// One band as the summary sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moved {
    /// +1 for a band that rose by more than the noise, -1 for one that fell, 0 for one that did not count.
    pub sign: i8,
    /// It moved by more than FAR_FACTOR times its own interval.
    pub far: bool,
}

impl Moved {
    pub const NOT: Moved = Moved { sign: 0, far: false };
}

/// What a measurement's changed bands say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BandsChanged {
    /// No band changed.
    None,
    /// Some did, but too few to rule out luck: no three neighbours moved the same way, none far beyond its noise, and no more than luck gives with this many bands: no clear change.
    Chance,
    /// Neighbouring bands moved the same way, or a band moved far beyond its noise, or more bands moved than luck gives.
    Clear,
}

/// Read the bands in order of frequency. `total` is the number of bands that could be judged. A change is clear when RUN or
/// more neighbours moved the same way (they are not independent chances), or when one band moved far beyond its own noise
/// (FAR_FACTOR), or when more bands moved than luck gives (a binomial on BAND_LUCK, beyond ALPHA). The maths of each band stays
/// as it is; this only says whether the picture is more than luck. Returns how many bands moved, too. It is the one rule for
/// `measure`, `compare` and the window, so they cannot disagree. Without a change it calls a change in at most about one
/// measurement in twenty (see FAR_FACTOR).
pub fn bands_changed(bands: &[Moved], total: usize) -> (usize, BandsChanged) {
    let changed = bands.iter().filter(|b| b.sign != 0).count();
    if changed == 0 {
        return (0, BandsChanged::None);
    }
    let mut run = 0;
    let mut longest = 0;
    let mut last = 0;
    for b in bands {
        run = if b.sign != 0 && b.sign == last { run + 1 } else if b.sign != 0 { 1 } else { 0 };
        last = b.sign;
        longest = longest.max(run);
    }
    let far = bands.iter().any(|b| b.sign != 0 && b.far);
    let clear = longest >= RUN || far || beyond_luck(total, changed, BAND_LUCK);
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

    /// Bands in order with the given positions moved (+1, not far), the rest not.
    fn moved(n: usize, at: &[usize]) -> Vec<Moved> {
        (0..n).map(|i| if at.contains(&i) { Moved { sign: 1, far: false } } else { Moved::NOT }).collect()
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
        mixed[11].sign = -1;
        assert_eq!(bands_changed(&mixed, 60).1, BandsChanged::Chance);
        // very many bands, however spread out, are more than luck
        let many: Vec<usize> = (0..60).step_by(4).collect();
        assert_eq!(bands_changed(&moved(60, &many), 60).1, BandsChanged::Clear);
        // few bands: three of twelve spread out is more than luck, one of twelve is not
        assert_eq!(bands_changed(&moved(12, &[0, 4, 8]), 12).1, BandsChanged::Clear);
        assert_eq!(bands_changed(&moved(12, &[4]), 12).1, BandsChanged::Chance);
    }

    #[test]
    fn one_band_far_beyond_its_own_noise_is_a_change_and_one_just_short_of_it_is_not() {
        assert!(is_far(5.1, 1.0) && !is_far(5.0, 1.0) && !is_far(4.9, 1.0));
        assert!(!is_far(9.0, f64::NAN) && !is_far(f64::NAN, 1.0), "no interval, no judging");
        let mut bands = moved(60, &[30]);
        assert_eq!(bands_changed(&bands, 60), (1, BandsChanged::Chance));
        bands[30].far = true;
        assert_eq!(bands_changed(&bands, 60), (1, BandsChanged::Clear));
        // a far band that did not count as moved (sign 0) is nothing
        let mut none = moved(60, &[]);
        none[3].far = true;
        assert_eq!(bands_changed(&none, 60), (0, BandsChanged::None));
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
            let signs: Vec<Moved> = (0..60).map(|_| if next(&mut seed) < BAND_LUCK { Moved { sign: if next(&mut seed) < 0.5 { 1 } else { -1 }, far: false } } else { Moved::NOT }).collect();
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
            let mut signs: Vec<Moved> = (0..60).map(|_| if next(&mut seed) < BAND_LUCK { Moved { sign: if next(&mut seed) < 0.5 { 1 } else { -1 }, far: false } } else { Moved::NOT }).collect();
            let start = (next(&mut seed) * 57.0) as usize;
            for s in &mut signs[start..start + 3] {
                *s = Moved { sign: -1, far: false };
            }
            assert_eq!(bands_changed(&signs, 60).1, BandsChanged::Clear, "trial {trial}");
        }
    }
}
