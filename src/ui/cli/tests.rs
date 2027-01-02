use super::*;
use crate::domain::{Capabilities, Value};

#[test]
fn get_prints_the_fixed_key_in_every_language() {
    use crate::app::fakes::FakeSpeaker;
    use crate::app::ports::Speaker;
    let st = FakeSpeaker::new().read().unwrap();
    let en = get_line(&st, Setting::Volume);
    assert!(en.starts_with("vol is "), "{en}");
    let xx = crate::i18n::tests::in_language("xx", || get_line(&st, Setting::Volume));
    assert!(xx.contains("vol is "), "the key is not translated: {xx}");
}

#[test]
fn get_says_speech_off_without_the_level_the_speaker_keeps() {
    use crate::app::fakes::FakeSpeaker;
    use crate::app::ports::Speaker;
    let sp = FakeSpeaker::new();
    sp.edit(|s| s.speech = crate::domain::Speech::OffAt(4));
    let line = get_line(&sp.read().unwrap(), Setting::Speech);
    assert_eq!(line, "speech is off", "scripts read this line");
}

#[test]
fn status_says_speech_off_without_the_level_the_speaker_keeps() {
    use crate::app::fakes::FakeSpeaker;
    use crate::app::ports::Speaker;
    let sp = FakeSpeaker::new();
    sp.edit(|s| s.speech = crate::domain::Speech::OffAt(4));
    let st = sp.read().unwrap();
    let lines = super::status_view::status_lines(&st);
    assert!(lines.iter().all(|(_, v)| !v.contains("off:")), "{lines:?}");
    assert!(lines.iter().any(|(_, v)| v == "off"), "{lines:?}");
}

#[cfg(feature = "measure")]
#[test]
fn the_sub_helper_has_its_own_command_with_a_range_and_a_step() {
    let parse = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied())).map(|c| c.command);
    let Ok(Some(Cmd::Measure(MeasureCmd::SubHelper { secs, pairs, range, step, apply, yes, .. }))) = parse(&["sub-helper"]) else { panic!("should parse") };
    assert_eq!((range, step, apply, yes), (4, 2, false, false), "nothing is set unless asked");
    // the window's helper measures the same way, from the same numbers
    use crate::app::subfit::{DEFAULT_PAIRS, DEFAULT_RANGE, DEFAULT_SECS, DEFAULT_STEP};
    assert_eq!((secs, pairs, range, step), (DEFAULT_SECS, DEFAULT_PAIRS, DEFAULT_RANGE, DEFAULT_STEP));
    let Ok(Some(Cmd::Measure(MeasureCmd::SubHelper { range, step, apply, .. }))) = parse(&["sub-helper", "--range", "6", "--step", "3", "--apply"]) else { panic!("should parse") };
    assert_eq!((range, step, apply), (6, 3, true));
    assert!(parse(&["sub-helper", "--range", "x"]).is_err());
}

#[cfg(feature = "measure")]
#[test]
fn measure_takes_a_setting_and_two_values_for_a_level() {
    let parse = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied())).map(|c| c.command);
    let Ok(Some(Cmd::Measure(MeasureCmd::Measure { setting, values, .. }))) = parse(&["measure", "--setting", "sub", "--values", "0,4"]) else { panic!("should parse") };
    assert_eq!((setting.as_deref(), values.as_deref()), (Some("sub"), Some("0,4")));
    let Ok(Some(Cmd::Measure(MeasureCmd::Measure { setting, values, .. }))) = parse(&["measure"]) else { panic!("should parse") };
    assert_eq!((setting, values), (None, None), "Trueplay as before");
    let Ok(Some(Cmd::Measure(MeasureCmd::Measure { values, .. }))) = parse(&["measure", "--setting", "bass", "--values", "-3,3"]) else { panic!("a negative first value should parse") };
    assert_eq!(values.as_deref(), Some("-3,3"));
    assert!(parse(&["measure", "--values", "0,4"]).is_err(), "values without a setting is a mistake");
}

#[cfg(feature = "measure")]
#[test]
fn noise_needs_a_person_at_the_keyboard_or_yes() {
    assert!(ask_first(false, true).is_ok(), "at a keyboard, Enter is the question");
    assert!(ask_first(true, false).is_ok(), "--yes says it up front");
    let e = ask_first(false, false).unwrap_err().to_string();
    assert!(e.contains("--yes") && e.contains("try again"), "{e}");
}

#[test]
fn blind_takes_a_setting_two_levels_and_a_number_of_rounds() {
    let parse = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied())).map(|c| c.command);
    let Ok(Some(Cmd::Profile(ProfileCmd::Blind { setting, values, rounds, keep }))) = parse(&["blind", "loudness"]) else { panic!("should parse") };
    assert_eq!((setting.as_str(), values.len(), rounds, keep), ("loudness", 0, 5, false));
    let Ok(Some(Cmd::Profile(ProfileCmd::Blind { values, rounds, keep, .. }))) = parse(&["blind", "bass", "-2", "3", "--rounds", "7", "--keep"]) else { panic!("negative values should parse") };
    assert_eq!((values, rounds, keep), (vec!["-2".to_string(), "3".to_string()], 7, true));
    assert!(parse(&["blind"]).is_err(), "a setting is needed");
    assert!(parse(&["blind", "sub", "1", "2", "3"]).is_err(), "two values at most");
}

/// Every command is on one side: answered in JSON, or refused by name. json_answer names the refused ones
/// too, so a new command doesn't compile until it is put on a side; this keeps the two lists agreeing.
#[test]
fn every_command_is_answered_in_json_or_refused_by_name() {
    let answered: &[&[&str]] = &[
        &["rooms"], &["check"], &["version"], &["version", "--check"], &["use", "Kitchen"], &["pin", "Kitchen"], &["unpin", "Kitchen"], &["status"], &["volume"], &["volume", "20"], &["bass", "1"], &["treble", "1"], &["sub", "1"], &["surround", "1"],
        &["height", "1"], &["loudness", "on"], &["night", "on"], &["speech", "low"], &["light", "on"], &["lock", "on"], &["trueplay", "on"], &["tv-volume", "20"],
        &["tv"], &["line-in"], &["line-in", "--from", "Shed"], &["events"], &["film"], &["music"], &["late"], &["party"], &["profile", "film"], &["save", "mine"], &["profiles"], &["remove", "mine", "--yes"], &["export", "mine"], &["import", "sonostune1:x"], &["undo"], &["blind", "loudness"], &["blind", "sub", "0", "4", "--rounds", "3"], &["blind", "bass", "-2", "3", "--keep"], &["backup"], &["backup", "a.txt"], &["restore", "a.txt", "--yes"], &["now"], &["pause"], &["pause", "--all"], &["resume", "--all"],
        &["ceiling"], &["ceiling", "40"], &["ceiling", "off"], &["fade", "out", "10m"], &["fade", "in", "10m", "--to", "25"], &["resume"], &["next"], &["previous"], &["seek", "5"], &["shuffle"], &["shuffle", "on"], &["repeat", "one"], &["repeat"], &["crossfade", "off"], &["group", "Kitchen"], &["group", "--here", "Kitchen", "Bath"], &["group", "--here", "Kitchen", "--anyway"], &["group", "--all"], &["ungroup"], &["ungroup", "--all"], &["sleep"], &["sleep", "30m"], &["sleep", "30m", "--fade", "5m"], &["queue"], &["queue", "list"],
        &["scene"], &["scene", "list"], &["scene", "ls"], &["scene", "show", "Dinner"], &["scene", "save", "Dinner"], &["scene", "save", "Dinner", "--sound", "--favourite", "Jazz"], &["scene", "save", "Dinner", "--profile", "Music"], &["scene", "run", "Dinner"], &["scene", "run", "Dinner", "--dry-run", "--anyway", "--yes"], &["scene", "remove", "Dinner", "--yes"],
        &["auto", "on"], &["auto", "off"], &["auto", "list"], &["auto", "add", "tv", "Late"], &["auto", "remove", "1"], &["alarm"], &["alarm", "list"], &["alarm", "add", "07:30"],
        &["play", "--favourite", "2"], &["play", "--favourite", "2", "--yes"], &["play", "--favourite", "2", "--add"], &["play", "--favourite", "2", "--next"], &["play", "--playlist", "Friday"], &["play", "--playlist", "Friday", "--yes"], &["play", "--playlist", "Friday", "--add"], &["play", "--playlist", "Friday", "--next"],
        &["play", "http://radio.example/live"], &["play", "https://radio.example/live", "--yes"], &["play", "a.mp3", "--next"],
        &["queue", "play", "2"], &["queue", "remove", "1"], &["queue", "remove", "1", "--yes"], &["queue", "move", "1", "to", "2"], &["queue", "move", "1", "2", "--yes"], &["queue", "clear"], &["queue", "clear", "--yes"], &["queue", "save", "mine"], &["queue", "save", "mine", "--yes"],
        &["library", "nas", "Music/1", "--play"], &["library", "nas", "Music/1", "--add", "--yes"],
        &["tuning", "list"], &["tuning", "send", "t.txt", "--yes"], &["tuning", "send", "--number", "2", "--yes"], &["tuning", "remove", "--yes"], &["alarm", "on", "1"], &["alarm", "off", "1"], &["alarm", "remove", "1"], &["favourites"], &["playlists"], &["playlists", "Friday"], &["playlists", "Friday", "--delete"], &["playlists", "Friday", "--delete", "--yes"], &["library"], &["library", "nas"], &["library", "nas", "Music/1"], &["library", "nas", "--id", "5"], &["say", "hi"], &["say", "hi", "--all"], &["announce", "doorbell.mp3"], &["announce", "doorbell.mp3", "--all", "--volume", "40"],
        #[cfg(feature = "measure")]
        &["compare"],
        #[cfg(feature = "measure")]
        &["suggest"],
        #[cfg(feature = "measure")]
        &["suggest", "--try"],
        #[cfg(feature = "measure")]
        &["seats"],
        #[cfg(feature = "measure")]
        &["seats", "--room-only"],
    ];
    let refused: &[(&[&str], &str)] = &[
        (&["paths"], "paths"), (&["restore"], "restore"), (&["restore", "a.txt"], "restore"), (&["recover"], "recover"), (&["watch"], "watch"), (&["check", "--watch"], "check --watch"), (&["play", "a.mp3"], "play"), (&["play", "Music/"], "play"), (&["play", "a.m3u"], "play"), (&["play", "a.mp3", "--queue"], "play"), (&["play", "a.mp3", "--add"], "play"), (&["play", "a.mp3", "--yes"], "play"), (&["serve", "a.mp3"], "serve"),
        (&["tuning", "save"], "tuning"), (&["tuning", "send", "t.txt"], "tuning send"), (&["tuning", "send", "--number", "1"], "tuning send"), (&["tuning", "remove"], "tuning remove"), (&["tuning", "watch"], "tuning"), (&["tuning", "watch", "--for", "30m"], "tuning"), (&["tuning", "show", "f"], "tuning"), (&["auto"], "auto"), (&["late", "--for", "2h"], "--for"), (&["profile", "film", "--for", "30m"], "--for"), (&["party", "--for", "1h"], "--for"), (&["window"], "window"), (&["service"], "service"), (&["service", "install"], "service"), (&["alarm", "soft"], "alarm soft"), (&["ceiling", "watch"], "ceiling watch"),
        #[cfg(feature = "tray")]
        (&["tray"], "tray"),
        #[cfg(feature = "measure")]
        (&["measure"], "measure"),
        #[cfg(feature = "spectrum")]
        (&["spectrum", "a.mp3"], "spectrum"),
    ];
    let parse = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied())).unwrap_or_else(|e| panic!("{args:?}: {e}")).command.unwrap();
    for args in answered {
        assert_eq!(not_for_json(&parse(args)), None, "{args:?} should have a JSON answer");
    }
    // a question is all that stands in the way: with --yes the same command has an answer
    for args in [&["restore", "a.txt"][..], &["tuning", "send", "t.txt"], &["tuning", "remove"]] {
        let with_yes: Vec<&str> = args.iter().copied().chain(["--yes"]).collect();
        assert!(needs_only_yes(&parse(args)) && !needs_only_yes(&parse(&with_yes)), "{args:?}");
        assert_eq!(not_for_json(&parse(&with_yes)), None, "{args:?}");
    }
    assert!(!needs_only_yes(&parse(&["tuning", "save"])));
    for (args, name) in refused {
        assert_eq!(not_for_json(&parse(args)), Some(*name), "{args:?} should be refused");
        assert!(json::REFUSED.contains(name), "{name} is refused but not in json::REFUSED, so the list in docs/scripts.md would miss it");
    }
}

#[test]
fn events_say_each_change_in_the_language() {
    use crate::domain::{AudioFormat, Play, Source};
    crate::i18n::tests::in_language("xx", || {
        let all = [
            Change::Volume(3), Change::Muted(true), Change::Muted(false), Change::State(Play::Paused), Change::State(Play::Busy),
            Change::Track { title: "T".into(), artist: "A".into(), album: "".into() }, Change::Track { title: "".into(), artist: "".into(), album: "".into() },
            Change::Source(Source::Radio), Change::Group(vec!["Den".into(), "Hall".into()]), Change::Group(vec![]), Change::Format(AudioFormat(59)), Change::Reachable(false), Change::Reachable(true),
        ];
        for c in &all {
            let said = change_text(c);
            assert!(said.starts_with("xx: "), "{c:?}: {said}");
        }
        assert_eq!(change_text(&all[5]), "xx: track: T - A");
        assert!(change_text(&all[8]).ends_with("Den, Hall"));
    });
    assert_eq!(change_text(&Change::Muted(true)), "muted");
}

/// The list the refusal and docs/scripts.md both come from: every name in it is one the command line can give,
/// and docs/scripts.md says each one.
#[test]
fn the_refused_commands_are_one_list_and_the_readme_names_each() {
    let readme = include_str!("../../../docs/scripts.md");
    for name in json::REFUSED {
        assert!(readme.contains(&format!("`{name}`")), "docs/scripts.md doesn't list `{name}` among the commands --json refuses");
    }
    // and nothing else is claimed: a command docs/scripts.md calls refused is in the list
    let line = readme.lines().find(|l| l.starts_with("`--json` works with the commands that answer once.")).expect("the docs/scripts.md refusal paragraph");
    let refused = line.split("It refuses ").nth(1).and_then(|r| r.split(", because").next()).expect("the sentence that lists them");
    for word in refused.split('`').skip(1).step_by(2) {
        assert!(json::REFUSED.contains(&word), "docs/scripts.md refuses `{word}` but json::REFUSED doesn't");
    }
}

#[test]
fn a_question_with_no_one_to_answer_is_an_error_not_a_no() {
    let e = ask_from("Replace the queue?", false, &mut "y\n".as_bytes()).unwrap_err();
    assert_eq!(code_of(&*e), Code::NeedsYes, "even a piped yes is not an answer");
    assert!(e.to_string().contains("--yes") && e.to_string().contains("-y"), "{e}");
    assert!(ask_from("Replace the queue?", true, &mut "yes\n".as_bytes()).unwrap());
    assert!(!ask_from("Replace the queue?", true, &mut "n\n".as_bytes()).unwrap());
    assert!(!ask_from("Replace the queue?", true, &mut "".as_bytes()).unwrap(), "a closed input at a terminal is a no");
}

#[test]
fn a_speaker_with_upnp_off_gets_its_own_message_and_never_the_no_speaker_one() {
    use crate::app::fakes::{FakeNet, FakeSpeaker};
    use crate::app::ports::{Network, Speaker, Store};
    let p = crate::domain::Player::new("192.0.2.49", "RINCON_FAKE", "Living Room");
    let net = FakeNet::with_upnp_off(vec![p.clone()]);
    let store = crate::app::fakes::MemStore::default();
    // searching: found, and it won't take control calls
    let e = connect(&net, &store, None).unwrap_err();
    assert_eq!(code_of(&*e), Code::UpnpOff);
    let said = failure_lines(&*e);
    assert!(said.contains("UPnP") && said.contains("Sonos app") && said.contains("Sonos advises"), "{said}");
    assert!(!said.contains("To use an address") && !said.contains("could not find"), "{said}");
    // by address, and by name
    for wanted in ["192.0.2.49", "Living Room"] {
        let e = connect(&net, &store, Some(wanted)).unwrap_err();
        assert_eq!(code_of(&*e), Code::UpnpOff, "{wanted}: {e}");
    }
    let e = net.find().unwrap_err();
    assert_eq!(failure_lines(&*e), format!("sonostune: {}", crate::app::upnp_off::text()));
    // a control call on a speaker that was already picked
    let sp = FakeSpeaker::with_player(p);
    sp.upnp_off(true);
    let e = sp.read().unwrap_err();
    assert_eq!(code_of(&*e), Code::UpnpOff);
    assert!(store.remembered().is_none(), "nothing is remembered about a speaker we can't use");
    // and the plain "none found" still has its tip
    assert!(failure_lines(&*not_found()).contains("To use an address"));
}

#[test]
fn nothing_found_points_to_the_check_and_a_speaker_with_upnp_off_does_not() {
    use crate::app::fakes::FakeNet;
    let store = crate::app::fakes::MemStore::default();
    let searched = connect(&FakeNet::new(vec![]), &store, None).unwrap_err();
    let typed = connect(&FakeNet::new(vec![]), &store, Some("192.0.2.99")).unwrap_err();
    for e in [searched, typed] {
        let said = failure_lines(&*e);
        assert!(said.contains("Run sonostune check to see what we tried"), "{said}");
        assert!(!said.contains(['\u{2014}', '\u{2013}']));
    }
    let p = crate::domain::Player::new("192.0.2.49", "RINCON_FAKE", "Living Room");
    let off = connect(&FakeNet::with_upnp_off(vec![p]), &store, None).unwrap_err();
    assert!(!failure_lines(&*off).contains("sonostune check"), "found, so not a search that found nothing");
}

#[test]
fn the_address_tip_is_for_a_search_that_found_nothing_only() {
    use crate::app::fakes::FakeNet;
    let net = FakeNet::new(vec![]);
    let store = crate::app::fakes::MemStore::default();
    let searched = connect(&net, &store, None).unwrap_err();
    assert_eq!(code_of(&*searched), Code::NoSpeaker);
    assert!(failure_lines(&*searched).contains("To use an address"), "searched and found nothing");
    let typed = connect(&net, &store, Some("192.0.2.99")).unwrap_err();
    assert_eq!(code_of(&*typed), Code::NoSpeaker, "the code for a script is the same");
    let said = failure_lines(&*typed);
    assert!(!said.contains("To use an address") && said.contains("192.0.2.99"), "a typed address nobody answered at: {said}");
}

#[test]
fn y_is_short_for_yes_wherever_yes_exists() {
    let parse = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied())).unwrap_or_else(|e| panic!("{args:?}: {e}"));
    assert!(matches!(parse(&["play", "a", "--queue", "-y"]).command, Some(Cmd::More(MoreCmd::Play { yes: true, .. }))));
    assert!(matches!(parse(&["play", "--favourite", "1", "-y"]).command, Some(Cmd::More(MoreCmd::Play { yes: true, .. }))));
    assert!(matches!(parse(&["queue", "clear", "-y"]).command, Some(Cmd::More(MoreCmd::Queue { action: Some(QueueCmd::Clear { yes: true }) }))));
    assert!(matches!(parse(&["queue", "remove", "1", "-y"]).command, Some(Cmd::More(MoreCmd::Queue { action: Some(QueueCmd::Remove { yes: true, .. }) }))));
    assert!(matches!(parse(&["queue", "move", "1", "to", "2", "-y"]).command, Some(Cmd::More(MoreCmd::Queue { action: Some(QueueCmd::Move { yes: true, .. }) }))));
    assert!(matches!(parse(&["queue", "save", "x", "-y"]).command, Some(Cmd::More(MoreCmd::Queue { action: Some(QueueCmd::Save { yes: true, .. }) }))));
    assert!(matches!(parse(&["library", "nas", "a", "--play", "-y"]).command, Some(Cmd::More(MoreCmd::Library { yes: true, .. }))));
}

#[test]
fn rooms_with_one_name_are_offered_by_address() {
    let a = Player { address: "192.0.2.5".into(), uuid: "A".into(), room: "Kitchen".into() };
    let b = Player { address: "192.0.2.6".into(), uuid: "B".into(), room: "kitchen".into() };
    let den = Player { address: "192.0.2.7".into(), uuid: "C".into(), room: "Den".into() };
    let said = pick_message(&[a, b, den]);
    assert!(said.contains("sonostune use 192.0.2.5") && said.contains("sonostune use 192.0.2.6") && said.contains("sonostune use Den"), "{said}");
    assert!(!said.contains("use Kitchen") && !said.contains("use kitchen"), "{said}");
}

#[test]
fn the_servers_are_numbered_with_a_hint_and_a_folder_shows_its_songs_with_how_to_play_them() {
    use crate::app::fakes::FakeMediaServer;
    use crate::domain::musicserver::{Folder, FolderKind, Track};
    let s = FakeMediaServer::new("Living room NAS");
    let t = servers_table(&[s.info()]);
    assert!(t.contains("1  Living room NAS  192.0.2.50:8200") && t.contains("sonostune library 1") && t.contains(&format!("sonostune library {}", crate::app::regroup::shell_word("Living room NAS"))), "{t}");
    s.put("0", vec![Node::Folder(Folder { id: "a".into(), title: "Abbey Road".into(), kind: FolderKind::Album, count: Some(17), art: None }), Node::Track(Track { id: "t".into(), title: "Loose".into(), artist: "X".into(), duration: Some(Duration::from_secs(201)), ..Default::default() })]);
    let top = music::look(&s, None, None).unwrap();
    let t = music_table(&s.info(), "", &top);
    assert!(t.contains("1  album  Abbey Road  17 items") && t.contains("2  song   Loose") && t.contains("X  3:21"), "{t}");
    assert!(t.contains(&format!("sonostune library {} 1", crate::app::regroup::shell_word("Living room NAS"))) && !t.contains("--play"), "{t}");
    s.put("a", vec![]);
    let inside = music::look(&s, Some("Abbey Road"), None).unwrap();
    let t = music_table(&s.info(), "Abbey Road", &inside);
    assert!(t.contains("Abbey Road is empty"), "{t}");
    let song = music::look(&s, Some("2"), None).unwrap();
    let t = music_table(&s.info(), "2", &song);
    assert!(t.contains("song  Loose") && t.contains("--play") && t.contains("--add"), "{t}");
}

#[test]
fn a_library_command_reads_its_flags() {
    let p = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied()));
    assert!(p(&["library", "nas", "Music", "--play", "--yes"]).is_ok());
    assert!(p(&["library", "nas", "--id", "5", "--add"]).is_ok());
    assert!(p(&["library", "nas", "Music", "--play", "--add"]).is_err(), "play and add are two different things");
    assert!(p(&["library", "--play"]).is_err(), "play needs a server");
    assert!(p(&["library", "nas", "--yes"]).is_err(), "--yes belongs to --play");
    assert!(p(&["library", "nas", "Music", "--id", "5"]).is_err());
    assert!(p(&["library", "1", "Albums", "--search", "abbey road"]).is_ok());
    assert!(p(&["library", "1", "Albums", "--search", "abbey", "--play"]).is_err(), "a search lists, it does not play");
    assert!(p(&["library", "1", "Albums", "--search", "abbey", "--add"]).is_err());
    assert!(p(&["library", "--search", "abbey"]).is_err(), "a search needs a server");
}

#[test]
fn the_speakers_own_library_shows_search_hints_and_says_when_nothing_was_found() {
    use crate::domain::musicserver::{Folder, FolderKind};
    use crate::app::fakes::FakeMediaServer;
    let server = crate::domain::musicserver::Server { name: "Sonos library on Den".into(), address: "192.0.2.10:1400".into(), id: "sonos-library:RINCON_1".into(), control: "/MediaServer/ContentDirectory/Control".into(), service: "urn:schemas-upnp-org:service:ContentDirectory:1".into() };
    let album = |id: &str, title: &str| Node::Folder(Folder { id: id.into(), title: title.into(), kind: FolderKind::Album, count: Some(4), art: None });
    // a plain list: numbered, with a path
    let view = music::View::Folder { id: "A:ALBUM".into(), title: "Albums".into(), children: music::Children { nodes: vec![album("A:ALBUM/Blue", "Blue")], total: 9000, truncated: true, ..Default::default() } };
    let t = music_table(&server, "Albums", &view);
    assert!(t.contains("--search"), "a cut list says how to narrow it: {t}");
    // a search result: opened by id, not by number
    let view = music::View::Folder { id: "A:ALBUM:blue".into(), title: "Albums: results for \"blue\"".into(), children: music::Children { nodes: vec![album("A:ALBUM/Blue", "Blue")], total: 1, ..Default::default() } };
    let t = music_table(&server, "Albums", &view);
    assert!(t.contains("--id A:ALBUM/Blue") && t.contains("--id A:ALBUM/Blue --play"), "{t}");
    // nothing found
    let view = music::View::Folder { id: "A:ALBUM:zzz".into(), title: "Albums: results for \"zzz\"".into(), children: music::Children::default() };
    let t = music_table(&server, "Albums", &view);
    assert!(t.contains("Nothing found for \"zzz\" in Albums. Try other words.") && !t.contains("is empty") && !t.contains("results for"), "{t}");
    // a song opened by its id is played by its id
    let song = music::View::Song(crate::domain::musicserver::Track { id: "S://nas/m/1.mp3".into(), title: "One".into(), ..Default::default() });
    let t = music_table(&server, "", &song);
    assert!(t.contains("--id S://nas/m/1.mp3 --play"), "{t}");
    assert!(music_table(&server, "Songs/1", &song).contains(&format!("{} Songs/1 --play", crate::app::regroup::shell_word("Sonos library on Den"))), "a song opened by a path keeps the path");
    // an empty folder of an ordinary server still says it is empty
    let view = music::View::Folder { id: "x".into(), title: "Music".into(), children: music::Children::default() };
    let other = FakeMediaServer::new("NAS").info();
    assert!(music_table(&other, "Music", &view).contains("Music is empty"));
}

#[test]
fn status_shows_the_home_theatre_extras_only_where_they_are() {
    use crate::app::fakes::FakeSpeaker;
    use crate::app::ports::Speaker;
    let names = |st: &State| status_lines(st).into_iter().map(|(n, _)| n).collect::<Vec<_>>();
    let bar = FakeSpeaker::new().read().unwrap();
    let n = names(&bar);
    assert!(["surrounds", "music at back", "music level", "TV delay"].iter().all(|l| n.iter().any(|x| x == l)), "{n:?}");
    assert!(!n.iter().any(|x| x == "crossover"), "a bar has no crossover");
    let amp = FakeSpeaker::new().amp().read().unwrap();
    let line = status_lines(&amp).into_iter().find(|(n, _)| n == "crossover").unwrap();
    assert_eq!(line.1, "80 Hz");
    let plain = FakeSpeaker::new().without_surrounds_or_sub().read().unwrap();
    let n = names(&plain);
    assert!(!n.iter().any(|x| matches!(x.as_str(), "surrounds" | "music at back" | "music level" | "crossover")), "{n:?}");
    assert!(n.iter().any(|x| x == "TV delay"));
}

#[test]
fn the_home_theatre_commands_read_their_values() {
    let p = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied()));
    for args in [&["surrounds", "off"][..], &["music-mode", "full"], &["musicmode"], &["music-surround", "-3"], &["musicsurround", "4"], &["delay", "2"], &["crossover", "80"], &["crossover"]] {
        assert!(p(args).is_ok(), "{args:?}");
    }
    assert!(p(&["delay", "2", "3"]).is_err(), "one value at most");
}

#[test]
fn the_rear_distance_commands_take_one_word_per_side() {
    use crate::domain::setting::Distance;
    let p = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied()));
    for args in [&["left-rear", "far"][..], &["right-rear", "near"], &["leftrear", "middle"], &["rightrear"], &["left-rear"]] {
        assert!(p(args).is_ok(), "{args:?}");
    }
    assert!(p(&["left-rear", "far", "near"]).is_err(), "one value at most");
    assert!(matches!(p(&["left-rear", "far"]).unwrap().command, Some(Cmd::Sound(SoundCmd::LeftRear { value: Some(ref v) })) if v == "far"));
    assert!(matches!(p(&["right-rear", "near"]).unwrap().command, Some(Cmd::Sound(SoundCmd::RightRear { value: Some(ref v) })) if v == "near"));
    // the words on the command line are the ones the setting reads, and they are the only words
    assert_eq!(Setting::RightRearDistance.parse("near"), Ok(crate::domain::Value::Distance(Distance::Near)));
    let e = Setting::LeftRearDistance.parse("close").unwrap_err();
    assert!(e.contains("far") && e.contains("middle") && e.contains("near"), "{e}");
}

#[test]
fn status_shows_the_rear_distances_only_where_the_bar_said_them() {
    use crate::app::fakes::FakeSpeaker;
    use crate::app::ports::Speaker;
    use crate::domain::setting::Distance;
    let lines = |st: &State| status_lines(st).into_iter().filter(|(n, _)| n.ends_with("rear")).collect::<Vec<_>>();
    assert_eq!(lines(&FakeSpeaker::new().read().unwrap()), vec![], "a bar that did not say shows nothing");
    let bar = FakeSpeaker::new().with_rear_distances(Distance::Far, Distance::Middle).read().unwrap();
    assert_eq!(lines(&bar), vec![("left rear".to_string(), "more than 3 m".to_string()), ("right rear".to_string(), "0.6 to 3 m".to_string())]);
    let plain = FakeSpeaker::new().with_rear_distances(Distance::Far, Distance::Middle).without_surrounds_or_sub().read().unwrap();
    assert_eq!(lines(&plain), vec![]);
}

#[test]
fn status_hides_hardware_the_speaker_lacks() {
    let st = State { caps: Capabilities { sub: true, surrounds: false, height: false, tv: false, line_in: false, fixed_volume: false }, ..Default::default() };
    let names: Vec<String> = status_lines(&st).into_iter().map(|(n, _)| n).collect();
    assert!(names.iter().any(|n| n == "sub"));
    assert!(!names.iter().any(|n| n == "surround" || n == "height"));
    assert!(!names.iter().any(|n| n == "night"), "night sound is a TV feature");
}

#[cfg(feature = "measure")]
fn saved(store: &crate::app::fakes::MemStore, when: u64, bass_db: f64) -> PathBuf {
    saved_as(store, when, bass_db, "", "")
}

#[cfg(feature = "measure")]
fn saved_as(store: &crate::app::fakes::MemStore, when: u64, bass_db: f64, software: &str, room: &str) -> PathBuf {
    use crate::app::ports::CurveStore;
    use crate::domain::measurement::{Band, Curve};
    let band = |hz: f64, level: f64| {
        let raw = level - 10.0 * (hz / 1000.0).log10();
        Band { hz, on_db: raw, off_db: raw, diff_db: 0.0, null_db: 0.3, ci_db: 0.5, snr_db: 20.0 }
    };
    let bands = [(63.0, bass_db), (100.0, 0.0), (200.0, 0.0), (400.0, 0.0), (800.0, 0.0), (1600.0, 0.0)];
    let c = Curve {
        bands: bands.iter().map(|&(hz, l)| band(hz, l)).collect(),
        offset_db: 0.0,
        pairs: 3,
        secs: 10.0,
        vol: 12,
        mic: "Fake Mic".into(),
        mic_sr: 48_000,
        when,
        change: crate::domain::Change::trueplay(),
        software: software.into(),
        room: room.into(),
        dials: Vec::new(), seat: String::new(), file: None,
    };
    store.save_curve(&c).unwrap()
}

#[cfg(feature = "measure")]
fn saved_with(store: &crate::app::fakes::MemStore, when: u64, software: &str, room: &str) {
    saved_as(store, when, 0.0, software, room);
}

#[test]
fn status_shows_a_battery_only_for_a_speaker_that_has_one() {
    use crate::domain::battery::Reading;
    let value = |st: &State| status_lines(st).into_iter().find(|(n, _)| n == "battery").map(|(_, v)| v);
    assert_eq!(value(&State::default()), None);
    let sp = crate::app::fakes::FakeSpeaker::new().with_battery_level(64, true);
    assert_eq!(value(&sp.read().unwrap()).as_deref(), Some("64 percent, charging"));
    let sp = crate::app::fakes::FakeSpeaker::new().with_battery_level(8, false);
    assert_eq!(value(&sp.read().unwrap()).as_deref(), Some("8 percent, not charging"));
    let sp = crate::app::fakes::FakeSpeaker::new().with_battery(Reading::Unreadable);
    assert_eq!(value(&sp.read().unwrap()).as_deref(), Some("not known right now"));
}

#[cfg(feature = "measure")]
#[test]
fn compare_says_when_the_files_come_from_different_software() {
    let store = crate::app::fakes::MemStore::default();
    saved_with(&store, 1, "98.1-83231", "");
    saved_with(&store, 2, "99.9-12345", "");
    let text = compare_text(&store, None, false, false, &Paint { on: false }).unwrap();
    assert!(text.lines().any(|l| l.contains("software changed") && l.contains("98.1-83231") && l.contains("99.9-12345")), "{text}");
    let same = crate::app::fakes::MemStore::default();
    saved_with(&same, 1, "98.1-83231 (16.2)", "");
    saved_with(&same, 2, "98.1-83231", "");
    let text = compare_text(&same, None, false, false, &Paint { on: false }).unwrap();
    assert!(!text.contains("software changed"), "the same build is the same software: {text}");
}

#[cfg(feature = "measure")]
#[test]
fn measure_says_an_update_before_the_noise_and_only_for_trueplay() {
    use crate::domain::{Change, Setting};
    let (sp, store) = (crate::app::fakes::FakeSpeaker::new(), crate::app::fakes::MemStore::default());
    saved_with(&store, 1, "98.1-83231", &sp.player().uuid);
    sp.set_software(Some("99.9-12345"));
    let said = update_line(&sp, &store, &store, &Change::trueplay()).expect("the update is said");
    assert!(said.contains("98.1-83231") && said.contains("99.9-12345") && said.contains("sonostune compare"), "{said}");
    assert_eq!(update_line(&sp, &store, &store, &Change::levels(Setting::Sub, 0, 4).unwrap()), None, "compare is for Trueplay only");
    sp.set_software(Some("98.1-83231 (16.2)"));
    assert_eq!(update_line(&sp, &store, &store, &Change::trueplay()), None);
}

#[cfg(feature = "measure")]
#[test]
fn suggest_reads_its_flag_and_prints_a_sentence_a_button_and_how_to_try() {
    use crate::app::suggest::Outcome;
    use crate::app::suggest::Suggested;
    use crate::domain::suggest::{Suggestion, Verdict};
    let parse = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied())).map(|c| c.command.unwrap());
    assert!(matches!(parse(&["suggest"]).unwrap(), Cmd::Measure(MeasureCmd::Suggest { try_it: false })));
    assert!(matches!(parse(&["suggest", "--try"]).unwrap(), Cmd::Measure(MeasureCmd::Suggest { try_it: true })));
    assert!(parse(&["suggest", "--now"]).is_err());
    let s = Suggestion { setting: Setting::Sub, from: 2, to: 0, hz: 63.0, from_hz: 50.0, to_hz: 80.0, db: 6.0, wobble_db: 0.5 };
    let asked = Outcome { suggested: Suggested { when: 1, age_days: Some(0), verdict: Verdict::Try(s.clone()) }, tried: None };
    let text = suggest_text(&asked, &Paint { on: false });
    assert!(text.contains("the bass is 6 dB louder") && text.contains("only a suggestion") && text.contains("sonostune suggest --try") && text.contains("differs from itself by about 0.5 dB at that one spot") && text.contains("a step away"), "{text}");
    assert!(!text.contains('\x1b'));
    let tried = Outcome { suggested: Suggested { when: 1, age_days: Some(0), verdict: Verdict::Try(s) }, tried: Some("sub -> 0".into()) };
    let text = suggest_text(&tried, &Paint { on: false });
    assert!(text.contains("Tried it: sub -> 0") && text.contains("sonostune undo") && !text.contains("To try it"), "{text}");
    let none = Outcome { suggested: Suggested { when: 1, age_days: Some(0), verdict: Verdict::Flat }, tried: None };
    // an old one says how old, in words that name a command
    let old = Outcome { suggested: Suggested { when: 1, age_days: Some(45), verdict: Verdict::Flat }, tried: None };
    let text = suggest_text(&old, &Paint { on: false });
    assert!(text.contains("45 days old") && text.contains("sonostune measure"), "{text}");
    let young = Outcome { suggested: Suggested { when: 1, age_days: Some(29), verdict: Verdict::Flat }, tried: None };
    assert!(!suggest_text(&young, &Paint { on: false }).contains("days old"));
    let text = suggest_text(&none, &Paint { on: false });
    assert!(text.contains("nothing to try") && !text.contains("--try"), "{text}");
}

#[cfg(feature = "measure")]
#[test]
fn compare_tells_what_moved_between_the_newest_two() {
    let store = crate::app::fakes::MemStore::default();
    saved(&store, 1, 0.0);
    saved(&store, 2, 0.0);
    saved(&store, 3, 4.0);
    let text = compare_text(&store, None, false, false, &Paint { on: false }).unwrap();
    assert!(text.contains("Bass around 63 Hz is 4 dB louder, and no other band changed enough to count."), "{text}");
    assert!(text.contains("before  measurement 2") && text.contains("after   measurement 3"), "{text}");
    assert!(text.contains("Trueplay on"), "{text}");
    assert!(text.contains("how much a measurement differs from itself") && text.contains("same seat"), "{text}");
    assert!(!text.contains('\x1b'), "no colour codes when not on a terminal");
    let room = compare_text(&store, None, true, false, &Paint { on: false }).unwrap();
    assert!(room.contains("Trueplay off (the room itself)"), "{room}");
}

/// Save a seat measurement (a bump of `bass_db` at 63 Hz) and let `tweak` change it before it is saved.
#[cfg(feature = "measure")]
fn put_seat(store: &crate::app::fakes::MemStore, name: &str, when: u64, bass_db: f64, tweak: impl FnOnce(&mut crate::domain::measurement::Curve)) {
    use crate::app::ports::CurveStore;
    let mut c = store.load_curve(&saved_as(store, when, bass_db, "", "R")).unwrap();
    c.seat = name.into();
    c.when = when + 100;
    tweak(&mut c);
    store.save_curve(&c).unwrap();
}

#[cfg(feature = "measure")]
fn plain() -> Paint {
    Paint { on: false }
}

/// The rows of the table in the text: the frequency and then a level per seat.
#[cfg(feature = "measure")]
fn table_rows(text: &str) -> Vec<Vec<String>> {
    text.lines().map(|l| l.split_whitespace().map(str::to_string).collect::<Vec<_>>()).filter(|w| w.len() >= 3 && w.iter().all(|t| t.trim_end_matches('k').parse::<f64>().is_ok())).collect()
}

#[cfg(feature = "measure")]
#[test]
fn seats_show_side_by_side_and_name_where_they_differ_most() {
    let store = crate::app::fakes::MemStore::default();
    put_seat(&store, "Desk", 1, 0.0, |_| {});
    put_seat(&store, "Sofa", 2, 6.0, |_| {});
    let text = seats_text(&store, false, &plain()).unwrap();
    assert!(text.contains("The seats differ most around 63 Hz: Sofa is 6 dB louder than Desk there."), "{text}");
    assert_eq!(table_rows(&text), vec![vec!["63", "0.0", "6.0"]], "{text}");
    assert!(!text.contains('\x1b'));
    assert!(!text.contains("same microphone") && !text.contains("different speaker software"), "nothing to flag: {text}");
    // one seat is not a map, and the error says what to do
    let one = crate::app::fakes::MemStore::default();
    put_seat(&one, "Desk", 1, 0.0, |_| {});
    let e = seats_text(&one, false, &plain()).unwrap_err().to_string();
    assert!(e.contains("sonostune measure --seat"), "{e}");
}

#[cfg(feature = "measure")]
#[test]
fn three_seats_have_every_level_on_the_scale_of_the_sentence() {
    let store = crate::app::fakes::MemStore::default();
    // Bed is 3 dB louder overall, which is not a difference of the seat; Sofa has 6 dB more bass
    put_seat(&store, "Bed", 1, 0.0, |c| c.bands.iter_mut().for_each(|b| (b.on_db, b.off_db) = (b.on_db + 3.0, b.off_db + 3.0)));
    put_seat(&store, "Desk", 2, 0.0, |_| {});
    put_seat(&store, "Sofa", 3, 6.0, |_| {});
    let text = seats_text(&store, false, &plain()).unwrap();
    assert!(text.contains("Sofa is 6 dB louder than"), "{text}");
    // only the bass row differs; the seats come in name order, each on the scale of the first (Bed)
    assert_eq!(table_rows(&text), vec![vec!["63", "3.0", "3.0", "9.0"]], "{text}");
    let header = text.lines().find(|l| l.contains("Bed") && l.contains("Desk") && l.contains("Sofa")).expect("a header with the seat names");
    assert!(header.find("Bed") < header.find("Desk") && header.find("Desk") < header.find("Sofa"), "{header}");
    // a seat's own line says its volume and file
    assert_eq!(text.lines().filter(|l| l.contains("was measured at volume 12")).count(), 3, "{text}");
}

#[cfg(feature = "measure")]
#[test]
fn seats_say_when_nothing_can_be_judged_or_a_band_was_too_quiet() {
    let none = crate::app::fakes::MemStore::default();
    for (name, when) in [("Desk", 1), ("Sofa", 2)] {
        put_seat(&none, name, when, 6.0 * (when - 1) as f64, |c| c.bands.iter_mut().for_each(|b| b.ci_db = f64::NAN));
    }
    let text = seats_text(&none, false, &plain()).unwrap();
    assert!(text.contains("older version") && text.contains("nothing could be judged"), "{text}");
    assert!(!text.contains("differ most"), "no claim without a wobble: {text}");
    assert!(table_rows(&text).is_empty(), "{text}");

    let quiet = crate::app::fakes::MemStore::default();
    put_seat(&quiet, "Desk", 1, 0.0, |_| {});
    put_seat(&quiet, "Sofa", 2, 6.0, |c| c.bands.iter_mut().filter(|b| b.hz > 1000.0).for_each(|b| b.snr_db = 2.0));
    let text = seats_text(&quiet, false, &plain()).unwrap();
    assert!(text.contains("1 band was too quiet to judge"), "{text}");
    assert!(text.contains("Sofa is 6 dB louder than Desk"), "the quiet band does not stop the others: {text}");
}

#[cfg(feature = "measure")]
#[test]
fn seats_say_when_the_microphone_or_the_software_was_not_the_same() {
    let store = crate::app::fakes::MemStore::default();
    put_seat(&store, "Desk", 1, 0.0, |c| c.software = "98.1-83231".into());
    put_seat(&store, "Sofa", 2, 6.0, |c| (c.mic, c.software) = ("Headset".into(), "99.9-12345".into()));
    let text = seats_text(&store, false, &plain()).unwrap();
    assert!(text.contains("not measured with the same microphone") && text.contains("may come from the microphone"), "{text}");
    assert!(text.contains("different speaker software") && text.contains("update"), "{text}");
    assert!(text.contains("Sofa is 6 dB louder"), "the result is still shown: {text}");
}

#[cfg(feature = "measure")]
#[test]
fn the_next_seat_hint_has_a_real_name_in_it() {
    assert_eq!(another_seat("sofa"), "desk");
    assert_eq!(another_seat("Desk"), "sofa");
    assert_eq!(another_seat("a b"), "desk");
}

#[cfg(feature = "measure")]
#[test]
fn the_whole_seats_text_and_the_measure_hints_come_from_the_language_file() {
    let store = crate::app::fakes::MemStore::default();
    let wide = |c: &mut crate::domain::measurement::Curve| c.bands.iter_mut().filter(|b| b.hz <= 100.0).for_each(|b| (b.on_db, b.off_db) = (b.on_db + 6.0, b.off_db + 6.0));
    put_seat(&store, "Cabin", 0, 0.0, |c| c.room = "OTHER".into());
    put_seat(&store, "Desk", 1, 0.0, |c| c.software = "98.1-83231".into());
    put_seat(&store, "Sofa", 2, 0.0, |c| {
        wide(c);
        c.mic = "Headset".into();
        c.software = "99.9-12345".into();
        c.bands.iter_mut().filter(|b| b.hz > 1000.0).for_each(|b| b.snr_db = 2.0);
    });
    let marked = |text: &str| -> Vec<String> { text.lines().filter(|l| !l.trim().is_empty()).filter(|l| !l.contains(" Hz") || l.contains("xx:")).filter(|l| !l.trim_start().starts_with("xx: ") && table_rows(l).is_empty()).map(str::to_string).collect() };
    let text = crate::i18n::tests::in_language("xx", || seats_text(&store, false, &plain()).unwrap());
    assert!(text.contains("xx: The seats differ most between 63 and 100 Hz"), "{text}");
    assert!(text.contains("xx: 1 seat was measured in another room"), "{text}");
    assert!(text.contains("xx: THE SEATS, SIDE BY SIDE") && text.contains("xx: 1 band was too quiet"), "{text}");
    let unmarked = marked(&text);
    // what is left is the header of the table (the seat names), not a message
    assert!(unmarked.iter().all(|l| l.contains("Desk") && l.contains("Sofa")), "{unmarked:?}");
    // one band wide
    let one = crate::app::fakes::MemStore::default();
    put_seat(&one, "Desk", 1, 0.0, |_| {});
    put_seat(&one, "Sofa", 2, 6.0, |_| {});
    let single = crate::i18n::tests::in_language("xx", || seats_text(&one, true, &plain()).unwrap());
    assert!(single.contains("xx: The seats differ most around 63 Hz"), "{single}");
    // no seats: the error and the other messages
    let said = crate::i18n::tests::in_language("xx", || {
        let e = seats_text(&crate::app::fakes::MemStore::default(), false, &plain()).unwrap_err().to_string();
        [e, msg!("seat-bad-name", max = 40, command = "x"), msg!("cli-measure-seat", seat = "Sofa"), msg!("cli-measure-seat-saved", seat = "Sofa", next = "sonostune measure --seat desk", compare = "sonostune seats"), msg!("seats-no-bands"), msg!("seats-cant-judge"), msg!("seats-none-differ")]
    });
    for m in &said {
        assert!(m.starts_with("xx: "), "{m}");
    }
    assert!(said[3].contains("sonostune measure --seat desk") && !said[3].contains('<'), "{}", said[3]);
}

#[cfg(feature = "measure")]
#[test]
fn the_seat_flag_and_the_seats_command_parse() {
    let parse = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied())).map(|c| c.command);
    let Ok(Some(Cmd::Measure(MeasureCmd::Measure { seat, .. }))) = parse(&["measure", "--seat", "sofa left"]) else { panic!("should parse") };
    assert_eq!(seat.as_deref(), Some("sofa left"));
    let Ok(Some(Cmd::Measure(MeasureCmd::Measure { seat, .. }))) = parse(&["measure"]) else { panic!("should parse") };
    assert_eq!(seat, None);
    assert!(matches!(parse(&["seats"]), Ok(Some(Cmd::Measure(MeasureCmd::Seats { room_only: false })))));
    assert!(matches!(parse(&["seats", "--room-only"]), Ok(Some(Cmd::Measure(MeasureCmd::Seats { room_only: true })))));
    // a seat name that is empty is refused before anything is asked of the speaker
    assert!(crate::domain::seats::clean_name("  ").is_err());
}

#[cfg(feature = "measure")]
#[test]
fn compare_explains_only_when_it_matters_or_when_asked() {
    let store = crate::app::fakes::MemStore::default();
    saved(&store, 1, 0.0);
    saved(&store, 2, 0.0);
    let plain = Paint { on: false };
    let short = compare_text(&store, None, false, false, &plain).unwrap();
    assert!(short.contains("Run sonostune compare --explain for what the numbers mean."), "{short}");
    assert!(!short.contains("Wobble:") && !short.contains("same seat"), "{short}");
    let asked = compare_text(&store, None, false, true, &plain).unwrap();
    assert!(asked.contains("Wobble:") && asked.contains("same seat") && !asked.contains("--explain"), "{asked}");
    // something marked: explained without asking
    saved(&store, 3, 4.0);
    let marked = compare_text(&store, None, false, false, &plain).unwrap();
    assert!(marked.contains("Wobble:") && !marked.contains("--explain"), "{marked}");
    // something that couldn't be judged: explained too
    let quiet = crate::app::fakes::MemStore::default();
    saved(&quiet, 1, 0.0);
    saved(&quiet, 2, 0.0);
    let mut c = crate::app::ports::CurveStore::curves(&quiet, 1).remove(0);
    c.bands[0].snr_db = 1.0;
    c.when = 3;
    crate::app::ports::CurveStore::save_curve(&quiet, &c).unwrap();
    let text = compare_text(&quiet, None, false, false, &plain).unwrap();
    assert!(text.contains("too quiet") && text.contains("Wobble:"), "{text}");
    let cli = <Cli as clap::Parser>::try_parse_from(["sonostune", "compare", "--explain"]).unwrap();
    assert!(matches!(cli.command, Some(Cmd::Measure(MeasureCmd::Compare { explain: true, .. }))));
}

#[cfg(feature = "measure")]
#[test]
fn compare_says_when_it_skipped_a_file() {
    let store = crate::app::fakes::MemStore::default();
    saved(&store, 1, 0.0);
    saved(&store, 2, 4.0);
    store.unreadable.lock().unwrap().push("Skipped trueplay-9.csv: it is broken.".into());
    let text = compare_text(&store, None, false, false, &Paint { on: false }).unwrap();
    assert!(text.contains("Skipped trueplay-9.csv: it is broken."), "{text}");
}

#[cfg(feature = "measure")]
#[test]
fn compare_with_two_files_and_with_too_few() {
    let store = crate::app::fakes::MemStore::default();
    let empty = compare_text(&store, None, false, false, &Paint { on: false }).unwrap_err().to_string();
    assert!(empty.contains("sonostune measure"), "{empty}");
    let a = saved(&store, 1, 4.0);
    let b = saved(&store, 2, 0.0);
    let text = compare_text(&store, Some((a, b)), false, false, &Paint { on: false }).unwrap();
    assert!(text.contains("is 4 dB quieter"), "{text}");
    let missing = compare_text(&store, Some((PathBuf::from("nope.csv"), PathBuf::from("memory/2.csv"))), false, false, &Paint { on: false });
    assert!(missing.unwrap_err().to_string().contains("nope.csv"));
}

#[cfg(feature = "measure")]
#[test]
fn compare_is_its_own_command_that_takes_files_and_a_flag() {
    use clap::Parser;
    let cli = Cli::try_parse_from(["sonostune", "compare", "a.csv", "b.csv", "--room-only"]).unwrap();
    assert!(matches!(cli.command, Some(Cmd::Measure(MeasureCmd::Compare { before: Some(_), after: Some(_), room_only: true, explain: false }))));
    let cli = Cli::try_parse_from(["sonostune", "compare"]).unwrap();
    assert!(matches!(cli.command, Some(Cmd::Measure(MeasureCmd::Compare { before: None, after: None, room_only: false, explain: false }))));
}

#[test]
fn pin_and_unpin_take_a_room_name() {
    assert!(matches!(Cli::try_parse_from(["sonostune", "pin", "Living Room"]).unwrap().command, Some(Cmd::Room(RoomCmd::Pin { room })) if room == "Living Room"));
    assert!(matches!(Cli::try_parse_from(["sonostune", "unpin", "Den"]).unwrap().command, Some(Cmd::Room(RoomCmd::Unpin { room })) if room == "Den"));
    assert!(Cli::try_parse_from(["sonostune", "pin"]).is_err(), "pin needs a room");
    assert!(Cli::try_parse_from(["sonostune", "unpin"]).is_err(), "unpin needs a room");
}

#[test]
fn several_rooms_say_how_to_pick() {
    let list = vec![
        Player { address: "192.0.2.10".into(), uuid: "A".into(), room: "Den".into() },
        Player { address: "192.0.2.11".into(), uuid: "B".into(), room: "Kitchen".into() },
    ];
    let m = pick_message(&list);
    assert!(m.contains("sonostune use Den") && m.contains("sonostune use Kitchen") && m.contains("--room"), "{m}");
}

#[test]
fn now_shows_what_the_speaker_said_and_the_buttons_that_work() {
    use crate::domain::{Play, Source};
    use std::time::Duration;
    let s = Duration::from_secs;
    let n = NowPlaying {
        title: "Song".into(),
        artist: "Band".into(),
        art: Some("http://192.0.2.1:1400/getaa?s=1".into()),
        position: Some(s(83)),
        duration: Some(s(296)),
        state: Play::Paused,
        ..Default::default()
    }
    .with_source(Source::Spotify);
    let l = now_lines(&n);
    let get = |k: &str| l.iter().find(|(n, _)| *n == k).map(|(_, v)| v.as_str());
    assert_eq!(get("source"), Some("Spotify"));
    assert_eq!(get("time"), Some("1:23 / 4:56"));
    assert_eq!(get("state"), Some("paused"));
    assert_eq!(get("controls"), Some("pause, next, previous, seek"));
    assert_eq!(get("art"), Some("http://192.0.2.1:1400/getaa"), "the query is not shown");
    assert_eq!(get("album"), None, "an album the speaker didn't give is not shown");
    for q in ["sn=SECRET1", "u=x%3Fsid%3D9%26sn%3DSECRET1", "u=x%253Fsn%253DSECRET1", "u=x%3Bsn%3DSECRET1", "u=x%26%73n%3DSECRET1"] {
        let secret = NowPlaying { art: Some(format!("http://192.0.2.1:1400/getaa?s=1&{q}")), ..Default::default() }.with_source(Source::Spotify);
        let shown = now_lines(&secret).into_iter().find(|(k, _)| *k == "art").unwrap().1;
        assert_eq!(shown, "http://192.0.2.1:1400/getaa", "the account serial is not printed: {q}");
    }
    let tv = now_lines(&NowPlaying::default().with_source(Source::Tv));
    assert!(tv.iter().any(|(k, v)| *k == "controls" && v == "none for this source"));
    assert!(!tv.iter().any(|(k, _)| matches!(k.as_str(), "title" | "time" | "art")));
    let radio = now_lines(&NowPlaying { position: Some(s(720)), ..Default::default() }.with_source(Source::Radio));
    assert!(radio.iter().any(|(k, v)| *k == "time" && v == "12:00"), "radio shows how long you've listened");
    assert!(radio.iter().any(|(k, v)| *k == "controls" && v == "pause"));
}

#[test]
fn rooms_with_quotes_or_hidden_characters_are_named_by_address() {
    let list = [
        Player { address: "192.0.2.5".into(), uuid: "A".into(), room: "Den".into() },
        Player { address: "192.0.2.6".into(), uuid: "B".into(), room: "The \"Big\" Room".into() },
        Player { address: "192.0.2.7".into(), uuid: "C".into(), room: "Kit\x1b[2Jchen".into() },
    ];
    let m = pick_message(&list);
    assert!(m.contains("sonostune use Den") && m.contains("sonostune use 192.0.2.6\n") && m.contains("sonostune use 192.0.2.7\n"), "{m}");
    assert!(!m.contains("Big") && !m.chars().any(|c| c == '\x1b'), "{m:?}");
    let odd_first = pick_message(&list[1..]);
    assert!(odd_first.contains("--room 192.0.2.6 status"), "{odd_first}");
    assert!(pick_message(&list).contains("--room Den status"));
}

#[test]
fn seek_takes_a_time_from_the_start_and_says_so_otherwise() {
    assert_eq!(seek_time("1:23").unwrap(), Duration::from_secs(83));
    assert_eq!(seek_time("83").unwrap(), Duration::from_secs(83));
    for bad in ["-5", " -1:23", "-0"] {
        assert_eq!(seek_time(bad).unwrap_err().to_string(), "Use a time from the start of the track, like 1:23.", "{bad}");
    }
    let e = seek_time("soon").unwrap_err().to_string();
    assert!(e.starts_with("Couldn't read \"soon\" as a time.") && e.contains("1:23"), "{e}");
}

#[test]
fn now_explains_the_line_in_and_calls_a_stream_an_internet_stream() {
    use crate::domain::Source;
    let src = |s| now_lines(&NowPlaying::default().with_source(s)).remove(0).1;
    assert_eq!(src(Source::LineIn), "the line-in (a cable plugged into the speaker)");
    assert_eq!(src(Source::Stream), "an internet stream");
    assert_eq!(src(Source::Tv), "TV");
}

#[test]
fn bars_stay_inside() {
    assert_eq!(bar(-99, -10, 10).find('●'), Some(0));
    assert!(bar(99, -10, 10).ends_with('●'));
    assert_eq!(bar(0, -10, 10).chars().position(|c| c == '●'), Some(8));
}

#[test]
fn tuning_can_be_saved_and_shown_and_there_is_no_way_to_send_one_back() {
    assert!(matches!(Cli::try_parse_from(["sonostune", "tuning", "save"]).unwrap().command, Some(Cmd::More(MoreCmd::Tuning { action: TuningCmd::Save }))));
    assert!(matches!(Cli::try_parse_from(["sonostune", "tuning", "show", "a.txt"]).unwrap().command, Some(Cmd::More(MoreCmd::Tuning { action: TuningCmd::Show { .. } }))));
    assert!(Cli::try_parse_from(["sonostune", "tuning", "show"]).is_err(), "show needs a file");
    assert!(matches!(Cli::try_parse_from(["sonostune", "tuning", "watch"]).unwrap().command, Some(Cmd::More(MoreCmd::Tuning { action: TuningCmd::Watch { for_a_while: None } }))));
    let timed = Cli::try_parse_from(["sonostune", "tuning", "watch", "--for", "45"]).unwrap().command;
    assert!(matches!(&timed, Some(Cmd::More(MoreCmd::Tuning { action: TuningCmd::Watch { for_a_while: Some(t) } })) if t == "45"));
    assert!(Cli::try_parse_from(["sonostune", "tuning", "watch", "--set"]).is_err(), "it listens and nothing else");
    for word in ["restore", "load", "apply", "set", "write"] {
        assert!(Cli::try_parse_from(["sonostune", "tuning", word, "a.txt"]).is_err(), "{word}");
        // `restore` is the backup's (it never touches tuning: see app/backup.rs), so only the other words are checked at the top
        if word != "restore" {
            assert!(Cli::try_parse_from(["sonostune", word, "a.txt"]).is_err(), "{word}");
        }
    }
}

#[test]
fn remove_takes_a_saved_profile_and_yes_and_asks_before_it_removes() {
    use crate::app::fakes::MemStore;
    let parse = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied())).map(|c| c.command);
    assert!(matches!(parse(&["remove", "mine"]).unwrap(), Some(Cmd::Profile(ProfileCmd::Remove { yes: false, .. }))));
    assert!(matches!(parse(&["remove", "mine", "--yes"]).unwrap(), Some(Cmd::Profile(ProfileCmd::Remove { yes: true, .. }))));
    assert!(matches!(parse(&["remove", "my profile", "-y"]).unwrap(), Some(Cmd::Profile(ProfileCmd::Remove { name, yes: true })) if name == "my profile"));
    assert!(parse(&["remove"]).is_err(), "a name is needed");
    let store = MemStore::default();
    store.save_profile("mine", &vec![]).unwrap();
    // json never asks, and a test is not at a keyboard either
    assert_eq!(code_of(&*remove_profile_cmd(&store, "mine", false, true).unwrap_err()), Code::NeedsYes);
    assert_eq!(store.saved_profiles(), ["mine"], "nothing was removed without a yes");
    // what can't be removed is said before the question, so a script sees the real reason
    assert_eq!(code_of(&*remove_profile_cmd(&store, "nothing", false, true).unwrap_err()), Code::NoSuchProfile);
    // one of the four that was never changed: it says it is the original and nothing was removed, with no question and no --yes
    let said = remove_profile_cmd(&store, "Film", false, true).unwrap();
    assert!(said.contains("still has its original sound") && said.contains("nothing was removed"), "{said}");
    assert!(remove_profile_cmd(&store, "mine", true, true).unwrap().contains("Removed the profile 'mine'"));
    store.save_profile("mine", &vec![]).unwrap();
    // at a keyboard: --json still refuses and never reads an answer (a question would break the one line of JSON)
    let mut yes: &[u8] = b"yes\n";
    assert_eq!(code_of(&*remove_profile_from(&store, "mine", false, true, true, &mut yes).unwrap_err()), Code::NeedsYes);
    assert_eq!(yes, b"yes\n", "the answer was never read");
    assert_eq!(store.saved_profiles(), ["mine"]);
    // plain text at a keyboard: yes removes, anything else keeps, and a pipe is not a keyboard
    let mut no: &[u8] = b"no\n";
    assert_eq!(remove_profile_from(&store, "mine", false, false, true, &mut no).unwrap(), "Nothing was changed.");
    assert_eq!(store.saved_profiles(), ["mine"]);
    let mut pipe: &[u8] = b"yes\n";
    assert_eq!(code_of(&*remove_profile_from(&store, "mine", false, false, false, &mut pipe).unwrap_err()), Code::NeedsYes);
    assert_eq!(store.saved_profiles(), ["mine"]);
    let mut yes: &[u8] = b"y\n";
    assert!(remove_profile_from(&store, "mine", false, false, true, &mut yes).unwrap().contains("Removed"));
    assert!(store.saved_profiles().is_empty());
}

#[test]
fn putting_the_original_back_asks_first_and_a_script_needs_yes() {
    use crate::app::fakes::MemStore;
    let store = MemStore::default();
    store.save_profile("Music", &vec![(Setting::Bass, Value::Level(3))]).unwrap();
    assert_eq!(code_of(&*remove_profile_cmd(&store, "music", false, true).unwrap_err()), Code::NeedsYes);
    assert_eq!(store.changed_built_ins(), ["music"], "nothing was removed without a yes");
    let mut no: &[u8] = b"no
";
    assert_eq!(remove_profile_from(&store, "MUSIC", false, false, true, &mut no).unwrap(), "Nothing was changed.");
    assert_eq!(store.changed_built_ins(), ["music"]);
    let mut yes: &[u8] = b"yes\n";
    let said = remove_profile_from(&store, "Music", false, false, true, &mut yes).unwrap();
    assert!(said.contains("'music' has its original sound again"), "{said}");
    assert!(store.changed_built_ins().is_empty());
    // --yes in a script
    store.save_profile("late", &vec![(Setting::Bass, Value::Level(3))]).unwrap();
    assert!(remove_profile_cmd(&store, "late", true, true).unwrap().contains("original sound again"));
    // a rule that names it does not stop it: the name stays, with the original sound
    store.save_profile("party", &vec![(Setting::Bass, Value::Level(3))]).unwrap();
    store.save_auto(&crate::domain::auto::AutoFile::from_text("switch on\ntv party")).unwrap();
    assert!(remove_profile_cmd(&store, "party", true, true).unwrap().contains("original sound again"));
}

#[test]
fn the_list_and_json_say_which_of_the_four_have_your_own_sound() {
    use crate::app::fakes::{FakeSpeaker, MemStore};
    let (sp, store) = (FakeSpeaker::new(), MemStore::default());
    crate::app::control::save_profile(&sp, &store, "Music").unwrap();
    store.save_profile("mine", &vec![]).unwrap();
    let v: serde_json::Value = serde_json::from_str(&crate::ui::json::profiles(&crate::app::control::profiles(&store), &crate::app::control::changed_built_ins(&store))).unwrap();
    let list = v["profiles"].as_array().unwrap();
    let flag = |n: &str| list.iter().find(|p| p["name"] == n).unwrap()["changed"].clone();
    assert_eq!((flag("music"), flag("film"), flag("mine")), (true.into(), false.into(), false.into()));
    // the fields that were there stay
    let music = list.iter().find(|p| p["name"] == "music").unwrap();
    assert!(music["saved"] == false && music["about"].is_null(), "your own sound has no description of the original");
    assert!(list.iter().find(|p| p["name"] == "film").unwrap()["about"].is_string());
    assert_eq!(v["version"], 1);
}

#[test]
fn removing_a_scene_asks_first_and_json_never_asks() {
    use crate::app::fakes::MemStore;
    use crate::domain::scene::{Scene, SceneRoom};
    let store = MemStore::default();
    let made = Scene { name: "Dinner".into(), rooms: vec![SceneRoom { uuid: "RINCON_K".into(), room: "Kitchen".into(), volume: Some(20) }], profile: None, favourite: None };
    store.save_scenes(&[made]).unwrap();
    let mut yes: &[u8] = b"yes\n";
    assert_eq!(code_of(&*remove_scene_from(&store, "Dinner", false, true, true, &mut yes).unwrap_err()), Code::NeedsYes);
    assert_eq!(yes, b"yes\n", "the answer was never read");
    let mut no: &[u8] = b"no\n";
    assert_eq!(remove_scene_from(&store, "Dinner", false, false, true, &mut no).unwrap(), "Nothing was changed.");
    let mut pipe: &[u8] = b"yes\n";
    assert_eq!(code_of(&*remove_scene_from(&store, "Dinner", false, false, false, &mut pipe).unwrap_err()), Code::NeedsYes);
    assert_eq!(store.load_scenes().unwrap().len(), 1);
    // a scene that is not there is said before anyone is asked
    let mut never: &[u8] = b"";
    assert!(remove_scene_from(&store, "Breakfast", false, false, true, &mut never).unwrap_err().to_string().contains("Dinner"));
    let mut yes: &[u8] = b"y\n";
    remove_scene_from(&store, "Dinner", false, false, true, &mut yes).unwrap();
    assert!(store.load_scenes().unwrap().is_empty());
}

#[test]
fn scene_save_cannot_take_a_profile_and_sound_together() {
    let parse = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied()));
    assert!(parse(&["scene", "save", "Dinner", "--profile", "Music", "--sound"]).is_err());
    assert!(parse(&["scene", "run"]).is_err(), "a scene has to be named");
}

#[test]
fn backup_and_restore_take_a_file_and_restore_takes_yes() {
    let parse = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied())).map(|c| c.command);
    assert!(matches!(parse(&["backup"]).unwrap(), Some(Cmd::Profile(ProfileCmd::Backup { file: None }))));
    assert!(matches!(parse(&["backup", "my backup.txt"]).unwrap(), Some(Cmd::Profile(ProfileCmd::Backup { file: Some(f) })) if f.as_os_str() == "my backup.txt"));
    assert!(matches!(parse(&["restore"]).unwrap(), Some(Cmd::Profile(ProfileCmd::Restore { file: None, yes: false }))));
    assert!(matches!(parse(&["restore", "a.txt", "--yes"]).unwrap(), Some(Cmd::Profile(ProfileCmd::Restore { file: Some(_), yes: true }))));
    assert!(parse(&["backup", "--yes"]).is_err(), "a backup asks nothing");
    // a backup covers every room
    assert!(back_up(Some("Kitchen"), None).unwrap_err().to_string().contains("--room can't be used"));
    assert!(restore(Some("Kitchen"), None, true, false).unwrap_err().to_string().contains("--room can't be used"));
}

#[test]
fn export_draws_a_code_only_when_asked() {
    let e = |args: &[&str]| Cli::try_parse_from(["sonostune"].into_iter().chain(args.iter().copied()));
    assert!(matches!(e(&["export", "evening"]).unwrap().command, Some(Cmd::Profile(ProfileCmd::Export { qr: false, .. }))));
    assert!(matches!(e(&["export", "evening", "--qr"]).unwrap().command, Some(Cmd::Profile(ProfileCmd::Export { qr: true, ref name })) if name == "evening"));
    assert!(e(&["export", "--qr"]).is_err(), "a profile name is needed");
    assert!(e(&["import", "sonostune1:x", "--qr"]).is_err(), "only export draws a code");
}

#[test]
fn the_code_is_drawn_for_a_dark_terminal_without_colours_and_black_on_white_with_them() {
    let store = crate::app::fakes::MemStore::default();
    let shared = share::export_code(&store, "film").unwrap();
    let ok = Ok(shared.code.clone());
    let plain = super::dispatch::export_qr_text(&shared.text, &ok, "film", &Paint { on: false });
    assert!(plain.starts_with(&format!("{}\n\n", shared.text)) && !plain.contains('\x1b'));
    assert!(plain.contains("asks before it saves 'film'") && plain.contains("dark background"), "{plain}");
    // the border is light, so on a dark terminal the first line of the code is solid
    assert!(plain.lines().nth(2).unwrap().trim_start().chars().all(|c| c == '\u{2588}'), "{plain}");
    let coloured = super::dispatch::export_qr_text(&shared.text, &ok, "film", &Paint { on: true });
    assert!(coloured.contains("\x1b[30;47m") && coloured.lines().nth(2).unwrap().contains("\x1b[0m"));
    assert!(!coloured.contains("dark background"), "colours need no hint");
    // the lines are the code's own, so what the phone reads is what the person copied
    assert_eq!(plain.lines().filter(|l| l.contains('\u{2588}') || l.contains('\u{2580}') || l.contains('\u{2584}')).count(), shared.code.lines(false).len());
}

#[test]
fn a_code_that_cannot_be_made_still_prints_the_text_and_says_why() {
    let said = super::dispatch::export_qr_text("sonostune1:abc", &Err("too long. Send its text instead.".into()), "film", &Paint { on: false });
    assert_eq!(said, "sonostune1:abc\n\ntoo long. Send its text instead.\n");
}

#[test]
fn history_has_one_command_with_words_and_a_limit() {
    let h = |args: &[&str]| Cli::try_parse_from(["sonostune", "history"].into_iter().chain(args.iter().copied()));
    assert!(matches!(h(&[]).unwrap().command, Some(Cmd::More(MoreCmd::History { cmd: None, limit: 20, .. }))));
    assert!(matches!(h(&["miles", "blue", "--limit", "5"]).unwrap().command, Some(Cmd::More(MoreCmd::History { cmd: None, ref words, limit: 5 })) if words == &["miles", "blue"]), "words straight after history search too");
    assert!(h(&["clear", "--limit", "5"]).is_err(), "a subcommand takes no search options");
    assert!(matches!(h(&["show", "miles", "blue"]).unwrap().command, Some(Cmd::More(MoreCmd::History { cmd: Some(HistoryCmd::Show { ref words, limit: 20 }), .. })) if words == &["miles", "blue"]));
    assert!(matches!(h(&["search", "--limit", "0"]).unwrap().command, Some(Cmd::More(MoreCmd::History { cmd: Some(HistoryCmd::Show { limit: 0, .. }), .. }))));
    assert!(matches!(h(&["export", "out.csv"]).unwrap().command, Some(Cmd::More(MoreCmd::History { cmd: Some(HistoryCmd::Export { .. }), .. }))));
    assert!(matches!(h(&["record"]).unwrap().command, Some(Cmd::More(MoreCmd::History { cmd: Some(HistoryCmd::Record), .. }))));
    assert!(h(&["export"]).is_err(), "a file name is needed");
    for word in ["on", "off", "clear"] {
        assert!(h(&[word]).is_ok(), "{word}");
    }
}

#[test]
fn play_takes_queue_add_and_yes() {
    let play = |args: &[&str]| Cli::try_parse_from(["sonostune", "play"].into_iter().chain(args.iter().copied()));
    assert!(matches!(play(&["Music"]).unwrap().command, Some(Cmd::More(MoreCmd::Play { queue: false, add: false, yes: false, .. }))));
    assert!(matches!(play(&["Music", "--queue"]).unwrap().command, Some(Cmd::More(MoreCmd::Play { queue: true, add: false, yes: false, .. }))));
    assert!(matches!(play(&["Music", "--queue", "--yes", "--shuffle"]).unwrap().command, Some(Cmd::More(MoreCmd::Play { queue: true, yes: true, shuffle: true, .. }))));
    assert!(matches!(play(&["Music", "--add"]).unwrap().command, Some(Cmd::More(MoreCmd::Play { queue: false, add: true, .. }))));
    assert!(play(&["Music", "--queue", "--add"]).is_err(), "replace or add, not both");
}

#[test]
fn the_commands_page_does_not_call_add_another_name_for_queue() {
    // `--queue` replaces the queue and `--add` puts the songs at the end: they conflict (see above), so they are no aliases
    let page = include_str!("../../../docs/commands.md");
    let line = page.lines().find(|l| l.contains("play Music/Jazz --queue")).expect("the page names `--queue`");
    assert!(!line.contains("also --add"), "{line}");
    assert!(line.contains("--add"), "the page says what --add does: {line}");
}

#[test]
fn the_command_line_parses() {
    use clap::CommandFactory;
    Cli::command().debug_assert();
    let c = Cli::try_parse_from(["sonostune", "--room", "Den", "sub", "-3"]).unwrap();
    assert_eq!(c.room.as_deref(), Some("Den"));
    assert!(matches!(c.command, Some(Cmd::Sound(SoundCmd::Sub { value: Some(ref v) })) if v == "-3"));
    assert!(Cli::try_parse_from(["sonostune", "vol", "20"]).is_ok());
    assert!(Cli::try_parse_from(["sonostune"]).unwrap().command.is_none());
    assert!(matches!(Cli::try_parse_from(["sonostune", "prev"]).unwrap().command, Some(Cmd::Playback(PlaybackCmd::Previous))));
    assert!(matches!(Cli::try_parse_from(["sonostune", "seek", "1:23"]).unwrap().command, Some(Cmd::Playback(PlaybackCmd::Seek { ref time })) if time == "1:23"));
    assert!(Cli::try_parse_from(["sonostune", "seek"]).is_err(), "seek needs a time");
    assert!(matches!(Cli::try_parse_from(["sonostune", "seek", "-5"]).unwrap().command, Some(Cmd::Playback(PlaybackCmd::Seek { ref time })) if time == "-5"), "-5 is read as a value");
    let c = Cli::try_parse_from(["sonostune", "seek", "1:23", "--room", "Den"]).unwrap();
    assert_eq!(c.room.as_deref(), Some("Den"), "a flag after the time is still a flag");
    let c = Cli::try_parse_from(["sonostune", "--room", "Den", "seek", "1:23"]).unwrap();
    assert!(matches!(c.command, Some(Cmd::Playback(PlaybackCmd::Seek { ref time })) if time == "1:23"));
    assert!(matches!(Cli::try_parse_from(["sonostune", "sleep"]).unwrap().command, Some(Cmd::Playback(PlaybackCmd::Sleep { time: None, .. }))));
    assert!(matches!(Cli::try_parse_from(["sonostune", "sleep", "1h30m"]).unwrap().command, Some(Cmd::Playback(PlaybackCmd::Sleep { time: Some(ref t), .. })) if t == "1h30m"));
    assert!(matches!(Cli::try_parse_from(["sonostune", "sleep", "off"]).unwrap().command, Some(Cmd::Playback(PlaybackCmd::Sleep { time: Some(ref t), .. })) if t == "off"));
    assert!(matches!(Cli::try_parse_from(["sonostune", "sleep", "-5"]).unwrap().command, Some(Cmd::Playback(PlaybackCmd::Sleep { time: Some(ref t), .. })) if t == "-5"), "-5 reaches our own message");
    assert!(crate::domain::sleep::parse("-5").unwrap_err().starts_with("Couldn't read \"-5\""));
    let c = Cli::try_parse_from(["sonostune", "sleep", "--room", "Den"]).unwrap();
    assert_eq!(c.room.as_deref(), Some("Den"), "--room is the room, not the time");
    assert!(matches!(c.command, Some(Cmd::Playback(PlaybackCmd::Sleep { time: None, .. }))));
    let c = Cli::try_parse_from(["sonostune", "sleep", "30m", "--room", "Den"]).unwrap();
    assert_eq!(c.room.as_deref(), Some("Den"));
    assert!(matches!(c.command, Some(Cmd::Playback(PlaybackCmd::Sleep { time: Some(ref t), .. })) if t == "30m"));
    let c = Cli::try_parse_from(["sonostune", "sleep", "--room", "Den", "off"]).unwrap();
    assert_eq!(c.room.as_deref(), Some("Den"));
    assert!(matches!(c.command, Some(Cmd::Playback(PlaybackCmd::Sleep { time: Some(ref t), .. })) if t == "off"));
    // the fade goes with the time, before or after it
    for args in [&["sonostune", "sleep", "30m", "--fade", "5m"][..], &["sonostune", "sleep", "--fade", "5m", "30m"][..]] {
        assert!(matches!(Cli::try_parse_from(args).unwrap().command, Some(Cmd::Playback(PlaybackCmd::Sleep { time: Some(ref t), fade: Some(ref f) })) if t == "30m" && f == "5m"), "{args:?}");
    }
    assert!(matches!(Cli::try_parse_from(["sonostune", "sleep", "30m"]).unwrap().command, Some(Cmd::Playback(PlaybackCmd::Sleep { fade: None, .. }))));
    assert!(Cli::try_parse_from(["sonostune", "sleep", "30m", "--fade"]).is_err(), "--fade needs a length");
    assert_eq!(sleep_fade_time(Some("30m")).unwrap(), Duration::from_secs(1800));
    for none in [None, Some("off")] {
        let e = sleep_fade_time(none).unwrap_err().to_string();
        assert!(e.contains("sonostune sleep 30m --fade 5m"), "{e}");
    }
    assert!(sleep_fade_time(Some("soon")).is_err());
    // a soft alarm, and the command that brings it up
    let soft = |args: &[&str]| match Cli::try_parse_from(args).unwrap().command {
        Some(Cmd::More(MoreCmd::Alarm { action: Some(AlarmCmd::Add { soft, .. }) })) => soft,
        _ => panic!("not an alarm add"),
    };
    assert_eq!(soft(&["sonostune", "alarm", "add", "07:00", "--soft", "10m"]).as_deref(), Some("10m"));
    assert_eq!(soft(&["sonostune", "alarm", "add", "07:00"]), None);
    assert!(matches!(Cli::try_parse_from(["sonostune", "alarm", "soft"]).unwrap().command, Some(Cmd::More(MoreCmd::Alarm { action: Some(AlarmCmd::Soft) }))));
    assert!(matches!(Cli::try_parse_from(["sonostune", "auto"]).unwrap().command, Some(Cmd::More(MoreCmd::Auto { cmd: None }))));
    assert!(matches!(Cli::try_parse_from(["sonostune", "auto", "list"]).unwrap().command, Some(Cmd::More(MoreCmd::Auto { cmd: Some(AutoCmd::List) }))));
    assert!(matches!(Cli::try_parse_from(["sonostune", "auto", "remove", "2"]).unwrap().command, Some(Cmd::More(MoreCmd::Auto { cmd: Some(AutoCmd::Remove { ref number }) })) if number == "2"));
    let c = Cli::try_parse_from(["sonostune", "auto", "add", "tv", "22:00-07:00", "Late"]).unwrap();
    assert!(matches!(c.command, Some(Cmd::More(MoreCmd::Auto { cmd: Some(AutoCmd::Add { ref rule }) })) if rule == &["tv", "22:00-07:00", "Late"]));
    let c = Cli::try_parse_from(["sonostune", "auto", "add", "any", "Movie night", "--room", "Den"]).unwrap();
    assert_eq!(c.room.as_deref(), Some("Den"), "--room after a rule is still the room");
    assert!(matches!(c.command, Some(Cmd::More(MoreCmd::Auto { cmd: Some(AutoCmd::Add { ref rule }) })) if rule == &["any", "Movie night"]));
    assert!(Cli::try_parse_from(["sonostune", "auto", "add"]).is_err(), "a rule needs words");
    let (stop, presses) = (AtomicBool::new(false), std::sync::atomic::AtomicU8::new(0));
    assert_eq!(stop_signal(&stop, &presses), Signal::Stopping);
    assert!(stop.load(Ordering::SeqCst), "the first signal sets the flag the loop watches");
    assert_eq!(stop_signal(&stop, &presses), Signal::Waiting);
    assert_eq!(stop_signal(&stop, &presses), Signal::Quit);
    for word in ["now", "pause", "resume", "next", "previous"] {
        assert!(Cli::try_parse_from(["sonostune", word]).is_ok(), "{word}");
    }
}

#[test]
fn favourites_and_playlists_parse_and_play_takes_one_thing_at_a_time() {
    use clap::CommandFactory;
    Cli::command().debug_assert();
    let p = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied()));
    assert!(matches!(p(&["favourites"]).unwrap().command, Some(Cmd::More(MoreCmd::Favourites))));
    assert!(matches!(p(&["playlists"]).unwrap().command, Some(Cmd::More(MoreCmd::Playlists { which: None, delete: false, yes: false }))));
    assert!(matches!(p(&["play", "--favourite", "Radio 2"]).unwrap().command, Some(Cmd::More(MoreCmd::Play { favourite: Some(ref f), file: None, yes: false, .. })) if f == "Radio 2"));
    assert!(matches!(p(&["play", "--playlist", "3", "--yes"]).unwrap().command, Some(Cmd::More(MoreCmd::Play { playlist: Some(ref f), yes: true, .. })) if f == "3"));
    assert!(matches!(p(&["play", "song.flac"]).unwrap().command, Some(Cmd::More(MoreCmd::Play { file: Some(_), favourite: None, playlist: None, .. }))));
    assert!(p(&["play"]).is_err(), "play needs something to play");
    assert!(p(&["play", "song.flac", "--favourite", "1"]).is_err());
    assert!(p(&["play", "--favourite", "1", "--playlist", "2"]).is_err());
    assert!(p(&["play", "--favourite", "1", "--shuffle"]).is_err());
    assert!(p(&["play", "--favourite", "1", "--queue"]).is_err());
}

#[test]
fn a_favourite_or_playlist_can_be_added_or_put_next_but_not_both_or_with_what_does_not_fit() {
    let p = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied()));
    assert!(matches!(p(&["play", "--favourite", "2", "--add"]).unwrap().command, Some(Cmd::More(MoreCmd::Play { favourite: Some(_), add: true, next: false, .. }))));
    assert!(matches!(p(&["play", "--playlist", "Friday", "--next"]).unwrap().command, Some(Cmd::More(MoreCmd::Play { playlist: Some(_), add: false, next: true, .. }))));
    assert!(p(&["play", "--favourite", "1", "--add", "--next"]).is_err(), "the end or next, not both");
    assert!(p(&["play", "--favourite", "1", "--next", "--queue"]).is_err());
    assert!(p(&["play", "--favourite", "1", "--next", "--yes"]).is_err(), "nothing is replaced, so nothing is confirmed");
    assert!(p(&["play", "--favourite", "1", "--next", "--shuffle"]).is_err());
    assert!(p(&["play", "--favourite", "1", "--add", "--queue"]).is_err());
    assert_eq!(super::library_cmd::queue_place(true, false), Some(crate::app::favourites::Place::End));
    assert_eq!(super::library_cmd::queue_place(false, true), Some(crate::app::favourites::Place::Next));
    assert_eq!(super::library_cmd::queue_place(false, false), None);
}

#[test]
fn the_list_of_favourites_is_numbered_and_says_what_each_is() {
    use crate::domain::library::Kind;
    let e = |title: &str, kind, service: &str| Entry { title: title.into(), kind, service: service.into(), ..Default::default() };
    let t = library_table(&[e("Radio 2", Kind::Radio, "TuneIn"), e("Today's Top Hits", Kind::Playlist, ""), e("Kind of Blue", Kind::Album, "Spotify")], true);
    let lines: Vec<&str> = t.lines().collect();
    assert_eq!(lines[0], "  1  radio     Radio 2           TuneIn");
    assert_eq!(lines[1], "  2  playlist  Today's Top Hits");
    assert_eq!(lines[2], "  3  album     Kind of Blue      Spotify");
    assert!(t.contains("sonostune play --favourite 1") && t.contains(&format!("--favourite {}", crate::app::regroup::shell_word("Radio 2"))), "{t}");
    let none = library_table(&[], false);
    let none_fav = library_table(&[], true);
    assert!(none_fav.contains("favourites yet") && none_fav.contains("sonostune favourites") && !none.contains("favourites"), "{none_fav}");
    crate::i18n::tests::in_language("xx", || {
        assert!(library_table(&[], true).starts_with("xx: ") && library_table(&[], false).starts_with("xx: "));
    });
    assert!(none.contains("Sonos app") && none.contains("sonostune playlists"), "{none}");
    // ten or more: the numbers line up on the right
    let many: Vec<Entry> = (0..10).map(|i| e(&format!("S{i}"), Kind::Radio, "")).collect();
    let t = library_table(&many, true);
    assert!(t.lines().next().unwrap().starts_with("   1  ") && t.lines().nth(9).unwrap().starts_with("  10  "), "{t}");
}

#[test]
fn deleting_a_playlist_is_an_option_so_a_playlist_called_delete_is_still_a_playlist() {
    let p = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied()));
    let playlists = |args: &[&str]| match p(args).unwrap().command {
        Some(Cmd::More(MoreCmd::Playlists { which, delete, yes })) => (which, delete, yes),
        _ => panic!("not the playlists command"),
    };
    assert_eq!(playlists(&["playlists", "Friday", "--delete"]), (Some("Friday".into()), true, false));
    assert_eq!(playlists(&["playlists", "2", "--delete", "--yes"]), (Some("2".into()), true, true));
    assert_eq!(playlists(&["playlists", "Friday", "--delete", "-y"]), (Some("Friday".into()), true, true));
    // the words delete and rename are names of playlists, the way they always were
    assert_eq!(playlists(&["playlists", "delete"]), (Some("delete".into()), false, false));
    assert_eq!(playlists(&["playlists", "rename"]), (Some("rename".into()), false, false));
    assert_eq!(playlists(&["playlists", "delete", "--delete"]), (Some("delete".into()), true, false));
    // a delete needs a playlist, and --yes needs a delete
    assert!(p(&["playlists", "--delete"]).is_err());
    assert!(p(&["playlists", "Friday", "--yes"]).is_err());
    assert!(p(&["playlists", "--yes"]).is_err());
}

#[test]
fn a_playlist_can_be_named_to_see_its_songs_and_what_is_shown_is_numbered_with_a_note_for_a_part() {
    use crate::app::inside::{Cut, Inside, Song};
    let p = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied()));
    assert!(matches!(p(&["playlists", "Friday"]).unwrap().command, Some(Cmd::More(MoreCmd::Playlists { which: Some(w), delete: false, yes: false })) if w == "Friday"));
    assert!(matches!(p(&["playlists", "2"]).unwrap().command, Some(Cmd::More(MoreCmd::Playlists { which: Some(w), delete: false, yes: false })) if w == "2"));
    assert!(p(&["playlists", "a", "b"]).is_err());
    let song = |n: usize, title: &str, artist: &str| Song { number: n, title: title.into(), artist: artist.into(), album: String::new() };
    let mut inside = Inside { id: "SQ:5".into(), title: "Friday".into(), songs: vec![song(1, "Blue Monday", "New Order"), song(2, "Heroes", "")], total: Some(2), left_out: 0, more: false, cut: Cut::Limit };
    let t = inside_table(&inside);
    let lines: Vec<&str> = t.lines().collect();
    assert_eq!(lines[0], "2 songs in \"Friday\":");
    assert_eq!(lines[2], "  1  Blue Monday  New Order");
    assert_eq!(lines[3], "  2  Heroes");
    assert_eq!(lines.len(), 4, "{t}");
    inside.total = Some(640);
    inside.more = true;
    let t = inside_table(&inside);
    assert!(t.contains("Showing the first 2 of 640 songs"), "{t}");
    // an empty playlist says so and what to do
    inside.songs.clear();
    // (no songs but the speaker says there are 640 is not an empty playlist)
    assert!(!inside_table(&inside).contains("has no songs in it") && inside_table(&inside).contains("640"), "{}", inside_table(&inside));
    inside.more = false;
    inside.total = Some(0);
    assert!(inside_table(&inside).contains("has no songs in it") && inside_table(&inside).contains("Sonos app"));
    crate::i18n::tests::in_language("xx", || {
        inside.songs = vec![song(1, "A", "B")];
        assert!(inside_table(&inside).starts_with("xx: "), "{}", inside_table(&inside));
    });
}

#[test]
fn the_play_hint_for_a_favourite_parses_back_to_that_favourite_whatever_its_name() {
    use crate::domain::library::Kind;
    let e = |title: &str| Entry { title: title.into(), kind: Kind::Radio, ..Default::default() };
    for title in ["Radio 2", "Today's Top Hits", "Say \"hi\"", "$HOME & more", "-Late Night", "--play", "-"] {
        for favourites in [true, false] {
            let t = library_table(&[e(title)], favourites);
            let line = commands_in(&t).into_iter().find(|l| !l.ends_with(" 1")).unwrap_or_else(|| panic!("no named command in {t}"));
            let cli = Cli::try_parse_from(shell_split(&line)).unwrap_or_else(|err| panic!("`{line}` does not parse: {err}"));
            let Some(Cmd::More(MoreCmd::Play { favourite, playlist, .. })) = cli.command else { panic!("`{line}` is not play") };
            assert_eq!(favourite.or(playlist), Some(crate::domain::shell::as_pasted(title)), "{line}");
        }
    }
}

/// A speaker's library that finds nothing: enough to reach the messages that print a command.
struct Unsearchable(crate::domain::musicserver::Server);

impl crate::app::ports::MediaServer for Unsearchable {
    fn server(&self) -> &crate::domain::musicserver::Server {
        &self.0
    }
    fn browse(&self, _: &str, _: usize, _: usize) -> crate::R<crate::domain::musicserver::Listing> {
        Ok(Default::default())
    }
    fn search_id(&self, id: &str, words: &str) -> Option<Result<String, crate::domain::speakerlib::Cant>> {
        Some(crate::domain::speakerlib::search_id(id, words))
    }
}

#[test]
fn every_library_command_in_a_message_or_the_server_list_parses_back_to_that_server() {
    use crate::app::speakerlib::{guarded, too_much};
    for name in ["-Music", "--play", "Dad's NAS", r#"The "$HOME" & co"#, "Sonos library on Living Room", "NAS"] {
        let server = crate::domain::musicserver::Server { name: name.into(), address: "192.0.2.50:8200".into(), id: "sonos-library:RINCON_1".into(), control: "/c".into(), service: "urn:schemas-upnp-org:service:ContentDirectory:1".into() };
        let lib = || Unsearchable(server.clone());
        // what is printed, and the path and the search its command must come back with
        let said = [
            (too_much(&server, "0").to_string(), Some("3"), Some("abbey")),
            (too_much(&server, "A:TRACKS").to_string(), Some("6"), Some("abbey")),
            (too_much(&server, "A:ALBUM:abbey").to_string(), None, None),
            (music::look_for(&lib(), None, Some("A:ALBUM"), " ").err().unwrap().to_string(), Some("Albums"), Some("abbey")),
            (music::look_for(&lib(), None, None, "x").err().unwrap().to_string(), Some("Albums"), Some("abbey")),
            (music::look_for(&lib(), None, Some("A:ALBUM:x"), "y").err().unwrap().to_string(), Some("Albums"), Some("abbey")),
            (guarded(Box::new(lib())).browse("R:0/0/1", 0, 1).err().unwrap().to_string(), None, None),
            (servers_table(std::slice::from_ref(&server)), None, None),
        ];
        for (text, path, search) in said {
            let line = commands_in(&text).pop().unwrap_or_else(|| panic!("no command in: {text}"));
            let cli = Cli::try_parse_from(shell_split(&line)).unwrap_or_else(|e| panic!("`{line}` does not parse: {e}"));
            let Some(Cmd::More(MoreCmd::Library { server: Some(s), path: p, search: w, play: false, add: false, .. })) = cli.command else { panic!("`{line}` is not a plain library command") };
            assert_eq!((s.as_str(), p.as_deref(), w.as_deref()), (crate::domain::shell::as_pasted(name).as_str(), path, search), "{line}");
        }
    }
}

#[test]
fn a_printed_library_command_with_a_name_or_id_that_starts_with_a_dash_is_not_read_as_an_option() {
    use crate::domain::musicserver::{Folder, FolderKind, Track};
    let server = crate::domain::musicserver::Server { name: "-Dad's NAS".into(), address: "192.0.2.50:8200".into(), id: "uuid:-1".into(), control: "/c".into(), service: "urn:schemas-upnp-org:service:ContentDirectory:1".into() };
    let folder = |id: &str| Node::Folder(Folder { id: id.into(), title: "Blue".into(), kind: FolderKind::Album, count: Some(4), art: None });
    let track = |id: &str| Node::Track(Track { id: id.into(), title: "One".into(), ..Default::default() });
    let listing = |nodes: Vec<Node>| music::View::Folder { id: "-f".into(), title: "Group".into(), children: music::Children { total: nodes.len(), nodes, ..Default::default() } };
    let song = || music::View::Song(Track { id: "-9".into(), title: "One".into(), ..Default::default() });
    // each listing, and the (path, id) every command it prints must come back as
    type Back<'a> = (Option<&'a str>, Option<&'a str>);
    let mut texts: Vec<(String, Vec<Back>)> = vec![
        (music_table(&server, "-Music/Blue", &listing(vec![folder("-5")])), vec![(Some("-Music/Blue/1"), None), (Some("-Music/Blue"), None)]),
        (music_table(&server, "", &listing(vec![folder("-5")])), vec![(Some("1"), None)]),
        (music_table(&server, "-Music", &song()), vec![(Some("-Music"), None)]),
        (music_table(&server, "", &song()), vec![(None, Some("-9"))]),
    ];
    let search_server = crate::domain::musicserver::Server { name: "Sonos library on Den".into(), id: "sonos-library:RINCON_1".into(), ..server.clone() };
    texts.push((music_table(&search_server, "", &music::View::Folder { id: "A:ALBUM:abbey".into(), title: "x".into(), children: music::Children { nodes: vec![track("-7")], total: 1, ..Default::default() } }), vec![(None, Some("-7"))]));
    let mut parsed = 0;
    for (text, allowed) in texts {
        for line in commands_in(&text) {
            let cli = Cli::try_parse_from(shell_split(&line)).unwrap_or_else(|e| panic!("`{line}` does not parse: {e}\n{text}"));
            let Some(Cmd::More(MoreCmd::Library { server: Some(s), path, id, .. })) = cli.command else { panic!("`{line}` is not a library command") };
            assert!(s == "-Dad's NAS" || s == "Sonos library on Den", "{line}: {s}");
            assert!(allowed.contains(&(path.as_deref(), id.as_deref())), "{line} came back as {path:?} {id:?}");
            parsed += 1;
        }
    }
    assert!(parsed >= 7, "{parsed} commands were checked");
}

#[test]
fn alarm_edit_and_snooze_parse() {
    let p = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied())).map(|c| c.command);
    match p(&["alarm", "edit", "14", "07:45", "--days", "weekdays", "--volume", "-3", "--length", "45m", "--in", "Kitchen"]).unwrap() {
        Some(Cmd::More(MoreCmd::Alarm { action: Some(AlarmCmd::Edit { id, time, days, volume, length, in_room, play, chime, soft, no_soft, with, no_with }) })) => {
            assert_eq!((id.as_str(), time.as_deref(), days.as_deref(), volume.as_deref(), length.as_deref(), in_room.as_deref()), ("14", Some("07:45"), Some("weekdays"), Some("-3"), Some("45m"), Some("Kitchen")));
            assert!(play.is_none() && !chime && soft.is_none() && !no_soft && with.is_empty() && !no_with);
        }
        _ => panic!("not an edit"),
    }
    // only the number: nothing is named, and the use case says so
    assert!(matches!(p(&["alarm", "edit", "14"]).unwrap(), Some(Cmd::More(MoreCmd::Alarm { action: Some(AlarmCmd::Edit { time: None, .. }) }))));
    match p(&["alarm", "edit", "14", "--with", "Kitchen,", "Office"]).unwrap() {
        Some(Cmd::More(MoreCmd::Alarm { action: Some(AlarmCmd::Edit { with, .. }) })) => assert_eq!(with, ["Kitchen,", "Office"]),
        _ => panic!("not an edit"),
    }
    for bad in [&["alarm", "edit"][..], &["alarm", "edit", "1", "--play", "A", "--chime"], &["alarm", "edit", "1", "--soft", "5m", "--no-soft"], &["alarm", "edit", "1", "--with", "A", "--no-with"], &["alarm", "edit", "1", "--link", "x"]] {
        assert!(p(bad).is_err(), "{bad:?}");
    }
    assert!(matches!(p(&["alarm", "snooze"]).unwrap(), Some(Cmd::More(MoreCmd::Alarm { action: Some(AlarmCmd::Snooze { length: None }) }))));
    assert!(matches!(p(&["alarm", "snooze", "5m"]).unwrap(), Some(Cmd::More(MoreCmd::Alarm { action: Some(AlarmCmd::Snooze { length: Some(ref l) }) })) if l == "5m"));
    assert!(p(&["alarm", "snooze", "5m", "6m"]).is_err());
}

#[test]
fn alarm_commands_parse() {
    use clap::CommandFactory;
    Cli::command().debug_assert();
    let p = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied())).unwrap().command;
    assert!(matches!(p(&["alarm"]), Some(Cmd::More(MoreCmd::Alarm { action: None }))));
    assert!(matches!(p(&["alarm", "list"]), Some(Cmd::More(MoreCmd::Alarm { action: Some(AlarmCmd::List) }))));
    match p(&["alarm", "add", "07:30"]) {
        Some(Cmd::More(MoreCmd::Alarm { action: Some(AlarmCmd::Add { time, days, volume, .. }) })) => assert_eq!((time.as_str(), days.as_str(), volume.as_str()), ("07:30", "once", "20")),
        _ => panic!("not an add"),
    }
    match p(&["--room", "Kitchen", "alarm", "add", "6:45", "--days", "mon,wed", "--volume", "-3"]) {
        Some(Cmd::More(MoreCmd::Alarm { action: Some(AlarmCmd::Add { time, days, volume, .. }) })) => assert_eq!((time.as_str(), days.as_str(), volume.as_str()), ("6:45", "mon,wed", "-3"), "-3 reaches our own message"),
        _ => panic!("not an add"),
    }
    match p(&["alarm", "add", "07:30", "--play", "Morning radio"]) {
        Some(Cmd::More(MoreCmd::Alarm { action: Some(AlarmCmd::Add { play, .. }) })) => assert_eq!(play.as_deref(), Some("Morning radio")),
        _ => panic!("not an add"),
    }
    for bad in [&["alarm", "add", "7:00", "--play"][..], &["alarm", "add", "7:00", "--playlist", "Rise"], &["alarm", "add", "7:00", "--link", "http://x.example/"]] {
        assert!(Cli::try_parse_from(std::iter::once("sonostune").chain(bad.iter().copied())).is_err(), "{bad:?}");
    }
    assert!(matches!(p(&["alarm", "on", "14"]), Some(Cmd::More(MoreCmd::Alarm { action: Some(AlarmCmd::On { ref id }) })) if id == "14"));
    assert!(matches!(p(&["alarm", "off", "14"]), Some(Cmd::More(MoreCmd::Alarm { action: Some(AlarmCmd::Off { .. }) }))));
    assert!(matches!(p(&["alarm", "remove", "14"]), Some(Cmd::More(MoreCmd::Alarm { action: Some(AlarmCmd::Remove { .. }) }))));
    for bad in [&["alarm", "add"][..], &["alarm", "on"], &["alarm", "remove"], &["alarm", "wake"]] {
        assert!(Cli::try_parse_from(std::iter::once("sonostune").chain(bad.iter().copied())).is_err(), "{bad:?}");
    }
}

#[test]
fn the_alarm_list_reads_as_a_table() {
    use crate::domain::alarm::{Alarm, Recurrence, TimeOfDay};
    let mk = |id: &str, h, on: bool, days: Recurrence, room: Option<&str>| alarms::Row {
        alarm: Alarm { id: id.into(), ..Alarm::new(TimeOfDay { hour: h, minute: 30 }, &days, "RINCON_A", 25).with_enabled(on) },
        room: room.map(Into::into),
        with: Vec::new(),
        soft: None,
    };
    let l = alarms::Listing {
        rows: vec![mk("4", 7, true, Recurrence::Weekdays, None), mk("12", 9, false, Recurrence::Once, Some("Kitchen"))],
        unreadable: 0,
        rooms: Vec::new(),
        ringing: None,
    };
    let want = [
        "   4  on   07:30  Mon to Fri  the Sonos chime, volume 25",
        "  12  off  09:30  Once        the Sonos chime, volume 25   in Kitchen",
        "",
        "  Times are the speaker's own clock. Change one with: sonostune alarm on|off|remove <number>",
        "",
    ];
    assert_eq!(alarm_table(&l), want.join("\n"));
}

#[test]
fn the_alarm_list_says_which_other_rooms_an_alarm_rings_in() {
    use crate::domain::alarm::{Alarm, Recurrence, TimeOfDay};
    let base = Alarm { id: "4".into(), ..Alarm::new(TimeOfDay { hour: 7, minute: 0 }, &Recurrence::Weekdays, "RINCON_A", 25) };
    let named = alarms::Row { alarm: base.with_linked(true), room: None, with: vec!["Kitchen".into(), "Office".into()], soft: None };
    let app = alarms::Row { alarm: base.with_linked(true), room: None, with: Vec::new(), soft: None };
    let plain = alarms::Row { alarm: base.clone(), room: None, with: Vec::new(), soft: None };
    let table = |row: alarms::Row| alarm_table(&alarms::Listing { rows: vec![row], unreadable: 0, rooms: vec![], ringing: None });
    assert!(table(named).contains("the Sonos chime, volume 25   also in Kitchen and Office\n"), "named rooms");
    assert!(table(app).contains("the Sonos chime, volume 25   also in the rooms grouped with it\n"), "the switch alone");
    assert!(table(plain).contains("the Sonos chime, volume 25\n"), "nothing said when it rings in its own room");
}

#[test]
fn an_empty_list_says_how_to_add_one_and_unreadable_ones_are_counted() {
    let t = alarm_table(&alarms::Listing::default());
    assert_eq!(t, "No alarms.\nAdd one with: sonostune alarm add 07:30 --days weekdays\n");
    let t = alarm_table(&alarms::Listing { rows: vec![], unreadable: 2, rooms: vec![], ringing: None });
    assert!(t.contains("2 alarms couldn't be read here. Use the Sonos app to see them."), "{t}");
    let t = alarm_table(&alarms::Listing { rows: vec![], unreadable: 1, rooms: vec![], ringing: None });
    assert!(t.contains("1 alarm couldn't be read here. Use the Sonos app to see it."), "{t}");
}

#[test]
fn queue_commands_parse_and_numbers_are_read_before_the_speaker_is_asked() {
    use clap::CommandFactory;
    Cli::command().debug_assert();
    let plan = |args: &[&str]| -> R<QueuePlan> {
        match Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied())).unwrap().command {
            Some(Cmd::More(MoreCmd::Queue { action })) => queue_plan(action.unwrap_or(QueueCmd::List)),
            _ => panic!("not a queue command"),
        }
    };
    assert_eq!(plan(&["queue"]).unwrap(), QueuePlan::List);
    assert_eq!(plan(&["queue", "list"]).unwrap(), QueuePlan::List);
    assert_eq!(plan(&["queue", "play", "4"]).unwrap(), QueuePlan::Play(4));
    assert_eq!(plan(&["queue", "remove", "4"]).unwrap(), QueuePlan::Remove { block: Block { first: 4, last: 4 }, yes: false, expect: None });
    assert_eq!(plan(&["queue", "remove", "4-6"]).unwrap(), QueuePlan::Remove { block: Block { first: 4, last: 6 }, yes: false, expect: None });
    assert_eq!(plan(&["queue", "move", "5", "to", "2"]).unwrap(), QueuePlan::Move { from: 5, to: 2, yes: false, expect: None });
    assert_eq!(plan(&["queue", "move", "5", "2"]).unwrap(), QueuePlan::Move { from: 5, to: 2, yes: false, expect: None });
    assert_eq!(plan(&["queue", "remove", "4", "--yes", "--expect", "So What"]).unwrap(), QueuePlan::Remove { block: Block { first: 4, last: 4 }, yes: true, expect: Some("So What".into()) });
    assert_eq!(plan(&["queue", "move", "5", "to", "2", "--yes", "--expect", "Blue"]).unwrap(), QueuePlan::Move { from: 5, to: 2, yes: true, expect: Some("Blue".into()) });
    assert!(Cli::try_parse_from(["sonostune", "queue", "remove", "4", "--expect", "x"]).is_err(), "--expect goes with --yes");
    assert_eq!(plan(&["queue", "clear"]).unwrap(), QueuePlan::Clear { yes: false });
    assert_eq!(plan(&["queue", "clear", "--yes"]).unwrap(), QueuePlan::Clear { yes: true });
    assert_eq!(plan(&["queue", "save", "Friday", "night"]).unwrap(), QueuePlan::Save { name: "Friday night".into(), yes: false });
    assert_eq!(plan(&["queue", "save", "Mix"]).unwrap(), QueuePlan::Save { name: "Mix".into(), yes: false });
    // our own sentence for a number that can't be a track, not clap's
    assert!(plan(&["queue", "play", "-2"]).unwrap_err().to_string().contains("Couldn't read \"-2\""));
    assert!(plan(&["queue", "play", "0"]).unwrap_err().to_string().starts_with("Track numbers start at 1"));
    assert!(plan(&["queue", "remove", "5-3"]).unwrap_err().to_string().contains("like 3-5"));
    assert!(plan(&["queue", "move", "5", "into", "2"]).unwrap_err().to_string().contains("queue move 5 to 2"));
    assert!(plan(&["queue", "save", " "]).unwrap_err().to_string().contains("Give the playlist a name"));
    for bad in [&["queue", "play"][..], &["queue", "remove"], &["queue", "move", "5"], &["queue", "save"], &["queue", "juggle"]] {
        assert!(Cli::try_parse_from(std::iter::once("sonostune").chain(bad.iter().copied())).is_err(), "{bad:?}");
    }
    let c = Cli::try_parse_from(["sonostune", "queue", "play", "3", "--room", "Den"]).unwrap();
    assert_eq!(c.room.as_deref(), Some("Den"), "--room after the number is still the room");
}

#[test]
fn the_queue_reads_as_a_numbered_list_with_the_playing_track_marked() {
    use crate::domain::tracklist::TrackInfo;
    let t = |title: &str, artist: &str, secs: u64| TrackInfo { title: title.into(), artist: artist.into(), duration: (secs > 0).then(|| Duration::from_secs(secs)), ..Default::default() };
    let mut tracks: Vec<TrackInfo> = (0..9).map(|i| t(&format!("Song {i}"), "", 0)).collect();
    tracks.push(t("So What", "Miles Davis", 562));
    let s = Snapshot { room: "Kitchen".into(), tracks, update_id: 1, current: Some(10) };
    let out = queue_table(&s);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], "  Queue in Kitchen: 10 tracks");
    assert_eq!(lines[2], "   1  Song 0");
    assert_eq!(lines[11], "> 10  Miles Davis - So What  9:22");
    assert!(out.contains("> is playing.") && out.contains("sonostune queue play"), "{out}");
    let quiet = queue_table(&Snapshot { current: None, ..s.clone() });
    assert!(!quiet.contains("> is playing") && !quiet.lines().any(|l| l.starts_with('>')), "{quiet}");
    let empty = queue_table(&Snapshot { room: "Kitchen".into(), ..Default::default() });
    assert_eq!(empty, "The queue in Kitchen is empty.\nPut songs in it with: sonostune play <folder> --queue\n");
}

#[test]
fn pause_and_resume_everywhere_parse_and_there_is_no_tv_option() {
    let parse = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied())).map(|c| c.command.unwrap());
    assert!(matches!(parse(&["pause"]).unwrap(), Cmd::Playback(PlaybackCmd::Pause { all: false })));
    assert!(matches!(parse(&["pause", "--all"]).unwrap(), Cmd::Playback(PlaybackCmd::Pause { all: true })));
    assert!(matches!(parse(&["resume", "--all"]).unwrap(), Cmd::Playback(PlaybackCmd::Resume { all: true })));
    assert!(parse(&["pause", "--all", "--tv"]).is_err(), "a TV can't be paused, so there is no option for it");
}

#[test]
fn everywhere_with_a_room_is_refused_before_anything_is_searched_for() {
    for which in [pause_all::Which::Pause, pause_all::Which::Resume] {
        let e = everywhere(Some("Den"), which).unwrap_err().to_string();
        assert!(e.contains("--all") && e.contains("--room") && e.contains("Leave one of them out"), "{e}");
    }

}

#[test]
fn the_commands_that_interrupt_music_take_anyway() {
    let parse = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied())).map(|c| c.command);
    assert!(matches!(parse(&["line-in", "--anyway"]).unwrap(), Some(Cmd::Sound(SoundCmd::LineIn { anyway: true, .. }))));
    assert!(matches!(parse(&["line-in"]).unwrap(), Some(Cmd::Sound(SoundCmd::LineIn { anyway: false, .. }))));
    assert!(matches!(parse(&["move", "Kitchen", "--anyway"]).unwrap(), Some(Cmd::Playback(PlaybackCmd::Move { anyway: true, .. }))));
    assert!(matches!(parse(&["say", "hi", "--anyway"]).unwrap(), Some(Cmd::More(MoreCmd::Say { anyway: true, .. }))));
    assert!(matches!(parse(&["announce", "bell.mp3", "--anyway"]).unwrap(), Some(Cmd::More(MoreCmd::Announce { anyway: true, .. }))));
    assert!(matches!(parse(&["say", "hi"]).unwrap(), Some(Cmd::More(MoreCmd::Say { anyway: false, .. }))));
    #[cfg(feature = "measure")]
    {
        assert!(matches!(parse(&["measure", "--anyway"]).unwrap(), Some(Cmd::Measure(MeasureCmd::Measure { anyway: true, .. }))));
        assert!(matches!(parse(&["sub-helper", "--anyway"]).unwrap(), Some(Cmd::Measure(MeasureCmd::SubHelper { anyway: true, .. }))));
    }
    assert!(parse(&["tv", "--anyway"]).is_err(), "only the commands that interrupt music have it");
}

fn found(room: &str) -> CantPutBack {
    CantPutBack { room: room.into(), session: crate::domain::Session::SpotifyApp, moving: false }
}

#[test]
fn a_session_that_cant_be_put_back_is_asked_about_and_a_no_changes_nothing() {
    let (yes, no) = (&mut std::io::Cursor::new("y\n"), &mut std::io::Cursor::new("n\n"));
    assert!(go_on_from(&[], false, false, no).unwrap(), "nothing to ask about");
    assert!(go_on_from(&[found("Den")], true, false, no).unwrap(), "--anyway says yes up front, even with no one to ask");
    assert!(go_on_from(&[found("Den")], false, true, yes).unwrap());
    assert!(!go_on_from(&[found("Den")], false, true, no).unwrap(), "no: the caller changes nothing");
    // every room is asked about, and one no is enough
    let mut answers = std::io::Cursor::new("y\nn\n");
    assert!(!go_on_from(&[found("Den"), found("Kitchen")], false, true, &mut answers).unwrap());
}

#[test]
fn without_anyone_to_ask_it_is_an_error_with_its_own_code_and_nothing_changes() {
    let e = go_on_from(&[found("Den")], false, false, &mut std::io::Cursor::new("y\n")).unwrap_err();
    assert_eq!(code_of(&*e), Code::CantPutBack);
    assert!(e.to_string().contains("--anyway") && e.to_string().contains("nothing was changed"), "{e}");
    let line = json::error_from(code_of(&*e), &e.to_string());
    let v: serde_json::Value = serde_json::from_str(&line).unwrap();
    assert_eq!(v["error"]["code"], "cant_put_back");
    assert!(v["error"]["what_to_do"].as_str().is_some_and(|w| w.contains("--anyway")), "{line}");
}

#[test]
fn every_room_that_plays_a_session_is_named_when_nobody_can_be_asked() {
    let e = go_on_from(&[found("Den"), found("Kitchen")], false, false, &mut std::io::Cursor::new("")).unwrap_err();
    assert_eq!(code_of(&*e), Code::CantPutBack);
    let said = e.to_string();
    assert!(said.contains("Spotify in Den and Spotify in Kitchen") && said.contains("--anyway"), "{said}");
}

/// The words of a shell line: split on blanks, double quotes group, a `#` outside quotes starts a comment.
fn shell_words(line: &str) -> Vec<String> {
    let (mut words, mut word, mut quoted, mut any) = (Vec::new(), String::new(), false, false);
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            '#' if !quoted && !any && word.is_empty() => break,
            c if c.is_whitespace() && !quoted => {
                if any || !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                    any = false;
                }
            }
            c => word.push(c),
        }
    }
    if any || !word.is_empty() {
        words.push(word);
    }
    words
}

/// Every `sonostune ...` line in the code blocks of a document, as the words after the program name.
fn example_commands(doc: &str) -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    let mut in_block = false;
    for line in doc.lines() {
        if line.trim_start().starts_with("```") {
            in_block = !in_block;
            continue;
        }
        let Some(rest) = line.trim_start().strip_prefix("sonostune ").filter(|_| in_block) else { continue };
        let words = shell_words(rest);
        // a line that is a pattern to fill in (SERVER, <room>) or says "..." is not a command to run
        if words.iter().any(|w| w.contains(['<', '>', '[', ']', '|', '…']) || w == "..." || w.chars().all(|c| c.is_ascii_uppercase())) {
            continue;
        }
        out.push((line.trim().to_string(), words));
    }
    out
}

#[test]
fn every_library_example_in_the_music_docs_is_one_the_parser_takes() {
    let mut checked = 0;
    for (line, words) in example_commands(include_str!("../../../docs/music.md")) {
        if words.first().is_none_or(|w| w != "library") {
            continue;
        }
        let args = std::iter::once("sonostune".to_string()).chain(words.iter().cloned());
        if let Err(e) = Cli::try_parse_from(args) {
            panic!("docs/music.md: `{line}` does not parse: {e}");
        }
        checked += 1;
    }
    assert!(checked >= 10, "the examples were found: {checked}");
}

#[test]
fn a_path_in_the_docs_is_one_argument_and_a_split_one_is_refused() {
    assert!(Cli::try_parse_from(["sonostune", "library", "1", "Albums/3", "--add"]).is_ok());
    assert!(Cli::try_parse_from(["sonostune", "library", "1", "Albums", "3", "--add"]).is_err());
    assert_eq!(shell_words("library 1 Albums --search \"abbey road\"   # only"), ["library", "1", "Albums", "--search", "abbey road"]);
}

/// The words of a command line the way a shell reads it: single quotes keep everything (Mac, Linux), double quotes
/// keep everything but `\"` and `\\` (Windows), a backslash outside quotes takes the next character as it is.
fn shell_split(line: &str) -> Vec<String> {
    let (mut words, mut word, mut any) = (Vec::new(), String::new(), false);
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                any = true;
                for q in chars.by_ref() {
                    if q == '\'' {
                        break;
                    }
                    word.push(q);
                }
            }
            '"' => {
                any = true;
                while let Some(q) = chars.next() {
                    match q {
                        '"' => break,
                        '\\' if matches!(chars.peek(), Some('"' | '\\')) => word.push(chars.next().unwrap()),
                        q => word.push(q),
                    }
                }
            }
            '\\' => {
                any = true;
                word.extend(chars.next());
            }
            c if c.is_whitespace() => {
                if any {
                    words.push(std::mem::take(&mut word));
                    any = false;
                }
            }
            c => {
                any = true;
                word.push(c);
            }
        }
    }
    if any {
        words.push(word);
    }
    words
}

/// Every `sonostune ...` a text tells a person to type: from the program name up to the next gap of two spaces.
fn commands_in(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut rest = line;
        while let Some(at) = rest.find("sonostune ") {
            let cmd = &rest[at..];
            let end = cmd.find("  ").unwrap_or(cmd.len());
            out.push(cmd[..end].trim().to_string());
            rest = &cmd[end..];
        }
    }
    out
}

#[test]
fn shell_split_reads_single_and_double_quotes_and_the_quote_trick() {
    assert_eq!(shell_split("a 'b c' \"d e\" f"), ["a", "b c", "d e", "f"]);
    assert_eq!(shell_split(r"'Dad'\''s NAS'"), ["Dad's NAS"]);
    assert_eq!(shell_split(r#""say \"hi\" $x""#), [r#"say "hi" $x"#]);
    assert_eq!(shell_split("'' x"), ["", "x"]);
}

#[test]
fn a_library_hint_never_offers_to_play_what_the_speaker_refuses_as_too_much() {
    use crate::domain::musicserver::{Folder, FolderKind};
    let server = crate::domain::musicserver::Server { name: "Sonos library on Den".into(), address: "192.0.2.10:1400".into(), id: "sonos-library:RINCON_1".into(), control: "/MediaServer/ContentDirectory/Control".into(), service: "urn:schemas-upnp-org:service:ContentDirectory:1".into() };
    let album = |id: &str, title: &str| Node::Folder(Folder { id: id.into(), title: title.into(), kind: FolderKind::Album, count: Some(4), art: None });
    let list = |id: &str, title: &str| music::View::Folder { id: id.into(), title: title.into(), children: music::Children { nodes: vec![album("A:ALBUM/Blue", "Blue")], total: 1, ..Default::default() } };
    for (id, path) in [("A:ALBUM", "Albums"), ("A:ARTIST", "Artists"), ("A:ALBUM", "Albums/")] {
        let t = music_table(&server, path, &list(id, "Group"));
        assert!(!t.contains("--play") && !t.contains("--add"), "a whole group is too much to play: {t}");
        assert!(t.contains("Open one with"), "{t}");
    }
    let t = music_table(&server, "Albums/Blue", &list("A:ALBUM/Blue", "Blue"));
    assert!(t.contains("Play all of this") && t.contains("--play"), "one album can be played: {t}");
    // a server on the network has no such rule: its top folder is playable by its name
    let nas = crate::app::fakes::FakeMediaServer::new("NAS").info();
    assert!(music_table(&nas, "Albums", &list("A:ALBUM", "Albums")).contains("--play"));
}

#[test]
fn every_command_the_library_listings_print_is_one_the_program_takes_and_does_not_refuse() {
    use crate::app::fakes::{FakeMediaServer, FakeServers, FakeSpeaker};
    use crate::app::ports::Speaker;
    use crate::domain::musicserver::{Folder, FolderKind, Track};
    let player = FakeSpeaker::new().player().clone();
    // a name with every character a shell reads
    let nas = std::sync::Arc::new(FakeMediaServer::new(&crate::domain::shell::as_pasted("Dad's NAS & \"music\" $HOME")));
    nas.put("0", vec![Node::Folder(Folder { id: "a".into(), title: "It's \"Abbey\" Road".into(), kind: FolderKind::Album, count: Some(2), art: None }), Node::Track(Track { id: "t".into(), title: "Loose $one".into(), uri: "http://192.0.2.50:8200/1.mp3".into(), ..Default::default() })]);
    nas.put("a", vec![Node::Track(Track { id: "t1".into(), title: "One".into(), uri: "http://192.0.2.50:8200/2.mp3".into(), ..Default::default() })]);
    let net = FakeServers { list: vec![nas], fail: false };
    let lib = player.clone();
    let src = WithSpeaker::new(&net, Some(std::sync::Arc::new(move || crate::app::speakerlib::guarded(Box::new(crate::adapters::speakerlib::DemoLibrary::new(lib.clone()))))), "Den");
    let list = library_servers(&src).unwrap();
    let mut todo = commands_in(&servers_table(&list));
    for group in ["Albums", "Artists", "Songs", "Genres", "Playlists"] {
        todo.push(format!("sonostune library 1 {group}"));
        todo.push(format!("sonostune library 1 {group} --search a"));
    }
    let (mut seen, mut ran) = (std::collections::HashSet::new(), 0);
    while let Some(line) = todo.pop() {
        if !seen.insert(line.clone()) {
            continue;
        }
        let words = shell_split(&line);
        let cli = Cli::try_parse_from(&words).unwrap_or_else(|e| panic!("`{line}` does not parse: {e}"));
        let Some(Cmd::More(MoreCmd::Library { server: Some(query), path, id, search, play, add, .. })) = cli.command else { panic!("`{line}` is not a library command") };
        let server = music::pick_server(&list, &query).unwrap_or_else(|e| panic!("`{line}`: {e}"));
        let ms = src.open(server);
        if play || add {
            if let Err(e) = library_playable(&*ms, path.as_deref(), id.as_deref()) {
                panic!("`{line}` is printed but refused: {e}");
            }
        } else {
            let (text, _) = library_listing(server, &*ms, path.as_deref(), id.as_deref(), search.as_deref()).unwrap_or_else(|e| panic!("`{line}` is printed but fails: {e}"));
            todo.extend(commands_in(&text));
        }
        ran += 1;
    }
    assert!(ran >= 30 && seen.iter().any(|l| l.contains("--play")), "the crawl went deep enough: {ran} {seen:?}");
}

#[test]
fn a_word_in_a_printed_command_survives_a_shell_whatever_is_in_it() {
    for name in ["Albums", "Albums/3", "S://nas/m/1.mp3"] {
        assert_eq!(crate::app::regroup::quoted(name), name, "a plain word stays plain");
    }
    // (cmd.exe fills in %NAME%, so there it is quoted)
    let album = "A:ALBUM/Abbey%20Road";
    assert_eq!(crate::app::regroup::quoted(album), if cfg!(windows) { format!("\"{album}\"") } else { album.to_string() });
    for name in ["Living room", "Dad's NAS", "Say \"hi\"", "a&b", "$HOME", "x;y", "`id`", "", "a\\b"] {
        assert_eq!(shell_split(&crate::app::regroup::quoted(name)), [crate::domain::shell::as_pasted(name)], "{name:?} comes back as one word");
    }
}

#[test]
fn a_printed_command_with_a_name_that_starts_with_a_dash_is_read_back_by_clap() {
    use crate::app::regroup::{line, option, quoted, shell_word};
    let parse = |printed: &str| Cli::try_parse_from(shell_split(printed)).unwrap_or_else(|e| panic!("`{printed}` does not parse: {e}"));
    for name in ["-Den", "--Den", "-5", "Den", "Tom's Den", "$HOME", "-a b"] {
        // a room as an option, before and after the command word
        let cli = parse(&format!("sonostune {} status", option("--room", name)));
        assert_eq!(cli.room.as_deref(), Some(name), "--room {name:?}");
        let cli = parse(&format!("sonostune recover {}", option("--room", name)));
        assert_eq!(cli.room.as_deref(), Some(name), "recover --room {name:?}");
        // a room as the last word
        let cli = parse(&line(&format!("sonostune {} group", option("--room", "Kitchen")), name, "", shell_word));
        assert!(matches!(cli.command, Some(Cmd::Playback(PlaybackCmd::Group { rooms, .. })) if rooms == [name]), "group {name:?}");
        let cli = parse(&line("sonostune use", name, "", quoted));
        assert!(matches!(cli.command, Some(Cmd::Room(RoomCmd::Use { room })) if room == name), "use {name:?}");
        // a scene, with its flag before the name when the name starts with a dash
        let cli = parse(&line("sonostune scene run", name, "--anyway", quoted));
        assert!(matches!(cli.command, Some(Cmd::More(MoreCmd::Scene { cmd: Some(SceneCmd::Run { name: n, anyway: true, .. }) })) if n == name), "scene run {name:?}");
    }
}

#[test]
fn the_messages_that_print_commands_give_lines_clap_reads_for_a_room_with_a_dash() {
    use crate::app::regroup::join_hint;
    use crate::domain::Player;
    let p = |room: &str| Player { address: "192.0.2.9".into(), uuid: "U".into(), room: room.into() };
    // the room that was followed is named after a dash, and so is this one
    let hint = join_hint("-Office", &crate::app::regroup::Layout::Follows(p("-Kitchen")));
    let printed = hint.split("run: ").nth(1).unwrap();
    let cli = Cli::try_parse_from(shell_split(printed)).unwrap_or_else(|e| panic!("`{printed}` does not parse: {e}"));
    assert_eq!(cli.room.as_deref(), Some("-Office"));
    assert!(matches!(cli.command, Some(Cmd::Playback(PlaybackCmd::Group { rooms, .. })) if rooms == ["-Kitchen"]), "{printed}");
    // the list of rooms to pick from
    let said = pick_message(&[p("-Den"), Player { address: "192.0.2.8".into(), uuid: "V".into(), room: "Kitchen".into() }]);
    for printed in said.lines().filter(|l| l.trim_start().starts_with("sonostune ")) {
        Cli::try_parse_from(shell_split(printed)).unwrap_or_else(|e| panic!("`{printed}` does not parse: {e}"));
    }
    assert!(said.contains("sonostune use -- -Den") && said.contains("--room=-Den status"), "{said}");
}

#[test]
fn shuffle_repeat_and_crossfade_read_their_words_before_any_speaker_is_looked_for() {
    use crate::domain::playmode::{Change as C, Repeat};
    use transport::{playmode_change as read, Mode3};
    assert_eq!(read(Mode3::Shuffle, Some("on")).unwrap(), C::Shuffle(true));
    assert_eq!(read(Mode3::Shuffle, Some(" OFF ")).unwrap(), C::Shuffle(false));
    assert_eq!(read(Mode3::Crossfade, Some("yes")).unwrap(), C::Crossfade(true));
    assert_eq!(read(Mode3::Repeat, Some("all")).unwrap(), C::Repeat(Repeat::All));
    assert_eq!(read(Mode3::Repeat, Some("One")).unwrap(), C::Repeat(Repeat::One));
    assert_eq!(read(Mode3::Repeat, Some("off")).unwrap(), C::Repeat(Repeat::Off));
    // on and off mean nothing for repeat, and all or one mean nothing for shuffle
    let e = read(Mode3::Repeat, Some("on")).unwrap_err().to_string();
    assert!(e.contains("\"on\"") && e.contains("off, all or one") && e.contains("sonostune repeat all"), "{e}");
    // the command is a value of the message, not part of its text
    assert!(msg!("playmode-bad-repeat", word = "x", command = "COMMAND").contains("COMMAND"));
    let e = read(Mode3::Shuffle, Some("all")).unwrap_err().to_string();
    assert!(e.contains("\"all\"") && e.contains("sonostune shuffle on"), "{e}");
    let e = read(Mode3::Crossfade, Some("")).unwrap_err().to_string();
    assert!(e.contains("sonostune crossfade on"), "{e}");
}

#[test]
fn shuffle_repeat_and_crossfade_parse_with_or_without_a_word() {
    for (args, want) in [(&["shuffle"][..], None), (&["shuffle", "on"], Some("on")), (&["repeat", "one"], Some("one")), (&["crossfade", "off"], Some("off"))] {
        let mut all = vec!["sonostune"];
        all.extend_from_slice(args);
        let got = match Cli::try_parse_from(all).unwrap().command {
            Some(Cmd::Playback(PlaybackCmd::Shuffle { value })) | Some(Cmd::Playback(PlaybackCmd::Repeat { value })) | Some(Cmd::Playback(PlaybackCmd::Crossfade { value })) => value,
            _ => panic!("not a play mode command: {args:?}"),
        };
        assert_eq!(got.as_deref(), want);
    }
}

#[test]
fn the_hints_under_the_list_of_rooms_are_read_back_for_every_room_name() {
    for name in ["-Den", "Tom's Den", "$HOME", "=x", "Den"] {
        for (said, verb) in [(rooms_pick(name), "use"), (rooms_pin(name), "pin")] {
            let line = crate::app::regroup::line(&format!("sonostune {verb}"), name, "", crate::app::regroup::quoted);
            assert!(said.contains(&line), "{line} in: {said}");
            let cli = Cli::try_parse_from(shell_split(&line)).unwrap_or_else(|e| panic!("`{line}` does not parse: {e}"));
            assert!(matches!(cli.command, Some(Cmd::Room(RoomCmd::Use { room } | RoomCmd::Pin { room })) if room == name), "{line}");
        }
    }
}

#[test]
fn a_printed_alarm_command_for_a_number_with_a_dash_reads_back_as_that_number() {
    use crate::app::regroup;
    for id in ["-5", "--help", "-x"] {
        for head in ["sonostune alarm remove", "sonostune alarm on", "sonostune alarm off", "sonostune --room 'Den' alarm edit"] {
            let line = regroup::line(head, id, "", regroup::quoted);
            // a shell takes the quotes away: here nothing is quoted, only spaces split
            let words = line.replace('\'', "");
            let parsed = Cli::try_parse_from(words.split(' ')).map(|c| c.command);
            let Ok(Some(Cmd::More(MoreCmd::Alarm { action: Some(action) }))) = parsed else { panic!("{line}: not an alarm command") };
            let (AlarmCmd::Remove { id: got } | AlarmCmd::On { id: got } | AlarmCmd::Off { id: got } | AlarmCmd::Edit { id: got, .. }) = action else { panic!("{line}: not the command that was printed") };
            assert_eq!(got, id, "{line}");
        }
    }
}

#[test]
fn group_reads_one_room_here_with_names_or_all_and_refuses_the_rest_before_looking_for_a_speaker() {
    use super::gather_cmd::{group_plan, Bring, GroupPlan};
    let names = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(group_plan(names(&["Kitchen"]), false, false, false).unwrap(), GroupPlan::Join("Kitchen".into()));
    assert_eq!(group_plan(names(&["Kitchen", "Bath"]), true, false, true).unwrap(), GroupPlan::Gather(Bring { rooms: Some(names(&["Kitchen", "Bath"])), anyway: true }));
    assert_eq!(group_plan(names(&["Kitchen"]), true, false, false).unwrap(), GroupPlan::Gather(Bring { rooms: Some(names(&["Kitchen"])), anyway: false }));
    assert_eq!(group_plan(Vec::new(), false, true, false).unwrap(), GroupPlan::Gather(Bring { rooms: None, anyway: false }));
    let said = |r: R<GroupPlan>| {
        let e = r.unwrap_err();
        assert_eq!(code_of(&*e), Code::Usage);
        e.to_string()
    };
    let e = said(group_plan(Vec::new(), true, false, false));
    assert!(e.contains("--here needs the names") && e.contains("sonostune group --here Kitchen Bath"), "{e}");
    let e = said(group_plan(names(&["Kitchen"]), false, true, false));
    assert!(e.contains("--all means every room") && e.contains("Leave one of them out"), "{e}");
    let e = said(group_plan(names(&["Kitchen"]), true, true, false));
    assert!(e.contains("--here and --all can't be used together"), "{e}");
    assert!(said(group_plan(Vec::new(), true, true, false)).contains("can't be used together"));
    let e = said(group_plan(names(&["Kitchen"]), false, false, true));
    assert!(e.contains("--anyway only goes with --here or --all"), "{e}");
    let e = said(group_plan(names(&["Kitchen", "Bath"]), false, false, false));
    assert!(e.contains("group takes one room") && e.contains("sonostune group --here Kitchen Bath"), "{e}");
    let e = said(group_plan(Vec::new(), false, false, false));
    assert!(e.contains("Say which room") && e.contains("--here") && e.contains("--all"), "{e}");
}

#[test]
fn group_and_ungroup_take_the_new_options() {
    let parse = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied())).map(|c| c.command);
    assert!(matches!(parse(&["group", "--here", "Kitchen", "Bath"]).unwrap(), Some(Cmd::Playback(PlaybackCmd::Group { here: true, all: false, anyway: false, rooms })) if rooms == ["Kitchen", "Bath"]));
    assert!(matches!(parse(&["group", "--all", "--anyway"]).unwrap(), Some(Cmd::Playback(PlaybackCmd::Group { all: true, anyway: true, .. }))));
    assert!(matches!(parse(&["group", "Kitchen"]).unwrap(), Some(Cmd::Playback(PlaybackCmd::Group { here: false, all: false, rooms, .. })) if rooms == ["Kitchen"]));
    assert!(matches!(parse(&["ungroup", "--all"]).unwrap(), Some(Cmd::Playback(PlaybackCmd::Ungroup { all: true }))));
    assert!(matches!(parse(&["ungroup"]).unwrap(), Some(Cmd::Playback(PlaybackCmd::Ungroup { all: false }))));
    assert!(parse(&["ungroup", "Kitchen"]).is_err(), "ungroup takes no names");
}

mod own_tuning {
    use super::*;
    use crate::app::fakes::{FakeLine, MemOwn};
    use crate::app::own_tuning::{Replaces, Source};
    use crate::app::ports::TuningLine;

    const FILE: &str = "name Evening\nL peak 400 -8 1.4\nSUB peak 56 -4 1\n";

    fn stop() -> R<Arc<AtomicBool>> {
        Ok(Arc::new(AtomicBool::new(false)))
    }

    fn source() -> Source {
        Source::New(crate::domain::own_tuning::Tuning::parse(FILE, "x").unwrap())
    }

    fn written(line: &FakeLine) -> bool {
        line.called().iter().any(|c| c.starts_with("apply") || c.starts_with("clear") || c.starts_with("switch"))
    }

    fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
        Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied()))
    }

    #[test]
    fn send_wants_a_file_or_a_number_and_not_both() {
        assert!(parse(&["tuning", "send"]).is_err());
        assert!(parse(&["tuning", "send", "t.txt", "--number", "1"]).is_err());
        assert!(parse(&["tuning", "send", "t.txt"]).is_ok());
        assert!(parse(&["tuning", "send", "--number", "1"]).is_ok());
        assert!(parse(&["tuning", "send", "--number", "one"]).is_err());
        assert!(parse(&["tuning", "remove", "-y"]).is_ok());
        assert!(parse(&["tuning", "list"]).is_ok());
    }

    #[test]
    fn the_question_names_the_loss_and_nothing_is_written_until_it_is_answered_yes() {
        let (line, records) = (FakeLine::new(), MemOwn::default());
        line.hold_something(true);
        // no one to ask: an error that says what to do, nothing written
        let e = send_with(&line, &records, source(), false, false, &mut "y\n".as_bytes(), false, &stop).err().unwrap();
        assert_eq!(code_of(&*e), Code::NeedsYes);
        assert!(!written(&line) && records.saves.lock().unwrap().is_empty());
        // --json never asks, even at a terminal
        let e = send_with(&line, &records, source(), false, true, &mut "y\n".as_bytes(), true, &stop).err().unwrap();
        assert_eq!(code_of(&*e), Code::NeedsYes);
        // a no, and anything that is not a yes
        for answer in ["n\n", "\n", "sure\n", ""] {
            let done = send_with(&line, &records, source(), false, false, &mut answer.as_bytes(), true, &stop).unwrap();
            assert!(done.text.contains("Nothing was changed"), "{answer:?}: {}", done.text);
            assert!(!written(&line), "{answer:?}");
        }
        // a yes
        let done = send_with(&line, &records, source(), false, false, &mut "y\n".as_bytes(), true, &stop).unwrap();
        assert!(done.text.contains("Evening"), "{}", done.text);
        assert!(written(&line) && line.is_on());
    }

    #[test]
    fn the_warning_says_the_tuning_is_lost_cannot_be_read_back_and_the_app_overwrites_ours() {
        let text = warning(&Replaces::Other, "Living Room");
        assert!(text.contains("Living Room") && text.contains("can't be read back") && text.contains("experimental"), "{text}");
        let ours = warning(&Replaces::Ours { number: 2, name: "Evening".into() }, "Living Room");
        assert!(ours.contains("Evening") && ours.contains("Trueplay in the Sonos app overwrites it") && ours.contains("send it again"), "{ours}");
    }

    #[test]
    fn with_yes_a_send_is_one_line_of_json() {
        let (line, records) = (FakeLine::new(), MemOwn::default());
        let done = send_with(&line, &records, source(), true, true, &mut "".as_bytes(), false, &stop).unwrap();
        let v: serde_json::Value = serde_json::from_str(&done.json).unwrap();
        assert_eq!((v["ok"].clone(), v["number"].clone(), v["name"].clone(), v["replaced"].clone(), v["record_saved"].clone()), (true.into(), 1.into(), "Evening".into(), "other".into(), true.into()));
        assert_eq!(v["channels"], serde_json::json!(["L", "SUB"]));
        // nothing that names a speaker
        assert!(!done.json.contains("192.0.2") && !done.json.contains("RINCON") && !done.json.contains("trueplay_"), "{}", done.json);
        // sent again by its number: it replaced one of ours
        let again = send_with(&line, &records, Source::Number(1), true, true, &mut "".as_bytes(), false, &stop).unwrap();
        let v: serde_json::Value = serde_json::from_str(&again.json).unwrap();
        assert_eq!((v["replaced"].clone(), v["replaced_number"].clone()), ("ours".into(), 1.into()));
    }

    #[test]
    fn in_the_demo_nothing_is_kept_and_the_json_says_so() {
        use crate::adapters::demo::{DemoLine, MemoryStore};
        let (line, store) = (DemoLine::new(), MemoryStore::new());
        let done = send_with(&line, &store, source(), true, true, &mut "".as_bytes(), false, &stop).unwrap();
        let v: serde_json::Value = serde_json::from_str(&done.json).unwrap();
        assert_eq!((v["ok"].clone(), v["record_saved"].clone()), (true.into(), false.into()), "{}", done.json);
        // the person's text does not call it a failure to write
        assert!(!done.text.contains("could not write down"), "{}", done.text);
        let done = remove_with(&line, &store, true, true, &mut "".as_bytes(), false, &stop).unwrap();
        let v: serde_json::Value = serde_json::from_str(&done.json).unwrap();
        assert_eq!(v["record_saved"], false, "{}", done.json);
        // a record that lasts says so
        let (line, records) = (FakeLine::new(), MemOwn::default());
        let done = send_with(&line, &records, source(), true, true, &mut "".as_bytes(), false, &stop).unwrap();
        assert_eq!(serde_json::from_str::<serde_json::Value>(&done.json).unwrap()["record_saved"], true);
    }

    #[test]
    fn json_says_where_trueplay_ended_and_when_the_record_could_not_be_read() {
        let (line, records) = (FakeLine::new(), MemOwn::default());
        line.hold_something(true);
        line.fail_always("apply sub");
        let e = send_with(&line, &records, source(), true, true, &mut "".as_bytes(), false, &stop).err().unwrap();
        let v: serde_json::Value = serde_json::from_str(&e.downcast_ref::<json::Structured>().unwrap().0).unwrap();
        assert_eq!(v["trueplay"], "off_now");
        // the tuning is gone: no advice to switch it on
        assert!(!v["message"].as_str().unwrap().contains("sonostune trueplay on"), "{}", v["message"]);
        let (line, records) = (FakeLine::new(), MemOwn::default());
        line.hold_something(true);
        records.damaged.store(true, Ordering::SeqCst);
        let done = remove_with(&line, &records, true, true, &mut "".as_bytes(), false, &stop).unwrap();
        let v: serde_json::Value = serde_json::from_str(&done.json).unwrap();
        assert_eq!((v["ok"].clone(), v["record_unread"].clone(), v["record_saved"].clone()), (true.into(), true.into(), false.into()), "{}", done.json);
    }

    #[test]
    fn json_names_speakers_by_fixed_words_also_in_dutch() {
        crate::i18n::tests::in_language("nl", || {
            let (line, records) = (FakeLine::new(), MemOwn::default());
            let done = send_with(&line, &records, source(), true, true, &mut "".as_bytes(), false, &stop).unwrap();
            let v: serde_json::Value = serde_json::from_str(&done.json).unwrap();
            assert_eq!(v["speakers"], serde_json::json!(["main", "sub", "left-rear", "right-rear"]));
            let line = FakeLine::new();
            line.hold_something(true);
            line.fail_always("clear sub");
            let e = remove_with(&line, &records, true, true, &mut "".as_bytes(), false, &stop).err().unwrap();
            let v: serde_json::Value = serde_json::from_str(&e.downcast_ref::<json::Structured>().unwrap().0).unwrap();
            assert_eq!(v["unconfirmed"], serde_json::json!(["sub"]));
            let line = FakeLine::new();
            line.fail_always("apply sub");
            line.fail_always("clear sub");
            let e = send_with(&line, &MemOwn::default(), source(), true, true, &mut "".as_bytes(), false, &stop).err().unwrap();
            let v: serde_json::Value = serde_json::from_str(&e.downcast_ref::<json::Structured>().unwrap().0).unwrap();
            assert_eq!((v["unconfirmed"].clone(), v["left"].clone(), v["trueplay"].clone()), (serde_json::json!(["sub"]), "unsure".into(), "as_it_was".into()));
        });
    }

    #[test]
    fn a_failed_send_is_json_with_where_the_speakers_are() {
        let (line, records) = (FakeLine::new(), MemOwn::default());
        line.fail_always("apply sub");
        let e = send_with(&line, &records, source(), true, true, &mut "".as_bytes(), false, &stop).err().unwrap();
        let s = e.downcast_ref::<json::Structured>().expect("an answer with its fields");
        let v: serde_json::Value = serde_json::from_str(&s.0).unwrap();
        assert_eq!((v["ok"].clone(), v["left"].clone(), v["rears"].clone(), v["record_saved"].clone()), (false.into(), "nothing".into(), "restored".into(), true.into()));
        assert!(v["message"].as_str().unwrap().contains("did not take"), "{}", v["message"]);
        // in plain words it is the same report, as the error
        let (line, records) = (FakeLine::new(), MemOwn::default());
        line.fail_always("apply sub");
        let e = send_with(&line, &records, source(), true, false, &mut "".as_bytes(), false, &stop).err().unwrap();
        assert!(e.to_string().contains("did not take") && !e.to_string().contains("192.0.2"), "{e}");
    }

    #[test]
    fn a_removal_asks_first_and_an_unconfirmed_one_is_an_error_with_its_fields() {
        let (line, records) = (FakeLine::new(), MemOwn::default());
        line.hold_something(true);
        let e = remove_with(&line, &records, false, false, &mut "y\n".as_bytes(), false, &stop).err().unwrap();
        assert_eq!(code_of(&*e), Code::NeedsYes);
        assert!(!written(&line));
        let done = remove_with(&line, &records, false, false, &mut "no\n".as_bytes(), true, &stop).unwrap();
        assert!(done.text.contains("Nothing was changed"));
        assert!(!written(&line));
        let done = remove_with(&line, &records, true, true, &mut "".as_bytes(), false, &stop).unwrap();
        let v: serde_json::Value = serde_json::from_str(&done.json).unwrap();
        assert_eq!((v["ok"].clone(), v["confirmed"].clone(), v["cleared"].clone(), v["of"].clone()), (true.into(), true.into(), 4.into(), 4.into()));
        assert!(line.held().iter().all(|h| h.is_none()));
        // one that does not say yes
        let line = FakeLine::new();
        line.hold_something(true);
        line.fail_always("clear sub");
        let e = remove_with(&line, &records, true, true, &mut "".as_bytes(), false, &stop).err().unwrap();
        let v: serde_json::Value = serde_json::from_str(&e.downcast_ref::<json::Structured>().unwrap().0).unwrap();
        assert_eq!((v["ok"].clone(), v["confirmed"].clone(), v["cleared"].clone()), (false.into(), false.into(), 3.into()));
        let e = {
            let line = FakeLine::new();
            line.hold_something(true);
            line.fail_always("clear sub");
            remove_with(&line, &MemOwn::default(), true, false, &mut "".as_bytes(), false, &stop).err().unwrap()
        };
        assert_eq!(code_of(&*e), Code::PartlyDone);
    }

    #[test]
    fn a_bug_in_a_send_or_a_removal_is_an_answer_with_the_facts_not_a_panic() {
        // the clean-up of a failed send goes wrong too
        let (line, records) = (FakeLine::new(), MemOwn::default());
        line.fail_always("apply sub");
        line.on_call(|call| {
            if call == "clear sub" {
                panic!("a made-up bug");
            }
        });
        let e = send_with(&line, &records, source(), true, true, &mut "".as_bytes(), false, &stop).err().unwrap();
        let v: serde_json::Value = serde_json::from_str(&e.downcast_ref::<json::Structured>().unwrap().0).unwrap();
        assert_eq!((v["ok"].clone(), v["left"].clone(), v["trueplay"].clone(), v["rears"].clone(), v["record_saved"].clone()), (false.into(), "unsure".into(), "unknown".into(), "restored".into(), true.into()), "{v}");
        assert!(v["message"].as_str().unwrap().contains("sonostune tuning remove"), "{}", v["message"]);
        // a removal: the same facts as one that is not confirmed, and a failure for a person too
        let (line, records) = (FakeLine::new(), MemOwn::default());
        line.hold_something(true);
        line.on_call(|call| {
            if call == "clear left-rear" {
                panic!("a made-up bug");
            }
        });
        let e = remove_with(&line, &records, true, true, &mut "".as_bytes(), false, &stop).err().unwrap();
        let v: serde_json::Value = serde_json::from_str(&e.downcast_ref::<json::Structured>().unwrap().0).unwrap();
        assert_eq!((v["ok"].clone(), v["confirmed"].clone(), v["rears"].clone(), v["record_saved"].clone()), (false.into(), false.into(), "restored".into(), true.into()), "{v}");
        assert!(v["message"].as_str().unwrap().contains("went wrong inside sonostune"), "{}", v["message"]);
        let (line, records) = (FakeLine::new(), MemOwn::default());
        line.on_call(|call| {
            if call == "clear left-rear" {
                panic!("a made-up bug");
            }
        });
        let e = remove_with(&line, &records, true, false, &mut "".as_bytes(), false, &stop).err().unwrap();
        assert_eq!(code_of(&*e), Code::PartlyDone);
        assert!(e.to_string().contains("sonostune tuning remove"), "{e}");
    }

    #[test]
    fn the_list_is_json_and_asks_no_speaker() {
        let (line, records) = (FakeLine::new(), MemOwn::default());
        send_with(&line, &records, source(), true, true, &mut "".as_bytes(), false, &stop).unwrap();
        let before = line.called().len();
        let done = list_cmd(None, &records, &[]).unwrap();
        assert_eq!(line.called().len(), before);
        let v: serde_json::Value = serde_json::from_str(&done.json).unwrap();
        let room = &v["rooms"][0];
        assert_eq!((room["room"].clone(), room["on"].clone(), room["on_number"].clone(), room["pending"].clone()), ("Living Room".into(), "ours".into(), 1.into(), serde_json::Value::Null));
        assert_eq!(room["tunings"][0]["filters"], 2);
        assert_eq!(room["tunings"][0]["channels"], serde_json::json!(["L", "SUB"]));
        assert!(done.text.contains("Evening"), "{}", done.text);
        assert_eq!(line.room().room, "Living Room");
    }

    #[test]
    fn the_list_takes_a_room_by_name_address_or_id() {
        let (line, records) = (FakeLine::new(), MemOwn::default());
        send_with(&line, &records, source(), true, true, &mut "".as_bytes(), false, &stop).unwrap();
        let living = line.room().clone();
        let mut den = living.clone();
        (den.room, den.address, den.uuid) = ("Den".into(), "192.0.2.99".into(), "RINCON_DEN01400".into());
        let house = [living.clone(), den.clone()];
        for wanted in [living.room.as_str(), living.address.as_str(), living.uuid.as_str()] {
            assert!(list_cmd(Some(wanted), &records, &house).unwrap().text.contains("Evening"), "{wanted}");
        }
        // another room's address is not this room, and an address we don't know is no room
        assert!(list_cmd(Some(den.address.as_str()), &records, &house).is_err());
        assert!(list_cmd(Some("192.0.2.100"), &records, &house).is_err());
    }

    #[test]
    fn a_tuning_file_is_read_strictly_with_its_name_from_the_file() {
        let dir = std::env::temp_dir().join(format!("sonostune-own-file-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let named = dir.join("Quiet Night.txt");
        std::fs::write(&named, "L peak 400 -3 1\n").unwrap();
        assert_eq!(read_tuning(&named).unwrap().name, "Quiet Night");
        std::fs::write(&named, "name Mine\nL peak 400 -3 1\n").unwrap();
        assert_eq!(read_tuning(&named).unwrap().name, "Mine");
        // a mistake names its line
        std::fs::write(&named, "L peak 400 -3 1\nL peak loud -3 1\n").unwrap();
        assert!(read_tuning(&named).unwrap_err().to_string().contains("Line 2"));
        // too big, not text, not there
        std::fs::write(&named, vec![b'#'; crate::domain::own_tuning::MAX_FILE + 1]).unwrap();
        assert!(read_tuning(&named).unwrap_err().to_string().contains("too big"));
        std::fs::write(&named, [0xff, 0xfe, 0x00]).unwrap();
        assert!(read_tuning(&named).unwrap_err().to_string().contains("not a text file"));
        assert!(read_tuning(&dir.join("nope.txt")).unwrap_err().to_string().contains("could not read"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_messages_come_out_in_the_made_up_language_too() {
        crate::i18n::tests::in_language("xx", || {
            assert!(warning(&Replaces::Other, "Den").starts_with("xx: "));
            let e = Tuning::parse("L peak 400 -3 1 2\n", "x").unwrap_err().to_string();
            assert!(e.starts_with("xx: "), "{e}");
            let e = Tuning::parse("L peak loud -3 1\n", "x").unwrap_err().to_string();
            assert!(e.contains("xx: "), "{e}");
        });
    }

    use crate::domain::own_tuning::Tuning;
}
