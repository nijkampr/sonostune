//! The seat map as a use case: read the saved measurements and put the seats side by side.
//! Reads saved files only: it never touches a speaker or the microphone, so it can't make any noise.

use super::ports::CurveStore;
use crate::domain::compare::Which;
use crate::domain::seats::{newest_per_seat, seat_map, SeatMap};
use crate::i18n::msg;
use crate::R;

/// How many saved seat measurements are read at most (a seat measured again leaves older ones behind).
const MAX_SEAT_FILES: usize = 100;

pub struct Seats {
    pub map: SeatMap,
    /// Newer saved files that were skipped because they couldn't be read.
    pub skipped: Vec<String>,
    /// How many seats were left out because they were measured in another room.
    pub other_room: usize,
}

/// The newest measurement of every seat, compared. Fewer than two seats is an error that says how to measure the next.
pub fn seats(store: &dyn CurveStore, which: Which) -> R<Seats> {
    // only seat measurements are asked for, so other measurements can't push seats out
    let (found, skipped) = store.recent_where(&|c| !c.seat.is_empty() && c.change.is_trueplay(), MAX_SEAT_FILES);
    let (kept, other_room) = newest_per_seat(found);
    if kept.len() < 2 {
        let skips: String = skipped.iter().map(|s| format!("{s}\n")).collect();
        return Err(msg!("seats-need-two", skips = skips, count = (kept.len() as i64), command = "sonostune measure --seat sofa").into());
    }
    Ok(Seats { map: seat_map(kept, which), skipped, other_room })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::MemStore;
    use crate::domain::measurement::{Band, Curve};

    fn seat(name: &str, when: u64, bump_db: f64) -> Curve {
        let band = |hz: f64, level: f64| {
            let raw = level - 10.0 * (hz / 1000.0).log10();
            Band { hz, on_db: raw, off_db: raw, diff_db: 0.0, null_db: 0.3, ci_db: 0.4, snr_db: 20.0 }
        };
        let bands = [(63.0, 0.0), (100.0, 0.0), (200.0, bump_db), (400.0, 0.0), (800.0, 0.0), (1600.0, 0.0)];
        Curve { bands: bands.iter().map(|&(hz, l)| band(hz, l)).collect(), offset_db: 0.0, pairs: 3, secs: 10.0, vol: 12, mic: "Fake Mic".into(), mic_sr: 48_000, when, change: crate::domain::Change::trueplay(), software: String::new(), room: "R".into(), seat: name.into(), dials: Vec::new(), file: None }
    }

    fn put(store: &MemStore, c: Curve) {
        store.save_curve(&c).unwrap();
    }

    #[test]
    fn two_seats_are_compared_from_saved_files_only() {
        let store = MemStore::default();
        put(&store, seat("Desk", 1, 0.0));
        put(&store, seat("Sofa", 2, 6.0));
        let s = seats(&store, Which::TrueplayOn).unwrap();
        assert_eq!(s.map.seats.len(), 2);
        let w = s.map.widest.unwrap();
        assert_eq!((w.louder.as_str(), w.quieter.as_str()), ("Sofa", "Desk"));
    }

    #[test]
    fn a_seat_measured_again_later_replaces_the_old_one() {
        let store = MemStore::default();
        put(&store, seat("Desk", 1, 0.0));
        put(&store, seat("Sofa", 2, 6.0));
        // the sofa is measured again after moving the cushion: now it matches the desk
        put(&store, seat("sofa", 3, 0.0));
        let s = seats(&store, Which::TrueplayOn).unwrap();
        assert_eq!(s.map.seats.iter().map(|c| c.when).collect::<Vec<_>>(), vec![1, 3]);
        assert!(s.map.widest.is_none());
    }

    #[test]
    fn many_other_measurements_never_push_the_seats_out() {
        let store = MemStore::default();
        put(&store, seat("Desk", 1, 0.0));
        put(&store, seat("Sofa", 2, 6.0));
        for i in 0..300 {
            put(&store, seat("", 10 + i, 0.0));
        }
        let s = seats(&store, Which::TrueplayOn).unwrap();
        assert_eq!(s.map.seats.len(), 2);
    }

    #[test]
    fn fewer_than_two_seats_says_how_to_measure_the_next() {
        let store = MemStore::default();
        put(&store, seat("", 1, 0.0));
        let e = seats(&store, Which::TrueplayOn).err().unwrap().to_string();
        assert!(e.contains("sonostune measure --seat"), "{e}");
        put(&store, seat("Desk", 2, 0.0));
        assert!(seats(&store, Which::TrueplayOn).is_err(), "one seat is not a map");
    }

    #[test]
    fn a_seat_of_another_room_is_left_out_and_counted() {
        let store = MemStore::default();
        put(&store, Curve { room: "OTHER".into(), ..seat("Cabin", 1, 0.0) });
        put(&store, seat("Desk", 2, 0.0));
        put(&store, seat("Sofa", 3, 0.0));
        let s = seats(&store, Which::TrueplayOn).unwrap();
        assert_eq!((s.map.seats.len(), s.other_room), (2, 1));
    }
}
