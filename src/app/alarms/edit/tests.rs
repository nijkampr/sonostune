use super::*;
use crate::app::fakes::{FakeSpeaker, MemStore};
use crate::domain::alarm::SpeakerTime;
use crate::domain::library::Entry;
use std::sync::atomic::Ordering;

const ME: &str = "RINCON_FAKE01400";
const KITCHEN: &str = "RINCON_K";
const OFFICE: &str = "RINCON_O";

fn at(h: u8, m: u8) -> TimeOfDay {
    TimeOfDay { hour: h, minute: m }
}

/// Three rooms: the speaker under test ("Fake Room"), Kitchen and Office.
fn house() -> (FakeSpeaker, MemStore) {
    let sp = FakeSpeaker::new();
    sp.set_rooms(&[(ME, "Fake Room"), (KITCHEN, "Kitchen"), (OFFICE, "Office")]);
    (sp, MemStore::default())
}

fn names(rooms: &[&str]) -> Vec<String> {
    rooms.iter().map(|r| r.to_string()).collect()
}

fn rules_of(store: &MemStore) -> Vec<String> {
    store.load_auto().unwrap().rules.iter().map(Rule::to_line).collect()
}

fn only(sp: &FakeSpeaker, id: &str) -> Alarm {
    sp.stored_alarms().into_iter().find(|a| a.id == id).unwrap()
}

fn time(h: u8, m: u8) -> Change {
    Change { time: Some(at(h, m)), ..Default::default() }
}

fn edit(sp: &FakeSpeaker, store: &MemStore, id: &str, change: &Change) -> R<String> {
    edit_under(sp, store, sp.player(), id, None, change, soft::Where::Command)
}

fn favourite(title: &str, uri: &str) -> Program {
    Program::from_entry(&Entry { title: title.into(), uri: uri.into(), meta: format!("<DIDL-Lite><item><dc:title>{title}</dc:title><desc>SA_RINCON65031_X_#Svc65031-0-Token</desc></item></DIDL-Lite>"), ..Default::default() })
}

/// An alarm the Sonos app made on a streaming service: a shuffle mode, a length and days we have no word for, and a
/// description with account details in it.
fn app_alarm() -> Alarm {
    Alarm {
        id: "9".into(),
        start: "07:30:00".into(),
        duration: "00:45:00".into(),
        recurrence: "ON_135".into(),
        enabled: true,
        room_uuid: ME.into(),
        program_uri: "x-sonosapi-stream:s1234?sid=254&flags=8224&sn=0".into(),
        program_meta: "<DIDL-Lite><item><dc:title>Morning &amp; Co</dc:title><desc>SA_RINCON65031_X_#Svc65031-0-Token</desc></item></DIDL-Lite>".into(),
        play_mode: "SHUFFLE_REPEAT".into(),
        volume: "18".into(),
        include_linked: "0".into(),
    }
}

fn plain(sp: &FakeSpeaker, id: &str, h: u8, m: u8) {
    sp.put_alarm(Alarm { id: id.into(), ..Alarm::new(at(h, m), &Recurrence::Daily, ME, 20) });
}

/// An alarm made by `alarm add --with`, as the program makes it.
fn with_rooms(sp: &FakeSpeaker, store: &MemStore, rooms: &[&str]) -> String {
    super::super::add_under(sp, store, sp.player(), at(7, 0), &Recurrence::Weekdays, 25, None, &names(rooms)).unwrap();
    sp.stored_alarms().last().unwrap().id.clone()
}

fn soft_alarm(sp: &FakeSpeaker, store: &MemStore, to: u8, mins: u64) -> String {
    soft::add(sp, store, sp.player(), at(7, 0), &Recurrence::Weekdays, to, None, Duration::from_secs(mins * 60)).unwrap();
    sp.stored_alarms().last().unwrap().id.clone()
}

// ------------------------------------------------------------------------------------------ what changes

#[test]
fn a_new_time_changes_the_time_and_hands_every_other_field_back_as_the_speaker_gave_it() {
    let (sp, store) = house();
    sp.put_alarm(app_alarm());
    let said = edit(&sp, &store, "9", &time(8, 5)).unwrap();
    assert!(said.contains("Changed alarm 9") && said.contains("08:05"), "{said}");
    assert_eq!(only(&sp, "9"), Alarm { start: "08:05:00".into(), ..app_alarm() }, "the streaming service, the shuffle, the length and the days are as they were");
    assert_eq!(sp.alarm_calls(), ["update 9"]);
}

#[test]
fn each_field_changes_alone() {
    let radio = favourite("Radio", "x-rincon-cpcontainer:2");
    let cases: Vec<(Change, Alarm)> = vec![
        (Change { days: Some(Recurrence::Weekends), ..Default::default() }, Alarm { recurrence: "WEEKENDS".into(), ..app_alarm() }),
        (Change { days: Some(Recurrence::parse_typed("mon,wed,fri").unwrap()), ..Default::default() }, Alarm { recurrence: "ON_135".into(), ..app_alarm() }),
        (Change { days: Some(Recurrence::Once), ..Default::default() }, Alarm { recurrence: "ONCE".into(), ..app_alarm() }),
        (Change { volume: Some(40), ..Default::default() }, Alarm { volume: "40".into(), ..app_alarm() }),
        (Change { length: Some(90), ..Default::default() }, Alarm { duration: "01:30:00".into(), ..app_alarm() }),
        (Change { length: Some(15), ..Default::default() }, Alarm { duration: "00:15:00".into(), ..app_alarm() }),
        (Change { music: Some(None), ..Default::default() }, Alarm { program_uri: "x-rincon-buzzer:0".into(), program_meta: String::new(), ..app_alarm() }),
        (Change { music: Some(Some(radio.clone())), ..Default::default() }, app_alarm().with_program(&radio)),
    ];
    for (change, want) in cases {
        let (sp, store) = house();
        sp.put_alarm(app_alarm());
        let result = edit(&sp, &store, "9", &change);
        // the days that were there already are no change at all
        if want == app_alarm() {
            assert!(result.unwrap().contains("already like that"));
        } else {
            result.unwrap();
        }
        assert_eq!(only(&sp, "9"), want, "{change:?}");
    }
}

#[test]
fn several_things_at_once_change_together_in_one_write() {
    let (sp, store) = house();
    sp.put_alarm(app_alarm());
    let radio = favourite("Radio", "x-rincon-cpcontainer:2");
    let said = edit(&sp, &store, "9", &Change { time: Some(at(6, 0)), days: Some(Recurrence::Weekdays), volume: Some(30), music: Some(Some(radio)), length: Some(30), ..Default::default() }).unwrap();
    let a = only(&sp, "9");
    assert_eq!((a.start.as_str(), a.recurrence.as_str(), a.volume.as_str(), a.duration.as_str(), a.play_mode.as_str()), ("06:00:00", "WEEKDAYS", "30", "00:30:00", "SHUFFLE_REPEAT"));
    assert!(said.contains("Radio") && said.contains("06:00") && said.contains("Mon to Fri") && said.contains("volume 30"), "{said}");
    assert_eq!(sp.alarm_calls().len(), 1, "one write, not one for each field");
    assert!(!said.contains("Token") && !said.contains("Svc65031"), "what the alarm plays is named, never described: {said}");
}

#[test]
fn the_midnight_hours_are_written_as_they_are() {
    for (h, m, text) in [(0, 0, "00:00:00"), (23, 59, "23:59:00"), (0, 1, "00:01:00")] {
        let (sp, store) = house();
        plain(&sp, "1", 7, 0);
        edit(&sp, &store, "1", &time(h, m)).unwrap();
        assert_eq!(only(&sp, "1").start, text);
    }
}

#[test]
fn the_speakers_clock_and_this_computers_play_no_part_in_the_time_that_is_written() {
    // a clock change: the speaker's own clock says whatever it says, and 02:30 is written as 02:30 (the speaker decides what a
    // time that does not exist that night means)
    let (sp, store) = house();
    sp.set_clock(Some(SpeakerTime::weekday_at(0, at(3, 10))));
    plain(&sp, "1", 7, 0);
    edit(&sp, &store, "1", &time(2, 30)).unwrap();
    assert_eq!(only(&sp, "1").start, "02:30:00");
    // and the rule that groups other rooms follows the written wall time, never a conversion
    let id = with_rooms(&sp, &store, &["Kitchen"]);
    edit(&sp, &store, &id, &time(2, 30)).unwrap();
    assert!(rules_of(&store)[0].starts_with("any 02:27-03:30 "), "{:?}", rules_of(&store));
}

#[test]
fn two_alarms_at_the_same_time_are_told_apart_by_their_number() {
    let (sp, store) = house();
    plain(&sp, "1", 7, 0);
    plain(&sp, "2", 7, 0);
    edit(&sp, &store, "2", &Change { volume: Some(50), time: Some(at(6, 30)), ..Default::default() }).unwrap();
    assert_eq!(only(&sp, "1"), Alarm { id: "1".into(), ..Alarm::new(at(7, 0), &Recurrence::Daily, ME, 20) });
    assert_eq!((only(&sp, "2").start.as_str(), only(&sp, "2").volume.as_str()), ("06:30:00", "50"));
    // and a rule of the one is not the other's
    let a = with_rooms(&sp, &store, &["Kitchen"]);
    let b = with_rooms(&sp, &store, &["Office"]);
    edit(&sp, &store, &b, &time(9, 0)).unwrap();
    let lines = rules_of(&store);
    assert!(lines[0].contains("06:57-08:00") && lines[0].contains("Kitchen") && lines[0].ends_with(&format!("+alarm {a}")), "{lines:?}");
    assert!(lines[1].contains("08:57-10:00") && lines[1].contains("Office") && lines[1].ends_with(&format!("+alarm {b}")), "{lines:?}");
}

#[test]
fn an_alarm_that_does_not_exist_or_nothing_to_change_is_said_and_writes_nothing() {
    let (sp, store) = house();
    plain(&sp, "1", 7, 0);
    for id in ["2", "", "  "] {
        let e = edit(&sp, &store, id, &time(8, 0)).unwrap_err().to_string();
        assert!(e.contains("There is no alarm") && e.contains("alarm list"), "{e}");
    }
    let e = edit(&sp, &store, "1", &Change::default()).unwrap_err().to_string();
    assert!(e.contains("Say what to change") && e.contains("alarm edit 14 07:45"), "{e}");
    assert!(sp.alarm_calls().is_empty());
}

#[test]
fn a_change_that_changes_nothing_writes_nothing() {
    let (sp, store) = house();
    sp.put_alarm(app_alarm());
    let said = edit(&sp, &store, "9", &time(7, 30)).unwrap();
    assert!(said.contains("already like that"), "{said}");
    assert!(sp.alarm_calls().is_empty());
}

#[test]
fn a_number_that_is_not_a_number_is_quoted_in_the_commands_we_print() {
    let odd = crate::domain::shell::shell_word("9; x");
    let (sp, store) = house();
    sp.put_alarm(Alarm { id: "9; x".into(), enabled: false, ..app_alarm() });
    let said = edit(&sp, &store, "9; x", &time(8, 0)).unwrap();
    assert!(said.contains(&format!("sonostune alarm on {odd}")), "{said}");
    let (sp, store) = house();
    sp.put_alarm(Alarm { id: "9; x".into(), ..Alarm::new(at(7, 0), &Recurrence::Weekdays, KITCHEN, 20) });
    let e = edit(&sp, &store, "9; x", &Change { with: Some(names(&["Office"])), ..Default::default() }).unwrap_err().to_string();
    assert!(e.contains(&format!("alarm edit {odd}")), "{e}");
}

#[test]
fn an_alarm_that_is_off_stays_off_and_the_answer_says_so() {
    let (sp, store) = house();
    sp.put_alarm(Alarm { enabled: false, ..app_alarm() });
    let said = edit(&sp, &store, "9", &time(8, 0)).unwrap();
    assert!(!only(&sp, "9").enabled, "an edit never switches an alarm on or off");
    assert!(said.contains("is off") && said.contains("sonostune alarm on 9"), "{said}");
    // and one that is on is not told it is off
    let (sp, store) = house();
    plain(&sp, "1", 7, 0);
    assert!(!edit(&sp, &store, "1", &time(8, 0)).unwrap().contains("is off"));
}

#[test]
fn a_once_alarm_that_has_rung_and_was_turned_off_is_not_brought_back_by_a_new_time() {
    let (sp, store) = house();
    sp.put_alarm(Alarm { id: "4".into(), enabled: false, ..Alarm::new(at(7, 0), &Recurrence::Once, ME, 20) });
    let said = edit(&sp, &store, "4", &time(7, 30)).unwrap();
    assert!(!only(&sp, "4").enabled && said.contains("is off"), "{said}");
}

#[test]
fn a_speaker_that_says_no_changes_nothing_and_is_told() {
    let (sp, store) = house();
    sp.put_alarm(app_alarm());
    sp.refuse_alarm_changes(true);
    let e = edit(&sp, &store, "9", &time(8, 0)).unwrap_err().to_string();
    assert!(e.contains("said no to that alarm change"), "{e}");
    assert_eq!(only(&sp, "9"), app_alarm());
    // a speaker that can't be reached says what to check
    sp.refuse_alarm_changes(false);
    sp.cut_alarms(true);
    let e = edit(&sp, &store, "9", &time(8, 0)).unwrap_err().to_string();
    assert_eq!(e, msg!("speaker-no-wifi"));
}

// ------------------------------------------------------------------------------------------ changed elsewhere

#[test]
fn an_alarm_that_changed_since_the_form_opened_is_not_written_over() {
    let (sp, store) = house();
    sp.put_alarm(app_alarm());
    let seen = app_alarm();
    // somebody turned the volume up in the Sonos app
    sp.edit_alarms(|a| a[0].volume = "60".into());
    let e = edit_under(&sp, &store, sp.player(), "9", Some(&seen), &time(8, 0), soft::Where::Window).unwrap_err().to_string();
    assert!(e.contains("changed somewhere else") && e.contains("Nothing was written"), "{e}");
    assert_eq!(only(&sp, "9").volume, "60");
    assert_eq!(only(&sp, "9").start, "07:30:00");
    assert!(sp.alarm_calls().is_empty());
    // the same form with nothing changed meanwhile is written
    let seen = only(&sp, "9");
    edit_under(&sp, &store, sp.player(), "9", Some(&seen), &time(8, 0), soft::Where::Window).unwrap();
    assert_eq!((only(&sp, "9").start.as_str(), only(&sp, "9").volume.as_str()), ("08:00:00", "60"));
}

#[test]
fn any_difference_counts_even_a_switch() {
    let (sp, store) = house();
    sp.put_alarm(app_alarm());
    let seen = app_alarm();
    sp.edit_alarms(|a| a[0].enabled = false);
    assert!(edit_under(&sp, &store, sp.player(), "9", Some(&seen), &time(8, 0), soft::Where::Window).is_err());
    assert_eq!(only(&sp, "9").start, "07:30:00");
}

#[test]
fn an_alarm_that_was_removed_since_the_form_opened_is_said_to_be_gone_and_not_made_again() {
    let (sp, store) = house();
    sp.put_alarm(app_alarm());
    let seen = app_alarm();
    sp.edit_alarms(|a| a.clear());
    let e = edit_under(&sp, &store, sp.player(), "9", Some(&seen), &time(8, 0), soft::Where::Window).unwrap_err().to_string();
    assert!(e.contains("is gone") && e.contains("Nothing was written"), "{e}");
    assert!(sp.stored_alarms().is_empty(), "no alarm comes back");
    assert!(sp.alarm_calls().is_empty());
}

#[test]
fn an_alarm_that_vanishes_during_the_write_is_said_to_be_gone_and_the_rule_goes_back() {
    let (sp, store) = house();
    let id = with_rooms(&sp, &store, &["Kitchen"]);
    let before = rules_of(&store);
    // the speaker refuses the write and the alarm is gone when asked again
    struct Vanishes<'a>(&'a FakeSpeaker);
    impl AlarmClock for Vanishes<'_> {
        fn alarms(&self) -> R<crate::domain::alarm::AlarmList> {
            self.0.alarms()
        }
        fn rooms(&self) -> R<Vec<Player>> {
            self.0.rooms()
        }
        fn create(&self, a: &Alarm) -> R<String> {
            self.0.create(a)
        }
        fn update(&self, _: &Alarm) -> R<()> {
            self.0.edit_alarms(|a| a.clear());
            Err(Box::new(SaidNo(cant_change())))
        }
        fn destroy(&self, id: &str) -> R<()> {
            self.0.destroy(id)
        }
    }
    let e = edit_under(&Vanishes(&sp), &store, sp.player(), &id, None, &time(9, 0), soft::Where::Command).unwrap_err().to_string();
    assert!(e.contains("is gone"), "{e}");
    assert_eq!(rules_of(&store), before, "the rule went back");
}

// ------------------------------------------------------------------------------------------ rooms that ring with it

#[test]
fn a_new_time_moves_the_rule_that_groups_the_other_rooms_with_it() {
    let (sp, store) = house();
    let id = with_rooms(&sp, &store, &["Kitchen", "Office"]);
    let said = edit(&sp, &store, &id, &time(6, 30)).unwrap();
    assert_eq!(only(&sp, &id).start, "06:30:00");
    let lines = rules_of(&store);
    assert_eq!(lines.len(), 1, "replaced, not added: {lines:?}");
    assert!(lines[0].starts_with("any 06:27-07:30 +lead Kitchen, Office") && lines[0].contains("+days weekdays") && lines[0].ends_with(&format!("+alarm {id}")), "{lines:?}");
    assert!(said.contains("Kitchen and Office") && said.contains("3 minutes before"), "{said}");
    assert!(only(&sp, &id).linked());
}

#[test]
fn the_days_and_the_length_move_the_rule_too_and_across_midnight() {
    let (sp, store) = house();
    let id = with_rooms(&sp, &store, &["Kitchen"]);
    edit(&sp, &store, &id, &Change { days: Some(Recurrence::parse_typed("mon,sat").unwrap()), length: Some(120), ..Default::default() }).unwrap();
    assert!(rules_of(&store)[0].starts_with("any 06:57-09:00 ") && rules_of(&store)[0].contains("+days mon,sat"), "{:?}", rules_of(&store));
    // just after midnight a rule counts the day before; just before it the window runs into the next day
    edit(&sp, &store, &id, &Change { time: Some(at(0, 1)), days: Some(Recurrence::Weekdays), ..Default::default() }).unwrap();
    let want = only(&sp, &id).group_rule(&["Kitchen".to_string()]).unwrap().to_line();
    assert_eq!(rules_of(&store)[0], want, "the same rule a new alarm at that time would get");
    edit(&sp, &store, &id, &time(23, 59)).unwrap();
    assert!(rules_of(&store)[0].starts_with("any 23:56-01:59 "), "{:?}", rules_of(&store));
}

#[test]
fn a_change_that_does_not_touch_the_schedule_leaves_the_rules_file_alone() {
    let (sp, store) = house();
    let id = with_rooms(&sp, &store, &["Kitchen"]);
    let saves = store.auto_version();
    edit(&sp, &store, &id, &Change { volume: Some(30), ..Default::default() }).unwrap();
    edit(&sp, &store, &id, &Change { music: Some(None), ..Default::default() }).unwrap();
    assert_eq!(store.auto_version(), saves);
}

#[test]
fn rules_written_by_hand_and_rules_of_other_alarms_stay_where_they_are() {
    let (sp, store) = house();
    let mut file = store.load_auto().unwrap();
    file.rules.push(Rule::parse_line("any 06:57-08:00 +lead Kitchen").unwrap());
    store.save_auto(&file).unwrap();
    let id = with_rooms(&sp, &store, &["Kitchen"]);
    let mut file = store.load_auto().unwrap();
    file.rules.push(Rule::parse_line("tv Late +light off").unwrap());
    store.save_auto(&file).unwrap();
    edit(&sp, &store, &id, &time(9, 0)).unwrap();
    let lines = rules_of(&store);
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert_eq!(lines[0], "any 06:57-08:00 +lead Kitchen", "by hand: never ours");
    assert!(lines[1].starts_with("any 08:57-10:00 ") && lines[1].ends_with(&format!("+alarm {id}")), "it keeps its place: {lines:?}");
    assert_eq!(lines[2], "tv Late +light off");
}

#[test]
fn an_earlier_rule_for_the_same_time_is_said_to_hide_the_rooms() {
    let (sp, store) = house();
    let id = with_rooms(&sp, &store, &["Kitchen"]);
    let mut file = store.load_auto().unwrap();
    file.rules.insert(0, Rule::parse_line("any 08:00-09:00 +lead Office").unwrap());
    store.save_auto(&file).unwrap();
    let said = edit(&sp, &store, &id, &time(8, 30)).unwrap();
    assert!(said.contains("first rule that fits wins"), "{said}");
    let said = edit(&sp, &store, &id, &time(12, 0)).unwrap();
    assert!(!said.contains("first rule that fits wins"), "{said}");
}

#[test]
fn rooms_can_be_added_changed_and_taken_away() {
    let (sp, store) = house();
    sp.put_alarm(Alarm { id: "1".into(), ..Alarm::new(at(7, 0), &Recurrence::Weekdays, ME, 20) });
    let said = edit(&sp, &store, "1", &Change { with: Some(names(&["kitchen"])), ..Default::default() }).unwrap();
    assert!(only(&sp, "1").linked() && said.contains("also rings in Kitchen"), "{said}");
    assert_eq!(rules_of(&store).len(), 1);
    edit(&sp, &store, "1", &Change { with: Some(names(&["Office", "Kitchen"])), ..Default::default() }).unwrap();
    assert_eq!(rules_of(&store).len(), 1, "replaced");
    assert!(rules_of(&store)[0].contains("+lead Office, Kitchen"), "{:?}", rules_of(&store));
    let said = edit(&sp, &store, "1", &Change { with: Some(Vec::new()), ..Default::default() }).unwrap();
    assert!(said.contains("grouping is removed"), "{said}");
    assert!(rules_of(&store).is_empty() && !only(&sp, "1").linked());
}

#[test]
fn two_rooms_with_one_name_are_not_guessed_and_nothing_is_written() {
    let (sp, store) = house();
    sp.set_rooms(&[(ME, "Fake Room"), (KITCHEN, "Kitchen"), (OFFICE, "Kitchen")]);
    sp.put_alarm(Alarm { id: "1".into(), ..Alarm::new(at(7, 0), &Recurrence::Weekdays, ME, 20) });
    let e = edit(&sp, &store, "1", &Change { with: Some(names(&["Kitchen"])), ..Default::default() }).unwrap_err().to_string();
    assert!(e.contains("two rooms are called 'Kitchen'"), "{e}");
    let e = edit(&sp, &store, "1", &Change { room: Some("Kitchen".into()), ..Default::default() }).unwrap_err().to_string();
    assert!(e.contains("two rooms are called 'Kitchen'"), "{e}");
    assert!(sp.alarm_calls().is_empty() && rules_of(&store).is_empty());
    // a room that is not there says which are
    let e = edit(&sp, &store, "1", &Change { with: Some(names(&["Garage"])), ..Default::default() }).unwrap_err().to_string();
    assert!(e.contains("no room called 'Garage'"), "{e}");
    let e = edit(&sp, &store, "1", &Change { with: Some(names(&["Fake Room"])), ..Default::default() }).unwrap_err().to_string();
    assert!(e.contains("is the room the alarm is in"), "{e}");
}

#[test]
fn rooms_that_ring_with_an_alarm_need_days_that_repeat() {
    let (sp, store) = house();
    let id = with_rooms(&sp, &store, &["Kitchen"]);
    let before = (only(&sp, &id), rules_of(&store));
    let e = edit(&sp, &store, &id, &Change { days: Some(Recurrence::Once), ..Default::default() }).unwrap_err().to_string();
    assert!(e.contains("rings once") && e.contains("--no-with") && e.contains("Kitchen"), "{e}");
    assert_eq!((only(&sp, &id), rules_of(&store)), before, "an alarm is never left ringing in one room while the rest are told to expect it");
    // with --no-with it can be once: the rooms go, the alarm stays
    let said = edit(&sp, &store, &id, &Change { days: Some(Recurrence::Once), with: Some(Vec::new()), ..Default::default() }).unwrap();
    assert!(rules_of(&store).is_empty() && only(&sp, &id).recurrence == "ONCE" && said.contains("rings once"), "{said}");
    // asking for rooms on an alarm that rings once is refused too, and a soft start and rooms exclude each other
    plain(&sp, "7", 7, 0);
    sp.edit_alarms(|a| a.last_mut().unwrap().recurrence = "ONCE".into());
    assert!(edit(&sp, &store, "7", &Change { with: Some(names(&["Kitchen"])), ..Default::default() }).is_err());
    sp.edit_alarms(|a| a.last_mut().unwrap().recurrence = "DAILY".into());
    let e = edit(&sp, &store, "7", &Change { with: Some(names(&["Kitchen"])), soft: Some(Some(Duration::from_secs(600))), volume: Some(30), ..Default::default() }).unwrap_err().to_string();
    assert!(e.contains("--with and --soft"), "{e}");
    assert!(rules_of(&store).is_empty() && store.load_soft().unwrap().is_empty());
}

#[test]
fn rooms_asked_for_on_a_soft_alarm_are_refused_even_when_nothing_else_is_named() {
    let (sp, store) = house();
    let id = soft_alarm(&sp, &store, 30, 10);
    let e = edit(&sp, &store, &id, &Change { with: Some(names(&["Kitchen"])), ..Default::default() }).unwrap_err().to_string();
    assert!(e.contains("--with and --soft"), "{e}");
    assert!(rules_of(&store).is_empty());
}

#[test]
fn a_rooms_alarm_that_the_speaker_refuses_leaves_the_rule_as_it_was() {
    let (sp, store) = house();
    let id = with_rooms(&sp, &store, &["Kitchen"]);
    let (alarm, rules) = (only(&sp, &id), rules_of(&store));
    sp.refuse_alarm_changes(true);
    let e = edit(&sp, &store, &id, &time(9, 0)).unwrap_err().to_string();
    assert!(e.contains("said no to that alarm change") && !e.contains("could not be put back"), "{e}");
    assert_eq!((only(&sp, &id), rules_of(&store)), (alarm, rules), "no alarm at the new time with the rooms at the old one, or the other way round");
}

#[test]
fn a_rules_file_that_cannot_be_written_stops_the_change_before_the_speaker_is_asked() {
    let (sp, store) = house();
    let id = with_rooms(&sp, &store, &["Kitchen"]);
    let (alarm, rules) = (only(&sp, &id), rules_of(&store));
    let calls = sp.alarm_calls().len();
    store.fail_auto_saves.store(true, Ordering::SeqCst);
    let e = edit(&sp, &store, &id, &time(9, 0)).unwrap_err().to_string();
    assert!(e.contains("Nothing was changed") && e.contains("can't write auto.txt"), "{e}");
    assert_eq!(only(&sp, &id), alarm);
    store.fail_auto_saves.store(false, Ordering::SeqCst);
    assert_eq!(rules_of(&store), rules);
    assert_eq!(sp.alarm_calls().len(), calls, "the speaker was not asked");
}

#[test]
fn a_rules_file_that_cannot_be_read_stops_a_change_to_an_alarm_that_rings_with_others_and_not_to_one_that_does_not() {
    let (sp, store) = house();
    let id = with_rooms(&sp, &store, &["Kitchen"]);
    plain(&sp, "50", 8, 0);
    store.fail_auto_loads.store(true, Ordering::SeqCst);
    let e = edit(&sp, &store, &id, &time(9, 0)).unwrap_err().to_string();
    assert!(e.contains("Couldn't read the rules"), "{e}");
    assert_eq!(only(&sp, &id).start, "07:00:00");
    edit(&sp, &store, "50", &time(8, 30)).unwrap();
    assert_eq!(only(&sp, "50").start, "08:30:00", "an alarm with no other rooms does not need the rules");
}

/// An alarm clock whose write fails after it has made our files fail too: the files can't be put back.
struct BreaksFiles<'a>(&'a FakeSpeaker, &'a MemStore);

impl AlarmClock for BreaksFiles<'_> {
    fn alarms(&self) -> R<crate::domain::alarm::AlarmList> {
        self.0.alarms()
    }
    fn rooms(&self) -> R<Vec<Player>> {
        self.0.rooms()
    }
    fn create(&self, a: &Alarm) -> R<String> {
        self.0.create(a)
    }
    fn update(&self, _: &Alarm) -> R<()> {
        self.1.fail_auto_saves.store(true, Ordering::SeqCst);
        self.1.fail_soft_saves.store(true, Ordering::SeqCst);
        Err(Box::new(SaidNo(cant_change())))
    }
    fn destroy(&self, id: &str) -> R<()> {
        self.0.destroy(id)
    }
}

#[test]
fn files_that_cannot_be_put_back_are_said_with_what_to_do() {
    let (sp, store) = house();
    let id = with_rooms(&sp, &store, &["Kitchen"]);
    let e = edit_under(&BreaksFiles(&sp, &store), &store, sp.player(), &id, None, &time(9, 0), soft::Where::Command).unwrap_err().to_string();
    assert!(e.contains("said no to that alarm change") && e.contains("could not be put back") && e.contains("Make the same change again"), "{e}");
    assert_eq!(only(&sp, &id).start, "07:00:00", "the speaker has the old alarm");
    // making the same change again, with the files working, puts the rules right
    store.fail_auto_saves.store(false, Ordering::SeqCst);
    edit(&sp, &store, &id, &time(9, 0)).unwrap();
    assert!(rules_of(&store)[0].starts_with("any 08:57-10:00 "), "{:?}", rules_of(&store));
}

#[test]
fn a_lost_answer_is_checked_against_what_the_speaker_has_and_the_files_follow() {
    let (sp, store) = house();
    let id = with_rooms(&sp, &store, &["Kitchen"]);
    sp.lose_update_answer(true);
    let said = edit(&sp, &store, &id, &time(9, 0)).unwrap();
    assert_eq!(only(&sp, &id).start, "09:00:00");
    assert!(rules_of(&store)[0].starts_with("any 08:57-10:00 "), "the speaker took it, so the rule stays at the new time: {:?}", rules_of(&store));
    assert!(said.contains("Changed alarm"), "{said}");
}

/// The speaker does not answer to the write, and not to the question after it either.
struct Silent<'a>(&'a FakeSpeaker);

impl AlarmClock for Silent<'_> {
    fn alarms(&self) -> R<crate::domain::alarm::AlarmList> {
        // the first look works; after the write it does not
        if self.0.alarm_calls().iter().any(|c| c.starts_with("update")) {
            Err(crate::app::ports::Unreachable::boxed("192.0.2.49", "timed out"))
        } else {
            self.0.alarms()
        }
    }
    fn rooms(&self) -> R<Vec<Player>> {
        self.0.rooms()
    }
    fn create(&self, a: &Alarm) -> R<String> {
        self.0.create(a)
    }
    fn update(&self, a: &Alarm) -> R<()> {
        self.0.lose_update_answer(true);
        let r = self.0.update(a);
        self.0.lose_update_answer(false);
        r
    }
    fn destroy(&self, id: &str) -> R<()> {
        self.0.destroy(id)
    }
}

#[test]
fn a_write_that_cannot_be_told_either_way_puts_the_files_back_and_says_to_look_and_repeat() {
    let (sp, store) = house();
    let id = with_rooms(&sp, &store, &["Kitchen"]);
    let rules = rules_of(&store);
    let e = edit_under(&Silent(&sp), &store, sp.player(), &id, None, &time(9, 0), soft::Where::Command).unwrap_err().to_string();
    assert!(e.contains("can't tell if it took the change") && e.contains("sonostune alarm list") && e.contains("make the same change again"), "{e}");
    assert_eq!(rules_of(&store), rules);
}

// ------------------------------------------------------------------------------------------ soft start

#[test]
fn a_new_time_leaves_the_soft_start_alone() {
    let (sp, store) = house();
    let id = soft_alarm(&sp, &store, 30, 10);
    let list = store.load_soft().unwrap();
    let said = edit(&sp, &store, &id, &time(6, 15)).unwrap();
    assert_eq!(store.load_soft().unwrap(), list);
    assert_eq!((only(&sp, &id).start.as_str(), only(&sp, &id).volume.as_str()), ("06:15:00", "10"), "still at its start volume, never loud");
    let _ = said;
}

#[test]
fn a_new_volume_on_a_soft_alarm_moves_where_it_climbs_to_and_its_start_volume_together() {
    let (sp, store) = house();
    let id = soft_alarm(&sp, &store, 30, 10);
    let said = edit(&sp, &store, &id, &Change { volume: Some(60), ..Default::default() }).unwrap();
    let list = store.load_soft().unwrap();
    assert_eq!((list.len(), list[0].to, list[0].length), (1, 60, Duration::from_secs(600)));
    assert_eq!(only(&sp, &id).volume, "20");
    assert!(crate::domain::soft::is_ours(&only(&sp, &id), 60));
    assert!(said.contains("starts at volume 20") && said.contains("climbs to 60"), "{said}");
    assert!(said.contains("at volume 60"), "the summary says where it climbs to, not its start volume: {said}");
}

#[test]
fn a_soft_alarm_that_the_speaker_refuses_keeps_its_old_climb() {
    let (sp, store) = house();
    let id = soft_alarm(&sp, &store, 30, 10);
    let (alarm, list) = (only(&sp, &id), store.load_soft().unwrap());
    sp.refuse_alarm_changes(true);
    assert!(edit(&sp, &store, &id, &Change { volume: Some(60), ..Default::default() }).is_err());
    assert_eq!((only(&sp, &id), store.load_soft().unwrap()), (alarm, list), "never an alarm at 20 with a climb to 30, or the other way round");
}

#[test]
fn a_soft_list_that_cannot_be_kept_changes_nothing() {
    let (sp, store) = house();
    let id = soft_alarm(&sp, &store, 30, 10);
    let alarm = only(&sp, &id);
    store.fail_soft_saves.store(true, Ordering::SeqCst);
    let e = edit(&sp, &store, &id, &Change { volume: Some(60), ..Default::default() }).unwrap_err().to_string();
    assert!(e.contains("Nothing was changed"), "{e}");
    assert_eq!(only(&sp, &id), alarm);
    // and one that can't be read, when the volume is what changes
    store.fail_soft_saves.store(false, Ordering::SeqCst);
    store.fail_soft_loads.store(true, Ordering::SeqCst);
    let e = edit(&sp, &store, &id, &Change { volume: Some(60), ..Default::default() }).unwrap_err().to_string();
    assert!(e.contains("Couldn't read the soft alarms"), "{e}");
    // while a new time does not need it
    edit(&sp, &store, &id, &time(6, 0)).unwrap();
    assert_eq!(only(&sp, &id).start, "06:00:00");
}

#[test]
fn turning_the_soft_start_off_gives_the_alarm_the_volume_it_climbed_to_and_says_so() {
    let (sp, store) = house();
    let id = soft_alarm(&sp, &store, 30, 10);
    let said = edit(&sp, &store, &id, &Change { soft: Some(None), ..Default::default() }).unwrap();
    assert_eq!(only(&sp, &id).volume, "30");
    assert!(store.load_soft().unwrap().is_empty());
    assert!(said.contains("no longer starts soft") && said.contains("volume 30"), "{said}");
    // asking for a volume with it uses that
    let id = soft_alarm(&sp, &store, 30, 10);
    edit(&sp, &store, &id, &Change { soft: Some(None), volume: Some(15), ..Default::default() }).unwrap();
    assert_eq!(only(&sp, &id).volume, "15");
}

#[test]
fn a_plain_alarm_can_start_soft_from_the_volume_it_has_and_its_entry_is_replaced_not_doubled() {
    let (sp, store) = house();
    sp.put_alarm(Alarm { id: "5".into(), ..Alarm::new(at(7, 0), &Recurrence::Weekdays, ME, 36) });
    let said = edit(&sp, &store, "5", &Change { soft: Some(Some(Duration::from_secs(1200))), ..Default::default() }).unwrap();
    let list = store.load_soft().unwrap();
    assert_eq!((list.len(), list[0].to, list[0].length.as_secs()), (1, 36, 1200));
    assert_eq!(only(&sp, "5").volume, "12", "a third of 36");
    assert!(said.contains("climbs to 36 over 20 min"), "{said}");
    // a longer climb alone changes the entry and not the alarm
    let alarm = only(&sp, "5");
    edit(&sp, &store, "5", &Change { soft: Some(Some(Duration::from_secs(1800))), ..Default::default() }).unwrap();
    assert_eq!((store.load_soft().unwrap().len(), store.load_soft().unwrap()[0].length.as_secs()), (1, 1800));
    assert_eq!(only(&sp, "5"), alarm);
}

#[test]
fn a_soft_start_needs_a_volume_it_can_climb_to() {
    let (sp, store) = house();
    sp.put_alarm(Alarm { id: "5".into(), volume: "loud".into(), ..Alarm::new(at(7, 0), &Recurrence::Weekdays, ME, 36) });
    let e = edit(&sp, &store, "5", &Change { soft: Some(Some(Duration::from_secs(600))), ..Default::default() }).unwrap_err().to_string();
    assert!(e.contains("--volume"), "{e}");
    let e = edit(&sp, &store, "5", &Change { soft: Some(Some(Duration::from_secs(600))), volume: Some(1), ..Default::default() }).unwrap_err().to_string();
    assert!(e.contains("volume of 2 or more"), "{e}");
    assert!(store.load_soft().unwrap().is_empty() && sp.alarm_calls().is_empty());
}

#[test]
fn a_room_ceiling_holds_a_new_volume_down_and_says_so() {
    let (sp, store) = house();
    store.save_ceilings(&crate::domain::ceiling::with(&[], ME, "Fake Room", Some(25))).unwrap();
    plain(&sp, "40", 7, 0);
    let said = edit(&sp, &store, "40", &Change { volume: Some(60), ..Default::default() }).unwrap();
    assert_eq!(only(&sp, "40").volume, "25");
    assert!(said.contains("asked for volume 60") && said.contains("ceiling of 25"), "{said}");
    // a new time alone does not touch the volume, even when it is over the ceiling
    sp.edit_alarms(|a| a[0].volume = "70".into());
    edit(&sp, &store, "40", &time(8, 0)).unwrap();
    assert_eq!(only(&sp, "40").volume, "70");
    // a soft alarm climbs to the ceiling at most
    let id = soft_alarm(&sp, &store, 20, 10);
    let said = edit(&sp, &store, &id, &Change { volume: Some(90), ..Default::default() }).unwrap();
    assert_eq!(store.load_soft().unwrap().last().unwrap().to, 25);
    assert!(said.contains("climbs to 25"), "{said}");
}

#[test]
fn an_alarm_that_something_else_gave_a_new_volume_is_not_taken_for_a_soft_one() {
    let (sp, store) = house();
    let id = soft_alarm(&sp, &store, 30, 10);
    // somebody gave it volume 44 in the Sonos app: it is theirs now
    sp.edit_alarms(|a| a.last_mut().unwrap().volume = "44".into());
    edit(&sp, &store, &id, &time(6, 0)).unwrap();
    assert_eq!(only(&sp, &id).volume, "44");
    edit(&sp, &store, &id, &Change { volume: Some(50), ..Default::default() }).unwrap();
    assert_eq!(only(&sp, &id).volume, "50", "plain: nothing to climb to");
    assert!(store.load_soft().unwrap().is_empty(), "the entry that did not fit any more is dropped");
}

// ------------------------------------------------------------------------------------------ other rooms

#[test]
fn an_alarm_in_another_room_changes_and_the_answer_names_the_room() {
    let (sp, store) = house();
    sp.put_alarm(Alarm { id: "30".into(), ..Alarm::new(at(7, 0), &Recurrence::Daily, KITCHEN, 20) });
    let said = edit(&sp, &store, "30", &time(8, 0)).unwrap();
    assert_eq!(only(&sp, "30").start, "08:00:00");
    assert!(said.contains("in Kitchen"), "{said}");
}

#[test]
fn a_soft_start_or_rooms_for_an_alarm_of_another_room_are_made_from_that_room() {
    let (sp, store) = house();
    sp.put_alarm(Alarm { id: "30".into(), ..Alarm::new(at(7, 0), &Recurrence::Weekdays, KITCHEN, 20) });
    for change in [Change { soft: Some(Some(Duration::from_secs(600))), ..Default::default() }, Change { with: Some(names(&["Office"])), ..Default::default() }] {
        let e = edit(&sp, &store, "30", &change).unwrap_err().to_string();
        assert!(e.contains("belong to the room the alarm is in, Kitchen") && e.contains("--room") && e.contains("alarm edit 30"), "{e}");
    }
    // and an alarm of another room that is kept by our rules is not changed from here
    let mut file = store.load_auto().unwrap();
    file.rules.push(Alarm { id: "30".into(), ..Alarm::new(at(7, 0), &Recurrence::Weekdays, KITCHEN, 20) }.group_rule(&names(&["Office"])).unwrap());
    store.save_auto(&file).unwrap();
    let e = edit(&sp, &store, "30", &time(8, 0)).unwrap_err().to_string();
    assert!(e.contains("alarm edit 30"), "{e}");
    assert_eq!(only(&sp, "30").start, "07:00:00");
    // a change that does not touch the schedule is fine
    edit(&sp, &store, "30", &Change { music: Some(None), ..Default::default() }).unwrap();
}

#[test]
fn an_alarm_moves_to_another_room_by_its_name_and_not_when_it_is_kept_by_us() {
    let (sp, store) = house();
    plain(&sp, "40", 7, 0);
    let said = edit(&sp, &store, "40", &Change { room: Some("kitchen".into()), ..Default::default() }).unwrap();
    assert_eq!(only(&sp, "40").room_uuid, KITCHEN);
    assert!(said.contains("in Kitchen"), "{said}");
    // the same room again is no change
    assert!(edit(&sp, &store, "40", &Change { room: Some("Kitchen".into()), ..Default::default() }).unwrap().contains("already like that"));
    assert!(edit(&sp, &store, "40", &Change { room: Some("Garage".into()), ..Default::default() }).is_err());
    // soft alarms and alarms with rooms belong to their room
    let id = soft_alarm(&sp, &store, 30, 10);
    let e = edit(&sp, &store, &id, &Change { room: Some("Office".into()), ..Default::default() }).unwrap_err().to_string();
    assert!(e.contains("can't be moved"), "{e}");
    let id = with_rooms(&sp, &store, &["Kitchen"]);
    assert!(edit(&sp, &store, &id, &Change { room: Some("Office".into()), ..Default::default() }).is_err());
    assert_eq!(only(&sp, &id).room_uuid, ME);
}

#[test]
fn a_moved_alarm_is_held_under_the_ceiling_of_its_new_room() {
    let (sp, store) = house();
    store.save_ceilings(&crate::domain::ceiling::with(&[], KITCHEN, "Kitchen", Some(15))).unwrap();
    plain(&sp, "1", 7, 0);
    let said = edit(&sp, &store, "1", &Change { room: Some("Kitchen".into()), ..Default::default() }).unwrap();
    assert_eq!(only(&sp, "1").volume, "15");
    assert!(said.contains("ceiling of 15"), "{said}");
}

// ------------------------------------------------------------------------------------------ snooze

#[test]
fn nothing_ringing_is_a_plain_answer_and_asks_the_speaker_for_nothing_more() {
    let (sp, store) = house();
    let said = snooze(&sp, &store, sp.player(), 10).unwrap();
    assert!(said.contains("No alarm is ringing in Fake Room") && said.contains("nothing to snooze"), "{said}");
    assert!(sp.snoozes().is_empty());
}

#[test]
fn a_ringing_alarm_is_snoozed_and_the_answer_says_when_it_comes_back() {
    let (sp, store) = house();
    plain(&sp, "1", 7, 0);
    sp.set_ringing(Some("1"));
    sp.set_clock(Some(SpeakerTime::weekday_at(2, at(7, 1))));
    let said = snooze(&sp, &store, sp.player(), 10).unwrap();
    assert_eq!(sp.snoozes(), [10]);
    assert!(said.contains("Snoozed alarm 1 (07:00) for 10 min") && said.contains("about 07:11"), "{said}");
    // across midnight
    sp.set_clock(Some(SpeakerTime::weekday_at(2, at(23, 55))));
    assert!(snooze(&sp, &store, sp.player(), 10).unwrap().contains("about 00:05"));
}

#[test]
fn a_soft_alarm_and_rooms_that_ring_with_it_are_told_what_a_snooze_means_for_them() {
    let (sp, store) = house();
    let id = soft_alarm(&sp, &store, 30, 10);
    sp.set_ringing(Some(&id));
    let said = snooze(&sp, &store, sp.player(), 5).unwrap();
    assert!(said.contains("soft alarm") && said.contains("start volume, 10") && said.contains("does not climb again"), "{said}");
    let (sp, store) = house();
    let id = with_rooms(&sp, &store, &["Kitchen", "Office"]);
    sp.set_ringing(Some(&id));
    let said = snooze(&sp, &store, sp.player(), 5).unwrap();
    assert!(said.contains("Kitchen and Office joined") && said.contains("rings in this room only"), "{said}");
    assert!(!said.contains("soft alarm"));
}

#[test]
fn a_speaker_that_refuses_or_cannot_be_reached_is_told() {
    let (sp, store) = house();
    plain(&sp, "1", 7, 0);
    sp.set_ringing(Some("1"));
    sp.refuse_snooze(true);
    let e = snooze(&sp, &store, sp.player(), 10).unwrap_err().to_string();
    assert!(e.contains("said no to the snooze") && e.contains("sonostune pause"), "{e}");
    assert!(sp.snoozes().is_empty());
    sp.refuse_snooze(false);
    sp.cut_alarms(true);
    assert!(snooze(&sp, &store, sp.player(), 10).is_err());
}

#[test]
fn the_list_knows_the_alarm_that_rings_and_the_soft_ones_of_this_room() {
    let (sp, store) = house();
    let id = soft_alarm(&sp, &store, 30, 10);
    sp.put_alarm(Alarm { id: "30".into(), ..Alarm::new(at(7, 0), &Recurrence::Daily, KITCHEN, 20) });
    sp.set_ringing(Some(&id));
    let l = list_with(&sp, &store, sp.player()).unwrap();
    assert_eq!(l.ringing.as_deref(), Some(id.as_str()));
    assert_eq!(l.rows.iter().find(|r| r.alarm.id == id).unwrap().soft.as_ref().map(|s| s.to), Some(30));
    // one that rings in another room is not this room's to snooze
    sp.set_ringing(Some("30"));
    assert_eq!(list_with(&sp, &store, sp.player()).unwrap().ringing, None);
    sp.set_ringing(None);
    assert_eq!(list_with(&sp, &store, sp.player()).unwrap().ringing, None);
}
