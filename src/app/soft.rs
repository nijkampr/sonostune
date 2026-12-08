//! Soft alarms: an alarm that starts quiet and climbs to the volume the person wants.
//!
//! The speaker's alarm has no fade of its own (the alarm it stores has a time, days, what to play and a volume, and
//! nothing about ramping), so the climb is done by sonostune, and only while it runs. To make that safe, a soft alarm
//! is kept on the speaker at the quietest volume (`soft::START`): with sonostune closed it rings quietly, never loud,
//! and the person is told so when it is made. While `alarm soft` runs, it sees the music start in the room, and when
//! the room is at the quiet volume and a soft alarm of this room is on, it runs a fade in (see `fade`) to the volume
//! the person asked for. So the ways out are the ones of a fade: finished (at the volume asked for), stopped (it stays
//! where it got to), the volume turned by hand (left alone), failed, killed (the note of the fade is recovered) and a
//! room ceiling (never passed).
//!
//! What is kept is the alarm's number, the room, the volume and the length. Never what the alarm plays.

use std::time::Duration;

use super::alarms;
use super::fade::{self, Done, Opts, Pace};
use super::ports::{AlarmClock, Speaker, Store};
use crate::domain::alarm::{Program, Recurrence, TimeOfDay};
use crate::domain::fade::Way;
use crate::domain::now::clean_text;
use crate::domain::soft::{self, Soft};
use crate::domain::{Play, Player};
use crate::i18n::msg;
use crate::R;

/// The command that watches for soft alarms.
pub const COMMAND: &str = "sonostune alarm soft";

/// Make an alarm in this room that starts quiet and climbs to `volume` over `length`, and say what was made and what
/// has to keep running. Nothing is made when the soft alarms can't be kept; an alarm that was made and could not be
/// kept is taken away again.
#[allow(clippy::too_many_arguments)]
pub fn add(ac: &dyn AlarmClock, store: &dyn Store, me: &Player, time: TimeOfDay, days: &Recurrence, volume: u8, program: Option<&Program>, length: Duration) -> R<String> {
    let room = clean_text(&me.room);
    // a room's ceiling is never passed, so the climb is only ever asked to go as high as it
    let to = match super::ceiling::standing(store, &me.uuid)? {
        Some(c) => volume.min(c.clamp(0, 100) as u8),
        None => volume,
    };
    if to <= soft::START {
        let least = i64::from(soft::START) + 1;
        return Err(msg!("soft-volume-low", least = least, room = room.as_str()).into());
    }
    // looked at before anything is made: a list that can't be read must not leave a quiet alarm that nothing watches
    let list = store.load_soft()?;
    let (mut said, id) = alarms::make(ac, me, time, days, soft::START, program)?;
    if id.is_empty() {
        said.push(msg!("soft-no-number", start = i64::from(soft::START)));
        return Ok(said.join(" "));
    }
    let kept = soft::with(&list, Soft { id: id.clone(), room: me.uuid.clone(), to, length });
    if let Err(e) = store.save_soft(&kept) {
        // the alarm would ring quietly with nothing to bring it up: take it away again
        return Err(match ac.destroy(&id) {
            Ok(()) => msg!("soft-not-kept", why = e.to_string()),
            Err(_) => msg!("soft-not-kept-alarm-stays", why = e.to_string(), id = id.as_str(), command = format!("sonostune alarm remove {id}")),
        }
        .into());
    }
    if to < volume {
        said.push(msg!("soft-capped", asked = i64::from(volume), level = i64::from(to), room = room.as_str()));
    }
    said.push(msg!("soft-added", to = i64::from(to), length = crate::domain::sleep::left(length), command = COMMAND, start = i64::from(soft::START)));
    Ok(said.join(" "))
}

/// Remove an alarm, and forget that it was a soft one.
pub fn remove(ac: &dyn AlarmClock, store: &dyn Store, id: &str) -> R<String> {
    let said = alarms::remove(ac, id)?;
    // the alarm is gone either way: an entry that can't be taken out is ignored (the watch only acts on an alarm it finds)
    if let Ok(list) = store.load_soft() {
        let trimmed = soft::without(&list, id.trim());
        if trimmed.len() != list.len() {
            let _ = store.save_soft(&trimmed);
        }
    }
    Ok(said)
}

/// What the watch remembers between two looks.
#[derive(Debug, Default)]
pub struct Watch {
    /// Was music playing at the last look? None before the first look: music that already plays is never taken for an alarm.
    playing: Option<bool>,
}

/// One look at the room. When the music has just started, the room is at the quiet volume and a soft alarm of this room
/// is still on, the climb runs and its `Done` is returned. `log` gets the progress lines and what was not done.
pub fn step(sp: &dyn Speaker, ac: &dyn AlarmClock, store: &dyn Store, watch: &mut Watch, pace: &dyn Pace, log: &mut dyn FnMut(&str)) -> Option<Done> {
    let now = sp.now_playing().ok()?;
    // a speaker that is still starting up says nothing yet: the next look decides
    if now.state == Play::Busy {
        return None;
    }
    let playing = now.state == Play::Playing;
    let before = watch.playing.replace(playing);
    if !playing || before != Some(false) {
        return None;
    }
    let uuid = &sp.player().uuid;
    let room = clean_text(&sp.player().room);
    let list = match store.load_soft() {
        Ok(l) => l,
        Err(e) => {
            log(&msg!("soft-log-cant-read", why = e.to_string()));
            return None;
        }
    };
    let alarms = ac.alarms().ok()?;
    // the alarm is read again now: one that was removed, turned off or given another volume is the person's
    let mine = list.iter().filter(|s| s.room == *uuid).find(|s| alarms.alarms.iter().any(|a| a.id == s.id && a.room_uuid == *uuid && soft::is_ours(a)))?;
    // a volume that is not the quiet one was put there by someone: it is left alone
    if sp.room_volume(sp.player()).ok()? != i64::from(soft::START) {
        return None;
    }
    let o = Opts { way: Way::In, length: mine.length, to: Some(i64::from(mine.to)) };
    match fade::fade(sp, store, &o, pace, log) {
        Ok(done) => {
            log(&done.said);
            Some(done)
        }
        Err(e) => {
            log(&msg!("soft-log-not-run", room = room.as_str(), why = e.to_string()));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeSpeaker, MemStore};
    use crate::app::recover::{self, Recovery};
    use crate::domain::alarm::Alarm;
    use crate::domain::NowPlaying;
    use std::cell::Cell;

    /// A pace that waits for nothing and lets a test act in between (the number is the step, from 1).
    struct Quick<'a>(&'a dyn Fn(usize) -> bool, Cell<usize>);

    impl Pace for Quick<'_> {
        fn wait(&self, _: Duration) -> bool {
            self.1.set(self.1.get() + 1);
            (self.0)(self.1.get())
        }
    }

    fn on(_: usize) -> bool {
        true
    }

    fn mins(m: u64) -> Duration {
        Duration::from_secs(m * 60)
    }

    fn seven() -> TimeOfDay {
        TimeOfDay { hour: 7, minute: 0 }
    }

    fn set_state(sp: &FakeSpeaker, state: Play) {
        sp.set_now(NowPlaying { state, ..Default::default() });
    }

    /// A room at the quiet volume with a soft alarm that climbs to 30 over ten minutes, and nothing playing.
    fn room() -> (FakeSpeaker, MemStore) {
        let sp = FakeSpeaker::new();
        sp.edit(|s| s.volume = 1);
        set_state(&sp, Play::Stopped);
        let store = MemStore::default();
        add(&sp, &store, &sp.player().clone(), seven(), &Recurrence::Daily, 30, None, mins(10)).unwrap();
        (sp, store)
    }

    /// Look at the room while nothing plays, then start the music and look again. What the second look did.
    fn rings(sp: &FakeSpeaker, store: &MemStore, hook: &dyn Fn(usize) -> bool) -> (Option<Done>, Vec<String>) {
        let mut watch = Watch::default();
        let mut lines = Vec::new();
        assert!(step(sp, sp, store, &mut watch, &Quick(&on, Cell::new(0)), &mut |l| lines.push(l.to_string())).is_none());
        set_state(sp, Play::Playing);
        let done = step(sp, sp, store, &mut watch, &Quick(hook, Cell::new(0)), &mut |l| lines.push(l.to_string()));
        (done, lines)
    }

    #[test]
    fn a_soft_alarm_is_kept_quiet_and_says_what_has_to_keep_running() {
        let sp = FakeSpeaker::new();
        let store = MemStore::default();
        let said = add(&sp, &store, &sp.player().clone(), seven(), &Recurrence::Weekdays, 30, None, mins(10)).unwrap();
        let alarm = &sp.stored_alarms()[0];
        assert_eq!(alarm.volume_percent(), Some(soft::START), "on the speaker it is the quiet volume");
        assert!(said.contains("climbs to 30 over 10 min") && said.contains("only while sonostune is running"), "{said}");
        assert!(said.contains(COMMAND) && said.contains("may not wake you"), "{said}");
        assert_eq!(store.load_soft().unwrap(), vec![Soft { id: alarm.id.clone(), room: sp.player().uuid.clone(), to: 30, length: mins(10) }]);
    }

    #[test]
    fn what_the_alarm_plays_is_never_kept() {
        use crate::domain::library::Entry;
        let secret = "SA_RINCON9999_X_#Svc9999-0-Token";
        let sp = FakeSpeaker::new();
        let store = MemStore::default();
        let p = Program::from_entry(&Entry { title: "Radio".into(), uri: format!("x-sonosapi-stream:s1?sid=254&sn={secret}"), meta: format!("<desc>{secret}</desc>"), ..Default::default() });
        let said = add(&sp, &store, &sp.player().clone(), seven(), &Recurrence::Daily, 30, Some(&p), mins(5)).unwrap();
        assert!(!said.contains(secret));
        let kept = crate::domain::soft::to_text(&store.load_soft().unwrap());
        assert!(!kept.contains(secret) && !kept.contains("Radio") && !kept.contains("x-sonosapi"), "{kept}");
    }

    #[test]
    fn a_volume_with_nowhere_to_climb_to_makes_nothing() {
        for volume in [1, 2] {
            let sp = FakeSpeaker::new();
            let store = MemStore::default();
            if volume == 2 {
                // a ceiling of 1 leaves nothing above the quiet volume
                store.save_ceilings(&crate::domain::ceiling::with(&[], &sp.player().uuid, "Fake Room", Some(1))).unwrap();
            }
            let e = add(&sp, &store, &sp.player().clone(), seven(), &Recurrence::Daily, volume, None, mins(5)).unwrap_err().to_string();
            assert!(e.contains("volume of 2 or more") && e.contains("--volume"), "{e}");
            assert!(sp.alarm_calls().is_empty() && store.load_soft().unwrap().is_empty());
        }
    }

    #[test]
    fn a_ceiling_lowers_where_the_alarm_climbs_to_and_says_so() {
        let sp = FakeSpeaker::new();
        let store = MemStore::default();
        store.save_ceilings(&crate::domain::ceiling::with(&[], &sp.player().uuid, "Fake Room", Some(25))).unwrap();
        let said = add(&sp, &store, &sp.player().clone(), seven(), &Recurrence::Daily, 60, None, mins(5)).unwrap();
        assert_eq!(store.load_soft().unwrap()[0].to, 25);
        assert!(said.contains("ceiling of 25") && said.contains("climbs to 25 and not to 60"), "{said}");
    }

    #[test]
    fn nothing_is_made_when_the_soft_alarms_cannot_be_read_and_the_alarm_is_taken_away_when_they_cannot_be_kept() {
        let sp = FakeSpeaker::new();
        let store = MemStore::default();
        store.fail_soft_loads.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(add(&sp, &store, &sp.player().clone(), seven(), &Recurrence::Daily, 30, None, mins(5)).is_err());
        assert!(sp.alarm_calls().is_empty(), "nothing made");
        store.fail_soft_loads.store(false, std::sync::atomic::Ordering::SeqCst);
        store.fail_soft_saves.store(true, std::sync::atomic::Ordering::SeqCst);
        let e = add(&sp, &store, &sp.player().clone(), seven(), &Recurrence::Daily, 30, None, mins(5)).unwrap_err().to_string();
        assert!(e.contains("was not made") && e.contains("try again"), "{e}");
        assert_eq!(sp.alarm_calls(), ["create", "destroy 1"], "made and taken away again");
        assert!(sp.stored_alarms().is_empty());
        // and when it can't be taken away either, the person is told how
        sp.refuse_alarm_changes(false);
        let sp2 = FakeSpeaker::new();
        let e = {
            struct Stubborn<'a>(&'a FakeSpeaker);
            impl AlarmClock for Stubborn<'_> {
                fn alarms(&self) -> R<crate::domain::alarm::AlarmList> { self.0.alarms() }
                fn rooms(&self) -> R<Vec<Player>> { self.0.rooms() }
                fn create(&self, a: &Alarm) -> R<String> { self.0.create(a) }
                fn update(&self, a: &Alarm) -> R<()> { self.0.update(a) }
                fn destroy(&self, _: &str) -> R<()> { Err("no".into()) }
            }
            add(&Stubborn(&sp2), &store, &sp2.player().clone(), seven(), &Recurrence::Daily, 30, None, mins(5)).unwrap_err().to_string()
        };
        assert!(e.contains("could not be taken away") && e.contains("sonostune alarm remove 1"), "{e}");
    }

    #[test]
    fn removing_an_alarm_forgets_that_it_was_soft() {
        let (sp, store) = room();
        let id = sp.stored_alarms()[0].id.clone();
        remove(&sp, &store, &id).unwrap();
        assert!(store.load_soft().unwrap().is_empty() && sp.stored_alarms().is_empty());
        // an alarm that is not there is an error and leaves the list alone
        let (sp, store) = room();
        assert!(remove(&sp, &store, "99").is_err());
        assert_eq!(store.load_soft().unwrap().len(), 1);
    }

    #[test]
    fn the_music_starting_brings_the_alarm_up_to_the_volume_it_was_made_for() {
        let (sp, store) = room();
        let (done, lines) = rings(&sp, &store, &on);
        let done = done.expect("it climbed");
        assert_eq!(done.ended, fade::Ended::Finished, "{}", done.said);
        assert!(!done.trouble);
        assert_eq!(sp.state().volume, 30);
        assert!(sp.volumes_written().iter().all(|v| *v <= 30));
        assert_eq!(sp.now_playing().unwrap().state, Play::Playing, "the alarm keeps playing");
        assert_eq!(store.note_count(), 0);
        assert!(lines.iter().any(|l| l.contains("Fading the volume")), "{lines:?}");
    }

    #[test]
    fn it_climbs_once_for_one_alarm_not_again_while_the_music_goes_on() {
        let (sp, store) = room();
        let mut watch = Watch::default();
        let pace = Quick(&on, Cell::new(0));
        step(&sp, &sp, &store, &mut watch, &pace, &mut |_| {});
        set_state(&sp, Play::Playing);
        assert!(step(&sp, &sp, &store, &mut watch, &pace, &mut |_| {}).is_some());
        // the person turns it down to the quiet volume again, and the music is still going: no second climb
        sp.edit(|s| s.volume = 1);
        let before = sp.volumes_written().len();
        assert!(step(&sp, &sp, &store, &mut watch, &pace, &mut |_| {}).is_none());
        assert_eq!(sp.volumes_written().len(), before);
    }

    #[test]
    fn music_that_already_plays_when_the_watch_starts_is_not_taken_for_an_alarm() {
        let (sp, store) = room();
        set_state(&sp, Play::Playing);
        let mut watch = Watch::default();
        assert!(step(&sp, &sp, &store, &mut watch, &Quick(&on, Cell::new(0)), &mut |_| {}).is_none());
        assert!(sp.volumes_written().is_empty());
    }

    #[test]
    fn a_busy_speaker_is_not_a_start_and_is_not_started_by_us() {
        let (sp, store) = room();
        let mut watch = Watch::default();
        let pace = Quick(&on, Cell::new(0));
        step(&sp, &sp, &store, &mut watch, &pace, &mut |_| {});
        set_state(&sp, Play::Busy);
        assert!(step(&sp, &sp, &store, &mut watch, &pace, &mut |_| {}).is_none());
        assert!(sp.volumes_written().is_empty() && !sp.actions().iter().any(|a| a == "play"));
        // it says playing a moment later: that is the start
        set_state(&sp, Play::Playing);
        assert!(step(&sp, &sp, &store, &mut watch, &pace, &mut |_| {}).is_some());
        assert_eq!(sp.state().volume, 30);
    }

    #[test]
    fn stopping_the_climb_leaves_the_volume_where_it_got_to() {
        let (sp, store) = room();
        let (done, _) = rings(&sp, &store, &|n| n < 5);
        let done = done.unwrap();
        assert_eq!(done.ended, fade::Ended::Stopped);
        let v = sp.state().volume;
        assert!((2..30).contains(&v), "{v}");
        assert_eq!(sp.now_playing().unwrap().state, Play::Playing, "the music is not paused");
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_volume_turned_by_hand_during_the_climb_is_left_alone() {
        let (sp, store) = room();
        let hook = |n: usize| {
            if n == 5 {
                sp.edit(|s| s.volume = 12);
            }
            true
        };
        let (done, _) = rings(&sp, &store, &hook);
        let done = done.unwrap();
        assert_eq!(done.ended, fade::Ended::ByHand);
        assert_eq!(sp.state().volume, 12);
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_speaker_that_fails_during_the_climb_is_said_so_and_leaves_no_note() {
        let (sp, store) = room();
        let hook = |n: usize| {
            if n == 5 {
                sp.fail_next_volume_reads(1);
            }
            true
        };
        let (done, _) = rings(&sp, &store, &hook);
        let done = done.unwrap();
        assert_eq!(done.ended, fade::Ended::Failed);
        assert!(!done.trouble, "{}", done.said);
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_kill_in_the_middle_leaves_a_note_that_the_next_start_clears_without_touching_the_volume() {
        let (sp, store) = room();
        let uuid = sp.player().uuid.clone();
        // what a run that is killed at the fifth step leaves behind: the note, as it is while the climb runs
        let kept = std::cell::RefCell::new(None);
        let hook = |n: usize| {
            if n == 5 {
                *kept.borrow_mut() = store.note_text(&uuid);
            }
            true
        };
        let (done, _) = rings(&sp, &store, &hook);
        assert!(done.is_some());
        let note = kept.borrow().clone().expect("a note is kept while the climb runs");
        assert_eq!(store.note_count(), 0, "and taken away when it ends");
        store.put_note_text(&uuid, &note);
        sp.edit(|s| s.volume = 12);
        assert!(matches!(recover::recover_locked(&sp, &store), Recovery::Done(_)));
        assert_eq!(store.note_count(), 0);
        assert_eq!(sp.state().volume, 12, "a climb that was killed is never put back down to the quiet volume");
    }

    #[test]
    fn a_room_ceiling_is_never_passed() {
        let (sp, store) = room();
        // the ceiling was set after the alarm was made
        store.save_ceilings(&crate::domain::ceiling::with(&[], &sp.player().uuid, "Fake Room", Some(15))).unwrap();
        let (done, _) = rings(&sp, &store, &on);
        assert_eq!(done.unwrap().ended, fade::Ended::Finished);
        assert_eq!(sp.state().volume, 15);
        assert!(sp.volumes_written().iter().all(|v| *v <= 15), "{:?}", sp.volumes_written());
    }

    #[test]
    fn an_alarm_that_is_off_changed_or_gone_is_left_alone() {
        let id = |sp: &FakeSpeaker| sp.stored_alarms()[0].id.clone();
        // turned off in the Sonos app
        let (sp, store) = room();
        let a = sp.stored_alarms()[0].with_enabled(false);
        sp.update(&a).unwrap();
        assert!(rings(&sp, &store, &on).0.is_none());
        // given another volume in the Sonos app
        let (sp, store) = room();
        let a = Alarm { volume: "25".into(), ..sp.stored_alarms()[0].clone() };
        sp.update(&a).unwrap();
        assert!(rings(&sp, &store, &on).0.is_none());
        // removed
        let (sp, store) = room();
        sp.destroy(&id(&sp)).unwrap();
        assert!(rings(&sp, &store, &on).0.is_none());
        // the room is not at the quiet volume: somebody turned it up
        let (sp, store) = room();
        sp.edit(|s| s.volume = 20);
        assert!(rings(&sp, &store, &on).0.is_none());
        // the alarm is another room's
        let (sp, store) = room();
        let a = Alarm { room_uuid: "RINCON_OTHER".into(), ..sp.stored_alarms()[0].clone() };
        sp.update(&a).unwrap();
        assert!(rings(&sp, &store, &on).0.is_none());
        // none of them wrote a volume
        assert!(sp.volumes_written().is_empty());
    }

    #[test]
    fn another_sonostune_holding_the_room_means_no_climb_and_a_line_that_says_so() {
        let (sp, store) = room();
        let held = store.lock_auto(&sp.player().uuid).unwrap().got().unwrap();
        let (done, lines) = rings(&sp, &store, &on);
        assert!(done.is_none());
        assert!(lines.iter().any(|l| l.contains("was not brought up") && l.contains("Another sonostune")), "{lines:?}");
        assert!(sp.volumes_written().is_empty());
        drop(held);
    }

    #[test]
    fn soft_alarms_that_cannot_be_read_are_said_and_nothing_changes() {
        let (sp, store) = room();
        store.fail_soft_loads.store(true, std::sync::atomic::Ordering::SeqCst);
        let (done, lines) = rings(&sp, &store, &on);
        assert!(done.is_none());
        assert!(lines.iter().any(|l| l.contains("Couldn't read the soft alarms")), "{lines:?}");
        assert!(sp.volumes_written().is_empty());
    }
}
