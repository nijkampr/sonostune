//! Compare two saved measurements. Reads saved files only: it never touches
//! a speaker or the microphone, so it can't make any noise.

use std::path::Path;

use super::ports::CurveStore;
use crate::domain::compare::{compare, Comparison, Which};
use crate::domain::measurement::Curve;
use crate::R;

pub struct Compared {
    pub before: Curve,
    pub after: Curve,
    pub result: Comparison,
    /// Newer saved files that were skipped because they couldn't be read.
    pub skipped: Vec<String>,
}

/// Two files (the one from before, then the one from after), or none to
/// compare the newest saved measurement with the one before it.
pub fn compare_saved(store: &dyn CurveStore, files: Option<(&Path, &Path)>, which: Which) -> R<Compared> {
    let (before, after, skipped) = match files {
        Some((a, b)) => (store.load_curve(a)?, store.load_curve(b)?, Vec::new()),
        None => {
            let (found, skipped) = store.recent(2);
            let mut newest = found.into_iter();
            match (newest.next(), newest.next()) {
                (Some(after), Some(before)) => (before, after, skipped),
                (found, _) => {
                    let n = usize::from(found.is_some());
                    let skips: String = skipped.iter().map(|s| format!("{s}\n")).collect();
                    return Err(format!(
                        "{skips}There {} {n} saved measurement{}, and comparing needs two. Make another one with: sonostune measure",
                        if n == 1 { "is" } else { "are" },
                        if n == 1 { "" } else { "s" }
                    )
                    .into());
                }
            }
        }
    };
    Ok(Compared { skipped, ..compare_curves(before, after, which) })
}

/// The same, for two measurements that are already loaded (the window has them).
pub fn compare_curves(before: Curve, after: Curve, which: Which) -> Compared {
    let result = compare(&before, &after, which);
    Compared { before, after, result, skipped: Vec::new() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::MemStore;
    use crate::domain::measurement::Band;

    fn curve(when: u64, bass_db: f64) -> Curve {
        let band = |hz: f64, level: f64| {
            let raw = level - 10.0 * (hz / 1000.0).log10();
            Band { hz, on_db: raw, off_db: raw, diff_db: 0.0, null_db: 0.3, ci_db: 0.5, snr_db: 20.0 }
        };
        let bands = [(63.0, bass_db), (100.0, 0.0), (200.0, 0.0), (400.0, 0.0), (800.0, 0.0), (1600.0, 0.0)];
        Curve {
            bands: bands.iter().map(|&(hz, l)| band(hz, l)).collect(),
            offset_db: 0.0,
            pairs: 3,
            secs: 10.0,
            vol: 12,
            mic: "Fake Mic".into(),
            mic_sr: 48_000,
            when,
            file: None,
        }
    }

    #[test]
    fn the_newest_is_compared_with_the_one_before_it() {
        let store = MemStore::default();
        for (when, bass) in [(1, 0.0), (2, 0.0), (3, 4.0)] {
            store.save_curve(&curve(when, bass)).unwrap();
        }
        let c = compare_saved(&store, None, Which::TrueplayOn).unwrap();
        assert_eq!((c.before.when, c.after.when), (2, 3));
        assert_eq!(c.result.summary(), "Bass around 63 Hz is 4 dB louder, and no other band changed enough to count.");
    }

    #[test]
    fn a_skipped_file_is_reported_not_hidden() {
        let store = MemStore::default();
        store.save_curve(&curve(1, 0.0)).unwrap();
        store.save_curve(&curve(2, 4.0)).unwrap();
        store.unreadable.lock().unwrap().push("Skipped trueplay-9.csv: broken.".into());
        let c = compare_saved(&store, None, Which::TrueplayOn).unwrap();
        assert_eq!(c.skipped, vec!["Skipped trueplay-9.csv: broken."]);
        let lone = MemStore::default();
        lone.save_curve(&curve(1, 0.0)).unwrap();
        lone.unreadable.lock().unwrap().push("Skipped trueplay-9.csv: broken.".into());
        let err = compare_saved(&lone, None, Which::TrueplayOn).err().unwrap().to_string();
        assert!(err.contains("Skipped trueplay-9.csv") && err.contains("sonostune measure"), "{err}");
    }

    #[test]
    fn two_files_are_compared_in_the_order_given() {
        let store = MemStore::default();
        let a = store.save_curve(&curve(1, 0.0)).unwrap();
        let b = store.save_curve(&curve(2, 4.0)).unwrap();
        let forward = compare_saved(&store, Some((&a, &b)), Which::TrueplayOn).unwrap();
        assert!(forward.result.summary().contains("louder"));
        let back = compare_saved(&store, Some((&b, &a)), Which::TrueplayOn).unwrap();
        assert!(back.result.summary().contains("quieter"));
    }

    #[test]
    fn fewer_than_two_says_how_to_make_one() {
        let store = MemStore::default();
        let none = compare_saved(&store, None, Which::TrueplayOn).err().unwrap().to_string();
        assert!(none.contains("0 saved measurements") && none.contains("sonostune measure"), "{none}");
        store.save_curve(&curve(1, 0.0)).unwrap();
        let one = compare_saved(&store, None, Which::TrueplayOn).err().unwrap().to_string();
        assert!(one.contains("1 saved measurement,") && one.contains("sonostune measure"), "{one}");
    }

    #[test]
    fn a_file_that_isnt_there_is_named() {
        let store = MemStore::default();
        let a = store.save_curve(&curve(1, 0.0)).unwrap();
        let err = compare_saved(&store, Some((&a, Path::new("nope.csv"))), Which::TrueplayOn).err().unwrap().to_string();
        assert!(err.contains("nope.csv"), "{err}");
    }

    #[test]
    fn the_room_only_choice_is_passed_on() {
        let store = MemStore::default();
        store.save_curve(&curve(1, 0.0)).unwrap();
        store.save_curve(&curve(2, 4.0)).unwrap();
        // on and off are equal in these curves, so both choices see the bass boost
        let c = compare_saved(&store, None, Which::RoomOnly).unwrap();
        assert_eq!(c.result.which, Which::RoomOnly);
    }
}
