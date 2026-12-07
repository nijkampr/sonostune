//! The sleep timer: set it, cancel it, read what is left.

use std::time::Duration;

use super::ports::{SaidNo, Speaker};
use crate::domain::now::clean_text;
use crate::domain::sleep;
use crate::R;

/// What a person is told when the speaker answers no to the timer.
pub const REFUSED: &str = "The speaker can't set a sleep timer for what is playing now. Use the Sonos app instead.";
/// The speaker answered no to a sleep timer. Its own type, so callers tell it
/// from other refusals without comparing text.
#[derive(Debug)]
pub struct SleepRefused;

impl std::fmt::Display for SleepRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(REFUSED)
    }
}

impl std::error::Error for SleepRefused {}

/// What a person is told when the speaker answers no to the question.
pub const CANT_SAY: &str = "The speaker couldn't say if a sleep timer is set. Check the Sonos app, then try again.";

/// Start the timer (Some) or cancel it (None), and say what happened.
pub fn set(sp: &dyn Speaker, after: Option<Duration>) -> R<String> {
    sp.set_sleep_timer(after).map_err(next_step)?;
    let room = clean_text(&sp.player().room);
    Ok(match after {
        Some(d) => format!("sleep timer set: {room} stops in {}", sleep::left(d)),
        None => format!("sleep timer off on {room}"),
    })
}

/// How long is left, if a timer is set.
pub fn remaining(sp: &dyn Speaker) -> R<Option<Duration>> {
    sp.sleep_timer().map_err(next_step)
}

/// What `sonostune sleep` says when it is asked.
pub fn status(sp: &dyn Speaker) -> R<String> {
    Ok(match remaining(sp)? {
        Some(d) => format!("{} left on the sleep timer on {}.", sleep::left(d), clean_text(&sp.player().room)),
        None => "No sleep timer is set.".into(),
    })
}

/// A speaker that answered no has already said what to do; any other failure means it wasn't reached.
fn next_step(e: Box<dyn std::error::Error + Send + Sync>) -> Box<dyn std::error::Error + Send + Sync> {
    if e.downcast_ref::<SaidNo>().is_some() || e.downcast_ref::<SleepRefused>().is_some() {
        return e;
    }
    "Couldn't reach the speaker. Check that it is on and on the same Wi-Fi, then try again.".into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::FakeSpeaker;

    const WIFI: &str = "Couldn't reach the speaker. Check that it is on and on the same Wi-Fi, then try again.";
    fn mins(m: u64) -> Option<Duration> {
        Some(Duration::from_secs(m * 60))
    }

    #[test]
    fn a_timer_is_set_read_and_cancelled() {
        let sp = FakeSpeaker::new();
        assert_eq!(status(&sp).unwrap(), "No sleep timer is set.");
        assert_eq!(set(&sp, mins(90)).unwrap(), "sleep timer set: Fake Room stops in 1 h 30 min");
        assert_eq!(remaining(&sp).unwrap(), mins(90));
        assert_eq!(status(&sp).unwrap(), "1 h 30 min left on the sleep timer on Fake Room.");
        assert_eq!(set(&sp, None).unwrap(), "sleep timer off on Fake Room");
        assert_eq!(remaining(&sp).unwrap(), None);
        assert_eq!(sp.actions(), ["sleep 5400", "sleep off"]);
    }

    #[test]
    fn setting_again_replaces_the_timer() {
        let sp = FakeSpeaker::new();
        set(&sp, mins(30)).unwrap();
        set(&sp, mins(15)).unwrap();
        assert_eq!(remaining(&sp).unwrap(), mins(15));
    }

    #[test]
    fn a_speaker_that_refuses_keeps_what_it_had_and_says_what_to_do() {
        let sp = FakeSpeaker::new();
        set(&sp, mins(30)).unwrap();
        sp.refuse_sleep(true);
        for after in [mins(10), None] {
            let e = set(&sp, after).unwrap_err().to_string();
            assert_eq!(e, REFUSED);
            assert!(e.contains("Sonos app"));
            assert!(set(&sp, after).unwrap_err().downcast_ref::<SleepRefused>().is_some(), "a refusal is its own type");
        }
        sp.refuse_sleep(false);
        assert_eq!(remaining(&sp).unwrap(), mins(30), "the refused calls changed nothing");
    }

    #[test]
    fn a_refused_question_has_its_own_sentence() {
        let sp = FakeSpeaker::new();
        sp.refuse_sleep(true);
        assert_eq!(remaining(&sp).unwrap_err().to_string(), CANT_SAY);
        assert_eq!(status(&sp).unwrap_err().to_string(), CANT_SAY);
    }

    #[test]
    fn a_speaker_that_cannot_be_reached_says_to_check_the_wifi() {
        let sp = FakeSpeaker::new();
        sp.cut_buttons(true);
        assert_eq!(set(&sp, mins(5)).unwrap_err().to_string(), WIFI);
        sp.fail_reads(true);
        assert_eq!(remaining(&sp).unwrap_err().to_string(), WIFI);
        assert_eq!(status(&sp).unwrap_err().to_string(), WIFI);
    }

    #[test]
    fn the_room_name_is_cleaned() {
        let sp = FakeSpeaker::with_room("Kit\x1b[2Jchen");
        assert_eq!(set(&sp, mins(5)).unwrap(), "sleep timer set: Kit[2Jchen stops in 5 min");
    }
}
