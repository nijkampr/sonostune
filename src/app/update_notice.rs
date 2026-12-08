//! Telling the person that the speaker's software changed since they last measured (#125). "Less bass after the
//! update" is a common complaint, and a measurement with the version kept next to it can show it.
//!
//! This only reads: the version from the speaker's description, and the saved measurements. It never plays a
//! sound and never measures; the person decides, after being told.

use super::ports::{CurveStore, Speaker, Store};
use crate::domain::compare::software_is_older;
use crate::i18n::msg;

/// The speaker has a software version other than the one in the newest measurement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Update {
    /// The version in the newest measurement.
    pub before: String,
    /// The version the speaker has now.
    pub after: String,
}

impl Update {
    /// For the window: the news, and what to do about it.
    pub fn window_text(&self) -> String {
        msg!("update-changed", before = self.before.as_str(), after = self.after.as_str())
    }

    /// For the command line, said before a measurement: it will carry the new version, so it can be compared.
    pub fn cli_text(&self, command: &str) -> String {
        msg!("cli-measure-update", before = self.before.as_str(), after = self.after.as_str(), command = command)
    }
}

/// Has the speaker's software changed since the newest saved Trueplay measurement that knows its version?
/// None when it can't say, when no saved measurement knows its version (files from before this was kept say
/// nothing), when it is the same, when it is plainly older, and when the person was already told about this version.
/// A new measurement ends it by itself: it carries the new version.
pub fn check(sp: &dyn Speaker, curves: &dyn CurveStore, store: &dyn Store) -> Option<Update> {
    let now = sp.software()?;
    let last = curves.curves(100).into_iter().filter(|c| c.change.is_trueplay()).map(|c| c.software).find(|s| !s.trim().is_empty())?;
    if last == now || software_is_older(&now, &last) || store.load_update_told().as_deref() == Some(now.as_str()) {
        return None;
    }
    Some(Update { before: last, after: now })
}

/// The person saw it and wants no more of it for this version. A newer update is announced again.
pub fn dismiss(store: &dyn Store, update: &Update) -> crate::R<()> {
    store.save_update_told(&update.after)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeSpeaker, MemStore};
    use crate::domain::measurement::{Band, Curve};

    fn curve(when: u64, software: &str, change: crate::domain::Change) -> Curve {
        let band = Band { hz: 100.0, on_db: -20.0, off_db: -20.0, diff_db: 0.0, null_db: 0.3, ci_db: 0.5, snr_db: 20.0 };
        Curve { bands: vec![band], offset_db: 0.0, pairs: 3, secs: 10.0, vol: 12, mic: "Fake Mic".into(), mic_sr: 48_000, when, change, software: software.into(), file: None }
    }

    fn setup(saved: &[(u64, &str)], now: Option<&str>) -> (FakeSpeaker, MemStore) {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.set_software(now);
        for (when, v) in saved {
            store.save_curve(&curve(*when, v, crate::domain::Change::trueplay())).unwrap();
        }
        (sp, store)
    }

    #[test]
    fn an_update_since_the_last_measurement_is_told() {
        let (sp, store) = setup(&[(1, "98.1-83231 (16.2)")], Some("99.9-12345 (17.0)"));
        let u = check(&sp, &store, &store).expect("the version changed");
        assert_eq!((u.before.as_str(), u.after.as_str()), ("98.1-83231 (16.2)", "99.9-12345 (17.0)"));
        assert!(u.window_text().contains("98.1-83231") && u.window_text().contains("99.9-12345"), "{}", u.window_text());
        assert!(u.cli_text("sonostune compare").contains("sonostune compare"));
    }

    #[test]
    fn nothing_is_said_when_nothing_is_known_or_nothing_changed() {
        // the same version
        let (sp, store) = setup(&[(1, "99.9-12345")], Some("99.9-12345"));
        assert_eq!(check(&sp, &store, &store), None);
        // the speaker can't say
        let (sp, store) = setup(&[(1, "98.1")], None);
        assert_eq!(check(&sp, &store, &store), None);
        // an old file without a version, and no measurement at all: nothing to hold the version against
        let (sp, store) = setup(&[(1, "")], Some("99.9"));
        assert_eq!(check(&sp, &store, &store), None);
        let (sp, store) = setup(&[], Some("99.9"));
        assert_eq!(check(&sp, &store, &store), None);
        // a version that is plainly older (the speaker went back) is not an update
        let (sp, store) = setup(&[(1, "99.9-12345")], Some("98.1-83231"));
        assert_eq!(check(&sp, &store, &store), None);
    }

    #[test]
    fn the_newest_measurement_that_knows_its_version_counts_and_other_settings_do_not() {
        let (sp, store) = setup(&[(1, "97.0"), (2, "98.1"), (3, "")], Some("98.1"));
        assert_eq!(check(&sp, &store, &store), None, "the newest one that knows is 98.1");
        // a measurement of another setting says nothing about what Trueplay changed
        let other = crate::domain::Change::levels(crate::domain::Setting::Sub, 0, 4).unwrap();
        store.save_curve(&curve(4, "99.9", other)).unwrap();
        sp.set_software(Some("99.9"));
        assert_eq!(check(&sp, &store, &store).map(|u| u.before), Some("98.1".to_string()));
    }

    #[test]
    fn a_measurement_after_the_update_ends_the_notice() {
        let (sp, store) = setup(&[(1, "98.1")], Some("99.9"));
        assert!(check(&sp, &store, &store).is_some());
        store.save_curve(&curve(2, "99.9", crate::domain::Change::trueplay())).unwrap();
        assert_eq!(check(&sp, &store, &store), None);
    }

    #[test]
    fn a_dismissed_update_is_not_told_again_but_the_next_one_is() {
        let (sp, store) = setup(&[(1, "98.1")], Some("99.9"));
        let u = check(&sp, &store, &store).unwrap();
        dismiss(&store, &u).unwrap();
        assert_eq!(check(&sp, &store, &store), None);
        sp.set_software(Some("100.2"));
        assert_eq!(check(&sp, &store, &store).map(|u| u.after), Some("100.2".to_string()));
    }

    #[test]
    fn reading_the_version_changes_nothing_on_the_speaker() {
        let (sp, store) = setup(&[(1, "98.1")], Some("99.9"));
        let _ = check(&sp, &store, &store);
        assert!(sp.writes().is_empty());
    }
}
