//! Telling the person that the speaker's software changed since they last measured (#125). "Less bass after the
//! update" is a common complaint, and a measurement with the version kept next to it can show it.
//!
//! This only reads: the version from the speaker's description, and the saved measurements. It never plays a
//! sound and never measures; the person decides, after being told.

use super::ports::{CurveStore, Speaker, Store};
use crate::domain::compare::{software_is_older, software_same};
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

/// Has the speaker's software changed since the newest saved Trueplay measurement of this room that knows its
/// version? None when it can't say, when no measurement of this room knows its version, when it is the same
/// (by its main part: the build, not the name after it), when it is plainly older, and when the person asked
/// not to be told about this version for this room. Files saved before the room was kept are not used: they
/// could be from any room. A new measurement ends the notice by itself: it carries the new version.
pub fn check(sp: &dyn Speaker, curves: &dyn CurveStore, store: &dyn Store) -> Option<Update> {
    let now = sp.software()?;
    let room = sp.player().uuid.as_str();
    let last = curves.newest_where(&|c| c.change.is_trueplay() && c.room == room && !c.software.trim().is_empty())?.software;
    if software_same(&last, &now) || software_is_older(&now, &last) || store.load_update_told(room).is_some_and(|told| software_same(&told, &now)) {
        return None;
    }
    Some(Update { before: last, after: now })
}

/// The person doesn't want to hear about this version again in this room. A newer update is announced again.
pub fn dismiss(store: &dyn Store, room: &str, update: &Update) -> crate::R<()> {
    store.save_update_told(room, &update.after)
}

/// `dismiss`, and the sentence to show when it could not be kept (the message would come back, and they should know).
pub fn dismiss_said(store: &dyn Store, room: &str, update: &Update) -> Option<String> {
    dismiss(store, room, update).err().map(|e| msg!("update-dismiss-failed", why = e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeSpeaker, MemStore};
    use crate::domain::measurement::{Band, Curve};
    use crate::domain::Player;

    fn curve(when: u64, software: &str, room: &str, change: crate::domain::Change) -> Curve {
        let band = Band { hz: 100.0, on_db: -20.0, off_db: -20.0, diff_db: 0.0, null_db: 0.3, ci_db: 0.5, snr_db: 20.0 };
        Curve { bands: vec![band], offset_db: 0.0, pairs: 3, secs: 10.0, vol: 12, mic: "Fake Mic".into(), mic_sr: 48_000, when, change, software: software.into(), room: room.into(), dials: Vec::new(), seat: String::new(), file: None }
    }

    const ROOM: &str = "RINCON_FAKE01400";

    fn setup(saved: &[(u64, &str)], now: Option<&str>) -> (FakeSpeaker, MemStore) {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.set_software(now);
        for (when, v) in saved {
            store.save_curve(&curve(*when, v, ROOM, crate::domain::Change::trueplay())).unwrap();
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
        // a version that is plainly older (the speaker went back) is not an update, with or without the name after it
        for (now, last) in [("98.1-83231", "99.9-12345"), ("98.1-83231 (16.2)", "99.9-12345"), ("98.1-83231", "99.9-12345 (17.0)")] {
            let (sp, store) = setup(&[(1, last)], Some(now));
            assert_eq!(check(&sp, &store, &store), None, "{now} after {last}");
        }
    }

    #[test]
    fn the_same_build_with_or_without_its_name_is_the_same_software_in_both_orders() {
        for (now, last) in [("98.1-83231", "98.1-83231 (16.2)"), ("98.1-83231 (16.2)", "98.1-83231")] {
            let (sp, store) = setup(&[(1, last)], Some(now));
            assert_eq!(check(&sp, &store, &store), None, "{now} after {last}");
        }
        assert!(crate::domain::compare::software_same("98.1-83231", "98.1-83231 (16.2)"));
        assert!(!crate::domain::compare::software_is_older("98.1-83231", "98.1-83231 (16.2)"));
        assert!(!crate::domain::compare::software_is_older("98.1-83231 (16.2)", "98.1-83231"));
        assert!(crate::domain::compare::software_is_older("98.1-83230 (16.2)", "98.1-83231"));
        assert!(!crate::domain::compare::software_is_older("98.1-83232", "98.1-83231 (16.2)"));
    }

    #[test]
    fn the_newest_measurement_that_knows_its_version_counts_and_other_settings_do_not() {
        let (sp, store) = setup(&[(1, "97.0"), (2, "98.1"), (3, "")], Some("98.1"));
        assert_eq!(check(&sp, &store, &store), None, "the newest one that knows is 98.1");
        // a measurement of another setting says nothing about what Trueplay changed
        let other = crate::domain::Change::levels(crate::domain::Setting::Sub, 0, 4).unwrap();
        store.save_curve(&curve(4, "99.9", ROOM, other)).unwrap();
        sp.set_software(Some("99.9"));
        assert_eq!(check(&sp, &store, &store).map(|u| u.before), Some("98.1".to_string()));
    }

    #[test]
    fn the_baseline_is_the_same_room_and_a_file_without_a_room_is_not_used() {
        let a = FakeSpeaker::with_player(Player { address: "192.0.2.1".into(), uuid: "RINCON_A01400".into(), room: "A".into() });
        let b = FakeSpeaker::with_player(Player { address: "192.0.2.2".into(), uuid: "RINCON_B01400".into(), room: "B".into() });
        let store = MemStore::default();
        // A was measured on v1, then B later on v2; A has now updated to v2
        store.save_curve(&curve(1, "v1", "RINCON_A01400", crate::domain::Change::trueplay())).unwrap();
        store.save_curve(&curve(2, "v2", "RINCON_B01400", crate::domain::Change::trueplay())).unwrap();
        a.set_software(Some("v2"));
        b.set_software(Some("v2"));
        let u = check(&a, &store, &store).expect("A was measured on v1 and is on v2 now");
        assert_eq!((u.before.as_str(), u.after.as_str()), ("v1", "v2"));
        assert_eq!(check(&b, &store, &store), None, "B was measured on v2");
        // an old file has no room: it is not taken for A's
        let old = MemStore::default();
        old.save_curve(&curve(1, "v1", "", crate::domain::Change::trueplay())).unwrap();
        assert_eq!(check(&a, &old, &old), None);
    }

    #[test]
    fn a_measurement_after_the_update_ends_the_notice() {
        let (sp, store) = setup(&[(1, "98.1")], Some("99.9"));
        assert!(check(&sp, &store, &store).is_some());
        store.save_curve(&curve(2, "99.9", ROOM, crate::domain::Change::trueplay())).unwrap();
        assert_eq!(check(&sp, &store, &store), None);
    }

    #[test]
    fn a_dismissed_update_is_not_told_again_in_that_room_but_the_next_one_is() {
        let (sp, store) = setup(&[(1, "98.1")], Some("99.9"));
        let u = check(&sp, &store, &store).unwrap();
        assert_eq!(dismiss_said(&store, ROOM, &u), None);
        assert_eq!(check(&sp, &store, &store), None);
        // another room has not been told
        assert_eq!(store.load_update_told("RINCON_OTHER01400"), None);
        sp.set_software(Some("100.2"));
        assert_eq!(check(&sp, &store, &store).map(|u| u.after), Some("100.2".to_string()));
    }

    #[test]
    fn a_dismiss_that_could_not_be_kept_says_so() {
        let (sp, store) = setup(&[(1, "98.1")], Some("99.9"));
        let u = check(&sp, &store, &store).unwrap();
        store.fail_update_told_saves.store(true, std::sync::atomic::Ordering::SeqCst);
        let said = dismiss_said(&store, ROOM, &u).expect("a failure is shown, not ignored");
        assert!(said.contains("can't save update_told"), "{said}");
        assert!(check(&sp, &store, &store).is_some(), "so the notice is still there");
    }

    #[test]
    fn reading_the_version_changes_nothing_on_the_speaker() {
        let (sp, store) = setup(&[(1, "98.1")], Some("99.9"));
        let _ = check(&sp, &store, &store);
        assert!(sp.writes().is_empty());
    }
}
