//! Alarms: list them, make one, turn one on or off, remove one.
//!
//! The speaker's own alarms are used, so the Sonos app shows the same ones.
//! Times are the speaker's own clock; nothing here reads this computer's.

use super::ports::{AlarmClock, SaidNo};
use crate::domain::alarm::{Alarm, Recurrence, TimeOfDay};
use crate::domain::now::clean_text;
use crate::domain::Player;
use crate::R;

/// What a person is told when the speaker answers no to the list.
pub const CANT_LIST: &str = "The speaker couldn't say what alarms it has. Check the Sonos app, then try again.";
/// What a person is told when the speaker answers no to a change.
pub const CANT_CHANGE: &str = "The speaker said no to that alarm change. Check the Sonos app, then try again.";
const WIFI: &str = "Couldn't reach the speaker. Check that it is on and on the same Wi-Fi, then try again.";
/// Said for an alarm in a room we can't name (switched off, or not on the network right now).
pub const OTHER_ROOM: &str = "another room";

/// One alarm, and where it rings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub alarm: Alarm,
    /// None for an alarm in the room we control; the room's name for any other.
    pub room: Option<String>,
}

impl Row {
    /// "07:00, Mon to Fri, the Sonos chime at volume 25", then the room when it isn't this one.
    pub fn summary(&self) -> String {
        let a = &self.alarm;
        let volume = a.volume_percent().map(|v| format!(" at volume {v}")).unwrap_or_default();
        let room = self.room.as_ref().map(|r| format!(", in {r}")).unwrap_or_default();
        format!("{}, {}, {}{volume}{room}", a.time_words(), a.days().words(), a.plays())
    }
}

/// Every alarm in the house: this room's first, then the others by room.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    pub rows: Vec<Row>,
    /// Alarms the speaker listed that we couldn't read, so they can't be shown or changed here.
    pub unreadable: usize,
}

pub fn list(ac: &dyn AlarmClock, me: &Player) -> R<Listing> {
    let found = ac.alarms().map_err(|e| next_step(e))?;
    // without names the other rooms still show, just not by name
    let rooms = ac.rooms().unwrap_or_default();
    let mut rows: Vec<Row> = found
        .alarms
        .into_iter()
        .map(|alarm| {
            let room = (alarm.room_uuid != me.uuid).then(|| match rooms.iter().find(|p| p.uuid == alarm.room_uuid) {
                Some(p) if !clean_text(&p.room).is_empty() => clean_text(&p.room),
                _ => OTHER_ROOM.into(),
            });
            Row { alarm, room }
        })
        .collect();
    rows.sort_by_cached_key(|r| (r.room.is_some(), r.room.clone(), r.alarm.start.clone(), r.alarm.id.parse::<u64>().unwrap_or(u64::MAX), r.alarm.id.clone()));
    Ok(Listing { rows, unreadable: found.unreadable })
}

/// Make an alarm in this room that plays the Sonos chime, and say what was made.
pub fn add(ac: &dyn AlarmClock, me: &Player, time: TimeOfDay, days: &Recurrence, volume: u8) -> R<String> {
    let mut alarm = Alarm::new(time, days, &me.uuid, volume);
    alarm.id = ac.create(&alarm).map_err(|e| next_step(e))?;
    let row = Row { alarm, room: Some(clean_text(&me.room)) };
    let once = if *days == Recurrence::Once { " It rings once. Add --days daily or --days mon,wed to repeat it." } else { "" };
    let stop = " It rings for up to an hour. To stop it, pause the speaker or run sonostune pause.";
    Ok(match row.alarm.id.as_str() {
        "" => format!("added an alarm: {}. It is on.{stop}{once}", row.summary()),
        id => format!("added alarm {id}: {}. It is on.{stop}{once}", row.summary()),
    })
}

/// Turn an alarm on or off and leave everything else about it as it was.
pub fn set_enabled(ac: &dyn AlarmClock, id: &str, on: bool) -> R<String> {
    let a = find(ac, id)?;
    let word = if on { "on" } else { "off" };
    let name = format!("alarm {} ({}, {})", a.id, a.time_words(), a.days().words());
    if a.enabled == on {
        return Ok(format!("{name} is already {word}."));
    }
    ac.update(&a.with_enabled(on)).map_err(|e| next_step(e))?;
    Ok(format!("{name} is now {word}."))
}

pub fn remove(ac: &dyn AlarmClock, id: &str) -> R<String> {
    let a = find(ac, id)?;
    ac.destroy(&a.id).map_err(|e| next_step(e))?;
    Ok(format!("removed alarm {} ({}, {})", a.id, a.time_words(), a.days().words()))
}

/// The alarm with this number, as the speaker has it now.
fn find(ac: &dyn AlarmClock, id: &str) -> R<Alarm> {
    let id = id.trim();
    let found = ac.alarms().map_err(|e| next_step(e))?;
    found.alarms.into_iter().find(|a| !id.is_empty() && a.id == id).ok_or_else(|| {
        format!("There is no alarm {}. Run sonostune alarm list to see the alarms.", clean_text(id)).into()
    })
}

/// A speaker that answered no has already said what to do; any other failure means it wasn't reached.
fn next_step(e: Box<dyn std::error::Error + Send + Sync>) -> Box<dyn std::error::Error + Send + Sync> {
    if e.downcast_ref::<SaidNo>().is_some() {
        return e;
    }
    WIFI.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::FakeSpeaker;
    use crate::app::ports::Speaker;

    fn at(h: u8, m: u8) -> TimeOfDay {
        TimeOfDay { hour: h, minute: m }
    }

    fn other(id: &str, start: &str, room: &str) -> Alarm {
        Alarm { id: id.into(), start: start.into(), ..Alarm::new(at(0, 0), &Recurrence::Daily, room, 30) }
    }

    #[test]
    fn nothing_listed_when_there_are_no_alarms() {
        let sp = FakeSpeaker::new();
        assert_eq!(list(&sp, sp.player()).unwrap(), Listing::default());
    }

    #[test]
    fn an_added_alarm_is_in_this_room_and_plays_the_chime() {
        let sp = FakeSpeaker::new();
        let said = add(&sp, sp.player(), at(7, 30), &Recurrence::Weekdays, 20).unwrap();
        assert_eq!(said, "added alarm 1: 07:30, Mon to Fri, the Sonos chime at volume 20, in Fake Room. It is on. It rings for up to an hour. To stop it, pause the speaker or run sonostune pause.");
        let l = list(&sp, sp.player()).unwrap();
        assert_eq!(l.rows.len(), 1);
        assert_eq!(l.rows[0].room, None, "this room is not named");
        assert!(l.rows[0].alarm.enabled);
        assert_eq!(l.rows[0].alarm.program_uri, "x-rincon-buzzer:0");
        assert_eq!(l.rows[0].alarm.room_uuid, "RINCON_FAKE01400");
        assert_eq!(l.rows[0].alarm.recurrence, "WEEKDAYS");
        assert_eq!(l.rows[0].summary(), "07:30, Mon to Fri, the Sonos chime at volume 20");
    }

    #[test]
    fn a_one_off_alarm_says_it_rings_once() {
        let sp = FakeSpeaker::new();
        let said = add(&sp, sp.player(), at(6, 0), &Recurrence::Once, 20).unwrap();
        assert!(said.contains("Once") && said.contains("up to an hour") && said.ends_with("It rings once. Add --days daily or --days mon,wed to repeat it."), "{said}");
    }

    #[test]
    fn other_rooms_are_listed_after_this_one_with_their_name() {
        let sp = FakeSpeaker::new();
        sp.set_rooms(&[("RINCON_K", "Kitchen"), ("RINCON_B", "Be\x1b[2Jd")]);
        sp.put_alarm(other("5", "06:00:00", "RINCON_K"));
        sp.put_alarm(other("6", "05:00:00", "RINCON_GONE"));
        sp.put_alarm(other("7", "09:00:00", "RINCON_FAKE01400"));
        sp.put_alarm(other("8", "08:00:00", "RINCON_B"));
        sp.put_alarm(other("9", "06:00:00", "RINCON_FAKE01400"));
        let l = list(&sp, sp.player()).unwrap();
        let shown: Vec<(&str, Option<&str>)> = l.rows.iter().map(|r| (r.alarm.id.as_str(), r.room.as_deref())).collect();
        assert_eq!(
            shown,
            [("9", None), ("7", None), ("8", Some("Be[2Jd")), ("5", Some("Kitchen")), ("6", Some("another room"))],
            "this room first by time, then rooms by name, rooms we can't name last; a room we can't name is plain words, never its code"
        );
        assert_eq!(l.rows[3].summary(), "06:00, Every day, the Sonos chime at volume 30, in Kitchen");
    }

    #[test]
    fn rooms_we_cannot_look_up_do_not_stop_the_list() {
        let sp = FakeSpeaker::new();
        sp.put_alarm(other("5", "06:00:00", "RINCON_K"));
        sp.fail_alarm_rooms(true);
        let l = list(&sp, sp.player()).unwrap();
        assert_eq!(l.rows[0].room.as_deref(), Some("another room"));
    }

    #[test]
    fn alarms_with_no_number_are_counted_not_hidden() {
        let sp = FakeSpeaker::new();
        sp.set_unreadable(2);
        assert_eq!(list(&sp, sp.player()).unwrap().unreadable, 2);
    }

    #[test]
    fn on_and_off_change_only_the_flag() {
        let sp = FakeSpeaker::new();
        let mut a = other("14", "07:00:00", "RINCON_FAKE01400");
        a.program_uri = "x-rincon-cpcontainer:1006206cplaylist%3a1".into();
        a.program_meta = "<DIDL-Lite><dc:title>Morning &amp; Coffee</dc:title></DIDL-Lite>".into();
        a.recurrence = "ON_0123456".into();
        a.duration = "02:00:00".into();
        a.play_mode = "SHUFFLE_NOREPEAT".into();
        a.include_linked = "1".into();
        sp.put_alarm(a.clone());
        assert_eq!(set_enabled(&sp, "14", false).unwrap(), "alarm 14 (07:00, Every day) is now off.");
        assert_eq!(sp.stored_alarms(), [a.with_enabled(false)], "everything else, down to the metadata, is as it was");
        assert_eq!(set_enabled(&sp, " 14 ", true).unwrap(), "alarm 14 (07:00, Every day) is now on.");
        assert_eq!(sp.stored_alarms(), [a.clone()]);
        assert_eq!(sp.alarm_calls(), ["update 14", "update 14"]);
    }

    #[test]
    fn already_on_or_off_is_said_and_not_sent() {
        let sp = FakeSpeaker::new();
        sp.put_alarm(other("14", "07:00:00", "RINCON_FAKE01400"));
        assert_eq!(set_enabled(&sp, "14", true).unwrap(), "alarm 14 (07:00, Every day) is already on.");
        assert!(sp.alarm_calls().is_empty());
    }

    #[test]
    fn removing_takes_it_away_and_says_which() {
        let sp = FakeSpeaker::new();
        sp.put_alarm(other("14", "07:00:00", "RINCON_FAKE01400"));
        sp.put_alarm(other("15", "08:00:00", "RINCON_FAKE01400"));
        assert_eq!(remove(&sp, "14").unwrap(), "removed alarm 14 (07:00, Every day)");
        assert_eq!(sp.stored_alarms().iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["15"]);
        assert_eq!(sp.alarm_calls(), ["destroy 14"]);
    }

    #[test]
    fn an_unknown_number_says_what_to_do_and_changes_nothing() {
        let sp = FakeSpeaker::new();
        sp.put_alarm(other("14", "07:00:00", "RINCON_FAKE01400"));
        for bad in ["99", "", " ", "1x", "14 15", "-1", "\x1b[2J"] {
            for e in [set_enabled(&sp, bad, false).unwrap_err().to_string(), remove(&sp, bad).unwrap_err().to_string()] {
                assert!(e.starts_with("There is no alarm ") && e.ends_with("Run sonostune alarm list to see the alarms."), "{bad:?}: {e}");
                assert!(!e.contains('\x1b'));
            }
        }
        assert_eq!(sp.stored_alarms().len(), 1);
        assert!(sp.alarm_calls().is_empty());
    }

    #[test]
    fn a_speaker_that_says_no_keeps_its_alarms_and_says_what_to_do() {
        let sp = FakeSpeaker::new();
        sp.put_alarm(other("14", "07:00:00", "RINCON_FAKE01400"));
        sp.refuse_alarm_changes(true);
        assert_eq!(add(&sp, sp.player(), at(7, 0), &Recurrence::Daily, 20).unwrap_err().to_string(), CANT_CHANGE);
        assert_eq!(set_enabled(&sp, "14", false).unwrap_err().to_string(), CANT_CHANGE);
        assert_eq!(remove(&sp, "14").unwrap_err().to_string(), CANT_CHANGE);
        sp.refuse_alarm_changes(false);
        sp.refuse_alarms(true);
        assert_eq!(list(&sp, sp.player()).unwrap_err().to_string(), CANT_LIST);
        assert_eq!(set_enabled(&sp, "14", false).unwrap_err().to_string(), CANT_LIST, "it can't even be looked up");
        assert!(CANT_CHANGE.contains("Sonos app") && CANT_LIST.contains("Sonos app"));
        sp.refuse_alarms(false);
        assert_eq!(sp.stored_alarms().len(), 1);
        assert!(sp.stored_alarms()[0].enabled);
    }

    #[test]
    fn a_speaker_that_cannot_be_reached_says_to_check_the_wifi() {
        let sp = FakeSpeaker::new();
        sp.put_alarm(other("14", "07:00:00", "RINCON_FAKE01400"));
        sp.cut_alarms(true);
        for e in [
            list(&sp, sp.player()).unwrap_err(),
            add(&sp, sp.player(), at(7, 0), &Recurrence::Daily, 20).unwrap_err(),
            set_enabled(&sp, "14", false).unwrap_err(),
            remove(&sp, "14").unwrap_err(),
        ] {
            assert_eq!(e.to_string(), WIFI);
        }
        assert_eq!(sp.stored_alarms().len(), 1);
    }

    #[test]
    fn the_room_name_is_cleaned() {
        let sp = FakeSpeaker::with_room("Kit\x1b[2Jchen");
        let said = add(&sp, sp.player(), at(7, 0), &Recurrence::Daily, 20).unwrap();
        assert!(said.contains("in Kit[2Jchen. It is on."), "{said}");
    }
}
