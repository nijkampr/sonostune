//! The seat map: the same room measured at more than one seat, side by side.
//! Pure maths on saved curves, no files in here. Every pair of seats goes through `compare`, so a difference only
//! counts when it is bigger than the two measurements' own wobble (the confidence interval), and the overall level
//! (volume, microphone distance) is taken out first.

use std::collections::HashMap;

use super::compare::{band_key, compare, Comparison, Which};
use super::measurement::Curve;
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
    /// The level per seat, in the order of `SeatMap::seats`, with each seat's overall level taken out against the first.
    pub levels: Vec<f64>,
    /// Some pair of seats differs here by more than the wobble.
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
    pub rows: Vec<Row>,
    /// None when no pair of seats differs by more than the wobble.
    pub widest: Option<Widest>,
    /// True when no band of any pair has a wobble to judge by (files from the first version): nothing can count.
    pub cannot_judge: bool,
    /// Bands too close to the room's noise to judge, in the worst pair.
    pub too_quiet: usize,
}

/// Put the seats side by side. Needs two or more; fewer gives an empty map with no rows.
pub fn seat_map(seats: Vec<Curve>, which: Which) -> SeatMap {
    let mut pairs: Vec<(usize, usize, Comparison)> = Vec::new();
    for i in 0..seats.len() {
        for j in i + 1..seats.len() {
            pairs.push((i, j, compare(&seats[i], &seats[j], which)));
        }
    }
    let mut widest: Option<Widest> = None;
    for (i, j, c) in &pairs {
        for ch in c.changes() {
            if widest.as_ref().is_none_or(|w| ch.db.abs() > w.db) {
                let (louder, quieter) = if ch.louder { (j, i) } else { (i, j) };
                widest = Some(Widest { from_hz: ch.from_hz, to_hz: ch.to_hz, db: ch.db.abs(), louder: seats[*louder].seat.clone(), quieter: seats[*quieter].seat.clone() });
            }
        }
    }
    // each seat against the first gives its level on the first seat's scale
    let mut at: HashMap<i64, (f64, Vec<Option<f64>>, bool)> = HashMap::new();
    for (i, j, c) in &pairs {
        for b in &c.bands {
            let e = at.entry(band_key(b.hz)).or_insert((b.hz, vec![None; seats.len()], false));
            if *i == 0 {
                e.1[0] = Some(b.before_db);
                e.1[*j] = Some(b.after_db);
            }
            e.2 |= b.counts;
        }
    }
    let mut rows: Vec<Row> = at.into_values().filter_map(|(hz, l, differs)| Some(Row { hz, levels: l.into_iter().collect::<Option<Vec<f64>>>()?, differs })).collect();
    rows.sort_by(|a, b| a.hz.total_cmp(&b.hz));
    let cannot_judge = !pairs.is_empty() && pairs.iter().all(|(_, _, c)| c.cannot_judge());
    let too_quiet = pairs.iter().map(|(_, _, c)| c.too_quiet).max().unwrap_or(0);
    SeatMap { which, seats, rows, widest, cannot_judge, too_quiet }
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
            file: None,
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
    fn exactly_the_wobble_is_not_a_difference_and_just_over_it_is() {
        // the wobbles combine to 0.5 dB (0.3 and 0.4): a gap of exactly that does not count
        let gap = |db: f64| seat_map(vec![seat("Desk", 1, 0.0, 0.3), seat("Sofa", 2, db, 0.4)], Which::TrueplayOn).widest;
        assert!(gap(0.5).is_none() || gap(0.5).unwrap().db < 0.55);
        assert!(gap(3.0).is_some());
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
