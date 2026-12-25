//! Soft alarms: an alarm that starts at a volume you can hear and climbs to the volume the person wants.
//!
//! The speaker's alarm has no fade of its own (the alarm it stores has a time, days, what to play and a volume, and
//! nothing about ramping), so the climb is done by sonostune, and only while it runs. To make that safe, a soft alarm
//! is kept on the speaker at a start volume (`soft::start_for`: a third of the target, at least 5): with sonostune closed
//! it still rings and wakes the person, only softer, and the person is told so when it is made. While `alarm soft` runs
//! it sees the music start in the room. If an alarm of this room rang within the last few minutes by the speaker's own
//! clock and the room is at that alarm's start volume, it runs a fade in (see `fade`) to the volume the person asked for.
//! A speaker applies an alarm's volume a moment after the music starts, so it keeps looking for a few looks after the
//! start. Music that starts at any other time, even at the start volume, is never taken for an alarm. The ways out are
//! the ones of a fade: finished (at the volume asked for), stopped (it stays where it got to), the volume turned by
//! hand (left alone), failed, killed (the note of the fade is recovered) and a room ceiling (never passed).
//!
//! What is kept is the alarm's number, the room, the volume and the length. Never what the alarm plays.

use std::time::Duration;

use super::alarms;
use super::fade::{self, Done, Opts, Pace};
use super::ports::{AlarmClock, Speaker, Store};
use super::regroup;
use crate::domain::alarm::{Alarm, AlarmList, Program, Recurrence, SpeakerTime, TimeOfDay};
use crate::domain::fade::Way;
use crate::domain::now::clean_text;
use crate::domain::soft::{self, Soft};
use crate::domain::{Play, Player};
use crate::i18n::msg;
use crate::R;

/// The command that watches for soft alarms.
pub const COMMAND: &str = "sonostune alarm soft";

/// How many looks (the caller looks every few seconds) are spent after the music starts, waiting for the speaker to apply the
/// alarm's volume.
const LOOKS: u8 = 4;

/// How long the service waits between two looks at a room when no soft alarm of it is about to ring. Close to the time of
/// an alarm it looks every few seconds (`NEAR_MINUTES` before its start, and while it rings).
pub const SLOW: Duration = Duration::from_secs(30);

/// A soft alarm is about to ring when it is this many minutes away or less.
const NEAR_MINUTES: u32 = 3;

/// How long to wait before the next look, given the minutes until the soonest soft alarm rings (None: none will). Slow
/// while it is far off, and no longer than that: the first quick look comes before the alarm is `NEAR_MINUTES` away
/// (the minutes are up to a minute too many, so one more minute is taken off).
pub fn look_after(soonest: Option<u32>, fast: Duration, slow: Duration) -> Duration {
    match soonest {
        None => slow,
        Some(m) if m <= NEAR_MINUTES => fast,
        Some(m) => Duration::from_secs(u64::from(m - NEAR_MINUTES - 1) * 60).min(slow).max(fast),
    }
}

/// How many looks a climb that could not start waits before it tries once more (the room may be free by then).
const RETRY_LOOKS: u8 = 6;

/// Make an alarm in this room that starts at a volume you can hear and climbs to `volume` over `length`, and say what was
/// made and what has to keep running. Nothing is made when the soft alarms can't be kept; an alarm that was made and could
/// not be kept is taken away again.
#[allow(clippy::too_many_arguments)]
pub fn add(ac: &dyn AlarmClock, store: &dyn Store, me: &Player, time: TimeOfDay, days: &Recurrence, volume: u8, program: Option<&Program>, length: Duration) -> R<String> {
    add_where(ac, store, me, time, days, volume, program, length, Where::Command)
}

/// What keeps the climb going, so the answer can say what to keep running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    /// `sonostune alarm soft` in a terminal.
    Command,
    /// The window, while it is open or the background service runs.
    Window,
    /// The phone: only while the app is open, there is no background service.
    Phone,
}

/// `add`, with the answer written for where the climb will run.
#[allow(clippy::too_many_arguments)]
pub fn add_where(ac: &dyn AlarmClock, store: &dyn Store, me: &Player, time: TimeOfDay, days: &Recurrence, volume: u8, program: Option<&Program>, length: Duration, runs: Where) -> R<String> {
    let room = clean_text(&me.room);
    // a room's ceiling is never passed, so the climb is only ever asked to go as high as it
    let to = match super::ceiling::standing(store, &me.uuid)? {
        Some(c) => volume.min(c.clamp(0, 100) as u8),
        None => volume,
    };
    if to < 2 {
        return Err(msg!("soft-volume-low", least = 2_i64, room = room.as_str()).into());
    }
    let start = soft::start_for(to);
    // looked at before anything is made: a list that can't be read must not leave an alarm that nothing watches
    store.load_soft()?;
    let (mut said, id) = alarms::make(ac, me, time, days, start, program, false)?;
    if id.is_empty() {
        said.push(msg!("soft-no-number", start = i64::from(start)));
        return Ok(said.join(" "));
    }
    // the list is read again right before it is written: another sonostune may have added an entry while the speaker made the alarm
    if let Err(e) = keep_entry(store, Soft { id: id.clone(), room: me.uuid.clone(), to, length }) {
        // the alarm would ring below the volume asked for with nothing to bring it up: take it away again
        let busy = e.downcast_ref::<super::ports::ListBusy>().is_some();
        return Err(match ac.destroy(&id) {
            Ok(()) if busy => msg!("soft-list-busy"),
            Ok(()) => msg!("soft-not-kept", why = e.to_string()),
            Err(_) => msg!("soft-not-kept-alarm-stays", why = e.to_string(), id = id.as_str(), command = regroup::line("sonostune alarm remove", &id, "", regroup::quoted)),
        }
        .into());
    }
    if to < volume {
        said.push(msg!("soft-capped", asked = i64::from(volume), level = i64::from(to), room = room.as_str()));
    }
    said.push(added_text(runs, to, length, start));
    Ok(said.join(" "))
}

/// What a person is told about a soft start that was set: where it starts, where it climbs to and what has to keep running.
pub(super) fn added_text(runs: Where, to: u8, length: Duration, start: u8) -> String {
    let length = crate::domain::sleep::left(length);
    match runs {
        Where::Command => msg!("soft-added", to = i64::from(to), length = length, command = COMMAND, service = super::service::INSTALL, start = i64::from(start)),
        Where::Window => msg!("soft-added-window", to = i64::from(to), length = length, start = i64::from(start)),
        Where::Phone => msg!("soft-added-phone", to = i64::from(to), length = length, start = i64::from(start)),
    }
}

/// Put this alarm's entry in the list as it is now (or take it out, for None), under the list's lock, and say what was there
/// before. Other entries are not touched.
pub(super) fn set_entry(store: &dyn Store, id: &str, room: &str, entry: Option<Soft>) -> R<Option<Soft>> {
    super::ports::locked_change(store, SOFT_LIST, || {
        let list = store.load_soft()?;
        let before = list.iter().find(|s| s.id == id && s.room == room).cloned();
        if before != entry {
            let mut next: Vec<Soft> = list.iter().filter(|s| !(s.id == id && s.room == room)).cloned().collect();
            next.extend(entry);
            store.save_soft(&next)?;
        }
        Ok(before)
    })
}

/// The name of the lock that whoever reads, changes and writes the list of soft alarms works under.
pub(crate) const SOFT_LIST: &str = "soft-list";

/// Add one entry to the list as it is now. Read and written under the list's lock, so an entry that another sonostune added in
/// the meantime stays.
fn keep_entry(store: &dyn Store, entry: Soft) -> R<()> {
    super::ports::locked_change(store, SOFT_LIST, || store.save_soft(&soft::with(&store.load_soft()?, entry)))
}

/// Take entries out of the list as it is now, under the list's lock. Only the ones named go: the others are not ours to judge.
fn drop_entries(store: &dyn Store, ids: &[String]) -> R<()> {
    super::ports::locked_change(store, SOFT_LIST, || {
        let list = store.load_soft()?;
        let kept: Vec<Soft> = list.iter().filter(|s| !ids.contains(&s.id)).cloned().collect();
        if kept.len() != list.len() {
            store.save_soft(&kept)?;
        }
        Ok(())
    })
}

/// Remove an alarm, and forget that it was a soft one.
pub fn remove(ac: &dyn AlarmClock, store: &dyn Store, me: &Player, id: &str) -> R<String> {
    let said = alarms::remove_under(ac, store, me, id)?;
    // the alarm is gone either way: an entry that can't be taken out is ignored (the watch only acts on an alarm it finds)
    let _ = drop_entries(store, &[id.trim().to_string()]);
    Ok(said)
}

/// Forget the soft alarms of this room whose alarm is gone from the speaker (removed in the Sonos app). A list of alarms
/// with some that couldn't be read is not trusted for this: one of them may be ours.
pub fn prune(ac: &dyn AlarmClock, store: &dyn Store, room: &str) -> R<()> {
    let list = store.load_soft()?;
    let found = ac.alarms()?;
    forget_gone(store, &list, &found, room)
}

fn forget_gone(store: &dyn Store, list: &[Soft], found: &AlarmList, room: &str) -> R<()> {
    if found.unreadable > 0 {
        return Ok(());
    }
    // only what was in the list when the alarms were asked for: an entry added since has an alarm this answer does not have
    let gone: Vec<String> = list.iter().filter(|s| s.room == room && !found.alarms.iter().any(|a| a.id == s.id)).map(|s| s.id.clone()).collect();
    if gone.is_empty() {
        return Ok(());
    }
    drop_entries(store, &gone)
}

/// What one look at the alarms and the speaker's clock found.
struct Seen {
    /// The soft alarms of this room.
    mine: Vec<Soft>,
    alarms: Vec<Alarm>,
    clock: SpeakerTime,
}

/// What the watch remembers between two looks.
#[derive(Default)]
pub struct Watch {
    /// Was music playing at the last look? None before the first look: music that already plays is never taken for an alarm.
    playing: Option<bool>,
    /// How many looks are left to see whether an alarm started.
    looking: u8,
    /// The Once alarms that were on the last time we looked. The Sonos app turns a Once alarm off as it rings, so one that
    /// goes from on to off inside its window has rung, and one that was off before its time has not.
    on: Vec<String>,
    /// The alarms that already climbed (or were found interrupting music) and the day they started on: an alarm climbs once
    /// a day, so music paused and started again within the window is left alone.
    done: Vec<(String, u32)>,
    /// The room's volume and what plays, at the last look.
    volume: Option<i64>,
    uri: Option<String>,
    /// This look's alarms and clock; or the line that says why there are none (None for both: nothing to watch).
    seen: Option<Seen>,
    why_not: Option<String>,
    /// A climb that could not start, and how many looks are left until it tries again: the alarm, the day, the looks.
    retry: Option<(String, u32, u8)>,
    /// The climbs that were tried a second time: no third try.
    retried: Vec<(String, u32)>,
}

impl std::fmt::Debug for Watch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Watch").field("playing", &self.playing).field("looking", &self.looking).finish_non_exhaustive()
    }
}

impl Watch {
    /// The minutes until the soonest soft alarm of this room rings, by the speaker's clock at the last look.
    fn soonest(&self) -> Option<u32> {
        let seen = self.seen.as_ref()?;
        seen.mine.iter().filter_map(|s| {
            let a = seen.alarms.iter().find(|a| a.id == s.id && a.room_uuid == s.room && soft::is_ours(a, s.to))?;
            soft::minutes_to_ring(a, &seen.clock, self.on.contains(&s.id))
        }).min()
    }

    /// How long to wait before the next look: `fast` while an alarm is about to ring or rings, a climb waits for its second
    /// try, or the speaker could not be asked; `slow` or the time to just before the next alarm otherwise.
    pub fn next_look(&self, fast: Duration, slow: Duration) -> Duration {
        if self.looking > 0 || self.retry.is_some() {
            return fast;
        }
        if self.seen.is_none() {
            return if self.why_not.is_some() { fast } else { slow };
        }
        look_after(self.soonest(), fast, slow)
    }

    fn is_done(&self, id: &str, day: u32) -> bool {
        self.done.iter().any(|(i, d)| i == id && *d == day)
    }

    fn mark_done(&mut self, id: &str, day: u32) {
        self.done.retain(|(i, _)| i != id);
        self.done.push((id.to_string(), day));
    }
}

/// Look at the alarms and the speaker's clock, once per look: the alarms of this room, when each Once alarm was last on,
/// and the soft alarms whose alarm is gone. A question that fails is kept as the line that says so; it is said only when
/// something needed the answer, so a speaker that drops off for a while is not announced every few seconds.
fn observe(sp: &dyn Speaker, ac: &dyn AlarmClock, store: &dyn Store, watch: &mut Watch) {
    watch.seen = None;
    watch.why_not = None;
    let uuid = &sp.player().uuid;
    let list = match store.load_soft() {
        Ok(l) => l,
        Err(e) => {
            watch.why_not = Some(msg!("soft-log-cant-read", why = e.to_string()));
            return;
        }
    };
    let mine: Vec<Soft> = list.iter().filter(|s| s.room == *uuid).cloned().collect();
    if mine.is_empty() {
        return;
    }
    let found = match ac.alarms() {
        Ok(a) => a,
        Err(e) => {
            watch.why_not = Some(msg!("soft-log-cant-ask", why = e.to_string()));
            return;
        }
    };
    // an alarm that was removed in the Sonos app is forgotten (a failure here costs nothing: the entry is ignored anyway)
    let _ = forget_gone(store, &list, &found, uuid);
    let clock = match ac.time_now() {
        Ok(Some(t)) => t,
        Ok(None) => {
            watch.why_not = Some(msg!("soft-log-no-clock"));
            return;
        }
        Err(e) => {
            watch.why_not = Some(msg!("soft-log-cant-ask", why = e.to_string()));
            return;
        }
    };
    for s in &mine {
        let Some(a) = found.alarms.iter().find(|a| a.id == s.id && a.room_uuid == *uuid) else { continue };
        let was_on = watch.on.contains(&s.id);
        if !soft::is_once(a) {
            watch.on.retain(|i| *i != s.id);
        } else if a.enabled {
            if !was_on {
                watch.on.push(s.id.clone());
            }
        } else if was_on && soft::ringing(a, &clock, true).is_none() {
            // off, and not because it rang: the person turned it off
            watch.on.retain(|i| *i != s.id);
        }
    }
    watch.seen = Some(Seen { mine, alarms: found.alarms, clock });
}

/// What a look at the alarms came to.
enum Found {
    /// An alarm is ringing and the room is at its start volume.
    Ready(Soft, u32),
    /// An alarm is ringing but the room is not at its start volume yet: the speaker may apply it a moment later.
    NotYet,
    /// Nothing to bring up, or no way to tell.
    No,
}

/// The soft alarm that is ringing now: the one that started most recently, and the day it started on.
fn ringing_now(watch: &Watch, uuid: &str) -> Option<(Soft, u32)> {
    let seen = watch.seen.as_ref()?;
    seen.mine
        .iter()
        .filter_map(|s| {
            let a = seen.alarms.iter().find(|a| a.id == s.id && a.room_uuid == uuid && soft::is_ours(a, s.to))?;
            Some((soft::ringing(a, &seen.clock, watch.on.contains(&s.id))?, s, soft::start_day(a, &seen.clock)?))
        })
        .min_by_key(|(since, _, _)| *since)
        .map(|(_, s, day)| (s.clone(), day))
}

/// One look at the room. An alarm of this room that is ringing by the speaker's clock climbs when the room is at its start
/// volume and its start shows: the music has just started, or the music kept playing and the alarm took over (the volume
/// went to its start volume since the last look, or what plays became the alarm's). `log` gets the progress lines and
/// what was not done, and why.
pub fn step(sp: &dyn Speaker, ac: &dyn AlarmClock, store: &dyn Store, watch: &mut Watch, pace: &dyn Pace, log: &mut dyn FnMut(&str)) -> Option<Done> {
    observe(sp, ac, store, watch);
    let now = sp.now_playing().ok()?;
    // a speaker that is still starting up says nothing yet: the next look decides
    if now.state == Play::Busy {
        return None;
    }
    // what the last look saw, to tell a change from a state that was already so
    // (the volume is only asked while an alarm is about to ring or rings: the looks are far apart before that)
    let near = watch.soonest().is_some_and(|m| m <= NEAR_MINUTES);
    let volume_now = if near { sp.room_volume(sp.player()).ok() } else { None };
    let volume_before = std::mem::replace(&mut watch.volume, volume_now);
    let uri_before = watch.uri.replace(now.uri.clone());
    let playing = now.state == Play::Playing;
    let before = watch.playing.replace(playing);
    if !playing {
        watch.looking = 0;
        watch.retry = None;
        return None;
    }
    if before == Some(false) {
        watch.looking = LOOKS;
    }
    // a climb that could not start gets one more try, inside the alarm's window: it looks again as if the music had just started
    if let Some((id, day, left)) = watch.retry.take() {
        if left > 1 {
            watch.retry = Some((id, day, left - 1));
        } else {
            watch.done.retain(|(i, d)| !(*i == id && *d == day));
            watch.looking = LOOKS;
        }
    }
    let room = clean_text(&sp.player().room);
    let (mine, day) = if watch.looking > 0 {
        watch.looking -= 1;
        match find(sp, watch, log) {
            Found::Ready(s, day) => (s, day),
            Found::NotYet => return None,
            Found::No => {
                watch.looking = 0;
                return None;
            }
        }
    } else if before == Some(true) {
        // the music kept playing: did an alarm take over?
        match took_over(watch, &sp.player().uuid, volume_now, volume_before, uri_before.as_deref(), &now.uri) {
            Over::Yes(s, day) => (s, day),
            Over::No => return None,
            Over::Unknown(s, day) => {
                // it was already at the start volume before the alarm: nothing shows that the alarm rang, so it is left alone
                // (and the alarm counts as seen, so a pause and a play inside the window don't climb either)
                watch.mark_done(&s.id, day);
                log(&msg!("soft-log-interrupted", room = room.as_str()));
                return None;
            }
        }
    } else {
        return None;
    };
    watch.looking = 0;
    // tried once: a climb that could not start (another sonostune holds the room, say) is not tried at every look
    watch.mark_done(&mine.id, day);
    let o = Opts { way: Way::In, length: mine.length, to: Some(i64::from(mine.to)), only_if_playing: true };
    match fade::fade(sp, store, &o, pace, log) {
        Ok(done) => {
            log(&done.said);
            Some(done)
        }
        Err(e) => {
            // said once; the one more try is quiet
            if watch.retried.contains(&(mine.id.clone(), day)) {
                return None;
            }
            log(&msg!("soft-log-not-run", room = room.as_str(), why = e.to_string()));
            watch.retried.retain(|(_, d)| *d == day);
            watch.retried.push((mine.id.clone(), day));
            watch.retry = Some((mine.id, day, RETRY_LOOKS));
            None
        }
    }
}

/// What a look at music that kept playing made of the alarm that is ringing.
enum Over {
    /// The alarm took over: its volume came since the last look, or what plays became the alarm's.
    Yes(Soft, u32),
    /// An alarm is ringing, the room is at its start volume, and it already was: nothing shows the alarm rang.
    Unknown(Soft, u32),
    /// No alarm is ringing that has not been seen, or the volume is not the start volume (yet).
    No,
}

fn took_over(watch: &Watch, uuid: &str, volume: Option<i64>, before: Option<i64>, uri_before: Option<&str>, uri: &str) -> Over {
    let Some((s, day)) = ringing_now(watch, uuid) else { return Over::No };
    if watch.is_done(&s.id, day) {
        return Over::No;
    }
    let start = i64::from(soft::start_for(s.to));
    if volume != Some(start) {
        return Over::No;
    }
    let plays_now = watch.seen.as_ref().and_then(|seen| seen.alarms.iter().find(|a| a.id == s.id)).is_some_and(|a| !uri.is_empty() && a.program_uri.trim() == uri.trim());
    let source_changed = plays_now && uri_before.is_some_and(|u| u != uri);
    match before {
        Some(v) if v != start => Over::Yes(s, day),
        _ if source_changed => Over::Yes(s, day),
        _ => Over::Unknown(s, day),
    }
}

/// Which soft alarm of this room is ringing now, and is the room at its start volume. Says why when it can't tell.
fn find(sp: &dyn Speaker, watch: &Watch, log: &mut dyn FnMut(&str)) -> Found {
    if watch.seen.is_none() {
        if let Some(why) = &watch.why_not {
            log(why);
        }
        return Found::No;
    }
    let Some((mine, day)) = ringing_now(watch, &sp.player().uuid) else { return Found::No };
    // an alarm climbs once a day: music paused and started again inside the window is the person's
    if watch.is_done(&mine.id, day) {
        return Found::No;
    }
    match sp.room_volume(sp.player()) {
        Ok(v) if v == i64::from(soft::start_for(mine.to)) => Found::Ready(mine, day),
        // not at the start volume: it may not be applied yet, or somebody turned it
        Ok(_) => Found::NotYet,
        Err(e) => {
            log(&msg!("soft-log-cant-ask", why = e.to_string()));
            Found::No
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeSpeaker, MemStore};
    use crate::app::recover::{self, Recovery};
    use crate::domain::alarm::{Alarm, SpeakerTime};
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

    fn at(hour: u8, minute: u8) -> TimeOfDay {
        TimeOfDay { hour, minute }
    }

    /// The speaker's clock, on a Tuesday.
    fn clock(sp: &FakeSpeaker, hour: u8, minute: u8) {
        sp.set_clock(Some(SpeakerTime::weekday_at(2, at(hour, minute))));
    }

    fn set_state(sp: &FakeSpeaker, state: Play) {
        sp.set_now(NowPlaying { state, ..Default::default() });
    }

    /// The start volume of the alarm that climbs to 30.
    const START: i64 = 10;

    /// A room at the start volume with a soft alarm at 07:00 that climbs to 30 over ten minutes, the clock at 07:01 and
    /// nothing playing.
    fn room() -> (FakeSpeaker, MemStore) {
        let sp = FakeSpeaker::new();
        sp.edit(|s| s.volume = START);
        set_state(&sp, Play::Stopped);
        clock(&sp, 7, 1);
        let store = MemStore::default();
        add(&sp, &store, &sp.player().clone(), at(7, 0), &Recurrence::Daily, 30, None, mins(10)).unwrap();
        (sp, store)
    }

    fn look(sp: &FakeSpeaker, store: &MemStore, watch: &mut Watch, hook: &dyn Fn(usize) -> bool, lines: &mut Vec<String>) -> Option<Done> {
        step(sp, sp, store, watch, &Quick(hook, Cell::new(0)), &mut |l| lines.push(l.to_string()))
    }

    /// Look at the room while nothing plays, then start the music and look again. What the second look did.
    fn rings(sp: &FakeSpeaker, store: &MemStore, hook: &dyn Fn(usize) -> bool) -> (Option<Done>, Vec<String>) {
        let mut watch = Watch::default();
        let mut lines = Vec::new();
        assert!(look(sp, store, &mut watch, &on, &mut lines).is_none());
        set_state(sp, Play::Playing);
        let done = look(sp, store, &mut watch, hook, &mut lines);
        (done, lines)
    }

    #[test]
    fn an_alarm_that_stopped_between_the_look_and_the_climb_is_not_started_again() {
        let (sp, store) = room();
        let mut watch = Watch::default();
        let mut lines = Vec::new();
        assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_none());
        set_state(&sp, Play::Playing);
        // the look sees the alarm play; by the time the climb reads the room again, someone has stopped it
        sp.script_play(&[Play::Playing, Play::Stopped]);
        let done = look(&sp, &store, &mut watch, &on, &mut lines);
        assert!(done.is_none(), "{lines:?}");
        assert!(lines.iter().any(|l| l.contains("Nothing is playing")), "{lines:?}");
        assert!(sp.actions().is_empty(), "no play: {:?}", sp.actions());
        assert!(sp.volumes_written().is_empty(), "the volume was left alone");
        assert_eq!((sp.state().volume, store.note_count()), (START, 0));
    }

    #[test]
    fn a_soft_alarm_is_kept_audible_and_says_what_has_to_keep_running() {
        let sp = FakeSpeaker::new();
        let store = MemStore::default();
        let said = add(&sp, &store, &sp.player().clone(), at(7, 0), &Recurrence::Weekdays, 30, None, mins(10)).unwrap();
        let alarm = &sp.stored_alarms()[0];
        assert_eq!(alarm.volume_percent(), Some(10), "on the speaker it is a third of the target");
        assert!(said.contains("climbs to 30 over 10 min") && said.contains("while sonostune runs"), "{said}");
        assert!(said.contains(COMMAND) && said.contains(crate::app::service::INSTALL) && said.contains("only at volume 10"), "{said}");
        assert_eq!(store.load_soft().unwrap(), vec![Soft { id: alarm.id.clone(), room: sp.player().uuid.clone(), to: 30, length: mins(10) }]);
    }

    #[test]
    fn a_soft_alarm_made_on_the_phone_never_names_the_background_service() {
        let sp = FakeSpeaker::new();
        let store = MemStore::default();
        let said = add_where(&sp, &store, &sp.player().clone(), at(7, 0), &Recurrence::Weekdays, 30, None, mins(10), Where::Phone).unwrap();
        assert!(said.contains("only while sonostune is open") && !said.contains("service"), "{said}");
    }

    #[test]
    fn a_soft_alarm_made_in_the_window_says_it_climbs_while_the_window_is_open() {
        let sp = FakeSpeaker::new();
        let store = MemStore::default();
        let said = add_where(&sp, &store, &sp.player().clone(), at(7, 0), &Recurrence::Weekdays, 30, None, mins(10), Where::Window).unwrap();
        assert!(said.contains("climbs to 30 over 10 min") && said.contains("only while this window is open or the background service runs"), "{said}");
        assert!(!said.contains(COMMAND), "the window has no command to keep running: {said}");
        assert_eq!(store.load_soft().unwrap().len(), 1);
        assert_eq!(sp.stored_alarms()[0].volume_percent(), Some(10));
    }

    #[test]
    fn the_start_volume_is_never_below_five_or_above_the_target() {
        for (to, start) in [(100, 33), (12, 5), (5, 4), (2, 1)] {
            let sp = FakeSpeaker::new();
            let store = MemStore::default();
            add(&sp, &store, &sp.player().clone(), at(7, 0), &Recurrence::Daily, to, None, mins(5)).unwrap();
            assert_eq!(sp.stored_alarms()[0].volume_percent(), Some(start), "to {to}");
        }
    }

    #[test]
    fn what_the_alarm_plays_is_never_kept() {
        use crate::domain::library::Entry;
        let secret = "SA_RINCON9999_X_#Svc9999-0-Token";
        let sp = FakeSpeaker::new();
        let store = MemStore::default();
        let p = Program::from_entry(&Entry { title: "Radio".into(), uri: format!("x-sonosapi-stream:s1?sid=254&sn={secret}"), meta: format!("<desc>{secret}</desc>"), ..Default::default() });
        let said = add(&sp, &store, &sp.player().clone(), at(7, 0), &Recurrence::Daily, 30, Some(&p), mins(5)).unwrap();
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
                // a ceiling of 1 leaves nothing to climb
                store.save_ceilings(&crate::domain::ceiling::with(&[], &sp.player().uuid, "Fake Room", Some(1))).unwrap();
            }
            let e = add(&sp, &store, &sp.player().clone(), at(7, 0), &Recurrence::Daily, volume, None, mins(5)).unwrap_err().to_string();
            assert!(e.contains("volume of 2 or more") && e.contains("--volume"), "{e}");
            assert!(sp.alarm_calls().is_empty() && store.load_soft().unwrap().is_empty());
        }
    }

    #[test]
    fn a_ceiling_lowers_where_the_alarm_climbs_to_and_says_so() {
        let sp = FakeSpeaker::new();
        let store = MemStore::default();
        store.save_ceilings(&crate::domain::ceiling::with(&[], &sp.player().uuid, "Fake Room", Some(24))).unwrap();
        let said = add(&sp, &store, &sp.player().clone(), at(7, 0), &Recurrence::Daily, 60, None, mins(5)).unwrap();
        assert_eq!(store.load_soft().unwrap()[0].to, 24);
        assert_eq!(sp.stored_alarms()[0].volume_percent(), Some(8), "the start follows the lowered target");
        assert!(said.contains("ceiling of 24") && said.contains("climbs to 24 and not to 60"), "{said}");
    }

    #[test]
    fn nothing_is_made_when_the_soft_alarms_cannot_be_read_and_the_alarm_is_taken_away_when_they_cannot_be_kept() {
        let sp = FakeSpeaker::new();
        let store = MemStore::default();
        store.fail_soft_loads.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(add(&sp, &store, &sp.player().clone(), at(7, 0), &Recurrence::Daily, 30, None, mins(5)).is_err());
        assert!(sp.alarm_calls().is_empty(), "nothing made");
        store.fail_soft_loads.store(false, std::sync::atomic::Ordering::SeqCst);
        store.fail_soft_saves.store(true, std::sync::atomic::Ordering::SeqCst);
        let e = add(&sp, &store, &sp.player().clone(), at(7, 0), &Recurrence::Daily, 30, None, mins(5)).unwrap_err().to_string();
        assert!(e.contains("was not made") && e.contains("try again") && e.contains("settings folder") && !e.contains("another copy"), "{e}");
        assert_eq!(sp.alarm_calls(), ["create", "destroy 1"], "made and taken away again");
        assert!(sp.stored_alarms().is_empty());
        // and when it can't be taken away either, the person is told how
        let sp2 = FakeSpeaker::new();
        struct Stubborn<'a>(&'a FakeSpeaker);
        impl AlarmClock for Stubborn<'_> {
            fn alarms(&self) -> R<crate::domain::alarm::AlarmList> { self.0.alarms() }
            fn rooms(&self) -> R<Vec<Player>> { self.0.rooms() }
            fn create(&self, a: &Alarm) -> R<String> { self.0.create(a) }
            fn update(&self, a: &Alarm) -> R<()> { self.0.update(a) }
            fn destroy(&self, _: &str) -> R<()> { Err("no".into()) }
        }
        struct Odd<'a>(Stubborn<'a>);
        impl AlarmClock for Odd<'_> {
            fn alarms(&self) -> R<crate::domain::alarm::AlarmList> { self.0.alarms() }
            fn rooms(&self) -> R<Vec<Player>> { self.0.rooms() }
            fn create(&self, a: &Alarm) -> R<String> { self.0.create(a).map(|_| "1; x".into()) }
            fn update(&self, a: &Alarm) -> R<()> { self.0.update(a) }
            fn destroy(&self, id: &str) -> R<()> { self.0.destroy(id) }
        }
        let e = add(&Stubborn(&sp2), &store, &sp2.player().clone(), at(7, 0), &Recurrence::Daily, 30, None, mins(5)).unwrap_err().to_string();
        assert!(e.contains("could not be taken away") && e.contains("sonostune alarm remove 1"), "{e}");
        // the number is the speaker's own text: one that is not a number is quoted, so nothing in it runs when it is pasted
        let e = add(&Odd(Stubborn(&sp2)), &store, &sp2.player().clone(), at(7, 0), &Recurrence::Daily, 30, None, mins(5)).unwrap_err().to_string();
        assert!(e.contains(&format!("sonostune alarm remove {}", regroup::shell_word("1; x"))), "{e}");
    }

    #[test]
    fn a_soft_alarm_added_by_another_sonostune_while_this_one_waits_for_the_speaker_is_not_lost() {
        use crate::app::fakes::Racing;
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let other = Soft { id: "77".into(), room: "RINCON_OTHER".into(), to: 30, length: mins(5) };
        let racing = Racing::after_create(&sp, || store.save_soft(&soft::with(&store.load_soft().unwrap(), other.clone())).unwrap());
        add(&racing, &store, &sp.player().clone(), at(7, 0), &Recurrence::Daily, 30, None, mins(5)).unwrap();
        let ids: Vec<String> = store.load_soft().unwrap().into_iter().map(|s| s.id).collect();
        assert_eq!(ids, ["77", "1"], "both are kept: the other one was added while this alarm was being made");
    }

    #[test]
    fn a_soft_alarm_added_while_the_gone_ones_are_looked_for_is_not_lost() {
        use crate::app::fakes::Racing;
        let (sp, store) = room();
        let uuid = sp.player().uuid.clone();
        add(&sp, &store, &sp.player().clone(), at(18, 0), &Recurrence::Daily, 30, None, mins(10)).unwrap();
        sp.destroy("2").unwrap();
        let newer = Soft { id: "77".into(), room: uuid.clone(), to: 30, length: mins(5) };
        // the alarm of the new entry is not in the list the speaker gave: only what was in the list when we looked is ours to forget
        let racing = Racing::after_alarms(&sp, || store.save_soft(&soft::with(&store.load_soft().unwrap(), newer.clone())).unwrap());
        prune(&racing, &store, &uuid).unwrap();
        let ids: Vec<String> = store.load_soft().unwrap().into_iter().map(|s| s.id).collect();
        assert_eq!(ids, ["1", "77"], "the gone alarm is forgotten and the one that came meanwhile stays");
    }

    #[test]
    fn a_list_that_stays_busy_keeps_nothing_and_takes_the_alarm_away_again() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        store.foreign.lock().unwrap().push(SOFT_LIST.to_string());
        let e = add(&sp, &store, &sp.player().clone(), at(7, 0), &Recurrence::Daily, 30, None, mins(5)).unwrap_err().to_string();
        assert!(e.contains("was not made") && e.contains("another copy of sonostune") && e.contains("Wait a moment"), "{e}");
        assert!(!e.contains("settings folder"), "a busy list is not a folder that can't be written: {e}");
        assert_eq!(sp.alarm_calls(), ["create", "destroy 1"]);
        assert!(store.load_soft().unwrap().is_empty());
    }

    #[test]
    fn a_lock_that_cannot_be_looked_at_is_not_called_busy_and_keeps_the_folder_advice() {
        let (sp, store) = room();
        // an earlier alarm, kept
        let before = store.load_soft().unwrap();
        assert_eq!(before.len(), 1);
        store.fail_locks.store(true, std::sync::atomic::Ordering::SeqCst);
        let e = add(&sp, &store, &sp.player().clone(), at(18, 0), &Recurrence::Daily, 30, None, mins(5)).unwrap_err().to_string();
        assert!(e.contains("was not made") && e.contains("settings folder") && e.contains("try again"), "{e}");
        assert!(e.contains("can't open the lock file"), "it says why: {e}");
        assert!(!e.contains("another copy") && !e.contains("Wait a moment"), "waiting would never help: {e}");
        // the alarm just made is taken away again and the earlier one is as it was
        assert_eq!(sp.alarm_calls().iter().rev().take(2).rev().cloned().collect::<Vec<_>>(), ["create", "destroy 2"]);
        assert_eq!(sp.stored_alarms().iter().map(|a| a.id.clone()).collect::<Vec<_>>(), ["1"]);
        assert_eq!(store.load_soft().unwrap(), before);
    }

    #[test]
    fn a_list_that_stays_busy_leaves_an_earlier_alarm_alone() {
        let (sp, store) = room();
        let before = store.load_soft().unwrap();
        store.foreign.lock().unwrap().push(SOFT_LIST.to_string());
        let e = add(&sp, &store, &sp.player().clone(), at(18, 0), &Recurrence::Daily, 30, None, mins(5)).unwrap_err().to_string();
        assert!(e.contains("another copy of sonostune"), "{e}");
        assert_eq!(sp.stored_alarms().iter().map(|a| a.id.clone()).collect::<Vec<_>>(), ["1"]);
        assert_eq!(store.load_soft().unwrap(), before);
    }

    #[test]
    fn removing_an_alarm_forgets_that_it_was_soft() {
        let (sp, store) = room();
        let id = sp.stored_alarms()[0].id.clone();
        remove(&sp, &store, sp.player(), &id).unwrap();
        assert!(store.load_soft().unwrap().is_empty() && sp.stored_alarms().is_empty());
        // an alarm that is not there is an error and leaves the list alone
        let (sp, store) = room();
        assert!(remove(&sp, &store, sp.player(), "99").is_err());
        assert_eq!(store.load_soft().unwrap().len(), 1);
    }

    #[test]
    fn soft_alarms_whose_alarm_is_gone_are_forgotten_but_not_on_a_list_that_was_partly_unreadable() {
        let (sp, store) = room();
        let uuid = sp.player().uuid.clone();
        add(&sp, &store, &sp.player().clone(), at(18, 0), &Recurrence::Daily, 30, None, mins(10)).unwrap();
        assert_eq!(store.load_soft().unwrap().len(), 2);
        sp.set_unreadable(1);
        sp.destroy("2").unwrap();
        prune(&sp, &store, &uuid).unwrap();
        assert_eq!(store.load_soft().unwrap().len(), 2, "one alarm the list could not read may be ours");
        sp.set_unreadable(0);
        prune(&sp, &store, &uuid).unwrap();
        let left = store.load_soft().unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].id, "1");
        // another room's entries are not this room's to judge
        store.save_soft(&soft::with(&left, Soft { id: "77".into(), room: "RINCON_OTHER".into(), to: 30, length: mins(5) })).unwrap();
        prune(&sp, &store, &uuid).unwrap();
        assert_eq!(store.load_soft().unwrap().len(), 2);
    }

    #[test]
    fn an_alarm_on_a_fixed_volume_does_not_climb_and_says_so() {
        let (sp, store) = room();
        sp.edit(|s| s.caps.fixed_volume = true);
        let before = sp.state().volume;
        let (done, lines) = rings(&sp, &store, &on);
        assert!(done.is_none(), "{lines:?}");
        assert!(lines.iter().any(|l| l.contains("volume of Fake Room is fixed")), "{lines:?}");
        assert!(sp.volumes_written().is_empty() && sp.state().volume == before, "nothing was changed");
        assert_eq!(store.note_count(), 0);
        assert_eq!(sp.now_playing().unwrap().state, Play::Playing, "the alarm keeps playing");
    }

    #[test]
    fn the_music_starting_while_an_alarm_rings_brings_it_up_to_the_volume_it_was_made_for() {
        let (sp, store) = room();
        let (done, lines) = rings(&sp, &store, &on);
        let done = done.expect("it climbed");
        assert_eq!(done.ended, fade::Ended::Finished, "{}", done.said);
        assert!(!done.trouble);
        assert_eq!(sp.state().volume, 30);
        assert!(sp.volumes_written().iter().all(|v| (START..=30).contains(v)), "{:?}", sp.volumes_written());
        assert_eq!(sp.now_playing().unwrap().state, Play::Playing, "the alarm keeps playing");
        assert_eq!(store.note_count(), 0);
        assert!(lines.iter().any(|l| l.contains("Fading the volume")), "{lines:?}");
    }

    #[test]
    fn a_volume_that_the_speaker_applies_a_moment_late_still_counts() {
        let (sp, store) = room();
        sp.edit(|s| s.volume = 14);
        let (mut watch, mut lines) = (Watch::default(), Vec::new());
        look(&sp, &store, &mut watch, &on, &mut lines);
        set_state(&sp, Play::Playing);
        // the music is on but the alarm's volume is not applied yet
        assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_none());
        assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_none());
        assert!(sp.volumes_written().is_empty());
        sp.edit(|s| s.volume = START);
        assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_some(), "{lines:?}");
        assert_eq!(sp.state().volume, 30);
    }

    #[test]
    fn a_volume_that_comes_after_the_looks_for_the_start_are_over_still_counts_inside_the_window() {
        let (sp, store) = room();
        sp.edit(|s| s.volume = 14);
        let (mut watch, mut lines) = (Watch::default(), Vec::new());
        look(&sp, &store, &mut watch, &on, &mut lines);
        set_state(&sp, Play::Playing);
        for _ in 0..LOOKS {
            assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_none());
        }
        // the volume reaching the start volume later, inside the alarm's window, is the alarm's: that is a change since the last look
        sp.edit(|s| s.volume = START);
        assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_some(), "{lines:?}");
        assert_eq!(sp.state().volume, 30);
    }

    /// A room at the start volume with a Once alarm at 07:00 that climbs to 30, the clock at the given time, nothing playing.
    fn once_room(h: u8, m: u8) -> (FakeSpeaker, MemStore) {
        let sp = FakeSpeaker::new();
        sp.edit(|s| s.volume = START);
        set_state(&sp, Play::Stopped);
        clock(&sp, h, m);
        let store = MemStore::default();
        add(&sp, &store, &sp.player().clone(), at(7, 0), &Recurrence::Once, 30, None, mins(10)).unwrap();
        (sp, store)
    }

    fn switch(sp: &FakeSpeaker, on: bool) {
        sp.update(&sp.stored_alarms()[0].with_enabled(on)).unwrap();
    }

    #[test]
    fn a_once_alarm_that_goes_from_on_to_off_inside_its_window_has_rung_and_climbs() {
        let (sp, store) = once_room(6, 59);
        let (mut watch, mut lines) = (Watch::default(), Vec::new());
        // sonostune looks while the alarm is on
        assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_none());
        // the Sonos app turns it off as it rings, and the music starts
        switch(&sp, false);
        clock(&sp, 7, 0);
        set_state(&sp, Play::Playing);
        assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_some(), "{lines:?}");
        assert_eq!(sp.state().volume, 30);
    }

    #[test]
    fn a_once_alarm_that_was_off_before_its_time_never_climbs() {
        // off when sonostune first looked
        let (sp, store) = once_room(6, 0);
        switch(&sp, false);
        let (mut watch, mut lines) = (Watch::default(), Vec::new());
        look(&sp, &store, &mut watch, &on, &mut lines);
        clock(&sp, 7, 1);
        set_state(&sp, Play::Playing);
        assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_none());
        assert!(sp.volumes_written().is_empty());
        // on, and turned off by hand long before its time
        let (sp, store) = once_room(6, 0);
        let (mut watch, mut lines) = (Watch::default(), Vec::new());
        look(&sp, &store, &mut watch, &on, &mut lines);
        switch(&sp, false);
        clock(&sp, 6, 30);
        look(&sp, &store, &mut watch, &on, &mut lines);
        clock(&sp, 7, 1);
        set_state(&sp, Play::Playing);
        assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_none(), "{lines:?}");
        assert!(sp.volumes_written().is_empty());
        // a repeating alarm that is off is the person's too
        let (sp, store) = room();
        sp.update(&sp.stored_alarms()[0].with_enabled(false)).unwrap();
        assert!(rings(&sp, &store, &on).0.is_none());
        assert!(sp.volumes_written().is_empty());
    }

    #[test]
    fn an_alarm_climbs_once_a_day_so_music_paused_and_started_again_is_left_alone() {
        let (sp, store) = room();
        let (mut watch, mut lines) = (Watch::default(), Vec::new());
        look(&sp, &store, &mut watch, &on, &mut lines);
        set_state(&sp, Play::Playing);
        assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_some());
        // paused at 07:01, started again at 07:03, and the room is at the start volume once more
        set_state(&sp, Play::Paused);
        look(&sp, &store, &mut watch, &on, &mut lines);
        clock(&sp, 7, 3);
        sp.edit(|s| s.volume = START);
        set_state(&sp, Play::Playing);
        let written = sp.volumes_written().len();
        for _ in 0..=LOOKS {
            assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_none(), "{lines:?}");
        }
        assert_eq!(sp.volumes_written().len(), written, "no second climb");
        // the next day it climbs again
        set_state(&sp, Play::Stopped);
        look(&sp, &store, &mut watch, &on, &mut lines);
        let tomorrow = SpeakerTime::on(SpeakerTime::weekday_at(2, at(7, 1)).date + 1, at(7, 1));
        sp.set_clock(Some(tomorrow));
        set_state(&sp, Play::Playing);
        assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_some(), "{lines:?}");
        assert_eq!(sp.state().volume, 30);
    }

    /// Music playing at 25 in a room whose alarm (07:00, start volume 10) has not rung yet, one look at 06:59.
    fn playing_room(volume: i64) -> (FakeSpeaker, MemStore, Watch) {
        let (sp, store) = room();
        clock(&sp, 6, 59);
        set_state(&sp, Play::Playing);
        sp.edit(|s| s.volume = volume);
        let mut watch = Watch::default();
        assert!(look(&sp, &store, &mut watch, &on, &mut Vec::new()).is_none());
        (sp, store, watch)
    }

    #[test]
    fn an_alarm_that_takes_over_music_that_was_playing_climbs_once() {
        let (sp, store, mut watch) = playing_room(25);
        let mut lines = Vec::new();
        // 07:00: the alarm takes over and sets its volume, and the music never stopped
        clock(&sp, 7, 0);
        sp.edit(|s| s.volume = START);
        assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_some(), "{lines:?}");
        assert_eq!(sp.state().volume, 30);
        // once: another look does nothing, and neither does a pause and a play at the start volume inside the window
        assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_none());
        set_state(&sp, Play::Paused);
        look(&sp, &store, &mut watch, &on, &mut lines);
        clock(&sp, 7, 3);
        sp.edit(|s| s.volume = START);
        set_state(&sp, Play::Playing);
        let written = sp.volumes_written().len();
        for _ in 0..=LOOKS {
            assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_none());
        }
        assert_eq!(sp.volumes_written().len(), written);
    }

    #[test]
    fn an_alarm_that_takes_over_by_what_it_plays_climbs_even_when_the_volume_did_not_change() {
        let (sp, store, mut watch) = playing_room(START);
        let uri = sp.stored_alarms()[0].program_uri.clone();
        let mut lines = Vec::new();
        clock(&sp, 7, 0);
        sp.set_now(NowPlaying { state: Play::Playing, uri, ..Default::default() });
        assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_some(), "{lines:?}");
        assert_eq!(sp.state().volume, 30);
        // music that is something else at the start volume is not an alarm
        let (sp, store, mut watch) = playing_room(START);
        clock(&sp, 7, 0);
        sp.set_now(NowPlaying { state: Play::Playing, uri: "x-file-cifs://nas/song.flac".into(), ..Default::default() });
        assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_none());
    }

    #[test]
    fn music_that_was_already_at_the_start_volume_before_the_window_does_not_climb_and_says_so() {
        let (sp, store, mut watch) = playing_room(START);
        let mut lines = Vec::new();
        clock(&sp, 7, 0);
        assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_none());
        assert!(lines.iter().any(|l| l.contains("could not tell that it rang") && l.contains("left the volume alone")), "{lines:?}");
        assert!(sp.volumes_written().is_empty());
        let said = lines.len();
        assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_none());
        assert_eq!(lines.len(), said, "said once");
        // and the alarm counts as seen: a resume at the start volume inside the window does not climb
        set_state(&sp, Play::Paused);
        look(&sp, &store, &mut watch, &on, &mut lines);
        clock(&sp, 7, 3);
        set_state(&sp, Play::Playing);
        for _ in 0..=LOOKS {
            assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_none());
        }
        assert!(sp.volumes_written().is_empty());
        // music at the start volume with no alarm ringing says nothing
        let (sp, store, mut watch) = playing_room(START);
        clock(&sp, 12, 0);
        let mut lines = Vec::new();
        look(&sp, &store, &mut watch, &on, &mut lines);
        assert!(lines.is_empty(), "{lines:?}");
    }

    #[test]
    fn a_resume_at_the_start_volume_after_an_alarm_that_never_climbed_does_not_climb() {
        // the alarm rang with another sonostune holding the room: the climb could not start
        let (sp, store) = room();
        let held = store.lock_auto(&sp.player().uuid).unwrap().got().unwrap();
        let (mut watch, mut lines) = (Watch::default(), Vec::new());
        look(&sp, &store, &mut watch, &on, &mut lines);
        set_state(&sp, Play::Playing);
        assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_none());
        drop(held);
        // paused and played again at the start volume, inside the window
        set_state(&sp, Play::Paused);
        look(&sp, &store, &mut watch, &on, &mut lines);
        clock(&sp, 7, 3);
        set_state(&sp, Play::Playing);
        for _ in 0..=LOOKS {
            assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_none());
        }
        assert!(sp.volumes_written().is_empty());
    }

    #[test]
    fn the_looks_are_far_apart_until_an_alarm_is_close_and_quick_while_it_is() {
        let (fast, slow) = (Duration::from_secs(5), Duration::from_secs(30));
        assert_eq!(look_after(None, fast, slow), slow, "no alarm will ring");
        assert_eq!(look_after(Some(600), fast, slow), slow);
        assert_eq!(look_after(Some(0), fast, slow), fast, "it rings");
        assert_eq!(look_after(Some(NEAR_MINUTES), fast, slow), fast);
        assert_eq!(look_after(Some(NEAR_MINUTES + 1), fast, slow), fast, "the minutes may be a minute too many");
        // far off, but never past the point where the quick looks begin
        assert_eq!(look_after(Some(NEAR_MINUTES + 2), fast, slow), Duration::from_secs(60).min(slow));
        let longer = Duration::from_secs(600);
        assert_eq!(look_after(Some(NEAR_MINUTES + 2), fast, longer), Duration::from_secs(60), "one minute until the quick looks");
        assert_eq!(look_after(Some(NEAR_MINUTES + 4), fast, longer), Duration::from_secs(180));
        // a pace that is already slower than the slow one is not made quicker than it asked
        assert_eq!(look_after(None, Duration::from_secs(90), slow), slow);
        assert_eq!(look_after(Some(1), Duration::from_secs(90), slow), Duration::from_secs(90));
    }

    #[test]
    fn a_room_waits_long_when_the_alarm_is_hours_away_and_does_not_ask_for_the_volume() {
        let (sp, store) = room();
        let (fast, slow) = (Duration::from_secs(5), Duration::from_secs(30));
        let mut watch = Watch::default();
        let mut lines = Vec::new();
        clock(&sp, 3, 0);
        sp.edit(|s| s.volume = 77);
        look(&sp, &store, &mut watch, &on, &mut lines);
        assert_eq!(watch.next_look(fast, slow), slow, "the alarm is at seven");
        assert_eq!(watch.volume, None, "the volume is not asked for yet");
        // nothing to watch in a room without a soft alarm
        let (other, store2) = (FakeSpeaker::new(), MemStore::default());
        let mut idle = Watch::default();
        look(&other, &store2, &mut idle, &on, &mut lines);
        assert_eq!(idle.next_look(fast, slow), slow);
        // three minutes before: quick, and the volume is asked
        clock(&sp, 6, 58);
        look(&sp, &store, &mut watch, &on, &mut lines);
        assert_eq!(watch.next_look(fast, slow), fast);
        assert_eq!(watch.volume, Some(77));
        // the speaker can't be asked: quick, so the alarm is not missed when it comes back
        sp.set_clock(None);
        look(&sp, &store, &mut watch, &on, &mut lines);
        assert_eq!(watch.next_look(fast, slow), fast);
    }

    #[test]
    fn a_soft_alarm_that_someone_gave_another_volume_does_not_keep_the_looks_quick() {
        let (sp, store) = room();
        let (fast, slow) = (Duration::from_secs(5), Duration::from_secs(30));
        let mut watch = Watch::default();
        let mut lines = Vec::new();
        clock(&sp, 6, 59);
        sp.edit_alarms(|list| list.iter_mut().for_each(|a| a.volume = "40".into()));
        look(&sp, &store, &mut watch, &on, &mut lines);
        assert_eq!(watch.next_look(fast, slow), slow, "it is the person's alarm now");
    }

    #[test]
    fn a_climb_that_could_not_get_the_room_tries_once_more_when_it_is_free() {
        let (sp, store) = room();
        let held = store.lock_auto(&sp.player().uuid).unwrap().got().unwrap();
        let (mut watch, mut lines) = (Watch::default(), Vec::new());
        look(&sp, &store, &mut watch, &on, &mut lines);
        set_state(&sp, Play::Playing);
        assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_none());
        assert_eq!(lines.len(), 1, "said: {lines:?}");
        drop(held);
        // the music plays on, nothing is paused: after a few looks it climbs
        let mut done = None;
        for _ in 0..(RETRY_LOOKS + LOOKS + 2) {
            done = look(&sp, &store, &mut watch, &on, &mut lines);
            if done.is_some() {
                break;
            }
        }
        assert!(done.is_some(), "{lines:?}");
        assert!(!sp.volumes_written().is_empty());
    }

    #[test]
    fn a_climb_that_never_gets_the_room_is_tried_once_more_and_not_a_third_time_and_says_nothing_more() {
        let (sp, store) = room();
        store.foreign.lock().unwrap().push(sp.player().uuid.clone());
        let (mut watch, mut lines) = (Watch::default(), Vec::new());
        look(&sp, &store, &mut watch, &on, &mut lines);
        set_state(&sp, Play::Playing);
        for _ in 0..40 {
            assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_none());
        }
        assert_eq!(lines.len(), 1, "said once: {lines:?}");
        assert_eq!(watch.retried.len(), 1);
        assert!(watch.retry.is_none() && watch.is_done(&watch.retried[0].0, watch.retried[0].1), "no third try");
        assert!(sp.volumes_written().is_empty());
    }

    #[test]
    fn a_climb_waiting_for_its_second_try_is_forgotten_when_the_music_stops() {
        let (sp, store) = room();
        store.foreign.lock().unwrap().push(sp.player().uuid.clone());
        let (mut watch, mut lines) = (Watch::default(), Vec::new());
        look(&sp, &store, &mut watch, &on, &mut lines);
        set_state(&sp, Play::Playing);
        look(&sp, &store, &mut watch, &on, &mut lines);
        assert!(watch.retry.is_some());
        set_state(&sp, Play::Paused);
        look(&sp, &store, &mut watch, &on, &mut lines);
        assert!(watch.retry.is_none());
    }

    #[test]
    fn a_climb_that_could_not_start_says_the_real_reason_and_nothing_about_music_that_was_playing() {
        let (sp, store, mut watch) = playing_room(25);
        store.foreign.lock().unwrap().push(sp.player().uuid.clone()); // another sonostune holds the room and never makes room
        let mut lines = Vec::new();
        clock(&sp, 7, 0);
        sp.edit(|s| s.volume = START);
        for _ in 0..3 {
            assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_none());
        }
        assert_eq!(lines.len(), 1, "said once: {lines:?}");
        assert!(lines[0].contains("was not brought up") && lines[0].contains("Another sonostune"), "{lines:?}");
        assert!(!lines.iter().any(|l| l.contains("could not tell")), "{lines:?}");
        assert!(sp.volumes_written().is_empty());
    }

    #[test]
    fn music_resumed_at_night_is_never_taken_for_an_alarm_even_at_the_start_volume() {
        for (h, m) in [(23, 30), (7, 6), (6, 59)] {
            let (sp, store) = room();
            clock(&sp, h, m);
            let (done, lines) = rings(&sp, &store, &on);
            assert!(done.is_none(), "{h}:{m}");
            assert!(lines.is_empty(), "outside the window is not worth a line: {lines:?}");
            assert!(sp.volumes_written().is_empty());
        }
        // the last minute of the window still counts
        let (sp, store) = room();
        clock(&sp, 7, 5);
        assert!(rings(&sp, &store, &on).0.is_some());
        // and the day counts: a weekday alarm does not ring on a Saturday
        let sp = FakeSpeaker::new();
        sp.edit(|s| s.volume = START);
        set_state(&sp, Play::Stopped);
        sp.set_clock(Some(SpeakerTime::weekday_at(6, at(7, 1))));
        let store = MemStore::default();
        add(&sp, &store, &sp.player().clone(), at(7, 0), &Recurrence::Weekdays, 30, None, mins(10)).unwrap();
        assert!(rings(&sp, &store, &on).0.is_none());
    }

    #[test]
    fn with_two_soft_alarms_the_one_that_is_ringing_is_brought_up() {
        let sp = FakeSpeaker::new();
        set_state(&sp, Play::Stopped);
        let store = MemStore::default();
        // a morning alarm that climbs to 30 (starts at 10) and an evening one that climbs to 60 (starts at 20)
        add(&sp, &store, &sp.player().clone(), at(7, 0), &Recurrence::Daily, 30, None, mins(10)).unwrap();
        add(&sp, &store, &sp.player().clone(), at(18, 0), &Recurrence::Daily, 60, None, mins(10)).unwrap();
        sp.edit(|s| s.volume = 20);
        clock(&sp, 18, 2);
        assert!(rings(&sp, &store, &on).0.is_some());
        assert_eq!(sp.state().volume, 60, "the evening alarm's target");
        // in the morning, at the morning alarm's start volume
        sp.edit(|s| s.volume = 10);
        set_state(&sp, Play::Stopped);
        clock(&sp, 7, 2);
        assert!(rings(&sp, &store, &on).0.is_some());
        assert_eq!(sp.state().volume, 30, "the morning alarm's target");
        // the evening alarm's volume at the morning time is no match
        sp.edit(|s| s.volume = 20);
        set_state(&sp, Play::Stopped);
        let (done, _) = rings(&sp, &store, &on);
        assert!(done.is_none());
        assert_eq!(sp.state().volume, 20);
    }

    #[test]
    fn two_alarms_ringing_together_bring_up_the_one_that_started_last() {
        let sp = FakeSpeaker::new();
        set_state(&sp, Play::Stopped);
        let store = MemStore::default();
        add(&sp, &store, &sp.player().clone(), at(7, 0), &Recurrence::Daily, 30, None, mins(10)).unwrap();
        add(&sp, &store, &sp.player().clone(), at(7, 2), &Recurrence::Daily, 30, None, mins(20)).unwrap();
        sp.edit(|s| s.volume = START);
        clock(&sp, 7, 3);
        let (done, lines) = rings(&sp, &store, &on);
        assert!(done.is_some());
        assert!(lines.iter().any(|l| l.contains("over 20 min")), "the later alarm's length: {lines:?}");
    }

    #[test]
    fn it_climbs_once_for_one_alarm_not_again_while_the_music_goes_on() {
        let (sp, store) = room();
        let (mut watch, mut lines) = (Watch::default(), Vec::new());
        look(&sp, &store, &mut watch, &on, &mut lines);
        set_state(&sp, Play::Playing);
        assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_some());
        // the person turns it down to the start volume again, and the music is still going: no second climb
        sp.edit(|s| s.volume = START);
        let before = sp.volumes_written().len();
        assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_none());
        assert_eq!(sp.volumes_written().len(), before);
    }

    #[test]
    fn music_that_already_plays_when_the_watch_starts_is_not_taken_for_an_alarm() {
        let (sp, store) = room();
        set_state(&sp, Play::Playing);
        let (mut watch, mut lines) = (Watch::default(), Vec::new());
        assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_none());
        assert!(sp.volumes_written().is_empty());
    }

    #[test]
    fn a_busy_speaker_is_not_a_start_and_is_not_started_by_us() {
        let (sp, store) = room();
        let (mut watch, mut lines) = (Watch::default(), Vec::new());
        look(&sp, &store, &mut watch, &on, &mut lines);
        set_state(&sp, Play::Busy);
        assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_none());
        assert!(sp.volumes_written().is_empty() && !sp.actions().iter().any(|a| a == "play"));
        // it says playing a moment later: that is the start
        set_state(&sp, Play::Playing);
        assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_some());
        assert_eq!(sp.state().volume, 30);
    }

    #[test]
    fn stopping_the_climb_leaves_the_volume_where_it_got_to() {
        let (sp, store) = room();
        let (done, _) = rings(&sp, &store, &|n| n < 5);
        let done = done.unwrap();
        assert_eq!(done.ended, fade::Ended::Stopped);
        let v = sp.state().volume;
        assert!((START + 1..30).contains(&v), "{v}");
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
        assert_eq!(sp.state().volume, 12, "a climb that was killed is never put back down to the start volume");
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
    fn an_alarm_given_another_volume_or_removed_or_in_another_room_is_left_alone() {
        // given another volume in the Sonos app
        let (sp, store) = room();
        let a = Alarm { volume: "25".into(), ..sp.stored_alarms()[0].clone() };
        sp.update(&a).unwrap();
        assert!(rings(&sp, &store, &on).0.is_none());
        // removed
        let (sp, store) = room();
        sp.destroy(&sp.stored_alarms()[0].id).unwrap();
        assert!(rings(&sp, &store, &on).0.is_none());
        assert!(store.load_soft().unwrap().is_empty(), "and forgotten");
        // the room is at another volume than the start one: somebody turned it
        let (sp, store) = room();
        sp.edit(|s| s.volume = 40);
        assert!(rings(&sp, &store, &on).0.is_none());
        // the alarm is another room's
        let (sp, store) = room();
        let a = Alarm { room_uuid: "RINCON_OTHER".into(), ..sp.stored_alarms()[0].clone() };
        sp.update(&a).unwrap();
        assert!(rings(&sp, &store, &on).0.is_none());
    }

    #[test]
    fn a_loop_that_holds_the_room_makes_room_for_the_climb() {
        use crate::app::auto::{Channel, Handle};
        use crate::app::live::Pace;
        let (sp, store) = room();
        let (sp, store) = (std::sync::Arc::new(sp), std::sync::Arc::new(store));
        crate::app::ceiling::set(&*sp, &*store, Some(90), crate::app::ceiling::Via::Window).unwrap();
        let (_tx, rx) = std::sync::mpsc::channel();
        let looping = Handle::start_ceilings(sp.clone(), store.clone(), Box::new(Channel::new(rx, Pace::default())), Box::new(|_| {}), None);
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !store.lock_held(&sp.player().uuid) && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let (done, lines) = rings(&sp, &store, &on);
        assert!(done.is_some(), "the alarm climbed: {lines:?}");
        assert!(!lines.iter().any(|l| l.contains("was not brought up")), "{lines:?}");
        looping.finish();
    }

    #[test]
    fn another_sonostune_holding_the_room_means_no_climb_and_a_line_that_says_so() {
        let (sp, store) = room();
        store.foreign.lock().unwrap().push(sp.player().uuid.clone()); // another sonostune holds the room and never makes room
        let (done, lines) = rings(&sp, &store, &on);
        assert!(done.is_none());
        assert!(lines.iter().any(|l| l.contains("was not brought up") && l.contains("Another sonostune")), "{lines:?}");
        assert!(sp.volumes_written().is_empty());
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

    #[test]
    fn a_speaker_that_does_not_answer_about_its_alarms_or_its_clock_is_said_not_silent() {
        // the alarms can't be asked
        let (sp, store) = room();
        sp.refuse_alarms(true);
        let (done, lines) = rings(&sp, &store, &on);
        assert!(done.is_none());
        assert!(lines.iter().any(|l| l.contains("Couldn't ask the speaker")), "{lines:?}");
        assert!(sp.volumes_written().is_empty());
        // it gives no clock
        let (sp, store) = room();
        sp.set_clock(None);
        let (done, lines) = rings(&sp, &store, &on);
        assert!(done.is_none());
        assert!(lines.iter().any(|l| l.contains("did not say what time it is")), "{lines:?}");
        assert!(sp.volumes_written().is_empty());
        // the room's volume can't be read
        let (sp, store) = room();
        let mut watch = Watch::default();
        let mut lines = Vec::new();
        look(&sp, &store, &mut watch, &on, &mut lines);
        set_state(&sp, Play::Playing);
        // once for the look's own reading, once for the alarm's
        sp.fail_next_volume_reads(2);
        assert!(look(&sp, &store, &mut watch, &on, &mut lines).is_none());
        assert!(lines.iter().any(|l| l.contains("Couldn't ask the speaker")), "{lines:?}");
    }
}
