//! The demo (`sonostune --demo`) runs with no network and leaves nothing behind.

use std::process::{Command, Output};
use std::time::Duration;

struct Home(std::path::PathBuf);

impl Home {
    fn new(name: &str) -> Home {
        let dir = std::env::temp_dir().join(format!("sonostune-demo-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Home(dir)
    }

    /// Run the program in the demo. English, no colour, and a settings folder we can check is still empty afterwards.
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_sonostune")).env("SONOSTUNE_LANGUAGE", "en")
            .arg("--demo")
            .args(args)
            .env("SONOSTUNE_CONFIG", &self.0)
            .env("LC_ALL", "en_US.UTF-8")
            .env("LANG", "en_US.UTF-8")
            .env("LANGUAGE", "en")
            .env("NO_COLOR", "1")
            .output()
            .unwrap()
    }

    fn untouched(&self) -> bool {
        std::fs::read_dir(&self.0).unwrap().next().is_none()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn a_closed_pipe_ends_quietly_like_sonostune_status_piped_to_head() {
    use std::process::Stdio;
    let home = Home::new("pipe");
    let mut child = Command::new(env!("CARGO_BIN_EXE_sonostune")).env("SONOSTUNE_LANGUAGE", "en")
        .args(["--demo", "status"])
        .env("SONOSTUNE_CONFIG", &home.0)
        .env("LC_ALL", "en_US.UTF-8")
        .env("LANGUAGE", "en")
        .env("NO_COLOR", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // the reader goes away before the first line is written, as `| head -0` does
    drop(child.stdout.take());
    let o = child.wait_with_output().unwrap();
    assert_eq!(err(&o), "", "no panic message, no error");
    assert_eq!(o.status.code(), Some(0));
}

#[test]
fn status_shows_a_made_up_speaker_and_says_demo() {
    let home = Home::new("status");
    let o = home.run(&["status"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    let text = out(&o);
    assert!(text.contains("DEMO"), "{text}");
    assert!(text.contains("Demo room") && text.contains("192.0.2.10"), "{text}");
    // the speaker has a sub and no surround speakers: only what it has is shown
    assert!(text.to_lowercase().contains("sub"), "{text}");
    assert!(!text.to_lowercase().contains("surrounds"), "{text}");
    assert!(home.untouched(), "the demo wrote to the settings folder");
}

#[test]
fn a_change_is_said_and_kept_in_memory_only() {
    let home = Home::new("change");
    let o = home.run(&["sub", "5"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(out(&o).contains("DEMO") && out(&o).contains("undo"), "{}", out(&o));
    // a new run starts from the made-up speaker again: nothing was saved
    let again = home.run(&["sub"]);
    assert!(out(&again).contains("sub is 3"), "{}", out(&again));
    assert!(home.untouched(), "the demo wrote to the settings folder");
}

#[test]
fn mute_and_unmute_say_what_they_did_and_change_nothing_on_disk() {
    let home = Home::new("mute");
    for (args, said) in [(&["mute"][..], "The sound is off."), (&["unmute"], "The sound is back on."), (&["unmute", "--room-only"], "The sound is back on.")] {
        let o = home.run(args);
        assert_eq!(o.status.code(), Some(0), "{args:?}: {}", err(&o));
        assert!(out(&o).contains(said), "{args:?}: {}", out(&o));
    }
    let o = home.run(&["--json", "unmute"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(out(&o).contains("\"demo\":true") && out(&o).contains("The sound is back on."), "{}", out(&o));
    assert!(home.untouched());
}

#[test]
fn a_setting_the_demo_speaker_does_not_have_says_so() {
    let home = Home::new("missing");
    let o = home.run(&["surrounds", "off"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("sonostune:"), "{}", err(&o));
    assert!(home.untouched());
}

#[test]
fn volume_profiles_now_and_rooms_work() {
    let home = Home::new("others");
    for args in [&["volume", "30"][..], &["film"], &["profiles"], &["now"], &["rooms"], &["use", "Demo room"]] {
        let o = home.run(args);
        assert_eq!(o.status.code(), Some(0), "{args:?}: {}", err(&o));
        assert!(out(&o).contains("DEMO"), "{args:?}: {}", out(&o));
    }
    assert!(home.untouched());
}

#[test]
fn the_demo_starts_on_a_song_and_the_tv_is_one_command_away() {
    let home = Home::new("music");
    let o = home.run(&["now"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    let text = out(&o);
    assert!(text.contains("Evening Drive") && text.contains("The Lantern Club") && text.contains("Night Shift"), "{text}");
    assert!(text.contains(" / "), "a position and a length are shown: {text}");
    for args in [&["pause"][..], &["resume"], &["next"], &["previous"], &["seek", "1:00"], &["tv"]] {
        let o = home.run(args);
        assert_eq!(o.status.code(), Some(0), "{args:?}: {}", err(&o));
    }
    assert!(home.untouched());
}

#[test]
fn a_room_is_ignored_in_the_demo_and_it_says_so() {
    let home = Home::new("room");
    let o = home.run(&["--room", "Kitchen", "status"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(out(&o).contains("--room is ignored"), "{}", out(&o));
    // JSON stays one clean line
    let j = home.run(&["--room", "Kitchen", "--json", "status"]);
    assert_eq!(out(&j).trim().lines().count(), 1);
    assert!(home.untouched());
}

#[test]
fn json_says_demo_in_the_answer() {
    let home = Home::new("json");
    let o = home.run(&["--json", "status"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    let text = out(&o);
    assert_eq!(text.trim().lines().count(), 1, "{text}");
    let v: serde_json::Value = serde_json::from_str(text.trim()).unwrap();
    assert_eq!(v["demo"], true, "{text}");
    assert!(home.untouched());
}

#[test]
fn json_without_a_command_gives_the_same_advice_as_the_real_program() {
    let home = Home::new("json-bare");
    let o = home.run(&["--json"]);
    assert_eq!(o.status.code(), Some(1), "{}", err(&o));
    let v: serde_json::Value = serde_json::from_str(out(&o).trim()).unwrap();
    assert_eq!((v["demo"].as_bool(), v["error"]["code"].as_str()), (Some(true), Some("usage")), "{v}");
    assert_eq!(v["error"]["message"], "--json needs a command.");
    assert_eq!(v["error"]["what_to_do"], "Say what to show, for example: sonostune --demo --json status");
    assert!(home.untouched());
}

#[test]
fn a_command_that_streams_or_moves_is_refused_in_json_too() {
    let home = Home::new("json-events");
    for args in [&["--json", "events"][..], &["--json", "move", "Kitchen"], &["--json", "export", "film"]] {
        let started = std::time::Instant::now();
        let o = home.run(args);
        assert_eq!(o.status.code(), Some(1), "{args:?}");
        let v: serde_json::Value = serde_json::from_str(out(&o).trim()).unwrap_or_else(|e| panic!("{args:?}: {e}: {}", out(&o)));
        assert_eq!(v["demo"], true, "{args:?}");
        assert!(v["error"]["message"].as_str().unwrap_or_default().contains("not in the demo"), "{args:?}: {v}");
        assert!(started.elapsed() < Duration::from_secs(5));
    }
    assert!(home.untouched());
}

#[test]
fn json_codes_in_the_demo_are_the_ones_of_the_real_program() {
    let home = Home::new("json-codes");
    let code = |args: &[&str]| {
        let o = home.run(args);
        assert_eq!(o.status.code(), Some(1), "{args:?}");
        let v: serde_json::Value = serde_json::from_str(out(&o).trim()).unwrap_or_else(|e| panic!("{args:?}: {e}: {}", out(&o)));
        v["error"]["code"].as_str().unwrap_or_default().to_string()
    };
    // a command with no JSON answer is refused on principle, as outside the demo
    assert_eq!(code(&["--json", "play", "x.mp3"]), "not_for_json");
    // no command is a mistake in what was typed, not the speaker saying no
    assert_eq!(code(&["--json"]), "usage");
    assert!(home.untouched());
}

#[test]
fn deleting_a_playlist_in_the_demo_says_it_is_not_there_and_deletes_nothing() {
    let home = Home::new("playlist-delete");
    for args in [&["playlists", "Friday", "--delete", "--yes"][..], &["--json", "playlists", "Friday", "--delete", "--yes"]] {
        let o = home.run(args);
        assert_eq!(o.status.code(), Some(1), "{args:?}");
        let text = if args[0] == "--json" { out(&o) } else { err(&o) };
        assert!(text.contains("not in the demo") && text.contains("sonostune --demo status"), "{args:?}: {text}");
    }
    assert!(home.untouched());
}

#[test]
fn json_errors_say_demo_too() {
    let home = Home::new("json-error");
    let o = home.run(&["--json", "check"]);
    assert_eq!(o.status.code(), Some(1));
    let v: serde_json::Value = serde_json::from_str(out(&o).trim()).unwrap();
    assert_eq!(v["demo"], true);
}

#[cfg(feature = "measure")]
#[test]
fn measuring_shows_a_marked_made_up_result_and_plays_nothing() {
    let home = Home::new("measure");
    let o = home.run(&["measure"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    let text = out(&o);
    assert!(text.contains("DEMO") && text.contains("MADE-UP"), "{text}");
    assert!(text.contains("This result is made up") && text.contains("Nothing played"), "{text}");
    assert!(text.contains("Demo microphone"), "{text}");
    assert!(home.untouched(), "nothing is saved");
}

#[test]
fn a_command_that_is_not_in_the_demo_says_so_and_does_not_search() {
    let home = Home::new("not-here");
    for args in [&["play", "song.mp3"][..], &["check"], &["paths"], &["alarm"], &["auto", "list"], &["pause", "--all"], &["resume", "--all"], &["events"], &["export", "film"], &["import", "sonostune1:abc"], &["move", "Kitchen"], &["fade", "out", "10m"], &["fade", "in", "1m"], &["playlists", "Friday", "--delete"], &["playlists", "1", "--delete", "--yes"]] {
        let started = std::time::Instant::now();
        let o = home.run(args);
        assert_eq!(o.status.code(), Some(1), "{args:?}");
        assert!(err(&o).contains("not in the demo") && err(&o).contains("sonostune --demo status"), "{args:?}: {}", err(&o));
        // a search for speakers waits for answers: this must come back at once
        assert!(started.elapsed() < Duration::from_secs(5), "{args:?} took {:?}", started.elapsed());
    }
    assert!(home.untouched());
}

/// Once the run is a demo, every door to the network is shut: each of these would otherwise open a socket.
/// This test file's own process is the demo here, so it only has tests that expect that.
#[test]
fn every_way_to_the_network_is_refused_in_the_demo() {
    use sonostune::app::ports::{Network, Speaker, Web};
    use sonostune::adapters::upnp::{http, UpnpNetwork, UpnpSpeaker};

    sonostune::adapters::demo::enter();
    let says_demo = |what: &str, e: Box<dyn std::error::Error + Send + Sync>| {
        let text = e.to_string();
        assert!(text.contains("never uses the network"), "{what}: {text}");
    };

    says_demo("search", UpnpNetwork.find().expect_err("a search must not run"));
    says_demo("resolve", UpnpNetwork.resolve("192.0.2.77").expect_err("must not connect"));
    says_demo("get", http::get("192.0.2.77", "/", Duration::from_millis(50)).expect_err("must not connect"));
    says_demo("speaker", UpnpSpeaker::new(sonostune::adapters::demo::player()).read().expect_err("must not talk to a speaker"));
    let link = sonostune::domain::link::parse("http://192.0.2.77/radio").unwrap();
    says_demo("web", sonostune::adapters::web::WebLinks.probe(&link, Duration::from_millis(50)).expect_err("must not fetch"));
    says_demo("art", sonostune::adapters::art::fetch("http://192.0.2.77:1400/a.jpg", "192.0.2.77:1400".parse().unwrap(), Duration::from_millis(50), 1000).expect_err("must not fetch"));
    says_demo("file server", sonostune::adapters::fileserver::lan_ip_toward("192.0.2.77").expect_err("must not open a socket"));
    says_demo("live updates", match sonostune::adapters::upnp::events::Listener::start("127.0.0.1".parse().unwrap(), "127.0.0.1".parse().unwrap()) {
        Err(e) => e,
        Ok(_) => panic!("must not listen"),
    });
}

#[test]
fn shuffle_repeat_and_crossfade_show_and_change_in_the_demo() {
    let home = Home::new("playmode");
    let o = home.run(&["shuffle"]);
    assert!(o.status.success() && out(&o).contains("shuffle is off in"), "{} {}", out(&o), err(&o));
    let o = home.run(&["repeat"]);
    assert!(out(&o).contains("repeat is on for the whole queue"), "{}", out(&o));
    // each run is a new demo, so a change shows in its own answer
    let o = home.run(&["repeat", "one"]);
    assert!(out(&o).contains("repeat is on for the same track"), "{}", out(&o));
    let o = home.run(&["--json", "shuffle", "on"]);
    let v: serde_json::Value = serde_json::from_str(out(&o).trim()).unwrap();
    assert_eq!((v["ok"].clone(), v["shuffle"].clone(), v["repeat"].clone(), v["crossfade"].clone()), (true.into(), true.into(), "all".into(), true.into()), "{v}");
    let o = home.run(&["crossfade", "off"]);
    assert!(out(&o).contains("crossfade is off"), "{}", out(&o));
    // a word it does not know says what to type, and nothing changes
    let o = home.run(&["shuffle", "sideways"]);
    assert!(!o.status.success() && err(&o).contains("Type on or off"), "{} {}", out(&o), err(&o));
    assert!(home.untouched(), "the demo wrote to the settings folder; the last answer was: {} {}", out(&o), err(&o));
}

#[test]
fn scenes_work_in_the_demo_on_the_made_up_room_and_leave_nothing_behind() {
    let home = Home::new("scenes");
    let o = home.run(&["scene", "list"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(out(&o).contains("Evening"), "{}", out(&o));
    let o = home.run(&["scene", "run", "Evening", "--dry-run"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(out(&o).contains("goes to volume 20"), "{}", out(&o));
    let o = home.run(&["scene", "run", "Evening"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(out(&o).contains("Scene Evening is on"), "{}", out(&o));
    // a later `undo` is a new run of the demo and has nothing to take back, so the answer does not offer it as a way back
    assert!(out(&o).contains("nothing to take back later") && !out(&o).contains("To take it back"), "{}", out(&o));
    let o = home.run(&["--json", "scene", "run", "Evening"]);
    let v: serde_json::Value = serde_json::from_str(out(&o).trim()).unwrap();
    assert_eq!((v["demo"].clone(), v["ok"].clone(), v["undoable"].clone()), (true.into(), true.into(), false.into()), "{v}");
    let o = home.run(&["undo"]);
    assert_ne!(o.status.code(), Some(0), "{}", out(&o));
    assert!(err(&o).contains("nothing to undo yet") || out(&o).contains("nothing to undo"), "{} {}", err(&o), out(&o));
    let o = home.run(&["scene", "save", "Mine"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    let o = home.run(&["scene", "remove", "Evening", "--yes"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(home.untouched());
}
