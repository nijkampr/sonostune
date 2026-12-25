//! Tab completion: what to offer for the word being typed. The command list comes from the program's own command
//! line (as a plain [Node] tree, built in `ui/cli/completions.rs`), the room and profile names from the settings
//! folder. Nothing here asks a speaker: a tab press must be instant and must never make the network busy.

use super::control;
use super::ports::Store;

/// What a value can be: nothing we know (the shell may offer file names), a fixed list, or a name sonostune has kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Values {
    Free,
    Fixed(Vec<String>),
    Rooms,
    Profiles,
    /// Only the profiles that were saved: the built-in ones can't be removed, so they are never offered for it.
    SavedProfiles,
    /// The scenes that were saved.
    Scenes,
}

#[derive(Clone, Debug)]
pub struct Opt {
    /// Every spelling, like `--room` and `-r`.
    pub names: Vec<String>,
    /// What it takes after it; `None` for a switch.
    pub takes: Option<Values>,
}

#[derive(Clone, Debug)]
pub struct Pos {
    pub values: Values,
    /// Takes any number of words (the last one repeats).
    pub many: bool,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub name: String,
    pub aliases: Vec<String>,
    pub options: Vec<Opt>,
    pub positionals: Vec<Pos>,
    pub subs: Vec<Node>,
}

/// The rooms sonostune remembers from the last time it saw the house (and the room in use), A to Z.
pub fn room_names(store: &dyn Store) -> Vec<String> {
    let mut names: Vec<String> = store.remembered_house().into_iter().chain(store.remembered()).map(|p| p.room).filter(|r| !r.is_empty()).collect();
    sort_unique(&mut names);
    names
}

/// The built-in profiles and the ones that were saved, A to Z.
pub fn profile_names(store: &dyn Store) -> Vec<String> {
    let mut names: Vec<String> = control::profiles(store).into_iter().map(|(n, _)| n).collect();
    sort_unique(&mut names);
    names
}

/// The profiles that can be removed, A to Z: the ones that were saved, and the built-in ones that have your own sound.
pub fn saved_profile_names(store: &dyn Store) -> Vec<String> {
    let mut names = store.saved_profiles();
    names.extend(store.changed_built_ins());
    sort_unique(&mut names);
    names
}

/// The scenes that were saved, A to Z. A list that can't be read offers nothing.
pub fn scene_names(store: &dyn Store) -> Vec<String> {
    let mut names = super::scene::names_of(store);
    sort_unique(&mut names);
    names
}

fn sort_unique(names: &mut Vec<String>) {
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup();
}

/// The words that can follow `words` (the command line so far, the program's name first), starting with
/// `current`. Empty when there is nothing to suggest: the shell then offers file names.
pub fn candidates(root: &Node, store: &dyn Store, words: &[String], current: &str) -> Vec<String> {
    let mut node = root;
    let mut positionals = 0usize;
    let mut waiting: Option<&Values> = None;
    let mut only_words = false;
    for w in words.iter().skip(1) {
        if waiting.take().is_some() {
            continue;
        }
        if only_words {
            positionals += 1;
        } else if w == "--" {
            only_words = true;
        } else if w.starts_with('-') {
            if let (Some(opt), false) = (find_option(node, w), w.contains('=')) {
                waiting = opt.takes.as_ref();
            }
        } else if let (0, Some(sub)) = (positionals, node.subs.iter().find(|s| s.name == *w || s.aliases.contains(w))) {
            node = sub;
        } else {
            positionals += 1;
        }
    }
    let values = |v: &Values| -> Vec<String> {
        match v {
            Values::Free => Vec::new(),
            Values::Fixed(list) => list.clone(),
            Values::Rooms => room_names(store),
            Values::Profiles => profile_names(store),
            Values::SavedProfiles => saved_profile_names(store),
            Values::Scenes => scene_names(store),
        }
    };
    let starting = |all: Vec<String>, prefix: &str, ignore_case: bool| -> Vec<String> {
        let prefix_lower = prefix.to_lowercase();
        all.into_iter().filter(|c| if ignore_case { c.to_lowercase().starts_with(&prefix_lower) } else { c.starts_with(prefix) }).collect()
    };
    // the value of an option, after a space (it came in as the last word) or after an equals sign
    if let Some(v) = waiting {
        return starting(values(v), current, true);
    }
    if let Some((name, typed)) = current.split_once('=').filter(|(n, _)| n.starts_with("--")) {
        let Some(v) = find_option(node, name).and_then(|o| o.takes.as_ref()) else { return Vec::new() };
        return starting(values(v), typed, true).into_iter().map(|c| format!("{name}={c}")).collect();
    }
    if only_words || !current.starts_with('-') {
        let mut out = Vec::new();
        if positionals == 0 && !only_words {
            out.extend(node.subs.iter().map(|s| s.name.clone()));
        }
        let pos = node.positionals.get(positionals).or_else(|| node.positionals.last().filter(|p| p.many));
        if let Some(p) = pos {
            out.extend(values(&p.values));
        }
        return starting(out, current, !current.is_empty() && node.subs.is_empty());
    }
    let mut names: Vec<String> = node.options.iter().flat_map(|o| o.names.iter().cloned()).collect();
    names.sort_by_key(|n| (!n.starts_with("--"), n.clone()));
    starting(names, current, false)
}

fn find_option<'a>(node: &'a Node, word: &str) -> Option<&'a Opt> {
    let name = word.split_once('=').map_or(word, |(n, _)| n);
    node.options.iter().find(|o| o.names.iter().any(|n| n == name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::MemStore;
    use crate::domain::Player;

    fn opt(names: &[&str], takes: Option<Values>) -> Opt {
        Opt { names: names.iter().map(|s| s.to_string()).collect(), takes }
    }

    fn cmd(name: &str, options: Vec<Opt>, positionals: Vec<Pos>, subs: Vec<Node>) -> Node {
        Node { name: name.into(), aliases: vec![], options, positionals, subs }
    }

    fn pos(values: Values) -> Pos {
        Pos { values, many: false }
    }

    fn tree() -> Node {
        let mut ls = cmd("profiles", vec![], vec![], vec![]);
        ls.aliases.push("ls".into());
        let global = || vec![opt(&["--room"], Some(Values::Rooms)), opt(&["--json"], None)];
        cmd("sonostune", global(), vec![], vec![
            cmd("volume", global(), vec![pos(Values::Free)], vec![]),
            cmd("use", global(), vec![pos(Values::Rooms)], vec![]),
            cmd("profile", [global(), vec![opt(&["--for"], Some(Values::Free))]].concat(), vec![pos(Values::Profiles)], vec![]),
            cmd("remove", [global(), vec![opt(&["--yes", "-y"], None)]].concat(), vec![pos(Values::SavedProfiles)], vec![]),
            cmd("trueplay", global(), vec![pos(Values::Fixed(vec!["on".into(), "off".into()]))], vec![]),
            cmd("alarm", global(), vec![], vec![cmd("add", global(), vec![pos(Values::Free)], vec![]), cmd("list", global(), vec![], vec![])]),
            ls,
        ])
    }

    fn store() -> MemStore {
        let store = MemStore::default();
        store.remember_house(&[Player::new("192.168.1.20", "RINCON_A", "Living Room"), Player::new("192.168.1.21", "RINCON_B", "Kitchen")]);
        store.save_profile("movie night", &crate::domain::profile::built_in("film").unwrap()).unwrap();
        store
    }

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(String::from).collect()
    }

    fn ask(line: &str, current: &str) -> Vec<String> {
        candidates(&tree(), &store(), &words(line), current)
    }

    #[test]
    fn saved_scenes_are_offered_for_a_scene_and_a_damaged_list_offers_nothing() {
        use crate::domain::scene::{Scene, SceneRoom};
        let global = || vec![opt(&["--json"], None)];
        let root = cmd("sonostune", global(), vec![], vec![cmd("scene", global(), vec![], vec![cmd("run", global(), vec![pos(Values::Scenes)], vec![])])]);
        let store = store();
        let room = |n: &str| SceneRoom { uuid: "RINCON_A".into(), room: n.into(), volume: None };
        let scenes = ["Dinner", "Breakfast"].map(|n| Scene { name: n.into(), rooms: vec![room("Kitchen")], profile: None, favourite: None });
        store.save_scenes(&scenes).unwrap();
        assert_eq!(candidates(&root, &store, &words("sonostune scene run"), ""), ["Breakfast", "Dinner"]);
        assert_eq!(candidates(&root, &store, &words("sonostune scene run"), "d"), ["Dinner"]);
        store.fail_scene_loads.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(candidates(&root, &store, &words("sonostune scene run"), "").is_empty());
    }

    #[test]
    fn commands_are_offered_by_their_first_letters_and_nothing_else_is() {
        assert_eq!(ask("sonostune", "").len(), 7);
        assert_eq!(ask("sonostune", "pro"), ["profile", "profiles"]);
        assert!(ask("sonostune", "zzz").is_empty());
    }

    #[test]
    fn a_command_inside_a_command_is_found_and_the_alias_counts() {
        assert_eq!(ask("sonostune alarm", ""), ["add", "list"]);
        assert_eq!(ask("sonostune alarm", "a"), ["add"]);
        // a global option and its value in front of the command do not hide it
        assert_eq!(ask("sonostune --room Kitchen alarm", ""), ["add", "list"]);
        assert_eq!(ask("sonostune --json alarm", "l"), ["list"]);
        assert!(ask("sonostune ls", "").is_empty());
    }

    #[test]
    fn options_are_offered_after_a_dash_and_the_long_ones_come_first() {
        assert_eq!(ask("sonostune profile", "-"), ["--for", "--json", "--room"]);
        assert_eq!(ask("sonostune volume", "--r"), ["--room"]);
        assert!(ask("sonostune volume", "--for").is_empty());
    }

    #[test]
    fn room_names_come_from_the_settings_folder_after_room_and_after_use() {
        assert_eq!(ask("sonostune --room", ""), ["Kitchen", "Living Room"]);
        assert_eq!(ask("sonostune volume --room", "li"), ["Living Room"]);
        assert_eq!(ask("sonostune use", ""), ["Kitchen", "Living Room"]);
        assert_eq!(ask("sonostune use", "k"), ["Kitchen"]);
        // "--room=k" is a finished word: a command comes next
        assert_eq!(ask("sonostune --room=k", "").len(), 7);
        assert_eq!(ask("sonostune", "--room=K"), ["--room=Kitchen"]);
    }

    #[test]
    fn profile_names_are_the_built_in_ones_and_the_saved_ones() {
        assert_eq!(ask("sonostune profile", ""), ["film", "late", "movie night", "music", "party"]);
        assert_eq!(ask("sonostune profile", "m"), ["movie night", "music"]);
        // the room a value belongs to is done with: the next word is a plain word again
        assert_eq!(ask("sonostune profile film", "").len(), 0);
    }

    #[test]
    fn remove_offers_only_the_saved_profiles() {
        assert_eq!(ask("sonostune remove", ""), ["movie night"]);
        assert_eq!(ask("sonostune remove", "f"), Vec::<String>::new(), "film is built in and can't be removed");
        assert_eq!(ask("sonostune remove", "MOV"), ["movie night"]);
        assert!(ask("sonostune remove \"movie night\"", "").is_empty(), "one name only");
    }

    #[test]
    fn a_value_is_skipped_so_it_is_not_taken_for_a_command_or_a_word() {
        // "list" after --for is the value of --for, not the command, so use is still being typed
        assert_eq!(ask("sonostune use --json", "K"), ["Kitchen"]);
        assert_eq!(ask("sonostune profile --for 2h", "f"), ["film"]);
        assert!(ask("sonostune profile --for", "").is_empty());
    }

    #[test]
    fn fixed_values_and_the_words_after_a_double_dash() {
        assert_eq!(ask("sonostune trueplay", ""), ["on", "off"]);
        assert_eq!(ask("sonostune trueplay", "o"), ["on", "off"]);
        assert_eq!(ask("sonostune trueplay", "of"), ["off"]);
        // after "--" every word is a plain word: a dash does not start an option
        assert!(ask("sonostune volume --", "-5").is_empty());
        assert!(ask("sonostune trueplay on", "").is_empty());
    }

    #[test]
    fn names_with_a_space_a_quote_or_a_dollar_come_out_whole() {
        let store = MemStore::default();
        store.remember_house(&[Player::new("192.168.1.20", "RINCON_A", "Bob's $room [1]"), Player::new("192.168.1.21", "RINCON_B", "Tom;Jerry \"x\"")]);
        let got = candidates(&tree(), &store, &words("sonostune use"), "");
        assert_eq!(got, ["Bob's $room [1]", "Tom;Jerry \"x\""]);
        assert_eq!(candidates(&tree(), &store, &words("sonostune use"), "bob"), ["Bob's $room [1]"]);
    }

    #[test]
    fn nothing_is_kept_means_only_the_built_in_profiles() {
        let empty = MemStore::default();
        assert!(candidates(&tree(), &empty, &words("sonostune use"), "").is_empty());
        assert_eq!(candidates(&tree(), &empty, &words("sonostune profile"), ""), ["film", "late", "music", "party"]);
    }
}
