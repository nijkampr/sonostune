//! Pick the saved measurement a picture is made of. Reads saved files only: it never touches a
//! speaker or the microphone, so it can't make any noise.

use std::path::Path;

use super::ports::CurveStore;
use crate::domain::measurement::Curve;
use crate::i18n::msg;
use crate::R;

/// "last" is the newest saved measurement; anything else is the path of a saved .csv.
pub fn pick(store: &dyn CurveStore, which: &str) -> R<Curve> {
    if which == "last" {
        store.curves(1).into_iter().next().ok_or_else(|| msg!("cli-no-saved-measurements").into())
    } else {
        store.load_curve(Path::new(which))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::MemStore;
    use crate::app::ports::CurveStore;
    use crate::domain::measurement::Band;

    fn curve(when: u64) -> Curve {
        Curve {
            bands: vec![Band { hz: 100.0, on_db: 0.0, off_db: 0.0, diff_db: 1.0, null_db: 0.3, ci_db: 0.5, snr_db: 20.0 }],
            offset_db: 0.0,
            pairs: 3,
            secs: 10.0,
            vol: 12,
            mic: "Fake Mic".into(),
            mic_sr: 48_000,
            when,
            change: crate::domain::Change::trueplay(),
            file: None,
            software: String::new(),
            dials: Vec::new(),
            room: String::new(),
            seat: String::new(),
        }
    }

    #[test]
    fn last_is_the_newest_and_a_path_is_that_file() {
        let store = MemStore::default();
        store.save_curve(&curve(1)).unwrap();
        store.save_curve(&curve(2)).unwrap();
        assert_eq!(pick(&store, "last").unwrap().when, 2);
        assert_eq!(pick(&store, "memory/1.csv").unwrap().when, 1);
    }

    #[test]
    fn nothing_saved_or_a_missing_file_is_an_error_not_a_picture() {
        let store = MemStore::default();
        assert_eq!(pick(&store, "last").unwrap_err().to_string(), "there are no saved measurements yet");
        assert!(pick(&store, "memory/9.csv").unwrap_err().to_string().contains("can't find"));
    }
}
