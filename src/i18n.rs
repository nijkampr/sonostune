//! The words people read. Each language is one Fluent file (`i18n/<language>/sonostune.ftl`), English
//! being the one every message must exist in. The files are embedded in the program, in debug builds too
//! (the phone test build is one), so nothing is read from disk at run time.
//!
//! One language per process, chosen once at start: [init_from_env] reads `SONOSTUNE_LANGUAGE` (on
//! Android the app passes the phone's language to [choose] instead). A language we have no file for
//! stays English. Asking for a message is `msg!("message-id", name = value)`: the id and the names are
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

/// Choose the language for this whole run. Only the first choice counts, and it must come before the first
/// message is made. Says which language is used: the one asked for, or English when there is no file for it.
pub fn choose(language: &str) -> String {
    let loader = LOADER.get_or_init(|| Arc::new(build(&Words, language)));
    loader.current_language().to_string()
}

/// [choose] with the language from the environment, when it is set.
pub fn init_from_env() {
    if let Some(language) = std::env::var(LANGUAGE_VAR).ok().filter(|l| !l.trim().is_empty()) {
        choose(language.trim());
    }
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
        let loader = build(&Words, "nl");
        assert_eq!(loader.current_language().to_string(), "en");
        // and a language that isn't even a language
        assert_eq!(build(&Words, "not a language").current_language().to_string(), "en");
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
