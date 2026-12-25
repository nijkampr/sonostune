//! Words and lines of a command that a person pastes into a terminal: one rule for every printed command, so a
//! room, scene, profile or favourite name with a space, a quote, a `$` or a leading dash still gives a command that works.

/// A name as one word of a command a person pastes. On Mac and Linux that is single quotes, in which a shell
/// reads nothing but the closing quote as more than text: each ' becomes '\'' . On Windows single quotes mean
/// nothing to cmd.exe, so it is double quotes there, with each " escaped the way the program reads its own
/// command line. PowerShell would still read $ and ` inside them: names with those need typing by hand.
pub fn shell_word(name: &str) -> String {
    if cfg!(windows) {
        double_quoted(name)
    } else {
        single_quoted(name)
    }
}

/// A word for a command line a person pastes: as it is when a shell reads it as one plain word, else quoted the way
/// `shell_word` does for this system (names and ids can hold quotes, `$`, `&` and spaces). A word that starts with `=` is quoted
/// too: zsh, the shell of a Mac, reads `=x` as "where is the program x".
pub fn quoted(s: &str) -> String {
    if !s.is_empty() && !s.starts_with('=') && s.chars().all(|c| c.is_alphanumeric() || "-_./:%+=@,".contains(c)) { s.to_string() } else { shell_word(s) }
}

fn single_quoted(name: &str) -> String {
    format!("'{}'", name.replace('\'', "'\\''"))
}

fn double_quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\\\""))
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
        assert_eq!(double_quoted(r#"The "Den""#), r#""The \"Den\"""#);
        assert_eq!(double_quoted("Tom's Den!"), "\"Tom's Den!\"");
        assert_eq!(shell_word("Den"), if cfg!(windows) { "\"Den\"" } else { "'Den'" });
    }

    #[test]
    fn a_plain_word_stays_plain_and_any_other_is_quoted() {
        assert_eq!(quoted("Albums/3"), "Albums/3");
        assert_eq!(quoted("Living room"), shell_word("Living room"));
        assert_eq!(quoted(""), shell_word(""));
        assert_eq!(quoted("=x"), shell_word("=x"));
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
