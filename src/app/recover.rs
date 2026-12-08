//! Putting the speaker back after a run that was killed. Anything that changes a speaker to do its
//! job (a measurement, automatic profiles) keeps a note of what the speaker had and what it set it to,
//! and takes the note away when everything is back. A note still there at the next start means the
//! run died. We then put back only what still looks like ours: a setting that has another value than
//! the one we set was changed since, and is left alone and reported.

use super::ports::{LockOutcome, Speaker, Store};
use super::retry::retry;
use crate::domain::note::{plan_sound, Job};
use crate::domain::now::clean_text;
use crate::domain::{Setting, Sound, Value};

/// The outcome of looking for a note.
#[derive(Debug, PartialEq, Eq)]
pub enum Recovery {
    /// There was no note.
    Nothing,
    /// The note is gone. The text says what was put back and what was left alone; none when the speaker was fine already.
    Done(Option<String>),
    /// The note is still there, because the speaker couldn't be reached or something couldn't be put back.
    /// Nothing new may change this room until it is sorted out.
    Pending(String),
}

/// Said when a note can't be kept.
pub fn no_note(why: &str) -> String {
    format!("Couldn't keep a note of what the speaker had ({why}), so if sonostune is closed halfway it can't put things back by itself. It still puts them back when it finishes.")
}

/// At the start of a command or the window: look for a note of a run that died. Only when this
/// sonostune can take the room's lock: a note that another sonostune is still working on is not stale.
/// The message goes to the person, when there is one.
pub fn recover(sp: &dyn Speaker, store: &dyn Store) -> Option<String> {
    let uuid = &sp.player().uuid;
    if matches!(store.load_note(uuid), Ok(None)) {
        return None;
    }
    let Ok(LockOutcome::Got(_lock)) = store.lock_auto(uuid) else { return None };
    match recover_locked(sp, store) {
        Recovery::Nothing | Recovery::Done(None) => None,
        Recovery::Done(Some(m)) | Recovery::Pending(m) => Some(m),
    }
}

/// Like [recover], for a caller that holds the room's lock already.
pub fn recover_locked(sp: &dyn Speaker, store: &dyn Store) -> Recovery {
    let uuid = sp.player().uuid.clone();
    let room = clean_text(&sp.player().room);
    let note = match store.load_note(&uuid) {
        Ok(None) => return Recovery::Nothing,
        Ok(Some(n)) => n,
        Err(e) => {
            // never applied blindly: said, and taken away
            store.clear_note(&uuid);
            return Recovery::Done(Some(format!(
                "A note about a run for {room} that ended halfway couldn't be used ({e}). We removed it and changed nothing. If sonostune was closed in the middle of something, check the volume, Trueplay and source of {room} in the Sonos app."
            )));
        }
    };
    let (st, media) = match (sp.read(), sp.media()) {
        (Ok(st), Ok(m)) => (st, m),
        _ => return Recovery::Pending(format!("A run for {room} ended halfway, and we couldn't reach the speaker to put things back. Check that it is on and on the same Wi-Fi. We try again at the next start, and only put back what still looks like ours.")),
    };
    let done = match &note.job {
        Job::Auto { before, wrote } => {
            let plan = plan_sound(before, wrote, &st);
            if !plan.write.is_empty() {
                // like the loop's own going back: undo then goes back to the sound we found
                let _ = store.save_undo(&uuid, &st.sound());
            }
            let mut failed: Sound = Vec::new();
            let mut restored: Vec<String> = Vec::new();
            for &(s, v) in &plan.write {
                match retry(|| sp.write(s, v)) {
                    Ok(()) => restored.push(describe(s, v)),
                    Err(_) => failed.push((s, v)),
                }
            }
            let theirs = plan.theirs.iter().map(|(s, v)| format!("{} is {} now", s.name(), v.text())).collect();
            Outcome { what: format!("automatic profiles for {room}"), restored, theirs, failed: failed.iter().map(|&(s, v)| describe(s, v)).collect(), by_hand: Vec::new() }
        }
        Job::Measure(m) => measure_back(sp, &room, m, &st, &media.uri),
    };
    finish(store, &uuid, done)
}

fn describe(s: Setting, v: Value) -> String {
    s.describe(v).replacen(" -> ", " to ", 1)
}

/// What a recovery did, for the words and for deciding whether the note can go.
struct Outcome {
    what: String,
    restored: Vec<String>,
    theirs: Vec<String>,
    failed: Vec<String>,
    /// Whole sentences that say what to do by hand.
    by_hand: Vec<String>,
}

fn finish(store: &dyn Store, uuid: &str, o: Outcome) -> Recovery {
    let stuck = !o.failed.is_empty() || !o.by_hand.is_empty();
    if o.restored.is_empty() && o.theirs.is_empty() && !stuck {
        store.clear_note(uuid);
        return Recovery::Done(None);
    }
    let mut said = format!("Last time {} ended before it finished (sonostune was closed or the computer lost power).", o.what);
    if !o.restored.is_empty() {
        said += &format!(" Put back: {}.", o.restored.join(", "));
    }
    if !o.theirs.is_empty() {
        said += &format!(" Left alone, because it changed since: {}.", o.theirs.join(", "));
    }
    if !o.failed.is_empty() {
        said += &format!(" Couldn't put back: {}. Set that by hand in the Sonos app, or we try again at the next start.", o.failed.join(", "));
    }
    for h in &o.by_hand {
        said += &format!(" {h}");
    }
    if stuck {
        return Recovery::Pending(said);
    }
    store.clear_note(uuid);
    Recovery::Done(Some(said))
}

#[cfg(feature = "measure")]
fn measure_back(sp: &dyn Speaker, room: &str, m: &crate::domain::note::Measure, st: &crate::domain::State, uri: &str) -> Outcome {
    use crate::domain::measurement::{needs_play, restore_target};
    use crate::domain::player::source_label;
    use crate::domain::Trueplay;

    let plan = crate::domain::note::plan_measure(m, st, uri);
    let (mut restored, mut failed, mut by_hand) = (Vec::new(), Vec::new(), Vec::new());
    // the same order as the end of a measurement: volume first, the group last
    if plan.source {
        let _ = sp.stop();
    }
    let mut step = |name: String, r: crate::R<()>| match r {
        Ok(()) => restored.push(name),
        Err(_) => failed.push(name),
    };
    if let Some(v) = plan.volume {
        step(format!("volume {v}"), retry(|| sp.write(Setting::Volume, Value::Level(v))));
    }
    if let Some(on) = plan.trueplay {
        step(format!("Trueplay {}", Trueplay::word(if on { Trueplay::On } else { Trueplay::Off })), retry(|| sp.write(Setting::Trueplay, Value::On(on))));
    }
    if plan.source {
        let target = restore_target(m.media.clone(), m.ours.as_deref(), m.fallback.clone());
        let label = clean_text(&source_label(&target.uri));
        let set = retry(|| sp.set_media(&target));
        if set.is_ok() && needs_play(&target.uri) {
            let _ = sp.play();
        }
        step(format!("the source ({label})"), set);
    }
    if plan.group {
        if let Some(l) = &m.group {
            match super::measure::put_group_back(sp, l) {
                Ok(said) => restored.push(said),
                Err(hand) => by_hand.push(hand),
            }
        }
    }
    Outcome { what: format!("the measurement of {room}"), restored, theirs: plan.theirs, failed, by_hand }
}

#[cfg(not(feature = "measure"))]
fn measure_back(_sp: &dyn Speaker, room: &str, m: &crate::domain::note::Measure, _st: &crate::domain::State, _uri: &str) -> Outcome {
    // this build can't measure, so it can't know how a measurement is put back: say what the speaker had
    let hand = format!(
        "This version of sonostune can't measure, so it can't put {room} back by itself. Before the measurement the volume was {} and Trueplay was {}. Set them in the Sonos app.",
        m.volume,
        if m.trueplay { "on" } else { "off" }
    );
    Outcome { what: format!("the measurement of {room}"), restored: Vec::new(), theirs: Vec::new(), failed: Vec::new(), by_hand: vec![hand] }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeSpeaker, MemStore};
    use crate::domain::note::Note;

    const ME: &str = "RINCON_FAKE01400";

    fn auto_note() -> Note {
        Note { room: ME.into(), name: "Fake Room".into(), job: Job::Auto { before: vec![(Setting::Sub, Value::Level(4))], wrote: vec![(Setting::Sub, Value::Level(0))] } }
    }

    #[test]
    fn no_note_means_no_lock_and_no_traffic() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        assert_eq!(recover(&sp, &store), None);
        assert_eq!(recover_locked(&sp, &store), Recovery::Nothing);
        assert!(sp.writes().is_empty());
    }

    #[test]
    fn something_that_cannot_be_put_back_keeps_the_note_and_says_what_to_do() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.sub = 0);
        store.save_note(&auto_note()).unwrap();
        sp.fail_writes_of(Setting::Sub);
        let Recovery::Pending(m) = recover_locked(&sp, &store) else { panic!("should be pending") };
        assert!(m.contains("Couldn't put back: sub to +4") && m.contains("Set that by hand in the Sonos app"), "{m}");
        assert_eq!(store.note_count(), 1);
        sp.clear_write_failures();
        assert!(matches!(recover_locked(&sp, &store), Recovery::Done(Some(_))));
        assert_eq!((sp.state().sub, store.note_count()), (4, 0));
    }

    #[test]
    fn a_speaker_that_cannot_be_reached_keeps_the_note() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        store.save_note(&auto_note()).unwrap();
        sp.fail_reads(true);
        assert!(matches!(recover_locked(&sp, &store), Recovery::Pending(_)));
        assert_eq!(store.note_count(), 1);
    }

    #[test]
    fn a_note_is_only_dealt_with_by_the_one_that_holds_the_lock() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.sub = 0);
        store.save_note(&auto_note()).unwrap();
        let held = store.lock_auto(ME).unwrap().got().unwrap(); // a loop of this very sonostune is running
        assert_eq!(recover(&sp, &store), None);
        assert_eq!((sp.state().sub, store.note_count()), (0, 1));
        drop(held);
        assert!(recover(&sp, &store).is_some());
        assert_eq!((sp.state().sub, store.note_count()), (4, 0));
    }

    #[cfg(not(feature = "measure"))]
    #[test]
    fn a_measurement_note_in_a_build_that_cannot_measure_says_what_the_speaker_had() {
        use crate::domain::note::Measure;
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let m = Measure { volume: 33, set_volume: 20, trueplay: true, media: None, fallback: String::new(), ours: None, group: None };
        store.save_note(&Note { room: ME.into(), name: "Fake Room".into(), job: Job::Measure(Box::new(m)) }).unwrap();
        let Recovery::Pending(said) = recover_locked(&sp, &store) else { panic!("should be pending") };
        assert!(said.contains("volume was 33") && said.contains("Trueplay was on"), "{said}");
        assert!(sp.writes().is_empty());
    }
}
