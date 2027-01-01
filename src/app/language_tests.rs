//! Each use case's messages come out in the made-up language (`xx`), and come from the language file
//! rather than from the code. A test per use case, against the in-memory speaker and store.

use crate::app::fakes::{FakeSpeaker, MemStore};
use crate::app::ports::Speaker;
use crate::i18n::tests::in_language;

/// The made-up language puts "xx: " in front of every message: if it is there, the text came from the file.
fn marked(text: &str) -> bool {
    text.starts_with("xx: ")
}

#[test]
fn the_battery_says_everything_in_the_language() {
    use crate::domain::battery::{Battery, Power, Reading};
    in_language("xx", || {
        for power in [Power::Charging, Power::OnBattery, Power::Unknown] {
            assert!(marked(&Battery { percent: 50, power }.words()));
        }
        assert!(marked(&Reading::Unreadable.words().unwrap()));
        // the low-battery line of the check report
        use crate::app::fakes::{FakeEvents, FakePairing, FakeSurvey, FakeUnit};
        use crate::app::ports::Described;
        let described = Described { unit: "P".into(), room: "Patio".into(), model: "Sonos Move".into(), software: "1.0".into() };
        let mut survey = FakeSurvey::with(vec![FakeUnit { address: "192.168.1.5".into(), described: Some(described), pairing: FakePairing::Answers(Default::default()) }]);
        survey.batteries.insert("192.168.1.5".into(), Reading::Level(Battery { percent: 5, power: Power::OnBattery }));
        let events = FakeEvents::new(std::time::Duration::from_secs(60));
        let report = crate::app::check::check(&survey, &|_| Box::new(events.clone()), std::time::Duration::from_millis(20)).text();
        assert!(report.lines().any(|l| l.contains("Battery") && marked(l.trim_start())), "{report}");
    });
}

#[test]
fn the_version_check_says_everything_in_the_language() {
    use crate::app::fakes::FakeReleases;
    use crate::app::version::{check, current_text};
    use crate::i18n::msg;
    in_language("xx", || {
        for (tag, mine) in [("v0.5.0", "0.4.0"), ("v0.4.0", "0.4.0"), ("v0.4.0", "0.5.0")] {
            let f = check(&FakeReleases::answering(tag, "- A change"), mine).unwrap();
            for line in f.text().lines().filter(|l| !l.trim().is_empty() && !l.starts_with("- ")) {
                assert!(marked(line), "not in the language: {line}");
            }
            assert!(marked(&f.headline()), "{}", f.headline());
        }
        assert!(marked(&check(&FakeReleases::answering("nightly", ""), "0.4.0").unwrap_err().to_string()));
        assert!(current_text("0.4.0").lines().all(marked));
        assert!(marked(&msg!("window-version-failed")) && marked(&msg!("version-github-wait")) && marked(&msg!("version-timeout")) && marked(&msg!("version-no-release", url = "x")));
    });
}

#[test]
fn the_watch_for_drop_offs_says_everything_in_the_language() {
    use crate::app::dropoff::{watch, Told};
    use crate::app::fakes::{FakeClock, FakePairing, FakeSurvey, FakeUnit, FlakySurvey};
    use crate::app::ports::Described;
    use crate::domain::dropoff::change_text;
    in_language("xx", || {
        let described = Described { unit: "A".into(), room: "Kitchen".into(), model: "Sonos One".into(), software: "1.0".into() };
        let one = FakeUnit { address: "192.168.1.5".into(), described: Some(described), pairing: FakePairing::Silent };
        let survey = FlakySurvey::new(FakeSurvey::with(vec![one]));
        let clock = FakeClock::default();
        let (mut round, mut said) = (0, Vec::new());
        let summary = watch(&survey, &clock, std::time::Duration::from_secs(30), &mut |by| {
            clock.advance(by);
            round += 1;
            survey.set_down("192.168.1.5", (1..4).contains(&round));
            round < 7
        }, &mut |t| match t {
            Told::Change(c) => said.push(change_text(c, 0)),
            Told::Started { .. } => {}
        }).unwrap();
        for line in said.iter().cloned().chain(summary.text(0).lines().filter(|l| !l.trim().is_empty() && !l.contains("Kitchen,")).map(String::from)) {
            assert!(line.trim().starts_with("xx: ") || line.trim() == "Kitchen", "not in the language: {line}");
        }
        assert_eq!(said.len(), 2);
    });
}

#[cfg(feature = "measure")]
#[test]
fn the_update_notice_and_the_compare_note_say_everything_in_the_language() {
    use crate::app::update_notice::Update;
    use crate::domain::compare::software_note;
    use crate::domain::measurement::{Band, Curve};
    in_language("xx", || {
        let u = Update { before: "98.1".into(), after: "99.9".into() };
        assert!(marked(&u.window_text()) && u.window_text().contains("99.9"), "{}", u.window_text());
        let store = MemStore::default();
        store.fail_update_told_saves.store(true, std::sync::atomic::Ordering::SeqCst);
        let failed = crate::app::update_notice::dismiss_said(&store, "RINCON_A", &u).unwrap();
        assert!(marked(&failed), "{failed}");
        let cli = u.cli_text("sonostune compare");
        assert!(marked(&cli) && cli.contains("sonostune compare"), "{cli}");
        let band = Band { hz: 100.0, on_db: -20.0, off_db: -20.0, diff_db: 0.0, null_db: 0.3, ci_db: 0.5, snr_db: 20.0 };
        let curve = |software: &str| Curve { bands: vec![band.clone()], offset_db: 0.0, pairs: 3, secs: 10.0, vol: 12, mic: "Fake Mic".into(), mic_sr: 48_000, when: 1, change: crate::domain::Change::trueplay(), software: software.into(), room: String::new(), dials: Vec::new(), seat: String::new(), file: None };
        let note = software_note(&curve("98.1"), &curve("99.9")).unwrap();
        assert!(marked(&note), "{note}");
    });
}

#[cfg(feature = "measure")]
#[test]
fn the_seat_messages_say_everything_in_the_language() {
    use crate::domain::compare::Which;
    in_language("xx", || {
        let store = MemStore::default();
        let e = crate::app::seats::seats(&store, Which::TrueplayOn).err().unwrap().to_string();
        assert!(marked(&e) && e.contains("sonostune measure --seat"), "{e}");
        let bad = crate::domain::seats::clean_name(" ").unwrap_err();
        assert!(marked(&bad), "{bad}");
    });
}

#[test]
fn the_system_check_says_everything_in_the_language() {
    use crate::app::check::check;
    use crate::app::fakes::{FakeEvents, FakePairing, FakeSurvey, FakeUnit};
    use crate::app::ports::Described;
    use crate::domain::check::Pairing;
    in_language("xx", || {
        let pairing = Pairing { stereo_pair: true, sub: true, surrounds: true, group: vec!["Den".into(), "Attic".into()], ..Pairing::default() };
        let described = Described { unit: "A".into(), room: "Kitchen".into(), model: "Sonos One".into(), software: "1.0".into() };
        let one = FakeUnit { address: "192.168.1.5".into(), described: Some(described.clone()), pairing: FakePairing::Answers(pairing) };
        let off = FakeUnit { address: "192.168.1.6".into(), described: Some(Described { unit: "B".into(), ..described.clone() }), pairing: FakePairing::UpnpOff };
        let mute = FakeUnit { address: "192.168.1.7".into(), described: Some(Described { unit: "C".into(), ..described }), pairing: FakePairing::Silent };
        let events = FakeEvents::new(std::time::Duration::from_secs(1));
        let report = check(&FakeSurvey::with(vec![one, off, mute]), &|_| Box::new(events.clone()), std::time::Duration::from_millis(20));
        let text = report.text();
        // every line of the report comes from the language file, except a room's own name
        for line in text.lines().map(|l| l.trim().trim_start_matches("* ")).filter(|l| !l.is_empty() && *l != "Kitchen" && !l.starts_with("xx:")) {
            assert!(line.starts_with("xx: "), "not in the language: {line}\n{text}");
        }
        assert!(marked(text.lines().next().unwrap()));
        assert!(text.contains("xx: Part of a stereo pair.") && text.contains("xx: Plays together with xx: Den and Attic."), "{text}");
        let none = check(&FakeSurvey::with(vec![]), &|_| Box::new(events.clone()), std::time::Duration::from_millis(20)).text();
        // the connection and the setup notice
        use crate::domain::dropoff::Link;
        let left = FakeUnit { address: "192.168.1.5".into(), described: Some(Described { unit: "L".into(), room: "Kitchen".into(), model: "Sonos One".into(), software: "1.0".into() }), pairing: FakePairing::Answers(Pairing { stereo_pair: true, sub: true, pair_partner: Some("R".into()), ..Pairing::default() }) };
        let right = FakeUnit { address: "192.168.1.6".into(), described: Some(Described { unit: "R".into(), room: "Kitchen".into(), model: "Sonos One".into(), software: "1.0".into() }), pairing: FakePairing::Answers(Pairing { satellite: true, pair_half: true, ..Pairing::default() }) };
        let mut survey = FakeSurvey::with(vec![left, right]);
        survey.links.insert("192.168.1.5".into(), Link::Wifi);
        survey.links.insert("192.168.1.6".into(), Link::Cable);
        survey.signals.insert("192.168.1.5".into(), crate::domain::check::Signal::Fair);
        let store = MemStore::default();
        crate::app::check::check_setup(&survey, &|_| Box::new(events.clone()), std::time::Duration::from_millis(20), &store, 1_000, 0);
        survey.units[0].pairing = FakePairing::Answers(Pairing::default());
        let text = crate::app::check::check_setup(&survey, &|_| Box::new(events.clone()), std::time::Duration::from_millis(20), &store, 2_000, 0).text();
        assert!(text.lines().map(|l| l.trim().trim_start_matches("* ")).filter(|l| !l.is_empty() && *l != "Kitchen").all(|l| l.starts_with("xx:")), "not in the language:\n{text}");
        assert!(text.contains("xx: Connection:") && text.contains("xx: Your setup has changed. It was last as before on 1970-01-01 00:16:40."), "{text}");
        let mut off = FakeSurvey::with(vec![FakeUnit { address: "192.168.1.5".into(), described: Some(Described { unit: "O".into(), room: "Den".into(), model: "Sonos One".into(), software: "1.0".into() }), pairing: FakePairing::UpnpOff }]);
        off.links.clear();
        let off_text = crate::app::check::check_setup(&off, &|_| Box::new(events.clone()), std::time::Duration::from_millis(20), &store, 3_000, 0).text();
        assert!(off_text.contains("xx: We did not compare your setup, because the UPnP setting of Den is off."), "{off_text}");
        assert!(text.contains("xx: The stereo pair in Kitchen has come apart.") && text.contains("xx: The sub of Kitchen is gone."), "{text}");
        assert!(none.contains("xx: What we tried:") && none.contains("xx: What to check:") && none.contains("xx: Is the speaker plugged in"), "{none}");
    });
}

#[test]
fn control_says_its_errors_in_the_language() {
    use crate::app::control::*;
    use crate::domain::{Setting, Value};
    in_language("xx", || {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        assert!(marked(&change_text(&sp, &store, "nope", "1", true).unwrap_err().to_string()));
        assert!(marked(&change_text(&sp, &store, "sub", "loud", true).unwrap_err().to_string()), "the setting's own refusal");
        assert!(marked(&undo(&sp, &store).unwrap_err().to_string()));
        assert!(marked(&apply_profile(&sp, &store, "nothing-like-it").unwrap_err().to_string()));
        assert!(marked(&save_profile(&sp, &store, "no good!").unwrap_err().to_string()));
        assert!(marked(&change(&sp, &store, Setting::Sub, Value::Level(3), true).unwrap()), "the report of a change");
        assert!(marked(&apply_profile(&sp, &store, "film").unwrap()));
    });
}
#[test]
fn removing_a_profile_says_everything_in_the_language() {
    use crate::app::control::*;
    use crate::app::ports::Store;
    in_language("xx", || {
        let store = MemStore::default();
        store.save_profile("mine", &vec![]).unwrap();
        store.save_profile("used", &vec![(crate::domain::Setting::Sub, crate::domain::Value::Level(1))]).unwrap();
        crate::app::auto::add(&store, &["tv", "used"]).unwrap();
        for name in ["nothing", "used"] {
            assert!(marked(&remove_profile(&store, name).unwrap_err().to_string()), "{name}");
        }
        crate::app::auto::add(&store, &["music", "used"]).unwrap();
        assert!(marked(&remove_profile(&store, "used").unwrap_err().to_string()), "the plural form");
        assert!(marked(&remove_profile(&store, "mine").unwrap()));
        assert!(marked(&remove_profile(&store, "film").unwrap()), "the four, unchanged");
        store.fail_profile_removes.store(true, std::sync::atomic::Ordering::SeqCst);
        store.save_profile("again", &vec![]).unwrap();
        assert!(marked(&remove_profile(&store, "again").unwrap_err().to_string()));
    });
}

#[test]
fn the_fast_volume_messages_come_from_the_language_file() {
    use crate::app::volume::{self, Way};
    in_language("xx", || {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        assert!(marked(&volume::step(&sp, &store, 1, Way::RoomOnly, false).unwrap()));
        assert!(marked(&crate::i18n::msg!("volume-at-key-limit", limit = 40)));
        assert!(marked(&crate::i18n::msg!("volume-stopped")));
        assert!(marked(&crate::i18n::msg!("volume-restarted")));
        assert!(marked(&crate::i18n::msg!("volume-still-moving")));
    });
}

#[test]
fn a_group_volume_says_what_it_did_in_the_language() {
    use crate::app::volume::{self, Way};
    use crate::domain::Player;
    in_language("xx", || {
        let room = |n: &str| Player { address: "192.0.2.5".into(), uuid: format!("RINCON_{n}"), room: n.into() };
        let (a, b) = (room("A"), room("B"));
        let (sp, store) = (FakeSpeaker::with_player(a.clone()), MemStore::default());
        sp.group_at(&b, &[(&a, 10), (&b, 20)]);
        assert!(marked(&volume::set(&sp, &store, 30, Way::Group, true).unwrap()));
        assert!(marked(&volume::set(&sp, &store, 30, Way::LevelAll, true).unwrap()));
        assert!(marked(&volume::set_room(&sp, &store, &b, 5, true).unwrap()));
        sp.fail_volume_of("RINCON_B");
        let e = volume::set(&sp, &store, 40, Way::LevelAll, true).unwrap_err().to_string();
        assert!(marked(&e) && e.contains("xx: Not every room is at volume 40 yet") && e.contains("xx: Run the same command again"), "{e}");
        sp.set_layout_rooms(vec![a.clone()]);
        assert!(marked(&crate::app::control::undo(&sp, &store).unwrap_err().to_string()), "a room that left the group");
        assert!(marked(&volume::parse("loud").unwrap_err().to_string()));
        assert!(marked(&crate::i18n::msg!("window-volume-this-room-only")));
        assert!(marked(&crate::i18n::msg!("volume-undo-room-moved", room = "B")));
        assert!(marked(&crate::i18n::msg!("volume-undo-cant-see-group")));
        assert!(marked(&crate::i18n::msg!("volume-undo-partly", rooms = "B")) && marked(&crate::i18n::msg!("volume-undo-partly-none")));
        assert!(marked(&crate::i18n::msg!("volume-undo-left-group", room = "B")));
    });
}

#[test]
fn alarms_say_what_they_did_in_the_language() {
    use crate::app::alarms::*;
    use crate::domain::alarm::{Recurrence, TimeOfDay};
    in_language("xx", || {
        let sp = FakeSpeaker::new();
        let said = add(&sp, sp.player(), TimeOfDay { hour: 7, minute: 30 }, &Recurrence::Once, 20, None).unwrap();
        assert!(marked(&said) && said.contains(" xx: It rings once."), "{said}");
        assert!(marked(&set_enabled(&sp, "1", false).unwrap()));
        assert!(marked(&set_enabled(&sp, "1", false).unwrap()), "already off");
        assert!(marked(&remove(&sp, "1").unwrap()));
        assert!(marked(&remove(&sp, "1").unwrap_err().to_string()));
        assert!(marked(&crate::domain::alarm::parse_volume("0").unwrap_err()));
        assert!(marked(&TimeOfDay::parse_typed("soon").unwrap_err()));
        assert!(marked(&Recurrence::parse_typed("never").unwrap_err()));
        assert!(Recurrence::Weekdays.words().starts_with("xx: "));
    });
}

#[test]
fn changing_and_snoozing_alarms_speak_the_language() {
    use crate::app::alarms::*;
    use crate::domain::alarm::{Alarm, Recurrence, TimeOfDay};
    in_language("xx", || {
        let sp = FakeSpeaker::new();
        let store = MemStore::default();
        let me = sp.player();
        let at = TimeOfDay { hour: 7, minute: 30 };
        sp.put_alarm(Alarm { id: "5".into(), ..Alarm::new(at, &Recurrence::Weekdays, &me.uuid, 20) });
        let time = Change { time: Some(TimeOfDay { hour: 8, minute: 0 }), ..Default::default() };
        let said = edit_under(&sp, &store, me, "5", None, &time, crate::app::soft::Where::Command).unwrap();
        assert!(marked(&said), "{said}");
        for e in [
            edit_under(&sp, &store, me, "5", None, &Change::default(), crate::app::soft::Where::Command),
            edit_under(&sp, &store, me, "5", None, &time, crate::app::soft::Where::Command),
            edit_under(&sp, &store, me, "9", None, &time, crate::app::soft::Where::Command),
            edit_under(&sp, &store, me, "9", Some(&Alarm::new(at, &Recurrence::Daily, &me.uuid, 20)), &time, crate::app::soft::Where::Window),
            edit_under(&sp, &store, me, "5", Some(&Alarm::new(at, &Recurrence::Daily, &me.uuid, 20)), &time, crate::app::soft::Where::Window),
        ] {
            let text = match e {
                Ok(t) => t,
                Err(e) => e.to_string(),
            };
            assert!(marked(&text), "{text}");
        }
        assert!(marked(&snooze(&sp, &store, me, 10).unwrap()), "nothing rings");
        sp.set_ringing(Some("5"));
        assert!(marked(&snooze(&sp, &store, me, 10).unwrap()));
        sp.refuse_snooze(true);
        assert!(marked(&snooze(&sp, &store, me, 10).unwrap_err().to_string()));
        assert!(marked(&crate::domain::alarm::parse_length("soon").unwrap_err()) && marked(&crate::domain::alarm::parse_snooze("0").unwrap_err()));
    });
}

#[test]
fn automatic_profiles_say_their_rules_in_the_language() {
    use crate::app::auto::*;
    in_language("xx", || {
        let store = MemStore::default();
        assert!(marked(&add(&store, &["bogus"]).unwrap_err().to_string()));
        assert!(marked(&remove(&store, "1").unwrap_err().to_string()));
        assert!(marked(&set_switch(&store, true).unwrap()));
        assert!(marked(&busy_here()) && marked(&unreachable()));
        let rule = crate::domain::auto::Rule::parse(&["tv", "22:00-07:00", "film"]).unwrap();
        assert!(rule.says().starts_with("xx: ") && rule.because().starts_with("xx: "), "{} / {}", rule.says(), rule.because());
        assert!(marked(&crate::domain::auto::Trigger::parse("sideways").unwrap_err()));
        for word in ["atmos", "surround", "stereo"] {
            let rule = crate::domain::auto::Rule::parse_line(&format!("{word} 22:00-07:00 film")).unwrap();
            let plain = crate::domain::auto::Rule::parse_line(&format!("{word} film")).unwrap();
            for text in [rule.says(), rule.because(), plain.says(), plain.because()] {
                assert!(text.starts_with("xx: "), "{word}: {text}");
            }
            assert!(marked(&crate::domain::auto::Rule::parse_line(&format!("{word} +join Den")).unwrap_err()), "{word}");
            assert!(marked(&crate::domain::auto::Rule::parse_line(&format!("{word} film +regroup")).unwrap_err()), "{word}");
        }
        for line in ["any 06:55-07:30 +join Kitchen", "any +lead Kitchen, Office", "tv Film +regroup", "tv +regroup"] {
            let says = crate::domain::auto::Rule::parse_line(line).unwrap().says();
            assert!(says.starts_with("xx: ") && says.matches("xx: ").count() >= 2, "{says}");
        }
        let says = crate::domain::auto::Rule::parse_line("any 07:00-09:00 +play Radio +volume 15").unwrap().says();
        assert!(says.starts_with("xx: ") && says.matches("xx: ").count() >= 2, "{says}");
        for bad in ["any +join", "any +lead ,", "music late +regroup", "tv +join Den", "tv 07:00-09:00 +play Radio", "any 07:00-09:00 +volume 5", "any 07:00-09:00 +play", "any 07:00-09:00 +join Den +play Radio"] {
            assert!(marked(&crate::domain::auto::Rule::parse_line(bad).unwrap_err()), "{bad}");
        }
        assert!(marked(&add_rule_from_form(&store, crate::domain::auto::Trigger::Any, "", "", Choice::Join(""), false, crate::app::auto::Switches::default()).unwrap_err().to_string()));
        // the grouping itself, in the language
        let sp = FakeSpeaker::new();
        sp.set_layout_rooms(vec![sp.player().clone(), crate::domain::Player { address: "192.0.2.5".into(), uuid: "RINCON_K".into(), room: "Kitchen".into() }]);
        sp.will_group_with(&["Kitchen"]);
        let mut auto = Auto::default();
        let rules = [crate::domain::auto::Rule::parse_line("any +join Kitchen").unwrap()];
        let said = auto.tick(&sp, &store, &rules, 0, std::time::Duration::ZERO).unwrap().unwrap();
        assert!(marked(&said), "{said}");
        let e = auto.tick(&sp, &store, &[crate::domain::auto::Rule::parse_line("any +join Garage").unwrap()], 0, std::time::Duration::ZERO).unwrap_err().to_string();
        assert!(marked(&e), "{e}");
        assert!(e.contains("xx: The rule is over") && e.contains("xx: Can't group"), "the old group goes back before the next rule: {e}");
    });
}

#[test]
fn groups_rooms_and_the_sleep_timer_speak_the_language() {
    use crate::app::{grouping, rooms, sleep};
    in_language("xx", || {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        assert!(marked(&grouping::ungroup(&sp).unwrap()));
        assert!(marked(&grouping::group(&sp, &[], "").unwrap_err().to_string()));
        assert!(marked(&rooms::pin(&store, &[], " ").unwrap_err().to_string()));
        assert!(marked(&rooms::unpin(&store, "Den").unwrap_err().to_string()));
        let set = sleep::set(&sp, Some(std::time::Duration::from_secs(1800))).unwrap();
        assert!(marked(&set) && set.contains("xx: 30 min"), "{set}");
        assert!(marked(&sleep::status(&sp).unwrap()));
        assert!(marked(&crate::domain::sleep::parse("soon").unwrap_err()));
        assert!(marked(&crate::app::upnp_off::text()));
    });
}

#[test]
fn a_sleep_timer_with_a_fade_speaks_the_language() {
    use crate::app::fade::Pace;
    use crate::app::fakes::MemStore;
    use crate::app::ports::Store;
    use std::time::Duration;
    struct Quick;
    impl Pace for Quick {
        fn wait(&self, _: Duration) -> bool {
            true
        }
    }
    struct Stop;
    impl Pace for Stop {
        fn wait(&self, _: Duration) -> bool {
            false
        }
    }
    in_language("xx", || {
        let secs = Duration::from_secs;
        // the whole way through, with the progress lines
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let mut lines = Vec::new();
        let f = crate::app::sleep::set_fading(&sp, &store, secs(200), secs(150), &Quick, &mut |l| lines.push(l.to_string())).unwrap();
        assert!(marked(&f.said), "{}", f.said);
        assert!(lines.iter().all(|l| marked(l)) && lines.len() >= 2, "{lines:?}");
        // a fade as long as the timer
        let e = crate::app::sleep::set_fading(&sp, &store, secs(200), secs(200), &Quick, &mut |_| {}).unwrap_err().to_string();
        assert!(marked(&e), "{e}");
        // stopped while waiting
        let f = crate::app::sleep::set_fading(&sp, &store, secs(200), secs(150), &Stop, &mut |_| {}).unwrap();
        assert!(marked(&f.said), "{}", f.said);
        // a timer that was changed, a timer that was cancelled, nothing playing, a room that is busy
        let f = crate::app::sleep::set_fading(&sp, &store, secs(600), secs(150), &Quick, &mut |_| {}).unwrap();
        assert!(marked(&f.said), "changed: {}", f.said);
        // the computer slept while it waited
        struct Slept;
        impl Pace for Slept {
            fn wait(&self, _: Duration) -> bool {
                true
            }
            fn wall_since(&self, _: std::time::SystemTime) -> Duration {
                Duration::from_secs(3 * 3600)
            }
        }
        let f = crate::app::sleep::set_fading(&sp, &store, secs(600), secs(150), &Slept, &mut |_| {}).unwrap();
        assert!(marked(&f.said) && f.said.contains("went to sleep"), "slept: {}", f.said);
        sp.set_now(crate::domain::NowPlaying { state: crate::domain::Play::Paused, ..Default::default() });
        let f = crate::app::sleep::set_fading(&sp, &store, secs(200), secs(150), &Quick, &mut |_| {}).unwrap();
        assert!(marked(&f.said), "paused: {}", f.said);
        sp.set_now(crate::domain::NowPlaying { state: crate::domain::Play::Playing, ..Default::default() });
        let held = store.lock_auto(&sp.player().uuid).unwrap().got().unwrap();
        let f = crate::app::sleep::set_fading(&sp, &store, secs(200), secs(150), &Quick, &mut |_| {}).unwrap();
        assert!(marked(&f.said), "busy: {}", f.said);
        drop(held);
    });
}

#[test]
fn a_room_that_is_busy_or_lent_to_a_job_speaks_the_language() {
    use crate::app::auto::Auto;
    use crate::i18n::msg;
    in_language("xx", || {
        for m in [
            msg!("fade-busy", room = "Kitchen"),
            msg!("fade-busy-here", room = "Kitchen"),
            msg!("announce-busy", room = "Kitchen"),
            msg!("announce-busy-here", room = "Kitchen"),
            msg!("ceiling-set-window", room = "Kitchen", level = 40_i64),
            msg!("window-ceiling-tip"),
            msg!("auto-lent-left", room = "Kitchen", names = "sub", count = 1_i64),
            msg!("auto-lent-left", room = "Kitchen", names = "sub and height", count = 2_i64),
        ] {
            assert!(marked(&m), "{m}");
        }
        // a loop that has nothing switched has nothing to say when it gives up
        assert!(Auto::default().give_up(&FakeSpeaker::new(), &crate::app::fakes::MemStore::default()).is_none());
    });
}

#[test]
fn soft_alarms_speak_the_language() {
    use crate::app::fade::Pace;
    use crate::app::fakes::MemStore;
    use crate::app::ports::Store;
    use crate::app::soft;
    use crate::domain::alarm::{Recurrence, TimeOfDay};
    use std::time::Duration;
    struct Quick;
    impl Pace for Quick {
        fn wait(&self, _: Duration) -> bool {
            true
        }
    }
    in_language("xx", || {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.volume = 10);
        sp.set_clock(Some(crate::domain::alarm::SpeakerTime::weekday_at(2, TimeOfDay { hour: 7, minute: 1 })));
        sp.set_now(crate::domain::NowPlaying { state: crate::domain::Play::Stopped, ..Default::default() });
        let at = TimeOfDay { hour: 7, minute: 0 };
        let said = soft::add(&sp, &store, &sp.player().clone(), at, &Recurrence::Daily, 30, None, Duration::from_secs(600)).unwrap();
        assert!(marked(&said) && said.contains("xx: 10 min"), "{said}");
        let e = soft::add(&sp, &store, &sp.player().clone(), at, &Recurrence::Daily, 1, None, Duration::from_secs(600)).unwrap_err().to_string();
        assert!(marked(&e), "{e}");
        let (mut watch, mut lines) = (soft::Watch::default(), Vec::new());
        soft::step(&sp, &sp, &store, &mut watch, &Quick, &mut |l| lines.push(l.to_string()));
        sp.set_now(crate::domain::NowPlaying { state: crate::domain::Play::Playing, ..Default::default() });
        soft::step(&sp, &sp, &store, &mut watch, &Quick, &mut |l| lines.push(l.to_string()));
        assert!(!lines.is_empty() && lines.iter().all(|l| marked(l)), "{lines:?}");
        // another sonostune holds the room: the line that says why
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.volume = 10);
        sp.set_clock(Some(crate::domain::alarm::SpeakerTime::weekday_at(2, TimeOfDay { hour: 7, minute: 1 })));
        sp.set_now(crate::domain::NowPlaying { state: crate::domain::Play::Stopped, ..Default::default() });
        soft::add(&sp, &store, &sp.player().clone(), at, &Recurrence::Daily, 30, None, Duration::from_secs(600)).unwrap();
        let held = store.lock_auto(&sp.player().uuid).unwrap().got().unwrap();
        let (mut watch, mut lines) = (soft::Watch::default(), Vec::new());
        soft::step(&sp, &sp, &store, &mut watch, &Quick, &mut |l| lines.push(l.to_string()));
        sp.set_now(crate::domain::NowPlaying { state: crate::domain::Play::Playing, ..Default::default() });
        soft::step(&sp, &sp, &store, &mut watch, &Quick, &mut |l| lines.push(l.to_string()));
        assert!(lines.len() == 1 && marked(&lines[0]), "{lines:?}");
        drop(held);
        // the store that can't be read, and the one that can't keep
        store.fail_soft_loads.store(true, std::sync::atomic::Ordering::SeqCst);
        let mut lines = Vec::new();
        let mut watch = soft::Watch::default();
        sp.set_now(crate::domain::NowPlaying { state: crate::domain::Play::Stopped, ..Default::default() });
        soft::step(&sp, &sp, &store, &mut watch, &Quick, &mut |_| {});
        sp.set_now(crate::domain::NowPlaying { state: crate::domain::Play::Playing, ..Default::default() });
        soft::step(&sp, &sp, &store, &mut watch, &Quick, &mut |l| lines.push(l.to_string()));
        assert!(lines.len() == 1 && marked(&lines[0]), "{lines:?}");
        store.fail_soft_loads.store(false, std::sync::atomic::Ordering::SeqCst);
        // the speaker gives no clock, and no alarms
        let mut lines = Vec::new();
        let mut watch = soft::Watch::default();
        sp.set_clock(None);
        sp.set_now(crate::domain::NowPlaying { state: crate::domain::Play::Stopped, ..Default::default() });
        soft::step(&sp, &sp, &store, &mut watch, &Quick, &mut |_| {});
        sp.set_now(crate::domain::NowPlaying { state: crate::domain::Play::Playing, ..Default::default() });
        soft::step(&sp, &sp, &store, &mut watch, &Quick, &mut |l| lines.push(l.to_string()));
        assert!(lines.len() == 1 && marked(&lines[0]), "no clock: {lines:?}");
        sp.refuse_alarms(true);
        let mut lines = Vec::new();
        let mut watch = soft::Watch::default();
        sp.set_now(crate::domain::NowPlaying { state: crate::domain::Play::Stopped, ..Default::default() });
        soft::step(&sp, &sp, &store, &mut watch, &Quick, &mut |_| {});
        sp.set_now(crate::domain::NowPlaying { state: crate::domain::Play::Playing, ..Default::default() });
        soft::step(&sp, &sp, &store, &mut watch, &Quick, &mut |l| lines.push(l.to_string()));
        assert!(lines.len() == 1 && marked(&lines[0]), "no alarms: {lines:?}");
        sp.refuse_alarms(false);
        store.fail_soft_saves.store(true, std::sync::atomic::Ordering::SeqCst);
        let e = soft::add(&sp, &store, &sp.player().clone(), at, &Recurrence::Daily, 30, None, Duration::from_secs(600)).unwrap_err().to_string();
        assert!(marked(&e), "{e}");
    });
}

#[test]
fn the_queue_speaks_the_language() {
    use crate::app::queue_edit::*;
    in_language("xx", || {
        let sp = FakeSpeaker::new();
        assert!(marked(&save(&sp, "").unwrap_err().to_string()));
        assert!(marked(&clear(&sp, "Some Other Room").unwrap_err().to_string()), "the queue changed");
        assert!(marked(&emptying(&sp).unwrap().question()));
        assert!(marked(&crate::domain::playqueue::parse_number("0").unwrap_err()));
        assert!(marked(&crate::domain::playqueue::parse_block("5-3").unwrap_err()));
    });
}

#[test]
fn the_domain_texts_come_out_in_the_language() {
    use crate::domain::{link, profile, setting::Setting};
    in_language("xx", || {
        assert!(marked(&Setting::Sub.name()) && marked(&Setting::Sub.parse("loud").unwrap_err()));
        assert!(marked(&Setting::Sub.missing_hardware().unwrap()));
        assert!(marked(&Setting::Crossover.missing_hardware().unwrap()), "setting-needs-amp");
        assert!(marked(&Setting::MusicMode.parse("loud").unwrap_err()), "setting-mode-bad");
        assert!(marked(&crate::domain::Value::MusicMode(crate::domain::setting::MusicMode::Full).shown()));
        let unsaid = crate::domain::State { music_surround: None, ..Default::default() };
        assert!(marked(&unsaid.missing(Setting::MusicSurround).unwrap()), "setting-not-said");
        assert!(marked(&link::parse("").unwrap_err()) && marked(&link::content_of("text/html").unwrap_err()));
        assert!(marked(&profile::check_name("film").unwrap_err()) && marked(&profile::about("film").unwrap()));
        assert!(marked(&crate::domain::sleep::left(std::time::Duration::from_secs(90))));
        assert!(marked(&crate::domain::now::Source::Tv.word()) && marked(&crate::domain::now::Source::Tv.explained()));
        assert!(marked(&crate::domain::library::pick(&[], "favourite", "1").unwrap_err()));
    });
}

#[test]
fn what_a_note_held_and_the_list_joins_come_out_in_the_language() {
    in_language("xx", || {
        let list = crate::i18n::list_and(&["a".to_string(), "b".to_string(), "c".to_string()]);
        assert_eq!(list, "xx: xx: a, b and c", "both joins are messages");
    });
}

#[test]
fn json_errors_keep_their_code_and_follow_the_language() {
    use crate::app::coded::code_of;
    use crate::app::{control, rooms};
    use crate::ui::json::error_from;
    let run = || {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let nothing = control::undo(&sp, &store).unwrap_err();
        let room = rooms::pin(&store, &[sp.player().clone()], "Nowhere").unwrap_err();
        [nothing, room].map(|e| serde_json::from_str::<serde_json::Value>(&error_from(code_of(&*e), &e.to_string())).unwrap())
    };
    let english = run();
    let made_up = in_language("xx", run);
    for (en, xx) in english.iter().zip(&made_up) {
        assert_eq!(en["error"]["code"], xx["error"]["code"], "the code never changes");
        assert!(!en["error"]["message"].as_str().unwrap().starts_with("xx: "));
        assert!(xx["error"]["message"].as_str().unwrap().starts_with("xx: "), "{xx}");
    }
    assert_eq!(english[0]["error"]["code"], "nothing_to_undo");
}

#[cfg(feature = "measure")]
#[test]
fn measuring_and_comparing_speak_the_language() {
    use crate::app::measure::{preflight, stopped_text};
    use crate::domain::compare::{wobble_lines, Which};
    in_language("xx", || {
        let sp = FakeSpeaker::new();
        let mut st = sp.state();
        st.mute = true;
        assert!(marked(&preflight(&st, "Den", false, false, &crate::domain::Change::trueplay()).unwrap_err().why));
        assert!(marked(&stopped_text()));
        // the setting to measure: the refusals, the notes and the results speak the language too
        use crate::domain::{Change, Setting, Value};
        assert!(marked(&Change::parse(Setting::Sub, None).unwrap_err()));
        assert!(marked(&Change::parse(Setting::Sub, Some("0,99")).unwrap_err()));
        assert!(marked(&Change::parse(Setting::Sub, Some("3,3")).unwrap_err()));
        assert!(marked(&Change::parse(Setting::Loudness, Some("0,4")).unwrap_err()));
        assert!(marked(&Change::parse(Setting::Light, None).unwrap_err()));
        let bar = crate::domain::State { caps: crate::domain::Capabilities { sub: false, ..Default::default() }, ..Default::default() };
        assert!(marked(&Change::levels(Setting::Sub, 0, 4).unwrap().refuse(&bar).unwrap()));
        let note = crate::domain::note::Measure { volume: 30, set_volume: 20, change: Change::trueplay(), was: Value::On(true), null: false, media: None, named: None, open_setting: false, only_setting: false, fallback: String::new(), ours: None, group: None };
        let held = crate::domain::note::Note { room: "R".into(), name: "Den".into(), since: 1, job: crate::domain::note::Job::Measure(Box::new(note)) }.held();
        assert!(marked(&held), "{held}");
        assert!(wobble_lines().iter().all(|l| marked(l)));
        assert!(marked(&Which::TrueplayOn.describe()));
        assert!(marked(&crate::app::grouping::tv_gone("Den")));
    });
}

#[test]
fn the_blind_test_speaks_the_language() {
    use crate::app::blind::{closing, parse, preflight, reveal, Outcome};
    use crate::domain::blind::{Answer, Label, Round, Tally};
    use crate::domain::{Change, Setting, Value};
    in_language("xx", || {
        let sp = FakeSpeaker::new().stopped();
        let loud = Change::parse(Setting::Loudness, None).unwrap();
        assert!(marked(&preflight(&sp.state(), "Den", &loud).unwrap_err().to_string()), "nothing playing");
        for e in [parse(Setting::Volume, &[]), parse(Setting::Sub, &[]), parse(Setting::Sub, &["a".into(), "b".into()]), parse(Setting::Loudness, &["1".into()])] {
            assert!(marked(&e.unwrap_err()));
        }
        let rounds = vec![
            Round { a: Value::On(true), b: Value::On(false), answer: Answer::Prefer(Label::A) },
            Round { a: Value::On(true), b: Value::On(false), answer: Answer::Prefer(Label::B) },
            Round { a: Value::On(false), b: Value::On(true), answer: Answer::Same },
        ];
        let tally = Tally::of(&rounds, loud.first);
        let out = Outcome { change: loud, was: Value::On(true), rounds, tally, leading: None, could_be_luck: false, winner: None, stopped: false, kept: false };
        for line in reveal(&out) {
            assert!(marked(&line), "{line}");
        }
        assert!(marked(&closing(&out)));
        assert!(marked(&closing(&Outcome { kept: true, winner: Some(Value::On(false)), ..out.clone() })));
        let lucky = Outcome { leading: Some(Value::On(false)), could_be_luck: true, ..out };
        assert!(reveal(&lucky).iter().all(|l| marked(l)) && reveal(&lucky).iter().any(|l| l.contains("luck")), "{:?}", reveal(&lucky));
    });
}

#[test]
fn a_fade_says_what_it_did_in_the_language() {
    use crate::app::fade::{fade, Opts, Pace};
    use crate::app::fakes::{FakeSpeaker, MemStore};
    use crate::domain::fade::Way;
    use std::time::Duration;
    struct Quick(bool);
    impl Pace for Quick {
        fn wait(&self, _: Duration) -> bool {
            self.0
        }
    }
    in_language("xx", || {
        let o = |way| Opts { way, length: Duration::from_secs(300), to: None, only_if_playing: false };
        for (way, carry_on) in [(Way::In, true), (Way::Out, true), (Way::Out, false)] {
            let (sp, store) = (FakeSpeaker::new(), MemStore::default());
            if way == Way::In {
                sp.set_now(crate::domain::NowPlaying { state: crate::domain::Play::Stopped, ..Default::default() });
            }
            let mut lines = Vec::new();
            let done = fade(&sp, &store, &o(way), &Quick(carry_on), &mut |l| lines.push(l.to_string())).unwrap();
            assert!(marked(&done.said), "{}", done.said);
            assert!(lines.iter().all(|l| marked(l)), "{lines:?}");
        }
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.set_now(crate::domain::NowPlaying { state: crate::domain::Play::Playing, ..Default::default() });
        assert!(marked(&fade(&sp, &store, &o(Way::In), &Quick(true), &mut |_| {}).unwrap_err().to_string()), "fade in on music");
        assert!(marked(&crate::domain::fade::parse("soon").unwrap_err()));
        assert!(marked(&crate::domain::fade::parse("0").unwrap_err()));
        assert!(marked(&crate::domain::fade::parse("9h").unwrap_err()));
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.volume = 0);
        assert!(marked(&fade(&sp, &store, &o(Way::Out), &Quick(true), &mut |_| {}).unwrap_err().to_string()));
        assert!(marked(&fade(&sp, &store, &o(Way::In), &Quick(true), &mut |_| {}).unwrap_err().to_string()));
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.fail_buttons(true);
        sp.ignore_stop(true);
        let done = fade(&sp, &store, &o(Way::Out), &Quick(true), &mut |_| {}).unwrap();
        assert!(marked(&done.said), "{}", done.said);
    });
}

#[test]
fn the_music_library_says_what_it_did_in_the_language() {
    use crate::app::fakes::{FakeMediaServer, FakeServers};
    use crate::app::library::{pick_server, prepare, servers, start, Started, Target};
    use crate::app::queue::Mode;
    use crate::domain::musicserver::{Node, Track};
    use std::sync::Arc;
    in_language("xx", || {
        assert!(marked(&servers(&FakeServers::default()).unwrap_err().to_string()), "no server");
        assert!(marked(&servers(&FakeServers { fail: true, ..Default::default() }).unwrap_err().to_string()), "a search that fails");
        let server = Arc::new(FakeMediaServer::new("Synology"));
        server.put("0", vec![Node::Track(Track { id: "t".into(), title: "Song".into(), uri: "http://192.0.2.50:8200/t.flac".into(), ..Default::default() })]);
        let list = servers(&FakeServers { list: vec![server.clone()], ..Default::default() }).unwrap();
        assert!(marked(&pick_server(&list, "nope").unwrap_err()));
        let sp = FakeSpeaker::new();
        let what = prepare(&*server, Target::Folder { id: "empty".into(), title: "Nothing".into() });
        assert!(marked(&what.unwrap_err().to_string()), "a folder with no songs");
        let track = Track { id: "t".into(), title: "Song".into(), uri: "http://192.0.2.50:8200/t.flac".into(), ..Default::default() };
        let what = prepare(&*server, Target::Track(track)).unwrap();
        let Started::Done(done) = start(&sp, &what, Mode::Replace, true).unwrap() else { panic!("asked") };
        assert!(marked(&done.words()), "{}", done.words());
    });
}

#[test]
fn the_speakers_own_library_says_what_it_did_in_the_language() {
    use crate::adapters::speakerlib::DemoLibrary;
    use crate::app::fakes::FakeServers;
    use crate::app::library::{look_for, pick_server, prepare, servers, start, Started, Target};
    use crate::app::queue::Mode;
    use crate::app::ports::Servers;
    use crate::app::speakerlib::WithSpeaker;
    use std::sync::Arc;
    let player = FakeSpeaker::new().player().clone();
    in_language("xx", || {
        let p = player.clone();
        let net = FakeServers::default();
        let src = WithSpeaker::new(&net, Some(Arc::new(move || Box::new(DemoLibrary::new(p.clone())) as Box<dyn crate::app::ports::MediaServer>)), "Den");
        let list = servers(&src).unwrap();
        assert!(marked(&list[0].name), "{}", list[0].name);
        let ms = src.open(&list[0]);
        let top = look_for(&*ms, None, Some("0"), "x").unwrap_err().to_string();
        assert!(marked(&top), "searching at the top: {top}");
        let none = look_for(&*ms, None, Some("A:ALBUM"), "").unwrap_err().to_string();
        assert!(marked(&none), "{none}");
        let long = look_for(&*ms, None, Some("A:ALBUM"), &"x".repeat(500)).unwrap_err().to_string();
        assert!(marked(&long), "{long}");
        let crate::app::library::View::Folder { title, .. } = look_for(&*ms, None, Some("A:ALBUM"), "harbour").unwrap() else { panic!("a folder") };
        assert!(marked(&title), "{title}");
        let big = prepare(&*ms, Target::Folder { id: "A:ALBUM".into(), title: "Albums".into() }).unwrap_err().to_string();
        assert!(marked(&big), "too much at once: {big}");
        let what = prepare(&*ms, Target::Folder { id: "A:ALBUM/Harbour%20Lights".into(), title: "Harbour Lights".into() }).unwrap();
        let sp = FakeSpeaker::new();
        let Started::Done(done) = start(&sp, &what, Mode::Replace, true).unwrap() else { panic!("asked") };
        assert!(marked(&done.words()), "{}", done.words());
        let Started::Done(done) = start(&sp, &what, Mode::Add, true).unwrap() else { panic!("asked") };
        assert!(marked(&done.words()), "{}", done.words());
        assert!(pick_server(&list, "nope").is_err());
    });
}

#[test]
fn loading_a_queue_and_playing_a_list_speak_the_language() {
    use crate::app::fakes::{FakeHost, FakeTags};
    use crate::app::playlist::{Ending, Step};
    use crate::app::queue::{load, Mode, Replacing};
    in_language("xx", || {
        let sp = FakeSpeaker::new();
        let e = load(&sp, &FakeHost::default(), &FakeTags, &[], Mode::Replace).err().unwrap().to_string();
        assert!(marked(&e), "{e}");
        let replacing = Replacing { room: "Den".into(), tracks: 1 };
        assert!(marked(&replacing.notice()) && replacing.notice().contains("(1 track)"), "{}", replacing.notice());
        assert!(replacing.question().contains("xx: Go on?"), "{}", replacing.question());
        for step in [Step::LastTrack, Step::Retrying { number: 2 }, Step::Missing { number: 2, name: "a.mp3".into(), staying: 1 }, Step::Over { ending: Ending::Finished, played: 3 }, Step::Over { ending: Ending::TakenOver, played: 1 }] {
            assert!(marked(&step.say().unwrap()), "{step:?}");
        }
        assert!(marked(&crate::app::playlist::load(std::path::Path::new("/nowhere/at/all.txt"), None).unwrap_err().to_string()));
    });
}

#[test]
fn deleting_a_playlist_speaks_the_language() {
    use crate::app::playlist_edit::{delete, find, Doomed};
    use crate::domain::library::Entry;
    in_language("xx", || {
        let entry = |id: &str, title: &str| Entry { id: id.into(), title: title.into(), ..Default::default() };
        let sp = FakeSpeaker::new();
        sp.put_library("SQ:", vec![entry("SQ:5", "Cooking"), entry("SQ:6", "Mix"), entry("SQ:7", "Mix")]);
        let doomed = find(&sp, "1").unwrap();
        assert!(marked(&doomed.notice()) && marked(&doomed.question()), "{}", doomed.question());
        for e in [find(&sp, "Coo").unwrap_err().to_string(), find(&sp, "mix").unwrap_err().to_string(), find(&sp, "9").unwrap_err().to_string()] {
            assert!(marked(&e), "{e}");
        }
        let other = Doomed { id: "FV:2/9".into(), ..doomed.clone() };
        assert!(marked(&delete(&sp, &other).unwrap_err().to_string()));
        sp.put_library("SQ:", vec![entry("SQ:5", "Other")]);
        assert!(marked(&delete(&sp, &doomed).unwrap_err().to_string()), "changed");
        sp.put_library("SQ:", vec![entry("SQ:5", "Cooking")]);
        sp.keep_on_delete(true);
        assert!(marked(&delete(&sp, &doomed).unwrap_err().to_string()), "still there");
        sp.keep_on_delete(false);
        sp.unreadable_after_delete(true);
        assert!(marked(&delete(&sp, &doomed).unwrap_err().to_string()), "unconfirmed");
        let sp = FakeSpeaker::new();
        sp.put_library("SQ:", vec![entry("SQ:5", "Cooking")]);
        assert!(marked(&delete(&sp, &doomed).unwrap()), "done");
        assert!(marked(&crate::app::ports::Speaker::delete_playlist(&crate::adapters::demo::DemoSpeaker::new(), "SQ:5").unwrap_err().to_string()));
    });
}

#[test]
fn looking_inside_a_playlist_speaks_the_language() {
    use crate::app::inside::{look, Cut, Gone, Inside, Song, WITHIN};
    use crate::domain::library::Entry;
    in_language("xx", || {
        let sp = FakeSpeaker::new();
        sp.put_library("SQ:", vec![Entry { id: "SQ:1".into(), title: "Friday".into(), ..Default::default() }]);
        let playlist = |id: &str| Entry { id: id.into(), title: "Friday".into(), ..Default::default() };
        // empty, gone, a service's playlist and a speaker that says no
        for (entry, what) in [(playlist("SQ:7"), "gone"), (playlist("FV:2/3"), "from a service")] {
            let e = look(&sp, &entry, WITHIN, &|| false).unwrap_err().to_string();
            assert!(marked(&e), "{what}: {e}");
        }
        sp.refuse_list("SQ:1");
        let e = look(&sp, &playlist("SQ:1"), WITHIN, &|| false).unwrap_err().to_string();
        assert!(marked(&e), "{e}");
        let e = look(&sp, &playlist("SQ:1"), WITHIN, &|| true).unwrap_err().to_string();
        assert!(marked(&e), "{e}");
        let some = Inside { id: "SQ:1".into(), title: "Friday".into(), songs: vec![Song { number: 1, title: String::new(), artist: String::new(), album: String::new() }], total: Some(9), left_out: 2, more: true, cut: Cut::Limit };
        assert!(marked(&some.heading()) && marked(&some.empty_note()), "{}", some.heading());
        assert!(some.notes().len() == 2 && some.notes().iter().all(|n| marked(n)), "{:?}", some.notes());
        for cut in [Cut::Limit, Cut::Short, Cut::Failed] {
            let part = Inside { cut, ..some.clone() };
            assert!(part.notes().iter().all(|n| marked(n)), "{cut:?}: {:?}", part.notes());
        }
        let gone = Gone { title: "Friday".into() };
        assert!(marked(&gone.to_string()) && marked(&gone.in_window()), "{gone}");
    });
}

#[test]
fn the_buttons_say_what_they_did_in_the_language() {
    use crate::app::playback::{act, Action};
    in_language("xx", || {
        let sp = FakeSpeaker::new();
        let said = |r: Result<String, Box<dyn std::error::Error + Send + Sync>>| r.unwrap_or_else(|e| e.to_string());
        assert!(marked(&said(act(&sp, None, Action::Resume))), "the TV input has no play button");
        sp.cut_buttons(true);
        assert!(marked(&act(&sp, None, Action::Pause).unwrap_err().to_string()), "a source without that button");
        sp.fail_reads(true);
        assert!(marked(&act(&sp, None, Action::Pause).unwrap_err().to_string()), "a speaker that can't be reached");
    });
}

#[test]
fn saving_the_room_tuning_says_what_went_wrong_in_the_language() {
    use crate::app::fakes::{FakeEvents, FakeTuning};
    use crate::app::tuning::save;
    use crate::domain::tuning::Tuning;
    in_language("xx", || {
        let events = FakeEvents::new(std::time::Duration::from_secs(600));
        let e = save(&FakeTuning::new(), &events, &MemStore::default(), 1, std::time::Duration::from_millis(100)).err().unwrap().to_string();
        assert!(marked(&e) && e.contains("within 1 second,"), "{e}");
        let t = Tuning::default();
        assert!(marked(&t.summary()) && marked(&t.describe()));
        assert!(marked(&Tuning::from_text("room=x").unwrap_err()));
        assert!(marked(&crate::domain::format::AudioFormat(0).name()) && marked(&crate::domain::format::AudioFormat(5).name()));
        assert!(crate::domain::format::AudioFormat(18).name() == "Dolby 5.1", "a brand name is not translated");
    });
}

#[test]
fn the_adapters_say_their_errors_in_the_language() {
    in_language("xx", || {
        assert!(marked(&crate::adapters::store::no_folder()));
        assert!(marked(&crate::adapters::upnp::library::cant_list()) && marked(&crate::adapters::upnp::library::cant_play()));
        assert!(marked(&crate::app::ports::slow()));
        let e = crate::adapters::fileserver::start_file_server(std::path::Path::new("/nowhere/at/all.mp3"), "192.0.2.1").err().unwrap().to_string();
        assert!(marked(&e), "{e}");
        assert!(marked(&crate::app::ports::Unreachable { host: "192.0.2.1".into(), why: "refused".into() }.to_string()));
        assert!(marked(&crate::app::ports::NotASpeaker("192.0.2.1".into()).to_string()));
        assert!(marked(&crate::app::connect::not_found_text()));
    });
}

#[cfg(feature = "measure")]
#[test]
fn the_measurement_logs_and_files_speak_the_language() {
    use crate::adapters::store::curve_csv;
    use crate::app::fakes::FakeMic;
    use crate::app::measure::mic_check;
    in_language("xx", || {
        let e = curve_csv::load(std::path::Path::new("/nowhere/at/all.csv")).unwrap_err().to_string();
        assert!(marked(&e), "{e}");
        let said = mic_check(&mut FakeMic { silent: false, seed: 1, takes: 1 }, 0.1).unwrap();
        assert!(marked(&said), "{said}");
        let blocked = mic_check(&mut FakeMic { silent: true, seed: 1, takes: 0 }, 0.1).unwrap_err().to_string();
        assert!(marked(&blocked), "{blocked}");
    });
}

#[test]
fn json_errors_split_at_the_end_of_the_first_sentence_in_any_script() {
    use crate::ui::json::{error_from, not_for_json, usage_error};
    use crate::app::coded::Code;
    let split = |text: &str| -> (String, String) {
        let v: serde_json::Value = serde_json::from_str(&error_from(Code::Failed, text)).unwrap();
        (v["error"]["message"].as_str().unwrap().into(), v["error"]["what_to_do"].as_str().unwrap().into())
    };
    // a language without capital letters, one that puts no space after its full stop, one with its own mark
    assert_eq!(split("\u{30B9}\u{30D4}\u{30FC}\u{30AB}\u{30FC}\u{304C}\u{3042}\u{308A}\u{307E}\u{305B}\u{3093}\u{3002}\u{3082}\u{3046}\u{4E00}\u{5EA6}\u{8A66}\u{3057}\u{3066}\u{304F}\u{3060}\u{3055}\u{3044}\u{3002}").0, "\u{30B9}\u{30D4}\u{30FC}\u{30AB}\u{30FC}\u{304C}\u{3042}\u{308A}\u{307E}\u{305B}\u{3093}\u{3002}");
    assert_eq!(split("\u{0644}\u{0645} \u{0646}\u{062C}\u{062F}\u{0647}\u{061F} \u{062D}\u{0627}\u{0648}\u{0644} \u{0645}\u{0631}\u{0629} \u{0623}\u{062E}\u{0631}\u{0649}.").0, "\u{0644}\u{0645} \u{0646}\u{062C}\u{062F}\u{0647}\u{061F}");
    // the marks `sentence` accepts as an end are the ones the split cuts at: an ellipsis, a danda
    assert_eq!(split("Wait\u{2026} Try again.").0, "Wait\u{2026}");
    assert_eq!(split("\u{0930}\u{0941}\u{0915}\u{094B}\u{0964} \u{092B}\u{093F}\u{0930} \u{0915}\u{094B}\u{0936}\u{093F}\u{0936} \u{0915}\u{0930}\u{0947}\u{0902}\u{0964}").0, "\u{0930}\u{0941}\u{0915}\u{094B}\u{0964}");
    for end in crate::i18n::SPACED_ENDS {
        assert_eq!(split(&format!("One{end} Two.")).0, format!("One{end}"), "{end}");
        assert_eq!(crate::i18n::sentence(&format!("One{end}")), format!("One{end}"));
    }
    // a question or an exclamation ends the message, and so does a digit after the mark
    assert_eq!(split("Is it on? Check the cable.").0, "Is it on?");
    assert_eq!(split("It failed! 3 tries are left.").0, "It failed!");
    // English stays as it was: no split in an address, none before a lower case word
    assert_eq!(split("Type 192.168.1.20 and try again").0, "Type 192.168.1.20 and try again");
    assert_eq!(split("It is e.g. this one. Try again.").0, "It is e.g. this one.");
    assert_eq!(split("It failed. Try again.").1, "Try again.");
    in_language("xx", || {
        let v: serde_json::Value = serde_json::from_str(&usage_error("error: unexpected argument")).unwrap();
        assert!(marked(v["error"]["what_to_do"].as_str().unwrap()));
        let v: serde_json::Value = serde_json::from_str(&not_for_json("play")).unwrap();
        assert!(marked(v["error"]["message"].as_str().unwrap()) && marked(v["error"]["what_to_do"].as_str().unwrap()));
        assert_eq!(v["error"]["code"], "not_for_json", "the code never changes");
    });
}

#[test]
fn what_a_phone_says_when_nothing_is_found_comes_out_in_the_language() {
    use crate::app::find::{why_nothing, Link};
    in_language("xx", || {
        for link in [Link::WifiOff, Link::NoWifi, Link::Vpn, Link::Wifi, Link::Unknown, Link::NoLocalNetwork] {
            assert!(marked(&why_nothing(link)), "{link:?}");
        }
    });
}

#[test]
fn the_windows_words_about_kept_rooms_come_out_in_the_language() {
    use crate::i18n::msg;
    in_language("xx", || {
        assert!(marked(&msg!("window-searching-kept")));
        assert!(marked(&msg!("window-kept-checking")));
        let gone = msg!("window-kept-gone", room = "Den");
        assert!(marked(&gone) && gone.contains("Den"), "{gone}");
    });
}

#[test]
fn the_clock_rules_say_everything_in_the_language() {
    use crate::app::clock::{apply_due, apply_missed, away, missed, skip};
    use crate::domain::auto::{AutoFile, Rule};
    use crate::app::ports::Store;
    in_language("xx", || {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        store.save_auto(&AutoFile { on: false, rules: vec![Rule::parse_line("any 21:00-23:00 late").unwrap()], unread: Vec::new() }).unwrap();
        sp.fail_reads(true);
        assert!(marked(&apply_due(&sp, &store, 21 * 60, 1_800_000_000).message()), "out of reach");
        let waiting = missed(&store, 21 * 60 + 10, 1_800_000_100);
        assert!(marked(&waiting[0].text), "{}", waiting[0].text);
        sp.fail_reads(false);
        assert!(marked(&apply_due(&sp, &store, 21 * 60, 1_800_000_000).message()), "switched");
        assert!(marked(&apply_due(&sp, &store, 12 * 60, 1_800_000_000).message()), "put back");
        assert!(marked(&apply_due(&sp, &store, 12 * 60, 1_800_000_000).message()), "nothing to do");
        assert!(marked(&apply_missed(&sp, &store, 23 * 60 + 30, 1_800_000_200, waiting[0].at, waiting[0].minute).message()), "past");
        assert!(marked(&away(&store, 21 * 60, 1_800_000_300).message()));
        assert!(marked(&skip(&store, 1, 1).unwrap()));
        store.foreign.lock().unwrap().push(sp.player().uuid.clone());
        assert!(marked(&apply_due(&sp, &store, 21 * 60, 1_800_000_000).message()), "busy");
        assert!(missed(&store, 21 * 60, 1_800_000_400).iter().all(|w| marked(&w.text)));
        store.fail_clock.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(marked(&apply_due(&sp, &store, 21 * 60, 1_800_000_000).message()), "can't read");
    });
}

#[test]
fn an_announcement_says_everything_in_the_language() {
    use crate::app::announce::{announce, Options};
    use crate::app::fakes::FakeHost;
    use crate::app::ports::QueueSpeaker;
    use std::sync::atomic::AtomicBool;
    in_language("xx", || {
        let (sp, store, stop) = (FakeSpeaker::new(), MemStore::default(), AtomicBool::new(false));
        let rooms: [&dyn QueueSpeaker; 1] = [&sp];
        let none = announce(&rooms, &FakeHost::default(), &store, std::path::Path::new("/nope/doorbell.mp3"), &Options::new(None, &stop));
        assert!(marked(&none.failed[0]), "{}", none.failed[0]);
        let file = std::env::temp_dir().join(format!("sonostune-lang-{}.mp3", std::process::id()));
        std::fs::write(&file, b"ID3").unwrap();
        let o = Options { longest: std::time::Duration::from_millis(5), poll: std::time::Duration::from_millis(1), ..Options::new(Some(40), &stop) };
        let done = announce(&rooms, &FakeHost::default(), &store, &file, &o);
        let _ = std::fs::remove_file(&file);
        assert!(!done.any_failed(), "{}", done.text());
        for line in done.text().lines() {
            assert!(line.starts_with("xx: ") || line == "Fake Room", "not in the language: {line}");
        }
        assert!(done.text().lines().count() >= 3);
    });
}

#[test]
fn the_volume_ceiling_says_everything_in_the_language() {
    use crate::app::ceiling::{self, Guard};
    use crate::domain::ceiling::parse;
    in_language("xx", || {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.volume = 80);
        let set = ceiling::set(&sp, &store, Some(40), ceiling::Via::Terminal).unwrap();
        let pulled = Guard::default().look(&sp, &store, None);
        let lines = [set, ceiling::show(&store).unwrap(), pulled[0].clone(), ceiling::set(&sp, &store, None, ceiling::Via::Window).unwrap(), ceiling::set(&sp, &store, None, ceiling::Via::Window).unwrap(), ceiling::show(&store).unwrap(), parse("loud").unwrap_err()];
        for line in lines {
            assert!(marked(&line), "not in the language: {line}");
        }
        let window = ceiling::set(&sp, &store, Some(40), ceiling::Via::Window).unwrap();
        assert!(marked(&window), "{window}");
        let alarm = crate::app::alarms::add_under(&sp, &store, sp.player(), crate::domain::alarm::TimeOfDay { hour: 7, minute: 0 }, &crate::domain::alarm::Recurrence::Daily, 60, None, &[]).unwrap();
        assert!(alarm.contains("xx: The alarm was asked for"), "{alarm}");
        // an alarm that rings in other rooms says it in the language, and so does every way it can be refused
        sp.set_rooms(&[("RINCON_K", "Kitchen")]);
        let at = crate::domain::alarm::TimeOfDay { hour: 7, minute: 0 };
        let with = |days: &crate::domain::alarm::Recurrence, rooms: &[&str]| crate::app::alarms::add_under(&sp, &store, sp.player(), at, days, 20, None, &rooms.iter().map(|r| r.to_string()).collect::<Vec<_>>());
        let said = with(&crate::domain::alarm::Recurrence::Weekdays, &["Kitchen"]).unwrap();
        assert!(said.contains("xx: It also rings in Kitchen. 3 minutes before it starts") && said.contains("xx: The rooms only join while sonostune runs the rules"), "{said}");
        for e in [with(&crate::domain::alarm::Recurrence::Once, &["Kitchen"]), with(&crate::domain::alarm::Recurrence::Daily, &[" "]), with(&crate::domain::alarm::Recurrence::Daily, &["Garage"])] {
            let e = e.unwrap_err().to_string();
            assert!(marked(&e), "not in the language: {e}");
        }
    });
}

#[test]
fn a_fixed_volume_says_everything_in_the_language() {
    use crate::app::announce::{announce, Options};
    use crate::app::fade::{fade, Opts, Pace};
    use crate::domain::fade::Way;
    struct NoWait;
    impl Pace for NoWait {
        fn wait(&self, _: std::time::Duration) -> bool {
            true
        }
    }
    in_language("xx", || {
        let (sp, store) = (FakeSpeaker::new().with_fixed_volume(), MemStore::default());
        let opts = Opts { way: Way::Out, length: std::time::Duration::from_secs(300), to: None, only_if_playing: false };
        let said = fade(&sp, &store, &opts, &NoWait, &mut |_| {}).unwrap_err().to_string();
        assert!(marked(&said), "{said}");
        let said = crate::app::ceiling::set(&sp, &store, Some(40), crate::app::ceiling::Via::Window).unwrap_err().to_string();
        assert!(marked(&said), "{said}");
        let said = crate::i18n::msg!("window-volume-fixed");
        assert!(marked(&said), "{said}");
        let stop = std::sync::atomic::AtomicBool::new(false);
        let file = std::env::temp_dir().join(format!("sonostune-fixed-language-{}.mp3", std::process::id()));
        std::fs::write(&file, b"ID3").unwrap();
        let r = announce(&[&sp as &dyn crate::app::ports::QueueSpeaker], &crate::app::fakes::FakeHost::default(), &store, &file, &Options::new(Some(50), &stop));
        let _ = std::fs::remove_file(&file);
        assert!(marked(&r.failed[0]), "{}", r.failed[0]);
    });
}

#[test]
fn backup_and_restore_say_everything_in_the_language() {
    use crate::app::backup::{load, plan, save, take};
    let apply = |p: &crate::app::backup::Plan, r: &[&dyn crate::app::ports::Speaker], c: &dyn AlarmClock, s: &dyn Store| crate::app::backup::apply(p, r, c, s, &crate::app::backup::Stopper::default());
    use crate::app::fakes::MemFiles;
    use crate::app::ports::{AlarmClock, Store};
    use crate::domain::alarm::{Alarm, Recurrence, TimeOfDay};
    use crate::domain::backup::decode;
    use crate::domain::{Player, Setting};
    use std::path::Path;
    in_language("xx", || {
        let player = |n: &str, id: &str| Player { address: "192.0.2.5".into(), uuid: id.into(), room: n.into() };
        let (l, k, store) = (FakeSpeaker::with_player(player("Den", "RINCON_D")).with_model("Sonos Arc"), FakeSpeaker::with_player(player("Attic", "RINCON_A")).with_model("Sonos One"), MemStore::default());
        l.put_alarm(Alarm { id: "1".into(), ..Alarm::new(TimeOfDay { hour: 7, minute: 0 }, &Recurrence::Daily, "RINCON_D", 20) });
        l.set_coordinator("RINCON_A", "RINCON_D");
        store.save_profile("mine", &vec![(Setting::Bass, crate::domain::Value::Level(1))]).unwrap();
        store.save_pins(&["Den".to_string()]).unwrap();
        let taken = take(&[&l, &k], &l, &store, 1).unwrap();
        let (l2, other, store2) = (FakeSpeaker::with_player(player("Den", "RINCON_D")).with_model("Sonos Arc"), FakeSpeaker::with_player(player("Attic", "RINCON_A")).with_model("Sonos Five"), MemStore::default());
        l2.edit(|s| s.bass = 5);
        let p = plan(&taken.backup, &[&l2, &other], &l2, &store2);
        let text = p.text();
        // every line of the preview comes from the language file, except the room names
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            assert!(marked(line), "not in the language: {line}\n{text}");
        }
        assert!(text.contains("xx: the backup is of a") || text.contains("xx: Attic"), "{text}");
        k.fail_reads(true);
        assert!(marked(&take(&[&l, &k], &l, &store, 1).unwrap().problems[0]));
        l2.fail_writes_of(Setting::Bass);
        let report = apply(&p, &[&l2, &other], &l2, &store2);
        let said = report.text();
        for line in said.lines().filter(|l| !l.trim().is_empty()) {
            assert!(marked(line), "{line}");
        }
        let files = MemFiles::default();
        save(&files, Path::new("a.txt"), &taken.backup).unwrap();
        assert!(marked(&save(&files, Path::new("a.txt"), &taken.backup).unwrap_err().to_string()));
        assert!(marked(&load(&files, Path::new("none.txt")).unwrap_err().to_string()));
        for bad in ["", "sonostune-backup 2\nend\n", "sonostune-backup 1\n", "sonostune-backup 1\nbad line\nend\n"] {
            assert!(marked(&decode(bad).unwrap_err()), "{bad:?}");
        }
        // nothing to change, and a whole restore
        let empty = plan(&taken.backup, &[&l, &k], &l, &store);
        assert!(marked(empty.text().lines().next().unwrap().trim()));
        let ok = apply(&plan(&taken.backup, &[&FakeSpeaker::with_player(player("Den", "RINCON_D")).with_model("Sonos Arc")], &l2, &MemStore::default()), &[&l2], &l2, &MemStore::default());
        assert!(marked(&ok.text()) || !ok.is_ok(), "{}", ok.text());
        let _ = l2.alarms().unwrap();
    });
}

#[test]
fn the_line_in_says_everything_in_the_language() {
    use crate::app::line_in::select_line_in;
    in_language("xx", || {
        let sp = FakeSpeaker::new();
        assert!(marked(&select_line_in(&sp, &[], &|_| unreachable!(), None).unwrap()));
        sp.edit(|s| s.caps = crate::domain::Capabilities { line_in: false, ..s.caps });
        assert!(marked(&select_line_in(&sp, &[], &|_| unreachable!(), None).unwrap_err().to_string()));
        let sp = FakeSpeaker::new();
        sp.fail_next_plays(1);
        assert!(marked(&select_line_in(&sp, &[], &|_| unreachable!(), None).unwrap_err().to_string()), "put back and playing");
        sp.fail_set_media_from(1);
        assert!(marked(&select_line_in(&sp, &[], &|_| unreachable!(), None).unwrap_err().to_string()), "refused");
        // every way the rollback can end
        let say = |setup: &dyn Fn(&FakeSpeaker)| {
            let sp = FakeSpeaker::new();
            sp.fill_queue(3);
            sp.play_from_queue_at(2);
            sp.edit(|s| s.transport = "PLAYING".into());
            sp.fail_next_plays(1);
            setup(&sp);
            select_line_in(&sp, &[], &|_| unreachable!(), None).unwrap_err().to_string()
        };
        for text in [
            say(&|_| {}),
            say(&|sp| sp.edit(|s| s.transport = "STOPPED".into())),
            say(&|sp| sp.fail_buttons(true)),
            say(&|sp| sp.fail_to_track(true)),
            say(&|sp| sp.fail_set_media_from(2)),
        ] {
            assert!(marked(&text), "{text}");
        }
        // a room that follows another, with and without a name for the lead
        let follower = FakeSpeaker::new();
        let lead = crate::domain::Player { address: "192.0.2.9".into(), uuid: "RINCON_L".into(), room: "Shed".into() };
        follower.set_coordinator(&follower.player().uuid.clone(), "RINCON_L");
        assert!(marked(&select_line_in(&follower, &[follower.player().clone(), lead], &|_| unreachable!(), None).unwrap_err().to_string()));
        assert!(marked(&select_line_in(&follower, &[], &|_| unreachable!(), None).unwrap_err().to_string()));
        follower.fail_transport(true);
        assert!(marked(&select_line_in(&FakeSpeaker::new(), &[], &|_| unreachable!(), Some("Nobody")).unwrap_err().to_string()), "no such room");
    });
}

#[test]
fn the_history_says_everything_in_the_language() {
    use crate::app::history::{clear, export_text, find, switch, Recorder};
    use crate::domain::history::Heard;
    use crate::domain::Source;
    in_language("xx", || {
        let store = MemStore::default();
        for on in [true, false, true] {
            assert!(marked(&switch(&store, on).unwrap()));
        }
        let none = find(&store, "", 10).unwrap();
        assert!(marked(&none.nothing("")));
        assert!(marked(&export_text(&store).unwrap_err().to_string()));
        let mut recorder = Recorder::new();
        for (i, shown) in [(1, ("Queue Song", "Band", "Album", Source::Queue)), (2, ("Radio 2", "Miles - So What", "", Source::Radio)), (3, ("Radio 2", "", "", Source::Radio)), (4, ("Just Title", "", "", Source::File)), (5, ("Two", "Band", "", Source::Spotify))] {
            let heard = Heard { source: shown.3, playing: true, title: shown.0.into(), artist: shown.1.into(), album: shown.2.into() };
            recorder.observe(&store, "Den", &heard, i).unwrap();
        }
        let all = find(&store, "", 2).unwrap();
        assert!(marked(&all.nothing("zzz")) && marked(&find(&store, "zzz", 2).unwrap().nothing("zzz")));
        assert!(marked(&all.more().unwrap()));
        for e in &all.entries {
            assert!(e.text(0).contains("xx: "), "{}", e.text(0));
        }
        for e in find(&store, "", 0).unwrap().entries {
            assert!(marked(&e.what()), "{}", e.what());
        }
        assert!(marked(&crate::app::history::exported(2, "a.csv")) && marked(&clear(&store).unwrap()));
    });
}

#[cfg(feature = "measure")]
#[test]
fn a_suggestion_from_a_measurement_says_everything_in_the_language() {
    use crate::app::ports::CurveStore;
    use crate::app::suggest::{run, suggest_saved, tried_text, try_it};
    use crate::domain::measurement::{band_centres, Band, Curve};
    use crate::domain::suggest::Verdict;
    use crate::domain::{Change, Setting};
    let tuned = || {
        let sp = FakeSpeaker::new();
        sp.edit(|s| {
            s.trueplay = crate::domain::Trueplay::On;
            s.sub = 2;
        });
        sp
    };
    let curve = |bass_db: f64, when: u64| {
        let bands = band_centres(48_000)
            .into_iter()
            .map(|hz| {
                let raw = (if hz < 90.0 { bass_db } else { 0.0 }) - 10.0 * (hz / 1000.0).log10();
                Band { hz, on_db: raw, off_db: raw, diff_db: 0.0, null_db: 0.2, ci_db: 0.5, snr_db: 20.0 }
            })
            .collect();
        Curve { bands, offset_db: 0.0, pairs: 4, secs: 10.0, vol: 12, mic: String::new(), mic_sr: 48_000, when, change: Change::trueplay(), dials: crate::domain::measurement::dials_of(&tuned().read().unwrap()), software: String::new(), room: "RINCON_FAKE01400".into(), seat: String::new(), file: None }
    };
    in_language("xx", || {
        let sp = tuned();
        let store = MemStore::default();
        // nothing saved, and a newer file that can't be read
        assert!(marked(&suggest_saved(&store, &sp.read().unwrap(), sp.player(), 5).err().unwrap().to_string()));
        store.save_curve(&curve(6.0, 1)).unwrap();
        store.unreadable.lock().unwrap().push("Skipped trueplay-9.csv: broken.".into());
        assert!(marked(&suggest_saved(&store, &sp.read().unwrap(), sp.player(), 5).err().unwrap().to_string()));
        let elsewhere = MemStore::default();
        elsewhere.save_curve(&crate::domain::measurement::Curve { room: "RINCON_OTHER01400".into(), ..curve(6.0, 1) }).unwrap();
        assert!(marked(&suggest_saved(&elsewhere, &sp.read().unwrap(), sp.player(), 5).err().unwrap().to_string()));
        let store = MemStore::default();
        store.save_curve(&curve(6.0, 1)).unwrap();
        // the suggestion, the way it was tried, and the refusal when the dial moved
        let got = run(&sp, &store, false).unwrap();
        let Verdict::Try(s) = &got.suggested.verdict else { panic!("a suggestion") };
        assert!(marked(&got.suggested.verdict.say()) && marked(&s.confidence()));
        sp.edit(|st| st.sub = 5);
        assert!(marked(&try_it(&sp, &MemStore::default(), s).err().unwrap().to_string()));
        sp.edit(|st| st.sub = 2);
        let said = try_it(&sp, &MemStore::default(), s).unwrap();
        assert!(marked(&tried_text(&said)));
        // every other verdict
        for v in [Verdict::Flat, Verdict::Noisy, Verdict::NoSetting { hz: 800.0, db: 6.0 }, Verdict::NoSetting { hz: 800.0, db: -6.0 }, Verdict::AtLimit { setting: Setting::Sub, value: -15 }, Verdict::Changed(Setting::Sub), Verdict::Old, Verdict::Dip { hz: 90.0, db: -6.0 }, Verdict::Rolloff { hz: 9000.0, db: -6.0 }] {
            assert!(marked(&v.say()), "{v:?}");
        }
    });
}

#[test]
fn a_profile_for_a_while_says_everything_in_the_language() {
    use crate::app::fakes::{FakeClock, FakeWake};
    use crate::app::hold::{run, Env};
    use crate::app::recover::Told;
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;
    in_language("xx", || {
        let (sp, store, clock, stop) = (FakeSpeaker::new(), MemStore::default(), FakeClock::default(), AtomicBool::new(false));
        let env = Env { sp: &sp, store: &store, clock: &clock, stop: &stop, tick: Duration::from_millis(250), switched: None };
        let mut said = Vec::new();
        run(&env, "late", Duration::from_secs(600), &mut FakeWake::advancing(&clock, Duration::from_secs(60)), &mut |t: Told| said.push(t)).unwrap();
        assert_eq!(said.len(), 2);
        for t in &said {
            assert!(marked(t.text()), "not in the language: {}", t.text());
        }
        assert!(marked(&crate::domain::hold::parse("soon").unwrap_err()));
        assert!(marked(&crate::domain::hold::parse("0").unwrap_err()));
        assert!(marked(&crate::domain::hold::parse("13h").unwrap_err()));
    });
}

#[test]
fn what_another_app_shared_says_everything_in_the_language() {
    use crate::app::incoming::{accept, play, read_file, Files, Inbox};
    use crate::app::fakes::{FakeHost, FakeWeb};
    use crate::app::ports::Probe;
    struct Phone(Option<Vec<u8>>);
    impl Files for Phone {
        fn open(&self, _uri: &str) -> Option<crate::app::incoming::Opened> {
            self.0.clone().map(|b| crate::app::incoming::Opened { size: Some(b.len() as u64), reader: Box::new(std::io::Cursor::new(b)) })
        }
    }
    in_language("xx", || {
        for (kind, value) in [("video", "x"), ("text", ""), ("text", "no link here"), ("text", "https://open.spotify.com/track/1"), ("text", "https://s.example/a.html"), ("text", "https://u:p@s.example/a"), ("file", "file:///x")] {
            assert!(marked(&accept(kind, value, "", "").unwrap_err().to_string()), "{kind} {value}");
        }
        assert!(marked(&read_file(&Phone(None), "content://x/1", 10).unwrap_err().to_string()));
        assert!(marked(&read_file(&Phone(Some(vec![0; 11])), "content://x/1", 10).unwrap_err().to_string()));
        {
            struct Broken;
            impl std::io::Read for Broken {
                fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                    Err(std::io::ErrorKind::BrokenPipe.into())
                }
            }
            struct Cut;
            impl Files for Cut {
                fn open(&self, _uri: &str) -> Option<crate::app::incoming::Opened> {
                    Some(crate::app::incoming::Opened { size: Some(4), reader: Box::new(Broken) })
                }
            }
            let file = accept("file", "content://x/1", "a.mp3", "").unwrap();
            let cut = play(&FakeSpeaker::new(), &FakeHost::default(), &FakeWeb::default(), Some(&Cut), &file, &mut || {}).err().expect("a cut read");
            assert!(marked(&cut.to_string()), "{cut}");
        }
        // the name given to a file that came without one
        let Ok(crate::app::incoming::Thing::File { name, .. }) = accept("file", "content://x/1", "", "audio/mpeg") else { panic!("a file") };
        assert!(marked(&name), "{name}");
        let mut inbox = Inbox::default();
        inbox.receive("text", "nothing", "", "");
        assert!(marked(&inbox.take_notice().unwrap()));
        // a code scanned on a phone: a profile that can't be read, and one that came without a name
        inbox.receive("text", "sonostune://import?p=sonostune1:garbage.00000000", "", "");
        assert!(marked(&inbox.take_notice().unwrap()));
        let nameless = crate::domain::share::encode("*", &vec![(crate::domain::Setting::Sub, crate::domain::Value::Level(4))]);
        let Ok(crate::app::incoming::Thing::Profile { name, .. }) = accept("text", &crate::app::share::link(&nameless), "", "") else { panic!("a profile") };
        assert!(marked(&name), "{name}");
        // a profile too long for a code
        assert!(marked(&crate::domain::qr::Code::of(&"x".repeat(3000)).unwrap_err()));
        // a page that only shows itself as one when the server is asked
        let sp = FakeSpeaker::new();
        let web = FakeWeb::default().probing("https://s.example/listen", Probe { content_type: Some("text/html".into()), station: None });
        let page = accept("text", "https://s.example/listen", "", "").unwrap();
        assert!(marked(&play(&sp, &FakeHost::default(), &web, None, &page, &mut || {}).err().expect("a page").to_string()));
    });
}

#[test]
fn a_tag_and_an_app_icon_shortcut_say_everything_in_the_language() {
    use crate::app::fakes::FakeNet;
    use crate::app::ports::Store;
    use crate::app::tag::{apply_shortcut, apply_tag, link, parse, Writing};
    use crate::domain::Player;
    in_language("xx", || {
        let (den, store) = (Player { address: "192.0.2.7".into(), uuid: "RINCON_FAKE7".into(), room: "Den".into() }, MemStore::default());
        let open = |p: Player| -> Box<dyn Speaker> { Box::new(FakeSpeaker::with_player(p)) };
        // a tag that is not ours, a profile that is not there, a room that is not known, a room that does not answer, no room kept
        assert!(marked(&parse("https://example.com").unwrap_err().to_string()));
        store.remember(&den);
        let net = FakeNet::new(vec![den.clone()]);
        assert!(marked(&apply_tag(&store, &net, &open, &link("Den", "nope")).unwrap_err().to_string()));
        assert!(marked(&apply_tag(&store, &net, &open, &link("Garage", "film")).unwrap_err().to_string()));
        assert!(marked(&apply_tag(&store, &FakeNet::new(vec![]), &open, &link("Den", "film")).unwrap_err().to_string()));
        assert!(marked(&apply_shortcut(&MemStore::default(), &net, &open, "film").unwrap_err().to_string()));
        assert!(marked(&crate::app::tag::link_for_tag(&store, &"r".repeat(70), "film").unwrap_err().to_string()));
        // a profile applied through a tag says so in the language
        assert!(marked(&apply_tag(&store, &net, &open, &link("Den", "film")).unwrap()));
        for w in [Writing::Waiting, Writing::Done, Writing::TooSmall, Writing::Locked, Writing::Failed, Writing::Off, Writing::Occupied] {
            assert!(marked(&w.text("Den", "film").unwrap()), "{w:?}");
        }
    });
}

#[test]
fn the_refusals_before_a_change_say_everything_in_the_language() {
    use crate::app::fade::{fade, Opts, Pace};
    use crate::domain::fade::Way;
    use crate::domain::{NowPlaying, Play};
    use std::time::Duration;
    struct Quick;
    impl Pace for Quick {
        fn wait(&self, _: Duration) -> bool {
            true
        }
    }
    in_language("xx", || {
        let go = |sp: &FakeSpeaker, store: &MemStore, only_if_playing: bool| fade(sp, store, &Opts { way: Way::In, length: Duration::from_secs(60), to: Some(20), only_if_playing }, &Quick, &mut |_| {}).unwrap_err().to_string();
        // no note
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        store.fail_note_saves.store(true, std::sync::atomic::Ordering::SeqCst);
        let said = go(&sp, &store, false);
        assert!(marked(&said), "{said}");
        // music that stopped, for a fade that may only run on music
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.set_now(NowPlaying { state: Play::Stopped, ..Default::default() });
        let said = go(&sp, &store, true);
        assert!(marked(&said), "{said}");
        // a clock rule's profile that is on
        let store = MemStore::default();
        store.hold_by_clock(&sp.player().uuid);
        let said = crate::app::recover::held_by_clock(&sp, &store).unwrap();
        assert!(marked(&said), "{said}");
    });

}

#[test]
fn a_session_from_another_app_says_everything_in_the_language() {
    use crate::app::session::{check, CantPutBack};
    use crate::domain::Session;
    in_language("xx", || {
        let sp = FakeSpeaker::with_room("Den");
        sp.plays_session("x-sonos-vli:RINCON_FAKE01400:2,spotify:6f3a9c");
        let e = check(&sp, false).unwrap_err();
        for said in [e.to_string(), e.question()] {
            assert!(marked(&said), "{said}");
        }
        // every kind of session has its own words, all marked
        for session in [Session::SpotifyApp, Session::AirPlay, Session::OtherApp] {
            let said = CantPutBack { room: "Den".into(), session, moving: false }.to_string();
            assert!(marked(&said) && said.contains(&session.word()), "{said}");
        }
        let word = Session::OtherApp.word();
        assert!(marked(&word), "{word}");
        // what the window says
        let said = crate::i18n::msg!("window-measure-session", what = e.what(), room = "Den");
        assert!(marked(&said), "{said}");
    });
}

/// Dutch: a message that counts says "1 dag" and "3 dagen", from the Fluent plural, not from code. One test per use case that counts.
mod dutch {
    use crate::i18n::msg;
    use crate::i18n::tests::in_language;

    /// What a counting message says for 1, and for 2 and more.
    fn one_and_many(make: impl Fn(i64) -> String) -> (String, String) {
        (make(1), make(2))
    }

    #[test]
    fn the_age_of_a_note_in_recover_counts_in_dutch() {
        in_language("nl", || {
            assert_eq!(one_and_many(|n| msg!("recover-age-days", count = n)), ("1 dag".to_string(), "2 dagen".to_string()));
            // hours are "uur" in both forms
            assert_eq!(one_and_many(|n| msg!("recover-age-hours", count = n)), ("1 uur".to_string(), "2 uur".to_string()));
            assert_eq!(one_and_many(|n| msg!("recover-age-minutes", count = n)), ("1 minuut".to_string(), "2 minuten".to_string()));
        });
    }

    #[test]
    fn the_automatic_profiles_count_what_was_not_put_back_in_dutch() {
        in_language("nl", || {
            let (one, many) = one_and_many(|n| msg!("auto-no-read", count = n, names = "sub"));
            assert!(one.contains("sub is niet teruggezet"), "{one}");
            assert!(msg!("auto-no-read", count = 2, names = "sub en bas").contains("sub en bas zijn niet teruggezet"), "{many}");
        });
    }

    #[test]
    fn the_queue_counts_tracks_in_dutch() {
        in_language("nl", || {
            assert_eq!(one_and_many(|n| msg!("track-count", count = n)), ("1 nummer".to_string(), "2 nummers".to_string()));
            let (one, many) = one_and_many(|n| msg!("queue-ask-remove-many", count = n, room = "Keuken"));
            assert_eq!(one, "Dit haalt 1 nummer uit de wachtrij in Keuken:");
            assert_eq!(many, "Dit haalt 2 nummers uit de wachtrij in Keuken:");
            let (one, many) = one_and_many(|n| msg!("queue-ask-empty", count = n, room = "Keuken"));
            assert!(one.contains("(1 nummer)") && many.contains("(2 nummers)"), "{one} / {many}");
        });
    }

    #[test]
    fn the_music_library_counts_songs_and_items_in_dutch() {
        in_language("nl", || {
            let (one, many) = one_and_many(|n| msg!("library-done-added", count = n, title = "Jazz", room = "Keuken"));
            assert!(one.starts_with("1 nummer uit") && many.starts_with("2 nummers uit"), "{one} / {many}");
            let (one, many) = one_and_many(|n| msg!("window-music-left-out", count = n));
            assert_eq!(one, "1 onderdeel is weggelaten: video of foto's.");
            assert_eq!(many, "2 onderdelen zijn weggelaten: video of foto's.");
            let (one, many) = one_and_many(|n| msg!("cli-items-count", count = n));
            assert_eq!((one.as_str(), many.as_str()), ("1 onderdeel", "2 onderdelen"));
        });
    }

    #[test]
    fn the_alarms_count_what_cannot_be_shown_in_dutch() {
        in_language("nl", || {
            let (one, many) = one_and_many(|n| msg!("cli-alarms-unreadable", count = n));
            assert_eq!(one, "1 wekker kon hier niet worden gelezen. Bekijk hem in de Sonos-app.");
            assert_eq!(many, "2 wekkers konden hier niet worden gelezen. Bekijk ze in de Sonos-app.");
        });
    }

    #[test]
    fn the_history_and_the_check_count_in_dutch() {
        in_language("nl", || {
            let (one, many) = one_and_many(|n| msg!("history-cleared", count = n));
            assert!(one.contains("Eén onderdeel is verwijderd") && many.contains("2 onderdelen zijn verwijderd"), "{one} / {many}");
            let (one, many) = one_and_many(|n| msg!("check-count-rooms", count = n));
            assert_eq!((one.as_str(), many.as_str()), ("We zien één kamer.", "We zien 2 kamers."));
            let (one, many) = one_and_many(|n| msg!("suggest-age", days = n));
            assert!(one.starts_with("Deze meting is 1 dag oud") && many.starts_with("Deze meting is 2 dagen oud"), "{one} / {many}");
        });
    }

    #[test]
    fn the_comparison_counts_bands_in_dutch() {
        in_language("nl", || {
            let (one, many) = one_and_many(|n| msg!("compare-too-quiet", count = n, db = 6));
            assert!(one.starts_with("1 band was te zacht") && many.starts_with("2 banden waren te zacht"), "{one} / {many}");
            let (one, many) = one_and_many(|n| msg!("window-chart-summary", real = 1, bands = n, noise = "0.5"));
            assert!(one.starts_with("1 van 1 band is echt veranderd") && many.starts_with("1 van 2 banden zijn echt veranderd"), "{one} / {many}");
        });
    }

    #[test]
    fn the_watch_for_drop_offs_counts_speakers_in_dutch() {
        in_language("nl", || {
            let (one, many) = one_and_many(|n| msg!("dropoff-start", count = n, every = 30, zone = "UTC+01:00"));
            assert!(one.starts_with("Eén speaker wordt in de gaten gehouden"), "{one}");
            assert!(many.starts_with("2 speakers worden in de gaten gehouden"), "{many}");
            let (one, many) = one_and_many(|n| msg!("dropoff-minutes", count = n));
            assert_eq!((one.as_str(), many.as_str()), ("1 minuut", "2 minuten"));
        });
    }

    #[test]
    fn the_command_line_counts_in_dutch() {
        in_language("nl", || {
            let (one, many) = one_and_many(|n| msg!("cli-link-only", count = n, flags = "--queue"));
            assert!(one.starts_with("--queue werkt alleen") && many.starts_with("--queue werken alleen"), "{one} / {many}");
            let (one, many) = one_and_many(|n| msg!("control-profile-applied", count = n, name = "Film"));
            assert_eq!(one, "profiel 'Film' toegepast (1 instelling)");
            assert_eq!(many, "profiel 'Film' toegepast (2 instellingen)");
        });
    }

    #[test]
    fn a_list_of_names_joins_the_dutch_way() {
        in_language("nl", || {
            let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
            assert_eq!(crate::i18n::list_and(&names(&["Keuken", "Studeerkamer"])), "Keuken en Studeerkamer");
            assert_eq!(crate::i18n::list_and(&names(&["Keuken", "Studeerkamer", "Slaapkamer"])), "Keuken, Studeerkamer en Slaapkamer");
            assert_eq!(crate::i18n::list_or(&names(&["a", "b", "c"])), "a, b of c");
        });
    }
}

#[test]
fn what_the_service_could_not_put_back_and_the_speaker_check_say_everything_in_the_language() {
    use crate::app::guard::Guarded;
    use crate::app::ports::{Speaker, Store};
    use crate::domain::left::{Left, Why};
    in_language("xx", || {
        for why in [Why::TooOld, Why::Unusable, Why::Moved] {
            let said = crate::app::service::left_text(&Left::new("RINCON_A", "Den", why, 1, 90_000, "sub was 4"));
            assert!(marked(&said) && said.contains("Den"), "{said}");
        }
        let store = crate::app::fakes::MemStore::default();
        let entry = Left::new("RINCON_A", "Den", Why::Moved, 1, 0, "");
        store.add_left(&entry).unwrap();
        store.fail_clear_left.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(crate::app::service::got_it(&store, &entry).is_some_and(|m| marked(&m)));
        for id in [crate::i18n::msg!("recover-left-busy", room = "Den"), crate::i18n::msg!("recover-left-not-kept", room = "Den")] {
            assert!(marked(&id) && id.contains("Den"), "{id}");
        }
        let report = crate::app::service::left_report(&[Left::new("RINCON_A", "Den", Why::Moved, 1, 0, "")]).unwrap();
        assert!(report.lines().all(marked) && marked(&crate::app::service::left_once()), "{report}");
        // a speaker that is another room now, and one that does not answer, each say so in the language
        let sp = std::sync::Arc::new(FakeSpeaker::new());
        let guarded = Guarded::new(sp.clone(), std::time::Duration::ZERO);
        sp.knows(&sp.player().address, "RINCON_OTHER");
        let e = guarded.play().unwrap_err().to_string();
        assert!(marked(&e), "{e}");
        sp.knows(&sp.player().address, &sp.player().uuid);
        sp.go_silent(true);
        let e = guarded.play().unwrap_err().to_string();
        assert!(marked(&e), "{e}");
        sp.go_silent(false);
        sp.knows(&sp.player().address, "RINCON_OTHER");
        let store = MemStore::default();
        store.save_note(&crate::domain::note::Note { room: sp.player().uuid.clone(), name: "Fake Room".into(), since: crate::app::recover::unix_now(), job: crate::domain::note::Job::Auto { before: vec![], wrote: vec![], group: None, played: None } }).unwrap();
        let crate::app::recover::Recovery::Pending(said) = crate::app::recover::recover_locked(&*sp, &store) else { panic!("pending") };
        assert!(said.contains("xx: "), "{said}");
    });
}

#[test]
fn the_background_service_says_everything_in_the_language() {
    use crate::app::service::{self, Installed, LoginItem, Status};
    use crate::R;
    use std::path::Path;
    struct Item(Installed);
    impl LoginItem for Item {
        fn check(&self, _: &Path) -> R<Installed> {
            Ok(self.0)
        }
        fn install(&self, _: &Path) -> R<()> {
            Ok(())
        }
        fn remove(&self) -> R<()> {
            Ok(())
        }
    }
    in_language("xx", || {
        let store = MemStore::default();
        let exe = Path::new("/a/sonostune");
        for was in [Installed::No, Installed::Yes, Installed::Unloaded, Installed::Stale] {
            let item = Item(was);
            assert!(marked(&service::install(&item, exe).unwrap()), "{was:?}");
            assert!(marked(&service::remove(&item, &store, exe, std::time::Duration::from_millis(10), &mut || vec![]).unwrap()), "{was:?}");
            for running in [false, true] {
                for paused in [None, Some(1), Some(5)] {
                    let said = Status { installed: was, running, paused, room: Some("Den".into()) }.text();
                    assert!(marked(&said), "{said}");
                    assert!(paused.is_none() || said.contains("xx: "), "{said}");
                }
            }
        }
        assert!(marked(&service::window_line(true, None)) && marked(&service::window_line(true, Some("Den"))) && marked(&service::window_line(false, None)));
        assert!(marked(&service::keeps_room_for_window("Den")));
        assert!(marked(&service::install(&Item(Installed::No), Path::new("/Volumes/x/sonostune")).unwrap()));
        assert!(marked(&service::install(&Item(Installed::No), Path::new("/a/b\nc")).unwrap_err().to_string()));
        assert!(marked(&crate::i18n::msg!("service-asking")) && marked(&crate::i18n::msg!("service-remove-killed-clean")));
        assert!(marked(&service::pause(&store, 1, 0).unwrap()) && marked(&service::pause(&store, 5, 0).unwrap()));
        assert!(marked(&service::pause(&store, 0, 0).unwrap_err().to_string()));
        assert!(marked(&service::resume(&store, 0).unwrap()) && marked(&service::resume(&store, 0).unwrap()));
        assert!(marked(&service::keeps_room("Den")));
        let _lock = service::take_lock(&store).unwrap().unwrap();
    });
}

#[test]
fn the_tuning_watch_says_everything_in_the_language() {
    use crate::app::fakes::{FakeEvents, FakeTuning};
    use crate::app::ports::Refused;
    use crate::app::tuning_watch::{watch, Happened, How, Plan, Unit};
    use crate::domain::tuning::Role;
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;
    in_language("xx", || {
        let me = |r: Role| r.name();
        for r in [Role::Main, Role::Sub, Role::LeftRear, Role::RightRear, Role::Left, Role::Right, Role::Other(2)] {
            assert!(marked(&me(r)), "{}", me(r));
        }
        let speaker = me(Role::Sub);
        let names = vec!["A".to_string(), "B".to_string()];
        let all = [
            Happened::Listening { speaker: speaker.clone(), again: false },
            Happened::Listening { speaker: speaker.clone(), again: true },
            Happened::CantListen { speaker: speaker.clone(), why: "no".into() },
            Happened::Lost { speaker: speaker.clone(), why: "gone".into() },
            Happened::Ready { limit: None },
            Happened::Ready { limit: Some(Duration::from_secs(90)) },
            Happened::Silent { speaker: speaker.clone() },
            Happened::Value { speaker: speaker.clone(), name: "RoomCalibrationID".into(), length: 3, how: How::New },
            Happened::Value { speaker: speaker.clone(), name: "RoomCalibrationID".into(), length: 1, how: How::Changed },
            Happened::Value { speaker: speaker.clone(), name: "RoomCalibrationID".into(), length: 2, how: How::Again },
            Happened::Status { speaker: speaker.clone(), names: names.clone() },
            Happened::NewNames { speaker: speaker.clone(), names: names.clone() },
            Happened::Unreadable { speaker: speaker.clone(), names },
            Happened::StatusFailed { speaker: speaker.clone(), why: "no".into() },
            Happened::Refused { speaker: speaker.clone(), what: Refused::TooBig(5_000_000) },
            Happened::Refused { speaker: speaker.clone(), what: Refused::NotText },
            Happened::Missed { speaker: speaker.clone(), count: 1 },
            Happened::Missed { speaker, count: 3 },
        ];
        for h in &all {
            let text = h.text();
            assert!(marked(&text), "not in the language: {text}");
        }
        // what a run says when it ends in an error
        let (bar, sub) = (FakeEvents::new(Duration::from_secs(600)), FakeEvents::new(Duration::from_secs(600)));
        let (bar_says, sub_says) = (FakeTuning::new(), FakeTuning::new());
        let units = [Unit { role: Role::Main, events: &bar, speaker: &bar_says }, Unit { role: Role::Sub, events: &sub, speaker: &sub_says }];
        let plan = Plan { tick: Duration::from_millis(10), subscribe_wait: Duration::from_secs(1), first_notice: Duration::from_millis(100), status_every: Duration::from_secs(60), retry_every: Duration::from_millis(30), refused_every: Duration::from_millis(300), status_fast: Duration::from_millis(100), limit: Some(Duration::from_secs(3)), clock: crate::app::tuning_watch::system_unix };
        let run = || watch(&units, &MemStore::default(), 1, "Den", plan, &AtomicBool::new(false), &mut |_, _| {}).err().unwrap().to_string();
        let silent = run();
        assert!(marked(&silent), "{silent}");
        bar.refuse_subscribes(1000);
        sub.refuse_subscribes(1000);
        let nobody = run();
        assert!(marked(&nobody) && nobody.matches("xx: ").count() >= 3, "{nobody}");
    });
}

#[test]
fn the_phones_voice_says_everything_in_the_language() {
    use crate::adapters::voice::PhoneSpeech;
    use crate::app::phone_voice::fake::FakePhoneVoice;
    use crate::app::phone_voice::Progress;
    use crate::app::ports::Voice;
    in_language("xx", || {
        let dir = std::env::temp_dir();
        let said = |phone: &FakePhoneVoice, stop: bool| PhoneSpeech { phone, language: "nl".into(), longest: std::time::Duration::from_secs(2) }.speak("hi", &dir, &std::sync::atomic::AtomicBool::new(stop)).unwrap_err().to_string();
        assert!(marked(&said(&FakePhoneVoice { engine: false, ..FakePhoneVoice::new(&[Progress::Ready]) }, false)));
        assert!(marked(&said(&FakePhoneVoice::new(&[Progress::NoVoiceData]), false)));
        assert!(marked(&said(&FakePhoneVoice::new(&[Progress::Failed]), false)));
        assert!(marked(&said(&FakePhoneVoice::new(&[Progress::Working]), true)));
        assert!(marked(&crate::i18n::msg!("window-phone-say-no-voice", device = "phone")));
    });
}

#[test]
fn the_media_keys_say_everything_in_the_language() {
    use crate::app::fakes::MemStore;
    use crate::i18n::msg;
    use crate::app::media_keys::{display, keys_off, keys_on, keys_status, Shown};
    use crate::app::tray::{menu_with, Entry, KeysLine, View};
    in_language("xx", || {
        let store = MemStore::default();
        assert!(marked(&keys_status(&store, false)));
        assert!(marked(&keys_on(&store).unwrap()));
        assert!(marked(&keys_on(&store).unwrap()), "on already");
        assert!(marked(&keys_status(&store, true)));
        assert!(marked(&keys_status(&store, false)));
        assert!(marked(&keys_off(&store).unwrap()));
        assert!(marked(&keys_off(&store).unwrap()), "off already");
        let m = menu_with(&View::Looking, None, &KeysLine { on: true, refused: Some("why".into()) }, &Default::default());
        let mut seen = 0;
        for e in &m {
            if let Entry::Check { text, .. } = e {
                assert!(marked(text), "{text}");
                seen += 1;
            }
        }
        assert_eq!(seen, 1);
        // the reason is a long message, so it goes over several lines of the menu: the first one carries the mark
        let said: Vec<&str> = m.iter().filter_map(|e| match e { Entry::Item { text, action: None } => Some(text.as_str()), _ => None }).collect();
        assert!(marked(said[0]) && said.join(" ").contains("why"), "{said:?}");
        let d = display(&View::Looking);
        assert!(marked(&d.title) && d.shown == Shown::Stopped);
        for said in [msg!("media-keys-room", room = "x"), msg!("media-keys-album-room", album = "a", room = "x"), msg!("window-more-keys"), msg!("window-more-keys-about"), msg!("media-keys-no-reason")] {
            assert!(marked(&said), "{said}");
        }
    });
}

#[test]
fn the_small_remote_menu_says_everything_in_the_language() {
    use crate::app::tray::{menu, Entry, Facts, Playing, View};
    use crate::domain::Player;
    in_language("xx", || {
        let room = |name: &str, uuid: &str| Player { address: "192.0.2.49".into(), uuid: uuid.into(), room: name.into() };
        let facts = Facts {
            room: room("Living room", "A"),
            playing: Playing::Track { title: "Song".into(), artist: "Band".into(), paused: true },
            can_pause: true,
            can_next: true,
            can_previous: true,
            album: "Record".into(),
            is_playing: false,
            volume: Some(30),
            volume_fixed: false,
            key_limit: None,
            profiles: vec!["film".into()],
            rooms: vec![room("Living room", "A"), room("Kitchen", "B")],
        };
        let views = [View::Looking, View::Pick(vec![room("A", "a")]), View::Out { room: None, rooms: vec![] }, View::Out { room: Some(room("Living room", "A")), rooms: vec![] }, View::Ready(facts)];
        for view in views {
            // every line that is not a name the person gave (a room, a profile) comes from the language file
            let mut seen = 0;
            for e in menu(&view, Some(&crate::app::tray::Note::Failed("it broke".into()))) {
                if let Entry::Item { text, action: None } | Entry::Sub { text, .. } = &e {
                    if !["Living room", "A"].contains(&text.as_str()) {
                        assert!(marked(text), "not in the language: {text}");
                        seen += 1;
                    }
                }
            }
            assert!(seen > 0);
        }
        let open = menu(&View::Looking, Some(&crate::app::tray::Note::WindowOpen));
        assert!(matches!(&open[0], Entry::Item { text, .. } if marked(text)), "{open:?}");
    });
}

#[test]
fn scenes_say_everything_in_the_language() {
    use crate::app::ports::{QueueSpeaker, Store};
    use crate::app::scene::{self, Keep};
    use crate::domain::scene::{Scene, SceneRoom};
    use crate::domain::Player;
    use std::sync::Arc;
    in_language("xx", || {
        let (k, l) = (Player { address: "192.0.2.1".into(), uuid: "RINCON_K".into(), room: "Kitchen".into() }, Player { address: "192.0.2.2".into(), uuid: "RINCON_L".into(), room: "Living Room".into() });
        let sp = Arc::new(FakeSpeaker::with_player(k.clone()));
        let living = Arc::new(FakeSpeaker::with_player(l.clone()));
        living.plays_session("x-rincon-queue:RINCON_L#0");
        sp.set_layout_rooms(vec![k.clone(), l.clone()]);
        let open = |p: Player| -> Box<dyn QueueSpeaker> { if p.uuid == "RINCON_L" { Box::new(living.clone()) } else { Box::new(sp.clone()) } };
        let store = MemStore::default();
        // nothing saved, a name that is not allowed
        assert!(marked(&scene::get(&store, "Dinner").unwrap_err().to_string()));
        assert!(marked(&scene::save(&sp, &open, &store, " ", &Keep::default()).unwrap_err().to_string()));
        let said = scene::save(&sp, &open, &store, "Dinner", &Keep::default()).unwrap();
        assert!(marked(&said), "{said}");
        let again = scene::save(&sp, &open, &store, "Dinner", &Keep::default()).unwrap();
        assert!(marked(&again), "{again}");
        let rooms = vec![SceneRoom { uuid: "RINCON_K".into(), room: "Kitchen".into(), volume: Some(20) }, SceneRoom { uuid: "RINCON_L".into(), room: "Living Room".into(), volume: Some(25) }];
        store.save_scenes(&[Scene { name: "Dinner".into(), rooms, profile: Some("Music".into()), favourite: None }]).unwrap();
        assert!(scene::show(&store, "Dinner").unwrap().lines().all(marked));
        // the plan and the report
        let plan = scene::plan(&sp, &open, &store, "Dinner", false).unwrap();
        assert!(plan.text().lines().filter(|l| !l.trim().is_empty()).all(|l| marked(l.trim_start())), "{}", plan.text());
        let report = scene::run_named(&sp, &open, &store, "Dinner", false, false).unwrap();
        assert!(report.ok(), "{}", report.text());
        assert!(report.text().lines().filter(|l| !l.trim().is_empty()).all(|l| marked(l.trim_start())), "{}", report.text());
        // a failed run, and undo
        let undone = scene::undo(&sp, &open, &store).unwrap();
        assert!(undone.lines().filter(|l| !l.trim().is_empty()).all(|l| marked(l.trim_start())), "{undone}");
        assert!(marked(&scene::undo(&sp, &open, &store).unwrap_err().to_string()));
        sp.fail_volume_of("RINCON_L");
        let failed = scene::run_named(&sp, &open, &store, "Dinner", false, false).unwrap();
        assert!(failed.text().lines().filter(|l| !l.trim().is_empty()).all(|l| marked(l.trim_start())), "{}", failed.text());
        assert!(marked(&scene::finish(&failed).unwrap_err().to_string()));
        sp.set_layout_rooms(vec![k.clone()]);
        assert!(marked(&scene::plan(&sp, &open, &store, "Dinner", false).err().unwrap().to_string()));
        assert!(marked(&scene::remove(&store, "Dinner").unwrap()));
    });
}

#[test]
fn the_small_remote_sign_in_item_says_everything_in_the_language() {
    use crate::app::service::{Installed, LoginItem};
    use crate::app::tray_login::{self, Voice};
    use crate::R;
    use std::path::Path;
    struct Item(Installed);
    impl LoginItem for Item {
        fn check(&self, _: &Path) -> R<Installed> {
            Ok(self.0)
        }
        fn install(&self, _: &Path) -> R<()> {
            Ok(())
        }
        fn remove(&self) -> R<()> {
            Ok(())
        }
    }
    in_language("xx", || {
        let exe = Path::new("/a/sonostune");
        for was in [Installed::No, Installed::Yes, Installed::Unloaded, Installed::Stale] {
            let item = Item(was);
            assert!(marked(&tray_login::login_on(&item, exe, Voice::Terminal).unwrap()), "{was:?}");
            assert!(marked(&tray_login::login_off(&item, exe, Voice::Terminal).unwrap()), "{was:?}");
            assert!(marked(&tray_login::login_status(&item, exe).unwrap()), "{was:?}");
            assert!(marked(&tray_login::login_on(&item, exe, Voice::Window).unwrap()), "{was:?}");
            assert!(marked(&tray_login::login_off(&item, exe, Voice::Window).unwrap()), "{was:?}");
        }
        assert!(marked(&tray_login::login_on(&Item(Installed::No), Path::new("/Volumes/x/sonostune"), Voice::Window).unwrap()));
        let unsteady = tray_login::login_on(&Item(Installed::No), Path::new("/Volumes/x/sonostune"), Voice::Terminal).unwrap();
        assert!(marked(&unsteady) && unsteady.matches("xx: ").count() == 2, "{unsteady}");
        assert!(marked(&tray_login::login_on(&Item(Installed::No), Path::new("/a/b\nc"), Voice::Terminal).unwrap_err().to_string()));
        use crate::i18n::msg;
        for said in [msg!("window-more-login"), msg!("window-more-login-moved"), msg!("window-more-login-idle"), msg!("window-more-login-repair"), msg!("window-more-remote-started-windows"), msg!("window-more-login-unknown", why = "x", command = "y"), msg!("tray-level-current", level = 5)] {
            assert!(marked(&said), "{said}");
        }
    });
}
