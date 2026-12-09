//! Tab completion from the outside: the real program makes a script for each shell that names every command,
//! and answers what to offer from the settings folder alone. Nothing here touches the network (no speaker is asked,
//! and SONOSTUNE_NO_NETWORK is set): the settings folder is a fresh temporary one.

use std::path::PathBuf;
use std::process::{Command, Output};

struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Home {
        let dir = std::env::temp_dir().join(format!("sonostune-complete-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Home(dir)
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_sonostune")).args(args).env("SONOSTUNE_NO_NETWORK", "1").env("SONOSTUNE_CONFIG", &self.0).output().unwrap()
    }

    /// What Tab offers after `words`, one per line.
    fn tab(&self, words: &[&str], current: &str) -> Vec<String> {
        let current = format!("--current={current}");
        let mut args = vec!["complete", current.as_str(), "--"];
        args.extend(words);
        let o = self.run(&args);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8(o.stdout).unwrap().lines().map(String::from).collect()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_script_is_made_for_each_shell_and_the_program_names_every_command() {
    let home = Home::new("scripts");
    // the commands as the program lists them: the first word of each line of the grouped help
    let help = String::from_utf8(home.run(&["--help"]).stdout).unwrap();
    let commands: Vec<&str> = help.lines().take_while(|l| *l != "Options:").filter(|l| l.starts_with("  ") && !l.starts_with("   ")).filter_map(|l| l.split_whitespace().next()).filter(|c| !c.starts_with('-') && *c != "help").collect();
    assert!(commands.len() > 40, "{commands:?}");
    let offered = home.tab(&["sonostune"], "");
    for c in &commands {
        assert!(offered.iter().any(|o| o == c), "tab does not offer {c}: {offered:?}");
    }
    assert!(!offered.iter().any(|o| o == "complete"), "the hidden command is offered");
    for shell in ["bash", "zsh", "fish", "powershell"] {
        let o = home.run(&["completions", shell]);
        assert!(o.status.success(), "{shell}");
        let script = String::from_utf8(o.stdout).unwrap();
        assert!(script.contains("sonostune complete") && script.contains("--current"), "{shell}: {script}");
    }
}

/// The script must at least parse in the shells that are installed here; the others are skipped.
#[test]
fn the_scripts_parse_in_the_shells_that_are_installed() {
    let home = Home::new("syntax");
    for (shell, name) in [("bash", "bash"), ("zsh", "zsh"), ("fish", "fish")] {
        let script = home.0.join(format!("script-{shell}"));
        std::fs::write(&script, home.run(&["completions", shell]).stdout).unwrap();
        match Command::new(name).arg("-n").arg(&script).output() {
            Ok(o) => assert!(o.status.success(), "{shell} -n: {}", String::from_utf8_lossy(&o.stderr)),
            Err(_) => eprintln!("{shell} is not installed: skipped"),
        }
    }
}

#[test]
fn an_option_of_a_nested_command_and_the_room_of_line_in_complete() {
    let home = Home::new("nested");
    assert_eq!(home.tab(&["sonostune", "alarm", "add", "07:30"], "--da"), ["--days"]);
    assert!(home.tab(&["sonostune", "line-in", "--from"], "").is_empty());
    std::fs::write(home.0.join("house"), "192.168.1.21\tRINCON_B\tShed\n").unwrap();
    assert_eq!(home.tab(&["sonostune", "line-in", "--from"], ""), ["Shed"]);
}

#[test]
fn an_unknown_shell_is_refused_and_says_which_there_are() {
    let o = Home::new("refused").run(&["completions", "tcsh"]);
    assert_eq!(o.status.code(), Some(2));
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("bash") && err.contains("zsh") && err.contains("fish") && err.contains("powershell"), "{err}");
}

#[test]
fn profile_names_come_from_the_settings_folder_and_built_in_ones_are_always_there() {
    let home = Home::new("profiles");
    assert_eq!(home.tab(&["sonostune", "profile"], ""), ["film", "late", "music", "party"]);
    std::fs::create_dir_all(home.0.join("profiles")).unwrap();
    std::fs::write(home.0.join("profiles").join("movie night.kv"), "bass=2\n").unwrap();
    assert_eq!(home.tab(&["sonostune", "profile"], "m"), ["movie night", "music"]);
    assert_eq!(home.tab(&["sonostune", "--json", "export"], "mo"), ["movie night"]);
}

#[test]
fn room_names_come_from_the_kept_house_and_nothing_is_kept_means_nothing_is_offered() {
    let home = Home::new("rooms");
    assert!(home.tab(&["sonostune", "use"], "").is_empty());
    assert!(home.tab(&["sonostune", "--room"], "").is_empty());
    std::fs::write(home.0.join("house"), "192.168.1.20\tRINCON_A\tLiving Room\n192.168.1.21\tRINCON_B\tKitchen\n").unwrap();
    assert_eq!(home.tab(&["sonostune", "use"], ""), ["Kitchen", "Living Room"]);
    assert_eq!(home.tab(&["sonostune", "--room"], "li"), ["Living Room"]);
}
