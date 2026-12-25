//! Words and lines of a command that a person pastes into a terminal: one rule for every printed command, so a
//! room, scene, profile or favourite name with a space, a quote, a `$` or a leading dash still gives a command that works.

/// A name as one word of a command a person pastes. On Mac and Linux that is single quotes, in which a shell
/// reads nothing but the closing quote as more than text: each ' becomes '\'' . On Windows single quotes mean
/// nothing to cmd.exe, so it is double quotes there. No quoting works in both cmd.exe and PowerShell for a name with
/// a quote mark, a ` or a $( and a name can come from someone else on the network: such a character becomes a ?, so the
/// pasted command finds no such name instead of running a part of it. Any other $ stays: ids of music servers hold them
/// (`64$0$1`). They work in cmd.exe; PowerShell fills in a variable there, which gives a wrong name but runs nothing.
pub fn shell_word(name: &str) -> String {
    if cfg!(windows) {
        double_quoted(name)
    } else {
        single_quoted(name)
    }
}

/// A word for a command line a person pastes: as it is when a shell reads it as one plain word, else quoted the way
/// `shell_word` does for this system (names and ids can hold quotes, `$`, `&` and spaces). A word that starts with `=` is quoted
/// too: zsh, the shell of a Mac, reads `=x` as "where is the program x". So is a word with a `,` or an `@` (PowerShell makes
/// two words of `9,--days`, and `@` starts a list there) or, on Windows, a `%` (cmd.exe fills in `%NAME%`,
/// which can hold a space).
pub fn quoted(s: &str) -> String {
    if !s.is_empty() && !s.starts_with('=') && s.chars().all(|c| c.is_alphanumeric() || "-_./:+=".contains(c) || c == '%' && !cfg!(windows)) { s.to_string() } else { shell_word(s) }
}

fn single_quoted(name: &str) -> String {
    format!("'{}'", name.replace('\'', "'\\''"))
}

fn double_quoted(name: &str) -> String {
    format!("\"{}\"", harmless(name))
}

/// The name with a ? for each character that ends the double quotes, or makes a part between them run, in cmd.exe or
/// PowerShell. PowerShell takes the curly quotes of a text editor for a plain ". A line break ends the command in cmd.exe
/// (the two line breaks of Unicode go with it, to be safe).
fn harmless(name: &str) -> String {
    let runs = |c: char| matches!(c, '"' | '\u{201c}' | '\u{201d}' | '\u{201e}' | '`' | '\u{2028}' | '\u{2029}') || c.is_control();
    name.replace("$(", "?(").replace(runs, "?")
}

/// Does every shell of this system read this name back as it is? When not, a room is better named by its address.
pub fn can_be_pasted(name: &str) -> bool {
    !cfg!(windows) || !name.contains('$') && harmless(name) == name
}

/// The name the program gets from a pasted command: the name itself, on Windows with a ? where it could do harm.
#[cfg(test)]
pub fn as_pasted(name: &str) -> String {
    if cfg!(windows) { harmless(name) } else { name.to_string() }
}

/// An option with a value, such as `--room 'Den'`. A value that starts with a dash is joined to its option
/// (`--room='-Den'`): after a space the program would read it as another option, and quotes don't help (the shell
/// takes them away).
pub fn option(flag: &str, value: &str) -> String {
    option_in(flag, value, shell_word)
}

/// The same, but a plain value (an address, a one-word name) stays as it is, as `quoted` has it.
pub fn option_plain(flag: &str, value: &str) -> String {
    option_in(flag, value, quoted)
}

fn option_in(flag: &str, value: &str, quote: fn(&str) -> String) -> String {
    if value.starts_with('-') { format!("{flag}={}", quote(value)) } else { format!("{flag} {}", quote(value)) }
}

/// A command that ends in a name: `head name flags`. A name that starts with a dash would be read as an option,
/// so it goes after `--` and the flags come before it: `head flags -- name`. `quote` is `shell_word` or `quoted`.
pub fn line(head: &str, name: &str, flags: &str, quote: fn(&str) -> String) -> String {
    let word = quote(name);
    let mut parts = vec![head.to_string()];
    if name.starts_with('-') {
        parts.extend(Some(flags.to_string()).filter(|f| !f.is_empty()));
        parts.push("--".to_string());
        parts.push(word);
    } else {
        parts.push(word);
        parts.extend(Some(flags.to_string()).filter(|f| !f.is_empty()));
    }
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_one_word_that_a_shell_reads_as_text() {
        assert_eq!(single_quoted("Living Room"), "'Living Room'");
        assert_eq!(single_quoted("Tom's Den"), r"'Tom'\''s Den'");
        assert_eq!(single_quoted(r#"The "Den" $HOME! `x` \"#), r#"'The "Den" $HOME! `x` \'"#, "inside single quotes only ' is special");
        assert_eq!(single_quoted("''"), r"''\'''\'''");
        assert_eq!(double_quoted("Living Room"), "\"Living Room\"");
        assert_eq!(double_quoted(r#"The "Den" $(x) $$(x) `x`"#), r#""The ?Den? ?(x) $?(x) ?x?""#);
        assert_eq!(double_quoted("64$0$1"), "\"64$0$1\"", "the id of a music server");
        assert_eq!(double_quoted("The \u{201c}Den\u{201d}\u{201e}\r\n\u{2028}\u{2029}x"), "\"The ?Den??????x\"");
        assert_eq!(double_quoted("Tom's Den!"), "\"Tom's Den!\"");
        assert_eq!(shell_word("Den"), if cfg!(windows) { "\"Den\"" } else { "'Den'" });
    }

    #[test]
    fn a_plain_word_stays_plain_and_any_other_is_quoted() {
        assert_eq!(quoted("Albums/3"), "Albums/3");
        assert_eq!(quoted("Living room"), shell_word("Living room"));
        assert_eq!(quoted(""), shell_word(""));
        assert_eq!(quoted("=x"), shell_word("=x"));
        for more in ["9,--days", "9,07:45", "@x"] {
            assert_eq!(quoted(more), shell_word(more), "PowerShell makes more of it than one plain word");
        }
        assert_eq!(quoted("%ProgramFiles%"), if cfg!(windows) { "\"%ProgramFiles%\"" } else { "%ProgramFiles%" });
    }

    /// Not our own reading of the rules but the shells themselves, those that are on this computer.
    #[cfg(unix)]
    #[test]
    fn a_real_shell_gives_every_name_back_as_it_is() {
        let names = ["Den", "Living Room", "-Den", "--", "=x", "=", "a=b", "Tom's Den", "''", "$HOME", "`id`", "$(id)", "a;b", "a|b", "a&b", "~x", "~", "*", "?", "[a]", "{a,b}", "!x", "#x", "^x", "a\\b", "a\"b", "x>y", "Caf\u{e9}", ""];
        let mut tried = 0;
        for (shell, args) in [("sh", &["-c"][..]), ("bash", &["-c"]), ("zsh", &["-f", "-c"])] {
            for quote in [quoted as fn(&str) -> String, shell_word] {
                let words: Vec<String> = names.iter().map(|n| quote(n)).collect();
                let Ok(out) = std::process::Command::new(shell).args(args).arg(format!("printf '%s\\0' {}", words.join(" "))).output() else { continue };
                let mut want: Vec<u8> = Vec::new();
                for n in names {
                    want.extend(n.as_bytes());
                    want.push(0);
                }
                assert_eq!(String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&want), "{shell}: {}", String::from_utf8_lossy(&out.stderr));
                tried += 1;
            }
        }
        assert!(tried >= 2, "a Unix computer has sh");
    }

    /// The same with the two shells of Windows. Each name tries to run a sum: its answer in what the shell says means that it ran.
    #[cfg(windows)]
    #[test]
    fn no_name_runs_anything_in_a_real_windows_shell() {
        use std::os::windows::process::CommandExt;
        let cmd = |word: &str| {
            let out = std::process::Command::new("cmd").raw_arg(format!("/D /S /C \"echo {word}\"")).output().unwrap();
            String::from_utf8_lossy(&out.stdout).into_owned()
        };
        let dir = std::env::temp_dir().join(format!("sonostune-shell-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        struct Gone(std::path::PathBuf);
        impl Drop for Gone {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _gone = Gone(dir.clone());
        // Windows PowerShell comes with Windows; PowerShell 7 (pwsh) is tried where it is installed
        let has_7 = std::process::Command::new("pwsh").args(["-NoProfile", "-Command", "exit 0"]).output().is_ok();
        for shell in ["powershell", "pwsh"].into_iter().take(if has_7 { 2 } else { 1 }) {
            let power = |word: &str| {
                // a file with a mark that says UTF-8: without it PowerShell reads the curly quotes as other letters
                let file = dir.join("word.ps1");
                std::fs::write(&file, format!("\u{feff}Write-Output {word}\r\n")).unwrap();
                let out = std::process::Command::new(shell).args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(&file).output().unwrap();
                assert!(out.status.success(), "{word}: {}", String::from_utf8_lossy(&out.stderr));
                String::from_utf8_lossy(&out.stdout).into_owned()
            };
            // the sums do run when a name is only put between quotes, so this test can see it
            let bare = |name: &str| format!("\"{name}\"");
            let (in_cmd, in_power) = ("x\" & set /a 6*7 & \"", ["x\"; 6*7; \"", "$(6*7)", "x\u{201d}; 6*7; \u{201c}"]);
            assert!(cmd(&bare(in_cmd)).contains("42"));
            for name in in_power {
                assert!(power(&bare(name)).contains("42"), "{name}");
            }
            for quote in [quoted as fn(&str) -> String, shell_word] {
                for name in in_power.into_iter().chain([in_cmd, "x\\\" & set /a 6*7 & \"", "`$(6*7)", "$$(6*7)", "$`(6*7)", "x\r\nset /a 6*7", "x\u{2028}6*7", "a&b", "9,--days", "@(6*7)", "Den\\", "Tom's Den", "Living Room"]) {
                    let (c, p) = (cmd(&quote(name)), power(&quote(name)));
                    assert!(!c.contains("42") && c.trim().lines().count() == 1, "cmd, {name}: {c}");
                    assert!(!p.contains("42") && p.trim().lines().count() == 1, "{shell}, {name}: {p}");
                }
                assert_eq!(power(&quote("Tom's & Den")).trim(), "Tom's & Den");
                // Write-Output says each word on a line of its own, so one line is one word
                assert_eq!(power(&quote("9,--days")).trim(), "9,--days");
            }
        }
    }

    #[test]
    fn a_value_with_a_leading_dash_is_joined_to_its_option() {
        assert_eq!(option("--room", "Den"), format!("--room {}", shell_word("Den")));
        assert_eq!(option("--room", "-Den"), format!("--room={}", shell_word("-Den")));
        assert_eq!(option_plain("--room", "192.0.2.7"), "--room 192.0.2.7");
        assert_eq!(option_plain("--room", "-Den"), "--room=-Den");
        assert_eq!(option_plain("--room", "Dad's"), format!("--room {}", shell_word("Dad's")));
    }

    #[test]
    fn a_name_with_a_leading_dash_goes_after_two_dashes_and_the_flags_before_it() {
        assert_eq!(line("sonostune use", "Den", "", shell_word), format!("sonostune use {}", shell_word("Den")));
        assert_eq!(line("sonostune use", "-Den", "", shell_word), format!("sonostune use -- {}", shell_word("-Den")));
        assert_eq!(line("sonostune scene run", "Dinner", "--anyway", quoted), "sonostune scene run Dinner --anyway");
        assert_eq!(line("sonostune scene run", "-x", "--anyway", quoted), "sonostune scene run --anyway -- -x");
    }
}
