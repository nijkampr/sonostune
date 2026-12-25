//! Tab completion for the shells: the little script each shell loads, and the plain tree of commands the
//! hidden `complete` command answers from. The scripts hold no list of commands: they ask the program, so a new
//! command completes without anyone loading a new script. What to offer is decided in `app::complete`.

use clap::ValueEnum;

use crate::app::complete::{Node, Opt, Pos, Values};

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum ShellKind {
    Bash,
    Zsh,
    Fish,
    #[value(name = "powershell")]
    PowerShell,
}

/// The command line as a plain tree, hidden commands and options left out.
pub(super) fn tree(cmd: &clap::Command) -> Node {
    let mut cmd = cmd.clone();
    cmd.build();
    node(&cmd)
}

fn node(cmd: &clap::Command) -> Node {
    let shown = |a: &&clap::Arg| !a.is_hide_set();
    let options = cmd
        .get_arguments()
        .filter(shown)
        .filter(|a| !a.is_positional())
        .map(|a| {
            let names = a.get_long().map(|l| format!("--{l}")).into_iter().chain(a.get_short().map(|s| format!("-{s}"))).collect();
            Opt { names, takes: a.get_action().takes_values().then(|| values(a)) }
        })
        .collect();
    let positionals = cmd.get_positionals().filter(shown).map(|a| Pos { values: values(a), many: a.get_num_args().is_some_and(|n| n.max_values() > 1) }).collect();
    let subs = cmd.get_subcommands().filter(|c| !c.is_hide_set() && c.get_name() != "help").map(node).collect();
    Node { name: cmd.get_name().to_string(), aliases: cmd.get_all_aliases().map(String::from).collect(), options, positionals, subs }
}

/// What an argument takes: its fixed choices, a kept name (the argument is called ROOM or PROFILE), or nothing we know.
fn values(arg: &clap::Arg) -> Values {
    let fixed: Vec<String> = arg.get_possible_values().iter().filter(|v| !v.is_hide_set()).map(|v| v.get_name().to_string()).collect();
    if !fixed.is_empty() {
        return Values::Fixed(fixed);
    }
    let name = arg.get_value_names().and_then(|n| n.first()).map_or_else(|| arg.get_id().as_str().to_uppercase(), |n| n.as_str().to_uppercase());
    match name.as_str() {
        "ROOM" => Values::Rooms,
        "PROFILE" => Values::Profiles,
        "SAVED_PROFILE" => Values::SavedProfiles,
        "SCENE" => Values::Scenes,
        _ => Values::Free,
    }
}

/// The script to load for a shell. Each one hands the words typed so far to `sonostune complete` and shows what comes back, one
/// per line. When nothing comes back, the shell offers file names, as it does without a script.
pub fn script(shell: ShellKind) -> &'static str {
    match shell {
        ShellKind::Bash => BASH,
        ShellKind::Zsh => ZSH,
        ShellKind::Fish => FISH,
        ShellKind::PowerShell => POWERSHELL,
    }
}

const BASH: &str = r#"# sonostune: tab completion for bash. Load it with:  source <(sonostune completions bash)
_sonostune() {
    local words=() cur i w
    cur="${COMP_WORDS[COMP_CWORD]}"
    # bash cuts "--room=Kitchen" at the "=": put the pieces back as "--room" and "Kitchen"
    [[ $cur == "=" ]] && cur=""
    for ((i = 0; i < COMP_CWORD; i++)); do
        w="${COMP_WORDS[i]}"
        [[ $w == "=" ]] || words+=("$w")
    done
    local IFS=$'\n' unglob=1
    # a name like "Room [1]" must not turn into file names
    [[ $- == *f* ]] && unglob=""
    set -f
    COMPREPLY=($(sonostune complete --current="$cur" -- "${words[@]}" 2>/dev/null))
    if [[ -n $unglob ]]; then set +f; fi
    # a name with a space in it ("Living Room") needs its space escaped
    for i in "${!COMPREPLY[@]}"; do
        COMPREPLY[i]=$(printf '%q' "${COMPREPLY[i]}")
    done
}
complete -o default -F _sonostune sonostune
"#;

const ZSH: &str = r#"#compdef sonostune
# sonostune: tab completion for zsh. Load it with:  sonostune completions zsh > ~/.zfunc/_sonostune
# (and put "fpath=(~/.zfunc $fpath)" before "autoload -Uz compinit && compinit" in ~/.zshrc)
_sonostune() {
    local -a found
    found=("${(@f)$(sonostune complete --current="${words[CURRENT]}" -- "${(@)words[1,CURRENT-1]}" 2>/dev/null)}")
    if [[ -n ${found[1]} ]]; then
        compadd -- "${(@)found}"
    else
        _files
    fi
}
if [ "$funcstack[1]" = "_sonostune" ]; then
    _sonostune "$@"
else
    compdef _sonostune sonostune
fi
"#;

const FISH: &str = r#"# sonostune: tab completion for fish. Load it with:  sonostune completions fish > ~/.config/fish/completions/sonostune.fish
function __sonostune_complete
    set -l found (sonostune complete --current=(commandline -ct) -- (commandline -opc) 2>/dev/null)
    if test (count $found) -eq 0
        __fish_complete_path (commandline -ct)
    else
        printf '%s\n' $found
    end
end
complete -c sonostune -f -a '(__sonostune_complete)'
"#;

const POWERSHELL: &str = r#"# sonostune: tab completion for PowerShell. Load it with:  sonostune completions powershell | Out-String | Invoke-Expression
# (add that line to your profile, see $PROFILE, to have it every time)
Register-ArgumentCompleter -Native -CommandName 'sonostune' -ScriptBlock {
    param($wordToComplete, $commandAst, $cursorPosition)
    $before = @($commandAst.CommandElements | Where-Object { $_.Extent.EndOffset -lt $cursorPosition } | ForEach-Object { $_.Extent.Text.Trim("'", '"') })
    $found = @(& sonostune complete "--current=$wordToComplete" -- @before 2>$null)
    if ($found.Count -eq 0) { return }
    $found | ForEach-Object {
        # anything but plain letters, digits and . _ = : / - goes in single quotes. PowerShell reads ' and the curly quotes U+2018, U+2019, U+201A and U+201B as quotes, so each one is doubled: a name is never code
        $text = if ($_ -match '^[\w.=:/-]+$') { $_ } else { "'" + ($_ -replace '[''\u2018\u2019\u201A\u201B]', '$0$0') + "'" }
        [System.Management.Automation.CompletionResult]::new($text, $_, 'ParameterValue', $_)
    }
}
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::help;

    fn every_command() -> Vec<String> {
        tree(&help::command()).subs.into_iter().map(|c| c.name).collect()
    }

    #[test]
    fn the_tree_has_every_command_and_leaves_out_the_hidden_ones() {
        let names = every_command();
        for c in ["volume", "profile", "use", "alarm", "completions", "status"] {
            assert!(names.iter().any(|n| n == c), "{c} is not in {names:?}");
        }
        assert!(!names.iter().any(|n| n == "complete" || n == "help"), "{names:?}");
    }

    #[test]
    fn rooms_and_profiles_are_found_by_what_the_argument_is_called() {
        let t = tree(&help::command());
        let root_room = t.options.iter().find(|o| o.names.contains(&"--room".to_string())).unwrap();
        assert_eq!(root_room.takes, Some(Values::Rooms));
        let sub = |n: &str| t.subs.iter().find(|c| c.name == n).unwrap();
        assert_eq!(sub("use").positionals[0].values, Values::Rooms);
        assert_eq!(sub("pin").positionals[0].values, Values::Rooms);
        assert_eq!(sub("profile").positionals[0].values, Values::Profiles);
        assert_eq!(sub("export").positionals[0].values, Values::Profiles);
        // a built-in profile can't be removed, so only the saved ones are offered for it
        assert_eq!(sub("remove").positionals[0].values, Values::SavedProfiles);
        let scene = |n: &str| sub("scene").subs.iter().find(|c| c.name == n).unwrap().positionals[0].values.clone();
        assert_eq!((scene("run"), scene("show"), scene("remove")), (Values::Scenes, Values::Scenes, Values::Scenes));
        // a switch takes nothing; an alias is kept
        assert_eq!(t.options.iter().find(|o| o.names.contains(&"--json".to_string())).unwrap().takes, None);
        assert!(sub("profiles").aliases.contains(&"ls".to_string()));
    }

    #[test]
    fn options_of_nested_commands_and_the_room_of_line_in_are_found() {
        let t = tree(&help::command());
        let sub = |n: &str| t.subs.iter().find(|c| c.name == n).unwrap();
        let line_in = sub("line-in").options.iter().find(|o| o.names.contains(&"--from".to_string())).unwrap();
        assert_eq!(line_in.takes, Some(Values::Rooms));
        let add = sub("alarm").subs.iter().find(|c| c.name == "add").unwrap();
        let days = add.options.iter().find(|o| o.names.contains(&"--days".to_string())).unwrap();
        assert!(days.takes.is_some());
        // the global --room is on the nested command too
        assert!(add.options.iter().any(|o| o.names.contains(&"--room".to_string()) && o.takes == Some(Values::Rooms)));
    }

    #[test]
    fn the_powershell_script_quotes_every_name_that_is_not_plain() {
        let s = script(ShellKind::PowerShell);
        // the ASCII quote and the four curly ones PowerShell also treats as quotes (an iPhone types U+2019) are doubled
        assert!(s.contains(r"-replace '[''\u2018\u2019\u201A\u201B]', '$0$0'"), "{s}");
        assert!(s.contains(r#""'" + "#), "{s}");
    }

    #[test]
    fn the_bash_script_turns_off_globbing_around_the_answer() {
        let s = script(ShellKind::Bash);
        let off = s.find("set -f").unwrap();
        let ask = s.find("COMPREPLY=($(").unwrap();
        let on = s.find("set +f").unwrap();
        assert!(off < ask && ask < on, "{s}");
    }

    #[test]
    fn the_shell_choices_are_the_four_shells() {
        let t = tree(&help::command());
        let c = t.subs.iter().find(|c| c.name == "completions").unwrap();
        assert_eq!(c.positionals[0].values, Values::Fixed(["bash", "zsh", "fish", "powershell"].map(String::from).to_vec()));
    }

    #[test]
    fn each_script_asks_the_program_and_none_holds_a_list_of_commands() {
        for shell in [ShellKind::Bash, ShellKind::Zsh, ShellKind::Fish, ShellKind::PowerShell] {
            let s = script(shell);
            assert!(s.contains("sonostune complete"), "{shell:?}");
            assert!(s.contains("--current"), "{shell:?}");
            assert!(s.contains("Load it with"), "{shell:?} says how to load it");
            assert!(!s.contains("volume"), "{shell:?} holds a command name");
            assert!(!s.contains('\u{2014}') && !s.contains('\u{2013}'), "{shell:?} has a dash");
        }
    }
}
