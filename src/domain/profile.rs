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
/// for a built-in.
pub fn check_name(name: &str) -> Result<(), String> {
    let ok_chars = name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ' '));
    if name.trim().is_empty() || name.len() > 40 || !ok_chars || name.starts_with(' ') || name.ends_with(' ') {
        return Err(msg!("profile-name-bad", name = name));
    }
    if is_device_name(name) {
        return Err(msg!("profile-name-device", name = name));
    }
    if BUILT_IN.contains(&name.to_lowercase().as_str()) {
        return Err(msg!("profile-name-built-in", name = name));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
