//! Profiles: a named set of settings. Four built-in starting points; anything
//! else is saved by the user from the speaker's current sound.

use super::setting::{Setting, Speech, Value};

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
pub fn about(name: &str) -> Option<&'static str> {
    Some(match name {
        "film" => "more sub and height for films",
        "music" => "close to flat, a little sub",
        "late" => "night sound and clearer speech, for late evenings",
        "party" => "more sub and bass",
        _ => return None,
    })
}

/// A name that is safe as a file name on every system and can't be mistaken
/// for a built-in.
pub fn check_name(name: &str) -> Result<(), String> {
    let ok_chars = name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ' '));
    if name.trim().is_empty() || name.len() > 40 || !ok_chars || name.starts_with(' ') || name.ends_with(' ') {
        return Err(format!("'{name}' won't work as a profile name: use up to 40 characters, which can be the letters A to Z (no accents), digits, spaces, - or _. Pick another name."));
    }
    if BUILT_IN.contains(&name.to_lowercase().as_str()) {
        return Err(format!("'{name}' is a built-in profile; pick another name"));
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
        for good in ["pre-trueplay", "Movie night", "late_2"] {
            assert!(check_name(good).is_ok(), "{good:?} should be fine");
        }
    }
}
