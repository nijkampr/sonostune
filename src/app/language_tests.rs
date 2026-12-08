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
fn alarms_say_what_they_did_in_the_language() {
    use crate::app::alarms::*;
    use crate::domain::alarm::{Recurrence, TimeOfDay};
    in_language("xx", || {
        let sp = FakeSpeaker::new();
        let said = add(&sp, sp.player(), TimeOfDay { hour: 7, minute: 30 }, &Recurrence::Once, 20).unwrap();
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
        assert!(marked(&preflight(&st, "Den", false, false).unwrap_err().why));
        assert!(marked(&stopped_text()));
        assert!(wobble_lines().iter().all(|l| marked(l)));
        assert!(marked(&Which::TrueplayOn.describe()));
        assert!(marked(&crate::app::grouping::tv_gone("Den")));
    });
}
