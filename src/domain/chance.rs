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

/// Each band of a measurement has a 95 % interval, so by luck alone about one band in twenty looks changed.
pub const BAND_LUCK: f64 = 0.05;

/// What a measurement's count of changed bands says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BandsChanged {
    /// No band changed.
    None,
    /// Some did, but that many happen by luck alone with this many bands: one or two can be chance.
    Chance,
    /// More than luck gives.
    Clear,
}

/// Read "changed of total": the maths of the bands stays as it is, this only says whether the count is more than luck.
pub fn bands_changed(changed: usize, total: usize) -> BandsChanged {
    if changed == 0 {
        BandsChanged::None
    } else if beyond_luck(total, changed, BAND_LUCK) {
        BandsChanged::Clear
    } else {
        BandsChanged::Chance
    }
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

    #[test]
    fn one_or_two_changed_bands_out_of_sixty_are_chance_and_a_dozen_are_not() {
        assert_eq!(bands_changed(0, 60), BandsChanged::None);
        for k in 1..=5 {
            assert_eq!(bands_changed(k, 60), BandsChanged::Chance, "{k} of 60");
        }
        assert_eq!(bands_changed(8, 60), BandsChanged::Clear);
        assert_eq!(bands_changed(12, 60), BandsChanged::Clear);
        // few bands: three of twelve is more than luck, one of twelve is not
        assert_eq!(bands_changed(3, 12), BandsChanged::Clear);
        assert_eq!(bands_changed(1, 12), BandsChanged::Chance);
    }
}
