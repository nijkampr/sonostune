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

/// Fewer than two seats are measured, so there is nothing to put side by side.
#[derive(Debug, PartialEq)]
pub struct TooFew {
    /// How many seats were found.
    pub count: usize,
    /// Newer saved files that were skipped because they couldn't be read.
    pub skipped: Vec<String>,
}

/// The newest measurement of every seat, compared. Fewer than two seats is a `TooFew`, for the caller to say in its own words.
pub fn read(store: &dyn CurveStore, which: Which) -> Result<Seats, TooFew> {
    // only seat measurements are asked for, so other measurements can't push seats out
    let (found, skipped) = store.recent_where(&|c| !c.seat.is_empty() && c.change.is_trueplay(), MAX_SEAT_FILES);
    let (kept, other_room) = newest_per_seat(found);
    if kept.len() < 2 {
        return Err(TooFew { count: kept.len(), skipped });
    }
    Ok(Seats { map: seat_map(kept, which), skipped, other_room })
}

/// `read`, with the command line's words when there are too few seats: it says how to measure the next.
pub fn seats(store: &dyn CurveStore, which: Which) -> R<Seats> {
    read(store, which).map_err(|few| {
        let skips: String = few.skipped.iter().map(|s| format!("{s}\n")).collect();
        msg!("seats-need-two", skips = skips, count = (few.count as i64), command = "sonostune measure --seat sofa").into()
    })
}

/// How a frequency is written for a person: 1.2k above a thousand, whole hertz below.
pub fn hz_text(hz: f64) -> String {
    if hz >= 1000.0 { format!("{:.1}k", hz / 1000.0) } else { format!("{hz:.0}") }
}

/// What the seats say, in sentences: the same words in the command line and in the window.
pub struct Said {
    /// Where the seats differ most, or that they don't, or why that can't be said.
    pub verdict: String,
    /// What to keep in mind: bands too quiet to judge, another microphone, another software version. May be empty.
    pub notes: Vec<String>,
}

pub fn said(map: &SeatMap) -> Said {
    let verdict = if map.nothing_in_common {
        msg!("seats-no-bands")
    } else if map.cannot_judge {
        msg!("seats-cant-judge")
    } else if let Some(w) = &map.widest {
        let db = format!("{:.0}", w.db.max(1.0));
        if (w.to_hz - w.from_hz).abs() < 1.0 {
            msg!("seats-widest-one", hz = hz_text(w.from_hz), louder = w.louder.as_str(), quieter = w.quieter.as_str(), db = db)
        } else {
            msg!("seats-widest", from = hz_text(w.from_hz), to = hz_text(w.to_hz), louder = w.louder.as_str(), quieter = w.quieter.as_str(), db = db)
        }
    } else {
        msg!("seats-none-differ")
    };
    let mut notes = Vec::new();
    if map.too_quiet > 0 {
        notes.push(msg!("seats-too-quiet", count = (map.too_quiet as i64)));
    }
    // a difference between seats may be the microphone or an update: said plainly, whatever was found
    if map.mixed_mics {
        notes.push(msg!("seats-different-mic"));
    }
    if map.mixed_software {
        notes.push(msg!("seats-different-software"));
    }
    Said { verdict, notes }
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
    fn the_sentences_name_the_widest_gap_or_say_none_differ() {
        let store = MemStore::default();
        put(&store, seat("Desk", 1, 0.0));
        put(&store, seat("Sofa", 2, 6.0));
        let words = said(&seats(&store, Which::TrueplayOn).unwrap().map);
        assert!(words.verdict.contains("Sofa") && words.verdict.contains("Desk"), "{}", words.verdict);
        let same = MemStore::default();
        put(&same, seat("Desk", 1, 0.0));
        put(&same, seat("Sofa", 2, 0.0));
        let words = said(&seats(&same, Which::TrueplayOn).unwrap().map);
        assert_eq!(words.verdict, msg!("seats-none-differ"));
        assert!(words.notes.is_empty());
    }

    #[test]
    fn a_different_microphone_is_said_next_to_the_verdict() {
        let store = MemStore::default();
        put(&store, seat("Desk", 1, 0.0));
        put(&store, Curve { mic: "Other Mic".into(), ..seat("Sofa", 2, 6.0) });
        let words = said(&seats(&store, Which::TrueplayOn).unwrap().map);
        assert_eq!(words.notes, vec![msg!("seats-different-mic")]);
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
