//! Putting the speaker back after a run that was killed. Anything that changes a speaker to do its
//! job (a measurement, automatic profiles) keeps a note of what the speaker had and what it set it to,
//! and takes the note away when everything is back. A note still there at the next start means the
//! run died. We then put back only what still looks like ours: a setting that has another value than
//! the one we set was changed since, and is left alone and reported. A note older than a day is only
//! reported, and a group is only put back from a note younger than an hour.
//!
//! Every message here comes from the language file (`i18n/`), so it can be translated. Whether the speaker
//! is not back is never read from the words: it is the variant ([Recovery::Pending], [Looked::Stuck],
//! [Told::Stuck]).

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::announce::put_source_back;
use super::ports::{aside_lock, job_slot, locked, stale_slot, BrokenNote, Identity, LockOutcome, NotKept, Speaker, Store};
use super::rulegroup::{self, Undone};
use super::retry::retry;
use crate::domain::left::{Left, Why};
use crate::domain::note::{plan_announce, plan_sound, Announce, Back, Job, Note, STALE_AFTER};
use crate::domain::now::clean_text;
use crate::domain::player::source_label;
use crate::domain::{Media, Player, Setting, Sound, Value};
use crate::i18n::{list_and, msg};
use crate::R;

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

/// What looking for a note at the start of a command found.
#[derive(Debug, PartialEq, Eq)]
pub enum Looked {
    /// No note, or nothing in it that needed saying.
    Nothing,
    /// A message for the person.
    Said(String),
    /// A message for the person: the speaker is not back, and nothing new may change this room until it is sorted out.
    Stuck(String),
    /// A note is there, and another sonostune holds the room's lock: it is that one's note.
    Busy,
    /// A note is there, and taking the room's lock failed. The text says what to do.
    LockFailed(String),
}

/// A line the automatic loop tells the person. A speaker that is not back is a problem, not news, and
/// the type says so: nobody reads that from the words, which differ by language.
#[derive(Debug, PartialEq, Eq)]
pub enum Told {
    News(String),
    Stuck(String),
}

impl Told {
    /// The words for the person.
    pub fn text(&self) -> &str {
        match self {
            Told::News(t) | Told::Stuck(t) => t,
        }
    }

    /// For a window that shows news and problems differently: a problem is the error side.
    pub fn into_result(self) -> Result<String, String> {
        match self {
            Told::News(t) => Ok(t),
            Told::Stuck(t) => Err(t),
        }
    }
}

impl std::fmt::Display for Told {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.text())
    }
}

/// Seconds since 1970, for the time on a note.
pub fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Said when a note can't be kept.
pub fn no_note(why: &str) -> String {
    msg!("recover-no-note", why = why)
}

/// Said when a note can't be kept and the job would change the speaker: it does not start.
pub fn refuse_no_note(why: &str) -> String {
    msg!("recover-refuse-no-note", why = why)
}

/// Is the note of this room the profile of a clock rule that is on right now (the phone keeps it on for hours, and
/// keeps no lock meanwhile)? A job that changes the speaker must not start then: a room has one note, so the job would
/// have to put the rule's profile back first, and the speaker would be left without it. Says so; nothing is changed.
/// A note older than `STALE_AFTER`, or a rule whose time is over (the phone has not put it back yet), is not held any
/// more: `recover_locked` deals with it.
/// A clock file that can't be read counts as held: we can't tell, and nothing is started on a guess.
pub fn held_by_clock(sp: &dyn Speaker, store: &dyn Store) -> Option<String> {
    held_by_clock_room(store, &sp.player().uuid, &sp.player().room)
}

/// [held_by_clock] for a room that is only known by its id and name (the other room of a move).
pub fn held_by_clock_room(store: &dyn Store, uuid: &str, room: &str) -> Option<String> {
    let room = clean_text(room);
    let file = match store.load_clock() {
        Ok(f) => f,
        Err(e) => return Some(msg!("recover-clock-unreadable", room = room.as_str(), why = e.to_string())),
    };
    // a rule whose time is over and that the phone did not put back is put back by `recover_locked`, like a dead run's
    file.holding.filter(|h| h.room == uuid && h.until > unix_now())?;
    match store.load_note(uuid) {
        Ok(Some(note)) if matches!(note.job, Job::Auto { .. }) && note.age(unix_now()).is_ok_and(|a| a <= STALE_AFTER) => Some(msg!("recover-clock-holds", room = room.as_str())),
        _ => None,
    }
}

/// Whole messages, one after the other.
fn together(parts: impl IntoIterator<Item = String>) -> String {
    parts.into_iter().collect::<Vec<_>>().join(" ")
}

/// A message about a speaker that is not back: what happened, then how to get out of it.
fn stuck(store: &dyn Store, uuid: &str, room: &str, what_happened: Vec<String>) -> String {
    together(std::iter::once(msg!("recover-stuck")).chain(what_happened).chain(std::iter::once(way_out(store, uuid, room))))
}

/// How to get out of a note that keeps the room stuck. Deleting the file comes first: it works when the speaker is off.
/// The command is made here and handed to the message as it is: a translation can't change it.
fn way_out(store: &dyn Store, uuid: &str, room: &str) -> String {
    let command = format!("sonostune recover --forget {}", super::regroup::option("--room", room));
    // `uuid` may be the key of the job's slot: both slots are named when both have a note, and `--forget` clears both
    let base = uuid.strip_suffix("-job").unwrap_or(uuid);
    let there = |key: &str| !matches!(store.load_note(key), Ok(None));
    let files: Vec<String> = [base.to_string(), job_slot(base)].iter().filter(|k| *k == uuid || there(k)).filter_map(|k| store.note_file(k)).collect();
    match files.as_slice() {
        [] => msg!("recover-way-out-command", command = command),
        [file] => msg!("recover-way-out-file", file = file.as_str(), command = command),
        [file, other, ..] => msg!("recover-way-out-files", file = file.as_str(), other = other.as_str(), command = command),
    }
}

/// Take the note away. When that fails, a sentence that says so and where the file is, never "removed".
fn clear(store: &dyn Store, uuid: &str) -> Option<String> {
    let e = store.clear_note(uuid).err()?;
    Some(match store.note_file(uuid) {
        Some(file) => msg!("recover-note-stays-file", why = e.to_string(), file = file),
        None => msg!("recover-note-stays", why = e.to_string()),
    })
}

/// "3 hours", "2 days".
pub fn ago(secs: u64) -> String {
    let (hours, days) = (secs / 3600, secs / 86_400);
    if days >= 2 {
        msg!("recover-age-days", count = days)
    } else if hours >= 2 {
        msg!("recover-age-hours", count = hours)
    } else {
        msg!("recover-age-minutes", count = (secs / 60).max(1))
    }
}

/// At the start of a command or the window: look for a note of a run that died. Only when this
/// sonostune can take the room's lock: a note that another sonostune is still working on is not stale.
/// The message goes to the person, when there is one.
pub fn recover(sp: &dyn Speaker, store: &dyn Store) -> Looked {
    let uuid = &sp.player().uuid;
    if matches!(store.load_note(uuid), Ok(None)) && matches!(store.load_note(&job_slot(uuid)), Ok(None)) {
        return Looked::Nothing;
    }
    let _lock = match store.lock_auto(uuid) {
        Ok(LockOutcome::Got(lock)) => lock,
        Ok(_) => return Looked::Busy,
        Err(e) => {
            let room = clean_text(&sp.player().room);
            return Looked::LockFailed(together([msg!("recover-lock-failed", room = room.as_str(), why = e.to_string()), way_out(store, uuid, &room)]));
        }
    };
    match recover_locked(sp, store) {
        Recovery::Nothing | Recovery::Done(None) => Looked::Nothing,
        Recovery::Done(Some(m)) => Looked::Said(m),
        Recovery::Pending(m) => Looked::Stuck(m),
    }
}

thread_local! {
    /// Set while the background service looks for a note: what it can't put back is kept for a person (`domain::left`),
    /// because nobody reads what the service says. A command or the window says it to the person itself.
    static NOTING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// [recover_locked] for the background service: what a note says and could not be put back is also kept for a person.
pub fn recover_noting(sp: &dyn Speaker, store: &dyn Store) -> Recovery {
    // reset on every way out, a panic too
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            NOTING.with(|n| n.set(false));
        }
    }
    NOTING.with(|n| n.set(true));
    let _reset = Reset;
    recover_locked(sp, store)
}

/// Keep it for a person, when this is the service. False when it could not be kept: the caller then leaves the note where it
/// is, so what happened is found again at the next look and nobody is left without the message.
fn keep_for_person(store: &dyn Store, left: Left) -> Result<(), NotKept> {
    if NOTING.with(|n| n.get()) { store.add_left(&left) } else { Ok(()) }
}

/// The note this entry is about is gone for good (only when it really was deleted): remember it no more.
fn forget_entered(store: &dyn Store, entry: &Left) {
    if NOTING.with(|n| n.get()) {
        store.forget_left(entry);
    }
}

/// Enter the message of a note that waits aside (see `recover_slot`), and take the note away once it is kept. Needs not the
/// speaker: nothing is ever put back from it. It holds the room's short aside lock (`aside_lock`) from the read to the clear,
/// so no other note can be set aside in between and then be removed in its place. It does not take the room's own lock, because
/// a running loop holds that for as long as it lives. The order of locks, everywhere: the room's lock, then the aside lock,
/// then the list's lock (inside `add_left`). When the aside lock can't be got, nothing is entered or removed and the service
/// tries again in 30 seconds. The lock is a file lock, so a process that dies lets go of it.
/// A note that is damaged is told as a note that could not be read.
pub fn deliver_aside(store: &dyn Store, room: &str, name: &str) {
    let key = stale_slot(room);
    locked(store, &aside_lock(room), || {
        let entry = match store.load_note(&key) {
            Ok(None) => return,
            Ok(Some(note)) => {
                let age = note.age(unix_now()).unwrap_or(STALE_AFTER);
                Left::new(room, &clean_text(&note.name), Why::TooOld, unix_now(), age, &note.held()).of_note(note.since.max(1))
            }
            Err(e) if e.downcast_ref::<BrokenNote>().is_some() => Left::new(room, &clean_text(name), Why::Unusable, unix_now(), 0, "").of_note(1),
            // can't be read right now: it stays and is tried again
            Err(_) => return,
        };
        if store.add_left(&entry).is_ok() && store.clear_note(&key).is_ok() {
            store.forget_left(&entry);
        }
    });
}

/// What a recovery says when the message for the person could not be kept: the note stays and it is tried again. A list that
/// is only busy and one that can't be written say different things, because what to do is different.
fn not_kept(store: &dyn Store, uuid: &str, room: &str, why: NotKept) -> Recovery {
    let said = match why {
        NotKept::Busy => msg!("recover-left-busy", room = room),
        NotKept::CantWrite => msg!("recover-left-not-kept", room = room),
    };
    Recovery::Pending(stuck(store, uuid, room, vec![said]))
}

/// Like [recover], for a caller that holds the room's lock already. A room has two note slots: the one of a job that
/// worked on a room a loop lent it, and the room's own. The job's comes first: what the job changed goes back, and
/// then what the loop switched.
pub fn recover_locked(sp: &dyn Speaker, store: &dyn Store) -> Recovery {
    let uuid = sp.player().uuid.clone();
    // a live loop that lent its room to a job waits for it: its note is its own, never a dead run's, even when the lock
    // was free for a moment and this sonostune took it
    if store.room_lent(&uuid) {
        return recover_jobs(sp, store);
    }
    let job = recover_slot(sp, store, &job_slot(&uuid));
    if matches!(job, Recovery::Pending(_)) {
        return job;
    }
    after(job, recover_slot(sp, store, &uuid))
}

/// For a job that got its room from a loop that waits for it: the note in the room's own slot is that loop's and is
/// left alone, unless it is a job's (then it is a dead job's). The job's own slot is always a dead job's.
pub fn recover_for_job(sp: &dyn Speaker, store: &dyn Store, lent: bool) -> Recovery {
    if lent { recover_jobs(sp, store) } else { recover_locked(sp, store) }
}

/// What a dead job left, and nothing of a loop's: the job's own slot, and a job's note in the room's own slot.
pub fn recover_jobs(sp: &dyn Speaker, store: &dyn Store) -> Recovery {
    let uuid = sp.player().uuid.clone();
    let job = recover_slot(sp, store, &job_slot(&uuid));
    if matches!(job, Recovery::Pending(_)) {
        return job;
    }
    let main_is_a_job = matches!(store.load_note(&uuid), Ok(Some(n)) if !matches!(n.job, Job::Auto { .. }));
    if main_is_a_job { after(job, recover_slot(sp, store, &uuid)) } else { job }
}

/// Two recoveries one after the other: what the first said, then what the second did.
fn after(first: Recovery, second: Recovery) -> Recovery {
    let join = |a: Option<String>, b: Option<String>| match (a, b) {
        (Some(a), Some(b)) => Some(format!("{a} {b}")),
        (a, b) => a.or(b),
    };
    match (first, second) {
        (Recovery::Nothing, b) => b,
        (a, Recovery::Nothing) => a,
        (Recovery::Done(a), Recovery::Done(b)) => Recovery::Done(join(a, b)),
        (Recovery::Done(a), Recovery::Pending(b)) => Recovery::Pending(join(a, Some(b)).unwrap_or_default()),
        (pending, _) => pending,
    }
}

/// One slot: the note kept under `key`.
fn recover_slot(sp: &dyn Speaker, store: &dyn Store, key: &str) -> Recovery {
    let uuid = key.to_string();
    let room = clean_text(&sp.player().room);
    let unusable = |store: &dyn Store, why: &str| {
        // kept for a person first, then the note goes: a kill in between gives the message twice, never not at all. A note of
        // which nothing can be read has no date: it counts as one note, so a note that can't be removed is not entered again
        let entry = Left::new(&uuid, &room, Why::Unusable, unix_now(), 0, "").of_note(1);
        if let Err(why) = keep_for_person(store, entry.clone()) {
            return not_kept(store, &uuid, &room, why);
        }
        let stays = clear(store, &uuid);
        if stays.is_none() {
            forget_entered(store, &entry);
        }
        let said = match stays {
            None => msg!("recover-unusable", room = room.as_str(), why = why),
            Some(_) => msg!("recover-unusable-kept", room = room.as_str(), why = why),
        };
        Recovery::Done(Some(together(std::iter::once(said).chain(stays))))
    };
    let note = match store.load_note(&uuid) {
        Ok(None) => return Recovery::Nothing,
        Ok(Some(n)) => n,
        // never applied blindly: said, and taken away
        Err(e) if e.downcast_ref::<BrokenNote>().is_some() => return unusable(store, &e.to_string()),
        // the file can't be read right now: the note may be fine, so it stays
        Err(e) => return Recovery::Pending(stuck(store, &uuid, &room, vec![msg!("recover-unreadable", room = room.as_str(), why = e.to_string())])),
    };
    let age = match note.age(unix_now()) {
        Ok(a) => a,
        Err(why) => return unusable(store, &why),
    };
    if age > STALE_AFTER {
        // too long ago to know what is ours: told what it held, and nothing is written
        // the same order: kept first, then the note goes. The note's own date makes it one entry however often it is found
        let entry = Left::new(&uuid, &room, Why::TooOld, unix_now(), age, &note.held()).of_note(note.since.max(1));
        if let Err(why) = keep_for_person(store, entry.clone()) {
            // the list can't take the message now: the note moves aside, so the room is free for its loops, and the service
            // keeps trying to enter the message from there. Only a note that can't be moved stays and holds the room.
            // One place aside per room: when it is taken (by a note, a damaged one too), this note stays and the room waits, so
            // no message is replaced. The room's lock is held here, and the aside lock too, so the service can't read the slot
            // and clear it after this note was put there (lock order: room, aside, list). No aside lock: the note stays.
            let base = uuid.strip_suffix("-job").unwrap_or(&uuid);
            let aside = Note { room: stale_slot(base), ..note.clone() };
            let moved = locked(store, &aside_lock(base), || {
                matches!(store.load_note(&aside.room), Ok(None)) && store.save_note(&aside).is_ok() && store.clear_note(&uuid).is_ok()
            });
            if moved == Some(true) {
                return Recovery::Done(None);
            }
            return not_kept(store, &uuid, &room, why);
        }
        let stays = clear(store, &uuid);
        if stays.is_none() {
            forget_entered(store, &entry);
        }
        let (room, age, held) = (room.as_str(), ago(age), note.held().to_string());
        let said = match stays {
            None => msg!("recover-too-old", room = room, age = age, held = held),
            Some(_) => msg!("recover-too-old-kept", room = room, age = age, held = held),
        };
        return Recovery::Done(Some(together(std::iter::once(said).chain(stays))));
    }
    // the address may belong to another speaker now: nothing is read or written there, and the note stays
    if sp.identity() == Identity::Other {
        let command = "sonostune rooms";
        return Recovery::Pending(stuck(store, &uuid, &room, vec![msg!("recover-other-speaker", room = room.as_str(), command = command)]));
    }
    let (st, media) = match (sp.read(), sp.media()) {
        (Ok(st), Ok(m)) => (st, m),
        _ => return Recovery::Pending(stuck(store, &uuid, &room, vec![msg!("recover-unreachable", room = room.as_str())])),
    };
    // a ceiling set since the note was made holds a saved volume down too. A ceiling that can't be read does not stop
    // the speaker being put back: that matters more here.
    let ceiling = super::ceiling::standing(store, &uuid);
    let limit = ceiling.as_ref().ok().copied().flatten();
    // what a rule grouped and could not be put back: the note keeps only that, so the next try starts from there
    let mut left_group = None;
    let mut left_played = None;
    // the settings of a rule's note that are still open: not read, not written, or kept where they are on purpose
    let mut open: Vec<Setting> = Vec::new();
    let done = match &note.job {
        Job::Auto { before, wrote, group, played } => {
            let mut plan = plan_sound(before, wrote, &st);
            // what the plan would write, before the music or the ceiling holds the volume back
            let wanted: Vec<Setting> = plan.write.iter().map(|&(s, _)| s).collect();
            // the music a rule started is paused first, when it is still that, so the volume does not go back up under it.
            // When it can't be paused the volume stays where it is.
            let music = played.as_ref().map(|d| super::ruleplay::pause_if_ours(sp, d));
            if matches!(music, Some(Err(_)) | Some(Ok(super::ruleplay::Paused::Theirs))) {
                plan.write.retain(|(s, _)| *s != Setting::Volume);
            }
            // the volume from before comes back, but never above the room's ceiling (the same as the loop's own going back).
            // When the ceilings can't be read the volume is left where it is, and we say so.
            let mut info = Vec::new();
            if plan.write.iter().any(|(s, _)| *s == Setting::Volume) {
                match super::ceiling::standing(store, &uuid) {
                    Ok(own) => super::ceiling::cap_sound(&mut plan.write, own),
                    Err(e) => {
                        plan.write.retain(|(s, _)| *s != Setting::Volume);
                        info.push(msg!("auto-volume-kept", why = e.to_string()));
                    }
                }
            }
            if !plan.write.is_empty() {
                // like the loop's own going back: undo then goes back to the sound we found
                let _ = store.save_undo(&sp.player().uuid, &st.sound());
            }
            let mut failed: Sound = Vec::new();
            let mut restored: Vec<String> = Vec::new();
            for &(s, v) in &plan.write {
                match retry(|| sp.write(s, v)) {
                    Ok(()) => restored.push(describe(s, v)),
                    Err(_) => failed.push((s, v)),
                }
            }
            // Still open: a setting that was not read, one that failed to write, and the volume when it was held back (the
            // music would not pause, or the ceiling could not be read). What went back is not open: the note no longer holds
            // it, so a later start never writes it again, not even when the person has set it to the value we had set.
            open = plan.unread.clone();
            open.extend(wanted.iter().copied().filter(|s| !plan.write.iter().any(|(w, _)| w == s) || failed.iter().any(|(f, _)| f == s)));
            let mut theirs: Vec<String> = plan.theirs.iter().map(|(s, v)| msg!("recover-now", setting = s.name(), value = v.shown())).collect();
            let mut failed: Vec<String> = failed.iter().map(|&(s, v)| describe(s, v)).collect();
            // a setting that could not be read is not known to be back: the note stays and the next start tries again
            let mut by_hand: Vec<String> = plan.unread.iter().map(|s| msg!("recover-unread", name = s.name())).collect();
            match music {
                Some(Ok(super::ruleplay::Paused::Done)) => restored.push(msg!("recover-item-pause")),
                Some(Ok(super::ruleplay::Paused::Theirs)) => {
                    theirs.push(msg!("recover-item-music"));
                    info.push(msg!("auto-play-volume-stays"));
                }
                Some(Err(_)) => {
                    failed.push(msg!("recover-item-pause"));
                    left_played = played.clone();
                }
                Some(Ok(super::ruleplay::Paused::Nothing)) | None => {}
            }
            // the group a rule made goes last, like the end of a measurement; it is taken apart only while it is still ours
            if let Some(g) = group {
                match unconfirmed_players(sp, &group_players(g)) {
                    Some(gone) => {
                        let hint = rulegroup::by_hand(sp, g);
                        theirs.push(match gone {
                            Gone::Replaced(other) => msg!("recover-group-other", room = room.as_str(), other = other, hint = hint),
                            Gone::Silent(other) => msg!("recover-group-silent", room = room.as_str(), other = other, hint = hint),
                        });
                    }
                    None => match rulegroup::undo(sp, g, true) {
                        Undone::Done => restored.push(msg!("recover-item-group")),
                        Undone::Nothing => {}
                        Undone::Theirs(mates) if mates.is_empty() => theirs.push(msg!("note-theirs-alone")),
                        Undone::Theirs(mates) => theirs.push(msg!("note-theirs-grouped", rooms = list_and(&mates))),
                        Undone::Stuck { left, hand } => {
                            failed.push(msg!("recover-item-group"));
                            by_hand.push(hand);
                            left_group = Some(left);
                        }
                    },
                }
            }
            Outcome { what: What::Auto, restored, theirs, failed, by_hand, info }
        }
        Job::Measure(m) => {
            let unread = !m.null && !m.only_setting && st.unread.contains(&m.change.setting);
            // Saved before anything is put back: a kill between the put-back and the smaller note below must not leave a
            // note that reads the setting as someone's choice because the volume and the source are back.
            if unread && !m.open_setting {
                let _ = store.save_note(&Note { job: Job::Measure(Box::new(m.with_setting_open())), ..note.clone() });
            }
            let o = measure_back(sp, &room, m, &st, &media.uri, age, limit);
            // everything else is back and only the unread setting is open: the note shrinks to it, so the volume, the
            // source and the group are never looked at (or written) again
            if unread && o.failed.is_empty() && o.by_hand.len() == 1 {
                let _ = store.save_note(&Note { job: Job::Measure(Box::new(m.left_open())), ..note.clone() });
            }
            o
        }
        Job::Fade(f) => fade_back(sp, &room, f, &st, age, &ceiling),
        Job::Announce(a) => announce_back(sp, a, &media.uri),
    };
    if let Job::Auto { before, wrote, .. } = &note.job {
        if left_group.is_some() || left_played.is_some() || !open.is_empty() {
            // only what is still open stays in the note; `since` stays, so the day limit counts from the start
            let keep = |l: &Sound| l.iter().filter(|(s, _)| open.contains(s)).copied().collect::<Sound>();
            let _ = store.save_note(&Note { job: Job::Auto { before: keep(before), wrote: keep(wrote), group: left_group, played: left_played }, ..note.clone() });
        }
    }
    finish(store, &uuid, &room, done)
}

/// Throw a note away without putting anything back, for the person who asked for that. Takes the room's lock, so a
/// run that is using the note is not pulled out from under itself. Says what the note held.
pub fn forget(player: &Player, store: &dyn Store) -> R<String> {
    let room = clean_text(&player.room);
    let LockOutcome::Got(_lock) = store.lock_auto(&player.uuid)? else {
        return Err(msg!("recover-forget-busy", room = room.as_str()).into());
    };
    // all slots: the room's own, the one of a job that worked on a room a loop lent it, and an old note that waits aside.
    // (A room a live loop lent to a job is refused by the lock above: its note is live.) The aside lock goes with the room's
    // (order: room, aside, list), so the service can't enter and clear a note aside while this removes it.
    let done = locked(store, &aside_lock(&player.uuid), || -> R<String> {
        let (mut helds, mut stays) = (Vec::new(), Vec::new());
        for key in [player.uuid.clone(), job_slot(&player.uuid), stale_slot(&player.uuid)] {
            match store.load_note(&key) {
                Ok(None) => continue,
                Ok(Some(n)) => helds.push(msg!("recover-held", held = n.held().to_string())),
                Err(e) => helds.push(msg!("recover-held-unreadable", why = e.to_string())),
            }
            // "removed" only when it is gone
            stays.extend(clear(store, &key));
        }
        if helds.is_empty() {
            return Ok(msg!("recover-forget-none", room = room.as_str()));
        }
        if !stays.is_empty() {
            return Err(together(stays.into_iter().chain([msg!("recover-forget-nothing-back")]).chain(helds)).into());
        }
        Ok(together(std::iter::once(msg!("recover-forget-done", room = room.as_str())).chain(helds).chain([msg!("recover-forget-check", room = room.as_str())])))
    });
    done.unwrap_or_else(|| Err(msg!("recover-forget-busy", room = room.as_str()).into()))
}

fn describe(s: Setting, v: Value) -> String {
    s.set_to(v)
}

/// Which kind of run left the note.
enum What {
    Auto,
    Measure,
    Fade,
    Announce,
}

/// What a recovery did, for the words and for deciding whether the note can go.
struct Outcome {
    what: What,
    restored: Vec<String>,
    theirs: Vec<String>,
    failed: Vec<String>,
    /// Whole sentences that say what to do by hand.
    by_hand: Vec<String>,
    /// Whole sentences that tell what was not put back and why, without keeping the room stuck.
    info: Vec<String>,
}

fn finish(store: &dyn Store, uuid: &str, room: &str, o: Outcome) -> Recovery {
    let stuck_still = !o.failed.is_empty() || !o.by_hand.is_empty();
    if o.restored.is_empty() && o.theirs.is_empty() && o.info.is_empty() && !stuck_still {
        return match clear(store, uuid) {
            None => Recovery::Done(None),
            Some(not_removed) => Recovery::Done(Some(not_removed)),
        };
    }
    let mut said = vec![match o.what {
        What::Auto => msg!("recover-ended-auto", room = room),
        What::Measure => msg!("recover-ended-measure", room = room),
        What::Fade => msg!("recover-ended-fade", room = room),
        What::Announce => msg!("recover-ended-announce", room = room),
    }];
    if !o.restored.is_empty() {
        said.push(msg!("recover-put-back", list = o.restored.join(", ")));
    }
    if !o.theirs.is_empty() {
        said.push(msg!("recover-left-alone", list = o.theirs.join(", ")));
    }
    if !o.failed.is_empty() {
        said.push(msg!("recover-failed", list = o.failed.join(", ")));
    }
    said.extend(o.info);
    said.extend(o.by_hand);
    if stuck_still {
        return Recovery::Pending(stuck(store, uuid, room, said));
    }
    said.extend(clear(store, uuid));
    Recovery::Done(Some(together(said)))
}

/// A fade that was killed: the volume goes back to what the person had, only while it is still a volume the fade could have set.
fn fade_back(sp: &dyn Speaker, room: &str, f: &crate::domain::note::Fade, st: &crate::domain::State, age: u64, ceiling: &R<Option<i64>>) -> Outcome {
    use crate::domain::note::{plan_fade, FadePlan, FADE_FRESH};
    let mut o = Outcome { what: What::Fade, restored: Vec::new(), theirs: Vec::new(), failed: Vec::new(), by_hand: Vec::new(), info: Vec::new() };
    // a note from hours ago: the room has been used since, so no one's music is paused and no volume is written
    if age > FADE_FRESH {
        o.info.push(msg!("recover-fade-old", room = room, age = ago(age), before = f.before));
        return o;
    }
    // Music the fade started goes first, so the volume does not come back loud under it. Music that would not pause
    // keeps the volume where it is.
    // a read that fails counts as music that may be playing
    // only paused or stopped proves silence: music that is still starting up counts as playing
    let may_play = |sp: &dyn Speaker| sp.now_playing().map_or(true, |n| !matches!(n.state, crate::domain::Play::Paused | crate::domain::Play::Stopped));
    if f.started && may_play(sp) {
        let paused = sp.pause().is_ok() && !may_play(sp);
        if paused {
            o.restored.push(msg!("recover-item-pause"));
        } else {
            o.failed.push(msg!("recover-item-pause"));
            return o;
        }
    }
    // a fade with nothing to go back to (a fade in on music that plays) still must not leave the volume above the limit: that
    // is the one thing its note is kept for, when the write that brought it down failed
    let ours = !f.restore && (f.low..=f.high).contains(&st.volume);
    let limit = ceiling.as_ref().ok().copied().flatten();
    let plan = match (plan_fade(f, st.volume), ceiling) {
        (FadePlan::Fine, Ok(Some(l))) if ours && st.volume > *l => FadePlan::Write(*l),
        // nobody can tell whether the volume is above the limit: the note stays, so a later start looks again
        (FadePlan::Fine, Err(why)) if ours => {
            o.by_hand.push(msg!("auto-volume-kept", why = why.to_string()));
            return o;
        }
        (plan, _) => plan,
    };
    match plan {
        FadePlan::Fine => {}
        FadePlan::Write(v) => {
            let v = crate::domain::ceiling::capped(v, limit);
            match retry(|| sp.write(Setting::Volume, Value::Level(v))) {
            Ok(()) => o.restored.push(describe(Setting::Volume, Value::Level(v))),
            Err(_) => o.failed.push(describe(Setting::Volume, Value::Level(v))),
            }
        }
        FadePlan::Theirs(now) => o.theirs.push(msg!("recover-now", setting = Setting::Volume.name(), value = now.to_string())),
    }
    o
}

#[cfg(feature = "measure")]
fn measure_back(sp: &dyn Speaker, room: &str, m: &crate::domain::note::Measure, st: &crate::domain::State, uri: &str, age: u64, limit: Option<i64>) -> Outcome {
    use crate::domain::measurement::{needs_play, restore_target};
    use crate::domain::player::{is_tv, plain_source_label};

    let mut plan = crate::domain::note::plan_measure(m, st, uri, age);
    let (mut restored, mut failed, mut by_hand, mut info) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    // the addresses in the note are from earlier: a room is only joined when the device there is still that room
    if let (true, Some(l)) = (plan.group, &m.group) {
        if let Some(gone) = unconfirmed(sp, l) {
            plan.group = false;
            let hint = super::regroup::join_hint(room, l);
            plan.theirs.push(match gone {
                Gone::Replaced(other) => msg!("recover-group-other", room = room, other = other, hint = hint),
                Gone::Silent(other) => msg!("recover-group-silent", room = room, other = other, hint = hint),
            });
        }
    }
    // the same order as the end of a measurement: volume first, the group last
    if plan.source {
        let _ = sp.stop();
    }
    let mut step = |name: String, r: crate::R<()>| match r {
        Ok(()) => restored.push(name),
        Err(_) => failed.push(name),
    };
    if let Some(v) = plan.volume {
        let v = crate::domain::ceiling::capped(v, limit);
        step(msg!("recover-item-volume", level = v), retry(|| sp.write(Setting::Volume, Value::Level(v))));
    }
    if let Some(setting) = plan.unread {
        by_hand.push(msg!("recover-unread", name = setting.name()));
    }
    // the room layout could not be read: nobody is joined or taken out on a guess, and the note stays for the next start
    if let (true, Some(l)) = (plan.group_unread, &m.group) {
        by_hand.push(msg!("recover-group-unread", room = room, hint = super::regroup::join_hint(room, l)));
    }
    if let Some(v) = plan.setting {
        let setting = m.change.setting;
        step(msg!("recover-item-setting", name = setting.name(), value = setting.shown(v)), retry(|| sp.write(setting, v)));
    }
    if plan.source {
        let target = restore_target(m.media.clone(), m.ours.as_deref(), m.fallback.clone());
        let label = clean_text(&plain_source_label(&target.uri));
        let set = retry(|| sp.set_media(&target));
        if set.is_ok() && needs_play(&target.uri) {
            let _ = sp.play();
        }
        match &m.named {
            // a source the note could not keep is not started again: the speaker is only left off our noise, and the
            // person is told what was playing
            Some(what) => {
                if set.is_err() {
                    failed.push(msg!("recover-item-source", label = label.clone()));
                }
                info.push(msg!("recover-measure-start-by-hand", what = clean_text(what), now = label.clone(), kind = crate::domain::player::source_kind(&target.uri).0));
            }
            // a queue or a line-in is selected again, and only the TV starts by itself
            None => {
                if set.is_ok() && !needs_play(&target.uri) {
                    info.push(source_not_started(&target.uri));
                }
                if set.is_ok() && target.uri.trim().to_ascii_lowercase().starts_with("x-rincon-queue:") {
                    info.push(msg!("playmode-recover-check"));
                }
                step(msg!("recover-item-source", label = label), set)
            }
        }
    }
    if plan.group {
        if let Some(l) = &m.group {
            match super::measure::put_group_back(sp, l) {
                Ok(said) => restored.push(said),
                Err(hand) => by_hand.push(hand),
            }
        }
    }
    // A run killed while the quiet room was recorded (or after everything was put back, before the note went) has stopped
    // what played: the speaker is not on our noise and nothing of ours is left to put back, but the person is told what
    // to do about the silence. Not said next to a line about something that is still changed.
    if !plan.source && plan.volume.is_none() && plan.setting.is_none() && plan.unread.is_none() && !plan.group && !plan.group_unread && plan.theirs.is_empty() && st.transport != "PLAYING" {
        // The TV input is started again, as a run that ends by itself does: it is still the TV input and the speaker is
        // stopped, not paused (a pause is the person's) and not playing something else. If it does not start, the
        // person is told it stays stopped.
        let tv_stopped = st.transport == "STOPPED" && is_tv(uri) && m.media.as_ref().is_some_and(|x| is_tv(&x.uri));
        if tv_stopped && sp.play().is_ok() && sp.transport().is_ok_and(|t| t == "PLAYING") {
            restored.push(msg!("recover-item-tv-start"));
        } else {
            info.push(msg!("recover-measure-stopped"));
        }
    }
    Outcome { what: What::Measure, restored, theirs: plan.theirs, failed, by_hand, info }
}

/// Said after a measurement was cut short in the noise: the speaker is on this source again but it was not started.
#[cfg(feature = "measure")]
fn source_not_started(uri: &str) -> String {
    msg!("recover-measure-source-stopped", kind = crate::domain::player::source_kind(uri).0)
}

/// An announcement that was cut short: the volumes still at what we set, and the source while the speaker still holds
/// our file. What the note can't keep (a radio station, a music service) is said, not guessed.
fn announce_back(sp: &dyn Speaker, a: &Announce, uri: &str) -> Outcome {
    let now: Vec<(Player, Option<i64>)> = a.volumes.iter().map(|r| (r.room.clone(), sp.room_volume(&r.room).ok())).collect();
    let plan = plan_announce(a, &now, uri);
    let (mut restored, mut failed, mut info) = (Vec::new(), Vec::new(), Vec::new());
    let mut theirs = plan.theirs;
    if plan.source {
        let _ = sp.stop();
    }
    // the same order as the end of an announcement: volume first
    for (room, was) in plan.volumes.iter().cloned() {
        let (name, level) = (clean_text(&room.room), was);
        let item = msg!("recover-item-announce-volume", room = name, level = level);
        match retry(|| sp.set_room_volume(&room, was)) {
            Ok(()) => restored.push(item),
            Err(_) => failed.push(item),
        }
    }
    let back_uri = match &a.back {
        Back::Source { uri, .. } => uri.as_str(),
        Back::Named(_) | Back::Nothing => "",
    };
    if plan.source {
        match &a.back {
            Back::Source { uri, track, position } => {
                let label = clean_text(&source_label(uri));
                let item = msg!("recover-item-source", label = label);
                let media = Media { uri: uri.clone(), meta: String::new() };
                match put_source_back(sp, &media, *track, position.map(Duration::from_secs), a.playing) {
                    Ok(()) => {
                        restored.push(item);
                        // the note does not keep them: the person is told to look
                        if uri.trim().to_ascii_lowercase().starts_with("x-rincon-queue:") {
                            info.push(msg!("playmode-recover-check"));
                        }
                    }
                    Err(_) => failed.push(item),
                }
            }
            Back::Named(what) => info.push(msg!("recover-announce-start-by-hand", what = clean_text(what))),
            Back::Nothing => {}
        }
    } else if !uri.is_empty() && uri != back_uri {
        theirs.push(msg!("recover-item-announce-source"));
    }
    Outcome { what: What::Announce, restored, theirs, failed, by_hand: Vec::new(), info }
}

/// Why a room in the note can't be joined, with its name: the device at its old address is another one now, or doesn't answer.
enum Gone {
    Replaced(String),
    Silent(String),
}

#[cfg(feature = "measure")]
fn unconfirmed(sp: &dyn Speaker, layout: &crate::domain::note::Layout) -> Option<Gone> {
    use crate::domain::note::Layout;
    let players: Vec<&Player> = match layout {
        Layout::Follows(p) => vec![p],
        Layout::Leads(ms) => ms.iter().collect(),
    };
    unconfirmed_players(sp, &players)
}

/// Every room a rule's group names, to be checked before any of them is joined or moved.
fn group_players(g: &crate::domain::note::GroupJob) -> Vec<&Player> {
    use crate::domain::note::Layout;
    let mut all: Vec<&Player> = match &g.was {
        Some(Layout::Follows(p)) => vec![p],
        Some(Layout::Leads(ms)) => ms.iter().collect(),
        None => Vec::new(),
    };
    for m in &g.moved {
        all.push(&m.room);
        all.extend(m.back.as_ref());
    }
    all
}

fn unconfirmed_players(sp: &dyn Speaker, players: &[&Player]) -> Option<Gone> {
    players.iter().find_map(|p| match sp.identify(&p.address) {
        Ok(uuid) if uuid == p.uuid => None,
        Ok(_) => Some(Gone::Replaced(clean_text(&p.room))),
        Err(_) => Some(Gone::Silent(clean_text(&p.room))),
    })
}

#[cfg(not(feature = "measure"))]
fn measure_back(_sp: &dyn Speaker, room: &str, m: &crate::domain::note::Measure, _st: &crate::domain::State, _uri: &str, _age: u64, _limit: Option<i64>) -> Outcome {
    // this build can't measure, so it can't know how a measurement is put back: say what the speaker had
    // a test without a change switched nothing, so its setting is only a placeholder and is not named
    let hand = if m.null {
        msg!("recover-cannot-measure-null", room = room, volume = m.volume)
    } else {
        msg!("recover-cannot-measure", room = room, volume = m.volume, name = m.change.setting.name(), value = m.change.shown(m.was))
    };
    Outcome { what: What::Measure, restored: Vec::new(), theirs: Vec::new(), failed: Vec::new(), by_hand: vec![hand], info: Vec::new() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeSpeaker, MemStore};
    use crate::domain::note::Note;

    const ME: &str = "RINCON_FAKE01400";

    /// Every kind of source says a whole sentence that starts with a capital, in English and in Dutch.
    #[cfg(feature = "measure")]
    #[test]
    fn the_source_that_is_not_started_is_said_as_a_whole_sentence_for_every_kind() {
        let uris = [
            ("queue", "x-rincon-queue:RINCON_X#0"),
            ("line-in", "x-rincon-stream:RINCON_X"),
            ("radio", "x-rincon-mp3radio://s.example/live"),
            ("session", "x-sonos-vli:RINCON_X01400:2,spotify:6f3a9c"),
            ("unknown", ""),
        ];
        for language in ["en", "nl"] {
            crate::i18n::tests::in_language(language, || {
                for (kind, uri) in uris {
                    let said = source_not_started(uri);
                    assert!(said.chars().next().is_some_and(char::is_uppercase), "{language} {kind}: {said}");
                    assert!(said.ends_with('.') && !said.contains('{') && !said.contains("  "), "{language} {kind}: {said}");
                }
            });
        }
        crate::i18n::tests::in_language("en", || {
            assert!(source_not_started("x-rincon-queue:RINCON_X#0").starts_with("The queue is selected again, but it is not started."));
            assert!(source_not_started("x-rincon-stream:RINCON_X").starts_with("The line-in is selected again, but it is not started."));
        });
    }

    fn auto_note() -> Note {
        Note { room: ME.into(), name: "Fake Room".into(), since: unix_now(), job: Job::Auto { before: vec![(Setting::Sub, Value::Level(4))], wrote: vec![(Setting::Sub, Value::Level(0))], group: None, played: None } }
    }

    fn job_note() -> Note {
        use crate::domain::note::Fade;
        Note { room: ME.into(), name: "Fake Room".into(), since: unix_now(), job: Job::Fade(Fade { before: 30, low: 0, high: 30, started: false, restore: true }) }
    }

    #[test]
    fn a_fade_note_with_nothing_to_go_back_to_only_brings_the_volume_under_the_limit() {
        use crate::domain::note::Fade;
        let case = |volume: i64, limit: Option<i64>, restore: bool| {
            let (sp, store) = (FakeSpeaker::new(), MemStore::default());
            sp.edit(|s| s.volume = volume);
            store.save_note(&Note { room: ME.into(), name: "Fake Room".into(), since: unix_now(), job: Job::Fade(Fade { before: if restore { volume } else { 10 }, low: 10, high: 30, started: false, restore }) }).unwrap();
            if let Some(l) = limit {
                store.save_ceilings(&crate::domain::ceiling::with(&[], ME, "Fake Room", Some(l))).unwrap();
            }
            let r = recover_locked(&sp, &store);
            (sp.state().volume, store.note_text(ME).is_some(), r)
        };
        // above the limit, inside the range the fade moved in: brought down to the limit, and the note goes
        let (v, kept, r) = case(25, Some(12), false);
        assert_eq!((v, kept), (12, false));
        assert!(matches!(r, Recovery::Done(Some(_))));
        // at or under the limit, or no limit: left alone
        assert_eq!(case(12, Some(12), false).0, 12);
        assert_eq!(case(8, Some(12), false).0, 8);
        assert_eq!(case(25, None, false).0, 25);
        // above the range the fade moved in: the person set it, and it is left alone
        assert_eq!(case(60, Some(12), false).0, 60);
        // a fade that has a volume to go back to: the volume is already that, so nothing is written
        assert_eq!(case(25, Some(12), true).0, 25);
    }

    #[test]
    fn a_volume_that_cannot_be_brought_under_the_limit_keeps_the_note() {
        use crate::domain::note::Fade;
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.volume = 25);
        store.save_note(&Note { room: ME.into(), name: "Fake Room".into(), since: unix_now(), job: Job::Fade(Fade { before: 10, low: 10, high: 30, started: false, restore: false }) }).unwrap();
        store.save_ceilings(&crate::domain::ceiling::with(&[], ME, "Fake Room", Some(12))).unwrap();
        sp.fail_all_writes(true);
        let r = recover_locked(&sp, &store);
        assert!(!matches!(r, Recovery::Done(None) | Recovery::Nothing), "{r:?}");
        assert_eq!(sp.state().volume, 25);
        assert!(store.note_text(ME).is_some(), "the note stays so the next start tries again");
    }

    #[test]
    fn a_fade_note_waits_when_the_limits_cannot_be_read() {
        use crate::domain::note::Fade;
        // (the volume now, does the fade have a volume to go back to, how old is the note) -> (the volume after, is the note kept, what was said)
        let case = |volume: i64, restore: bool, age: u64| {
            let (sp, store) = (FakeSpeaker::new(), MemStore::default());
            sp.edit(|s| s.volume = volume);
            store.save_note(&Note { room: ME.into(), name: "Fake Room".into(), since: unix_now() - age, job: Job::Fade(Fade { before: 10, low: 10, high: 30, started: false, restore }) }).unwrap();
            store.save_ceilings(&crate::domain::ceiling::with(&[], ME, "Fake Room", Some(12))).unwrap();
            store.fail_ceiling_loads.store(true, std::sync::atomic::Ordering::SeqCst);
            let r = recover_locked(&sp, &store);
            let kept = store.note_text(ME).is_some();
            // the file is readable again: the next start brings the volume down and the note goes
            store.fail_ceiling_loads.store(false, std::sync::atomic::Ordering::SeqCst);
            if kept {
                assert!(matches!(recover_locked(&sp, &store), Recovery::Done(_)));
                assert!(store.note_text(ME).is_none());
                assert_eq!(sp.state().volume, 12);
            }
            (sp.state().volume, kept, r)
        };
        // inside the range the fade moved in: it may be above the limit, so the note waits and says why
        let (_, kept, r) = case(25, false, 0);
        assert!(kept);
        let Recovery::Pending(said) = r else { panic!("{r:?}") };
        assert!(said.contains("volume ceilings can't be read"), "{said}");
        // above that range the person set it: nothing waits
        assert_eq!((case(60, false, 0).0, case(60, false, 0).1), (60, false));
        // a volume to go back to is put back, limits or not
        assert_eq!((case(25, true, 0).0, case(25, true, 0).1), (10, false));
        // also when it is already there: nothing is left to do, so nobody waits
        assert_eq!((case(10, true, 0).0, case(10, true, 0).1), (10, false));
        // and a note from too long ago holds nobody up
        assert!(!case(25, false, crate::domain::note::FADE_FRESH + 60).1);
    }

    #[test]
    fn a_room_a_live_loop_lent_keeps_its_note_when_another_sonostune_looks_and_forgets() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.sub = 0);
        store.save_note(&auto_note()).unwrap();
        let _waiting = store.lend_room(ME).unwrap().unwrap();
        // the lock is free for a moment: taking it the plain way is refused, and the note is the live loop's, not a dead run's
        assert_eq!(recover(&sp, &store), Looked::Busy);
        assert_eq!(recover_locked(&sp, &store), Recovery::Nothing);
        assert_eq!(sp.state().sub, 0, "the loop's profile was not put back");
        assert!(store.note_text(ME).is_some(), "and its note was not deleted");
        // forgetting is refused too, and nothing is thrown away, the job's note included (the loop deals with that)
        store.save_note_for(true, &job_note()).unwrap();
        let e = forget(sp.player(), &store).unwrap_err().to_string();
        assert_eq!(e, "Another sonostune is working with Fake Room. Stop it first, then try again.");
        assert!(store.note_text(&crate::app::ports::job_slot(ME)).is_some() && store.note_text(ME).is_some());
    }

    #[test]
    fn a_job_note_alone_is_found_and_put_back_at_the_start_and_forgetting_clears_both_slots() {
        use crate::app::ports::job_slot;
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.volume = 0);
        sp.set_now(crate::domain::NowPlaying { state: crate::domain::Play::Playing, ..Default::default() });
        store.save_note_for(true, &job_note()).unwrap();
        let Looked::Said(said) = recover(&sp, &store) else { panic!("the job's note is dealt with") };
        assert!(said.contains("fade"), "{said}");
        assert_eq!(sp.state().volume, 30);
        assert!(store.note_text(&job_slot(ME)).is_none());
        // both slots, then forget
        store.save_note(&auto_note()).unwrap();
        store.save_note_for(true, &job_note()).unwrap();
        let said = forget(sp.player(), &store).unwrap();
        assert!(said.contains("removed") || said.contains("Removed") || said.contains("forgot"), "{said}");
        assert!(store.note_text(ME).is_none() && store.note_text(&job_slot(ME)).is_none());
    }

    #[test]
    fn the_way_out_names_both_note_files_when_both_slots_hold_a_note() {
        use crate::app::ports::job_slot;
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        store.save_note(&auto_note()).unwrap();
        store.save_note_for(true, &job_note()).unwrap();
        sp.fail_reads(true);
        let Recovery::Pending(m) = recover_slot(&sp, &store, &job_slot(ME)) else { panic!() };
        assert!(m.contains(&format!("{ME}-job.json and")) || m.contains(&format!("{ME}.json and")), "{m}");
        assert!(m.contains(&format!("memory/notes/{ME}.json")) && m.contains(&format!("memory/notes/{ME}-job.json")) && m.contains("removes both"), "{m}");
    }

    #[test]
    fn no_note_means_no_lock_and_no_traffic() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        assert_eq!(recover(&sp, &store), Looked::Nothing);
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
        assert_eq!(recover(&sp, &store), Looked::Busy);
        assert_eq!((sp.state().sub, store.note_count()), (0, 1));
        drop(held);
        assert!(matches!(recover(&sp, &store), Looked::Said(_)));
        assert_eq!((sp.state().sub, store.note_count()), (4, 0));
    }

    fn announce_note(back: crate::domain::note::Back) -> Note {
        use crate::domain::note::{Announce, Raised};
        let me = FakeSpeaker::new().player().clone();
        let a = Announce { volumes: vec![Raised { room: me, was: 20, set: 60 }], ours: Some("http://192.0.2.9:".into()), back, playing: true };
        Note { room: ME.into(), name: "Fake Room".into(), since: unix_now(), job: Job::Announce(Box::new(a)) }
    }

    /// A speaker that still plays our announcement, loud.
    fn mid_announcement(sp: &FakeSpeaker) {
        sp.fill_queue(5);
        sp.set_media(&crate::domain::Media { uri: "http://192.0.2.9:5000/doorbell.mp3".into(), meta: String::new() }).unwrap();
        sp.edit(|s| s.volume = 60);
    }

    #[test]
    fn a_killed_announcement_puts_back_the_volume_and_the_queue_at_its_track_and_place() {
        use crate::app::ports::QueueSpeaker;
        use crate::domain::note::Back;
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        mid_announcement(&sp);
        let queue = sp.player().queue_uri();
        store.save_note(&announce_note(Back::Source { uri: queue.clone(), track: Some(3), position: Some(95) })).unwrap();
        let Recovery::Done(Some(said)) = recover_locked(&sp, &store) else { panic!("should be done") };
        assert!(said.contains("announcement in Fake Room ended before it finished") && said.contains("volume in Fake Room 20"), "{said}");
        assert_eq!((sp.state().volume, sp.media().unwrap().uri, sp.current_track().unwrap(), store.note_count()), (20, queue, Some(3), 0));
        assert_eq!(sp.actions().iter().rev().take(2).cloned().collect::<Vec<_>>(), ["play", "seek 95"]);
        // the note does not keep shuffle, repeat or crossfade, so the person is told to look
        assert!(said.contains(&msg!("playmode-recover-check")), "{said}");
    }

    #[test]
    fn a_killed_announcement_over_a_radio_station_says_to_start_it_again_and_does_not_keep_the_room_stuck() {
        use crate::domain::note::Back;
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        mid_announcement(&sp);
        store.save_note(&announce_note(Back::Named("Radio".into()))).unwrap();
        let Recovery::Done(Some(said)) = recover_locked(&sp, &store) else { panic!("should be done") };
        assert!(said.contains("Radio was playing before the announcement") && said.contains("Start it again in the Sonos app"), "{said}");
        assert!(!said.contains(&msg!("playmode-recover-check")), "no queue came back, so nothing to check: {said}");
        assert_eq!((sp.state().volume, store.note_count()), (20, 0));
    }

    #[test]
    fn what_someone_changed_since_an_announcement_was_killed_is_left_alone() {
        use crate::domain::note::Back;
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        mid_announcement(&sp);
        let theirs = crate::domain::Media { uri: "x-sonosapi-stream:s1".into(), meta: String::new() };
        sp.set_media(&theirs).unwrap();
        sp.edit(|s| s.volume = 35);
        store.save_note(&announce_note(Back::Source { uri: sp.player().queue_uri(), track: Some(3), position: None })).unwrap();
        let Recovery::Done(Some(said)) = recover_locked(&sp, &store) else { panic!("should be done") };
        assert!(said.contains("Left alone, because it changed since") && said.contains("the volume in Fake Room is 35") && said.contains("what was playing"), "{said}");
        assert_eq!((sp.state().volume, sp.media().unwrap()), (35, theirs));
    }

    #[cfg(not(feature = "measure"))]
    #[test]
    fn a_measurement_note_in_a_build_that_cannot_measure_says_what_the_speaker_had() {
        use crate::domain::note::Measure;
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let m = Measure { volume: 33, set_volume: 20, change: crate::domain::Change::trueplay(), was: Value::On(true), null: false, media: None, named: None, open_setting: false, only_setting: false, fallback: String::new(), ours: None, group: None };
        store.save_note(&Note { room: ME.into(), name: "Fake Room".into(), since: unix_now(), job: Job::Measure(Box::new(m)) }).unwrap();
        let Recovery::Pending(said) = recover_locked(&sp, &store) else { panic!("should be pending") };
        assert!(said.contains("volume was 33") && said.contains("Trueplay was on"), "{said}");
        assert!(sp.writes().is_empty());
    }

    #[test]
    fn a_note_for_a_test_without_a_change_never_writes_or_names_the_placeholder() {
        use crate::domain::note::Measure;
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        // the room was tuned after the killed run began: the placeholder (Trueplay on) is not what it had
        let m = Measure { volume: 33, set_volume: 20, change: crate::domain::Change::trueplay(), was: Value::On(true), null: true, media: None, named: None, open_setting: false, only_setting: false, fallback: String::new(), ours: None, group: None };
        store.save_note(&Note { room: ME.into(), name: "Fake Room".into(), since: unix_now(), job: Job::Measure(Box::new(m)) }).unwrap();
        // the run was killed with the noise volume still on: that does go back
        sp.edit(|s| s.volume = 20);
        let said = match recover_locked(&sp, &store) {
            Recovery::Pending(s) | Recovery::Done(Some(s)) => s,
            other => panic!("recovery did nothing: {other:?}"),
        };
        // only a build that can measure knows how to put it back
        assert_eq!(sp.state().volume, if cfg!(feature = "measure") { 33 } else { 20 }, "{said}");
        assert!(sp.values_written(Setting::Trueplay).is_empty(), "the placeholder was written: {:?}", sp.writes());
        assert!(!said.contains("Trueplay"), "{said}");
    }

    #[test]
    fn a_note_is_not_put_back_into_a_speaker_that_is_another_room_now_and_the_note_stays() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.sub = 0);
        store.save_note(&auto_note()).unwrap();
        sp.knows(&sp.player().address, "RINCON_SOMEONE_ELSE");
        let Recovery::Pending(said) = recover_locked(&sp, &store) else { panic!("should be pending") };
        assert!(said.contains("Another speaker answers") && said.contains("sonostune rooms"), "{said}");
        assert!(sp.writes().is_empty() && store.note_count() == 1);
        sp.knows(&sp.player().address, &sp.player().uuid);
        assert!(matches!(recover_locked(&sp, &store), Recovery::Done(_)));
        assert_eq!((sp.state().sub, store.note_count()), (4, 0));
    }

    #[test]
    fn what_could_not_be_put_back_is_kept_for_a_person_only_by_the_service() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        store.save_note(&aged(auto_note(), STALE_AFTER + 60)).unwrap();
        recover_locked(&sp, &store);
        assert!(store.load_left().is_empty(), "a command says it to the person itself");
        store.save_note(&aged(auto_note(), STALE_AFTER + 60)).unwrap();
        recover_noting(&sp, &store);
        let left = store.load_left();
        assert_eq!((left.len(), left[0].why, left[0].age > STALE_AFTER, left[0].held.contains("sub was 4")), (1, Why::TooOld, true, true), "{left:?}");
    }

    #[test]
    fn a_rule_setting_that_cannot_be_read_keeps_the_note_and_is_not_called_fine() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let note = Note { job: Job::Auto { before: vec![(Setting::Trueplay, Value::On(true))], wrote: vec![(Setting::Trueplay, Value::On(false))], group: None, played: None }, ..auto_note() };
        store.save_note(&note).unwrap();
        sp.fail_reading(&[Setting::Trueplay]);
        let Recovery::Pending(said) = recover_locked(&sp, &store) else { panic!("an unread setting is not back") };
        assert!(said.contains("couldn't read Trueplay") && said.contains("recover --forget"), "{said}");
        assert_eq!(store.note_count(), 1);
        // a speaker that answered and has no Trueplay: nothing to put back
        sp.fail_reading(&[]);
        sp.edit(|s| s.trueplay = crate::domain::Trueplay::NotTuned);
        assert_eq!(recover_locked(&sp, &store), Recovery::Done(None));
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn recover_puts_back_speech_off_with_the_level_it_had() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        // the rule turned speech on at level 3, from off with level 4
        sp.edit(|s| s.speech = crate::domain::Speech::High);
        let note = Note { job: Job::Auto { before: vec![(Setting::Speech, Value::Speech(crate::domain::Speech::OffAt(4)))], wrote: vec![(Setting::Speech, Value::Speech(crate::domain::Speech::High))], group: None, played: None }, ..auto_note() };
        // through the file form, as a note really comes back
        let note = Note::from_text(&note.to_text()).unwrap();
        store.save_note(&note).unwrap();
        let Recovery::Done(Some(said)) = recover_locked(&sp, &store) else { panic!("the note is put back") };
        assert!(said.contains("Put back: speech enhancement to off"), "{said}");
        assert_eq!(sp.state().speech.kept_level(), Some(4));
        assert_eq!(sp.state().speech, crate::domain::Speech::Off);
    }

    #[test]
    fn recover_after_a_level_write_that_failed_halfway_puts_the_level_back() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        // the switch went off and the level write failed: off, at the level the rule had written
        sp.edit(|s| s.speech = crate::domain::Speech::OffAt(3));
        let note = Note { job: Job::Auto { before: vec![(Setting::Speech, Value::Speech(crate::domain::Speech::OffAt(4)))], wrote: vec![(Setting::Speech, Value::Speech(crate::domain::Speech::High))], group: None, played: None }, ..auto_note() };
        store.save_note(&note).unwrap();
        let Recovery::Done(Some(said)) = recover_locked(&sp, &store) else { panic!("the level is put back") };
        assert!(said.contains("Put back"), "{said}");
        assert_eq!(sp.state().speech.kept_level(), Some(4));
        assert_eq!(store.note_count(), 0);
    }

    /// A note of a rule that wrote `wrote` over speech off at level 4; they left it off at level 2.
    fn level_after_recover_when_they_changed_it(wrote: crate::domain::Speech) -> (Option<u8>, usize) {
        use crate::domain::Speech;
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.speech = Speech::OffAt(2));
        store.save_note(&Note { job: Job::Auto { before: vec![(Setting::Speech, Value::Speech(Speech::OffAt(4)))], wrote: vec![(Setting::Speech, Value::Speech(wrote))], group: None, played: None }, ..auto_note() }).unwrap();
        let _ = recover_locked(&sp, &store);
        (sp.state().speech.kept_level(), sp.values_written(Setting::Speech).len())
    }

    #[test]
    fn recover_leaves_a_speech_level_they_set_after_a_rule_wrote_speech_on() {
        // the rule wrote high (level 3), they left speech off at level 2: nothing is written over it
        assert_eq!(level_after_recover_when_they_changed_it(crate::domain::Speech::High), (Some(2), 0));
    }

    #[test]
    fn recover_leaves_a_speech_level_they_set_after_a_rule_wrote_speech_off() {
        assert_eq!(level_after_recover_when_they_changed_it(crate::domain::Speech::Off), (Some(2), 0));
    }

    #[test]
    fn a_rule_that_could_not_read_the_light_keeps_only_the_light_and_never_writes_what_went_back_again() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        // the rule switched the sub from 4 to 0 and the light from on to off
        sp.edit(|s| {
            s.sub = 0;
            s.light = Some(false);
        });
        let note = Note { job: Job::Auto { before: vec![(Setting::Sub, Value::Level(4)), (Setting::Light, Value::On(true))], wrote: vec![(Setting::Sub, Value::Level(0)), (Setting::Light, Value::On(false))], group: None, played: None }, ..auto_note() };
        store.save_note(&note).unwrap();
        sp.fail_reading(&[Setting::Light]);
        let Recovery::Pending(said) = recover_locked(&sp, &store) else { panic!("the light is not known to be back") };
        assert!(said.contains("read status light"), "{said}");
        assert_eq!(sp.state().sub, 4, "the sub went back");
        let text = store.note_text(ME).unwrap();
        assert!(!text.contains("\"sub\"") && text.contains("light"), "only the light is open: {text}");
        // the person sets the sub to what the rule had set; the next start reads the light again
        sp.edit(|s| s.sub = 0);
        sp.fail_reading(&[]);
        let writes = sp.writes().len();
        let Recovery::Done(Some(said)) = recover_locked(&sp, &store) else { panic!("done") };
        assert!(said.contains("status light"), "{said}");
        assert_eq!((sp.state().light, sp.state().sub, store.note_count()), (Some(true), 0, 0), "the sub is theirs now");
        assert_eq!(sp.writes().len(), writes + 1, "only the light: {:?}", sp.writes());
    }

    #[test]
    fn a_smaller_note_with_an_open_setting_is_left_whole_when_another_speaker_answers_and_finished_on_the_right_one() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        // an earlier put-back left only Trueplay open: the sub is theirs now
        let note = Note { job: Job::Auto { before: vec![(Setting::Trueplay, Value::On(true))], wrote: vec![(Setting::Trueplay, Value::On(false))], group: None, played: None }, ..auto_note() };
        store.save_note(&note).unwrap();
        let text = store.note_text(ME).unwrap();
        sp.edit(|s| s.trueplay = crate::domain::Trueplay::Off);
        sp.knows(&sp.player().address, "RINCON_SOMEONE_ELSE");
        let (writes, undo) = (sp.writes().len(), store.load_undo(ME).ok().flatten());
        let Recovery::Pending(said) = recover_locked(&sp, &store) else { panic!("another speaker answers: pending") };
        assert!(said.contains("Another speaker answers"), "{said}");
        assert_eq!(sp.writes().len(), writes, "nothing was written");
        assert_eq!(store.note_text(ME).unwrap(), text, "the note is as it was, byte for byte");
        assert_eq!(store.load_undo(ME).ok().flatten(), undo, "and nothing of the other speaker went into the undo");
        // the right speaker answers: the open setting is finished and the note goes
        sp.knows(&sp.player().address, &sp.player().uuid);
        assert!(matches!(recover_locked(&sp, &store), Recovery::Done(_)));
        assert_eq!((sp.state().trueplay, store.note_count()), (crate::domain::Trueplay::On, 0));
    }

    #[test]
    fn the_message_is_kept_before_the_note_goes_so_a_failure_or_a_kill_never_loses_it() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        store.save_note(&aged(auto_note(), STALE_AFTER + 60)).unwrap();
        // the list can't be written: the note moves aside (the room is free), and nothing is lost
        store.fail_left.store(true, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(recover_noting(&sp, &store), Recovery::Done(None));
        assert!(store.load_note(&stale_slot(ME)).unwrap().is_some() && store.load_left().is_empty());
        // and when it can't even be moved aside, it stays where it is and the room waits
        let stuck = MemStore::default();
        stuck.save_note(&aged(auto_note(), STALE_AFTER + 60)).unwrap();
        stuck.fail_left.store(true, std::sync::atomic::Ordering::SeqCst);
        stuck.fail_note_clears.store(true, std::sync::atomic::Ordering::SeqCst);
        let Recovery::Pending(said) = recover_noting(&sp, &stuck) else { panic!("pending") };
        assert!(said.contains("could not save a message"), "{said}");
        assert!(stuck.load_note(ME).unwrap().is_some());
        // it can again: kept, then the note goes
        let store = MemStore::default();
        store.save_note(&aged(auto_note(), STALE_AFTER + 60)).unwrap();
        assert!(matches!(recover_noting(&sp, &store), Recovery::Done(Some(_))));
        assert_eq!((store.note_count(), store.load_left().len()), (0, 1));
        // a kill between the two: the message is there and the note too; the next look finds the same note, so it is one entry
        let again = aged(auto_note(), STALE_AFTER + 60);
        let kept = Left::new(ME, "Fake Room", Why::TooOld, unix_now(), STALE_AFTER + 60, "sub was 4").of_note(again.since);
        let other = MemStore::default();
        other.add_left(&kept).unwrap();
        other.save_note(&again).unwrap();
        recover_noting(&sp, &other);
        assert_eq!((other.note_count(), other.load_left().len()), (0, 1), "at worst the same entry again, never two and never none");
    }

    #[test]
    fn a_busy_list_and_a_list_that_cannot_be_written_each_say_their_own_thing() {
        use std::sync::atomic::Ordering::SeqCst;
        let sp = FakeSpeaker::new();
        let said = |busy: bool| {
            let store = MemStore::default();
            store.save_note(&aged(auto_note(), STALE_AFTER + 60)).unwrap();
            // the place aside is taken, so the note can't move out of the way and the person is told
            store.save_note(&Note { room: stale_slot(ME), ..aged(auto_note(), STALE_AFTER + 600) }).unwrap();
            store.busy_left.store(busy, SeqCst);
            store.fail_left.store(!busy, SeqCst);
            let Recovery::Pending(said) = recover_noting(&sp, &store) else { panic!("pending") };
            assert!(store.load_note(ME).unwrap().is_some(), "the note stays");
            said
        };
        let (busy, cant) = (said(true), said(false));
        assert!(busy.contains("another sonostune was using the list") && !busy.contains("disk"), "{busy}");
        assert!(cant.contains("The disk may be full") && !cant.contains("another sonostune"), "{cant}");
    }

    #[test]
    fn a_note_that_cannot_be_removed_does_not_bring_the_entry_back_after_got_it() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        store.fail_note_clears.store(true, std::sync::atomic::Ordering::SeqCst);
        store.save_note(&aged(auto_note(), STALE_AFTER + 60)).unwrap();
        recover_noting(&sp, &store);
        let seen = store.load_left();
        assert_eq!(seen.len(), 1);
        store.clear_left(&seen);
        for _ in 0..3 {
            recover_noting(&sp, &store);
        }
        assert!(store.load_left().is_empty(), "the same note is found again and again, and is not entered again");
        store.fail_note_clears.store(false, std::sync::atomic::Ordering::SeqCst);
        recover_noting(&sp, &store);
        assert_eq!((store.note_count(), store.load_left().len()), (0, 0));
    }

    #[test]
    fn two_old_notes_of_one_room_are_both_kept_for_the_person() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        store.save_note(&aged(auto_note(), STALE_AFTER + 60)).unwrap();
        store.save_note(&Note { room: job_slot(ME), ..aged(auto_note(), STALE_AFTER + 120) }).unwrap();
        recover_noting(&sp, &store);
        assert_eq!(store.load_left().len(), 2, "{:?}", store.load_left());
    }

    #[test]
    fn a_second_damaged_note_and_a_second_old_note_of_one_room_each_give_an_entry_after_got_it() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        for round in 0..2u64 {
            store.put_note_text(ME, "this is not a note");
            recover_noting(&sp, &store);
            let left = store.load_left();
            assert_eq!((left.len(), left[0].why), (1, Why::Unusable), "damaged note {round}");
            store.clear_left(&left);
            store.save_note(&aged(auto_note(), STALE_AFTER + 60 + round)).unwrap();
            recover_noting(&sp, &store);
            let left = store.load_left();
            assert_eq!((left.len(), left[0].why), (1, Why::TooOld), "old note {round}");
            store.clear_left(&left);
        }
    }

    #[test]
    fn when_the_list_cannot_be_written_the_old_note_moves_aside_and_the_message_follows() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        store.save_note(&aged(auto_note(), STALE_AFTER + 60)).unwrap();
        store.fail_left.store(true, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(recover_noting(&sp, &store), Recovery::Done(None), "the room is free for its loops");
        assert!(store.load_note(ME).unwrap().is_none(), "the room's own slot is empty, so a loop's note can't replace it");
        assert!(store.load_note(&stale_slot(ME)).unwrap().is_some(), "and the old note waits aside");
        assert!(sp.writes().is_empty());
        deliver_aside(&store, ME, "Fake Room");
        assert!(store.load_left().is_empty() && store.load_note(&stale_slot(ME)).unwrap().is_some(), "still can't: it waits");
        store.fail_left.store(false, std::sync::atomic::Ordering::SeqCst);
        deliver_aside(&store, ME, "Fake Room");
        let left = store.load_left();
        assert_eq!((left.len(), left[0].why, left[0].age > STALE_AFTER), (1, Why::TooOld, true));
        assert!(store.load_note(&stale_slot(ME)).unwrap().is_none());
    }

    #[test]
    fn two_old_notes_of_one_room_lose_no_message_when_the_list_cannot_be_written() {
        use crate::app::ports::job_slot;
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        store.save_note(&aged(auto_note(), STALE_AFTER + 60)).unwrap();
        store.save_note_for(true, &aged(job_note(), STALE_AFTER + 120)).unwrap();
        store.fail_left.store(true, std::sync::atomic::Ordering::SeqCst);
        // the job's note moves aside, the room's own note stays where it is: the room waits, nothing is overwritten
        assert!(matches!(recover_noting(&sp, &store), Recovery::Pending(_)));
        assert!(store.load_note(&stale_slot(ME)).unwrap().is_some(), "the first note waits aside");
        assert!(store.load_note(&job_slot(ME)).unwrap().is_none());
        assert!(store.load_note(ME).unwrap().is_some(), "the second note stays");
        let aside = store.note_text(&stale_slot(ME));
        assert!(matches!(recover_noting(&sp, &store), Recovery::Pending(_)));
        assert_eq!(store.note_text(&stale_slot(ME)), aside, "the note aside is not replaced");
        // the list works again: both messages arrive
        store.fail_left.store(false, std::sync::atomic::Ordering::SeqCst);
        deliver_aside(&store, ME, "Fake Room");
        recover_noting(&sp, &store);
        let left = store.load_left();
        assert_eq!(left.len(), 2, "{left:?}");
        assert!(store.load_note(ME).unwrap().is_none() && store.load_note(&stale_slot(ME)).unwrap().is_none());
    }

    #[test]
    fn an_old_note_stays_when_a_note_already_waits_aside() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let first = Note { name: "First".into(), ..aged(auto_note(), STALE_AFTER + 600) };
        store.save_note(&Note { room: stale_slot(ME), ..first }).unwrap();
        let aside = store.note_text(&stale_slot(ME));
        store.save_note(&aged(auto_note(), STALE_AFTER + 60)).unwrap();
        store.fail_left.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(matches!(recover_noting(&sp, &store), Recovery::Pending(_)));
        assert_eq!(store.note_text(&stale_slot(ME)), aside, "the note aside is kept as it was");
        assert!(store.load_note(ME).unwrap().is_some(), "the new old note stays and holds the room");
        // a damaged note aside is in the way too
        store.put_note_text(&stale_slot(ME), "this is not a note");
        assert!(matches!(recover_noting(&sp, &store), Recovery::Pending(_)));
        assert!(store.load_note(ME).unwrap().is_some());
    }

    #[test]
    fn a_damaged_note_aside_is_told_to_the_person_and_removed() {
        let store = MemStore::default();
        store.put_note_text(&stale_slot(ME), "this is not a note");
        deliver_aside(&store, ME, "Fake Room");
        let left = store.load_left();
        assert_eq!((left.len(), left[0].why, left[0].room.as_str()), (1, Why::Unusable, "Fake Room"));
        assert!(store.note_text(&stale_slot(ME)).is_none());
        // when the list can't take it, the damaged note stays and is tried again
        store.clear_left(&left);
        store.put_note_text(&stale_slot(ME), "this is not a note");
        store.fail_left.store(true, std::sync::atomic::Ordering::SeqCst);
        deliver_aside(&store, ME, "Fake Room");
        assert!(store.note_text(&stale_slot(ME)).is_some() && store.load_left().is_empty());
    }

    #[test]
    fn forgetting_a_room_also_removes_the_note_aside() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        store.save_note(&Note { room: stale_slot(ME), ..aged(auto_note(), STALE_AFTER + 60) }).unwrap();
        forget(sp.player(), &store).unwrap();
        assert!(store.note_text(&stale_slot(ME)).is_none());
    }

    #[test]
    fn a_note_set_aside_between_a_read_and_the_clear_of_the_note_read_is_not_removed() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        // N1 waits aside. Between the read of N1 and its clear, another run entered N1 and cleared the slot, and an old note
        // N2 could not be entered and wants the slot.
        store.save_note(&Note { room: stale_slot(ME), name: "N1".into(), ..aged(auto_note(), STALE_AFTER + 600) }).unwrap();
        store.save_note(&Note { name: "N2".into(), ..aged(auto_note(), STALE_AFTER + 60) }).unwrap();
        *store.after_load.lock().unwrap() = Some((stale_slot(ME), Box::new(|store: &MemStore| {
            let n1 = store.load_note(&stale_slot(ME)).unwrap().unwrap();
            store.add_left(&Left::new(ME, "N1", Why::TooOld, unix_now(), 1, "").of_note(n1.since.max(1))).unwrap();
            store.clear_note(&stale_slot(ME)).unwrap();
            store.fail_left.store(true, std::sync::atomic::Ordering::SeqCst);
            recover_noting(&FakeSpeaker::new(), store);
            store.fail_left.store(false, std::sync::atomic::Ordering::SeqCst);
        })));
        deliver_aside(&store, ME, "Fake Room");
        let (main, aside) = (store.load_note(ME).unwrap(), store.load_note(&stale_slot(ME)).unwrap());
        assert!(main.is_some() || aside.is_some(), "N2 is still somewhere");
        // later rounds deliver it
        deliver_aside(&store, ME, "Fake Room");
        recover_noting(&sp, &store);
        deliver_aside(&store, ME, "Fake Room");
        assert_eq!(store.load_left().len(), 2, "{:?}", store.load_left());
        assert!(store.load_note(ME).unwrap().is_none() && store.load_note(&stale_slot(ME)).unwrap().is_none());
    }

    fn hold_aside(store: &MemStore) -> Box<dyn Send> {
        match store.lock_raw(&crate::app::ports::aside_lock(ME)).unwrap() {
            LockOutcome::Got(g) => g,
            _ => panic!("the lock is free"),
        }
    }

    #[test]
    fn while_the_aside_lock_is_held_nothing_is_moved_or_cleared() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        store.save_note(&aged(auto_note(), STALE_AFTER + 60)).unwrap();
        store.fail_left.store(true, std::sync::atomic::Ordering::SeqCst);
        let lock = hold_aside(&store);
        assert!(matches!(recover_noting(&sp, &store), Recovery::Pending(_)), "waits, does not hang");
        assert!(store.load_note(ME).unwrap().is_some() && store.load_note(&stale_slot(ME)).unwrap().is_none());
        drop(lock);
        assert_eq!(recover_noting(&sp, &store), Recovery::Done(None), "and moves aside once the lock is free");
        store.fail_left.store(false, std::sync::atomic::Ordering::SeqCst);
        let lock = hold_aside(&store);
        deliver_aside(&store, ME, "Fake Room");
        assert!(store.load_left().is_empty() && store.load_note(&stale_slot(ME)).unwrap().is_some(), "not entered, not cleared");
        drop(lock);
        deliver_aside(&store, ME, "Fake Room");
        assert_eq!(store.load_left().len(), 1);
    }

    #[test]
    fn forgetting_waits_for_nobody_when_the_aside_lock_is_held() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        store.save_note(&Note { room: stale_slot(ME), ..aged(auto_note(), STALE_AFTER + 60) }).unwrap();
        let _lock = hold_aside(&store);
        assert!(forget(sp.player(), &store).is_err());
        assert!(store.note_text(&stale_slot(ME)).is_some(), "nothing was removed");
    }

    fn aged(n: Note, secs_ago: u64) -> Note {
        Note { since: unix_now() - secs_ago, ..n }
    }

    #[test]
    fn a_note_older_than_a_day_is_only_reported_and_removed() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.sub = 0);
        store.save_note(&aged(auto_note(), STALE_AFTER + 60)).unwrap();
        let Recovery::Done(Some(m)) = recover_locked(&sp, &store) else { panic!("should be said") };
        assert!(m.contains("too long ago") && m.contains("sub was 4") && m.contains("24 hours ago") && m.contains("Sonos app"), "{m}");
        assert!(sp.writes().is_empty(), "nothing is put back from a note that old");
        assert_eq!((sp.state().sub, store.note_count()), (0, 0));
        // a day less a minute is still worth acting on
        store.save_note(&aged(auto_note(), STALE_AFTER - 60)).unwrap();
        recover_locked(&sp, &store);
        assert_eq!(sp.state().sub, 4);
    }

    fn volume_note(before: i64, wrote: i64) -> Note {
        Note { job: Job::Auto { before: vec![(Setting::Volume, Value::Level(before))], wrote: vec![(Setting::Volume, Value::Level(wrote))], group: None, played: None }, ..auto_note() }
    }

    fn ceiling_of(store: &MemStore, level: i64) {
        store.save_ceilings(&crate::domain::ceiling::with(&[], ME, "Fake Room", Some(level))).unwrap();
    }

    #[test]
    fn a_volume_put_back_from_a_note_never_goes_above_the_rooms_ceiling() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.volume = 5);
        ceiling_of(&store, 25);
        // the rule had the volume at 5; before it, it was 60: back to the ceiling, not to 60
        store.save_note(&volume_note(60, 5)).unwrap();
        let Recovery::Done(Some(m)) = recover_locked(&sp, &store) else { panic!("should be said") };
        assert_eq!(sp.state().volume, 25, "{m}");
        assert_eq!(sp.values_written(Setting::Volume), [Value::Level(25)]);
        assert_eq!(store.note_count(), 0);
        // a volume under the ceiling comes back as it was
        sp.edit(|s| s.volume = 5);
        store.save_note(&volume_note(20, 5)).unwrap();
        recover_locked(&sp, &store);
        assert_eq!(sp.state().volume, 20);
    }

    #[test]
    fn when_the_ceilings_cannot_be_read_the_volume_from_a_note_stays_where_it_is_and_says_so() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.volume = 5);
        store.fail_ceiling_loads.store(true, std::sync::atomic::Ordering::SeqCst);
        // a sub in the same note still goes back
        store.save_note(&Note { job: Job::Auto { before: vec![(Setting::Volume, Value::Level(60)), (Setting::Sub, Value::Level(4))], wrote: vec![(Setting::Volume, Value::Level(5)), (Setting::Sub, Value::Level(0))], group: None, played: None }, ..auto_note() }).unwrap();
        sp.edit(|s| s.sub = 0);
        let Recovery::Done(Some(m)) = recover_locked(&sp, &store) else { panic!("should be said") };
        assert!(sp.values_written(Setting::Volume).is_empty() && sp.state().volume == 5, "{m}");
        assert_eq!(sp.state().sub, 4);
        assert!(m.contains("The volume stays as it is"), "{m}");
    }

    fn fade_note(started: bool) -> Note {
        Note { job: Job::Fade(crate::domain::note::Fade { before: 30, low: 0, high: 30, started, restore: true }), ..auto_note() }
    }

    #[cfg(feature = "measure")]
    #[test]
    fn the_words_for_a_source_selected_again_but_not_started_are_exact_for_every_kind() {
        let said = |uri: &str| source_not_started(uri);
        assert_eq!(said("x-sonosapi-stream:s1?sid=254&sn=7"), "The radio is selected again, but it is not started. If it was playing, start it again yourself, in the Sonos app.");
        assert_eq!(said("x-rincon-queue:RINCON_FAKE01400#0"), "The queue is selected again, but it is not started. If it was playing, start it again yourself, in the Sonos app.");
        assert_eq!(said("x-rincon-stream:RINCON_FAKE01400"), "The line-in is selected again, but it is not started. If it was playing, start it again yourself, in the Sonos app.");
        assert_eq!(said("x-sonos-vli:RINCON_FAKE01400:2,spotify:6f3a9c"), "What played before is selected again, but it is not started. If it was playing, start it again yourself, in the Sonos app.");
        // no address is ever part of the words
        assert!(!said("x-sonosapi-stream:s1?sid=254&sn=7").contains("sid="));
    }

    #[test]
    fn a_fade_note_from_hours_ago_pauses_no_music_and_writes_no_volume() {
        use crate::domain::note::FADE_FRESH;
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.volume = 12);
        sp.set_now(crate::domain::NowPlaying { state: crate::domain::Play::Playing, ..Default::default() });
        // yesterday's fade: the volume is inside its range and the music plays, and neither is touched
        store.save_note(&aged(fade_note(true), FADE_FRESH + 60)).unwrap();
        let Recovery::Done(Some(m)) = recover_locked(&sp, &store) else { panic!("should be said") };
        assert!(m.contains("cut short 6 hours ago") && m.contains("left as they are") && m.contains("before the fade was 30") && m.contains("Sonos app"), "{m}");
        assert!(sp.writes().is_empty() && sp.actions().is_empty(), "{:?} {:?}", sp.writes(), sp.actions());
        assert_eq!((sp.state().volume, store.note_count()), (12, 0));
        // a fade from minutes ago is put back as before: the music is paused first, then the volume
        store.save_note(&aged(fade_note(true), FADE_FRESH - 60)).unwrap();
        recover_locked(&sp, &store);
        assert_eq!(sp.actions(), ["pause"]);
        assert_eq!(sp.state().volume, 30);
        assert_eq!(store.note_count(), 0);
    }

    fn keep_ceiling(store: &MemStore, sp: &FakeSpeaker, level: i64) {
        let p = sp.player();
        store.save_ceilings(&crate::domain::ceiling::with(&[], &p.uuid, &p.room, Some(level))).unwrap();
    }

    #[test]
    fn a_fade_is_put_back_under_a_ceiling_set_since_and_is_put_back_when_the_ceilings_cannot_be_read() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.volume = 12);
        keep_ceiling(&store, &sp, 20);
        store.save_note(&aged(fade_note(false), 60)).unwrap();
        recover_locked(&sp, &store);
        assert_eq!(sp.state().volume, 20, "the volume from before was 30");
        // the ceilings can't be read: the speaker is still put back, and that matters more
        sp.edit(|s| s.volume = 12);
        store.fail_ceiling_loads.store(true, std::sync::atomic::Ordering::SeqCst);
        store.save_note(&aged(fade_note(false), 60)).unwrap();
        recover_locked(&sp, &store);
        assert_eq!((sp.state().volume, store.note_count()), (30, 0));
    }

    #[cfg(feature = "measure")]
    #[test]
    fn a_killed_measurement_puts_the_volume_back_under_a_ceiling_set_since_and_still_when_the_ceilings_cannot_be_read() {
        use crate::domain::note::Measure;
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let m = || Measure { volume: 33, set_volume: 20, change: crate::domain::Change::trueplay(), was: Value::On(true), null: true, media: None, named: None, open_setting: false, only_setting: false, fallback: String::new(), ours: None, group: None };
        let note = || Note { room: ME.into(), name: "Fake Room".into(), since: unix_now(), job: Job::Measure(Box::new(m())) };
        sp.edit(|s| s.volume = 20);
        keep_ceiling(&store, &sp, 25);
        store.save_note(&note()).unwrap();
        recover_locked(&sp, &store);
        assert_eq!(sp.state().volume, 25);
        sp.edit(|s| s.volume = 20);
        store.fail_ceiling_loads.store(true, std::sync::atomic::Ordering::SeqCst);
        store.save_note(&note()).unwrap();
        recover_locked(&sp, &store);
        assert_eq!(sp.state().volume, 33);
    }

    #[test]
    fn a_note_dated_in_the_future_is_not_believed() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.sub = 0);
        store.save_note(&Note { since: unix_now() + 3 * 3600, ..auto_note() }).unwrap();
        let Recovery::Done(Some(m)) = recover_locked(&sp, &store) else { panic!("should be said") };
        assert!(m.contains("couldn't be used") && m.contains("future"), "{m}");
        assert!(sp.writes().is_empty());
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_note_that_cannot_be_read_right_now_is_kept_and_says_how_to_skip_it() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        store.save_note(&auto_note()).unwrap();
        store.fail_note_reads.store(true, std::sync::atomic::Ordering::SeqCst);
        let Recovery::Pending(m) = recover_locked(&sp, &store) else { panic!("should be pending") };
        assert!(m.starts_with("The speaker is not back yet.") && m.contains("can't be read right now"), "{m}");
        assert_eq!(store.note_count(), 1, "a disk that is slow today does not cost the note");
        assert!(sp.writes().is_empty());
    }

    #[test]
    fn every_stuck_message_names_the_note_and_the_way_out() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        store.save_note(&auto_note()).unwrap();
        sp.fail_reads(true);
        let Recovery::Pending(unreachable) = recover_locked(&sp, &store) else { panic!() };
        sp.fail_reads(false);
        sp.edit(|s| s.sub = 0);
        sp.fail_writes_of(Setting::Sub);
        let Recovery::Pending(not_back) = recover_locked(&sp, &store) else { panic!() };
        store.fail_note_reads.store(true, std::sync::atomic::Ordering::SeqCst);
        let Recovery::Pending(unread) = recover_locked(&sp, &store) else { panic!() };
        // a note that can't be read may be in either slot, so both files are named
        for (m, file) in [
            (unreachable, format!("delete memory/notes/{ME}.json. That works even when the speaker is off.")),
            (not_back, format!("delete memory/notes/{ME}.json. That works even when the speaker is off.")),
            (unread, format!("delete memory/notes/{ME}.json and memory/notes/{ME}-job.json. That works even when the speaker is off.")),
        ] {
            assert!(m.starts_with("The speaker is not back yet."), "{m}");
            assert!(m.contains(&file) && m.contains(&crate::app::regroup::shell_word("Fake Room")), "the file first, then the command with the room: {m}");
        }
    }

    /// The command a person pastes, and the made-up language's version of every message a run can end with.
    fn hint() -> String {
        format!("sonostune recover --forget --room {}", crate::app::regroup::shell_word("Fake Room"))
    }

    #[test]
    fn the_way_out_has_no_invisible_marks_so_a_pasted_command_matches_the_room() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        store.save_note(&auto_note()).unwrap();
        sp.fail_reads(true);
        let Recovery::Pending(m) = recover_locked(&sp, &store) else { panic!() };
        assert!(m.contains(&hint()), "{m}");
        assert!(!m.contains(['\u{2068}', '\u{2069}']), "{m:?}");
        // the same for a room whose name needs escaping, and for the lock message
        let (sp, store) = (FakeSpeaker::with_room(r#"The "Den""#), MemStore::default());
        store.save_note(&auto_note()).unwrap();
        store.fail_locks.store(true, std::sync::atomic::Ordering::SeqCst);
        let Looked::LockFailed(m) = recover(&sp, &store) else { panic!() };
        assert!(m.contains(&format!("sonostune recover --forget --room {}", crate::app::regroup::shell_word(r#"The "Den""#))) && !m.contains(['\u{2068}', '\u{2069}']), "{m:?}");
    }

    #[test]
    fn a_speaker_that_is_not_back_is_a_variant_not_a_phrase() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        store.save_note(&auto_note()).unwrap();
        sp.fail_reads(true);
        assert!(matches!(recover(&sp, &store), Looked::Stuck(_)));
        // and one that is back is only news
        sp.fail_reads(false);
        sp.edit(|s| s.sub = 0);
        assert!(matches!(recover(&sp, &store), Looked::Said(_)));
        assert_eq!(Told::Stuck("a".into()).into_result(), Err("a".into()));
        assert_eq!(Told::News("b".into()).into_result(), Ok("b".into()));
    }

    #[test]
    fn in_another_language_the_messages_change_and_the_commands_and_what_counts_as_stuck_do_not() {
        crate::i18n::tests::in_language("xx", || {
            let (sp, store) = (FakeSpeaker::new(), MemStore::default());
            sp.edit(|s| s.sub = 0);
            // stuck: a speaker that can't be reached
            store.save_note(&auto_note()).unwrap();
            sp.fail_reads(true);
            let Looked::Stuck(m) = recover(&sp, &store) else { panic!("still stuck, whatever the words are") };
            assert!(m.starts_with("xx: The speaker is not back yet. xx: A run for Fake Room ended halfway"), "{m}");
            assert!(m.contains(&hint()) && m.contains("xx: To skip the put-back, delete "), "the command is made by the program: {m}");
            assert!(!m.contains(['\u{2068}', '\u{2069}']), "{m:?}");
            assert_eq!(store.note_count(), 1);
            // put back, and told so
            sp.fail_reads(false);
            let Looked::Said(m) = recover(&sp, &store) else { panic!() };
            assert!(m.starts_with("xx: Last time automatic profiles for Fake Room ended") && m.contains("xx: Put back: xx: xx: sub to +4"), "{m}");
            assert_eq!((sp.state().sub, store.note_count()), (4, 0));
            // a note too old, with a plural that Fluent makes
            store.save_note(&aged(auto_note(), STALE_AFTER + 60)).unwrap();
            let Recovery::Done(Some(m)) = recover_locked(&sp, &store) else { panic!() };
            assert!(m.starts_with("xx: A note about a run for Fake Room") && m.contains("24 hours ago"), "{m}");
            // forgetting
            assert_eq!(forget(sp.player(), &store).unwrap(), "xx: There is no note for Fake Room. Nothing to forget.");
            assert_eq!(no_note("full disk").split(' ').next(), Some("xx:"));
        });
    }

    #[test]
    fn one_minute_is_not_one_minutes() {
        assert_eq!((ago(60), ago(61), ago(125), ago(3 * 3600), ago(3 * 86_400)), ("1 minute".into(), "1 minute".into(), "2 minutes".into(), "3 hours".into(), "3 days".into()));
        assert_eq!(ago(0), "1 minute");
        assert_eq!(ago(2 * 86_400 - 1), "47 hours");
    }

    #[test]
    fn forgetting_removes_the_note_says_what_it_held_and_puts_nothing_back() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.sub = 0);
        store.save_note(&auto_note()).unwrap();
        let said = forget(sp.player(), &store).unwrap();
        assert!(said.contains("Removed the note for Fake Room") && said.contains("sub was 4") && said.contains("Nothing was put back"), "{said}");
        assert_eq!((store.note_count(), sp.state().sub), (0, 0));
        assert!(sp.writes().is_empty());
        assert!(forget(sp.player(), &store).unwrap().contains("There is no note"));
        // a note nobody can read is thrown away too, and says so
        store.put_note_text(ME, "garbage");
        assert!(forget(sp.player(), &store).unwrap().contains("couldn't be read"));
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn forgetting_does_not_pull_a_note_out_from_under_a_run_that_is_using_it() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        store.save_note(&auto_note()).unwrap();
        let _running = store.lock_auto(ME).unwrap().got().unwrap();
        let e = forget(sp.player(), &store).unwrap_err().to_string();
        assert!(e.contains("is working with") && e.contains("try again"), "{e}");
        assert_eq!(store.note_count(), 1);
    }


    #[test]
    fn a_lock_that_cannot_be_taken_is_told_apart_from_a_lock_held_by_another_run() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.sub = 0);
        store.save_note(&auto_note()).unwrap();
        store.fail_locks.store(true, std::sync::atomic::Ordering::SeqCst);
        let Looked::LockFailed(m) = recover(&sp, &store) else { panic!("should be a lock failure") };
        assert!(m.contains("couldn't take the room's lock") && m.contains(&format!("memory/notes/{ME}.json")) && m.contains(&format!("--forget --room {}", crate::app::regroup::shell_word("Fake Room"))), "{m}");
        assert!(sp.writes().is_empty());
        assert_eq!(store.note_count(), 1);
        store.fail_locks.store(false, std::sync::atomic::Ordering::SeqCst);
        store.foreign.lock().unwrap().push(ME.to_string());
        assert_eq!(recover(&sp, &store), Looked::Busy);
    }

    #[test]
    fn a_note_that_cannot_be_removed_is_never_called_removed() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        store.fail_note_clears.store(true, std::sync::atomic::Ordering::SeqCst);
        // forget
        store.save_note(&auto_note()).unwrap();
        let e = forget(sp.player(), &store).unwrap_err().to_string();
        assert!(e.contains("couldn't be removed") && e.contains(&format!("memory/notes/{ME}.json")) && !e.contains("Removed the note"), "{e}");
        // a note nobody can use
        store.put_note_text(ME, "garbage");
        let Recovery::Done(Some(m)) = recover_locked(&sp, &store) else { panic!() };
        assert!(m.contains("couldn't be used") && m.contains("couldn't be removed") && !m.contains("We removed it"), "{m}");
        // an old note
        store.save_note(&aged(auto_note(), STALE_AFTER + 60)).unwrap();
        let Recovery::Done(Some(m)) = recover_locked(&sp, &store) else { panic!() };
        assert!(m.contains("couldn't be removed") && !m.contains("and removed the note"), "{m}");
        // a speaker that is fine already
        sp.edit(|s| s.sub = 4);
        store.save_note(&auto_note()).unwrap();
        let Recovery::Done(Some(m)) = recover_locked(&sp, &store) else { panic!() };
        assert!(m.contains("couldn't be removed"), "{m}");
        // and one that was put back
        sp.edit(|s| s.sub = 0);
        let Recovery::Done(Some(m)) = recover_locked(&sp, &store) else { panic!() };
        assert!(m.contains("Put back") && m.contains("couldn't be removed"), "{m}");
    }


    #[test]
    fn a_room_name_with_odd_characters_makes_a_recover_command_that_still_works() {
        use crate::app::regroup::shell_word;
        for name in ["Living Room", "Tom's Den", "Den!", "Costs $5", r#"The "Den""#, "a`b\\c"] {
            let (sp, store) = (FakeSpeaker::with_room(name), MemStore::default());
            store.save_note(&auto_note()).unwrap();
            sp.fail_reads(true);
            let Recovery::Pending(m) = recover_locked(&sp, &store) else { panic!() };
            assert!(m.contains(&format!("sonostune recover --forget --room {}", shell_word(name))), "{name}: {m}");
        }
        if !cfg!(windows) {
            let (sp, store) = (FakeSpeaker::with_room("Tom's Den!"), MemStore::default());
            store.save_note(&auto_note()).unwrap();
            sp.fail_reads(true);
            let Recovery::Pending(m) = recover_locked(&sp, &store) else { panic!() };
            assert!(m.contains(r"--room 'Tom'\''s Den!'"), "{m}");
        }
    }

}
