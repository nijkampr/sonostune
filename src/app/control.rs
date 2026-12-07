//! Everyday control: change a setting, undo, profiles, the TV input.

use std::time::Duration;

use super::ports::{Speaker, Store};
use crate::domain::{profile, AudioFormat, Media, Setting, Sound, Value};
use crate::R;

/// Change one setting. With `undoable`, the sound from before is kept first
/// so `undo` can put it back. If that read fails, the previous undo step is
/// kept rather than one full of values we never read.
pub fn change(sp: &dyn Speaker, store: &dyn Store, setting: Setting, value: Value, undoable: bool) -> R<String> {
    if undoable {
        if let Ok(st) = sp.read() {
            if let Some(why) = st.missing(setting) {
                return Err(why.into());
            }
            let _ = store.save_undo(&st.sound());
        }
    }
    sp.write(setting, value)?;
    Ok(setting.describe(value))
}

/// The same, from words a person typed: `sub 4`, `night on`.
pub fn change_text(sp: &dyn Speaker, store: &dyn Store, key: &str, raw: &str, undoable: bool) -> R<String> {
    let setting = Setting::from_key(key).ok_or_else(|| format!("there's no setting called '{key}'"))?;
    let value = setting.parse(raw)?;
    change(sp, store, setting, value, undoable)
}

/// Put back the sound from before the last change.
pub fn undo(sp: &dyn Speaker, store: &dyn Store) -> R<String> {
    let sound = store.load_undo()?.ok_or("There is nothing to undo yet. Undo puts back the sound from before your last change, so change something first.")?;
    let failed = write_all(sp, &sound);
    Ok(report("put back the sound from before the last change".into(), &failed))
}

/// Apply a built-in or saved profile. Undoable; settings for hardware the
/// speaker lacks are skipped.
pub fn apply_profile(sp: &dyn Speaker, store: &dyn Store, name: &str) -> R<String> {
    let sound = profile_sound(store, name)?;
    let sound: Sound = match sp.read() {
        Ok(st) => {
            let _ = store.save_undo(&st.sound());
            sound.into_iter().filter(|(s, _)| st.supports(*s)).collect()
        }
        Err(_) => sound,
    };
    let failed = write_all(sp, &sound);
    Ok(report(format!("profile '{name}' applied ({} settings)", sound.len() - failed.len()), &failed))
}

/// What a built-in or saved profile holds.
pub fn profile_sound(store: &dyn Store, name: &str) -> R<Sound> {
    match profile::built_in(&name.to_lowercase()) {
        Some(s) => Ok(s),
        None => Ok(store
            .load_profile(name)?
            .ok_or_else(|| format!("there's no profile called '{name}' (`sonostune profiles` lists them)"))?),
    }
}

/// Save the speaker's current sound under a name.
pub fn save_profile(sp: &dyn Speaker, store: &dyn Store, name: &str) -> R<String> {
    profile::check_name(name)?;
    let st = sp.read()?;
    store.save_profile(name, &st.sound())?;
    Ok(format!("saved the current sound as '{name}'"))
}

/// Every profile: (name, saved by the user?). Built-ins first.
pub fn profiles(store: &dyn Store) -> Vec<(String, bool)> {
    let mut v: Vec<(String, bool)> = profile::BUILT_IN.iter().map(|n| (n.to_string(), false)).collect();
    v.extend(store.saved_profiles().into_iter().map(|n| (n, true)));
    v
}

/// Switch back to the TV input (it stays silent until the TV sends sound).
pub fn select_tv(sp: &dyn Speaker) -> R<String> {
    let st = sp.read()?;
    if !st.caps.tv {
        return Err("This speaker has no TV input, so there is nothing to switch back to. Pick a soundbar (an Arc, Beam or Ray, for example) with --room, or choose the source in the Sonos app.".into());
    }
    sp.set_media(&Media { uri: sp.player().tv_uri(), meta: String::new() })?;
    sp.play()?;
    Ok("source -> TV".into())
}

/// Call `on_change` whenever the TV audio format changes. Runs until stopped.
pub fn watch(sp: &dyn Speaker, every: Duration, mut on_change: impl FnMut(AudioFormat)) -> R<()> {
    let mut last = None;
    loop {
        if let Ok(f) = sp.input_format() {
            if last != Some(f) {
                last = Some(f);
                on_change(f);
            }
        }
        std::thread::sleep(every);
    }
}

fn write_all(sp: &dyn Speaker, sound: &Sound) -> Vec<String> {
    sound.iter().filter_map(|&(s, v)| sp.write(s, v).err().map(|e| format!("{}: {e}", s.name()))).collect()
}

fn report(done: String, failed: &[String]) -> String {
    if failed.is_empty() {
        done
    } else {
        format!("{done}, except {}", failed.join("; "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeSpeaker, MemStore};
    use crate::domain::{Capabilities, Speech};

    #[test]
    fn a_change_is_undoable_and_undo_puts_everything_back() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        change_text(&sp, &store, "sub", "9", true).unwrap();
        change_text(&sp, &store, "bass", "-3", false).unwrap(); // part of the same edit burst
        assert_eq!((sp.state().sub, sp.state().bass), (9, -3));
        undo(&sp, &store).unwrap();
        assert_eq!((sp.state().sub, sp.state().bass), (4, 1));
    }

    #[test]
    fn hardware_the_speaker_lacks_is_refused_in_plain_words() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.caps = Capabilities { sub: false, ..s.caps });
        let e = change_text(&sp, &store, "sub", "5", true).unwrap_err().to_string();
        assert!(e.contains("no sub"), "{e}");
        assert_eq!(sp.state().sub, 4, "nothing was written");
        assert!(change_text(&sp, &store, "subwoofer", "5", true).unwrap_err().to_string().contains("no setting"));
    }

    #[test]
    fn a_failed_read_keeps_the_previous_undo_step() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        change_text(&sp, &store, "sub", "9", true).unwrap();
        sp.fail_reads(true);
        change_text(&sp, &store, "sub", "7", true).unwrap();
        sp.fail_reads(false);
        undo(&sp, &store).unwrap();
        assert_eq!(sp.state().sub, 4, "undo goes back to the last sound we really read");
    }

    #[test]
    fn nothing_to_undo_says_so() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        assert!(undo(&sp, &store).unwrap_err().to_string().contains("change something first"));
    }

    #[test]
    fn profiles_skip_missing_hardware_and_are_undoable() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.caps = Capabilities { height: false, ..s.caps });
        let msg = apply_profile(&sp, &store, "party").unwrap();
        assert_eq!((sp.state().sub, sp.state().bass), (9, 3));
        assert!(!sp.writes().contains(&Setting::Height), "no height speakers, no height write");
        assert!(msg.contains("7 settings"), "{msg}");
        undo(&sp, &store).unwrap();
        assert_eq!(sp.state().sub, 4);
    }

    #[test]
    fn saved_profiles_round_trip_and_names_are_checked() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| {
            s.sub = -2;
            s.speech = Speech::Max;
        });
        save_profile(&sp, &store, "movie night").unwrap();
        sp.edit(|s| {
            s.sub = 0;
            s.speech = Speech::Off;
        });
        apply_profile(&sp, &store, "movie night").unwrap();
        assert_eq!((sp.state().sub, sp.state().speech), (-2, Speech::Max));
        assert!(profiles(&store).contains(&("movie night".to_string(), true)));
        assert!(save_profile(&sp, &store, "../escape").is_err());
        assert!(apply_profile(&sp, &store, "does-not-exist").unwrap_err().to_string().contains("no profile"));
    }

    #[test]
    fn tv_input_only_where_there_is_one() {
        let sp = FakeSpeaker::new();
        assert!(select_tv(&sp).is_ok());
        assert!(sp.media().unwrap().uri.starts_with("x-sonos-htastream:"));
        sp.edit(|s| s.caps = Capabilities { tv: false, ..s.caps });
        assert!(select_tv(&sp).unwrap_err().to_string().contains("choose the source in the Sonos app"));
    }
}
