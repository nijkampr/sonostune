//! Everyday control: change a setting, undo, profiles, the TV input.

use std::time::Duration;

use super::coded::{Code, Coded};
use super::ports::{Speaker, Store};
use crate::i18n::msg;
use crate::domain::{profile, AudioFormat, Media, Setting, Sound, Speech, Value};
use crate::R;

/// A new identity for an undo step: the time, this process and a count, so no two steps get the same one, also when two
/// copies of sonostune or the service save a step at the same moment. Letters, digits and dashes only.
pub fn new_step_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    format!("{now:x}-{:x}-{:x}", std::process::id(), COUNT.fetch_add(1, Ordering::SeqCst))
}

/// Keep the sound from before a change as this room's undo step, and give back the step's identity. With no sound (the read
/// failed) or no way to save it, the room has no step at all (and there is no identity): an older one would also undo an
/// earlier change, which is not what `undo` promises. A step full of values we never read would be worse.
pub(super) fn keep_undo(store: &dyn Store, room: &str, before: Option<&Sound>) -> Option<String> {
    // a room has a sound step or a group volume step, whichever change came last
    store.clear_group_undo(room);
    let id = before.and_then(|s| store.save_undo_marked(room, s).ok());
    if id.is_none() {
        store.clear_undo(room);
    }
    id
}

/// Change one setting. With `undoable`, the sound from before is kept first
/// so `undo` can put it back (for this room only). If that read fails, there is no undo step left.
pub fn change(sp: &dyn Speaker, store: &dyn Store, setting: Setting, value: Value, undoable: bool) -> R<String> {
    if undoable {
        let read = sp.read().ok();
        if let Some(why) = read.as_ref().and_then(|st| st.missing(setting)) {
            return Err(why.into());
        }
        keep_undo(store, &sp.player().uuid, read.map(|st| st.sound()).as_ref());
    } else if setting == Setting::Volume && sp.last_known_fixed() == Some(true) {
        // the same refusal without a read of everything: a slider or a key press must not write to a fixed volume either
        return Err(msg!("volume-fixed").into());
    }
    sp.write(setting, value)?;
    Ok(setting.describe(value))
}

/// Put a switch on or off: night sound, or speech enhancement (on is the level `speech on` means, any level counts as on).
/// For the widget's buttons, which say which way they go from what they showed: when the speaker is already that way
/// nothing is written and the answer says so. Not undoable, and refused in plain words when the room has no TV input.
pub fn switch(sp: &dyn Speaker, store: &dyn Store, setting: Setting, on: bool) -> R<String> {
    let st = sp.read()?;
    if let Some(why) = st.missing(setting) {
        return Err(why.into());
    }
    let (is_on, next) = match st.value(setting) {
        Some(Value::On(now)) => (now, Value::On(on)),
        Some(Value::Speech(s)) => (s != Speech::Off, Value::Speech(if on { Speech::High } else { Speech::Off })),
        _ => return Err(msg!("control-cant-toggle", name = setting.name()).into()),
    };
    if is_on == on {
        let name = setting.name();
        return Ok(if on { msg!("widget-already-on", name = name.as_str()) } else { msg!("widget-already-off", name = name.as_str()) });
    }
    change(sp, store, setting, next, false)
}

/// The same, from words a person typed: `sub 4`, `night on`.
pub fn change_text(sp: &dyn Speaker, store: &dyn Store, key: &str, raw: &str, undoable: bool) -> R<String> {
    let setting = Setting::from_key(key).ok_or_else(|| msg!("control-no-setting", key = key))?;
    let value = setting.parse(raw)?;
    change(sp, store, setting, value, undoable)
}

/// Put back the sound from before the last change.
pub fn undo(sp: &dyn Speaker, store: &dyn Store) -> R<String> {
    let Some(sound) = store.load_undo(&sp.player().uuid)? else {
        let Some(step) = store.load_group_undo(&sp.player().uuid)? else {
            return Err(Coded::boxed(Code::NothingToUndo, msg!("control-nothing-to-undo", room = sp.player().room.as_str())));
        };
        return super::volume::undo_group(sp, store, &step);
    };
    let sound = held_under_ceiling(sp, store, sound)?;
    let failed = write_all(sp, &sound);
    finish(msg!("control-undone"), msg!("control-undo-partly"), msg!("control-undo-then"), &failed)
}

/// A saved sound that is about to be written, with its volume held under the room's ceiling. A ceiling file that can't be
/// read is an error before anything is written (the same as everywhere else a saved volume is written).
fn held_under_ceiling(sp: &dyn Speaker, store: &dyn Store, mut sound: Sound) -> R<Sound> {
    let limit = super::ceiling::standing(store, &sp.player().uuid)?;
    super::ceiling::cap_sound(&mut sound, limit);
    Ok(sound)
}

/// Put back the sound from before the change that made the step `step`, and only that step: when the room's saved step is
/// another one (a rule, the service or another copy of sonostune saved a newer one after this change; `step` is None when
/// the change left no step), nothing on the speaker changes and the answer says the sound was changed again after this.
/// With no step at all it is the ordinary "nothing to undo".
///
/// How the check is kept apart from other undos: the window runs this on the one thread that sends its commands, and after
/// the volume changes on their way have settled (`once_settled`), so two undos or a profile of this window never overlap. A
/// step saved by another program at the same moment cannot be held off by a lock (there is none between programs); the step
/// is read once, and the identity is compared with the sound that is written, from that one read.
pub fn undo_step(sp: &dyn Speaker, store: &dyn Store, step: Option<&str>) -> R<String> {
    let room = &sp.player().uuid;
    match store.load_undo_step(room)? {
        Some((sound, now)) if step.is_some() && now.as_deref() == step => {
            let sound = held_under_ceiling(sp, store, sound)?;
            let failed = write_all(sp, &sound);
            finish(msg!("control-undone"), msg!("control-undo-partly"), msg!("control-undo-then"), &failed)
        }
        Some(_) => Err(msg!("control-undo-changed-again").into()),
        // a group volume step is a newer change of another kind
        None if store.load_group_undo(room)?.is_some() => Err(msg!("control-undo-changed-again").into()),
        None => undo(sp, store),
    }
}

/// Apply a built-in or saved profile. Undoable; settings for hardware the
/// speaker lacks are skipped. Says only the sentence: a screen that shows more than the sentence (an undo hint) uses
/// `apply_profile_step` and checks `applied`.
pub fn apply_profile(sp: &dyn Speaker, store: &dyn Store, name: &str) -> R<String> {
    apply_profile_step(sp, store, name).map(|done| done.said)
}

/// What applying a profile did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileDone {
    /// What to tell the person.
    pub said: String,
    /// The identity of the undo step it made. None when it made none: the speaker could not be read, or nothing was applied.
    pub step: Option<String>,
    /// Was the profile applied? False when it holds nothing that is used any more, or nothing this speaker has: nothing was written, so no screen may say the
    /// sound changed.
    pub applied: bool,
}

/// The same, and what it did as values.
pub fn apply_profile_step(sp: &dyn Speaker, store: &dyn Store, name: &str) -> R<ProfileDone> {
    let sound = profile_sound(store, name)?;
    if sound.is_empty() {
        // an old file with only a volume, the light or the lock: nothing to write and nothing to undo, so the undo step stays as it is
        return Ok(ProfileDone { said: msg!("control-profile-unused", name = name), step: None, applied: false });
    }
    let sound = held_under_ceiling(sp, store, sound)?;
    let room = &sp.player().uuid;
    let (sound, step): (Sound, Option<String>) = match sp.read() {
        Ok(st) => {
            let sound: Sound = sound.into_iter().filter(|(s, _)| st.supports(*s)).collect();
            if sound.is_empty() {
                // this speaker has none of the settings in it: nothing to write, so the undo step stays as it is
                return Ok(ProfileDone { said: msg!("control-profile-unsupported", name = name), step: None, applied: false });
            }
            // the step holds only what the profile can change: undo never brings back a volume the profile did not touch
            let step = keep_undo(store, room, Some(&only_settings_of(&st.sound(), &sound)));
            (sound, step)
        }
        Err(_) => {
            let step = keep_undo(store, room, None);
            // without a read we don't know what this speaker has: only what every speaker has is written
            (sound.into_iter().filter(|(s, _)| !s.is_extra()).collect(), step)
        }
    };
    let failed = write_all(sp, &sound);
    let said = finish(
        msg!("control-profile-applied", name = name, count = ((sound.len() - failed.len()) as i64)),
        msg!("control-profile-partly", name = name),
        msg!("control-profile-then"),
        &failed,
    )?;
    Ok(ProfileDone { said, step, applied: true })
}

/// The part of `sound` for the settings that `profile` has: what a profile can change, and so all its undo step holds.
pub(super) fn only_settings_of(sound: &Sound, profile: &Sound) -> Sound {
    sound.iter().filter(|(s, _)| profile.iter().any(|(p, _)| p == s)).copied().collect()
}

/// What an error says in the window and on the phone: the same as the command line's, except where the command line names commands or
/// files and the window has a button for it (an own version that can't be read).
pub fn window_text(e: &(dyn std::error::Error + 'static)) -> String {
    if let Some(d) = e.downcast_ref::<super::ports::OwnDamaged>() {
        return msg!("store-own-damaged-window", name = d.name.as_str(), button = msg!("window-builtin-original-back"));
    }
    if let Some(d) = e.downcast_ref::<super::ports::ScenesDamaged>() {
        return match d.trouble {
            super::ports::ScenesTrouble::Newer => msg!("window-scenes-newer"),
            super::ports::ScenesTrouble::Unreadable => msg!("window-scenes-damaged"),
        };
    }
    if let Some(w) = e.downcast_ref::<super::coded::Worded>() {
        return w.window.clone();
    }
    if let Some(s) = e.downcast_ref::<super::scene::Stopped>() {
        return s.window_text();
    }
    // a rule that can't switch: the reason is said the window's way too
    if let Some(c) = e.downcast_ref::<super::auto::CantSwitch>() {
        return c.said_with(&window_text(&*c.why));
    }
    e.to_string()
}

/// What a profile name means, in one place: for one of the four built-in names (in any capitals) the person's own version
/// when there is one, else the built-in sound; for any other name the saved profile. Everything that applies, holds, shares,
/// checks or lists a profile asks here. An own version that is damaged is an error that says what to do: it never quietly
/// becomes the built-in sound.
///
/// A profile is the sound settings, not the volume (nor the light or the lock): what a file saved by an older version holds
/// of those is left out here, so nothing that applies a profile can write them.
pub fn profile_sound(store: &dyn Store, name: &str) -> R<Sound> {
    let all = if let Some(key) = profile::built_in_key(name) {
        match store.load_profile(key)? {
            Some(own) => own,
            None => profile::built_in(key).ok_or_else(|| msg!("control-no-profile", name = name))?,
        }
    } else {
        store.load_profile(name)?.ok_or_else(|| msg!("control-no-profile", name = name))?
    };
    Ok(all.into_iter().filter(|(s, _)| crate::domain::share::is_shared(*s)).collect())
}

/// Does this name exist as a profile: one of the four, or a saved one? The sound is not read.
pub fn profile_exists(store: &dyn Store, name: &str) -> bool {
    profile::built_in_key(name).is_some() || store.load_profile(name).ok().flatten().is_some()
}

/// Save the speaker's current sound under a name. One of the four built-in names keeps it as the person's own version of that
/// profile (asking first is the caller's job: this replaces the one before it).
pub fn save_profile(sp: &dyn Speaker, store: &dyn Store, name: &str) -> R<String> {
    save_profile_for(sp, store, name, false)
}

/// The same for the window and the phone, which say how to get the original back with their own button, not with a command.
pub fn save_profile_in_window(sp: &dyn Speaker, store: &dyn Store, name: &str) -> R<String> {
    save_profile_for(sp, store, name, true)
}

fn save_profile_for(sp: &dyn Speaker, store: &dyn Store, name: &str, window: bool) -> R<String> {
    if profile::built_in_key(name).is_none() {
        profile::check_name(name)?;
        // a name Windows keeps for devices is fine for a profile that is already here, and refused for a new one
        if store.load_profile(name)?.is_none() {
            profile::check_new_name(name)?;
        }
    }
    let st = sp.read()?;
    // an own version that is there already (one that can't be read too) is replaced: the answer says so
    let was = if profile::built_in_key(name).is_some_and(|key| store.changed_built_ins().iter().any(|c| c == key)) { "replaced" } else { "first" };
    // a profile says "speech off", not the level somebody left in the speaker, and it holds no volume, light or lock
    store.save_profile(name, &st.sound().into_iter().filter(|(s, _)| crate::domain::share::is_shared(*s)).map(|(s, v)| (s, v.plain())).collect())?;
    Ok(match profile::built_in_key(name) {
        Some(key) if window => msg!("control-saved-built-in-window", was = was, name = key, button = msg!("window-builtin-original-back")),
        Some(key) => msg!("control-saved-built-in", was = was, name = key, command = format!("sonostune remove {key}")),
        None => msg!("control-saved", name = name),
    })
}

/// The built-in profiles that have the person's own version, by their one name.
pub fn changed_built_ins(store: &dyn Store) -> Vec<String> {
    store.changed_built_ins()
}

/// Remove a profile the person saved. Nothing on the speaker is touched, so no speaker is asked.
///
/// * One of the four built-in profiles has no saved profile to remove: removing it takes the person's own version away and the
///   original is back. One that was not changed says it is the original and nothing was removed (that is no error).
///   A name that is not a saved profile says so (`no_such_profile`).
/// * A profile an automatic rule uses stays (`profile_in_use`), and the message names the rules: a rule must never find
///   its profile gone and fail, or switch to something else. A clock rule is one of these rules. The rules file is read
///   first, and one that can't be read stops the removal: the rules can't be checked.
/// * What is already on the speaker, a profile held for a while, an undo step and the note a loop keeps hold the sound
///   itself, not the profile's name, so they go on working. A tag or a launch shortcut names the profile and is outside
///   this program: when it is used after this, it says the profile is gone (`tag-no-profile`) and changes nothing.
/// * Two programs at once: the file is taken away in one step, and one that is already gone is not a failure of the
///   other program (it reads as "no such profile").
pub fn remove_profile(store: &dyn Store, name: &str) -> R<String> {
    if let Some(key) = profile::built_in_key(name) {
        // the rules that name it keep working: the name is still there, with the original sound
        return Ok(if store.remove_profile(key)? { msg!("control-original-back", name = key) } else { msg!("control-already-original", name = key) });
    }
    can_remove_profile(store, name)?;
    match store.remove_profile(name)? {
        true => Ok(msg!("control-removed", name = name)),
        false => Err(Coded::boxed(Code::NoSuchProfile, msg!("control-remove-no-profile", name = name))),
    }
}

/// The checks of [remove_profile] without removing: the command line asks its question only when it is going to say yes.
pub fn can_remove_profile(store: &dyn Store, name: &str) -> R<()> {
    // one of the four: nothing to check, a rule that names it keeps working with the original sound
    if profile::built_in_key(name).is_some() {
        return Ok(());
    }
    let saved = store.saved_profiles();
    if !saved.iter().any(|n| n == name) {
        // the same letters in other case: on some computers that is the same file, so it is named instead of guessed
        return Err(match saved.iter().find(|n| n.eq_ignore_ascii_case(name)) {
            Some(like) => Coded::boxed(Code::NoSuchProfile, msg!("control-remove-other-case", name = name, saved = like.as_str())),
            None => Coded::boxed(Code::NoSuchProfile, msg!("control-remove-no-profile", name = name)),
        });
    }
    let rules: Vec<String> = store
        .load_auto()?
        .rules
        .iter()
        .enumerate()
        // a name that differs by case is the same file on some computers, so it counts as the same profile
        .filter(|(_, r)| r.profile().is_some_and(|p| p.eq_ignore_ascii_case(name)))
        .map(|(i, r)| msg!("control-remove-rule", number = ((i + 1) as i64), rule = r.says()))
        .collect();
    if !rules.is_empty() {
        return Err(Coded::boxed(Code::ProfileInUse, msg!("control-remove-in-use", name = name, count = (rules.len() as i64), rules = crate::i18n::list_and(&rules))));
    }
    Ok(())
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
        return Err(msg!("control-no-tv-input").into());
    }
    sp.set_media(&Media { uri: sp.player().tv_uri(), meta: String::new() })?;
    sp.play()?;
    Ok(msg!("control-source-tv"))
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
    sound.iter().filter_map(|&(s, v)| sp.write(s, v).err().map(|e| msg!("control-write-failed", name = s.name(), why = e.to_string()))).collect()
}

/// Everything went through, or an error that lists what didn't. A script must not read half a change as a success.
pub(crate) fn finish(done: String, partly: String, then: String, failed: &[String]) -> R<String> {
    if failed.is_empty() {
        Ok(done)
    } else {
        Err(Coded::boxed(Code::PartlyDone, msg!("control-partly", partly = partly, failed = failed.join("; "), then = then)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::coded::code_of;
    use crate::app::fakes::{FakeSpeaker, MemStore};
    use crate::domain::setting::MusicMode;
    use crate::domain::{Capabilities, Speech};

    #[test]
    fn switch_sets_night_sound_and_speech_enhancement_both_ways_and_keeps_no_undo_step() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        assert!(!sp.state().night);
        switch(&sp, &store, Setting::Night, true).unwrap();
        assert!(sp.state().night);
        switch(&sp, &store, Setting::Night, false).unwrap();
        assert!(!sp.state().night);
        assert_eq!(sp.state().speech, Speech::Off);
        switch(&sp, &store, Setting::Speech, true).unwrap();
        assert_eq!(sp.state().speech, Speech::High, "the level `speech on` means");
        sp.edit(|s| s.speech = Speech::Low);
        switch(&sp, &store, Setting::Speech, false).unwrap();
        assert_eq!(sp.state().speech, Speech::Off);
        assert_eq!(code_of(&*undo(&sp, &store).unwrap_err()), Code::NothingToUndo);
    }

    #[test]
    fn a_switch_that_is_already_that_way_is_left_alone_and_says_so() {
        // the widget drew "night sound: off" and the button says on, but someone switched it on first (and the other way round)
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| {
            s.night = true;
            s.speech = Speech::Low;
        });
        let said = switch(&sp, &store, Setting::Night, true).unwrap();
        assert!(said.contains("already on"), "{said}");
        // a speech level other than the one `on` writes still counts as on: it is not changed to High
        assert!(switch(&sp, &store, Setting::Speech, true).unwrap().contains("already on"));
        assert_eq!(sp.state().speech, Speech::Low);
        sp.edit(|s| {
            s.night = false;
            s.speech = Speech::Off;
        });
        assert!(switch(&sp, &store, Setting::Night, false).unwrap().contains("already off"));
        assert!(switch(&sp, &store, Setting::Speech, false).unwrap().contains("already off"));
        assert!(sp.writes().is_empty(), "nothing was written in any of the four");
    }

    #[test]
    fn switch_refuses_a_room_without_a_tv_input_and_a_setting_that_is_no_switch() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.caps = Capabilities { tv: false, ..s.caps });
        let e = switch(&sp, &store, Setting::Night, true).unwrap_err().to_string();
        assert!(!e.is_empty());
        assert!(!sp.state().night, "nothing was written");
        assert_eq!(sp.writes().iter().filter(|w| **w == Setting::Speech).count(), 0);
        assert!(switch(&sp, &store, Setting::Speech, true).is_err());
        sp.edit(|s| s.caps = Capabilities { tv: true, ..s.caps });
        let e = switch(&sp, &store, Setting::Bass, true).unwrap_err().to_string();
        assert!(e.contains("no on and off switch"), "{e}");
    }

    #[test]
    fn switch_says_so_when_the_speaker_cannot_be_read() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.fail_reads(true);
        assert!(switch(&sp, &store, Setting::Night, true).is_err());
        sp.fail_reads(false);
        assert!(!sp.state().night);
    }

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
    fn the_volume_bass_treble_sub_and_height_changed_one_after_the_other_are_one_undo_step() {
        // what a person does with the sliders on the phone: the first change keeps the step, the rest of the burst does not
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let before = sp.state().sound();
        change_text(&sp, &store, "volume", "41", true).unwrap();
        for (key, value) in [("bass", "3"), ("treble", "-2"), ("sub", "6"), ("height", "-4")] {
            change_text(&sp, &store, key, value, false).unwrap();
        }
        assert_ne!(sp.state().sound(), before, "the sliders moved the speaker");
        undo(&sp, &store).unwrap();
        assert_eq!(sp.state().sound(), before, "one Undo puts all of it back");
    }

    #[test]
    fn a_fixed_volume_is_refused_in_plain_words_and_nothing_is_written() {
        for undoable in [true, false] {
            let (sp, store) = (FakeSpeaker::new().with_fixed_volume(), MemStore::default());
            let e = change_text(&sp, &store, "volume", "30", undoable).unwrap_err().to_string();
            assert!(e.contains("volume of this room is fixed") && e.contains("Sonos app") && e.contains("try again"), "{e}");
            assert!(sp.writes().is_empty());
            // everything else still changes
            assert!(change_text(&sp, &store, "bass", "2", undoable).is_ok());
        }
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
    fn the_home_theatre_settings_change_and_undo_like_the_others() {
        let (sp, store) = (FakeSpeaker::new().amp(), MemStore::default());
        assert_eq!(change_text(&sp, &store, "surrounds", "off", true).unwrap(), "surround speakers -> off");
        change_text(&sp, &store, "musicmode", "full", false).unwrap();
        change_text(&sp, &store, "musicsurround", "-4", false).unwrap();
        change_text(&sp, &store, "delay", "3", false).unwrap();
        change_text(&sp, &store, "crossover", "100", false).unwrap();
        let st = sp.state();
        assert_eq!((st.surrounds_on, st.music_mode, st.music_surround, st.audio_delay, st.crossover), (Some(false), Some(MusicMode::Full), Some(-4), Some(3), Some(100)));
        undo(&sp, &store).unwrap();
        let st = sp.state();
        assert_eq!((st.surrounds_on, st.music_mode, st.music_surround, st.audio_delay, st.crossover), (Some(true), Some(MusicMode::Ambient), Some(0), Some(0), Some(80)));
    }

    #[test]
    fn numbers_outside_the_range_are_pulled_in_before_they_reach_the_speaker() {
        let (sp, store) = (FakeSpeaker::new().amp(), MemStore::default());
        change_text(&sp, &store, "delay", "9", true).unwrap();
        change_text(&sp, &store, "crossover", "10", true).unwrap();
        change_text(&sp, &store, "musicsurround", "-40", true).unwrap();
        let st = sp.state();
        assert_eq!((st.audio_delay, st.crossover, st.music_surround), (Some(5), Some(50), Some(-15)));
        assert!(change_text(&sp, &store, "musicmode", "loud", true).is_err());
        assert_eq!(sp.state().music_mode, Some(MusicMode::Ambient));
    }

    #[test]
    fn surround_settings_are_refused_where_there_are_no_surrounds_and_nothing_is_written() {
        let (sp, store) = (FakeSpeaker::new().without_surrounds_or_sub(), MemStore::default());
        for (key, raw) in [("surrounds", "off"), ("musicmode", "full"), ("musicsurround", "3")] {
            let e = change_text(&sp, &store, key, raw, true).unwrap_err().to_string();
            assert!(e.contains("no surround speakers"), "{key}: {e}");
        }
        assert!(sp.writes().is_empty(), "nothing was written");
        // the TV level has always been refused the same way
        assert!(change_text(&sp, &store, "surround", "3", true).unwrap_err().to_string().contains("no surround speakers"));
    }

    #[test]
    fn the_crossover_is_refused_on_anything_but_an_amp() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let e = change_text(&sp, &store, "crossover", "80", true).unwrap_err().to_string();
        assert!(e.contains("Sonos Amp"), "{e}");
        assert!(sp.writes().is_empty());
        assert_eq!(sp.state().crossover, None);
    }

    fn keep_ceiling(store: &MemStore, sp: &FakeSpeaker, level: i64) {
        let p = sp.player();
        store.save_ceilings(&crate::domain::ceiling::with(&[], &p.uuid, &p.room, Some(level))).unwrap();
    }

    /// What an older version saved: the volume, the light and the lock sit in the profile next to the sound.
    fn old_profile(store: &MemStore, name: &str) {
        store.save_profile(name, &vec![(Setting::Volume, Value::Level(60)), (Setting::Light, Value::On(true)), (Setting::Lock, Value::On(true)), (Setting::Sub, Value::Level(3))]).unwrap();
    }

    #[test]
    fn a_profile_from_an_older_version_never_writes_the_volume_light_or_lock_whatever_the_ceiling() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        keep_ceiling(&store, &sp, 25);
        old_profile(&store, "bed");
        let before = sp.state();
        let ProfileDone { said, .. } = apply_profile_step(&sp, &store, "bed").unwrap();
        assert_eq!(sp.writes(), [Setting::Sub], "only the sound is written");
        let now = sp.state();
        assert_eq!((now.volume, now.light, now.lock, now.sub), (before.volume, before.light, before.lock, 3));
        assert!(said.contains('1'), "the count is what was written: {said}");
        // the file on disk is not rewritten
        assert_eq!(store.load_profile("bed").unwrap().unwrap().len(), 4);
    }

    #[test]
    fn saving_a_profile_keeps_the_sound_and_no_volume_light_or_lock() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| (s.volume, s.sub, s.light, s.lock) = (47, 2, Some(true), Some(true)));
        save_profile(&sp, &store, "evening").unwrap();
        let saved = store.load_profile("evening").unwrap().unwrap();
        assert!(saved.iter().any(|(s, v)| *s == Setting::Sub && *v == Value::Level(2)), "{saved:?}");
        assert!(saved.iter().all(|(s, _)| !matches!(s, Setting::Volume | Setting::Light | Setting::Lock)), "{saved:?}");
        // the same for one of the four built-in names, and from the window
        save_profile_in_window(&sp, &store, "Music").unwrap();
        assert!(store.load_profile("music").unwrap().unwrap().iter().all(|(s, _)| !matches!(s, Setting::Volume | Setting::Light | Setting::Lock)));
    }

    #[test]
    fn a_profile_you_apply_again_after_saving_leaves_the_volume_where_it_is() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.volume = 20);
        save_profile(&sp, &store, "mine").unwrap();
        sp.edit(|s| s.volume = 55);
        apply_profile(&sp, &store, "mine").unwrap();
        assert_eq!(sp.state().volume, 55);
        assert!(!sp.writes().contains(&Setting::Volume));
    }

    #[test]
    fn a_profile_that_holds_only_a_volume_says_nothing_in_it_is_used_and_leaves_the_undo_step_alone() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.sub = 1);
        // an earlier change left an undo step
        change(&sp, &store, Setting::Sub, Value::Level(4), true).unwrap();
        let kept = store.load_undo(&sp.player().uuid).unwrap();
        assert!(kept.is_some());
        store.save_profile("loud", &vec![(Setting::Volume, Value::Level(80)), (Setting::Light, Value::On(false)), (Setting::Lock, Value::On(true))]).unwrap();
        let before = sp.state();
        let writes = sp.writes().len();
        let ProfileDone { said, step, applied } = apply_profile_step(&sp, &store, "loud").unwrap();
        assert!(!applied, "no screen may say the sound changed");
        assert!(said.contains("'loud'") && said.contains("Nothing was changed") && !said.contains("0 settings"), "{said}");
        assert_eq!(step, None);
        assert_eq!(sp.writes().len(), writes, "nothing is written");
        assert_eq!(sp.state().volume, before.volume);
        assert_eq!(store.load_undo(&sp.player().uuid).unwrap(), kept, "the undo step is the one from before");
        assert_eq!(store.load_profile("loud").unwrap().unwrap().len(), 3, "the file is not rewritten");
        // a profile with anything that is used still works as before
        old_profile(&store, "bed");
        assert!(apply_profile_step(&sp, &store, "bed").unwrap().applied);
    }

    #[test]
    fn a_profile_with_nothing_this_speaker_takes_says_so_and_leaves_the_undo_step_alone() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.caps.sub = false);
        let step = vec![(Setting::Sub, Value::Level(9))];
        store.save_undo(&sp.player().uuid, &step).unwrap();
        store.save_profile("bass", &vec![(Setting::Sub, Value::Level(2))]).unwrap();
        let ProfileDone { said, step: made, applied } = apply_profile_step(&sp, &store, "bass").unwrap();
        assert!(!applied);
        assert!(said.contains("'bass'") && said.contains("none of the settings") && !said.contains("0 settings"), "{said}");
        assert_eq!(made, None);
        assert!(sp.writes().is_empty());
        assert_eq!(store.load_undo(&sp.player().uuid).unwrap(), Some(step), "the undo step is the one from before");
    }

    #[test]
    fn undo_after_a_profile_holds_only_what_the_profile_changes() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| (s.volume, s.sub) = (33, 1));
        old_profile(&store, "bed");
        let ProfileDone { step, .. } = apply_profile_step(&sp, &store, "bed").unwrap();
        let kept = store.load_undo(&sp.player().uuid).unwrap().unwrap();
        assert!(kept.iter().all(|(s, _)| *s == Setting::Sub), "{kept:?}");
        // the volume is turned by hand afterwards without a step: undo must not bring the old one back
        sp.edit(|s| s.volume = 50);
        undo_step(&sp, &store, step.as_deref()).unwrap();
        assert_eq!((sp.state().volume, sp.state().sub), (50, 1));
        // the undo of a volume change itself keeps working
        let sp = FakeSpeaker::new();
        sp.edit(|s| s.volume = 33);
        change(&sp, &store, Setting::Volume, Value::Level(40), true).unwrap();
        undo(&sp, &store).unwrap();
        assert_eq!(sp.state().volume, 33);
    }

    #[test]
    fn a_profile_changes_nothing_when_the_ceilings_cannot_be_read() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        store.save_profile("bed", &vec![(Setting::Bass, Value::Level(3).plain())]).unwrap();
        let before = sp.state().bass;
        store.fail_ceiling_loads.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(apply_profile_step(&sp, &store, "bed").is_err());
        assert_eq!(sp.state().bass, before);
        assert!(sp.writes().is_empty());
    }

    #[test]
    fn an_undo_is_held_under_the_rooms_ceiling() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.volume = 20);
        keep_ceiling(&store, &sp, 25);
        store.save_undo(&sp.player().uuid, &vec![(Setting::Volume, Value::Level(60))]).unwrap();
        undo(&sp, &store).unwrap();
        assert_eq!(sp.state().volume, 25);
    }

    #[test]
    fn a_saved_profile_carries_the_extras_and_skips_them_on_a_speaker_without() {
        let (sp, store) = (FakeSpeaker::new().amp(), MemStore::default());
        change_text(&sp, &store, "musicsurround", "5", false).unwrap();
        change_text(&sp, &store, "crossover", "60", false).unwrap();
        change_text(&sp, &store, "surrounds", "off", false).unwrap();
        save_profile(&sp, &store, "all in").unwrap();
        // the same profile on a bar with no surrounds and no Amp: the rest still applies, the extras are skipped
        let bar = FakeSpeaker::new().without_surrounds_or_sub();
        let said = apply_profile(&bar, &store, "all in").unwrap();
        assert!(said.contains("applied"), "{said}");
        assert!(!bar.writes().iter().any(|s| matches!(s, Setting::SurroundsOn | Setting::MusicSurround | Setting::Crossover | Setting::MusicMode)), "{:?}", bar.writes());
        assert!(bar.writes().contains(&Setting::AudioDelay), "a bar has the delay");
        // and back on the first one it all comes back
        change_text(&sp, &store, "musicsurround", "-1", false).unwrap();
        change_text(&sp, &store, "crossover", "100", false).unwrap();
        change_text(&sp, &store, "surrounds", "on", false).unwrap();
        apply_profile(&sp, &store, "all in").unwrap();
        let st = sp.state();
        assert_eq!((st.surrounds_on, st.music_surround, st.crossover), (Some(false), Some(5), Some(60)));
    }

    #[test]
    fn a_profile_applied_without_a_read_leaves_the_extras_alone() {
        let store = MemStore::default();
        let amp = FakeSpeaker::new().amp();
        change_text(&amp, &store, "musicsurround", "5", false).unwrap();
        change_text(&amp, &store, "crossover", "60", false).unwrap();
        change_text(&amp, &store, "bass", "3", false).unwrap();
        save_profile(&amp, &store, "all in").unwrap();
        let bar = FakeSpeaker::new().without_surrounds_or_sub();
        bar.edit(|s| s.bass = 0);
        bar.fail_reads(true);
        apply_profile(&bar, &store, "all in").unwrap();
        bar.fail_reads(false);
        assert_eq!(bar.state().bass, 3, "what every speaker has is still written");
        assert!(!bar.writes().iter().any(|s| s.is_extra()), "{:?}", bar.writes());
    }

    #[test]
    fn a_failed_read_leaves_no_undo_step_rather_than_an_old_one() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        change_text(&sp, &store, "sub", "9", true).unwrap();
        sp.fail_reads(true);
        change_text(&sp, &store, "sub", "7", true).unwrap();
        sp.fail_reads(false);
        let e = undo(&sp, &store).unwrap_err();
        assert_eq!(code_of(&*e), Code::NothingToUndo, "{e}");
        assert_eq!(sp.state().sub, 7, "an old step would have undone two changes at once; nothing was written");
        // the same for a profile
        change_text(&sp, &store, "sub", "2", true).unwrap();
        sp.fail_reads(true);
        apply_profile(&sp, &store, "party").unwrap();
        sp.fail_reads(false);
        assert_eq!(code_of(&*undo(&sp, &store).unwrap_err()), Code::NothingToUndo);
    }

    #[test]
    fn nothing_to_undo_says_so_and_what_to_do() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let e = undo(&sp, &store).unwrap_err();
        assert_eq!(code_of(&*e), Code::NothingToUndo);
        assert!(e.to_string().contains("nothing to undo yet for Fake Room") && e.to_string().contains("change something first"), "{e}");
    }

    #[test]
    fn undo_is_kept_per_room_and_never_applied_to_another_room() {
        use crate::domain::Player;
        let store = MemStore::default();
        let kitchen = FakeSpeaker::with_player(Player { address: "192.0.2.11".into(), uuid: "RINCON_K".into(), room: "Kitchen".into() });
        let living = FakeSpeaker::with_player(Player { address: "192.0.2.12".into(), uuid: "RINCON_L".into(), room: "Living Room".into() });
        change_text(&kitchen, &store, "sub", "9", true).unwrap();
        assert_eq!(code_of(&*undo(&living, &store).unwrap_err()), Code::NothingToUndo, "the living room has no step of its own");
        assert_eq!(living.state().sub, 4, "and nothing from the kitchen was written to it");
        change_text(&living, &store, "bass", "-3", true).unwrap();
        undo(&kitchen, &store).unwrap();
        assert_eq!((kitchen.state().sub, living.state().bass), (4, -3), "each undo touches only its own room");
        undo(&living, &store).unwrap();
        assert_eq!(living.state().bass, 1);
    }

    /// What a tap on a profile leaves: the speaker as the profile made it, and the identity of the step.
    fn profile_made_step(sp: &FakeSpeaker, store: &MemStore) -> (Sound, String) {
        let before = sp.state().sound();
        let ProfileDone { step, .. } = apply_profile_step(sp, store, "party").unwrap();
        (before, step.expect("a profile that was applied has a step"))
    }

    #[test]
    fn undo_of_a_step_puts_back_what_that_profile_changed_when_it_is_still_the_newest_step() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let (before, step) = profile_made_step(&sp, &store);
        assert_ne!(sp.state().sound(), before);
        undo_step(&sp, &store, Some(&step)).unwrap();
        assert_eq!(sp.state().sound(), before);
        // the same step again is still the step (an undo does not make a new one), like the ordinary undo
        assert_eq!(store.undo_id(&sp.player().uuid), Some(step));
    }

    #[test]
    fn a_step_a_rule_saved_after_the_profile_is_not_undone_by_the_profiles_undo() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let (_, step) = profile_made_step(&sp, &store);
        // a rule switches the sound: it saves the sound it found as the undo step (app/auto.rs does just that) and writes its own
        let found = sp.state().sound();
        store.save_undo(&sp.player().uuid, &found).unwrap();
        sp.write(Setting::Bass, Value::Level(-7)).unwrap();
        let (writes, now) = (sp.writes().len(), sp.state().sound());
        let said = undo_step(&sp, &store, Some(&step)).unwrap_err().to_string();
        assert_eq!(said, msg!("control-undo-changed-again"));
        assert_eq!((sp.writes().len(), sp.state().sound()), (writes, now), "nothing on the speaker changed");
        // the ordinary undo (Undo on Sound) is as it always was: it goes back to the rule's step
        undo(&sp, &store).unwrap();
        assert_eq!(sp.state().sound(), found);
    }

    #[test]
    fn a_step_another_copy_of_the_program_saved_is_the_same_case() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let (_, step) = profile_made_step(&sp, &store);
        // another window, the command line or the service changes a setting with an undo step of its own
        change_text(&sp, &store, "sub", "9", true).unwrap();
        let writes = sp.writes().len();
        assert_eq!(undo_step(&sp, &store, Some(&step)).unwrap_err().to_string(), msg!("control-undo-changed-again"));
        assert_eq!((sp.writes().len(), sp.state().sub), (writes, 9));
    }

    #[test]
    fn a_step_without_an_identity_is_never_the_profiles_step_and_the_ordinary_undo_still_takes_it() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let (_, step) = profile_made_step(&sp, &store);
        // an undo file from an older version: a step, and no identity
        store.forget_undo_id(&sp.player().uuid);
        assert_eq!(store.undo_id(&sp.player().uuid), None);
        assert_eq!(undo_step(&sp, &store, Some(&step)).unwrap_err().to_string(), msg!("control-undo-changed-again"));
        assert_eq!(undo_step(&sp, &store, None).unwrap_err().to_string(), msg!("control-undo-changed-again"), "a change that left no step is not that step either");
        undo(&sp, &store).unwrap();
    }

    #[test]
    fn no_step_at_all_is_the_ordinary_nothing_to_undo_and_a_group_step_is_a_newer_change() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        assert_eq!(code_of(&*undo_step(&sp, &store, Some("x")).unwrap_err()), Code::NothingToUndo);
        let (_, step) = profile_made_step(&sp, &store);
        store.clear_undo(&sp.player().uuid);
        store.save_group_undo(&sp.player().uuid, &crate::app::ports::GroupStep { lead: "RINCON_X".into(), volumes: vec![("RINCON_X".into(), 10)] }).unwrap();
        assert_eq!(undo_step(&sp, &store, Some(&step)).unwrap_err().to_string(), msg!("control-undo-changed-again"));
    }

    #[test]
    fn every_step_saved_has_an_identity_of_its_own() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let room = sp.player().uuid.clone();
        let sound = sp.state().sound();
        let ids: Vec<String> = (0..50).map(|_| store.save_undo_marked(&room, &sound).unwrap()).collect();
        let mut sorted = ids.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), 50);
        assert!(ids.iter().all(|i| i.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')), "{ids:?}");
        // a profile with no read of the speaker leaves no step, and so no identity
        sp.fail_reads(true);
        let ProfileDone { step, .. } = apply_profile_step(&sp, &store, "party").unwrap();
        assert_eq!(step, None);
        assert_eq!(store.undo_id(&room), None);
    }

    #[test]
    fn an_undo_step_that_cannot_be_read_is_an_error_not_nothing_to_undo() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        change_text(&sp, &store, "sub", "9", true).unwrap();
        store.fail_undo_loads.store(true, std::sync::atomic::Ordering::SeqCst);
        let e = undo(&sp, &store).unwrap_err().to_string();
        assert!(e.contains("can't read the undo step") && !e.contains("nothing to undo"), "{e}");
        assert_eq!(sp.state().sub, 9);
    }

    #[test]
    fn a_profile_that_only_partly_applied_is_an_error_that_names_what_failed() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.fail_writes_of(Setting::Bass);
        let e = apply_profile(&sp, &store, "party").unwrap_err();
        assert_eq!(code_of(&*e), Code::PartlyDone);
        let said = e.to_string();
        assert!(said.starts_with("Profile 'party' was only partly applied: bass") && said.contains("sonostune undo"), "{said}");
        assert_eq!(sp.state().sub, 9, "the rest of the profile was still applied");
        sp.clear_write_failures();
        undo(&sp, &store).unwrap();
        assert_eq!(sp.state().sub, 4, "and it can be undone");
    }

    #[test]
    fn an_undo_that_only_partly_worked_says_so_too() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        change_text(&sp, &store, "bass", "-3", true).unwrap();
        sp.fail_writes_of(Setting::Bass);
        let e = undo(&sp, &store).unwrap_err();
        assert_eq!(code_of(&*e), Code::PartlyDone);
        assert!(e.to_string().starts_with("Undo only partly worked: bass"), "{e}");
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
    fn the_windows_undo_step_is_held_under_the_ceiling_and_refuses_when_the_ceilings_cannot_be_read() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.volume = 20);
        let room = sp.player().uuid.clone();
        let step = store.save_undo_marked(&room, &vec![(Setting::Volume, Value::Level(60))]).unwrap();
        // the ceilings can't be read: nothing is written and the step is still there
        store.fail_ceiling_loads.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(undo_step(&sp, &store, Some(&step)).is_err());
        assert!(sp.writes().is_empty() && sp.state().volume == 20);
        assert!(store.load_undo_step(&room).unwrap().is_some());
        store.fail_ceiling_loads.store(false, std::sync::atomic::Ordering::SeqCst);
        // a ceiling set since caps what is put back
        keep_ceiling(&store, &sp, 25);
        undo_step(&sp, &store, Some(&step)).unwrap();
        assert_eq!(sp.state().volume, 25);
    }

    #[test]
    fn a_profile_already_named_like_a_windows_device_keeps_working_where_it_can_exist() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        // a new one is refused on every system
        for name in ["aux", "nul", "COM1"] {
            let e = save_profile(&sp, &store, name).unwrap_err().to_string();
            assert!(e.contains("Windows keeps"), "{e}");
        }
        assert!(store.saved_profiles().is_empty());
        // one that is already there (made before this check) is loaded, saved over and removed
        store.save_profile("aux", &vec![(Setting::Bass, Value::Level(3))]).unwrap();
        if cfg!(windows) {
            return;
        }
        apply_profile(&sp, &store, "aux").unwrap();
        assert_eq!(sp.state().bass, 3);
        save_profile(&sp, &store, "aux").unwrap();
        assert!(remove_profile(&store, "aux").unwrap().contains("aux"));
        assert!(store.saved_profiles().is_empty());
        assert!(save_profile(&sp, &store, "../aux").is_err(), "the path checks stay");
    }

    #[test]
    fn a_saved_profile_can_be_removed_and_the_speaker_is_not_touched() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        save_profile(&sp, &store, "movie night").unwrap();
        save_profile(&sp, &store, "quiet").unwrap();
        let before = (sp.state().sound(), sp.writes().len());
        let said = remove_profile(&store, "movie night").unwrap();
        assert!(said.contains("movie night") && said.contains("Nothing on the speaker changed") && !said.contains("shortcut"), "{said}");
        assert_eq!(store.saved_profiles(), ["quiet"], "only that one is gone");
        assert!(!profiles(&store).contains(&("movie night".to_string(), true)));
        assert!(apply_profile(&sp, &store, "movie night").unwrap_err().to_string().contains("no profile"));
        assert_eq!((sp.state().sound(), sp.writes().len()), before, "no speaker was read or written for the removal");
    }

    #[test]
    fn the_built_in_profiles_and_names_that_are_not_saved_are_refused_with_their_own_code() {
        use crate::app::coded::code_of;
        let store = MemStore::default();
        store.save_profile("mine", &vec![]).unwrap();
        // the four are never removed: with no own version it is said that nothing was removed (and that is no error)
        for name in ["film", "Music", "LATE", "party"] {
            let said = remove_profile(&store, name).unwrap();
            assert!(said.contains("original"), "{said}");
        }
        for name in ["nothing", "../mine", "", "mine "] {
            let e = remove_profile(&store, name).unwrap_err();
            assert_eq!(code_of(&*e), Code::NoSuchProfile, "{name:?}");
            assert!(e.to_string().contains("no saved profile") && e.to_string().contains("sonostune profiles"), "{e}");
        }
        assert_eq!(store.saved_profiles(), ["mine"], "nothing was removed");
    }

    #[test]
    fn a_name_in_other_case_says_which_saved_name_it_looks_like_and_removes_nothing() {
        use crate::app::coded::code_of;
        let store = MemStore::default();
        store.save_profile("Mixed", &vec![]).unwrap();
        store.save_profile("other", &vec![]).unwrap();
        for typed in ["mixed", "MIXED", "mIxEd"] {
            let e = remove_profile(&store, typed).unwrap_err();
            assert_eq!(code_of(&*e), Code::NoSuchProfile);
            let said = e.to_string();
            assert!(said.contains(&format!("'{typed}'")) && said.contains("called 'Mixed'") && said.contains("exactly"), "{said}");
        }
        assert_eq!(store.saved_profiles(), ["Mixed", "other"], "nothing was removed");
        // the exact spelling works, and a name with no look-alike keeps the plain message
        assert!(remove_profile(&store, "nothing").unwrap_err().to_string().contains("no saved profile"));
        remove_profile(&store, "Mixed").unwrap();
        assert_eq!(store.saved_profiles(), ["other"]);
    }

    #[test]
    fn a_profile_that_a_rule_uses_stays_and_the_message_names_the_rules() {
        use crate::app::coded::code_of;
        let store = MemStore::default();
        store.save_profile("evening", &vec![(Setting::Bass, Value::Level(1))]).unwrap();
        store.save_profile("other", &vec![(Setting::Bass, Value::Level(2))]).unwrap();
        crate::app::auto::add(&store, &["tv", "film"]).unwrap();
        crate::app::auto::add(&store, &["any", "22:00-23:30", "evening"]).unwrap();
        crate::app::auto::add(&store, &["music", "other"]).unwrap();
        let e = remove_profile(&store, "evening").unwrap_err();
        assert_eq!(code_of(&*e), Code::ProfileInUse);
        let said = e.to_string();
        assert!(said.contains("'evening' is used by rule 2 (") && said.contains("so it was not removed") && said.contains("that rule first"), "{said}");
        assert!(!said.contains("rule 1") && !said.contains("rule 3"), "only the rules that use it: {said}");
        assert_eq!(store.saved_profiles(), ["evening", "other"], "nothing was removed");
        // two rules: both are named, and it is said in the plural
        crate::app::auto::add(&store, &["stereo", "evening"]).unwrap();
        let said = remove_profile(&store, "evening").unwrap_err().to_string();
        assert!(said.contains("rule 2 (") && said.contains("rule 4 (") && said.contains("those rules"), "{said}");
        // a rule with the name in other letters is the same profile on a computer that does not tell them apart
        let mut file = store.load_auto().unwrap();
        file.rules.clear();
        store.save_auto(&file).unwrap();
        crate::app::auto::add(&store, &["tv", "Evening"]).unwrap_err();
        let rule = crate::domain::auto::Rule::parse_line("tv EVENING").unwrap();
        file.rules.push(rule);
        store.save_auto(&file).unwrap();
        assert_eq!(code_of(&*remove_profile(&store, "evening").unwrap_err()), Code::ProfileInUse);
        // taking the rule away is what lets it go
        file.rules.clear();
        store.save_auto(&file).unwrap();
        remove_profile(&store, "evening").unwrap();
        assert_eq!(store.saved_profiles(), ["other"]);
    }

    #[test]
    fn a_rules_file_that_cannot_be_read_stops_the_removal() {
        let store = MemStore::default();
        store.save_profile("evening", &vec![]).unwrap();
        // the rules can't be checked, so nothing may go
        store.fail_auto_loads.store(true, std::sync::atomic::Ordering::SeqCst);
        let e = remove_profile(&store, "evening").unwrap_err();
        assert!(e.to_string().contains("auto.txt"), "{e}");
        assert_eq!(store.saved_profiles(), ["evening"]);
    }

    #[test]
    fn a_failed_removal_is_an_error_and_a_profile_already_gone_is_told_apart() {
        use crate::app::coded::code_of;
        use std::sync::atomic::Ordering;
        let store = MemStore::default();
        store.save_profile("evening", &vec![]).unwrap();
        store.fail_profile_removes.store(true, Ordering::SeqCst);
        let e = remove_profile(&store, "evening").unwrap_err();
        assert!(e.to_string().contains("can't remove the profile 'evening'") && code_of(&*e) == Code::Failed, "{e}");
        assert_eq!(store.saved_profiles(), ["evening"], "still there");
        store.fail_profile_removes.store(false, Ordering::SeqCst);
        // the port says "it was already gone" without an error, so the use case can name it
        assert!(store.remove_profile("evening").unwrap());
        assert!(!store.remove_profile("evening").unwrap());
        assert_eq!(code_of(&*remove_profile(&store, "evening").unwrap_err()), Code::NoSuchProfile);
    }

    #[test]
    fn undo_puts_the_speech_level_back_when_speech_is_off_and_never_switches_it_on() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.speech = Speech::OffAt(4));
        apply_profile(&sp, &store, "late").unwrap();
        assert_eq!(sp.state().speech, Speech::High, "late turns speech on at level 3");
        undo(&sp, &store).unwrap();
        assert_eq!(sp.state().speech.kept_level(), Some(4), "off, and the level from before");
        assert_eq!(sp.state().speech, Speech::Off);
        let written: Vec<String> = sp.values_written(Setting::Speech).iter().map(|v| v.kept_text()).collect();
        assert_eq!(written, ["high", "off:4"], "one write puts it back, with the level");
    }

    #[test]
    fn what_a_person_reads_never_has_the_level_kept_while_speech_is_off() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.speech = Speech::OffAt(4));
        let mut said = vec![switch(&sp, &store, Setting::Speech, false).unwrap()];
        said.push(Setting::Speech.describe(Value::Speech(Speech::OffAt(4))));
        said.push(Setting::Speech.shown(Value::Speech(Speech::OffAt(4))));
        said.push(Setting::Speech.set_to(Value::Speech(Speech::OffAt(4))));
        said.push(profile_sound(&store, "film").unwrap().iter().map(|(_, v)| v.text()).collect());
        assert!(said.iter().all(|s| !s.contains("off:")), "{said:?}");
        assert!(said[0].contains("already off"), "{said:?}");
    }

    #[test]
    fn an_undo_whose_level_write_fails_halfway_can_be_run_again() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.speech = Speech::OffAt(4));
        apply_profile(&sp, &store, "late").unwrap();
        sp.fail_level_write(true);
        assert!(undo(&sp, &store).unwrap_err().to_string().contains("speech enhancement"));
        assert_eq!(sp.state().speech.kept_level(), Some(3), "off, but the level is still the rule's");
        sp.fail_level_write(false);
        undo(&sp, &store).unwrap();
        assert_eq!(sp.state().speech.kept_level(), Some(4), "the step is still there for a second try");
    }

    #[test]
    fn the_command_line_refuses_a_kept_level_and_says_the_usual_thing() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let e = change_text(&sp, &store, "speech", "off:4", false).unwrap_err().to_string();
        assert!(e.contains("off | low"), "{e}");
        assert!(sp.values_written(Setting::Speech).is_empty());
    }

    #[test]
    fn an_undo_step_from_before_the_level_was_kept_still_works() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.speech = Speech::OffAt(4));
        apply_profile(&sp, &store, "late").unwrap();
        // the step an older version wrote: plain off
        store.save_undo(&sp.player().uuid, &vec![(Setting::Speech, Value::Speech(Speech::Off))]).unwrap();
        undo(&sp, &store).unwrap();
        assert_eq!(sp.state().speech, Speech::Off, "off, and the speaker keeps the level it has");
        assert_eq!(sp.state().speech.kept_level(), Some(3));
    }

    #[test]
    fn a_saved_profile_says_speech_off_without_a_level_and_switching_off_keeps_the_level() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.speech = Speech::OffAt(4));
        save_profile(&sp, &store, "quiet").unwrap();
        let saved = store.load_profile("quiet").unwrap().unwrap();
        let speech = saved.iter().find(|(s, _)| *s == Setting::Speech).unwrap().1;
        assert_eq!(speech.text(), "off", "somebody else's level is not part of a profile");
        sp.edit(|s| s.speech = Speech::Max);
        switch(&sp, &store, Setting::Speech, false).unwrap();
        assert_eq!(sp.state().speech.kept_level(), Some(4), "the level stays when the switch goes off");
        assert!(apply_profile(&sp, &store, "quiet").is_ok());
        assert_eq!(sp.state().speech.kept_level(), Some(4), "applying a profile that says off leaves the level alone");
    }

    #[test]
    fn a_profile_saved_to_a_file_never_holds_the_level_kept_for_speech() {
        let dir = std::env::temp_dir().join(format!("sonostune-profile-speech-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (sp, store) = (FakeSpeaker::new(), crate::adapters::store::FileStore::at(dir.clone()));
        sp.edit(|s| s.speech = Speech::OffAt(4));
        save_profile(&sp, &store, "quiet").unwrap();
        let text = std::fs::read_to_string(dir.join("profiles").join("quiet.kv")).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(text.lines().any(|l| l == "speech=off"), "{text}");
        assert!(!text.contains("off:"), "somebody else's level is not part of a profile: {text}");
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
