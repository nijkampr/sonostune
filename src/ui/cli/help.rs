//! The top-level help: the commands in groups, a heading for each. clap lists the commands of one command under one
//! heading only, so the list is built here from the commands' own help text, and the plain list is left out.

use clap::{CommandFactory, FromArgMatches};

use super::args::Cli;

/// The headings of `sonostune --help` and the commands under each, in the order they are shown. A command that a
/// build leaves out (`measure`, `spectrum`) is skipped. A test checks that every command is in exactly one group.
pub(super) const GROUPS: &[(&str, &[&str])] = &[
    ("Sound", &["volume", "mute", "unmute", "bass", "treble", "sub", "surround", "height", "surrounds", "music-mode", "music-surround", "delay", "left-rear", "right-rear", "crossover", "loudness", "night", "speech", "light", "lock", "trueplay", "tv-volume"]),
    ("Profiles", &["film", "music", "late", "party", "profile", "save", "profiles", "remove", "export", "import", "undo", "backup", "restore"]),
    ("Measure", &["measure", "seats", "sub-helper", "compare", "suggest", "blind", "spectrum"]),
    ("Play", &["now", "pause", "resume", "next", "previous", "seek", "shuffle", "repeat", "crossfade", "play", "tv", "line-in", "say", "announce", "serve", "queue", "favourites", "playlists", "library", "history"]),
    ("Rooms", &["status", "rooms", "use", "pin", "unpin", "group", "ungroup", "scene", "move", "tuning", "watch", "events"]),
    ("Rules and timers", &["auto", "alarm", "sleep", "fade", "ceiling", "service"]),
    ("Help", &["check", "recover", "paths", "window", "tray", "completions", "version", "help"]),
];

/// The one line of help for `help`, which clap adds itself.
const HELP_ABOUT: &str = "Print this message or the help of the given command";

/// The first sentence of a command's help: the list shows one line for each, `sonostune <command> --help` the rest.
fn first_sentence(about: &str) -> &str {
    let line = about.lines().next().unwrap_or("");
    match line.find(". ") {
        Some(end) => &line[..end],
        None => line.trim_end_matches('.'),
    }
}

/// The commands under their headings, with a heading of their own for any command that is in no group (a test fails for those).
fn grouped(cmd: &clap::Command) -> String {
    let about_of = |name: &str| -> Option<String> {
        if name == "help" {
            return Some(HELP_ABOUT.to_string());
        }
        cmd.get_subcommands().find(|c| c.get_name() == name).map(|c| first_sentence(&c.get_about().map(|a| a.to_string()).unwrap_or_default()).to_string())
    };
    let width = cmd.get_subcommands().map(|c| c.get_name().len()).max().unwrap_or(0);
    let mut out = String::new();
    let section = |heading: &str, lines: Vec<(String, String)>, out: &mut String| {
        if lines.is_empty() {
            return;
        }
        out.push_str(&format!("{heading}:\n"));
        for (name, about) in lines {
            out.push_str(&format!("  {name:<width$}  {about}\n"));
        }
        out.push('\n');
    };
    for (heading, names) in GROUPS {
        let lines = names.iter().filter_map(|n| about_of(n).map(|a| (n.to_string(), a))).collect();
        section(heading, lines, &mut out);
    }
    let left: Vec<(String, String)> = cmd
        .get_subcommands()
        .filter(|c| !c.is_hide_set() && !GROUPS.iter().any(|(_, names)| names.contains(&c.get_name())))
        .map(|c| (c.get_name().to_string(), first_sentence(&c.get_about().map(|a| a.to_string()).unwrap_or_default()).to_string()))
        .collect();
    section("More", left, &mut out);
    // the template adds the blank line that follows
    out.trim_end().to_string()
}

/// The command line as clap reads it, with the grouped list in the top-level help.
pub(super) fn command() -> clap::Command {
    let cmd = Cli::command();
    let list = grouped(&cmd);
    cmd.help_template("{about-with-newline}\n{usage-heading} {usage}\n\n{before-help}Options:\n{options}\n{after-help}").before_help(list)
}

/// Like `Cli::try_parse()`, with the grouped help.
pub(super) fn try_parse() -> Result<Cli, clap::Error> {
    let mut matches = command().try_get_matches()?;
    Cli::from_arg_matches_mut(&mut matches)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn top_help() -> String {
        command().try_get_matches_from(["sonostune", "--help"]).unwrap_err().to_string()
    }

    #[test]
    fn the_top_level_help_lists_every_command_under_a_heading() {
        let help = top_help();
        for (heading, _) in GROUPS {
            assert!(help.lines().any(|l| l == format!("{heading}:")), "no heading {heading}:\n{help}");
        }
        for c in Cli::command().get_subcommands().filter(|c| !c.is_hide_set()) {
            let line = format!("  {} ", c.get_name());
            assert!(help.lines().any(|l| l.starts_with(&line)), "--help doesn't list {}", c.get_name());
        }
        // each command is listed once, so a command that is in no group (it would get a "More" heading) or in two is found
        assert!(!help.lines().any(|l| l == "More:"), "a command is in no group:\n{help}");
        for c in Cli::command().get_subcommands().filter(|c| !c.is_hide_set()) {
            let line = format!("  {} ", c.get_name());
            assert_eq!(help.lines().filter(|l| l.starts_with(&line)).count(), 1, "{} is listed more than once", c.get_name());
        }
    }

    #[test]
    fn the_groups_name_only_commands_that_exist() {
        let all: Vec<String> = Cli::command().get_subcommands().map(|c| c.get_name().to_string()).collect();
        let named: Vec<&str> = GROUPS.iter().flat_map(|(_, names)| names.iter().copied()).collect();
        let mut seen = std::collections::HashSet::new();
        for n in &named {
            assert!(seen.insert(*n), "{n} is in two groups");
        }
        // a build without the measuring or spectrum feature has fewer commands; with every feature a name must be a command
        if cfg!(all(feature = "measure", feature = "spectrum")) {
            for n in named.iter().filter(|n| **n != "help") {
                assert!(all.iter().any(|a| a == n), "the group names {n}, which is not a command");
            }
        }
    }

    #[test]
    fn the_grouped_list_is_for_the_top_level_only() {
        let sub = command().try_get_matches_from(["sonostune", "volume", "--help"]).unwrap_err().to_string();
        assert!(!sub.contains("Rules and timers:"), "{sub}");
        assert!(sub.contains("--room-only"), "{sub}");
    }

    #[test]
    fn the_grouped_command_still_reads_commands_and_refuses_nonsense() {
        let parse = |args: &[&str]| {
            let mut m = command().try_get_matches_from(std::iter::once("sonostune").chain(args.iter().copied()))?;
            Cli::from_arg_matches_mut(&mut m)
        };
        assert!(parse(&["volume", "5"]).is_ok());
        assert!(parse(&["--json", "alarm", "add", "07:30"]).is_ok());
        assert!(parse(&["bogus"]).is_err());
        assert!(parse(&[]).is_ok());
    }

    #[test]
    fn the_first_sentence_is_one_line_without_its_full_stop() {
        assert_eq!(first_sentence("Pause what's playing. With --all: every room"), "Pause what's playing");
        assert_eq!(first_sentence("Bass, -10 to 10"), "Bass, -10 to 10");
        assert_eq!(first_sentence("Ends with a stop."), "Ends with a stop");
        assert_eq!(first_sentence(""), "");
    }
}
