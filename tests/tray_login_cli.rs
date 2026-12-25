//! `sonostune tray login` from the outside, with the network off (`SONOSTUNE_NO_NETWORK`). It changes or asks the computer's login
//! items, so it must refuse before it does either, like the service's commands. The settings folder is a fresh temporary one.
#![cfg(feature = "tray")]

use std::path::PathBuf;
use std::process::{Command, Output};

struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Home {
        let dir = std::env::temp_dir().join(format!("sonostune-tray-login-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Home(dir)
    }

    fn run(&self, args: &[&str]) -> Output {
        // HOME points into the temporary folder too, so even a mistake would write there and not into the real home
        Command::new(env!("CARGO_BIN_EXE_sonostune"))
            .env("SONOSTUNE_LANGUAGE", "en")
            .args(args)
            .env("SONOSTUNE_NO_NETWORK", "1")
            .env("SONOSTUNE_CONFIG", &self.0)
            .env("HOME", &self.0)
            .env_remove("NO_COLOR")
            .output()
            .unwrap()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn login_on_off_and_status_refuse_before_they_touch_the_login_items() {
    for (name, args) in [("on", vec!["tray", "login", "on"]), ("off", vec!["tray", "login", "off"]), ("status", vec!["tray", "login", "status"]), ("alone", vec!["tray", "login"])] {
        let home = Home::new(name);
        let o = home.run(&args);
        let (out, err) = (String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        assert!(!o.status.success(), "{args:?} must refuse: {out} {err}");
        assert!(err.contains("SONOSTUNE_NO_NETWORK") || out.contains("SONOSTUNE_NO_NETWORK"), "{args:?} says why: {out} {err}");
        assert_eq!(std::fs::read_dir(&home.0).unwrap().count(), 0, "{args:?} left something behind");
    }
}

#[test]
fn the_icon_itself_is_not_for_json() {
    for args in [&["--json", "tray"][..], &["--json", "tray", "login", "on"], &["--json", "tray", "login"]] {
        let o = Home::new("json").run(args);
        assert_eq!(o.status.code(), Some(1), "{args:?}");
        let out = String::from_utf8_lossy(&o.stdout);
        let v: serde_json::Value = serde_json::from_str(out.lines().next().unwrap_or("")).unwrap_or_else(|e| panic!("{args:?}: {e}: {out}"));
        assert_eq!(v["error"]["code"], "not_for_json", "{args:?}: {out}");
        assert!(v["error"]["message"].as_str().unwrap().starts_with("--json doesn't work with "), "{args:?}: {out}");
        // the one that only prints a sentence is not told it keeps running
        let advice = v["error"]["what_to_do"].as_str().unwrap();
        assert_eq!(advice.contains("keeps running"), args.len() == 2, "{args:?}: {advice}");
    }
}

#[test]
fn the_words_of_the_sign_in_item_are_not_in_the_help_of_the_icon_but_its_login_command_is() {
    let o = Home::new("help").run(&["tray", "--help"]);
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.contains("login"), "{out}");
    assert!(!out.contains("at-sign-in"), "the flag the item passes is for the item: {out}");
}
