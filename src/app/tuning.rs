//! Room tuning: reading what the speaker reports (what Trueplay made) and
//! keeping a copy in a file. Reading only: nothing is sent to the speaker
//! except the request for its notices and the question about its tuning
//! status. There is no way back from a file to the speaker in the command
//! line (see `UpnpSpeaker::restore_room_calibration`, which only code and
//! tests can reach).

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use super::upnp_off::is_off;
use super::ports::{EventService, Events, Refused, RoomTuning, Subscription, TuningStore, MAX_NOTICE};
use crate::domain::tuning::Tuning;
use crate::R;

/// What a save found: where it went, what it holds, and what to tell the person on top.
pub struct Saved {
    pub path: PathBuf,
    pub tuning: Tuning,
    pub warnings: Vec<String>,
}

/// Where to tell us about something we didn't expect.
const REPORT: &str = "Please report this at https://github.com/nijkampr/sonostune/issues/51";

/// A size for people: bytes, then KB, then MB from 10 MB up.
fn size_text(bytes: usize) -> String {
    const KB: usize = 1024;
    match bytes {
        b if b < KB => format!("{b} bytes"),
        b if b < 10 * KB * KB => format!("{} KB", b.div_ceil(KB)),
        b => format!("{} MB", b.div_ceil(KB * KB)),
    }
}

/// Says goodbye to the speaker however `save` ends, a panic included.
struct Goodbye(Box<dyn Subscription>);

impl Drop for Goodbye {
    fn drop(&mut self) {
        self.0.shutdown();
    }
}

#[cfg(target_os = "macos")]
const ALLOW: &str = "Allow incoming connections for sonostune in System Settings, Network, Firewall, then try again.";
#[cfg(not(target_os = "macos"))]
const ALLOW: &str = "A firewall may be blocking the speaker's notices. Allow incoming connections for sonostune, then try again.";

/// Ask the speaker for its notices, wait up to `wait` for the first one, ask
/// for the tuning status, and keep it all in a new file. With no notice there
/// is nothing worth keeping, so nothing is written.
pub fn save(speaker: &dyn RoomTuning, events: &dyn Events, store: &dyn TuningStore, now_unix: u64, wait: Duration) -> R<Saved> {
    let sub = Goodbye(
        events
            .subscribe(&[EventService::Rendering], &AtomicBool::new(false))
            .map_err(|e| if is_off(&*e) { e } else { format!("couldn't ask the speaker for its notices: {e}. {ALLOW}").into() })?,
    );
    let Ok(body) = sub.0.bodies().recv_timeout(wait) else {
        // a notice that came but couldn't be kept is not a firewall problem
        return Err(match sub.0.refused() {
            Some(Refused::TooBig(n)) => format!("The speaker sent a notice of {}, more than the {} we accept. Nothing was saved. {REPORT}", size_text(n), size_text(MAX_NOTICE)),
            Some(Refused::NotText) => format!("The speaker sent a notice that isn't text we can read. Nothing was saved. {REPORT}"),
            None => format!("The speaker sent no notice within {} seconds, so there is nothing to save. {ALLOW}", wait.as_secs().max(1)),
        }
        .into());
    };

    let mut warnings = Vec::new();
    let (mut tuning, skipped) = Tuning::from_notice(&body);
    if tuning.event.is_empty() {
        warnings.push("The speaker's notice had no room tuning in it. The room may not be tuned, or this speaker doesn't report it. The names of what it did hold are saved, so we can see what was missing.".to_string());
    } else {
        let (has, lacks) = tuning.restore_gaps();
        if !lacks.is_empty() {
            let said = if has.is_empty() { "none of the ID, coefficients or mode".to_string() } else { format!("the {}", has.join(" and the ")) };
            warnings.push(format!("The speaker reported {said}, but not the {}. A copy without all three is incomplete.", lacks.join(" or the ")));
        }
    }
    if !skipped.is_empty() {
        warnings.push(format!("These parts of the notice had no value we could read: {}. They are left out of the list, and the notice itself is saved whole.", skipped.join(", ")));
    }
    match speaker.calibration_status() {
        Ok(status) => tuning.status = status,
        Err(e) => warnings.push(format!("Couldn't ask the speaker for its tuning status ({e}). The rest is saved.")),
    }
    match speaker.about() {
        Ok(about) => {
            tuning.model = about.model;
            tuning.software = about.software;
        }
        Err(e) => warnings.push(format!("Couldn't read the speaker's model and software version ({e}). The rest is saved.")),
    }
    tuning.room = speaker.player().room.clone();
    tuning.saved_unix = now_unix;
    let path = store.save_tuning(&tuning)?;
    Ok(Saved { path, tuning, warnings })
}

/// A saved file, for a person to read.
pub fn show(store: &dyn TuningStore, file: &Path) -> R<String> {
    Ok(store.load_tuning(file)?.describe())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{field, FakeEvents, FakeTuning, MemStore};
    use std::sync::Arc;

    const QUICK: Duration = Duration::from_millis(150);

    /// MADE UP: a notice shaped like the speaker's, with invented values.
    fn notice(fields: &str) -> String {
        let doc = format!("<Event><InstanceID val=\"0\"><Volume channel=\"Master\" val=\"33\"/>{fields}</InstanceID></Event>");
        format!("<e:propertyset><e:property><LastChange>{}</LastChange></e:property></e:propertyset>", doc.replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;"))
    }

    const FIELDS: &str = "<RoomCalibrationID val=\"MADE-UP-1\"/><RoomCalibrationCoefficients val=\"0.1,0.2\"/><RoomCalibrationCalibrationMode val=\"MADE_UP\"/>";

    fn events_with(body: &str) -> FakeEvents {
        let e = FakeEvents::new(Duration::from_secs(600));
        e.first_notice(body);
        e
    }

    #[test]
    fn a_save_keeps_the_notice_the_status_and_who_the_speaker_is() {
        let (events, store, speaker) = (events_with(&notice(FIELDS)), MemStore::default(), FakeTuning::new());
        let saved = save(&speaker, &events, &store, 1_000_000_000, QUICK).unwrap();
        assert!(saved.warnings.is_empty(), "{:?}", saved.warnings);
        let t = store.load_tuning(&saved.path).unwrap();
        assert_eq!((t.id(), t.coefficients(), t.mode()), (Some("MADE-UP-1"), Some("0.1,0.2"), Some("MADE_UP")));
        assert_eq!((t.room.as_str(), t.model.as_str(), t.software.as_str(), t.saved_unix), ("Living Room", "Made Up Bar", "99.9-12345", 1_000_000_000));
        assert_eq!(t.status, [field("RoomCalibrationEnabled", "1"), field("RoomCalibrationAvailable", "1")]);
        assert_eq!(store.tuning_count(), 1);
    }

    #[test]
    fn it_asks_for_the_volume_and_sound_notices_only_and_says_goodbye() {
        let (events, store, speaker) = (events_with(&notice(FIELDS)), MemStore::default(), FakeTuning::new());
        save(&speaker, &events, &store, 1, QUICK).unwrap();
        assert_eq!(events.subscribes(), vec![vec![EventService::Rendering]]);
        assert_eq!(events.shutdowns(), 1);
    }

    #[test]
    fn no_notice_means_no_file_a_goodbye_and_a_word_about_the_firewall() {
        let (events, store, speaker) = (FakeEvents::new(Duration::from_secs(600)), MemStore::default(), FakeTuning::new());
        let err = save(&speaker, &events, &store, 1, QUICK).err().unwrap().to_string();
        assert!(err.contains("no notice") && err.contains("Allow incoming connections"), "{err}");
        assert_eq!(store.tuning_count(), 0);
        assert_eq!(events.shutdowns(), 1);
    }

    #[test]
    fn a_speaker_that_refuses_the_subscription_gets_the_same_advice() {
        let (events, store, speaker) = (FakeEvents::new(Duration::from_secs(600)), MemStore::default(), FakeTuning::new());
        events.refuse_subscribes(1);
        let err = save(&speaker, &events, &store, 1, QUICK).err().unwrap().to_string();
        assert!(err.contains("the speaker said no") && err.contains("Allow incoming connections"), "{err}");
        assert_eq!(store.tuning_count(), 0);
    }

    #[test]
    fn a_failing_status_or_about_is_a_warning_and_the_notice_is_still_saved() {
        let (events, store) = (events_with(&notice(FIELDS)), MemStore::default());
        let mut speaker = FakeTuning::new();
        speaker.status = Err("timed out".into());
        speaker.about = Err("no answer".into());
        let saved = save(&speaker, &events, &store, 1, QUICK).unwrap();
        assert_eq!(saved.warnings.len(), 2, "{:?}", saved.warnings);
        assert!(saved.warnings[0].contains("timed out") && saved.warnings[1].contains("no answer"));
        assert_eq!(saved.tuning.id(), Some("MADE-UP-1"));
        assert!(saved.tuning.status.is_empty() && saved.tuning.model.is_empty());
    }

    #[test]
    fn a_speaker_with_upnp_off_says_so_and_not_firewall() {
        let (events, store, speaker) = (FakeEvents::new(Duration::from_secs(600)), MemStore::default(), FakeTuning::new());
        events.upnp_off();
        let err = save(&speaker, &events, &store, 1, QUICK).err().unwrap();
        assert!(is_off(&*err), "{err}");
        assert!(!err.to_string().contains("firewall"));
        assert_eq!(store.tuning_count(), 0);
    }

    #[test]
    fn a_notice_without_tuning_is_saved_with_a_warning() {
        let (events, store, speaker) = (events_with(&notice("")), MemStore::default(), FakeTuning::new());
        let saved = save(&speaker, &events, &store, 1, QUICK).unwrap();
        assert!(saved.warnings[0].contains("no room tuning"), "{:?}", saved.warnings);
        assert!(saved.tuning.names.contains("Volume"), "what it held is kept to look at: {}", saved.tuning.names);
        let file = saved.tuning.to_text();
        assert!(!file.contains("val=") && !file.contains("33"), "but not what it said: {file}");
        assert_eq!(store.tuning_count(), 1);
    }

    #[test]
    fn a_notice_that_was_too_big_is_reported_as_that_and_not_as_a_firewall() {
        let (events, store, speaker) = (FakeEvents::new(Duration::from_secs(600)), MemStore::default(), FakeTuning::new());
        events.refused(Refused::TooBig(2_000_000));
        let err = save(&speaker, &events, &store, 1, QUICK).err().unwrap().to_string();
        assert_eq!(
            err,
            "The speaker sent a notice of 1954 KB, more than the 1024 KB we accept. Nothing was saved. Please report this at https://github.com/nijkampr/sonostune/issues/51"
        );
        assert!(!err.contains("firewall") && !err.contains("Allow incoming"));
        assert_eq!(store.tuning_count(), 0);
        assert_eq!(events.shutdowns(), 1);
    }

    #[test]
    fn sizes_read_for_people() {
        assert_eq!(size_text(0), "0 bytes");
        assert_eq!(size_text(1023), "1023 bytes");
        assert_eq!(size_text(1024), "1 KB");
        assert_eq!(size_text(1025), "2 KB");
        assert_eq!(size_text(MAX_NOTICE), "1024 KB");
        assert_eq!(size_text(10 * 1024 * 1024 - 1), "10240 KB");
        assert_eq!(size_text(10 * 1024 * 1024), "10 MB");
        assert_eq!(size_text(25 * 1024 * 1024 + 1), "26 MB");
    }

    #[test]
    fn a_notice_that_was_not_text_is_reported_as_that() {
        let (events, store, speaker) = (FakeEvents::new(Duration::from_secs(600)), MemStore::default(), FakeTuning::new());
        events.refused(Refused::NotText);
        let err = save(&speaker, &events, &store, 1, QUICK).err().unwrap().to_string();
        assert!(err.contains("isn't text we can read") && err.contains("issues/51") && !err.contains("firewall"), "{err}");
    }

    #[test]
    fn an_id_without_coefficients_is_a_warning_with_the_reason() {
        let fields = "<RoomCalibrationID val=\"MADE-UP-1\"/><RoomCalibrationCalibrationMode val=\"MADE_UP\"/>";
        let (events, store, speaker) = (events_with(&notice(fields)), MemStore::default(), FakeTuning::new());
        let saved = save(&speaker, &events, &store, 1, QUICK).unwrap();
        assert_eq!(saved.warnings, ["The speaker reported the ID and the mode, but not the coefficients. A copy without all three is incomplete."]);
        assert!(saved.tuning.summary().contains("Coefficients: none reported"));
        let only_flags = "<RoomCalibrationEnabled val=\"1\"/>";
        let (events, store) = (events_with(&notice(only_flags)), MemStore::default());
        let saved = save(&speaker, &events, &store, 1, QUICK).unwrap();
        assert!(saved.warnings[0].contains("none of the ID, coefficients or mode"), "{:?}", saved.warnings);
    }

    #[test]
    fn a_part_with_no_readable_value_is_named_in_a_warning() {
        let fields = "<RoomCalibrationID val=\"MADE-UP-1\"/><RoomCalibrationCoefficients val=bare/><RoomCalibrationCalibrationMode val=\"M\"/>";
        let (events, store, speaker) = (events_with(&notice(fields)), MemStore::default(), FakeTuning::new());
        let saved = save(&speaker, &events, &store, 1, QUICK).unwrap();
        assert!(saved.warnings.iter().any(|w| w.contains("no value we could read: RoomCalibrationCoefficients")), "{:?}", saved.warnings);
    }

    struct PanicStore;

    impl TuningStore for PanicStore {
        fn save_tuning(&self, _: &Tuning) -> R<PathBuf> {
            panic!("the disk exploded")
        }
        fn load_tuning(&self, _: &Path) -> R<Tuning> {
            unreachable!()
        }
    }

    #[test]
    fn the_speaker_gets_its_goodbye_even_when_the_save_panics() {
        let (events, speaker) = (events_with(&notice(FIELDS)), FakeTuning::new());
        let crashed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| save(&speaker, &events, &PanicStore, 1, QUICK)));
        assert!(crashed.is_err());
        assert_eq!(events.shutdowns(), 1);
    }

    #[test]
    fn a_notice_that_comes_a_little_later_is_waited_for() {
        let (events, store, speaker) = (FakeEvents::new(Duration::from_secs(600)), MemStore::default(), FakeTuning::new());
        let late = events.clone();
        let body = notice(FIELDS);
        let t = std::thread::spawn(move || {
            while late.subscribes().is_empty() {
                std::thread::sleep(Duration::from_millis(10));
            }
            std::thread::sleep(Duration::from_millis(100));
            late.notify_with(&body);
        });
        let saved = save(&speaker, &events, &store, 1, Duration::from_secs(5)).unwrap();
        t.join().unwrap();
        assert_eq!(saved.tuning.id(), Some("MADE-UP-1"));
    }

    #[test]
    fn show_prints_a_saved_file_and_names_one_that_is_missing() {
        let (events, store, speaker) = (events_with(&notice(FIELDS)), Arc::new(MemStore::default()), FakeTuning::new());
        let saved = save(&speaker, &events, store.as_ref(), 1_000_000_000, QUICK).unwrap();
        let text = show(store.as_ref(), &saved.path).unwrap();
        assert!(text.contains("Living Room") && text.contains("MADE-UP-1") && text.contains("2001-09-09"), "{text}");
        assert!(show(store.as_ref(), Path::new("nope.txt")).err().unwrap().to_string().contains("nope.txt"));
    }
}
