//! `sonostune tray keys` from the outside. It only writes a small file in the settings folder: no network, no login item, no icon.
//! The settings folder is a fresh temporary one.
#![cfg(feature = "tray")]

use std::path::PathBuf;
use std::process::{Command, Output};

struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Home {
        let dir = std::env::temp_dir().join(format!("sonostune-tray-keys-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Home(dir)
    }

    fn run(&self, args: &[&str]) -> (bool, String) {
        let o: Output = Command::new(env!("CARGO_BIN_EXE_sonostune"))
            .env("SONOSTUNE_LANGUAGE", "en")
            .args(args)
            .env("SONOSTUNE_NO_NETWORK", "1")
            .env("SONOSTUNE_CONFIG", &self.0)
            .env("HOME", &self.0)
            .env_remove("NO_COLOR")
            .output()
            .unwrap();
        (o.status.success(), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn off_by_default_on_and_off_are_kept_and_say_what_it_costs() {
    let home = Home::new("flow");
    let (ok, said) = home.run(&["tray", "keys"]);
    assert!(ok && said.contains("are off") && said.contains("sonostune tray keys on"), "{said}");
    let (ok, said) = home.run(&["tray", "keys", "on"]);
    assert!(ok && said.contains("Spotify") && said.contains("sonostune tray keys off"), "{said}");
    assert!(said.contains("does not run") && said.contains("sonostune tray"), "no icon runs here, and it says so: {said}");
    let (_, said) = home.run(&["tray", "keys", "status"]);
    assert!(said.contains("are on"), "{said}");
    let (ok, said) = home.run(&["tray", "keys", "on"]);
    assert!(ok && said.contains("on already"), "{said}");
    let (ok, said) = home.run(&["tray", "keys", "off"]);
    assert!(ok && said.contains("are off") && said.contains("sonostune tray keys on"), "{said}");
    let (_, said) = home.run(&["tray", "keys", "off"]);
    assert!(said.contains("off already"), "{said}");
    let (_, said) = home.run(&["tray", "keys"]);
    assert!(said.contains("are off"), "{said}");
}

#[test]
fn it_is_not_for_json_and_does_not_leave_files_when_it_stays_off() {
    let home = Home::new("json");
    let (ok, _) = home.run(&["--json", "tray", "keys", "on"]);
    assert!(!ok);
    home.run(&["tray", "keys", "off"]);
    assert_eq!(std::fs::read_dir(&home.0).unwrap().count(), 0, "off leaves nothing behind");
}
