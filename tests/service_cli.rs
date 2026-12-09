//! The service commands from the outside, with the network off (`SONOSTUNE_NO_NETWORK`). The ones that change the
//! computer's login items, ask the system's tools, or open the speakers must refuse before they do any of it; the two
//! that only write a file in the settings folder (a pause, and its end) still work. The settings folder is a fresh
//! temporary one, so a test never touches the real login items, the real service or a real speaker.

use std::path::PathBuf;
use std::process::{Command, Output};

struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Home {
        let dir = std::env::temp_dir().join(format!("sonostune-service-{}-{name}", std::process::id()));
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

fn refused(home: &Home, args: &[&str]) {
    let o = home.run(args);
    let (out, err) = (String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    assert!(!o.status.success(), "{args:?} must refuse: {out} {err}");
    assert!(err.contains("SONOSTUNE_NO_NETWORK") || out.contains("SONOSTUNE_NO_NETWORK"), "{args:?} says why: {out} {err}");
    // nothing was started or kept
    assert_eq!(std::fs::read_dir(&home.0).unwrap().count(), 0, "{args:?} left something in the settings folder");
}

#[test]
fn install_refuses_before_it_touches_the_login_items() {
    refused(&Home::new("install"), &["service", "install"]);
}

#[test]
fn remove_refuses_before_it_stops_or_takes_away_anything() {
    refused(&Home::new("remove"), &["service", "remove"]);
}

#[test]
fn status_refuses_before_it_asks_the_systems_tools() {
    refused(&Home::new("status"), &["service", "status"]);
}

#[test]
fn run_refuses_before_it_takes_the_lock_or_opens_a_speaker() {
    refused(&Home::new("run"), &["service", "run"]);
}

#[test]
fn pause_and_resume_only_write_a_file_and_work_with_the_network_off() {
    let home = Home::new("pause");
    let o = home.run(&["service", "pause", "10"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(String::from_utf8_lossy(&o.stdout).contains("paused"), "{}", String::from_utf8_lossy(&o.stdout));
    let o = home.run(&["service", "resume"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    // a pause longer than a day is refused with what to do
    let o = home.run(&["service", "pause", "99999"]);
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("1440") || String::from_utf8_lossy(&o.stdout).contains("1440"), "{}", String::from_utf8_lossy(&o.stderr));
}
#[test]
fn the_bare_service_command_is_a_status_and_refuses_too() {
    refused(&Home::new("bare"), &["service"]);
}

#[test]
fn a_pause_is_only_a_note_in_the_settings_folder() {
    let home = Home::new("note");
    assert!(home.run(&["service", "pause", "5"]).status.success());
    assert!(std::fs::read_dir(&home.0).unwrap().count() > 0, "the pause is a note in the folder");
    assert!(home.run(&["service", "resume"]).status.success());
}
