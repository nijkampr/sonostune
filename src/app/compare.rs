//! Compare two saved measurements. Reads saved files only: it never touches
//! a speaker or the microphone, so it can't make any noise.

use std::path::Path;

use super::ports::CurveStore;
use crate::domain::compare::{compare, Comparison, Which};
use crate::domain::measurement::Curve;
use crate::i18n::msg;
use crate::R;

pub struct Compared {
    pub before: Curve,
    pub after: Curve,
    pub result: Comparison,
    /// Newer saved files that were skipped because they couldn't be read.
    pub skipped: Vec<String>,
    /// Set when the two files come from different software versions.
    pub software_note: Option<String>,
}

/// Two files (the one from before, then the one from after), or none to
/// compare the newest saved measurement with the one before it.
pub fn compare_saved(store: &dyn CurveStore, files: Option<(&Path, &Path)>, which: Which) -> R<Compared> {
    let (before, after, skipped) = match files {
        Some((a, b)) => (store.load_curve(a)?, store.load_curve(b)?, Vec::new()),
        None => {
            // the newest two Trueplay measurements: one of another setting in between is skipped, not an error
            let (found, skipped) = store.recent(100);
            let mut newest = found.into_iter().filter(|c| c.change.is_trueplay());
            match (newest.next(), newest.next()) {
                (Some(after), Some(before)) => (before, after, skipped),
                (found, _) => {
                    let n = usize::from(found.is_some());
                    let skips: String = skipped.iter().map(|s| format!("{s}\n")).collect();
                    return Err(msg!("compare-need-two", skips = skips, count = (n as i64)).into());
                }
            }
        }
    };
    // the maths compares "Trueplay on" with "Trueplay off": for another setting the labels and the corrections would be wrong
    if let Some(other) = [&before, &after].into_iter().find(|c| !c.change.is_trueplay()) {
        return Err(msg!("compare-only-trueplay", name = other.change.setting.name(), command = "sonostune measure --show last").into());
    }
    Ok(Compared { skipped, ..compare_curves(before, after, which) })
}

/// The same, for two measurements that are already loaded (the window has them).
pub fn compare_curves(before: Curve, after: Curve, which: Which) -> Compared {
    let result = compare(&before, &after, which);
    let software_note = crate::domain::compare::software_note(&before, &after);
    Compared { before, after, result, skipped: Vec::new(), software_note }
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
            change: crate::domain::Change::trueplay(),
            software: String::new(), room: String::new(),
            dials: Vec::new(), seat: String::new(), file: None,
        }
    }

    #[test]
    fn a_measurement_of_another_setting_is_not_compared_with_a_trueplay_one() {
        let store = MemStore::default();
        store.save_curve(&curve(1, 0.0)).unwrap();
        let other = Curve { change: crate::domain::Change::levels(crate::domain::Setting::Sub, 0, 4).unwrap(), ..curve(2, 0.0) };
        store.save_curve(&other).unwrap();
        // only one Trueplay measurement: not enough, and the other one is not used
        let e = compare_saved(&store, None, Which::TrueplayOn).err().expect("needs two").to_string();
        assert!(e.contains("comparing needs two"), "{e}");
        // two files named by hand, one of another setting: refused
        let (a, b) = (std::path::PathBuf::from("memory/1.csv"), std::path::PathBuf::from("memory/2.csv"));
        let e = compare_saved(&store, Some((&a, &b)), Which::TrueplayOn).err().expect("refused").to_string();
        assert!(e.contains("only works on Trueplay") && e.contains("sub") && e.contains("measure --show last"), "{e}");
        store.save_curve(&curve(3, 0.0)).unwrap();
        let c = compare_saved(&store, None, Which::TrueplayOn).unwrap();
        assert_eq!((c.before.when, c.after.when), (1, 3), "the setting measured in between is skipped");
        assert!(c.after.change.is_trueplay());
    }

    #[test]
    fn only_measurements_of_other_settings_count_as_none() {
        let store = MemStore::default();
        for when in [1, 2] {
            let other = Curve { change: crate::domain::Change::levels(crate::domain::Setting::Sub, 0, 4).unwrap(), ..curve(when, 0.0) };
            store.save_curve(&other).unwrap();
        }
        let e = compare_saved(&store, None, Which::TrueplayOn).err().expect("needs two").to_string();
        assert!(e.contains("There are 0 saved Trueplay measurements, and comparing needs two") && e.contains("sonostune measure"), "{e}");
    }

    #[test]
    fn two_software_versions_are_said_and_an_unknown_one_is_not_blamed() {
        let store = MemStore::default();
        let with = |when: u64, software: &str| Curve { software: software.into(), ..curve(when, 0.0) };
        store.save_curve(&with(1, "98.1-83231")).unwrap();
        store.save_curve(&with(2, "99.9-12345")).unwrap();
        let c = compare_saved(&store, None, Which::TrueplayOn).unwrap();
        let note = c.software_note.expect("different versions are said");
        assert!(note.contains("98.1-83231") && note.contains("99.9-12345"), "{note}");
        // the same version, or a file from before the version was kept: nothing to say
        let same = MemStore::default();
        same.save_curve(&with(1, "99.9-12345")).unwrap();
        same.save_curve(&with(2, "99.9-12345")).unwrap();
        assert_eq!(compare_saved(&same, None, Which::TrueplayOn).unwrap().software_note, None);
        let old = MemStore::default();
        old.save_curve(&with(1, "")).unwrap();
        old.save_curve(&with(2, "99.9-12345")).unwrap();
        assert_eq!(compare_saved(&old, None, Which::TrueplayOn).unwrap().software_note, None);
    }

    #[test]
    fn the_newest_is_compared_with_the_one_before_it() {
        let store = MemStore::default();
        for (when, bass) in [(1, 0.0), (2, 0.0), (3, 4.0)] {
            store.save_curve(&curve(when, bass)).unwrap();
        }
        let c = compare_saved(&store, None, Which::TrueplayOn).unwrap();
        assert_eq!((c.before.when, c.after.when), (2, 3));
        assert_eq!(c.result.summary(), "Bass around 63 Hz is 4 dB louder, and no other band changed enough to count. The bands that changed are spread out and not next to each other, so this can be chance and is no clear change.");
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
        assert!(none.contains("0 saved Trueplay measurements") && none.contains("sonostune measure"), "{none}");
        store.save_curve(&curve(1, 0.0)).unwrap();
        let one = compare_saved(&store, None, Which::TrueplayOn).err().unwrap().to_string();
        assert!(one.contains("1 saved Trueplay measurement,") && one.contains("sonostune measure"), "{one}");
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
