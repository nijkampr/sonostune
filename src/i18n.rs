//! The words people read. Each language is one Fluent file (`i18n/<language>/sonostune.ftl`), English
//! being the one every message must exist in. The files are embedded in the program, in debug builds too
//! (the phone test build is one), so nothing is read from disk at run time.
//!
//! One language per process, chosen once at start by [init]: `SONOSTUNE_LANGUAGE` wins, then the choice kept in
//! the settings folder (made in the window), then the computer's own language (on Android the app passes the
//! phone's language to [choose] instead). A language we have no file for stays English. Asking for a message is `msg!("message-id", name = value)`: the id and the names are
//! checked when the program is built, against the English file.

use std::sync::{Arc, OnceLock};

use i18n_embed::fluent::{fluent_language_loader, FluentLanguageLoader};
use i18n_embed::{I18nAssets, LanguageLoader};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "i18n/"]
struct Words;

/// The environment variable that picks the language, for example `en`.
pub const LANGUAGE_VAR: &str = "SONOSTUNE_LANGUAGE";

static LOADER: OnceLock<Arc<FluentLanguageLoader>> = OnceLock::new();

/// A loader for `language` over `assets`, with English behind it for anything missing. Fluent's invisible
/// direction marks around each value are off: they would sit inside a command or a file name that a person
/// copies, and a pasted `--room "Den"` would no longer match the room.
fn build(assets: &dyn I18nAssets, language: &str) -> FluentLanguageLoader {
    let loader = fluent_language_loader!();
    // asking the loader for a language it has no file for would panic, so look first
    let have = |l: &i18n_embed::unic_langid::LanguageIdentifier| !assets.get_files(&format!("{l}/{}.ftl", loader.domain())).is_empty();
    let wanted = language.parse().ok().filter(have).unwrap_or_else(|| loader.fallback_language().clone());
    // the files are part of the program, so they load
    loader.load_languages(assets, &[wanted]).expect("the embedded language files load");
    // only after loading: it has no effect on a loader that has no languages yet
    loader.set_use_isolating(false);
    loader
}

/// Every language that has a file, sorted: `en`, `nl`.
pub fn shipped() -> Vec<String> {
    let mut languages: Vec<String> = Words::iter().filter_map(|f| f.split_once('/').map(|(l, _)| l.to_string())).collect();
    languages.sort();
    languages.dedup();
    languages
}

/// What a language calls itself. Fixed text, not a message: a person who can't read the current language must
/// still be able to find their own.
pub fn name_of(language: &str) -> &str {
    match language {
        "en" => "English",
        "nl" => "Nederlands",
        other => other,
    }
}

/// The shipped language a tag from the computer stands for: `nl`, `nl-NL`, `nl_NL.UTF-8` and `NL` are all Dutch.
/// `None` for a tag we have no file for (or one that is no language at all, like `C`).
pub fn match_shipped(tag: &str, shipped: &[String]) -> Option<String> {
    let tag = tag.split(['.', '@']).next().unwrap_or("").trim().replace('_', "-").to_lowercase();
    let primary = tag.split('-').next().unwrap_or("");
    let found = [tag.as_str(), primary].into_iter().find(|t| !t.is_empty() && shipped.iter().any(|s| s == t)).map(str::to_string);
    found
}

/// Which language to use. `from_env` is `SONOSTUNE_LANGUAGE` and always wins, even when we have no file for it (that is
/// English, as asked). Then `saved`, the choice kept in the settings folder, when it is a language we have. Then the
/// computer's own. English when none of them is.
pub fn pick(from_env: Option<&str>, saved: Option<&str>, computer: Option<&str>, shipped: &[String]) -> String {
    let found = |tag: Option<&str>| tag.and_then(|t| match_shipped(t, shipped));
    match from_env.map(str::trim).filter(|l| !l.is_empty()) {
        Some(asked) => found(Some(asked)),
        None => found(saved).or_else(|| found(computer)),
    }
    .unwrap_or_else(|| "en".to_string())
}

/// Choose the language for this whole run. Only the first choice counts, and it must come before the first
/// message is made. Says which language is used: the one asked for, or English when there is no file for it.
pub fn choose(language: &str) -> String {
    let language = match_shipped(language, &shipped()).unwrap_or_else(|| "en".to_string());
    let loader = LOADER.get_or_init(|| Arc::new(build(&Words, &language)));
    loader.current_language().to_string()
}

/// Choose the language for this run from `SONOSTUNE_LANGUAGE`, the `saved` choice and the computer's language (see [pick]).
pub fn init(saved: Option<&str>) {
    init_with(saved, sys_locale::get_locale().as_deref());
}

/// Like [init], with the system language handed in. The Android app uses it: Java knows the phone's language
/// (`Locale.getDefault().toLanguageTag()`, for example `nl-NL`), the library can't ask for it.
pub fn init_with(saved: Option<&str>, computer: Option<&str>) {
    let from_env = std::env::var(LANGUAGE_VAR).ok();
    choose(&pick(from_env.as_deref(), saved, computer, &shipped()));
}

/// The language this run uses, for example `nl`.
pub fn current() -> String {
    loader().current_language().to_string()
}

/// The loader the messages are made with.
pub fn loader() -> Arc<FluentLanguageLoader> {
    #[cfg(test)]
    if let Some(chosen) = tests::CHOSEN.with(|c| c.borrow().clone()) {
        return chosen;
    }
    LOADER.get_or_init(|| Arc::new(build(&Words, "en"))).clone()
}

/// A message in the language of this run: `msg!("id")` or `msg!("id", room = name, count = 3)`.
macro_rules! msg {
    ($id:literal) => {
        ::i18n_embed_fl::fl!($crate::i18n::loader(), $id)
    };
    ($id:literal, $($args:tt)*) => {
        ::i18n_embed_fl::fl!($crate::i18n::loader(), $id, $($args)*)
    };
}
pub(crate) use msg;

/// The reason an I/O error gives, in the language of this run. The common ones (a file, the disk or the network) are
/// messages of their own, so a Dutch sentence does not hold the computer's English text; any other reason is passed on as the
/// computer words it.
pub fn io_reason(e: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    match e.kind() {
        NotFound => msg!("io-reason-not-found"),
        PermissionDenied => msg!("io-reason-no-permission"),
        StorageFull => msg!("io-reason-disk-full"),
        ResourceBusy => msg!("io-reason-busy"),
        TimedOut => msg!("io-reason-slow"),
        ConnectionRefused => msg!("io-reason-refused"),
        HostUnreachable | NetworkUnreachable => msg!("io-reason-no-way"),
        NetworkDown | AddrNotAvailable => msg!("io-reason-no-network"),
        ConnectionReset | ConnectionAborted | BrokenPipe => msg!("io-reason-cut-off"),
        AddrInUse => msg!("io-reason-port-taken"),
        _ => e.to_string(),
    }
}

/// The same for an error that may be an I/O error: any other error is already in its own words.
pub fn reason(e: &(dyn std::error::Error + Send + Sync + 'static)) -> String {
    e.downcast_ref::<std::io::Error>().map(io_reason).unwrap_or_else(|| e.to_string())
}

/// Items one after another with the language's separator: "a, b, c". The separator is a message, so a language can change it.
pub fn list_comma(items: &[String]) -> String {
    let mut items = items.iter();
    let first = items.next().cloned().unwrap_or_default();
    items.fold(first, |head, tail| msg!("list-comma", head = head, tail = tail.as_str()))
}

/// Items as a spoken list: "a", "a and b", "a, b and c". Both joins are messages, so a language can change them.
pub fn list_and(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [first, second] => msg!("list-and-two", first = first.as_str(), second = second.as_str()),
        [rest @ .., last] => msg!("list-and-last", rest = list_comma(rest), last = last.as_str()),
    }
}

/// Marks that end a sentence and are followed by a space before the next one: full stop, ! and ?, the Devanagari
/// danda, the Arabic question mark, the Ethiopic full stop and the ellipsis. `sentence` and the JSON split of
/// message and advice read this one list.
pub const SPACED_ENDS: [char; 7] = ['.', '!', '?', '\u{0964}', '\u{061F}', '\u{1362}', '\u{2026}'];

/// Marks that end a sentence where they stand, because the language writes no space after them: the ideographic
/// full stop and the full-width ! and ?.
pub const UNSPACED_ENDS: [char; 3] = ['\u{3002}', '\u{FF01}', '\u{FF1F}'];

/// Does this mark end a sentence?
pub fn ends_sentence(c: char) -> bool {
    SPACED_ENDS.contains(&c) || UNSPACED_ENDS.contains(&c)
}

/// A reason that is put in front of more words: itself a whole sentence, so it ends in a sentence mark
/// (`ends_sentence`) and the next sentence can follow it after a space.
pub fn sentence(text: &str) -> String {
    let text = text.trim_end();
    if text.ends_with(ends_sentence) {
        text.to_string()
    } else {
        format!("{text}.")
    }
}

/// Items as a spoken choice: "a", "a or b", "a, b or c". Both joins are messages, so a language can change them.
pub fn list_or(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [first, second] => msg!("list-or-two", first = first.as_str(), second = second.as_str()),
        [rest @ .., last] => msg!("list-or-last", rest = list_comma(rest), last = last.as_str()),
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    #[test]
    fn the_common_reasons_of_the_computer_are_messages_and_the_rest_stays_raw() {
        use std::io::{Error, ErrorKind};
        let kinds = [ErrorKind::NotFound, ErrorKind::PermissionDenied, ErrorKind::StorageFull, ErrorKind::ResourceBusy];
        let english: Vec<String> = kinds.iter().map(|k| io_reason(&Error::from(*k))).collect();
        assert_eq!(english, ["the file or folder is not there", "this computer does not let sonostune use it", "the disk is full", "another program is using it"]);
        let dutch: Vec<String> = tests::in_language("nl", || kinds.iter().map(|k| io_reason(&Error::from(*k))).collect());
        assert_eq!(dutch, ["het bestand of de map is er niet", "deze computer laat sonostune er niet bij", "de schijf is vol", "een ander programma gebruikt het"]);
        assert!(dutch.iter().all(|d| !d.contains("not found") && !d.contains("denied")));
        let network = [ErrorKind::TimedOut, ErrorKind::ConnectionRefused, ErrorKind::HostUnreachable, ErrorKind::NetworkUnreachable, ErrorKind::NetworkDown, ErrorKind::AddrNotAvailable, ErrorKind::ConnectionReset, ErrorKind::ConnectionAborted, ErrorKind::BrokenPipe, ErrorKind::AddrInUse];
        let english: Vec<String> = network.iter().map(|k| io_reason(&Error::from(*k))).collect();
        let (way, off, cut) = ("it is off, or can't be reached from this network", "this computer is not on that network", "the connection was cut off");
        assert_eq!(english, ["it took too long", "it refused the connection", way, way, off, off, cut, cut, cut, "another program is using the port"]);
        let dutch: Vec<String> = tests::in_language("nl", || network.iter().map(|k| io_reason(&Error::from(*k))).collect());
        let (way, off, cut) = ("het staat uit, of is niet te bereiken vanaf dit netwerk", "deze computer zit niet op dat netwerk", "de verbinding werd verbroken");
        assert_eq!(dutch, ["het duurde te lang", "het weigerde de verbinding", way, way, off, off, cut, cut, cut, "een ander programma gebruikt de poort"]);
        // any other reason is the computer's own words
        let other = Error::other("the cable fell out");
        assert_eq!(io_reason(&other), "the cable fell out");
        assert_eq!(tests::in_language("nl", || io_reason(&other)), "the cable fell out");
        // in a box: an I/O error is told apart by its type, any other keeps its text
        let boxed: Box<dyn std::error::Error + Send + Sync> = Box::new(Error::from(ErrorKind::NetworkDown));
        assert_eq!(tests::in_language("nl", || reason(&*boxed)), off);
        let text: Box<dyn std::error::Error + Send + Sync> = "no IP number".into();
        assert_eq!(reason(&*text), "no IP number");
    }

    #[test]
    fn a_reason_that_already_ends_in_a_sentence_mark_gets_no_full_stop() {
        for done in ["Wait.", "Wait!", "Wait?", "Wait\u{2026}", "\u{0930}\u{0941}\u{0915}\u{094B}\u{0964}", "\u{4E0D}\u{884C}\u{3002}", "\u{0644}\u{0645}\u{061F}", "Wait.  "] {
            assert_eq!(sentence(done), done.trim_end(), "{done}");
        }
        assert_eq!(sentence("Wait"), "Wait.");
        assert!(SPACED_ENDS.iter().chain(UNSPACED_ENDS.iter()).all(|&c| ends_sentence(c)) && !ends_sentence(','));
    }
    use i18n_embed::AssetsMultiplexor;
    use std::cell::RefCell;

    /// A made-up language for the tests (`i18n_test/xx`). It is not part of the program.
    #[derive(RustEmbed)]
    #[folder = "i18n_test/"]
    struct MadeUp;

    thread_local! {
        pub(super) static CHOSEN: RefCell<Option<Arc<FluentLanguageLoader>>> = const { RefCell::new(None) };
    }

    /// Put back English when the test ends, however it ends.
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            CHOSEN.with(|c| *c.borrow_mut() = None);
        }
    }

    /// Run `f` with the messages of this thread in `language`, built the way the program builds them. Other
    /// tests keep English, because the choice is per thread.
    pub fn in_language<T>(language: &str, f: impl FnOnce() -> T) -> T {
        let assets = AssetsMultiplexor::new([Box::new(MadeUp) as Box<dyn I18nAssets + Send + Sync>, Box::new(Words)]);
        let loader = Arc::new(build(&assets, language));
        CHOSEN.with(|c| *c.borrow_mut() = Some(loader));
        let _reset = Reset;
        f()
    }

    fn ids(text: &str) -> Vec<String> {
        text.lines().filter(|l| !l.starts_with([' ', '#', '\n']) && l.contains(" =")).map(|l| l.split(" =").next().unwrap().to_string()).collect()
    }

    fn english() -> String {
        String::from_utf8(Words::get("en/sonostune.ftl").expect("the English file is embedded").data.to_vec()).unwrap()
    }

    #[test]
    fn english_is_embedded_and_is_the_default() {
        assert_eq!(msg!("recover-stuck"), "The speaker is not back yet.");
        assert_eq!(loader().current_language().to_string(), "en");
    }

    #[test]
    fn a_language_without_a_file_stays_english() {
        let loader = build(&Words, "fr");
        assert_eq!(loader.current_language().to_string(), "en");
        // and a language that isn't even a language
        assert_eq!(build(&Words, "not a language").current_language().to_string(), "en");
    }

    fn shipped_now() -> Vec<String> {
        vec!["en".to_string(), "nl".to_string()]
    }

    #[test]
    fn every_language_with_a_file_is_known_and_has_its_own_name() {
        let shipped = shipped();
        assert!(shipped.contains(&"en".to_string()) && shipped.contains(&"nl".to_string()), "{shipped:?}");
        assert_eq!(name_of("nl"), "Nederlands");
        assert_eq!(name_of("en"), "English");
        assert!(shipped.iter().all(|l| name_of(l) != l.as_str() || l == "xx"), "a shipped language needs a name in name_of: {shipped:?}");
    }

    #[test]
    fn the_computers_way_of_writing_a_language_is_matched() {
        for tag in ["nl", "nl-NL", "nl_NL", "nl_NL.UTF-8", "NL", "nl-BE", "nl_BE@euro", " nl "] {
            assert_eq!(match_shipped(tag, &shipped_now()).as_deref(), Some("nl"), "{tag}");
        }
        assert_eq!(match_shipped("en-GB", &shipped_now()).as_deref(), Some("en"));
        for tag in ["", "C", "POSIX", "fr-FR", "de", "-", "nlx", "not a language"] {
            assert_eq!(match_shipped(tag, &shipped_now()), None, "{tag}");
        }
    }

    #[test]
    fn the_environment_wins_then_the_saved_choice_then_the_computer() {
        let s = shipped_now();
        // nothing says anything: English
        assert_eq!(pick(None, None, None, &s), "en");
        // the computer is Dutch
        assert_eq!(pick(None, None, Some("nl-NL"), &s), "nl");
        // a language we have no file for on the computer is English
        assert_eq!(pick(None, None, Some("fr-FR"), &s), "en");
        // the saved choice beats the computer, both ways
        assert_eq!(pick(None, Some("en"), Some("nl-NL"), &s), "en");
        assert_eq!(pick(None, Some("nl"), Some("en-US"), &s), "nl");
        // a saved choice that is no language we have is ignored, the computer decides
        assert_eq!(pick(None, Some("klingon"), Some("nl-NL"), &s), "nl");
        // the variable beats everything
        assert_eq!(pick(Some("en"), Some("nl"), Some("nl-NL"), &s), "en");
        assert_eq!(pick(Some("nl"), Some("en"), Some("en-US"), &s), "nl");
        // a variable for a language we have no file for means English, and the saved choice does not step in
        assert_eq!(pick(Some("fr"), Some("nl"), Some("nl-NL"), &s), "en");
        // an empty variable counts as not set
        assert_eq!(pick(Some("  "), Some("nl"), None, &s), "nl");
        // the tags Android's Locale.toLanguageTag() gives: region, script, extensions, and "und" for none
        for (tag, want) in [("nl-NL", "nl"), ("nl-BE", "nl"), ("en-GB", "en"), ("zh-Hans-CN", "en"), ("nl-NL-u-ca-gregory", "nl"), ("und", "en"), ("", "en")] {
            assert_eq!(pick(None, None, Some(tag), &s), want, "{tag}");
        }
        // a language kept in the app wins over the phone's, as on a computer
        assert_eq!(pick(None, Some("en"), Some("nl-NL"), &s), "en");
    }

    #[test]
    fn values_come_out_whole_with_no_invisible_marks() {
        let said = msg!("recover-forget-none", room = "Den");
        assert_eq!(said, "There is no note for Den. Nothing to forget.");
        assert!(!said.contains(['\u{2068}', '\u{2069}']));
    }

    #[test]
    fn the_english_file_follows_the_writing_rules() {
        let text = english();
        for bad in ['\u{2014}', '\u{2013}', '\u{2068}', '\u{2069}'] {
            assert!(!text.contains(bad), "{bad:?} in the English file");
        }
    }

    /// Load `language` from `assets` the way the program does and check that it is really in use and that
    /// every message English has is in its own file and not only found through the English behind it. A file
    /// with a broken message loads (the loader only logs the error) but the message is missing.
    fn check(assets: &dyn I18nAssets, language: &str) {
        let loader = build(assets, language);
        assert_eq!(loader.current_language().to_string(), language, "{language} is not loaded");
        for id in ids(&english()) {
            let first = std::cell::Cell::new(true);
            let found = std::cell::Cell::new(false);
            loader.with_bundles_mut(|bundle| {
                if first.replace(false) {
                    found.set(bundle.has_message(&id));
                }
            });
            assert!(found.get(), "{language} has no working message {id}");
        }
    }

    #[test]
    fn every_shipped_language_loads_and_has_every_message() {
        let mut languages: Vec<String> = Words::iter().filter_map(|f| f.split_once('/').map(|(l, _)| l.to_string())).collect();
        languages.sort();
        languages.dedup();
        assert!(languages.contains(&"en".to_string()), "{languages:?}");
        for language in languages {
            check(&Words, &language);
        }
    }

    fn dutch() -> String {
        String::from_utf8(Words::get("nl/sonostune.ftl").expect("the Dutch file is embedded").data.to_vec()).unwrap().replace("\r\n", "\n")
    }

    /// Every message as (id, whole text after the id): the first line and the lines that go on under it.
    fn messages(text: &str) -> Vec<(String, String)> {
        let mut found: Vec<(String, String)> = Vec::new();
        let mut open = false;
        for line in text.lines() {
            if !line.starts_with([' ', '#']) && line.contains(" =") {
                let (id, body) = line.split_once('=').unwrap();
                found.push((id.trim().to_string(), body.to_string()));
                open = true;
            } else if line.starts_with(' ') && open {
                let last = found.last_mut().unwrap();
                last.1.push('\n');
                last.1.push_str(line);
            } else {
                open = false;
            }
        }
        found
    }

    /// The names a message fills in (`{ $room }`), the keys it selects on (`[one]`) and the messages it points at
    /// (`{ list-comma }`), each once and sorted: a translation may move them and may use a key's branch in a different
    /// shape, but may not lose or invent one.
    fn parts(body: &str) -> (Vec<String>, Vec<String>, Vec<String>) {
        let mut names = Vec::new();
        let mut keys = Vec::new();
        let mut refs = Vec::new();
        let mut rest = body;
        while let Some(at) = rest.find('{') {
            let inner = rest[at + 1..].trim_start();
            if let Some(name) = inner.strip_prefix('$') {
                names.push(name.chars().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '-').collect::<String>());
            } else if inner.starts_with(|c: char| c.is_ascii_lowercase()) {
                let id: String = inner.chars().take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '-').collect();
                if inner[id.len()..].trim_start().starts_with('}') {
                    refs.push(id);
                }
            }
            rest = &rest[at + 1..];
        }
        for line in body.lines() {
            let line = line.trim_start().trim_start_matches('*');
            if let Some(key) = line.strip_prefix('[').and_then(|l| l.split_once(']')) {
                keys.push(key.0.to_string());
            }
        }
        for list in [&mut names, &mut keys, &mut refs] {
            list.sort();
            list.dedup();
        }
        (names, keys, refs)
    }

    #[test]
    fn dutch_has_the_same_messages_in_the_same_order_as_english() {
        let (en, nl) = (ids(&english()), ids(&dutch()));
        assert!(en.len() > 1000, "the id reader found {} messages", en.len());
        let missing: Vec<&String> = en.iter().filter(|i| !nl.contains(i)).collect();
        let extra: Vec<&String> = nl.iter().filter(|i| !en.contains(i)).collect();
        assert!(missing.is_empty(), "English has these and Dutch does not (add them to i18n/nl/sonostune.ftl): {missing:?}");
        assert!(extra.is_empty(), "Dutch has these and English does not: {extra:?}");
        assert_eq!(en, nl, "same messages, same order");
    }

    #[test]
    fn no_message_has_an_em_or_en_dash() {
        for (name, text) in [("English", english()), ("Dutch", dutch())] {
            let found: Vec<(usize, &str)> = text.lines().enumerate().filter(|(_, l)| l.contains('\u{2014}') || l.contains('\u{2013}')).map(|(n, l)| (n + 1, l)).collect();
            assert!(found.is_empty(), "{name} has a dash (use a comma, a colon or a new sentence): {found:?}");
        }
    }

    #[test]
    fn every_dutch_message_fills_in_the_same_values_and_selects_on_the_same_keys() {
        let english = english().replace("\r\n", "\n");
        let nl: std::collections::HashMap<_, _> = messages(&dutch()).into_iter().collect();
        let en = messages(&english);
        assert!(en.len() > 1000 && en.len() == nl.len(), "{} English and {} Dutch messages", en.len(), nl.len());
        let mut wrong = Vec::new();
        for (id, body) in &en {
            if parts(body) != parts(&nl[id]) {
                wrong.push(format!("{id}: English {:?}, Dutch {:?}", parts(body), parts(&nl[id])));
            }
        }
        assert!(wrong.is_empty(), "values or keys changed in the translation:\n{}", wrong.join("\n"));
    }

    #[test]
    fn the_parts_reader_sees_names_keys_and_references() {
        let (names, keys, refs) = parts(" { $count ->\n    [one] { $count } day\n   *[other] { $count } days { list-comma }\n  } { $room }");
        assert_eq!(names, ["count", "room"]);
        assert_eq!(keys, ["one", "other"]);
        assert_eq!(refs, ["list-comma"]);
        // a literal in quotes is no name, and a message that is only text has no parts
        assert_eq!(parts(" { \"  * \" }Plain text"), (vec![], vec![], vec![]));
    }

    #[test]
    fn the_dutch_file_follows_the_writing_rules() {
        let text = dutch();
        for bad in ['\u{2014}', '\u{2013}', '\u{2068}', '\u{2069}'] {
            assert!(!text.contains(bad), "{bad:?} in the Dutch file");
        }
        // the commands people type are not translated
        for command in ["sonostune recover --forget", "sonostune undo", "sonostune queue move 5 to 2", "mon,wed,fri", "--room"] {
            assert!(text.contains(command), "the Dutch file lost the command {command}");
        }
    }

    #[test]
    fn dutch_is_used_when_asked_for_and_reads_as_dutch() {
        in_language("nl", || {
            assert_eq!(loader().current_language().to_string(), "nl");
            assert_eq!(msg!("recover-stuck"), "De speaker staat nog niet weer zoals hij stond.");
            // values come out whole, with no invisible marks
            let said = msg!("recover-forget-none", room = "Den");
            assert_eq!(said, "Er is geen notitie voor Den. Er valt niets te vergeten.");
            assert!(!said.contains(['\u{2068}', '\u{2069}']));
        });
        // other threads keep English
        assert_eq!(msg!("recover-stuck"), "The speaker is not back yet.");
    }

    #[test]
    fn the_backup_message_counts_rooms_profiles_and_alarms_in_the_singular_too() {
        let said = |rooms: i64, profiles: i64, alarms: i64| msg!("backup-saved", file = "b.txt", rooms = rooms, profiles = profiles, alarms = alarms, command = "sonostune restore");
        assert_eq!(said(1, 1, 1), "Saved b.txt: 1 room, 1 profile and 1 alarm. Put it back with: sonostune restore");
        assert_eq!(said(2, 0, 3), "Saved b.txt: 2 rooms, 0 profiles and 3 alarms. Put it back with: sonostune restore");
        in_language("nl", || {
            assert_eq!(said(1, 1, 1), "b.txt is bewaard: 1 kamer, 1 profiel en 1 wekker. Zet hem terug met: sonostune restore");
            assert_eq!(said(2, 0, 3), "b.txt is bewaard: 2 kamers, 0 profielen en 3 wekkers. Zet hem terug met: sonostune restore");
        });
        in_language("xx", || assert!(said(1, 1, 1).contains("1 room, 1 profile and 1 alarm")));
    }

    #[test]
    fn the_made_up_language_loads_the_same_way() {
        check(&AssetsMultiplexor::new([Box::new(MadeUp) as Box<dyn I18nAssets + Send + Sync>, Box::new(Words)]), "xx");
    }

    #[test]
    fn a_broken_message_is_caught_by_the_check() {
        #[derive(RustEmbed)]
        #[folder = "i18n_broken/"]
        struct Broken;
        let assets = AssetsMultiplexor::new([Box::new(Broken) as Box<dyn I18nAssets + Send + Sync>, Box::new(Words)]);
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(&assets, "yy"))).is_err());
    }

    #[test]
    fn the_made_up_language_has_every_message_english_has() {
        let made_up = String::from_utf8(MadeUp::get("xx/sonostune.ftl").unwrap().data.to_vec()).unwrap();
        let (en, xx) = (ids(&english()), ids(&made_up));
        assert!(en.len() > 20, "the id reader found {} messages", en.len());
        assert_eq!(en, xx, "same messages, same order");
    }

    #[test]
    fn every_message_in_the_made_up_language_is_marked() {
        let made_up = String::from_utf8(MadeUp::get("xx/sonostune.ftl").unwrap().data.to_vec()).unwrap();
        // a message is its first line and the lines that go on under it
        let mut messages: Vec<Vec<&str>> = Vec::new();
        for line in made_up.lines() {
            if !line.starts_with([' ', '#']) && line.contains(" =") {
                messages.push(vec![line]);
            } else if line.starts_with(' ') {
                if let Some(last) = messages.last_mut().filter(|m| !m.is_empty()) {
                    last.push(line);
                }
            } else {
                // a comment or a blank line ends the message above it
                messages.push(Vec::new());
            }
        }
        let messages: Vec<String> = messages.into_iter().filter(|m| !m.is_empty()).map(|m| m.join("\n")).collect();
        assert!(messages.len() > 400, "only {} messages found", messages.len());
        // a message made only of other messages is marked through them
        let known = ids(&made_up);
        for m in messages {
            assert!(m.contains("xx: ") || only_references(&m, &known), "not marked in the made-up language: {m}");
        }
    }

    /// True when the message is nothing but one or more `{ some-id }` references to existing messages, and spaces.
    fn only_references(message: &str, known: &[String]) -> bool {
        let mut rest = message.split_once('=').map_or("", |(_, body)| body).trim();
        let mut found = 0;
        while !rest.is_empty() {
            let Some((id, after)) = rest.strip_prefix('{').and_then(|r| r.split_once('}')) else { return false };
            if !known.iter().any(|k| k == id.trim()) {
                return false;
            }
            found += 1;
            rest = after.trim_start();
        }
        found > 0
    }

    #[test]
    fn only_a_message_made_of_references_to_real_messages_passes_without_a_mark() {
        // a checkout on Windows may have CRLF line ends
        let made_up = String::from_utf8(MadeUp::get("xx/sonostune.ftl").unwrap().data.to_vec()).unwrap().replace("\r\n", "\n");
        let known = ids(&made_up);
        let composed = "connect-none-found = { connect-none-found-short }\n    { connect-none-found-details }";
        assert!(only_references(composed, &known));
        assert!(only_references(&composed.replace('\n', "\r\n"), &known), "CRLF line ends are only spaces");
        // an unmarked message, even in lowercase words, is not a reference
        assert!(!only_references("window-details = details", &known));
        assert!(!only_references("window-details = { window-details } and more", &known), "text besides the references");
        assert!(!only_references("window-details = { no-such-message }", &known), "a reference to nothing");
        assert!(!only_references("window-details =", &known), "nothing at all");
        // the real file has the composed message and it passes
        assert!(made_up.contains(composed));
    }

    #[test]
    fn a_made_up_language_is_used_for_one_thread_only() {
        in_language("xx", || {
            assert_eq!(msg!("recover-stuck"), "xx: The speaker is not back yet.");
            assert_eq!(std::thread::spawn(|| msg!("recover-stuck")).join().unwrap(), "The speaker is not back yet.");
        });
        assert_eq!(msg!("recover-stuck"), "The speaker is not back yet.");
    }
}
