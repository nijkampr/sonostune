//! The speaker's alarms over UPnP (the AlarmClock service). Every speaker in
//! the house keeps the same list, so the one we talk to answers for all.

use super::discovery::rooms;
use super::http::{soap, SoapError, ALARM, AVT};
use super::speaker::UpnpSpeaker;
use super::xml::{attr, escape, tag};
use crate::app::alarms::{cant_change, cant_list};
use crate::app::ports::{AlarmClock, SaidNo, Speaker};
use crate::domain::alarm::{Alarm, AlarmList};
use crate::domain::now::clean_text;
use crate::domain::Player;
use crate::i18n::msg;
use crate::R;

/// The alarms in a ListAlarms reply. The list is XML inside the reply's text,
/// so it is unescaped once to read it and each field's text once more.
pub fn parse_list(reply: &str) -> R<AlarmList> {
    let list = tag(reply, "CurrentAlarmList").ok_or_else(|| msg!("upnp-reply-missing", tag = "CurrentAlarmList", action = "ListAlarms"))?;
    let mut out = AlarmList::default();
    for el in alarm_elements(&list) {
        match el.and_then(alarm_of) {
            Some(a) => out.alarms.push(a),
            None => out.unreadable += 1,
        }
    }
    Ok(out)
}

/// Every opening <Alarm ...> tag (None for one that is cut off). A ">" inside a quoted value does not end it.
fn alarm_elements(xml: &str) -> Vec<Option<&str>> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = xml[from..].find("<Alarm ") {
        let start = from + i;
        let mut quote: Option<char> = None;
        let mut end = None;
        // a tag is cut off when the next one starts (or the text ends) before it is closed
        let mut cut = xml.len();
        for (k, c) in xml[start + 1..].char_indices() {
            let at = start + 1 + k;
            match (quote, c) {
                (None, '"' | '\'') => quote = Some(c),
                (Some(q), c) if c == q => quote = None,
                (None, '<') => {
                    cut = at;
                    break;
                }
                (None, '>') => {
                    end = Some(at + 1);
                    break;
                }
                _ => {}
            }
        }
        match end {
            Some(end) => {
                out.push(Some(&xml[start..end]));
                from = end;
            }
            None => {
                out.push(None);
                from = cut.max(start + 1);
            }
        }
    }
    out
}

/// The number of an alarm, as the speaker says it. None when there is none, or when it holds characters a person can't see (a code
/// for the terminal, a line break): it is printed in commands to paste, and without them it could be the number of another alarm.
fn number(id: &str) -> Option<String> {
    let id = id.trim();
    (!id.is_empty() && clean_text(id) == id).then(|| id.to_string())
}

/// One alarm; None when it has no number (nothing could be done with it).
fn alarm_of(el: &str) -> Option<Alarm> {
    let id = number(&attr(el, "ID")?)?;
    let text = |name: &str| attr(el, name).unwrap_or_default();
    Some(Alarm {
        id,
        start: text("StartTime").trim().to_string(),
        duration: text("Duration").trim().to_string(),
        recurrence: text("Recurrence").trim().to_string(),
        enabled: text("Enabled").trim() == "1",
        room_uuid: text("RoomUUID").trim().to_string(),
        program_uri: text("ProgramURI"),
        program_meta: text("ProgramMetaData"),
        play_mode: text("PlayMode").trim().to_string(),
        volume: text("Volume").trim().to_string(),
        include_linked: text("IncludeLinkedZones").trim().to_string(),
    })
}

/// The arguments of CreateAlarm and UpdateAlarm (the one adds the ID).
pub fn args(a: &Alarm) -> String {
    let id = if a.id.is_empty() { String::new() } else { format!("<ID>{}</ID>", escape(&a.id)) };
    format!(
        "{id}<StartLocalTime>{}</StartLocalTime><Duration>{}</Duration><Recurrence>{}</Recurrence><Enabled>{}</Enabled>\
<RoomUUID>{}</RoomUUID><ProgramURI>{}</ProgramURI><ProgramMetaData>{}</ProgramMetaData><PlayMode>{}</PlayMode>\
<Volume>{}</Volume><IncludeLinkedZones>{}</IncludeLinkedZones>",
        escape(&a.start),
        escape(&a.duration),
        escape(&a.recurrence),
        a.enabled as u8,
        escape(&a.room_uuid),
        escape(&a.program_uri),
        escape(&a.program_meta),
        escape(&a.play_mode),
        escape(&a.volume),
        escape(&a.include_linked),
    )
}

/// The speaker answered, so it said no: put that in words with a next step.
/// A failure to reach it stays as it is (the use case turns it into advice).
fn said_no(e: Box<dyn std::error::Error + Send + Sync>, words: &str) -> Box<dyn std::error::Error + Send + Sync> {
    if e.downcast_ref::<SoapError>().is_none() {
        return e;
    }
    Box::new(SaidNo(words.into()))
}

/// The speaker's local time from the answer to GetTimeNow (the AlarmClock service answers CurrentUTCTime, CurrentLocalTime,
/// CurrentTimeZone and CurrentTimeGeneration). Only the local time is read. None when it is not there or does not read.
fn parse_time_now(reply: &str) -> Option<crate::domain::alarm::SpeakerTime> {
    crate::domain::alarm::SpeakerTime::parse(&tag(reply, "CurrentLocalTime")?)
}

/// The alarm that rings, from the answer to GetRunningAlarmProperties (AVTransport answers AlarmID, GroupID and
/// LoggedStartTime). None when there is no number in it, or it is 0.
fn parse_running(reply: &str) -> Option<String> {
    tag(reply, "AlarmID").and_then(|i| number(&i)).filter(|i| i != "0")
}

/// The arguments of SnoozeAlarm: this long, as HH:MM:SS.
fn snooze_args(minutes: u16) -> String {
    format!("<InstanceID>0</InstanceID><Duration>{:02}:{:02}:00</Duration>", minutes / 60, minutes % 60)
}

impl AlarmClock for UpnpSpeaker {
    fn alarms(&self) -> R<AlarmList> {
        let reply = soap(&self.player().address, ALARM, "ListAlarms", "").map_err(|e| said_no(e, &cant_list()))?;
        parse_list(&reply)
    }

    fn rooms(&self) -> R<Vec<Player>> {
        rooms(&self.player().address)
    }

    fn create(&self, alarm: &Alarm) -> R<String> {
        let reply = soap(&self.player().address, ALARM, "CreateAlarm", &args(&Alarm { id: String::new(), ..alarm.clone() })).map_err(|e| said_no(e, &cant_change()))?;
        Ok(tag(&reply, "AssignedID").and_then(|i| number(&i)).unwrap_or_default())
    }

    fn update(&self, alarm: &Alarm) -> R<()> {
        soap(&self.player().address, ALARM, "UpdateAlarm", &args(alarm)).map(|_| ()).map_err(|e| said_no(e, &cant_change()))
    }

    fn time_now(&self) -> R<Option<crate::domain::alarm::SpeakerTime>> {
        let reply = soap(&self.player().address, ALARM, "GetTimeNow", "")?;
        Ok(parse_time_now(&reply))
    }

    /// Not tried on a real speaker yet. A speaker with no alarm ringing is expected to answer with a UPnP error, which
    /// reads as "none"; any other failure (no answer, UPnP switched off) stays an error.
    fn running_alarm(&self) -> R<Option<String>> {
        match soap(&self.player().address, AVT, "GetRunningAlarmProperties", "<InstanceID>0</InstanceID>") {
            Ok(reply) => Ok(parse_running(&reply)),
            Err(e) => match e.downcast_ref::<SoapError>() {
                Some(refused) if refused.upnp.is_some() => Ok(None),
                _ => Err(e),
            },
        }
    }

    fn snooze(&self, minutes: u16) -> R<()> {
        soap(&self.player().address, AVT, "SnoozeAlarm", &snooze_args(minutes)).map(|_| ()).map_err(|e| said_no(e, &msg!("alarm-snooze-cant")))
    }

    fn destroy(&self, id: &str) -> R<()> {
        soap(&self.player().address, ALARM, "DestroyAlarm", &format!("<ID>{}</ID>", escape(id))).map(|_| ()).map_err(|e| said_no(e, &cant_change()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the speaker sends back: the list is escaped once as the reply's text.
    fn reply(list: &str) -> String {
        format!("<CurrentAlarmList>{}</CurrentAlarmList><CurrentAlarmListVersion>RINCON_A:12</CurrentAlarmListVersion>", escape(list))
    }

    const CHIME: &str = r#"<Alarm ID="14" StartTime="07:00:00" Duration="02:00:00" Recurrence="DAILY" Enabled="1" RoomUUID="RINCON_000E58FE3AEA01400" ProgramURI="x-rincon-buzzer:0" ProgramMetaData="" PlayMode="SHUFFLE_NOREPEAT" Volume="25" IncludeLinkedZones="0"/>"#;

    /// A playlist from the Sonos app: the metadata is XML inside an attribute, with an & in the title.
    fn playlist() -> String {
        let meta = r#"<DIDL-Lite xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:r="urn:schemas-rinconnetworks-com:metadata-1-0/" xmlns="urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/"><item id="1006206cplaylist%3a3" parentID="" restricted="true"><dc:title>Rise &amp; Shine</dc:title><upnp:class xmlns:upnp="urn:schemas-upnp-org:metadata-1-0/upnp/">object.container.playlistContainer</upnp:class></item></DIDL-Lite>"#;
        format!(
            r#"<Alarm ID="3" StartTime="06:45:00" Duration="00:30:00" Recurrence="ON_12345" Enabled="0" RoomUUID="RINCON_B01400" ProgramURI="x-rincon-cpcontainer:1006206cplaylist%3a3" ProgramMetaData="{}" PlayMode="NORMAL" Volume="12" IncludeLinkedZones="1"/>"#,
            escape(meta)
        )
    }

    /// What GetTimeNow answers (the argument names are the service's own, as listed by SoCo-like libraries; the values are made up).
    const TIME_NOW: &str = "<CurrentUTCTime>2026-12-08 06:01:12</CurrentUTCTime><CurrentLocalTime>2026-12-08 07:01:12</CurrentLocalTime><CurrentTimeZone>FFFFFF</CurrentTimeZone><CurrentTimeGeneration>3</CurrentTimeGeneration>";

    #[test]
    fn the_speakers_local_time_is_read_from_get_time_now_and_not_the_utc_time() {
        let t = parse_time_now(TIME_NOW).unwrap();
        assert_eq!((t.time.hour, t.time.minute, t.weekday), (7, 1, 2), "local, not 06:01 UTC; 8 December 2026 is a Tuesday");
        // the same answer with the parts in another order, and with space around the text
        let swapped = "<CurrentLocalTime> 2026-12-08 07:01:12 </CurrentLocalTime><CurrentUTCTime>2026-12-08 06:01:12</CurrentUTCTime>";
        assert_eq!(parse_time_now(swapped), parse_time_now(TIME_NOW));
        // no local time, or one that does not read, is no answer, never a guess from the UTC time
        assert_eq!(parse_time_now("<CurrentUTCTime>2026-12-08 06:01:12</CurrentUTCTime>"), None);
        assert_eq!(parse_time_now("<CurrentLocalTime>soon</CurrentLocalTime>"), None);
        assert_eq!(parse_time_now(""), None);
    }

    #[test]
    fn the_running_alarm_is_read_from_its_number_and_zero_or_nothing_is_none() {
        assert_eq!(parse_running("<AlarmID>14</AlarmID><GroupID>RINCON_A:5</GroupID><LoggedStartTime>20261224T070000</LoggedStartTime>"), Some("14".into()));
        assert_eq!(parse_running("<AlarmID> 14 </AlarmID>"), Some("14".into()));
        for none in ["<AlarmID>0</AlarmID>", "<AlarmID></AlarmID>", "<GroupID>x</GroupID>", ""] {
            assert_eq!(parse_running(none), None, "{none:?}");
        }
        // a number with a code for the terminal or a line break in it is never used in a request or printed in a command
        for odd in ["1\u{1b}[31m4", "1\n4", "14\u{202e}", "1\u{7}4"] {
            assert_eq!(parse_running(&format!("<AlarmID>{odd}</AlarmID>")), None, "{odd:?}");
        }
    }

    #[test]
    fn a_snooze_is_sent_as_hours_minutes_and_seconds() {
        assert_eq!(snooze_args(10), "<InstanceID>0</InstanceID><Duration>00:10:00</Duration>");
        assert_eq!(snooze_args(90), "<InstanceID>0</InstanceID><Duration>01:30:00</Duration>");
    }

    #[test]
    fn a_change_of_time_sends_every_other_field_as_the_speaker_gave_it() {
        use crate::domain::alarm::TimeOfDay;
        // an alarm from the Sonos app: a service's playlist, a shuffle mode, a length and days we do not name, and an & in the title
        let list = parse_list(&reply(&format!("<Alarms>{}</Alarms>", playlist().replace("ON_12345", "ON_1235").replace("NORMAL", "SHUFFLE_REPEAT").replace("00:30:00", "00:45:00")))).unwrap();
        let old = &list.alarms[0];
        let new = old.with_time(TimeOfDay { hour: 7, minute: 15 });
        let (before, after) = (args(old), args(&new));
        assert_eq!(after, before.replace("<StartLocalTime>06:45:00</StartLocalTime>", "<StartLocalTime>07:15:00</StartLocalTime>"), "only the time differs, byte for byte");
        assert_eq!(tag(&after, "ProgramMetaData").unwrap(), old.program_meta);
        assert!(after.contains("<Enabled>0</Enabled>") && after.contains("<PlayMode>SHUFFLE_REPEAT</PlayMode>") && after.contains("<Recurrence>ON_1235</Recurrence>"));
    }

    #[test]
    fn a_chime_alarm_reads_with_every_field() {
        let l = parse_list(&reply(&format!("<Alarms>{CHIME}</Alarms>"))).unwrap();
        assert_eq!(l.unreadable, 0);
        let a = &l.alarms[0];
        assert_eq!(
            (a.id.as_str(), a.start.as_str(), a.duration.as_str(), a.recurrence.as_str(), a.enabled, a.room_uuid.as_str()),
            ("14", "07:00:00", "02:00:00", "DAILY", true, "RINCON_000E58FE3AEA01400")
        );
        assert_eq!((a.program_uri.as_str(), a.play_mode.as_str(), a.volume.as_str(), a.include_linked.as_str()), ("x-rincon-buzzer:0", "SHUFFLE_NOREPEAT", "25", "0"));
        assert_eq!(a.plays(), "the Sonos chime");
    }

    #[test]
    fn metadata_survives_both_layers_of_escaping() {
        let l = parse_list(&reply(&format!("<Alarms>{CHIME}{}</Alarms>", playlist()))).unwrap();
        assert_eq!(l.alarms.len(), 2);
        let p = &l.alarms[1];
        assert!(p.program_meta.starts_with("<DIDL-Lite xmlns:dc=") && p.program_meta.contains("<dc:title>Rise &amp; Shine</dc:title>"), "{}", p.program_meta);
        assert_eq!(p.plays(), "Rise & Shine");
        assert!(!p.enabled);
        assert_eq!(p.recurrence, "ON_12345");
        // sent back, the metadata is escaped once, so the speaker reads exactly the text it gave us
        let sent = args(p);
        let back = tag(&sent, "ProgramMetaData").unwrap();
        assert_eq!(back, p.program_meta, "byte for byte");
        assert!(!sent.contains("<DIDL-Lite"), "no raw markup in the request");
    }

    /// What the Sonos app writes for an alarm on a radio favourite (made-up ids). A new alarm of ours
    /// must carry the same program and the same fields, in the same order.
    #[test]
    fn an_alarm_on_a_favourite_is_written_like_the_one_the_sonos_app_makes() {
        use crate::domain::alarm::{Program, Recurrence, TimeOfDay};
        use crate::domain::library::Entry;
        let meta = r#"<DIDL-Lite xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:upnp="urn:schemas-upnp-org:metadata-1-0/upnp/" xmlns:r="urn:schemas-rinconnetworks-com:metadata-1-0/" xmlns="urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/"><item id="R:0/0/7" parentID="R:0/0" restricted="true"><dc:title>Morning &amp; Co</dc:title><upnp:class>object.item.audioItem.audioBroadcast</upnp:class><desc id="cdudn" nameSpace="urn:schemas-rinconnetworks-com:metadata-1-0/">SA_RINCON65031_X_#Svc65031-0-Token</desc></item></DIDL-Lite>"#;
        let uri = "x-sonosapi-stream:s1234?sid=254&flags=8224&sn=0";
        let app = format!(
            r#"<Alarm ID="9" StartTime="07:30:00" Duration="01:00:00" Recurrence="WEEKDAYS" Enabled="1" RoomUUID="RINCON_FAKE01400" ProgramURI="{}" ProgramMetaData="{}" PlayMode="NORMAL" Volume="20" IncludeLinkedZones="0"/>"#,
            escape(uri),
            escape(meta)
        );
        let app = parse_list(&reply(&format!("<Alarms>{app}</Alarms>"))).unwrap().alarms.remove(0);
        let entry = Entry { title: "Morning & Co".into(), uri: uri.into(), meta: meta.into(), ..Default::default() };
        let ours = Alarm::new(TimeOfDay { hour: 7, minute: 30 }, &Recurrence::Weekdays, "RINCON_FAKE01400", 20).with_program(&Program::from_entry(&entry));
        let (sent_app, sent_ours) = (args(&app), args(&Alarm { id: String::new(), ..ours.clone() }));
        assert_eq!(sent_app.replacen("<ID>9</ID>", "", 1), sent_ours, "every field, and the program byte for byte");
        assert_eq!(ours.plays(), "Morning & Co");
        // the settings folder and the screen get the name only
        assert!(!format!("{ours:?}").contains("Svc65031") && !ours.plays().contains("Svc65031"));
    }

    #[test]
    fn an_empty_list_or_empty_text_is_no_alarms() {
        for r in [reply("<Alarms></Alarms>"), reply(""), "<CurrentAlarmList></CurrentAlarmList>".into()] {
            assert_eq!(parse_list(&r).unwrap(), AlarmList::default(), "{r}");
        }
    }

    #[test]
    fn a_reply_without_the_list_is_an_error_not_a_panic() {
        for r in ["", "<x/>", "<CurrentAlarmList>unterminated", "garbage < & >"] {
            assert!(parse_list(r).is_err(), "{r:?}");
        }
    }

    #[test]
    fn odd_alarms_are_read_as_far_as_possible_and_never_panic() {
        let odd = [
            r#"<Alarm StartTime="07:00:00" Enabled="1"/>"#,           // no number
            r#"<Alarm ID="" StartTime="07:00:00"/>"#,                  // empty number
            r#"<Alarm ID="21"/>"#,                                      // nothing else
            r#"<Alarm ID="22" StartTime="soon" Recurrence="ON_9" Volume="loud" Enabled="yes"/>"#,
            r#"<Alarm ID="23" ProgramMetaData="a > b" Volume="5"/>"#, // a ">" in a value
            r#"<Alarm ID="24" Volume="5""#,                             // cut off
        ];
        let l = parse_list(&reply(&format!("<Alarms>{}</Alarms>", odd.join("")))).unwrap();
        assert_eq!(l.unreadable, 3, "the two without a number and the one cut off are counted");
        let ids: Vec<&str> = l.alarms.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["21", "22", "23"]);
        let again = parse_list(&reply(r#"<Alarms><Alarm ID="30" Volume="5"<Alarm ID="31"/></Alarms>"#)).unwrap();
        assert_eq!((again.unreadable, again.alarms.len()), (1, 1), "a cut-off tag does not swallow the next alarm");
        let a = &l.alarms[1];
        assert_eq!((a.time_words().as_str(), a.volume_percent(), a.enabled), ("soon", None, false));
        assert_eq!(a.recurrence, "ON_9", "kept as it came");
        assert_eq!(l.alarms[2].program_meta, "a > b");
        assert_eq!(l.alarms[2].volume, "5", "a value after a '>' in a quoted value is still read");
    }

    #[test]
    fn a_number_with_characters_a_person_cannot_see_is_no_number() {
        assert_eq!(number(" 12 ").as_deref(), Some("12"));
        assert_eq!(number("9; x").as_deref(), Some("9; x"), "odd, but it can be seen and is quoted");
        for bad in ["", " ", "1\u{1b}[2K2", "1\r2", "1\n2", "1\u{202e}2"] {
            assert_eq!(number(bad), None, "{bad:?}");
        }
        let hidden = CHIME.replacen(" ID=\"", " ID=\"1\u{202e}", 1);
        assert_ne!(hidden, CHIME);
        assert!(alarm_of(&hidden).is_none() && alarm_of(CHIME).is_some());
    }

    #[test]
    fn markup_in_text_fields_cannot_end_the_request_early() {
        let mut a = alarm_of(CHIME).unwrap();
        a.program_uri = "x</ProgramURI><Evil/>".into();
        a.id = "1</ID>".into();
        let s = args(&a);
        assert!(!s.contains("<Evil/>") && !s.contains("1</ID></ID>"));
        assert_eq!(tag(&s, "ProgramURI").unwrap(), "x</ProgramURI><Evil/>");
    }

    #[test]
    fn the_bodies_have_the_fields_in_the_speakers_order() {
        let mut a = alarm_of(CHIME).unwrap();
        let order = "<StartLocalTime>07:00:00</StartLocalTime><Duration>02:00:00</Duration><Recurrence>DAILY</Recurrence><Enabled>1</Enabled>\
<RoomUUID>RINCON_000E58FE3AEA01400</RoomUUID><ProgramURI>x-rincon-buzzer:0</ProgramURI><ProgramMetaData></ProgramMetaData>\
<PlayMode>SHUFFLE_NOREPEAT</PlayMode><Volume>25</Volume><IncludeLinkedZones>0</IncludeLinkedZones>";
        assert_eq!(args(&a), format!("<ID>14</ID>{order}"), "UpdateAlarm");
        a.id = String::new();
        assert_eq!(args(&a), order, "CreateAlarm");
    }

    #[test]
    fn create_and_update_send_the_same_fields_and_only_update_has_the_number() {
        let mut a = alarm_of(CHIME).unwrap();
        let update = args(&a);
        a.id = String::new();
        let create = args(&a);
        assert!(update.starts_with("<ID>14</ID><StartLocalTime>07:00:00</StartLocalTime>"));
        assert!(create.starts_with("<StartLocalTime>07:00:00</StartLocalTime>") && !create.contains("<ID>"));
        assert_eq!(update.replacen("<ID>14</ID>", "", 1), create);
        for field in ["Duration", "Recurrence", "Enabled", "RoomUUID", "ProgramURI", "ProgramMetaData", "PlayMode", "Volume", "IncludeLinkedZones"] {
            assert!(create.contains(&format!("<{field}>")), "{field}");
        }
        assert!(create.contains("<Enabled>1</Enabled>"));
    }
}
