//! The seat map: the same room measured at more than one seat, side by side.
//! Pure maths on saved curves, no files in here. Every pair of seats goes through `compare`, so a difference only
//! counts when it is bigger than the two measurements' own wobble (the confidence interval), and the overall level
//! (volume, microphone distance) is taken out first.

use std::collections::HashMap;

use super::compare::{band_key, compare, counts, software_same, Which, MIN_SNR_DB};
use super::measurement::{Band, Curve};
use super::now::clean_text;
use crate::i18n::msg;

/// A seat name is a short label, not a sentence.
pub const MAX_SEAT_CHARS: usize = 40;

/// The name as it is kept: one line, no hidden characters, single spaces. An error says what to type instead.
pub fn clean_name(raw: &str) -> Result<String, String> {
    let name = clean_text(raw).split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() || name.chars().count() > MAX_SEAT_CHARS {
        return Err(msg!("seat-bad-name", max = (MAX_SEAT_CHARS as i64), command = "sonostune measure --seat sofa"));
    }
    Ok(name)
}

/// Two names are the same seat when only their capitals differ.
fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// The newest Trueplay measurement of every seat, by name. `curves` is newest first. Only the room of the newest seat
/// measurement is used (a measurement that names no room goes along with it), so seats of two homes are never mixed.
/// The seats come in name order. The number is how many seats were left out for being in another room.
pub fn newest_per_seat(curves: Vec<Curve>) -> (Vec<Curve>, usize) {
    let mut seated = curves.into_iter().filter(|c| !c.seat.is_empty() && c.change.is_trueplay()).peekable();
    let room = seated.peek().map(|c| c.room.clone()).unwrap_or_default();
    let (mut kept, mut other): (Vec<Curve>, Vec<Curve>) = (Vec::new(), Vec::new());
    for c in seated {
        let here = c.room.is_empty() || room.is_empty() || c.room == room;
        let list = if here { &mut kept } else { &mut other };
        if !list.iter().any(|k| same(&k.seat, &c.seat)) {
            list.push(c);
        }
    }
    let left_out = other.iter().filter(|o| !kept.iter().any(|k| same(&k.seat, &o.seat))).count();
    kept.sort_by_key(|c| c.seat.to_lowercase());
    (kept, left_out)
}

/// One band across the seats.
#[derive(Clone, Debug)]
pub struct Row {
    pub hz: f64,
    /// The level per seat, in the order of `SeatMap::seats`, all on one scale: the same one the sentence about where the
    /// seats differ is worked out on. Each seat's overall level is taken out against the first seat.
    pub levels: Vec<f64>,
    /// Some pair of seats differs here by more than the bar (see `bar`).
    pub differs: bool,
}

/// Where two seats differ most.
#[derive(Clone, Debug, PartialEq)]
pub struct Widest {
    pub from_hz: f64,
    pub to_hz: f64,
    /// How much louder, always positive.
    pub db: f64,
    pub louder: String,
    pub quieter: String,
}

pub struct SeatMap {
    pub which: Which,
    /// Newest measurement per seat, in name order.
    pub seats: Vec<Curve>,
    /// Every band the seats have in common.
    pub rows: Vec<Row>,
    /// None when no pair of seats differs by more than the bar.
    pub widest: Option<Widest>,
    /// True when no band of any pair has a wobble to judge by (files from the first version): nothing can count.
    pub cannot_judge: bool,
    /// The seats have no band in common.
    pub nothing_in_common: bool,
    /// Bands too close to the room's noise to judge, in the worst pair.
    pub too_quiet: usize,
    /// Not every seat was measured with the same microphone (its name or its sample rate differs): a difference may be the microphone.
    pub mixed_mics: bool,
    /// Not every seat was measured with the same speaker software: a difference may be an update.
    pub mixed_software: bool,
}

/// How many times the wobble a difference has to be. With more pairs of seats there are more chances for one band to
/// stand out by luck, so the bar goes up a little: 1 for two seats, about 1.3 for three, 1.45 for four.
pub fn bar(pairs: usize) -> f64 {
    1.0 + 0.25 * (pairs.max(1) as f64).ln()
}

/// Put the seats side by side. Needs two or more; fewer gives an empty map with no rows.
pub fn seat_map(seats: Vec<Curve>, which: Which) -> SeatMap {
    let n = seats.len();
    let usable = |b: &&Band| b.hz.is_finite() && b.hz > 0.0;
    let maps: Vec<HashMap<i64, &Band>> = seats.iter().map(|c| c.bands.iter().filter(usable).map(|b| (band_key(b.hz), b)).collect()).collect();
    let mut keys: Vec<i64> = maps.first().map(|m| m.keys().copied().filter(|k| maps.iter().all(|m| m.contains_key(k))).collect()).unwrap_or_default();
    keys.sort_unstable();
    // every seat on the first seat's scale: its overall level against the first, worked out from the bands that can be trusted
    let offset: Vec<f64> = (0..n).map(|k| if k == 0 { 0.0 } else { Some(compare(&seats[0], &seats[k], which).overall_db).filter(|o| o.is_finite()).unwrap_or(0.0) }).collect();
    let levels: Vec<Vec<f64>> = (0..n).map(|k| keys.iter().map(|key| which.level(maps[k][key]) - offset[k]).collect()).collect();
    let hz: Vec<f64> = keys.iter().map(|key| maps.first().map_or(0.0, |m| m[key].hz)).collect();
    let pairs: Vec<(usize, usize)> = (0..n).flat_map(|i| (i + 1..n).map(move |j| (i, j))).collect();
    let bar = bar(pairs.len());
    // the difference of a pair in a band when it counts: bigger than the wobble times the bar, and the usual rule of compare
    let strict = |&(i, j): &(usize, usize), at: usize| -> Option<f64> {
        let (x, y) = (maps[i][&keys[at]], maps[j][&keys[at]]);
        let diff = levels[j][at] - levels[i][at];
        let wobble = x.ci_db.hypot(y.ci_db);
        (counts(diff, wobble, x.snr_db, y.snr_db) && diff.abs() > wobble * bar).then_some(diff)
    };
    let mut runs: Vec<(f64, f64, f64, usize, usize)> = Vec::new();
    for p in &pairs {
        let mut open: Option<(f64, f64, f64)> = None;
        for (at, &here) in hz.iter().enumerate() {
            match (strict(p, at), open) {
                (Some(d), Some((from, _, top))) if (d > 0.0) == (top > 0.0) => open = Some((from, here, if d.abs() > top.abs() { d } else { top })),
                (Some(d), shut) => {
                    runs.extend(shut.map(|(f, t, m)| (f, t, m, p.0, p.1)));
                    open = Some((here, here, d));
                }
                (None, shut) => {
                    runs.extend(shut.map(|(f, t, m)| (f, t, m, p.0, p.1)));
                    open = None;
                }
            }
        }
        runs.extend(open.map(|(f, t, m)| (f, t, m, p.0, p.1)));
    }
    let widest = runs.into_iter().max_by(|x, y| x.2.abs().total_cmp(&y.2.abs())).map(|(from_hz, to_hz, m, i, j)| {
        let (louder, quieter) = if m > 0.0 { (j, i) } else { (i, j) };
        Widest { from_hz, to_hz, db: m.abs(), louder: seats[louder].seat.clone(), quieter: seats[quieter].seat.clone() }
    });
    let rows: Vec<Row> = (0..keys.len()).map(|at| Row { hz: hz[at], levels: levels.iter().map(|l| l[at]).collect(), differs: pairs.iter().any(|p| strict(p, at).is_some()) }).collect();
    let cannot_judge = !pairs.is_empty() && !keys.is_empty() && pairs.iter().all(|&(i, j)| keys.iter().all(|k| !maps[i][k].ci_db.hypot(maps[j][k].ci_db).is_finite()));
    let too_quiet = pairs.iter().map(|&(i, j)| keys.iter().filter(|k| !(maps[i][k].snr_db >= MIN_SNR_DB && maps[j][k].snr_db >= MIN_SNR_DB)).count()).max().unwrap_or(0);
    let nothing_in_common = n >= 2 && keys.is_empty();
    let mixed_mics = seats.iter().any(|c| c.mic != seats[0].mic || c.mic_sr != seats[0].mic_sr);
    let named: Vec<&str> = seats.iter().map(|c| c.software.as_str()).filter(|s| !s.is_empty()).collect();
    let mixed_software = named.iter().any(|s| !software_same(s, named[0]));
    SeatMap { which, seats, rows, widest, cannot_judge, nothing_in_common, too_quiet, mixed_mics, mixed_software }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::measurement::Band;

    /// A flat room except `bump_db` at 200 Hz, with the given wobble in every band.
    fn seat(name: &str, when: u64, bump_db: f64, ci_db: f64) -> Curve {
        let band = |hz: f64, level: f64| {
            let raw = level - 10.0 * (hz / 1000.0).log10();
            Band { hz, on_db: raw, off_db: raw, diff_db: 0.0, null_db: 0.3, ci_db, snr_db: 20.0 }
        };
        let bands = [(63.0, 0.0), (100.0, 0.0), (160.0, 0.0), (200.0, bump_db), (250.0, bump_db), (400.0, 0.0), (800.0, 0.0), (1600.0, 0.0)];
        Curve {
            bands: bands.iter().map(|&(hz, l)| band(hz, l)).collect(),
            offset_db: 0.0,
            pairs: 3,
            secs: 10.0,
            vol: 12,
            mic: "Fake Mic".into(),
            mic_sr: 48_000,
            when,
            change: crate::domain::Change::trueplay(),
            software: String::new(),
            room: "R".into(),
            seat: name.into(),
            dials: Vec::new(), file: None,
        }
    }

    #[test]
    fn names_are_one_clean_line_and_not_empty_or_long() {
        assert_eq!(clean_name("  Sofa \n left\u{202e} ").unwrap(), "Sofa left");
        assert!(clean_name("   ").unwrap_err().contains("sonostune measure --seat"));
        assert!(clean_name(&"x".repeat(MAX_SEAT_CHARS)).is_ok());
        assert!(clean_name(&"x".repeat(MAX_SEAT_CHARS + 1)).is_err());
    }

    #[test]
    fn the_newest_measurement_of_a_seat_wins_whatever_the_capitals() {
        let (kept, out) = newest_per_seat(vec![seat("sofa", 30, 0.0, 0.3), seat("Desk", 20, 0.0, 0.3), seat("Sofa", 10, 6.0, 0.3)]);
        assert_eq!(out, 0);
        assert_eq!(kept.iter().map(|c| (c.seat.as_str(), c.when)).collect::<Vec<_>>(), vec![("Desk", 20), ("sofa", 30)]);
    }

    #[test]
    fn a_measurement_without_a_seat_or_of_another_setting_is_not_a_seat() {
        let other = Curve { change: crate::domain::Change::levels(crate::domain::Setting::Sub, 0, 4).unwrap(), ..seat("sub", 30, 0.0, 0.3) };
        let (kept, _) = newest_per_seat(vec![other, seat("", 20, 0.0, 0.3), seat("Desk", 10, 0.0, 0.3)]);
        assert_eq!(kept.len(), 1);
    }

    #[test]
    fn seats_of_another_room_are_left_out_and_counted() {
        let away = Curve { room: "OTHER".into(), ..seat("Cabin", 10, 0.0, 0.3) };
        let (kept, out) = newest_per_seat(vec![seat("Sofa", 30, 0.0, 0.3), away, seat("Desk", 20, 0.0, 0.3)]);
        assert_eq!((kept.len(), out), (2, 1));
        // a seat with no room (an old file) goes along
        let (kept, out) = newest_per_seat(vec![seat("Sofa", 30, 0.0, 0.3), Curve { room: String::new(), ..seat("Desk", 20, 0.0, 0.3) }]);
        assert_eq!((kept.len(), out), (2, 0));
    }

    #[test]
    fn the_widest_difference_names_the_range_and_the_seats() {
        let map = seat_map(vec![seat("Desk", 1, 0.0, 0.3), seat("Sofa", 2, 6.0, 0.3)], Which::TrueplayOn);
        let w = map.widest.expect("a 6 dB bump is far above the wobble");
        assert_eq!((w.from_hz, w.to_hz, w.louder.as_str(), w.quieter.as_str()), (200.0, 250.0, "Sofa", "Desk"));
        assert!((w.db - 6.0).abs() < 1.5, "{}", w.db);
        // every seat has its level in every row, and the bump rows are marked
        assert!(map.rows.iter().all(|r| r.levels.len() == 2));
        assert!(map.rows.iter().any(|r| r.differs && r.hz == 200.0));
        assert!(!map.rows.iter().any(|r| r.differs && r.hz == 1600.0));
    }

    #[test]
    fn a_difference_inside_the_wobble_is_not_claimed() {
        // 1 dB apart, but each seat wobbles by 2 dB: nothing can be said
        let map = seat_map(vec![seat("Desk", 1, 0.0, 2.0), seat("Sofa", 2, 1.0, 2.0)], Which::TrueplayOn);
        assert_eq!(map.widest, None);
        assert!(map.rows.iter().all(|r| !r.differs));
    }

    #[test]
    fn a_gap_inside_the_wobble_is_not_claimed_and_a_clear_one_is() {
        // the wobbles combine to 0.5 dB (0.3 and 0.4)
        let gap = |db: f64| seat_map(vec![seat("Desk", 1, 0.0, 0.3), seat("Sofa", 2, db, 0.4)], Which::TrueplayOn).widest;
        assert!(gap(0.4).is_none());
        assert!(gap(3.0).is_some());
    }

    #[test]
    fn more_seats_raise_the_bar_a_little() {
        assert_eq!(bar(1), 1.0);
        assert!(bar(3) > 1.2 && bar(3) < 1.35 && bar(6) > bar(3));
        // a bump of 0.8 dB with a wobble of 0.5 (0.71 together) clears the bar for two seats (1.0) but not for four (1.45)
        let two = seat_map(vec![seat("A", 1, 0.0, 0.5), seat("B", 2, 0.9, 0.5)], Which::TrueplayOn);
        assert!(two.widest.is_some(), "two seats: clear of the wobble");
        let four = seat_map(vec![seat("A", 1, 0.0, 0.5), seat("B", 2, 0.9, 0.5), seat("C", 3, 0.0, 0.5), seat("D", 4, 0.0, 0.5)], Which::TrueplayOn);
        assert!(four.widest.is_none(), "four seats: the same gap is inside the higher bar");
    }

    #[test]
    fn the_levels_and_the_sentence_are_on_the_same_scale() {
        // the third seat is 3 dB louder overall and 6 dB louder at 200 and 250 Hz: levels differ by what the sentence says
        let loud = Curve { bands: seat("C", 3, 6.0, 0.3).bands.into_iter().map(|b| Band { on_db: b.on_db + 3.0, off_db: b.off_db + 3.0, ..b }).collect(), ..seat("C", 3, 6.0, 0.3) };
        let map = seat_map(vec![seat("A", 1, 0.0, 0.3), seat("B", 2, 0.0, 0.3), loud], Which::TrueplayOn);
        let w = map.widest.clone().unwrap();
        let row = map.rows.iter().find(|r| r.hz == 200.0).unwrap();
        let shown = row.levels[2] - row.levels[0];
        assert!((shown - w.db).abs() < 0.01, "table says {shown}, sentence says {}", w.db);
        let flat = map.rows.iter().find(|r| r.hz == 1600.0).unwrap();
        assert!((flat.levels[2] - flat.levels[0]).abs() < 0.01, "the overall 3 dB is taken out");
    }

    #[test]
    fn another_microphone_or_other_software_is_flagged() {
        let same = seat_map(vec![seat("A", 1, 0.0, 0.3), seat("B", 2, 0.0, 0.3)], Which::TrueplayOn);
        assert!(!same.mixed_mics && !same.mixed_software);
        let other_mic = Curve { mic: "Headset".into(), ..seat("B", 2, 0.0, 0.3) };
        assert!(seat_map(vec![seat("A", 1, 0.0, 0.3), other_mic], Which::TrueplayOn).mixed_mics);
        let other_rate = Curve { mic_sr: 44_100, ..seat("B", 2, 0.0, 0.3) };
        assert!(seat_map(vec![seat("A", 1, 0.0, 0.3), other_rate], Which::TrueplayOn).mixed_mics);
        let (a, b) = (Curve { software: "98.1-83231 (16.2)".into(), ..seat("A", 1, 0.0, 0.3) }, Curve { software: "98.1-83231".into(), ..seat("B", 2, 0.0, 0.3) });
        assert!(!seat_map(vec![a.clone(), b], Which::TrueplayOn).mixed_software, "the same build is the same software");
        let c = Curve { software: "99.9-12345".into(), ..seat("B", 2, 0.0, 0.3) };
        assert!(seat_map(vec![a.clone(), c], Which::TrueplayOn).mixed_software);
        // an old file that does not say is not a different version
        assert!(!seat_map(vec![a, seat("B", 2, 0.0, 0.3)], Which::TrueplayOn).mixed_software);
    }

    #[test]
    fn seats_with_no_band_in_common_say_so() {
        let far = Curve { bands: vec![Band { hz: 5000.0, on_db: -30.0, off_db: -30.0, diff_db: 0.0, null_db: 0.3, ci_db: 0.3, snr_db: 20.0 }], ..seat("B", 2, 0.0, 0.3) };
        let map = seat_map(vec![seat("A", 1, 0.0, 0.3), far], Which::TrueplayOn);
        assert!(map.nothing_in_common && map.widest.is_none() && map.rows.is_empty());
    }

    #[test]
    fn bands_too_close_to_the_noise_cannot_count() {
        let quiet = |name: &str, when| Curve { bands: seat(name, when, 8.0, 0.3).bands.into_iter().map(|b| Band { snr_db: 2.0, ..b }).collect(), ..seat(name, when, 8.0, 0.3) };
        let map = seat_map(vec![seat("A", 1, 0.0, 0.3), quiet("B", 2)], Which::TrueplayOn);
        assert_eq!(map.widest, None);
        assert_eq!(map.too_quiet, map.rows.len());
    }

    #[test]
    fn three_seats_report_the_biggest_pair() {
        let map = seat_map(vec![seat("A", 1, 0.0, 0.3), seat("B", 2, 3.0, 0.3), seat("C", 3, 8.0, 0.3)], Which::TrueplayOn);
        let w = map.widest.unwrap();
        assert_eq!((w.louder.as_str(), w.quieter.as_str()), ("C", "A"));
        assert!(map.rows.iter().all(|r| r.levels.len() == 3));
    }

    #[test]
    fn files_without_a_wobble_cannot_be_judged() {
        let map = seat_map(vec![seat("A", 1, 0.0, f64::NAN), seat("B", 2, 8.0, f64::NAN)], Which::TrueplayOn);
        assert!(map.cannot_judge);
        assert_eq!(map.widest, None);
    }
}
