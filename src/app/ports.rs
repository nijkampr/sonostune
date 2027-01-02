//! The ports: what the use cases need from the outside world. The UPnP
//! speaker, the settings folder, the file server and the microphone each
//! implement one; the use-case tests run against in-memory fakes.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Receiver;
use std::time::Duration;

use crate::domain::auto::AutoFile;
use crate::domain::ceiling::Ceiling;
use crate::domain::clock::ClockFile;
use crate::i18n::msg;
use crate::domain::alarm::{Alarm, AlarmList};
use crate::domain::library::Page;
use crate::domain::musicserver::{Listing, Server};
use crate::domain::history::Entry as Played;
use crate::domain::note::Note;
use crate::domain::paused::Paused;
use crate::domain::link::Link;
use crate::domain::tuning::{Field, Tuning};
use crate::domain::tracklist::{QueueEntry, TrackInfo};
use crate::domain::{AudioFormat, Media, NowPlaying, Player, Setting, Sound, State, Value};
use crate::R;

/// One speaker (the main unit of a room).
pub trait Speaker: Send + Sync {
    fn player(&self) -> &Player;
    /// Everything in one go. A setting the speaker doesn't have reads as its
    /// default; a setting we failed to read fails the whole read.
    fn read(&self) -> R<State>;
    fn write(&self, setting: Setting, value: Value) -> R<()>;
    /// The speaker's software version as it names it, read from its description (a read: nothing changes and nothing
    /// plays). None when it can't say. Never anything else from the description.
    fn software(&self) -> Option<String> {
        None
    }
    /// The battery of this speaker: how full and whether it charges. `Absent` for a speaker without one, `Unreadable` when it may
    /// have one and did not answer. A read (nothing changes, nothing plays); only a Move or a Roam is asked, so other speakers
    /// cost nothing extra.
    fn battery(&self) -> crate::domain::battery::Reading {
        self.read().map_or(crate::domain::battery::Reading::Unreadable, |s| s.battery)
    }
    /// Just the TV audio format: cheap enough to poll.
    fn input_format(&self) -> R<AudioFormat>;
    /// Does this speaker have a line-in? Asked cheaply, so the window can ask it of every room. None when
    /// it can't be told right now.
    fn has_line_in(&self) -> Option<bool> {
        self.read().ok().map(|s| s.caps.line_in)
    }
    /// Is this speaker's volume set to fixed, so it ignores volume commands? Asked cheaply. None when it can't be told
    /// right now: a volume change then goes on as it always did.
    fn has_fixed_volume(&self) -> Option<bool> {
        self.read().ok().map(|s| s.caps.fixed_volume)
    }
    /// The same, from the last answer, for what runs often (a slider, a key press). Asked only when it was never asked; the
    /// window's poll keeps it fresh. None when it can't be told.
    fn last_known_fixed(&self) -> Option<bool> {
        self.has_fixed_volume()
    }
    fn media(&self) -> R<Media>;
    fn set_media(&self, media: &Media) -> R<()>;
    /// Point the speaker at a URL and start it.
    fn play_url(&self, url: &str, title: &str) -> R<()>;
    /// Point the speaker at a web link (a radio stream or a song file) and start it. `uri` is
    /// the address as the speaker wants it; `live` says it is a stream with no end.
    fn play_web(&self, uri: &str, title: &str, _live: bool) -> R<()> {
        self.play_url(uri, title)
    }
    fn play(&self) -> R<()>;
    /// Carry on after a pause: the same as `play`, but a refusal is put in plain words.
    fn resume(&self) -> R<()> {
        self.play()
    }
    fn stop(&self) -> R<()>;
    /// PLAYING, STOPPED, ...
    fn transport(&self) -> R<String>;
    /// What's playing: the track, the source and how far in it is. A file from
    /// sonostune reads as a plain web stream; the use case settles that.
    fn now_playing(&self) -> R<NowPlaying>;
    fn pause(&self) -> R<()>;
    fn next(&self) -> R<()>;
    fn previous(&self) -> R<()>;
    /// Jump to a time in the track.
    fn seek(&self, to: Duration) -> R<()>;
    /// Go to this track of the queue (counted from 1) without starting it. The speaker must be on its queue.
    fn seek_track(&self, _number: usize) -> R<()> {
        Err(msg!("speaker-cant-pick-track").into())
    }
    /// The names of the other rooms in this room's group, asked fresh (never
    /// from a cache): noise plays in all of them. Fails when it can't tell.
    fn grouped_with(&self) -> R<Vec<String>>;
    /// The main unit that leads the group the room with main unit `uuid` is in
    /// (that room's own unit when it is alone), asked fresh. Any speaker can
    /// answer: every one reports the layout of the whole house.
    fn coordinator_of(&self, uuid: &str) -> R<String>;
    /// Which speaker does which job in this room (front, rears, a Sub, the two halves of a pair), asked fresh. A read:
    /// nothing is ever sent to change it. Nothing when it can't be told.
    fn channels(&self) -> R<crate::domain::channels::Channels> {
        Ok(crate::domain::channels::Channels::None)
    }
    /// Every room's main player, from the room layout this speaker reports,
    /// asked fresh. Much quicker than searching the network. Fails when it can't tell.
    fn layout_rooms(&self) -> R<Vec<Player>> {
        Err(msg!("speaker-cant-list-rooms").into())
    }
    /// The unit id of the device that answers at `address`, read fresh from its own description. Before a room is
    /// joined at an address from an old note, this says whether that address still belongs to the room we remember.
    fn identify(&self, _address: &str) -> R<String> {
        Err(msg!("speaker-cant-identify").into())
    }
    /// Does the device at this speaker's own address still answer as this room? A speaker that has no address of its own (the
    /// demo) is always the room. The service asks before it writes, because two speakers can swap addresses.
    fn identity(&self) -> Identity {
        Identity::Same
    }
    /// Make this room play together with the group led by `coordinator_uuid`.
    fn join(&self, coordinator_uuid: &str) -> R<()>;
    /// Take this room out of its group, so it plays on its own.
    fn leave(&self) -> R<()>;
    /// The volume of one room (any speaker answers for it), asked fresh.
    fn room_volume(&self, _room: &Player) -> R<i64> {
        Err(msg!("speaker-cant-change-rooms").into())
    }
    /// Is the volume of one room (any speaker answers for it) set to fixed? None when it can't be told.
    fn room_has_fixed_volume(&self, _room: &Player) -> Option<bool> {
        None
    }
    /// The same, from the last answer (for the window's levels and the ceiling loop). Asked only when never asked, or when
    /// the answer is a minute old.
    fn room_last_known_fixed(&self, room: &Player) -> Option<bool> {
        self.room_has_fixed_volume(room)
    }
    /// Set the volume of one room (any speaker answers for it), on that room alone.
    fn set_room_volume(&self, _room: &Player, _volume: i64) -> R<()> {
        Err(msg!("speaker-cant-change-rooms").into())
    }
    /// The volume of the whole group the room `lead` leads. Only the room that leads a group can be asked.
    fn group_volume(&self, _lead: &Player) -> R<i64> {
        Err(msg!("speaker-cant-change-rooms").into())
    }
    /// Make the group led by `lead` note how loud each room is now. Sonos wants this before every
    /// `set_group_volume`: it is how the balance between the rooms is kept.
    fn snapshot_group_volume(&self, _lead: &Player) -> R<()> {
        Err(msg!("speaker-cant-change-rooms").into())
    }
    /// Set the volume of the whole group led by `lead`; the rooms keep their balance.
    fn set_group_volume(&self, _lead: &Player, _volume: i64) -> R<()> {
        Err(msg!("speaker-cant-change-rooms").into())
    }
    /// Move the volume of one room up or down by `delta` in one request, and say how loud it is now. The speaker
    /// keeps the result between 0 and 100. This does not depend on the level we last saw, which is why the
    /// plus and minus buttons and the phone's keys use it.
    fn step_room_volume(&self, _room: &Player, _delta: i64) -> R<i64> {
        Err(msg!("speaker-cant-change-rooms").into())
    }
    /// The same for the whole group led by `lead`. Call `snapshot_group_volume` first, as for `set_group_volume`.
    fn step_group_volume(&self, _lead: &Player, _delta: i64) -> R<i64> {
        Err(msg!("speaker-cant-change-rooms").into())
    }
    /// Turn the sound of one room (any speaker answers for it) off or on, on that room alone. The volume is left as it is.
    fn set_room_mute(&self, _room: &Player, _muted: bool) -> R<()> {
        Err(msg!("speaker-cant-change-rooms").into())
    }
    /// The same for the whole group led by `lead`: every room of it.
    fn set_group_mute(&self, _lead: &Player, _muted: bool) -> R<()> {
        Err(msg!("speaker-cant-change-rooms").into())
    }
    /// Make another room (any speaker answers for it) play together with the group led by
    /// `coordinator_uuid`. Used to put a group back together after this room led it.
    fn join_room(&self, _room: &Player, _coordinator_uuid: &str) -> R<()> {
        Err(msg!("speaker-cant-change-rooms").into())
    }
    /// Take another room (any speaker answers for it) out of its group, so it plays on its own. Used to put a
    /// group back after this room led it.
    fn leave_room(&self, _room: &Player) -> R<()> {
        Err(msg!("speaker-cant-change-rooms").into())
    }
    /// Hand the lead of the group led by `lead` to the room with main unit `new_lead_uuid`, which is in that group.
    /// The music, the place in it and the queue go along, the room that led leaves the group and plays on its own,
    /// and the rest of the group follows the new leader. Any speaker answers for it.
    fn hand_over(&self, _lead: &Player, _new_lead_uuid: &str) -> R<()> {
        Err(msg!("speaker-cant-change-rooms").into())
    }
    /// Stop the music after this long; None cancels the timer.
    fn set_sleep_timer(&self, after: Option<Duration>) -> R<()>;
    /// How long is left on the sleep timer; None when none is set.
    fn sleep_timer(&self) -> R<Option<Duration>>;
    /// Shuffle, repeat and crossfade as the speaker has them, asked fresh. They belong to the queue of the speaker that leads the
    /// group: ask that one. A refusal is a `SaidNo`.
    fn play_modes(&self) -> R<crate::domain::playmode::Modes> {
        Err(msg!("speaker-cant-change-rooms").into())
    }
    /// Put the speaker in this play mode (shuffle and repeat together). A mode we don't know goes back as it came.
    fn set_play_mode(&self, _mode: &crate::domain::playmode::Mode) -> R<()> {
        Err(msg!("speaker-cant-change-rooms").into())
    }
    /// Turn crossfade on or off.
    fn set_crossfade(&self, _on: bool) -> R<()> {
        Err(msg!("speaker-cant-change-rooms").into())
    }
    /// A list the speaker keeps itself, one page at a time: "FV:2" (the Sonos
    /// favourites), "SQ:" (the Sonos playlists) or "Q:0" (the queue).
    fn browse(&self, _id: &str, _start: usize, _count: usize) -> R<Page> {
        Err(msg!("speaker-cant-browse").into())
    }
    /// Delete the Sonos playlist with this id (`SQ:5`). It can't be put back. The caller has checked that the id is a Sonos
    /// playlist's: this sends what it is given.
    fn delete_playlist(&self, _id: &str) -> R<()> {
        Err(msg!("speaker-cant-edit-playlists").into())
    }
    /// Point the speaker at something and start it. A refusal is put in plain words.
    fn play_media(&self, item: &Media) -> R<()> {
        self.set_media(item)?;
        self.play()
    }
}

/// Why a lock could not be had.
#[derive(Debug)]
pub enum Unlocked {
    /// Another sonostune held it for the whole wait. Nothing is wrong: the next try may work.
    Held,
    /// The lock could not be looked at (no settings folder, a folder that can't be written, a file where the lock folder
    /// should be). Waiting does not help: the error says why.
    Failed(Box<dyn std::error::Error + Send + Sync>),
}

/// Run `f` while holding the lock called `name` (a lock file, like a room's, so another sonostune on this computer waits too).
/// Waits up to 3 seconds for a lock that is held; then `f` did not run, and the answer says whether the lock was held or could not
/// be looked at. For a small change to a shared file that is read, changed and written again.
pub fn try_locked<T>(store: &dyn Store, name: &str, f: impl FnOnce() -> T) -> Result<T, Unlocked> {
    let until = std::time::Instant::now() + Duration::from_secs(3);
    loop {
        match store.lock_raw(name) {
            Ok(LockOutcome::Got(lock)) => {
                let out = f();
                drop(lock);
                return Ok(out);
            }
            Ok(_) if std::time::Instant::now() < until => std::thread::sleep(Duration::from_millis(5)),
            Ok(_) => return Err(Unlocked::Held),
            Err(e) => return Err(Unlocked::Failed(e)),
        }
    }
}

/// [try_locked] for a caller that only needs to know whether it ran: None when the lock was held or could not be looked at.
pub fn locked<T>(store: &dyn Store, name: &str, f: impl FnOnce() -> T) -> Option<T> {
    try_locked(store, name, f).ok()
}

/// [try_locked] for a change that can fail itself: a lock that stays held is the error [ListBusy], and a lock that can't be looked
/// at is its own error, with its own text.
pub fn locked_change<T>(store: &dyn Store, name: &str, f: impl FnOnce() -> R<T>) -> R<T> {
    match try_locked(store, name, f) {
        Ok(done) => done,
        Err(Unlocked::Held) => ListBusy::failed(),
        Err(Unlocked::Failed(e)) => Err(e),
    }
}

/// The name of the lock that every change to the rules file works under, between reading it and writing it.
pub(crate) const AUTO_LIST: &str = "auto-list";

/// Read the rules file, change it and write it again, with the file's lock held, so that two sonostune programs (the
/// window and a terminal, the service) never write over each other's change. This is the only way to write the rules file:
/// a test (`only_change_auto_saves_the_rules_file`) fails for a writer that goes round it.
/// `f` changes the file and says whether it must be written (`true`) and what to hand back. Nothing in `f` may ask the
/// speaker anything or take this lock again: the lock is held for a few milliseconds, and not twice by one thread.
/// A file that can't be read is not changed (it is never taken for an empty one): the error says why.
pub fn change_auto<T>(store: &dyn Store, f: impl FnOnce(&mut AutoFile) -> R<(T, bool)>) -> R<T> {
    change_auto_from(store, None, f)
}

/// [change_auto], for a change that must go through even when the file can't be read: `unreadable` is what `f` sees then. For
/// putting back a whole file (a restore, and its undo), where the old file is what is wanted.
pub fn change_auto_from<T>(store: &dyn Store, unreadable: Option<AutoFile>, f: impl FnOnce(&mut AutoFile) -> R<(T, bool)>) -> R<T> {
    locked_change(store, AUTO_LIST, || {
        let mut file = match (store.load_auto(), unreadable) {
            (Ok(file), _) => file,
            (Err(_), Some(fallback)) => fallback,
            (Err(e), None) => return Err(e),
        };
        let (out, changed) = f(&mut file)?;
        if changed {
            store.save_auto(&file)?;
        }
        Ok(out)
    })
}

/// Who answers at a speaker's address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Identity {
    /// The room we mean.
    Same,
    /// Another speaker: the address changed hands.
    Other,
    /// Nothing answered, so it can't be told.
    Silent,
}

/// Everything the window asks of a speaker: the buttons and settings, the queue and the alarms. The UPnP speaker is
/// one; so is the made-up speaker of the demo.
pub trait Device: QueueSpeaker + AlarmClock {}

impl<T: QueueSpeaker + AlarmClock> Device for T {}

/// A speaker's own play queue (the list the Sonos app shows).
pub trait QueueSpeaker: Speaker {
    /// How many tracks are in the queue now, asked fresh.
    fn queue_size(&self) -> R<usize>;
    /// Empty the queue. It can't be put back.
    fn clear_queue(&self) -> R<()>;
    /// Put these at the end of the queue, in order.
    fn add_to_queue(&self, items: &[QueueEntry]) -> R<()>;
    /// Put one address at the end of the queue with the metadata it came with
    /// (a favourite's playlist or album, listed by the speaker itself).
    fn add_item_to_queue(&self, item: &Media) -> R<()>;
    /// Put one address in the queue with its metadata, so that its tracks start at place `at` (counted from 1) and the tracks
    /// from there on move down. 0 puts it at the end. Nothing that plays is touched. A list may open into many tracks.
    fn insert_item_in_queue(&self, item: &Media, at: usize) -> R<()>;
    /// Switch the speaker to its queue, from the first track, and play.
    fn play_queue(&self) -> R<()>;
    /// `count` tracks of the queue from track `start` (counted from 1), asked
    /// fresh, with how many there are and the speaker's number for this state
    /// of the queue (the update id).
    fn read_queue(&self, start: usize, count: usize) -> R<QueuePage>;
    /// The number of the track playing, when the speaker is playing from its queue.
    fn current_track(&self) -> R<Option<usize>>;
    /// Take `count` tracks out from track `first` on (counted from 1). `update_id` is
    /// the one the last read gave: a queue that changed since is refused, with a
    /// `SaidNo`, instead of the wrong tracks going.
    fn remove_tracks(&self, first: usize, count: usize, update_id: u64) -> R<()>;
    /// Move `count` tracks from track `first` on to in front of track `before`,
    /// counted in the queue as it is before the move. Refused like `remove_tracks`.
    fn move_tracks(&self, first: usize, count: usize, before: usize, update_id: u64) -> R<()>;
    /// Switch the speaker to its queue, at this track (counted from 1), and play.
    fn play_track(&self, number: usize) -> R<()>;
    /// Switch the speaker to its queue and go to this track (counted from 1), without playing it. A
    /// speaker that was paused or stopped stays so.
    fn queue_to_track(&self, number: usize) -> R<()>;
    /// Keep the queue as a Sonos playlist with this name.
    fn save_queue(&self, name: &str) -> R<()>;
    /// Put these at the end of the queue, in order: each an address the speaker fetches by itself
    /// (from a music server) with the description that came with it.
    fn add_media_to_queue(&self, items: &[Media]) -> R<()>;
}

/// One read of the queue.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueuePage {
    pub tracks: Vec<TrackInfo>,
    /// How many tracks the queue holds, of which this page is a part.
    pub total: usize,
    pub update_id: u64,
}

/// The alarms the speakers share. Every speaker in the house keeps the same
/// list, so any one of them can be asked.
pub trait AlarmClock: Send + Sync {
    /// The alarms of every room, asked fresh.
    fn alarms(&self) -> R<AlarmList>;
    /// Every room's main player, to put a name to an alarm's room.
    fn rooms(&self) -> R<Vec<Player>>;
    /// Make an alarm (its `id` is ignored) and say which number it got.
    fn create(&self, alarm: &Alarm) -> R<String>;
    /// Replace the alarm with the same `id`, field for field.
    fn update(&self, alarm: &Alarm) -> R<()>;
    fn destroy(&self, id: &str) -> R<()>;
    /// What the speaker's own clock says now. None when it can't say (a speaker or a store that has no clock).
    fn time_now(&self) -> R<Option<crate::domain::alarm::SpeakerTime>> {
        Ok(None)
    }
    /// The number of the alarm that rings in this room now, asked of the speaker. None when none rings (or the speaker
    /// can't say).
    fn running_alarm(&self) -> R<Option<String>> {
        Ok(None)
    }
    /// Silence the alarm that rings now and ring again after `minutes`.
    fn snooze(&self, _minutes: u16) -> R<()> {
        Err(Box::new(SaidNo(crate::i18n::msg!("alarm-snooze-cant"))))
    }
}

/// A note that is there but can't be used: too big, not text, garbled, for another room or with values that make
/// no sense. It says why. Any other error from reading a note (a disk that won't answer) is not this: the note may
/// still be good, so it is kept.
#[derive(Debug)]
pub struct BrokenNote(pub String);

impl std::fmt::Display for BrokenNote {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for BrokenNote {}

/// The speaker answered, and the answer was no (a button its source doesn't
/// have right now). The text is for a person. A speaker that could not be
/// reached at all is any other error.
#[derive(Debug)]
pub struct SaidNo(pub String);

impl std::fmt::Display for SaidNo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SaidNo {}

/// The demo has no sound and no speaker to fill: it says so and nothing was changed. Not an answer of a speaker, so a
/// use case that adds to a queue passes it on as it is, and does not tell the person a queue was emptied or added to.
#[derive(Debug)]
pub struct NoSound(pub String);

impl std::fmt::Display for NoSound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NoSound {}

/// The person's own version of one of the four built-in profiles is there but can't be read. Found by type: the command line says
/// it with commands (`Display`), the window and the phone with their button (`control::window_text`), and neither shows more
/// than the file's name where a path would mean nothing.
#[derive(Debug)]
pub struct OwnDamaged {
    /// The one name of the profile.
    pub name: String,
    /// Where the file is, for the command line.
    pub file: String,
}

impl std::fmt::Display for OwnDamaged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let key = &self.name;
        f.write_str(&crate::i18n::msg!("store-own-damaged", name = key.as_str(), file = self.file.as_str(), remove = crate::domain::shell::line("sonostune remove", key, "", crate::domain::shell::quoted), save = crate::domain::shell::line("sonostune save", key, "", crate::domain::shell::quoted)))
    }
}

impl std::error::Error for OwnDamaged {}

/// Why the list of scenes can't be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScenesTrouble {
    /// Written by a newer sonostune: update to use it.
    Newer,
    /// Damaged, too big or not readable.
    Unreadable,
}

/// The list of scenes is there but can't be used, so it is left as it is and never written over. Found by type: the command line says
/// it with the file and what to do (`Display`), the window and the phone with words that name no file (`control::window_text`).
#[derive(Debug)]
pub struct ScenesDamaged {
    pub trouble: ScenesTrouble,
    /// The whole sentence for the command line, with the file's name.
    pub text: String,
}

impl std::fmt::Display for ScenesDamaged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

impl std::error::Error for ScenesDamaged {}

/// Nothing answered at the address: the connection was refused or timed out. Found by type, never by its text,
/// so a translation can't change what the program does with it.
#[derive(Debug)]
pub struct Unreachable {
    pub host: String,
    pub why: String,
}

impl Unreachable {
    pub fn boxed(host: &str, why: &str) -> Box<dyn std::error::Error + Send + Sync> {
        Box::new(Unreachable { host: host.into(), why: why.into() })
    }
}

impl std::fmt::Display for Unreachable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", msg!("net-cant-reach", host = self.host.as_str(), why = self.why.as_str()))
    }
}

impl std::error::Error for Unreachable {}

/// A list that more than one sonostune changes was held by another one for too long. Nothing is wrong with the disk: the next try
/// may work. Told apart by type, never by reading a message.
#[derive(Debug)]
pub struct ListBusy;

impl std::fmt::Display for ListBusy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&crate::i18n::msg!("store-reason-list-busy"))
    }
}

impl std::error::Error for ListBusy {}

impl ListBusy {
    /// The failure of a use case that could not take the list's lock.
    pub fn failed<T>() -> crate::R<T> {
        Err(Box::new(ListBusy))
    }
}

/// Something answered at the address, but it is not a Sonos speaker.
#[derive(Debug)]
pub struct NotASpeaker(pub String);

impl std::fmt::Display for NotASpeaker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", msg!("net-not-a-speaker", host = self.0.as_str()))
    }
}

impl std::error::Error for NotASpeaker {}

/// Why a message for the person could not be kept. Told apart by type, never by reading a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotKept {
    /// Another program holds the list's lock for too long. Nothing is wrong with the disk; the next try may work.
    Busy,
    /// The list can't be written: a full disk, or no rights on the settings folder.
    CantWrite,
}

/// The key of the note slot of a job that works on a room a loop lent it. The loop's own note keeps the room's key.
pub fn job_slot(room: &str) -> String {
    format!("{room}-job")
}

/// The key of the note slot where a note that is too old to put back waits until the message about it is kept for a person
/// (the list could not be written when it was found). Nothing is ever put back from it.
pub fn stale_slot(room: &str) -> String {
    format!("{room}-stale")
}

/// The name of the short lock for a room's place aside (`stale_slot`). Taken with `locked`, by whoever reads, fills or clears
/// that slot. The order of locks, always: the room's lock, then this one, then the list's (`service-left`). It is not the room's
/// lock, because a running loop holds that for as long as it lives.
pub fn aside_lock(room: &str) -> String {
    format!("{room}-aside")
}

/// The answer when the loop for a room asks for its lock.
pub enum LockOutcome {
    /// Ours; dropping this lets go of it.
    Got(Box<dyn Send>),
    /// Something else in this very sonostune holds it (a measurement, or a loop still putting the sound back).
    HeldHere,
    /// Another sonostune holds it.
    HeldElsewhere,
}

impl LockOutcome {
    pub fn got(self) -> Option<Box<dyn Send>> {
        match self {
            LockOutcome::Got(g) => Some(g),
            _ => None,
        }
    }
}

/// What the speaker can tell us about, without being asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventService {
    /// The track, the source and whether it plays.
    Transport,
    /// The volume and the sound settings.
    Rendering,
}

/// The most a notice may hold (bytes). A bigger one is refused.
pub const MAX_NOTICE: usize = 1024 * 1024;
/// The most a notice may hold for a reader that keeps bursts (a tuning watch): a speaker's whole state can be bigger.
pub const MAX_WATCH_NOTICE: usize = 8 * 1024 * 1024;

/// Why the text of a notice wasn't kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// A notice with this many bytes, more than `MAX_NOTICE`. It was turned away.
    TooBig(usize),
    /// A notice that is not text (UTF-8). The wake-up still came.
    NotText,
}

/// The speaker's own notices ("something changed"), for one speaker.
pub trait Events: Send + Sync {
    /// Ask the speaker to send notices about these services. Fails when it
    /// can't (a firewall, say); the caller then keeps asking by itself.
    /// Once `cancel` is set it stops asking and lets go of what it was given
    /// so far (the window was closed in the middle of it).
    fn subscribe(&self, services: &[EventService], cancel: &AtomicBool) -> R<Box<dyn Subscription>>;
}

/// A live subscription. A notice is only a wake-up: it says that something
/// changed, not what. Dropping it ends it, like `shutdown`.
pub trait Subscription: Send {
    /// One `()` per notice. It disconnects when the subscription is gone.
    fn changes(&self) -> &Receiver<()>;
    /// The text of each notice (the speaker's own XML), for the few uses that
    /// read it. Only the newest few are kept, so a reader that never looks
    /// costs nothing. The text arrives before its `()`.
    fn bodies(&self) -> &Receiver<String>;
    /// A notice that was let in but not kept as text, and why.
    fn refused(&self) -> Option<Refused>;
    /// The text of the next notice, waiting up to `wait` for it. Like `bodies().recv_timeout`, but a subscription that
    /// counts what it holds (see `UpnpEvents::keeping_bursts`) is told the text was taken.
    fn next_body(&self, wait: Duration) -> Result<String, std::sync::mpsc::RecvTimeoutError> {
        self.bodies().recv_timeout(wait)
    }
    /// The text of the next notice if one is waiting.
    fn try_body(&self) -> Option<String> {
        self.bodies().try_recv().ok()
    }
    /// The reason for each notice that was turned away since this was last asked, oldest first. Each reason
    /// belongs to one notice (`refused` only says the last one).
    fn take_refused(&self) -> Vec<Refused> {
        self.refused().into_iter().collect()
    }
    /// This subscription never gets a notice, because there is no speaker behind it (the demo). Waiting for a first notice is then pointless,
    /// and nobody is told that updates are slow.
    fn never_notified(&self) -> bool {
        false
    }
    /// How long the speaker keeps the subscription without a renewal.
    fn timeout(&self) -> Duration;
    /// Ask the speaker to keep it for another `timeout`.
    fn renew(&mut self) -> R<()>;
    /// Tell the speaker we're done. Safe to call twice.
    fn shutdown(&mut self);
}

/// What a speaker says about itself, for a note on a saved file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct About {
    pub model: String,
    pub software: String,
}

/// Reading a room's tuning. Read-only: nothing here changes the speaker.
pub trait RoomTuning: Send + Sync {
    fn player(&self) -> &Player;
    fn about(&self) -> R<About>;
    /// The answer to GetRoomCalibrationStatus, every `RoomCalibration*` value in it, as sent.
    fn calibration_status(&self) -> R<Vec<Field>>;
    /// The same for a tuning watch: also the Trueplay flags the speaker calls Sonar. Every element that starts with
    /// `Sonar` or `RoomCalibration` is given; the watch decides which values it keeps.
    fn watch_status(&self) -> R<Vec<Field>> {
        self.calibration_status()
    }
    /// The names of the actions in the speaker's sound service description that hold "Calibration" or "Sonar" (names only).
    /// A speaker that does not describe its service gives none.
    fn calibration_actions(&self) -> R<Vec<String>> {
        Ok(Vec::new())
    }
}

/// A speaker answered a request to listen to it with "service unavailable": it does not let us listen (the speakers
/// bonded to a bar do this). Found by type, never by its text.
#[derive(Debug)]
pub struct WontListen;

impl std::fmt::Display for WontListen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", msg!("tuning-watch-why-refuses"))
    }
}

impl std::error::Error for WontListen {}

/// Where a backup of the whole system is kept: a file anywhere the person chooses.
pub trait BackupFiles: Send + Sync {
    /// Write a new file. One that is already there is never replaced; the error says so and what to do.
    fn write_new(&self, path: &Path, text: &str) -> R<()>;
    /// Read a file whole. A file that is too big to be a backup, or can't be read, gives a sentence that says what to do.
    fn read(&self, path: &Path) -> R<String>;
}

/// Where saved room tunings are kept.
/// Where a tuning watch keeps what it hears while it runs.
pub trait TuningLog: Send + Sync {
    /// Start a new file (never over an older one) and write `header` into it at once. The error names the file.
    fn begin_watch(&self, started_unix: u64, header: &str) -> R<Box<dyn WatchFile>>;
}

/// One watch file, open. Each `append` is on the disk when it returns, so a crash loses nothing that came before.
pub trait WatchFile: Send {
    fn path(&self) -> &Path;
    fn append(&mut self, text: &str) -> R<()>;
}

pub trait TuningStore: Send + Sync {
    /// Save one in a new file (never over an older one), and say where it went.
    fn save_tuning(&self, tuning: &Tuning) -> R<std::path::PathBuf>;
    /// Read one saved file. The error names the file.
    fn load_tuning(&self, path: &Path) -> R<Tuning>;
}

/// One speaker of a room's set (the room's own speaker, a sub, a surround), for sending a tuning. Its address and unit id are
/// kept for the calls and are never shown: a message names the unit by its role.
#[derive(Clone, PartialEq, Eq)]
pub struct Unit {
    pub role: crate::domain::tuning::Role,
    pub address: String,
    pub uuid: String,
}

impl std::fmt::Debug for Unit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Unit({})", self.role.key())
    }
}

/// Why a room's set is not one we send a tuning to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unfit {
    /// The room is a stereo pair.
    StereoPair,
    /// The speaker asked for is only a part of a room (a sub, a surround, the second half of a pair).
    Part,
    /// The layout does not say which speaker does what, or does not list this one.
    Unknown,
}

/// The units of the room, its own speaker first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub units: Vec<Unit>,
    pub unfit: Option<Unfit>,
}

/// How far the two rear speakers are from the listener, as the room reports it. None: the room has no such speaker.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rears {
    pub left: Option<crate::domain::setting::Distance>,
    pub right: Option<crate::domain::setting::Distance>,
}

/// The newer local connection of the speakers (port 1443), as far as sending our own tuning needs it. One line belongs to one
/// room. No call here shows or logs what a speaker answered.
pub trait TuningLine: Send + Sync {
    /// The room this line is for: its own speaker.
    fn room(&self) -> &Player;
    /// The speakers of the room, read fresh. A read: nothing changes.
    fn layout(&self) -> R<Layout>;
    /// What a speaker says about its channels. A read.
    fn device_config(&self, unit: &Unit) -> R<crate::domain::tuning_wire::DeviceConfig>;
    /// Give a speaker a tuning (the message as `tuning_wire::apply_message` made it). Ok only when the speaker says it took it.
    fn apply(&self, unit: &Unit, message: &[u8]) -> R<()>;
    /// Take every tuning off one speaker. Ok only when the speaker says it did.
    fn clear(&self, unit: &Unit) -> R<()>;
    /// What a speaker says about its tuning, and None when it does not say.
    fn status(&self, unit: &Unit) -> Option<crate::domain::nerds::Tuned>;
    /// Switch Trueplay on or off, on the room's own speaker.
    fn switch(&self, on: bool) -> R<()>;
    /// Read the distance of the rear speakers.
    fn rears(&self) -> R<Rears>;
    /// Set the distance of one rear speaker (`Setting::LeftRearDistance` or `RightRearDistance`).
    fn set_rear(&self, which: crate::domain::Setting, to: crate::domain::setting::Distance) -> R<()>;
}

/// Where the record of our own tunings is kept, one per room.
pub trait OwnTunings: Send + Sync {
    /// The record of a room. A room without one (an older settings folder) has an empty one. A file that can't be read is an
    /// error that names it, and it is never written over.
    fn load_own(&self, room: &Player) -> R<crate::domain::own_tuning_record::Record>;
    fn save_own(&self, room: &Player, record: &crate::domain::own_tuning_record::Record) -> R<()>;
    /// Every record there is, and a sentence for each file that could not be read.
    fn all_own(&self) -> R<(Vec<crate::domain::own_tuning_record::Record>, Vec<String>)>;
    /// Whether what is saved is still there after the program ends. The demo keeps it in memory only.
    fn lasts(&self) -> bool {
        true
    }
}

/// What a web server says about a link, from its answer's headers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Probe {
    pub content_type: Option<String>,
    /// The name a radio station gives itself, when it says one.
    pub station: Option<String>,
}

/// A small file read from a web link: a playlist.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WebPage {
    pub content_type: Option<String>,
    pub text: String,
}

/// What a web check says when it runs out of time.
pub fn slow() -> String {
    msg!("web-slow")
}

/// Looking at web links before they are sent to a speaker. Read-only. Each call ends by itself
/// within `within`, which is what is left of the time for the whole check.
pub trait Web: Send + Sync {
    /// Ask the server for the headers of the link, and nothing more. A link that fails says what to do next.
    fn probe(&self, link: &Link, within: Duration) -> R<Probe>;
    /// The text of a small playlist file, with what the server says it is.
    fn read_playlist(&self, link: &Link, within: Duration) -> R<WebPage>;
}

/// The newest published release of sonostune, as the releases page of the project says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    /// The tag, for example "v0.5.0". Only compared, never opened.
    pub tag: String,
    /// The notes of the release, as written there.
    pub notes: String,
}

/// Asking where the newest release is (#211). Read-only, one question, asked only when a person asks.
pub trait Releases: Send + Sync {
    /// The newest published release. Says what to do next when it can't be asked.
    fn latest(&self) -> R<Release>;
}

/// Finding speakers on the network.
pub trait Network {
    /// Every room's main player.
    fn find(&self) -> R<Vec<Player>>;
    /// The main player of the room the speaker at `address` belongs to.
    fn resolve(&self, address: &str) -> R<Player>;
    /// Every room of the house, asked of the speaker at `address` (one address gives the whole house). A speaker that
    /// can't give the room layout is an error here, not a house of one room: a short answer must never stand for the house.
    /// (The in-memory networks of the tests have no layout to read and answer with the one room.)
    fn house(&self, address: &str) -> R<Vec<Player>> {
        self.resolve(address).map(|p| vec![p])
    }
    /// `house`, but taking no longer than `within` (a speaker that does not answer must not hold anyone up).
    fn house_within(&self, address: &str, _within: Duration) -> R<Vec<Player>> {
        self.house(address)
    }
}

/// What a search for speakers found, and how it was made.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Searched {
    /// The Sonos speakers that answered, as addresses we may talk to.
    pub addresses: Vec<String>,
    /// This computer's network connections the search went out from.
    pub sources: Vec<String>,
    /// False where the list of connections can't be read here.
    pub sources_known: bool,
    /// A connection that looks like a VPN is up.
    pub vpn_may_be_on: bool,
    /// The search could not start.
    pub failed: bool,
}

/// What one speaker says about itself in its description, which it gives even with UPnP switched off.
/// `unit` is its id, which holds its hardware address: only for matching, never shown.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Described {
    pub unit: String,
    pub room: String,
    pub model: String,
    pub software: String,
}

/// What one reading of a room's layout gives the system check about the speakers of the room.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mapped {
    /// Who plays which job. `NotRead` when the layout could not be read at all.
    pub channels: crate::domain::channels::Channels,
    /// The units the layout lists with an address on this network (a sub, a rear, the other half of a pair): unit id and address.
    /// A unit the map names that is not here is not listed.
    pub listed: Vec<(String, String)>,
}

/// Looking at the speakers for "check my system". Read-only, and quiet: nothing here changes a speaker or plays a sound.
pub trait Survey: Send + Sync {
    /// Search the network for Sonos speakers.
    fn search(&self) -> Searched;
    /// The description of the speaker at `address`.
    fn describe(&self, address: &str) -> R<Described>;
    /// How the speaker with id `unit` is set up with others, asked of the speaker at `address` (a control call).
    /// A speaker with UPnP switched off fails with `UpnpOff`.
    fn pairing(&self, address: &str, unit: &str) -> R<crate::domain::check::Pairing>;
    /// Which speaker does which job in the room whose main unit is `unit`, and where each unit of it is, from one reading of the
    /// room layout asked of the speaker at `address` (a read). `Channels::NotRead` when the layout could not be read.
    fn mapped(&self, _address: &str, _unit: &str) -> Mapped {
        Mapped::default()
    }
    /// How the speaker at `address` is connected, when that can be told. Most of the time it can't be.
    fn link(&self, _address: &str) -> crate::domain::dropoff::Link {
        crate::domain::dropoff::Link::Unknown
    }
    /// The battery of the speaker at `address`, when its `model` can have one (a Move or a Roam): a read of its status page.
    /// `Absent` for every other model, which is not asked.
    fn battery(&self, _address: &str, _model: &str) -> crate::domain::battery::Reading {
        crate::domain::battery::Reading::Absent
    }
    /// How good the Wi-Fi signal of the speaker at `address` is, when it says. Most of the time it doesn't.
    fn signal(&self, _address: &str) -> Option<crate::domain::check::Signal> {
        None
    }
}

/// One physical speaker of a room, for the stats for nerds: the main unit and every unit bonded to it (a sub, rear speakers,
/// the other half of a pair), each with an address of its own. The address is only for asking and is never shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub room: String,
    pub role: crate::domain::tuning::Role,
    pub model: String,
    pub address: String,
}

/// The network counters of the speakers, for "stats for nerds". Reads only: nothing here changes a speaker or plays a sound.
/// Nothing a speaker says is kept beyond the few numbers in `Look`; an error never holds an address or the text of a page.
pub trait Wire: Send + Sync {
    /// Every physical speaker of the room whose main unit is at `address`, the main unit first. Fails when the room can't be read.
    fn members(&self, address: &str) -> R<Vec<Member>>;
    /// One look at the speaker at `address`. A page that is missing, too big, too slow or not what we expect gives nothing for that part.
    fn look(&self, address: &str) -> crate::domain::nerds::Look;
    /// How long the speaker at `address` takes to answer a small question. None when it does not answer in time.
    fn ask(&self, address: &str) -> Option<std::time::Duration>;
    /// Whether the speaker at `address` has a Trueplay tuning, and whether it is on. One read of its status, nothing sent.
    /// None when it does not say: an older speaker, no answer in time, an answer we don't know. Never "no tuning" then.
    fn tuning(&self, address: &str) -> Option<crate::domain::nerds::Tuned>;
}

/// Finding music servers on the network (a NAS, a media server app).
pub trait Servers: Send + Sync {
    /// Every music server that answers. An empty list is not an error.
    fn find(&self) -> R<Vec<Server>>;
    /// Talk to one of them.
    fn open(&self, server: &Server) -> Box<dyn MediaServer>;
}

/// One music server. Read-only: nothing here changes the server.
pub trait MediaServer: Send + Sync {
    fn server(&self) -> &Server;
    /// The things in folder `id` ("0" is the top), `count` of them from number `start` (counted from 0).
    /// An answer from the server that says no is a `SaidNo`; a server that can't be reached is any other error.
    fn browse(&self, id: &str, start: usize, count: usize) -> R<Listing>;
    /// How far this server is. Only a speaker's own music library can be set up and still reading; any other server is ready.
    fn share(&self) -> R<crate::domain::musicserver::Share> {
        Ok(crate::domain::musicserver::Share::Ready)
    }
    /// Folder `id` as one thing the speaker can queue, for a server whose speaker opens folders itself (its own library).
    /// None: the songs of the folder have to be listed and queued one by one.
    fn whole(&self, _id: &str) -> R<Option<crate::domain::musicserver::Whole>> {
        Ok(None)
    }
    /// The id that lists what in folder `id` matches `words`. None: this server can't search.
    fn search_id(&self, _id: &str, _words: &str) -> Option<Result<String, crate::domain::speakerlib::Cant>> {
        None
    }
    /// The one song with this id, asked of the server itself (its address and description come from the answer, never
    /// from the id). None: this server doesn't answer for a song by its id, so the id is a folder like any other.
    /// A speaker's own library says no (a `SaidNo`) to an id that is not a song of its own.
    fn song(&self, _id: &str) -> R<Option<crate::domain::musicserver::Track>> {
        Ok(None)
    }
    /// Whether this is a speaker's own music library (and not a NAS or other server on the network, whatever name or id it uses).
    fn is_speakers_library(&self) -> bool {
        false
    }
}

/// How loud every room of a group was before a change to the group's volume.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupStep {
    /// The unit id of the room that led the group then. Undo only touches rooms that room still leads.
    pub lead: String,
    /// Each room's unit id and its volume.
    pub volumes: Vec<(String, i64)>,
}

/// What sonostune keeps between runs.
pub trait Store: Send + Sync {
    /// The undo step is kept per room, by its Sonos unit id, so undo in one room never applies another room's sound.
    ///
    /// Every step saved gets an identity of its own (see `save_undo_marked`), so a caller that wants to undo one particular step
    /// can tell it from a newer one, whoever saved that: this window, a rule, the service or another copy of sonostune.
    fn save_undo(&self, room: &str, sound: &Sound) -> R<()> {
        self.save_undo_marked(room, sound).map(|_| ())
    }
    /// Save the step and say which one it is: a value that was never given to any other step (see `control::new_step_id`), kept
    /// with the step. It is the identity that `undo_id` and `load_undo_step` give back until the step is replaced or cleared.
    fn save_undo_marked(&self, room: &str, sound: &Sound) -> R<String>;
    /// The identity of the step that is kept now. None when there is no step, or when it was saved by a version that gave
    /// none (an old file keeps working: it is a step, with no identity, and nothing is ever "still the same step" as it).
    fn undo_id(&self, room: &str) -> Option<String>;
    /// The step and its identity, read in one go. None when there is no step.
    fn load_undo_step(&self, room: &str) -> R<Option<(Sound, Option<String>)>> {
        let step = self.load_undo(room)?;
        Ok(step.map(|s| (s, self.undo_id(room))))
    }
    /// None when there is no step. A step that is there but can't be read is an error that says what to do.
    fn load_undo(&self, room: &str) -> R<Option<Sound>>;
    /// Forget the step for a room: what it holds no longer matches what undo would go back to.
    fn clear_undo(&self, room: &str);
    /// The other kind of undo step: a change to the volume of a whole group. It holds the volume of every room
    /// in the group (their Sonos unit ids) from before. A room has a sound step or a group step, never both.
    fn save_group_undo(&self, room: &str, step: &GroupStep) -> R<()>;
    /// None when there is no step. A step that is there but can't be read is an error that says what to do.
    fn load_group_undo(&self, room: &str) -> R<Option<GroupStep>>;
    fn clear_group_undo(&self, room: &str);
    /// Keep a profile. One of the four built-in names (in any capitals) keeps the person's own version of it, apart from the
    /// saved profiles: it is one version for all rooms and `saved_profiles` never lists it.
    fn save_profile(&self, name: &str, sound: &Sound) -> R<()>;
    /// A saved profile, or for a built-in name the person's own version of it. None when there is none: the caller falls back
    /// to the built-in sound, in one place (`control::profile_sound`). A own version that is there but damaged is an error that
    /// says what to do, never None.
    fn load_profile(&self, name: &str) -> R<Option<Sound>>;
    /// The profiles the person saved. The four built-in names are never in it, whatever they were changed to.
    fn saved_profiles(&self) -> Vec<String>;
    /// The built-in profiles (their one name, in the order of `profile::BUILT_IN`) that have an own version, damaged or not.
    fn changed_built_ins(&self) -> Vec<String>;
    /// Take a saved profile away, or for a built-in name the person's own version (the original is back then). Ok(true): it was
    /// there and is gone. Ok(false): it was not there (someone else took it first, or there never was one), which is not a
    /// failure. A name that would reach outside the profiles folder is an error, and nothing is touched. A failed removal is an
    /// error that says what to do. Nothing else refers to a profile through the store: callers check the rules first.
    fn remove_profile(&self, name: &str) -> R<bool>;
    fn remember(&self, player: &Player);
    fn remembered(&self) -> Option<Player>;
    /// Keep every room of the house (replacing the last list), so a start can ask them before any search.
    /// A store that keeps nothing here is fine: the list then is the one remembered room.
    fn remember_house(&self, _rooms: &[Player]) {}
    /// The rooms kept by `remember_house`, the one remembered room when there is no list, none when neither.
    fn remembered_house(&self) -> Vec<Player> {
        self.remembered().into_iter().collect()
    }
    /// The rules for switching profiles by themselves. None saved yet reads as no rules.
    fn load_auto(&self) -> R<AutoFile>;
    fn save_auto(&self, file: &AutoFile) -> R<()>;
    /// Take the lock for the automatic-profiles loop of this room (a Sonos unit id), or say who holds it.
    fn lock_auto(&self, room: &str) -> R<LockOutcome> {
        match self.lock_raw(room)? {
            // a live loop lent the room to a job and waits for it: its note is live, so nobody but a job that asks
            // through the lease may take the room, and a measurement, a hold or a second loop is turned away
            LockOutcome::Got(lock) if self.room_lent(room) => {
                drop(lock);
                Ok(LockOutcome::HeldElsewhere)
            }
            other => Ok(other),
        }
    }
    /// The store's own lock for the room, without looking at whether a loop lent it. Only the lease takes it this way.
    fn lock_raw(&self, room: &str) -> R<LockOutcome>;
    /// Ask the loop that holds a room's lock to let go for a while, so a job (a fade, an announcement) can use the
    /// room. The room is asked for as long as the returned marker lives; dropping it withdraws the ask. None when
    /// someone else is already asking: try again in a moment. A store with no loops to ask says None.
    fn ask_for_room(&self, _room: &str) -> R<Option<Box<dyn Send>>> {
        Ok(None)
    }
    /// Has a job asked for this room, so the loop that holds it should let go?
    fn room_asked(&self, _room: &str) -> bool {
        false
    }
    /// A loop that lets go of its room for a job says so while it waits: the loop is alive and its note is its own.
    /// The marker lives as long as the loop waits; a loop that dies drops it. None when there is nothing to say it with.
    fn lend_room(&self, _room: &str) -> R<Option<Box<dyn Send>>> {
        Ok(None)
    }
    /// Is a live loop waiting for this room, which it lent to a job? The note in the room's main slot is then that
    /// loop's, not a dead run's.
    fn room_lent(&self, _room: &str) -> bool {
        false
    }
    /// Keep a job's note. A job on a lent room writes to a slot of its own, so it never replaces the loop's note.
    fn save_note_for(&self, lent: bool, note: &Note) -> R<()> {
        if lent {
            self.save_note(&Note { room: job_slot(&note.room), ..note.clone() })
        } else {
            self.save_note(note)
        }
    }
    /// Take a job's note away, from the slot it was kept in.
    fn clear_note_for(&self, lent: bool, room: &str) -> R<()> {
        if lent {
            self.clear_note(&job_slot(room))
        } else {
            self.clear_note(room)
        }
    }
    /// The pinned room names, in the order they were pinned. None saved yet is an empty list.
    /// An unreadable file is an error that says what to do; callers can carry on without pins.
    fn load_pins(&self) -> R<Vec<String>>;
    fn save_pins(&self, pinned: &[String]) -> R<()>;
    /// The most the phone's volume keys may take the volume to, 1 to 100. None: no limit, which is also what a
    /// store that keeps nothing, or a file that can't be read, says.
    fn load_key_limit(&self) -> Option<i64> {
        None
    }
    /// Keep the limit for the phone's volume keys; None takes it away.
    fn save_key_limit(&self, _limit: Option<i64>) -> R<()> {
        Ok(())
    }
    /// Do the keyboard's media keys drive the room through the small remote (#144)? Off until the person turns it on, which is also
    /// what a store that keeps nothing, or a file that can't be read, says.
    fn load_media_keys(&self) -> bool {
        false
    }
    /// Keep whether the media keys are on. A running small remote reads it again within a second.
    fn save_media_keys(&self, _on: bool) -> R<()> {
        Ok(())
    }
    /// The soft alarms (#169): which alarms sonostune brings up from the quiet volume when they ring. None kept reads as none.
    fn load_soft(&self) -> R<Vec<crate::domain::soft::Soft>> {
        Ok(Vec::new())
    }
    /// Keep the soft alarms (replacing the list). A store with nowhere to keep them says so, with a sentence that says what to do.
    fn save_soft(&self, _list: &[crate::domain::soft::Soft]) -> R<()> {
        Err(crate::i18n::msg!("soft-nowhere-to-keep", command = "sonostune paths").into())
    }
    /// The software version the person asked not to be told about again for a room (a Sonos unit id) (#125). None
    /// when there is none, and for a store that keeps nothing.
    fn load_update_told(&self, _room: &str) -> Option<String> {
        None
    }
    /// Keep that version for a room, so the same update is not announced again there. Fails when there is nowhere
    /// to keep it.
    fn save_update_told(&self, _room: &str, _software: &str) -> R<()> {
        Ok(())
    }
    /// The setup (rooms, pairs, surrounds, subs) the last check saw, and when (#209). None when there is none, and for
    /// a store that keeps nothing.
    fn load_setup(&self) -> Option<crate::domain::setup::Saved> {
        None
    }
    /// Keep it for the next check. Fails when there is nowhere to keep it, with a sentence that says what to do.
    fn save_setup(&self, _saved: &crate::domain::setup::Saved) -> R<()> {
        Ok(())
    }
    /// Keep the note for a room (a Sonos unit id): what a use case is about to change on the speaker and
    /// what it set it to, so the next start can put it back if this run is killed. Fails when there is
    /// nowhere to keep it, with a sentence that says what to do.
    fn save_note(&self, note: &Note) -> R<()>;
    /// The note for a room, None when there is none. A note that is there but has bad content (too big,
    /// not text, garbled, for another room, values that make no sense) is a `BrokenNote` error: the caller
    /// reports it and clears it. Any other error (the file can't be read right now) keeps the note.
    fn load_note(&self, room: &str) -> R<Option<Note>>;
    /// Where the note for a room is kept, in words for a person, when it is a file.
    fn note_file(&self, _room: &str) -> Option<String> {
        None
    }
    /// Take the note away. Fine when there is none. An error says why it is still there.
    fn clear_note(&self, room: &str) -> R<()>;
    /// Changes whenever the rules file does, so it is read again only then.
    fn auto_version(&self) -> u64 {
        0
    }
    /// What the clock rules on the phone did: the profile they hold and the rules they missed (#88). Nothing kept reads as empty.
    fn load_clock(&self) -> R<ClockFile> {
        Ok(ClockFile::default())
    }
    /// Keep it. Fails when there is nowhere to keep it, with a sentence that says what to do.
    fn save_clock(&self, _file: &ClockFile) -> R<()> {
        Err(msg!("store-no-folder").into())
    }
    /// The volume ceilings of the rooms. Nothing kept reads as empty; a file that can't be read is an error that says
    /// what to do. A ceiling that can't be read must not read as "no ceiling" quietly: callers say so.
    fn load_ceilings(&self) -> R<Vec<Ceiling>> {
        Ok(Vec::new())
    }
    /// Keep them (replacing the list). Fails when there is nowhere to keep them, with a sentence that says what to do.
    fn save_ceilings(&self, _list: &[Ceiling]) -> R<()> {
        Err(msg!("store-no-folder").into())
    }
    /// The scenes. Nothing kept reads as empty; a file that can't be read (damaged, too big, from a newer sonostune) is an
    /// error that says what to do, so it is never read as "no scenes" and then written over.
    fn load_scenes(&self) -> R<Vec<crate::domain::scene::Scene>> {
        Ok(Vec::new())
    }
    /// Keep them (replacing the list). Fails when there is nowhere to keep them, with a sentence that says what to do.
    fn save_scenes(&self, _list: &[crate::domain::scene::Scene]) -> R<()> {
        Err(msg!("store-no-folder").into())
    }
    /// What the last scene changed, to put back in one step. None when there is none (or none we can read).
    fn load_scene_undo(&self) -> R<Option<crate::domain::scene::Step>> {
        Ok(None)
    }
    fn save_scene_undo(&self, _step: &crate::domain::scene::Step) -> R<()> {
        Err(msg!("store-no-folder").into())
    }
    fn clear_scene_undo(&self) {}
    /// The rooms "pause everywhere" paused and has not resumed. Nothing kept reads as empty; a file that can't be
    /// read is an error that says what to do.
    fn load_paused(&self) -> R<Vec<Paused>> {
        Ok(Vec::new())
    }
    /// Keep them (replacing the list). Fails when there is nowhere to keep them, with a sentence that says what to do.
    fn save_paused(&self, _list: &[Paused]) -> R<()> {
        Err(msg!("store-no-folder").into())
    }
    /// Ask the background service to stand down in this room (put its sound back, let go of the lock) for a job that
    /// cannot lend: a measurement, a blind test, a restore, a move. It stays asked as long as the marker lives.
    /// None when someone else is asking right now. A store with no service has nothing to ask.
    fn ask_service_for_room(&self, _room: &str) -> R<Option<Box<dyn Send>>> {
        Ok(None)
    }
    /// The background service says it holds this room, for as long as the marker lives. A job in the same program as a
    /// loop that holds the room only waits for the service when the service is the one that holds it.
    fn mark_service_room(&self, _room: &str) -> R<Option<Box<dyn Send>>> {
        Ok(None)
    }
    /// Does the background service hold this room now?
    fn service_holds(&self, _room: &str) -> bool {
        false
    }
    /// Has a job asked the service to stand down in this room?
    fn service_asked(&self, _room: &str) -> bool {
        false
    }
    /// When (seconds since 1970) someone asked the running service to end. A service that started later ignores it.
    fn service_stop_request(&self) -> Option<u64> {
        None
    }
    /// Ask the running service to end (Some), or take the request back (None).
    fn set_service_stop_request(&self, _at: Option<u64>) -> R<()> {
        Err(msg!("store-no-folder").into())
    }
    /// Until when (seconds since 1970) the background service is paused, if it is. Read each time it matters, so a
    /// pause from a command reaches the running service at once.
    fn service_pause_until(&self) -> Option<u64> {
        None
    }
    /// Pause the background service until then, or end the pause (None). Fails when there is nowhere to keep it.
    fn set_service_pause(&self, _until: Option<u64>) -> R<()> {
        Err(msg!("store-no-folder").into())
    }
    /// What the service could not put back and nobody has seen yet. A short list (see `domain::left`).
    fn load_left(&self) -> Vec<crate::domain::left::Left> {
        Vec::new()
    }
    /// Keep one more. It replaces the entry of the same room, kind and note. An error when it could not be kept, and the
    /// error says which of the two it was: the list is locked by another program for too long (`Busy`), or it can't be
    /// written (`CantWrite`). The caller must not count on a person being told.
    fn add_left(&self, _left: &crate::domain::left::Left) -> Result<(), NotKept> {
        Ok(())
    }
    /// This note is gone for good: forget that it was entered, so a later note with the same date counts as a new one.
    fn forget_left(&self, _left: &crate::domain::left::Left) {}
    /// Take these away, once they were shown. An entry added since stays. False when it could not be done.
    fn clear_left(&self, _seen: &[crate::domain::left::Left]) -> bool {
        true
    }
    /// Is the history of what played switched on? Off until the person turns it on. Read each time it matters,
    /// never kept, so turning it off stops the writing at once, in every running copy.
    fn history_enabled(&self) -> bool {
        false
    }
    /// Changes whenever the history file does (its size and time), so a reader can skip parsing it again. None when this store
    /// can't tell: the reader then reads every time.
    fn history_version(&self) -> Option<u64> {
        None
    }
    /// Is there anything kept at all (a file)? False after "clear", so a running copy knows to start over.
    fn has_history(&self) -> bool {
        false
    }
    /// Switch the history on or off. Off keeps what was kept; "clear" empties it. Fails when there is nowhere to keep it.
    fn set_history_enabled(&self, _on: bool) -> R<()> {
        Err(msg!("store-no-folder").into())
    }
    /// What was kept, oldest first. Nothing kept reads as empty; a file that can't be read is an error that says what to do.
    fn load_history(&self) -> R<Vec<Played>> {
        Ok(Vec::new())
    }
    /// Add one entry. The store keeps the file within its size limit, dropping the oldest.
    fn append_history(&self, _entry: &Played) -> R<()> {
        Err(msg!("store-no-folder").into())
    }
    /// Take everything away. Returns how many entries there were. Nothing kept is not an error.
    fn clear_history(&self) -> R<usize> {
        Ok(0)
    }
}

/// Where measurements are kept (only with the `measure` feature).
#[cfg(feature = "measure")]
pub trait CurveStore: Send + Sync {
    /// Save one, and say where it went.
    fn save_curve(&self, curve: &crate::domain::measurement::Curve) -> R<std::path::PathBuf>;
    /// Saved measurements, newest first.
    fn curves(&self, max: usize) -> Vec<crate::domain::measurement::Curve>;
    /// The newest `max` that could be read, and a sentence for each newer file that was skipped
    /// because it couldn't be ("Skipped <file>: <why>.").
    fn recent(&self, max: usize) -> (Vec<crate::domain::measurement::Curve>, Vec<String>) {
        (self.curves(max), Vec::new())
    }
    /// The newest `max` saved measurements that `keep` accepts, newest first, and a sentence for each skipped file that
    /// couldn't be read. Other measurements never count against `max`.
    fn recent_where(&self, keep: &dyn Fn(&crate::domain::measurement::Curve) -> bool, max: usize) -> (Vec<crate::domain::measurement::Curve>, Vec<String>) {
        (self.curves(1000).into_iter().filter(|c| keep(c)).take(max).collect(), Vec::new())
    }
    /// The newest saved measurement that `keep` accepts, reading no more files than it takes to find it.
    fn newest_where(&self, keep: &dyn Fn(&crate::domain::measurement::Curve) -> bool) -> Option<crate::domain::measurement::Curve> {
        self.curves(100).into_iter().find(|c| keep(c))
    }
    /// Read one saved measurement from a file. The error names the file.
    fn load_curve(&self, path: &std::path::Path) -> R<crate::domain::measurement::Curve>;
}

/// Something the speaker can fetch from us; serving stops when it's dropped.
pub trait Served: Send {
    fn url(&self) -> &str;
    /// Milliseconds until the speaker's first request, 0 until it comes.
    fn first_fetch_ms(&self) -> u64;
}

/// A list of files the speaker can fetch from us, each at its own address;
/// serving stops when it's dropped.
pub trait ServedList: Send {
    /// One address per file, in the order the files were given.
    fn urls(&self) -> &[String];
}

/// The title, artist, album and length of a song file.
pub trait Tags: Send + Sync {
    /// Never fails: a file with no readable tags comes back with just its name.
    fn read(&self, file: &Path) -> TrackInfo;
}

/// The voice of this computer: text in, a sound file out.
pub trait Voice: Send + Sync {
    /// Say `text` into a sound file in `folder`, and say where the file is. A computer with no voice, or a voice
    /// that fails, is an error that says what to do.
    /// `stop` is set from outside (Ctrl-C): the voice is cut off and this fails.
    fn speak(&self, text: &str, folder: &Path, stop: &std::sync::atomic::AtomicBool) -> R<PathBuf>;
}

/// The local file server.
pub trait MediaHost: Send + Sync {
    /// Serve every file in the list, each only at its own address (a secret
    /// per run and the file's place in the list), for as long as the handle lives.
    fn serve_list(&self, files: &[PathBuf], speaker: &str) -> R<Box<dyn ServedList>>;
    fn serve_file(&self, file: &Path, speaker: &str) -> R<Box<dyn Served>>;
    fn serve_bytes(&self, name: &str, bytes: Vec<u8>, speaker: &str) -> R<Box<dyn Served>>;
    /// How our own URLs start, as the speaker sees them, if we can tell.
    fn url_prefix(&self, speaker: &str) -> Option<String>;
}

#[cfg(feature = "measure")]
pub trait Microphone {
    fn name(&self) -> &str;
    fn rate(&self) -> u32;
    /// Record `secs` seconds, mono.
    fn capture(&mut self, secs: f64) -> Vec<f32>;
    /// Like `capture`, but gives up early (returning what it has) once
    /// `cancel` is set, so a stop button acts within a fraction of a second.
    fn capture_or_stop(&mut self, secs: f64, cancel: &std::sync::atomic::AtomicBool) -> Vec<f32> {
        let _ = cancel;
        self.capture(secs)
    }
}

#[cfg(test)]
mod tests {
    /// Every `save_auto(` in the program's own code, as `file:line`, outside the files that may have one: this file (the
    /// helper), the stores that implement it, and code that only tests use.
    fn writers_of_the_rules_file() -> Vec<String> {
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    out.push(p);
                }
            }
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        walk(&root, &mut files);
        let mut found = Vec::new();
        for f in files {
            let name = f.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
            // the port and its helper, the stores behind it, and files that are only built for tests
            if ["app/ports.rs", "app/fakes.rs", "app/language_tests.rs", "adapters/store.rs", "adapters/demo.rs", "ui/gui/fit.rs"].contains(&name.as_str()) || name.ends_with("/tests.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&f).unwrap();
            for (i, line) in text.lines().enumerate() {
                // from the test module on, the file is test code
                if line.starts_with("#[cfg(test)]") || line.starts_with("mod tests") {
                    break;
                }
                if line.contains("save_auto(") && !line.trim_start().starts_with("//") {
                    found.push(format!("{name}:{}", i + 1));
                }
            }
        }
        found
    }

    #[test]
    fn only_change_auto_saves_the_rules_file() {
        assert_eq!(writers_of_the_rules_file(), Vec::<String>::new(), "write the rules file through ports::change_auto, which takes its lock");
    }
}
