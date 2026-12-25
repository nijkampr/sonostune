//! Profiles: a named set of settings. Four built-in starting points; anything
//! else is saved by the user from the speaker's current sound.

use super::setting::{Setting, Speech, Value};
use crate::i18n::msg;

pub type Sound = Vec<(Setting, Value)>;

pub const BUILT_IN: [&str; 4] = ["film", "music", "late", "party"];

/// A built-in profile. Starting points, not gospel: save your own with
/// `sonostune save <name>`.
pub fn built_in(name: &str) -> Option<Sound> {
    use Value::{Level, On};
    let (sub, bass, treble, surround, height, loudness, night, speech) = match name {
        "film" => (5, 1, 0, 0, 3, true, false, Speech::Off),
        "music" => (3, 0, 0, 0, 0, true, false, Speech::Off),
        "late" => (0, 0, 1, 2, 0, false, true, Speech::High),
        "party" => (9, 3, 2, 3, 3, true, false, Speech::Off),
        _ => return None,
    };
    Some(vec![
        (Setting::Sub, Level(sub)),
        (Setting::Bass, Level(bass)),
        (Setting::Treble, Level(treble)),
        (Setting::Surround, Level(surround)),
        (Setting::Height, Level(height)),
        (Setting::Loudness, On(loudness)),
        (Setting::Night, On(night)),
        (Setting::Speech, Value::Speech(speech)),
    ])
}

/// The one name a built-in profile has, whatever the capitals: `Music`, `music` and `MUSIC` are the same profile.
/// None for any other name. The name is not trimmed: a name with a space around it is not one of the four.
pub fn built_in_key(name: &str) -> Option<&'static str> {
    BUILT_IN.iter().copied().find(|b| b.eq_ignore_ascii_case(name))
}

/// What a built-in profile is for, in a few words.
pub fn about(name: &str) -> Option<String> {
    BUILT_IN.iter().find(|b| **b == name).map(|&key| msg!("profile-about", profile = key))
}

/// The names Windows keeps for devices (`nul`, `con`, `com1`, ...): a file with one of them as its name, with any ending,
/// can't be made there.
fn is_device_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    matches!(n.as_str(), "nul" | "con" | "aux" | "prn") || (n.len() == 4 && (n.starts_with("com") || n.starts_with("lpt")) && matches!(n.as_bytes()[3], b'1'..=b'9'))
}

/// A name that is safe as a file name on every system and can't be mistaken
/// for a built-in. For a profile that is new: the four built-in names are not new, they are changed (see [check_file_name]).
pub fn check_name(name: &str) -> Result<(), String> {
    check_file_name(name)?;
    if built_in_key(name).is_some() {
        return Err(msg!("profile-name-built-in", name = name));
    }
    Ok(())
}

/// The same without the built-in rule: a name any profile file may have, one of the four included.
pub fn check_file_name(name: &str) -> Result<(), String> {
    let ok_chars = name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ' '));
    if name.trim().is_empty() || name.len() > 40 || !ok_chars || name.starts_with(' ') || name.ends_with(' ') {
        return Err(msg!("profile-name-bad", name = name));
    }
    if is_device_name(name) {
        return Err(msg!("profile-name-device", name = name));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_four_names_are_one_profile_whatever_the_capitals() {
        for name in ["music", "Music", "MUSIC", "mUsIc"] {
            assert_eq!(built_in_key(name), Some("music"), "{name}");
            assert!(check_name(name).is_err(), "{name} is not a new name");
            assert!(check_file_name(name).is_ok(), "{name} may have a file");
        }
        assert_eq!(built_in_key("Film"), Some("film"));
        for other in ["musicc", " music", "music ", "my music", ""] {
            assert_eq!(built_in_key(other), None, "{other:?}");
        }
        assert!(check_file_name("../music").is_err() && check_file_name("nul").is_err());
    }

    #[test]
    fn every_built_in_exists_and_stays_in_range() {
        for name in BUILT_IN {
            let p = built_in(name).unwrap();
            for (s, v) in p {
                assert_eq!(s.parse(&v.text()), Ok(v), "{name}: {} out of range", s.key());
            }
        }
        assert!(built_in("nope").is_none());
    }

    #[test]
    fn profile_names_cannot_escape_the_folder() {
        for bad in ["../evil", "a/b", "a\\b", "", " ", ".hidden", "x".repeat(41).as_str(), "Film"] {
            assert!(check_name(bad).is_err(), "{bad:?} should be refused");
        }
        // Windows keeps these for devices, whatever follows the name
        for device in ["nul", "NUL", "con", "Aux", "prn", "com1", "COM9", "lpt1", "lpt9"] {
            assert!(check_name(device).is_err(), "{device:?} should be refused");
        }
        for good in ["com", "com10", "lpt0", "nulls", "console", "pre-trueplay", "Movie night", "late_2"] {
            assert!(check_name(good).is_ok(), "{good:?} should be fine");
        }
    }
}
