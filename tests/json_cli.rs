//! --json from the outside: the real program, on the commands that never ask a speaker anything
//! (a refusal, a typing mistake, the saved profiles and rules). Nothing here touches the network:
//! the settings folder is a fresh temporary one.

use std::path::PathBuf;
use std::process::{Command, Output};

struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Home {
        let dir = std::env::temp_dir().join(format!("sonostune-json-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Home(dir)
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_sonostune")).env("SONOSTUNE_LANGUAGE", "en").args(args).env("SONOSTUNE_NO_NETWORK", "1").env("SONOSTUNE_CONFIG", &self.0).env_remove("NO_COLOR").output().unwrap()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn stdout(o: &Output) -> String {
    String::from_utf8(o.stdout.clone()).unwrap()
}

/// The answer must be exactly one line of JSON with the version in it, and nothing on stderr.
fn one_line(o: &Output) -> serde_json::Value {
    let text = stdout(o);
    assert_eq!(text.lines().count(), 1, "one line: {text:?}");
    assert!(o.stderr.is_empty(), "nothing on stderr: {}", String::from_utf8_lossy(&o.stderr));
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["version"], 1);
    v
}

fn failed(o: &Output, code: i32) -> serde_json::Value {
    assert_eq!(o.status.code(), Some(code), "{}", stdout(o));
    let v = one_line(o);
    assert_eq!(v.as_object().unwrap().len(), 2, "{v}");
    assert!(!v["error"]["message"].as_str().unwrap().is_empty());
    assert!(!v["error"]["what_to_do"].as_str().unwrap().is_empty());
    let codes = ["no_speaker", "no_such_room", "several_rooms", "duplicate_room", "needs_yes", "partly_done", "nothing_to_undo", "undo_unreadable", "speaker_said_no", "usage", "not_for_json", "no_such_profile", "profile_in_use", "bug", "failed"];
    assert!(codes.contains(&v["error"]["code"].as_str().unwrap()), "{v}");
    v
}

#[cfg(feature = "measure")]
#[test]
fn seats_with_nothing_measured_is_an_error_object_that_says_how_to_measure() {
    let v = failed(&Home::new("seats").run(&["--json", "seats"]), 1);
    assert!(v["error"]["what_to_do"].as_str().unwrap().contains("sonostune measure --seat"), "{v}");
}

#[test]
fn a_command_that_keeps_running_is_refused_as_json() {
    let home = Home::new("refused");
    #[allow(unused_mut)]
    let mut cmds: Vec<&[&str]> = vec![
        &["--json", "play", "song.mp3"],
        &["--json", "watch"],
        &["--json", "serve", "song.mp3"],
        &["--json", "paths"],
        &["--json", "auto"],
        &["--json", "tuning", "save"],
        &["--json", "window"],
        &["--json", "queue", "clear"],
        &["--json", "queue", "remove", "1"],
        &["--json", "queue", "play", "2"],
        &["--json", "queue", "move", "1", "to", "2"],
        &["--json", "queue", "save", "mine"],
        &["--json", "history", "record"],
        &["play", "song.mp3", "--json"],
    ];
    #[cfg(feature = "measure")]
    cmds.push(&["--json", "measure", "--mic-test"]);
    #[cfg(feature = "measure")]
    cmds.push(&["--json", "measure"]);
    #[cfg(feature = "spectrum")]
    cmds.push(&["--json", "spectrum", "song.mp3"]);
    for args in cmds {
        let v = failed(&home.run(args), 1);
        assert!(v["error"]["message"].as_str().unwrap().starts_with("--json doesn't work with "), "{args:?}: {v}");
        assert_eq!(v["error"]["code"], "not_for_json", "{args:?}");
    }
}

#[test]
fn a_reader_that_went_away_does_not_make_a_panic() {
    use std::process::Stdio;
    let home = Home::new("pipe");
    for _ in 0..5 {
        let mut child = Command::new(env!("CARGO_BIN_EXE_sonostune")).env("SONOSTUNE_LANGUAGE", "en").args(["--json", "profiles"]).env("SONOSTUNE_NO_NETWORK", "1").env("SONOSTUNE_CONFIG", &home.0).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        drop(child.stdout.take());
        let o = child.wait_with_output().unwrap();
        assert_eq!(o.status.code(), Some(0));
        assert!(o.stderr.is_empty(), "{}", String::from_utf8_lossy(&o.stderr));
    }
}

#[test]
fn a_json_flag_after_two_dashes_is_not_a_flag() {
    // "--" ends the flags, so this is plain text with a clap error on stderr, not JSON
    let o = Home::new("dashes").run(&["bogus", "--", "--json"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(o.stdout.is_empty() && !o.stderr.is_empty());
}

#[test]
fn json_without_a_command_says_what_to_type() {
    let v = failed(&Home::new("bare").run(&["--json"]), 1);
    assert_eq!(v["error"]["message"], "--json needs a command.");
    assert_eq!(v["error"]["code"], "usage");
    assert_eq!(v["error"]["what_to_do"], "Say what to show, for example: sonostune --json status");
}

#[test]
fn a_mistake_in_what_was_typed_is_an_error_object_before_any_speaker_is_asked() {
    let home = Home::new("typing");
    let o = home.run(&["--json", "seek", "-5"]);
    assert_eq!(stdout(&o), "{\"version\":1,\"error\":{\"message\":\"Use a time from the start of the track, like 1:23.\",\"what_to_do\":\"Use a time from the start of the track, like 1:23.\",\"code\":\"failed\"}}\n");
    assert_eq!(o.status.code(), Some(1));
    failed(&home.run(&["--json", "seek", "soon"]), 1);
}

#[test]
fn a_command_line_that_cannot_be_read_is_an_error_object_with_exit_code_2() {
    let home = Home::new("clap");
    let v = failed(&home.run(&["--json", "bogus"]), 2);
    assert_eq!(v["error"]["message"], "unrecognized subcommand 'bogus'");
    assert_eq!(v["error"]["code"], "usage");
    assert!(v["error"]["what_to_do"].as_str().unwrap().contains("--help"));
    failed(&home.run(&["--json", "volume", "1", "2"]), 2);
    // the group flags need a number, and only one of them at a time: caught before any speaker is asked
    failed(&home.run(&["--json", "volume", "--level-all"]), 2);
    failed(&home.run(&["--json", "volume", "--room-only"]), 2);
    failed(&home.run(&["--json", "volume", "20", "--room-only", "--level-all"]), 2);
    // without --json the plain message stays on stderr
    let plain = home.run(&["bogus"]);
    assert_eq!(plain.status.code(), Some(2));
    assert!(plain.stdout.is_empty() && !plain.stderr.is_empty());
}

#[test]
fn help_and_the_version_are_still_text() {
    let home = Home::new("help");
    for args in [&["--json", "--help"][..], &["--json", "--version"]] {
        let o = home.run(args);
        assert_eq!(o.status.code(), Some(0));
        assert!(!stdout(&o).starts_with('{'), "{args:?}");
    }
}

#[test]
fn profiles_and_automatic_rules_work_without_a_speaker() {
    let home = Home::new("local");
    let v = one_line(&home.run(&["--json", "profiles"]));
    let names: Vec<&str> = v["profiles"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["film", "music", "late", "party"]);

    let o = home.run(&["--json", "auto", "add", "tv", "22:00-07:00", "late"]);
    let v = one_line(&o);
    assert_eq!(v["ok"], true);
    assert!(v["message"].as_str().unwrap().contains("22:00"), "{v}");
    assert_eq!(o.status.code(), Some(0));

    // listing the rules asks no speaker and searches for none: nothing is remembered here, so nothing is asked
    let v = one_line(&home.run(&["--json", "auto", "list"]));
    assert_eq!(v["rules"][0]["never_fires"], serde_json::Value::Null, "{v}");
    assert!(!home.0.join("speaker").exists(), "no speaker was remembered by listing");

    let o = home.run(&["--json", "auto", "remove", "7"]);
    assert_eq!(o.status.code(), Some(1));
    failed(&o, 1);

    let o = home.run(&["--json", "auto", "remove", "1"]);
    assert_eq!(one_line(&o)["ok"], true);
}

#[test]
fn removing_a_saved_profile_asks_a_speaker_nothing_and_needs_a_yes_without_a_keyboard() {
    let home = Home::new("remove-profile");
    let profiles = home.0.join("profiles");
    std::fs::create_dir_all(&profiles).unwrap();
    for name in ["mine", "used", "other"] {
        std::fs::write(profiles.join(format!("{name}.kv")), "sub=1\n").unwrap();
    }
    assert_eq!(one_line(&home.run(&["--json", "auto", "add", "tv", "22:00-07:00", "used"]))["ok"], true);

    // no keyboard and no --yes: nothing is removed, and the code says to add --yes
    let o = home.run(&["--json", "remove", "mine"]);
    assert_eq!(failed(&o, 1)["error"]["code"], "needs_yes");
    assert!(profiles.join("mine.kv").exists());
    // the same in plain text: nobody to ask is an error, never "nothing changed"
    let o = home.run(&["remove", "mine"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stderr).contains("--yes") && profiles.join("mine.kv").exists());

    // what can't go says why before it asks anything
    assert_eq!(failed(&home.run(&["--json", "remove", "film", "--yes"]), 1)["error"]["code"], "failed");
    assert_eq!(failed(&home.run(&["--json", "remove", "nothing", "--yes"]), 1)["error"]["code"], "no_such_profile");
    let v = failed(&home.run(&["--json", "remove", "used", "--yes"]), 1);
    assert_eq!(v["error"]["code"], "profile_in_use");
    assert!(v["error"]["message"].as_str().unwrap().contains("rule 1"), "{v}");
    assert!(profiles.join("used.kv").exists());
    assert!(profiles.join("../profiles").read_dir().unwrap().count() == 3);

    let v = one_line(&home.run(&["--json", "remove", "mine", "--yes"]));
    assert_eq!(v["ok"], true);
    assert!(!profiles.join("mine.kv").exists() && profiles.join("other.kv").exists());
    // the rule goes first, then the profile it used can go: plain text, short flag
    assert_eq!(one_line(&home.run(&["--json", "auto", "remove", "1"]))["ok"], true);
    let o = home.run(&["remove", "used", "-y"]);
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(stdout(&o).contains("Removed the profile 'used'") && !profiles.join("used.kv").exists());
    assert!(!home.0.join("speaker").exists(), "no speaker was looked for");
}

#[test]
fn the_history_works_without_a_speaker_and_never_replaces_a_file() {
    let home = Home::new("history");
    let v = one_line(&home.run(&["--json", "history"]));
    assert_eq!((v["enabled"].clone(), v["kept"].clone(), v["entries"].as_array().unwrap().len()), (false.into(), 0.into(), 0));
    // recording needs it to be on, and says so before it looks for a speaker
    let o = home.run(&["history", "record"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stderr).contains("sonostune history on"), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(!home.0.join("speaker").exists());

    let v = one_line(&home.run(&["--json", "history", "on"]));
    assert_eq!(v["ok"], true);
    assert!(home.0.join("history-on").exists());
    std::fs::write(home.0.join("history.txt"), "1796760840\tLiving Room\tqueue\tSo What\tMiles Davis\tKind of Blue\n1796760900\tDen\tradio\tNaima\tColtrane\tRadio 2\n").unwrap();
    let v = one_line(&home.run(&["--json", "history"]));
    assert_eq!((v["kept"].clone(), v["matching"].clone()), (2.into(), 2.into()));
    assert_eq!(v["entries"][0]["title"], "Naima", "newest first");
    assert_eq!(v["entries"][0]["time"], "2026-12-08T20:15:00Z");
    assert_eq!(v["entries"][1]["room"], "Living Room");
    let v = one_line(&home.run(&["--json", "history", "search", "miles", "BLUE"]));
    assert_eq!((v["matching"].clone(), v["entries"][0]["title"].clone()), (1.into(), "So What".into()));
    let v = one_line(&home.run(&["--json", "history", "show", "--limit", "1"]));
    assert_eq!((v["entries"].as_array().unwrap().len(), v["matching"].clone()), (1, 2.into()));
    let text = stdout(&home.run(&["history", "radio"]));
    assert!(text.contains("Naima by Coltrane, on Radio 2") && !text.contains("So What"), "words straight after history: {text}");
    let text = stdout(&home.run(&["history", "search", "radio"]));
    assert!(text.contains("Naima by Coltrane, on Radio 2") && !text.contains("So What"), "{text}");

    let csv = home.0.join("out.csv");
    let csv_arg = csv.to_str().unwrap();
    let v = one_line(&home.run(&["--json", "history", "export", csv_arg]));
    assert_eq!(v["ok"], true);
    let body = std::fs::read_to_string(&csv).unwrap();
    assert!(body.starts_with("\u{feff}time,room,source,title,artist,album\r\n2026-12-08T20:15:00Z,Den,radio,Naima,Coltrane,Radio 2\r\n"), "{body}");
    std::fs::write(&csv, "mine").unwrap();
    failed(&home.run(&["--json", "history", "export", csv_arg]), 1);
    assert_eq!(std::fs::read_to_string(&csv).unwrap(), "mine", "a file that was there is kept");

    one_line(&home.run(&["--json", "history", "off"]));
    assert!(!home.0.join("history-on").exists());
    assert!(home.0.join("history.txt").exists(), "off keeps what was kept");
    let v = one_line(&home.run(&["--json", "history", "clear"]));
    assert!(v["message"].as_str().unwrap().contains('2'), "{v}");
    assert!(!home.0.join("history.txt").exists());
}

#[cfg(feature = "measure")]
#[test]
fn compare_with_one_file_is_an_error_object_and_reads_no_speaker() {
    let v = failed(&Home::new("compare").run(&["--json", "compare", "before.csv"]), 1);
    assert!(v["error"]["message"].as_str().unwrap().starts_with("Give two files"), "{v}");
    assert!(v["error"]["what_to_do"].as_str().unwrap().contains("sonostune compare before.csv after.csv"));
}

/// No home folder and no SONOSTUNE_CONFIG: `paths` says there is no settings folder, names the variable, and shows no made-up folder.
#[test]
fn paths_without_a_home_folder_says_so() {
    let o = Command::new(env!("CARGO_BIN_EXE_sonostune")).env("SONOSTUNE_LANGUAGE", "en").arg("paths").env_clear().env("SONOSTUNE_LANGUAGE", "en").env("SONOSTUNE_NO_NETWORK", "1").output().unwrap();
    let text = stdout(&o);
    assert!(text.contains("no settings folder") || text.contains("There is no settings folder"), "{text}");
    assert!(text.contains("SONOSTUNE_CONFIG"), "{text}");
    assert!(!text.contains("profiles"), "no folder is listed: {text}");
    assert!(!std::path::Path::new("no-settings-folder").exists());
}

/// The guard the tests rely on: with SONOSTUNE_NO_NETWORK set, a command that needs a speaker fails at once and
/// never searches or connects. `say` and `announce` are in the list because they make noise on a speaker.
#[test]
fn with_the_network_off_a_command_that_needs_a_speaker_fails_at_once() {
    let home = Home::new("guard");
    let song = home.0.join("bell.mp3");
    std::fs::write(&song, b"ID3").unwrap();
    let song = song.to_str().unwrap().to_string();
    let cmds: Vec<Vec<&str>> = vec![
        vec!["--json", "status"],
        vec!["--json", "volume", "20"],
        vec!["--json", "mute"],
        vec!["--json", "unmute"],
        vec!["--json", "unmute", "--room-only"],
        vec!["--json", "--room", "192.0.2.1", "now"],
        vec!["--json", "say", "hello"],
        vec!["--json", "say", "hello", "--all"],
        vec!["--json", "announce", &song],
        vec!["--json", "announce", &song, "--all", "--volume", "30"],
        vec!["--json", "pause", "--all"],
        vec!["--json", "rooms"],
    ];
    for args in cmds {
        let t0 = std::time::Instant::now();
        let o = home.run(&args);
        assert!(t0.elapsed() < std::time::Duration::from_secs(5), "{args:?} took {:?}", t0.elapsed());
        assert_ne!(o.status.code(), Some(0), "{args:?} must not succeed: {}", stdout(&o));
        let text = stdout(&o);
        assert!(text.contains("\"error\"") || text.contains("\"ok\":false"), "{args:?}: {text}");
    }
}

/// `tuning watch` listens to speakers: with the network off it fails at once, and a length that can't be read is
/// said before anything is looked for.
#[test]
fn tuning_watch_asks_the_network_guard_and_reads_its_length_first() {
    let home = Home::new("watch-guard");
    let t0 = std::time::Instant::now();
    let o = home.run(&["--room", "192.0.2.1", "tuning", "watch"]);
    assert!(t0.elapsed() < std::time::Duration::from_secs(5), "took {:?}", t0.elapsed());
    assert_ne!(o.status.code(), Some(0));
    let said = format!("{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    assert!(said.contains("SONOSTUNE_NO_NETWORK"), "{said}");
    let o = home.run(&["tuning", "watch", "--for", "soon"]);
    assert_ne!(o.status.code(), Some(0));
    let said = format!("{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    assert!(said.contains("soon") && !said.contains("SONOSTUNE_NO_NETWORK"), "{said}");
    // the files of a watch are never made when it could not start
    assert!(!home.0.join("tuning").exists(), "no watch file");
}

/// Every error `tuning watch` ends with goes through the one place that takes an address out: a length that is an address (what a
/// person typed in the wrong box) is said back without it.
#[test]
fn tuning_watch_shows_no_address_in_an_error_that_ends_it() {
    let home = Home::new("watch-no-address");
    let o = home.run(&["tuning", "watch", "--for", "192.168.9.9"]);
    assert_ne!(o.status.code(), Some(0));
    let said = format!("{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    assert!(said.contains("(address hidden)") && !said.contains("192.168.9.9"), "{said}");
}

/// With the switch on, the error says why, so a person who left it set knows what to do.
#[test]
fn the_switch_is_named_in_the_error() {
    let home = Home::new("guard-says");
    let o = home.run(&["--json", "--room", "192.0.2.1", "now"]);
    assert!(stdout(&o).contains("SONOSTUNE_NO_NETWORK"), "{}", stdout(&o));
}

#[test]
fn version_says_the_version_and_asks_nobody() {
    let home = Home::new("version");
    let o = home.run(&["--json", "version"]);
    assert_eq!(o.status.code(), Some(0));
    let v = one_line(&o);
    assert_eq!(v["sonostune"], env!("CARGO_PKG_VERSION"));
    assert_eq!(v["checked"], false);
    assert!(v["latest"].is_null() && v["newer"].is_null() && v["page"].is_null());
    let plain = home.run(&["version"]);
    assert!(stdout(&plain).contains(env!("CARGO_PKG_VERSION")), "{}", stdout(&plain));
}

#[test]
fn version_check_never_reaches_the_network_when_the_guard_is_on() {
    let home = Home::new("version-check");
    let o = home.run(&["--json", "version", "--check"]);
    let v = failed(&o, 1);
    assert_eq!(v["error"]["code"], "speaker_said_no", "{v}");
    let plain = home.run(&["version", "--check"]);
    assert_eq!(plain.status.code(), Some(1));
    assert!(stdout(&plain).is_empty(), "nothing on stdout: {}", stdout(&plain));
}

/// Another copy of sonostune holds the history: emptying it says so in whole sentences, in the command line and in `--json`, and
/// nothing is emptied. (The wait for the lock is three seconds each time.)
#[test]
fn emptying_a_history_that_another_copy_is_using_says_what_happened_and_what_to_do() {
    use sonostune::adapters::store::FileStore;
    use sonostune::app::ports::{LockOutcome, Store};
    let home = Home::new("history-busy");
    std::fs::write(home.0.join("history.txt"), "1796760840\tLiving Room\tqueue\tSo What\tMiles Davis\tKind of Blue\n").unwrap();
    let held = match FileStore::at(&home.0).lock_raw("history").unwrap() {
        LockOutcome::Got(g) => g,
        _ => panic!("the lock is free"),
    };
    let o = home.run(&["history", "clear"]);
    assert_eq!(o.status.code(), Some(1));
    let said = String::from_utf8_lossy(&o.stderr).to_string();
    assert!(said.contains("The history was not emptied, because another copy of sonostune was using it just then. Nothing was removed. Wait a moment and try again."), "{said}");
    assert!(!said.contains("was using the list"), "not the fragment: {said}");
    let v = failed(&home.run(&["--json", "history", "clear"]), 1);
    assert!(v["error"]["message"].as_str().unwrap().contains("The history was not emptied"), "{v}");
    let o = Command::new(env!("CARGO_BIN_EXE_sonostune")).env("SONOSTUNE_LANGUAGE", "nl").args(["history", "clear"]).env("SONOSTUNE_NO_NETWORK", "1").env("SONOSTUNE_CONFIG", &home.0).output().unwrap();
    let said = String::from_utf8_lossy(&o.stderr).to_string();
    assert!(said.contains("De geschiedenis is niet leeggemaakt") && said.contains("Wacht even en probeer het opnieuw."), "{said}");
    assert!(std::fs::read_to_string(home.0.join("history.txt")).unwrap().contains("So What"), "nothing was emptied");
    drop(held);
    let o = home.run(&["history", "clear"]);
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(!home.0.join("history.txt").exists());
}

/// Dinner with a lead, a room with a fixed volume, a profile and a favourite, written the way the program keeps it.
fn with_a_scene(home: &Home) {
    use sonostune::domain::scene::{to_text, Scene, SceneRoom};
    let rooms = vec![SceneRoom { uuid: "RINCON_K".into(), room: "Kitchen".into(), volume: Some(20) }, SceneRoom { uuid: "RINCON_L".into(), room: "Living Room".into(), volume: None }];
    std::fs::write(home.0.join("scenes.txt"), to_text(&[Scene { name: "Dinner".into(), rooms, profile: Some("Music".into()), favourite: Some("Jazz".into()) }])).unwrap();
}

#[test]
fn scene_list_and_show_keep_their_fields() {
    let home = Home::new("scenes");
    let none = one_line(&home.run(&["--json", "scene", "list"]));
    assert_eq!(none, serde_json::json!({"version": 1, "scenes": []}));
    with_a_scene(&home);
    let want = serde_json::json!({"version": 1, "scenes": [{"name": "Dinner", "rooms": [{"room": "Kitchen", "unit": "RINCON_K", "volume": 20}, {"room": "Living Room", "unit": "RINCON_L", "volume": null}], "profile": "Music", "favourite": "Jazz"}]});
    for args in [&["--json", "scene", "list"][..], &["--json", "scene"], &["--json", "scene", "show", "dinner"]] {
        let o = home.run(args);
        assert_eq!(o.status.code(), Some(0), "{args:?}");
        assert_eq!(one_line(&o), want, "{args:?}");
    }
}

#[test]
fn scene_errors_are_error_objects_with_exit_1_and_a_scene_that_is_not_there_is_said_before_any_speaker() {
    let home = Home::new("scene-errors");
    with_a_scene(&home);
    // not there: said as it is, never as "no speaker"
    for args in [&["--json", "scene", "show", "Nope"][..], &["--json", "scene", "run", "Nope"], &["--json", "scene", "run", "Nope", "--dry-run"], &["--json", "scene", "remove", "Nope", "--yes"]] {
        let v = failed(&home.run(args), 1);
        assert_eq!(v["error"]["code"], "failed", "{args:?}: {v}");
        assert!(v["error"]["message"].as_str().unwrap().contains("no scene called 'Nope'"), "{args:?}: {v}");
    }
    // there, but nothing is asked of a speaker in a test: the network is off
    for args in [&["--json", "scene", "run", "Dinner"][..], &["--json", "scene", "run", "Dinner", "--dry-run"], &["--json", "scene", "save", "Lunch"]] {
        let v = failed(&home.run(args), 1);
        assert_eq!(v["error"]["code"], "speaker_said_no", "{args:?}: {v}");
    }
    // a name that cannot be used is said before a speaker is asked for
    let v = failed(&home.run(&["--json", "scene", "save", "   "]), 1);
    assert_eq!(v["error"]["code"], "failed", "{v}");
    // json never asks: a scene is only removed with --yes
    let v = failed(&home.run(&["--json", "scene", "remove", "Dinner"]), 1);
    assert_eq!(v["error"]["code"], "needs_yes", "{v}");
    assert!(home.0.join("scenes.txt").exists());
    let o = home.run(&["--json", "scene", "remove", "Dinner", "--yes"]);
    assert_eq!(o.status.code(), Some(0), "{}", stdout(&o));
    assert_eq!(one_line(&o)["ok"], true);
    assert_eq!(one_line(&home.run(&["--json", "scene", "list"])), serde_json::json!({"version": 1, "scenes": []}));
}
//! --json from the outside: the real program, on the commands that never ask a speaker anything
//! (a refusal, a typing mistake, the saved profiles and rules). Nothing here touches the network:
//! the settings folder is a fresh temporary one.

use std::path::PathBuf;
use std::process::{Command, Output};

struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Home {
        let dir = std::env::temp_dir().join(format!("sonostune-json-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Home(dir)
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_sonostune")).env("SONOSTUNE_LANGUAGE", "en").args(args).env("SONOSTUNE_NO_NETWORK", "1").env("SONOSTUNE_CONFIG", &self.0).env_remove("NO_COLOR").output().unwrap()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn stdout(o: &Output) -> String {
    String::from_utf8(o.stdout.clone()).unwrap()
}

/// The answer must be exactly one line of JSON with the version in it, and nothing on stderr.
fn one_line(o: &Output) -> serde_json::Value {
    let text = stdout(o);
    assert_eq!(text.lines().count(), 1, "one line: {text:?}");
    assert!(o.stderr.is_empty(), "nothing on stderr: {}", String::from_utf8_lossy(&o.stderr));
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["version"], 1);
    v
}

fn failed(o: &Output, code: i32) -> serde_json::Value {
    assert_eq!(o.status.code(), Some(code), "{}", stdout(o));
    let v = one_line(o);
    assert_eq!(v.as_object().unwrap().len(), 2, "{v}");
    assert!(!v["error"]["message"].as_str().unwrap().is_empty());
    assert!(!v["error"]["what_to_do"].as_str().unwrap().is_empty());
    let codes = ["no_speaker", "no_such_room", "several_rooms", "duplicate_room", "needs_yes", "partly_done", "nothing_to_undo", "undo_unreadable", "speaker_said_no", "usage", "not_for_json", "no_such_profile", "profile_in_use", "bug", "failed"];
    assert!(codes.contains(&v["error"]["code"].as_str().unwrap()), "{v}");
    v
}

#[cfg(feature = "measure")]
#[test]
fn seats_with_nothing_measured_is_an_error_object_that_says_how_to_measure() {
    let v = failed(&Home::new("seats").run(&["--json", "seats"]), 1);
    assert!(v["error"]["what_to_do"].as_str().unwrap().contains("sonostune measure --seat"), "{v}");
}

#[test]
fn a_command_that_keeps_running_is_refused_as_json() {
    let home = Home::new("refused");
    #[allow(unused_mut)]
    let mut cmds: Vec<&[&str]> = vec![
        &["--json", "play", "song.mp3"],
        &["--json", "watch"],
        &["--json", "serve", "song.mp3"],
        &["--json", "paths"],
        &["--json", "auto"],
        &["--json", "tuning", "save"],
        &["--json", "window"],
        &["--json", "queue", "clear"],
        &["--json", "queue", "remove", "1"],
        &["--json", "queue", "play", "2"],
        &["--json", "queue", "move", "1", "to", "2"],
        &["--json", "queue", "save", "mine"],
        &["--json", "history", "record"],
        &["play", "song.mp3", "--json"],
    ];
    #[cfg(feature = "measure")]
    cmds.push(&["--json", "measure", "--mic-test"]);
    #[cfg(feature = "measure")]
    cmds.push(&["--json", "measure"]);
    #[cfg(feature = "spectrum")]
    cmds.push(&["--json", "spectrum", "song.mp3"]);
    for args in cmds {
        let v = failed(&home.run(args), 1);
        assert!(v["error"]["message"].as_str().unwrap().starts_with("--json doesn't work with "), "{args:?}: {v}");
        assert_eq!(v["error"]["code"], "not_for_json", "{args:?}");
    }
}

#[test]
fn a_reader_that_went_away_does_not_make_a_panic() {
    use std::process::Stdio;
    let home = Home::new("pipe");
    for _ in 0..5 {
        let mut child = Command::new(env!("CARGO_BIN_EXE_sonostune")).env("SONOSTUNE_LANGUAGE", "en").args(["--json", "profiles"]).env("SONOSTUNE_NO_NETWORK", "1").env("SONOSTUNE_CONFIG", &home.0).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        drop(child.stdout.take());
        let o = child.wait_with_output().unwrap();
        assert_eq!(o.status.code(), Some(0));
        assert!(o.stderr.is_empty(), "{}", String::from_utf8_lossy(&o.stderr));
    }
}

#[test]
fn a_json_flag_after_two_dashes_is_not_a_flag() {
    // "--" ends the flags, so this is plain text with a clap error on stderr, not JSON
    let o = Home::new("dashes").run(&["bogus", "--", "--json"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(o.stdout.is_empty() && !o.stderr.is_empty());
}

#[test]
fn json_without_a_command_says_what_to_type() {
    let v = failed(&Home::new("bare").run(&["--json"]), 1);
    assert_eq!(v["error"]["message"], "--json needs a command.");
    assert_eq!(v["error"]["code"], "usage");
    assert_eq!(v["error"]["what_to_do"], "Say what to show, for example: sonostune --json status");
}

#[test]
fn a_mistake_in_what_was_typed_is_an_error_object_before_any_speaker_is_asked() {
    let home = Home::new("typing");
    let o = home.run(&["--json", "seek", "-5"]);
    assert_eq!(stdout(&o), "{\"version\":1,\"error\":{\"message\":\"Use a time from the start of the track, like 1:23.\",\"what_to_do\":\"Use a time from the start of the track, like 1:23.\",\"code\":\"failed\"}}\n");
    assert_eq!(o.status.code(), Some(1));
    failed(&home.run(&["--json", "seek", "soon"]), 1);
}

#[test]
fn a_command_line_that_cannot_be_read_is_an_error_object_with_exit_code_2() {
    let home = Home::new("clap");
    let v = failed(&home.run(&["--json", "bogus"]), 2);
    assert_eq!(v["error"]["message"], "unrecognized subcommand 'bogus'");
    assert_eq!(v["error"]["code"], "usage");
    assert!(v["error"]["what_to_do"].as_str().unwrap().contains("--help"));
    failed(&home.run(&["--json", "volume", "1", "2"]), 2);
    // the group flags need a number, and only one of them at a time: caught before any speaker is asked
    failed(&home.run(&["--json", "volume", "--level-all"]), 2);
    failed(&home.run(&["--json", "volume", "--room-only"]), 2);
    failed(&home.run(&["--json", "volume", "20", "--room-only", "--level-all"]), 2);
    // without --json the plain message stays on stderr
    let plain = home.run(&["bogus"]);
    assert_eq!(plain.status.code(), Some(2));
    assert!(plain.stdout.is_empty() && !plain.stderr.is_empty());
}

#[test]
fn help_and_the_version_are_still_text() {
    let home = Home::new("help");
    for args in [&["--json", "--help"][..], &["--json", "--version"]] {
        let o = home.run(args);
        assert_eq!(o.status.code(), Some(0));
        assert!(!stdout(&o).starts_with('{'), "{args:?}");
    }
}

#[test]
fn profiles_and_automatic_rules_work_without_a_speaker() {
    let home = Home::new("local");
    let v = one_line(&home.run(&["--json", "profiles"]));
    let names: Vec<&str> = v["profiles"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["film", "music", "late", "party"]);

    let o = home.run(&["--json", "auto", "add", "tv", "22:00-07:00", "late"]);
    let v = one_line(&o);
    assert_eq!(v["ok"], true);
    assert!(v["message"].as_str().unwrap().contains("22:00"), "{v}");
    assert_eq!(o.status.code(), Some(0));

    // listing the rules asks no speaker and searches for none: nothing is remembered here, so nothing is asked
    let v = one_line(&home.run(&["--json", "auto", "list"]));
    assert_eq!(v["rules"][0]["never_fires"], serde_json::Value::Null, "{v}");
    assert!(!home.0.join("speaker").exists(), "no speaker was remembered by listing");

    let o = home.run(&["--json", "auto", "remove", "7"]);
    assert_eq!(o.status.code(), Some(1));
    failed(&o, 1);

    let o = home.run(&["--json", "auto", "remove", "1"]);
    assert_eq!(one_line(&o)["ok"], true);
}

#[test]
fn removing_a_saved_profile_asks_a_speaker_nothing_and_needs_a_yes_without_a_keyboard() {
    let home = Home::new("remove-profile");
    let profiles = home.0.join("profiles");
    std::fs::create_dir_all(&profiles).unwrap();
    for name in ["mine", "used", "other"] {
        std::fs::write(profiles.join(format!("{name}.kv")), "sub=1\n").unwrap();
    }
    assert_eq!(one_line(&home.run(&["--json", "auto", "add", "tv", "22:00-07:00", "used"]))["ok"], true);

    // no keyboard and no --yes: nothing is removed, and the code says to add --yes
    let o = home.run(&["--json", "remove", "mine"]);
    assert_eq!(failed(&o, 1)["error"]["code"], "needs_yes");
    assert!(profiles.join("mine.kv").exists());
    // the same in plain text: nobody to ask is an error, never "nothing changed"
    let o = home.run(&["remove", "mine"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stderr).contains("--yes") && profiles.join("mine.kv").exists());

    // what can't go says why before it asks anything
    assert_eq!(failed(&home.run(&["--json", "remove", "film", "--yes"]), 1)["error"]["code"], "failed");
    assert_eq!(failed(&home.run(&["--json", "remove", "nothing", "--yes"]), 1)["error"]["code"], "no_such_profile");
    let v = failed(&home.run(&["--json", "remove", "used", "--yes"]), 1);
    assert_eq!(v["error"]["code"], "profile_in_use");
    assert!(v["error"]["message"].as_str().unwrap().contains("rule 1"), "{v}");
    assert!(profiles.join("used.kv").exists());
    assert!(profiles.join("../profiles").read_dir().unwrap().count() == 3);

    let v = one_line(&home.run(&["--json", "remove", "mine", "--yes"]));
    assert_eq!(v["ok"], true);
    assert!(!profiles.join("mine.kv").exists() && profiles.join("other.kv").exists());
    // the rule goes first, then the profile it used can go: plain text, short flag
    assert_eq!(one_line(&home.run(&["--json", "auto", "remove", "1"]))["ok"], true);
    let o = home.run(&["remove", "used", "-y"]);
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(stdout(&o).contains("Removed the profile 'used'") && !profiles.join("used.kv").exists());
    assert!(!home.0.join("speaker").exists(), "no speaker was looked for");
}

#[test]
fn the_history_works_without_a_speaker_and_never_replaces_a_file() {
    let home = Home::new("history");
    let v = one_line(&home.run(&["--json", "history"]));
    assert_eq!((v["enabled"].clone(), v["kept"].clone(), v["entries"].as_array().unwrap().len()), (false.into(), 0.into(), 0));
    // recording needs it to be on, and says so before it looks for a speaker
    let o = home.run(&["history", "record"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stderr).contains("sonostune history on"), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(!home.0.join("speaker").exists());

    let v = one_line(&home.run(&["--json", "history", "on"]));
    assert_eq!(v["ok"], true);
    assert!(home.0.join("history-on").exists());
    std::fs::write(home.0.join("history.txt"), "1796760840\tLiving Room\tqueue\tSo What\tMiles Davis\tKind of Blue\n1796760900\tDen\tradio\tNaima\tColtrane\tRadio 2\n").unwrap();
    let v = one_line(&home.run(&["--json", "history"]));
    assert_eq!((v["kept"].clone(), v["matching"].clone()), (2.into(), 2.into()));
    assert_eq!(v["entries"][0]["title"], "Naima", "newest first");
    assert_eq!(v["entries"][0]["time"], "2026-12-08T20:15:00Z");
    assert_eq!(v["entries"][1]["room"], "Living Room");
    let v = one_line(&home.run(&["--json", "history", "search", "miles", "BLUE"]));
    assert_eq!((v["matching"].clone(), v["entries"][0]["title"].clone()), (1.into(), "So What".into()));
    let v = one_line(&home.run(&["--json", "history", "show", "--limit", "1"]));
    assert_eq!((v["entries"].as_array().unwrap().len(), v["matching"].clone()), (1, 2.into()));
    let text = stdout(&home.run(&["history", "radio"]));
    assert!(text.contains("Naima by Coltrane, on Radio 2") && !text.contains("So What"), "words straight after history: {text}");
    let text = stdout(&home.run(&["history", "search", "radio"]));
    assert!(text.contains("Naima by Coltrane, on Radio 2") && !text.contains("So What"), "{text}");

    let csv = home.0.join("out.csv");
    let csv_arg = csv.to_str().unwrap();
    let v = one_line(&home.run(&["--json", "history", "export", csv_arg]));
    assert_eq!(v["ok"], true);
    let body = std::fs::read_to_string(&csv).unwrap();
    assert!(body.starts_with("\u{feff}time,room,source,title,artist,album\r\n2026-12-08T20:15:00Z,Den,radio,Naima,Coltrane,Radio 2\r\n"), "{body}");
    std::fs::write(&csv, "mine").unwrap();
    failed(&home.run(&["--json", "history", "export", csv_arg]), 1);
    assert_eq!(std::fs::read_to_string(&csv).unwrap(), "mine", "a file that was there is kept");

    one_line(&home.run(&["--json", "history", "off"]));
    assert!(!home.0.join("history-on").exists());
    assert!(home.0.join("history.txt").exists(), "off keeps what was kept");
    let v = one_line(&home.run(&["--json", "history", "clear"]));
    assert!(v["message"].as_str().unwrap().contains('2'), "{v}");
    assert!(!home.0.join("history.txt").exists());
}

#[cfg(feature = "measure")]
#[test]
fn compare_with_one_file_is_an_error_object_and_reads_no_speaker() {
    let v = failed(&Home::new("compare").run(&["--json", "compare", "before.csv"]), 1);
    assert!(v["error"]["message"].as_str().unwrap().starts_with("Give two files"), "{v}");
    assert!(v["error"]["what_to_do"].as_str().unwrap().contains("sonostune compare before.csv after.csv"));
}

/// No home folder and no SONOSTUNE_CONFIG: `paths` says there is no settings folder, names the variable, and shows no made-up folder.
#[test]
fn paths_without_a_home_folder_says_so() {
    let o = Command::new(env!("CARGO_BIN_EXE_sonostune")).env("SONOSTUNE_LANGUAGE", "en").arg("paths").env_clear().env("SONOSTUNE_LANGUAGE", "en").env("SONOSTUNE_NO_NETWORK", "1").output().unwrap();
    let text = stdout(&o);
    assert!(text.contains("no settings folder") || text.contains("There is no settings folder"), "{text}");
    assert!(text.contains("SONOSTUNE_CONFIG"), "{text}");
    assert!(!text.contains("profiles"), "no folder is listed: {text}");
    assert!(!std::path::Path::new("no-settings-folder").exists());
}

/// The guard the tests rely on: with SONOSTUNE_NO_NETWORK set, a command that needs a speaker fails at once and
/// never searches or connects. `say` and `announce` are in the list because they make noise on a speaker.
#[test]
fn with_the_network_off_a_command_that_needs_a_speaker_fails_at_once() {
    let home = Home::new("guard");
    let song = home.0.join("bell.mp3");
    std::fs::write(&song, b"ID3").unwrap();
    let song = song.to_str().unwrap().to_string();
    let cmds: Vec<Vec<&str>> = vec![
        vec!["--json", "status"],
        vec!["--json", "volume", "20"],
        vec!["--json", "mute"],
        vec!["--json", "unmute"],
        vec!["--json", "unmute", "--room-only"],
        vec!["--json", "--room", "192.0.2.1", "now"],
        vec!["--json", "say", "hello"],
        vec!["--json", "say", "hello", "--all"],
        vec!["--json", "announce", &song],
        vec!["--json", "announce", &song, "--all", "--volume", "30"],
        vec!["--json", "pause", "--all"],
        vec!["--json", "rooms"],
    ];
    for args in cmds {
        let t0 = std::time::Instant::now();
        let o = home.run(&args);
        assert!(t0.elapsed() < std::time::Duration::from_secs(5), "{args:?} took {:?}", t0.elapsed());
        assert_ne!(o.status.code(), Some(0), "{args:?} must not succeed: {}", stdout(&o));
        let text = stdout(&o);
        assert!(text.contains("\"error\"") || text.contains("\"ok\":false"), "{args:?}: {text}");
    }
}

/// `tuning watch` listens to speakers: with the network off it fails at once, and a length that can't be read is
/// said before anything is looked for.
#[test]
fn tuning_watch_asks_the_network_guard_and_reads_its_length_first() {
    let home = Home::new("watch-guard");
    let t0 = std::time::Instant::now();
    let o = home.run(&["--room", "192.0.2.1", "tuning", "watch"]);
    assert!(t0.elapsed() < std::time::Duration::from_secs(5), "took {:?}", t0.elapsed());
    assert_ne!(o.status.code(), Some(0));
    let said = format!("{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    assert!(said.contains("SONOSTUNE_NO_NETWORK"), "{said}");
    let o = home.run(&["tuning", "watch", "--for", "soon"]);
    assert_ne!(o.status.code(), Some(0));
    let said = format!("{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    assert!(said.contains("soon") && !said.contains("SONOSTUNE_NO_NETWORK"), "{said}");
    // the files of a watch are never made when it could not start
    assert!(!home.0.join("tuning").exists(), "no watch file");
}

/// Every error `tuning watch` ends with goes through the one place that takes an address out: a length that is an address (what a
/// person typed in the wrong box) is said back without it.
#[test]
fn tuning_watch_shows_no_address_in_an_error_that_ends_it() {
    let home = Home::new("watch-no-address");
    let o = home.run(&["tuning", "watch", "--for", "192.168.9.9"]);
    assert_ne!(o.status.code(), Some(0));
    let said = format!("{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    assert!(said.contains("(address hidden)") && !said.contains("192.168.9.9"), "{said}");
}

/// With the switch on, the error says why, so a person who left it set knows what to do.
#[test]
fn the_switch_is_named_in_the_error() {
    let home = Home::new("guard-says");
    let o = home.run(&["--json", "--room", "192.0.2.1", "now"]);
    assert!(stdout(&o).contains("SONOSTUNE_NO_NETWORK"), "{}", stdout(&o));
}

#[test]
fn version_says_the_version_and_asks_nobody() {
    let home = Home::new("version");
    let o = home.run(&["--json", "version"]);
    assert_eq!(o.status.code(), Some(0));
    let v = one_line(&o);
    assert_eq!(v["sonostune"], env!("CARGO_PKG_VERSION"));
    assert_eq!(v["checked"], false);
    assert!(v["latest"].is_null() && v["newer"].is_null() && v["page"].is_null());
    let plain = home.run(&["version"]);
    assert!(stdout(&plain).contains(env!("CARGO_PKG_VERSION")), "{}", stdout(&plain));
}

#[test]
fn version_check_never_reaches_the_network_when_the_guard_is_on() {
    let home = Home::new("version-check");
    let o = home.run(&["--json", "version", "--check"]);
    let v = failed(&o, 1);
    assert_eq!(v["error"]["code"], "speaker_said_no", "{v}");
    let plain = home.run(&["version", "--check"]);
    assert_eq!(plain.status.code(), Some(1));
    assert!(stdout(&plain).is_empty(), "nothing on stdout: {}", stdout(&plain));
}

/// Another copy of sonostune holds the history: emptying it says so in whole sentences, in the command line and in `--json`, and
/// nothing is emptied. (The wait for the lock is three seconds each time.)
#[test]
fn emptying_a_history_that_another_copy_is_using_says_what_happened_and_what_to_do() {
    use sonostune::adapters::store::FileStore;
    use sonostune::app::ports::{LockOutcome, Store};
    let home = Home::new("history-busy");
    std::fs::write(home.0.join("history.txt"), "1796760840\tLiving Room\tqueue\tSo What\tMiles Davis\tKind of Blue\n").unwrap();
    let held = match FileStore::at(&home.0).lock_raw("history").unwrap() {
        LockOutcome::Got(g) => g,
        _ => panic!("the lock is free"),
    };
    let o = home.run(&["history", "clear"]);
    assert_eq!(o.status.code(), Some(1));
    let said = String::from_utf8_lossy(&o.stderr).to_string();
    assert!(said.contains("The history was not emptied, because another copy of sonostune was using it just then. Nothing was removed. Wait a moment and try again."), "{said}");
    assert!(!said.contains("was using the list"), "not the fragment: {said}");
    let v = failed(&home.run(&["--json", "history", "clear"]), 1);
    assert!(v["error"]["message"].as_str().unwrap().contains("The history was not emptied"), "{v}");
    let o = Command::new(env!("CARGO_BIN_EXE_sonostune")).env("SONOSTUNE_LANGUAGE", "nl").args(["history", "clear"]).env("SONOSTUNE_NO_NETWORK", "1").env("SONOSTUNE_CONFIG", &home.0).output().unwrap();
    let said = String::from_utf8_lossy(&o.stderr).to_string();
    assert!(said.contains("De geschiedenis is niet leeggemaakt") && said.contains("Wacht even en probeer het opnieuw."), "{said}");
    assert!(std::fs::read_to_string(home.0.join("history.txt")).unwrap().contains("So What"), "nothing was emptied");
    drop(held);
    let o = home.run(&["history", "clear"]);
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(!home.0.join("history.txt").exists());
}

#[test]
fn changing_and_snoozing_an_alarm_with_no_speaker_is_an_error_object() {
    let home = Home::new("alarm-edit");
    for args in [&["--json", "alarm", "edit", "14", "07:45"][..], &["--json", "alarm", "snooze", "5m"]] {
        let v = failed(&home.run(args), 1);
        assert!(v["error"]["message"].as_str().unwrap().contains("SONOSTUNE_NO_NETWORK"), "nothing is sent: {v}");
    }
    // a command line that makes no sense is a usage error, also in JSON
    let o = home.run(&["--json", "alarm", "edit", "14", "--play", "A", "--chime"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(stdout(&o).contains("\"code\":\"usage\""), "{}", stdout(&o));
}
