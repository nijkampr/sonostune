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
        Command::new(env!("CARGO_BIN_EXE_sonostune")).env("SONOSTUNE_LANGUAGE", "en").args(args).env("SONOSTUNE_NO_NETWORK", "1").env("SONOSTUNE_CONFIG", &self.0).output().unwrap()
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
#[cfg(unix)]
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

/// Tricky names through the real bash script, with a fake `sonostune` that prints them: they must come back whole,
/// escaped for the command line, with nothing run and nothing expanded to file names.
#[cfg(unix)]
#[test]
fn bash_gets_tricky_names_back_escaped_and_never_runs_or_expands_them() {
    if Command::new("bash").arg("--version").output().is_err() {
        eprintln!("bash is not installed: skipped");
        return;
    }
    let home = Home::new("bash-names");
    let dir = home.0.join("work");
    std::fs::create_dir_all(&dir).unwrap();
    // files that a loose "*" would expand to
    std::fs::write(dir.join("file1"), "").unwrap();
    std::fs::write(dir.join("file2"), "").unwrap();
    std::fs::write(home.0.join("script.bash"), home.run(&["completions", "bash"]).stdout).unwrap();
    let names = ["a`b", "$(touch RAN)", "*", "-x", "it's", "a b", "it\u{2019}s"];
    let fake: String = names.iter().map(|n| format!("'{}' ", n.replace('\'', "'\\''"))).collect();
    let driver = format!(
        "sonostune() {{ printf '%s\\n' {fake}; }}\nsource ../script.bash\nCOMP_WORDS=(sonostune use \"\"); COMP_CWORD=2\n_sonostune\nfor r in \"${{COMPREPLY[@]}}\"; do eval \"printf '%s\\\\n' $r\"; done\n"
    );
    std::fs::write(home.0.join("driver.bash"), driver).unwrap();
    let o = Command::new("bash").arg("../driver.bash").current_dir(&dir).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let got: Vec<String> = String::from_utf8(o.stdout).unwrap().lines().map(String::from).collect();
    assert_eq!(got, names, "stderr: {}", String::from_utf8_lossy(&o.stderr));
    assert!(!dir.join("RAN").exists(), "a name was run as a command");
}

/// The same through PowerShell, when it is installed: a quote or a curly quote in a name must stay inside the quotes.
#[cfg(unix)]
#[test]
fn powershell_quotes_tricky_names_so_they_are_never_code() {
    if Command::new("pwsh").arg("-NoProfile").arg("-Command").arg("1").output().is_err() {
        eprintln!("pwsh is not installed: skipped");
        return;
    }
    let home = Home::new("pwsh-names");
    // a real program called sonostune that prints the names, found before anything else on the path
    let bin = home.0.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let shim = bin.join("sonostune");
    std::fs::write(&shim, "#!/bin/sh\nprintf '%s\\n' \"Bob's room\" \"it\u{2019}s\" \"Tom;Jerry\" \"a b\" plain\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(home.0.join("script.ps1"), home.run(&["completions", "powershell"]).stdout).unwrap();
    let driver = ". ./script.ps1\n$r = [System.Management.Automation.CommandCompletion]::CompleteInput('sonostune use ', 14, $null)\n$r.CompletionMatches | ForEach-Object { $_.CompletionText }\n";
    std::fs::write(home.0.join("driver.ps1"), driver).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    let mut child = Command::new("pwsh")
        .args(["-NoProfile", "-NonInteractive", "-File", "driver.ps1"])
        .current_dir(&home.0)
        .env("PATH", path)
        .env("POWERSHELL_TELEMETRY_OPTOUT", "1")
        .env("POWERSHELL_UPDATECHECK", "Off")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    // read the pipes on threads so a full pipe cannot hold pwsh up, and give it a minute
    let (mut out, mut err) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
    let out_thread = std::thread::spawn(move || {
        let mut v = Vec::new();
        std::io::Read::read_to_end(&mut out, &mut v).ok();
        v
    });
    let err_thread = std::thread::spawn(move || {
        let mut v = Vec::new();
        std::io::Read::read_to_end(&mut err, &mut v).ok();
        v
    });
    let started = std::time::Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().unwrap() {
            break s;
        }
        if started.elapsed() > std::time::Duration::from_secs(60) {
            let _ = child.kill();
            let _ = child.wait();
            panic!("pwsh did not finish in 60 seconds and was stopped");
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    let o = Output { status, stdout: out_thread.join().unwrap(), stderr: err_thread.join().unwrap() };
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let got = String::from_utf8(o.stdout).unwrap();
    let got: Vec<&str> = got.lines().collect();
    assert_eq!(got, ["'Bob''s room'", "'it\u{2019}\u{2019}s'", "'Tom;Jerry'", "'a b'", "plain"], "{}", String::from_utf8_lossy(&o.stderr));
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

#[test]
fn a_with_before_the_time_says_where_with_goes_in_text_and_in_json() {
    let home = Home::new("with-last");
    let o = home.run(&["alarm", "add", "--with", "Kitchen"]);
    let (err, code) = (String::from_utf8_lossy(&o.stderr).to_string(), o.status.code());
    assert_eq!(code, Some(2), "{err}");
    assert!(err.contains("--with takes every word after it as a room, so put it last"), "{err}");
    // the same hint is the advice in the JSON error
    let o = home.run(&["--json", "alarm", "add", "--with", "Kitchen"]);
    let out = String::from_utf8_lossy(&o.stdout).to_string();
    assert_eq!(o.status.code(), Some(2), "{out}");
    assert!(out.contains("\"code\":\"usage\"") && out.contains("put it last, after the time"), "{out}");
    // another missing argument gets no such hint, in either mode
    for args in [vec!["alarm", "add"], vec!["--json", "alarm", "add"]] {
        let o = home.run(&args);
        let all = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        assert!(!all.contains("put it last"), "{all}");
    }
}
