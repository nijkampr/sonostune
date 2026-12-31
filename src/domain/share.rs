//! Sharing a profile as a short text: "sonostune1:" then the profile in a URL-safe form, a dot and a check
//! value. The text carries the name and sound settings and nothing else (no volume, light or button lock, and
//! nothing from the speaker's account), and a damaged copy is noticed before anything is saved.

use super::profile::{check_new_name, Sound};
use super::setting::Setting;
use crate::i18n::msg;

/// How a shared profile starts. The 1 is the version of this format.
pub const PREFIX: &str = "sonostune1:";

/// A real profile is a few hundred characters; anything far longer is not one.
pub const MAX_LEN: usize = 4000;

/// Does this setting belong in a shared profile? The sound of the room, not the volume it is played at, the
/// light or the lock on the buttons, and not how far the rear speakers are from the seat: that is the room, not a taste.
pub fn is_shared(s: Setting) -> bool {
    !matches!(s, Setting::Volume | Setting::Light | Setting::Lock | Setting::LeftRearDistance | Setting::RightRearDistance)
}

/// A profile read from a shared text.
#[derive(Debug, PartialEq)]
pub struct Shared {
    /// The name it was shared under, when that is a name this program accepts (one of the four built-in names too: the window asks before it takes it).
    pub name: Option<String>,
    pub sound: Sound,
}

/// The text for sharing: the name and the sound settings that are shared.
pub fn encode(name: &str, sound: &Sound) -> String {
    let mut body = format!("{}\n", name.trim());
    for (s, v) in sound.iter().filter(|(s, _)| is_shared(*s)) {
        body.push_str(&format!("{}={}\n", s.key(), v.plain().text()));
    }
    format!("{PREFIX}{}.{:08x}", base64url(body.as_bytes()), crc32(body.as_bytes()))
}

/// Read a shared text. Spaces and line breaks from copying are ignored. Anything that is not a whole, undamaged
/// text from this version gives a message that says what to do.
pub fn decode(text: &str) -> Result<Shared, String> {
    let t: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let t = t.trim_matches(|c| matches!(c, '"' | '\'' | '<' | '>' | '`'));
    if t.len() > MAX_LEN {
        return Err(msg!("share-too-long"));
    }
    let Some(rest) = t.strip_prefix(PREFIX) else {
        // a later version of the format starts "sonostune2:" and so on
        let newer = t.strip_prefix("sonostune").and_then(|r| r.split_once(':')).is_some_and(|(v, _)| !v.is_empty() && v.chars().all(|c| c.is_ascii_digit()));
        return Err(if newer { msg!("share-newer") } else { msg!("share-not-ours") });
    };
    let damaged = || msg!("share-damaged");
    let (payload, check) = rest.rsplit_once('.').ok_or_else(damaged)?;
    let body = unbase64url(payload).ok_or_else(damaged)?;
    if check.len() != 8 || u32::from_str_radix(check, 16).ok() != Some(crc32(&body)) {
        return Err(damaged());
    }
    let body = String::from_utf8(body).map_err(|_| damaged())?;
    let mut lines = body.lines();
    let name = lines.next().map(str::trim).filter(|n| check_new_name(n).is_ok() || crate::domain::profile::built_in_key(n).is_some()).map(str::to_string);
    let mut sound: Sound = Vec::new();
    for line in lines {
        // a key this version doesn't know, or a setting that is not shared, is left out
        let Some((k, v)) = line.split_once('=') else { continue };
        let Some(s) = Setting::from_key(k).filter(|s| is_shared(*s)) else { continue };
        let Ok(value) = s.parse(v) else { continue };
        if !sound.iter().any(|(have, _)| *have == s) {
            sound.push((s, value));
        }
    }
    if sound.is_empty() {
        return Err(msg!("share-empty"));
    }
    Ok(Shared { name, sound })
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Base64 with the URL-safe letters and no padding.
fn base64url(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 3);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | (*b as u32) << (16 - 8 * i));
        for i in 0..=chunk.len() {
            out.push(ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

fn unbase64url(text: &str) -> Option<Vec<u8>> {
    if text.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    for chunk in text.as_bytes().chunks(4) {
        let mut n = 0u32;
        for (i, c) in chunk.iter().enumerate() {
            let v = ALPHABET.iter().position(|a| a == c)? as u32;
            n |= v << (18 - 6 * i);
        }
        for i in 0..chunk.len() - 1 {
            out.push((n >> (16 - 8 * i)) as u8);
        }
        // the unused bits of the last letter must be zero, so one text has one spelling
        if chunk.len() < 4 && (n >> (24 - 6 * chunk.len())) & ((1 << (8 - 2 * chunk.len())) - 1) != 0 {
            return None;
        }
    }
    Some(out)
}

/// CRC-32 (the one zip and PNG use): catches a letter lost or changed in copying.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for b in bytes {
        crc ^= *b as u32;
        for _ in 0..8 {
            crc = if crc & 1 == 1 { crc >> 1 ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::setting::{Distance, MusicMode, Speech, Value};

    fn sample() -> Sound {
        vec![
            (Setting::Sub, Value::Level(-4)),
            (Setting::Bass, Value::Level(3)),
            (Setting::Night, Value::On(true)),
            (Setting::Speech, Value::Speech(Speech::High)),
            (Setting::TvVolume, Value::TvVolume(Some(25))),
            (Setting::MusicMode, Value::MusicMode(MusicMode::Full)),
        ]
    }

    #[test]
    fn a_profile_comes_back_the_way_it_went() {
        let text = encode("Movie night", &sample());
        assert!(text.starts_with("sonostune1:") && text.len() < 200, "{text}");
        assert_eq!(decode(&text), Ok(Shared { name: Some("Movie night".into()), sound: sample() }));
    }

    #[test]
    fn a_shared_profile_named_like_a_windows_device_has_no_name() {
        assert_eq!(decode(&encode("aux", &sample())).unwrap().name, None);
        assert_eq!(decode(&encode("auxiliary", &sample())).unwrap().name, Some("auxiliary".into()));
    }

    #[test]
    fn a_hand_made_text_with_a_kept_speech_level_is_read_without_it() {
        let body = "x\nbass=2\nspeech=off:4\n";
        let forged = format!("{PREFIX}{}.{:08x}", base64url(body.as_bytes()), crc32(body.as_bytes()));
        assert_eq!(decode(&forged).unwrap().sound, vec![(Setting::Bass, Value::Level(2))]);
    }

    #[test]
    fn a_shared_profile_carries_no_speech_level_from_somebodys_speaker() {
        let sound = vec![(Setting::Speech, Value::Speech(Speech::OffAt(4)))];
        assert_eq!(decode(&encode("x", &sound)).unwrap().sound[0].1.text(), "off");
    }

    #[test]
    fn copying_adds_spaces_line_breaks_and_quotes() {
        let text = encode("late", &sample());
        let (a, b) = text.split_at(20);
        assert_eq!(decode(&format!("  \"{a}\n  {b}\"  \n")).unwrap().sound, sample());
    }

    #[test]
    fn only_sound_settings_are_shared() {
        let mut sound = sample();
        sound.extend([(Setting::Volume, Value::Level(80)), (Setting::Light, Value::On(false)), (Setting::Lock, Value::On(true))]);
        sound.extend([(Setting::LeftRearDistance, Value::Distance(Distance::Near)), (Setting::RightRearDistance, Value::Distance(Distance::Far))]);
        let text = encode("x", &sound);
        assert_eq!(decode(&text).unwrap().sound, sample());
        // a hand-made text that sneaks them in is read without them
        let body = "x\nvol=90\nlock=on\nlight=off\nleftrear=near\nrightrear=2\nbass=2\naccount=secret\n";
        let forged = format!("{PREFIX}{}.{:08x}", base64url(body.as_bytes()), crc32(body.as_bytes()));
        assert_eq!(decode(&forged).unwrap().sound, vec![(Setting::Bass, Value::Level(2))]);
    }

    #[test]
    fn a_name_this_program_refuses_is_dropped_not_trusted() {
        for name in ["../evil", "", "nul"] {
            assert_eq!(decode(&encode(name, &sample())).unwrap().name, None, "{name:?}");
        }
        // one of the four is kept: the window asks before it takes the sound as the person's own version, and `import` asks for another name
        assert_eq!(decode(&encode("film", &sample())).unwrap().name.as_deref(), Some("film"));
    }

    #[test]
    fn a_damaged_text_says_so() {
        let text = encode("mine", &sample());
        let damaged = damaged_variants(&text);
        assert!(damaged.len() > 20);
        for bad in damaged {
            let e = decode(&bad).unwrap_err();
            assert!(e.contains("copy"), "{bad}: {e}");
        }
    }

    fn damaged_variants(text: &str) -> Vec<String> {
        let mut v = Vec::new();
        // one letter changed, in the payload and in the check value
        for i in [11, 15, 20, 30, text.len() - 12, text.len() - 9, text.len() - 5, text.len() - 1] {
            let mut b = text.as_bytes().to_vec();
            b[i] = if b[i] == b'A' { b'B' } else { b'A' };
            v.push(String::from_utf8(b).unwrap());
        }
        // cut short at every point from after the prefix
        for n in 12..text.len() {
            v.push(text[..n].to_string());
        }
        v.push(format!("{PREFIX}!!!!.00000000"));
        v.push(format!("{PREFIX}no dot at all"));
        v
    }

    #[test]
    fn other_texts_say_what_they_are() {
        assert!(decode("hello there").unwrap_err().contains("isn't a sonostune profile"));
        assert!(decode("").unwrap_err().contains("isn't a sonostune profile"));
        assert!(decode("sonostune2:abc.00000000").unwrap_err().contains("newer"));
        assert!(decode(&"A".repeat(5000)).unwrap_err().contains("too long"));
        let none = format!("{PREFIX}{}.{:08x}", base64url(b"x\nfoo=1\n"), crc32(b"x\nfoo=1\n"));
        assert!(decode(&none).unwrap_err().contains("no sound settings"));
    }

    #[test]
    fn base64_and_crc_match_the_known_answers() {
        assert_eq!(base64url(b""), "");
        assert_eq!(base64url(b"f"), "Zg");
        assert_eq!(base64url(b"fo"), "Zm8");
        assert_eq!(base64url(b"foo"), "Zm9v");
        assert_eq!(base64url(&[0xfb, 0xff]), "-_8");
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        for n in 0..9u8 {
            let bytes: Vec<u8> = (0..n).map(|i| i.wrapping_mul(97)).collect();
            assert_eq!(unbase64url(&base64url(&bytes)), Some(bytes));
        }
        assert_eq!(unbase64url("Zh"), None, "stray bits");
        assert_eq!(unbase64url("Z"), None);
    }
}
