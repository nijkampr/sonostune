//! Announcing something and putting the music back: a spoken message or a sound file (a doorbell) plays in one
//! room, or in every room, and afterwards each room goes back to what it was doing, at the volume it had.
//!
//! A room that plays together with others is announced through the room that leads the group, so the whole group
//! hears it and nobody leaves the group. For every room that hears it, the volume (when one was asked for), the
//! source, the track and the place in it, and the group are written down first, and put back on every way out:
//! finished, stopped, refused by the speaker, never fetched, too long, a bug that panics. A run that is killed
//! leaves a note (see `recover`) that puts back what it can. The note never holds the speaker's own description
//! of the music, so a radio station or a music service is named in it, not kept.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::sleep;
use std::time::{Duration, Instant};

use super::grouping::names;
use super::playback;
use super::play::firewall_text;
use super::playlist::{same_address, LAG_POLLS};
use super::ports::{LockOutcome, MediaHost, QueueSpeaker, Served, Speaker, Store, Voice};
use super::recover::{self, Recovery};
use super::regroup;
use super::retry::retry;
use super::session::{self, CantPutBack};
use crate::domain::ceiling;
use crate::domain::note::{back_of, Announce, Job, Layout, Note, Raised};
use crate::domain::now::clean_text;
use crate::domain::{Media, Play, Player, Session};
use crate::i18n::msg;
use crate::R;

/// How an announcement is played.
pub struct Options<'a> {
    /// The volume it plays at in every room that hears it. None: each room's own volume.
    pub volume: Option<i64>,
    /// Set from outside (Ctrl-C, a stop button): the announcement ends and everything is put back.
    pub stop: &'a AtomicBool,
    /// How often to ask the speaker whether it is still playing.
    pub poll: Duration,
    /// How long the speaker may take to start asking for the file.
    pub start_within: Duration,
    /// The longest an announcement may play.
    pub longest: Duration,
    /// Go on in a room that plays a session from another app (the Spotify app, AirPlay), which can't be put back.
    /// Without it that room is left alone and says why. Ask first with `cant_put_back`.
    pub anyway: bool,
}

impl<'a> Options<'a> {
    pub fn new(volume: Option<i64>, stop: &'a AtomicBool) -> Options<'a> {
        Options { volume, stop, poll: Duration::from_millis(250), start_within: Duration::from_secs(10), longest: Duration::from_secs(120), anyway: false }
    }
}

/// What happened, over every group that was announced in.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// The rooms that heard it.
    pub heard: Vec<String>,
    /// A sentence for each group where it did not play, with what to do.
    pub failed: Vec<String>,
    /// A sentence for each thing that is not back as it was, with what to do.
    pub problems: Vec<String>,
    /// Things worth saying that are not failures.
    pub notes: Vec<String>,
    /// It was stopped before it ended.
    pub stopped: bool,
    /// The person was asked about a source that can't be put back, and said no: nothing changed.
    pub declined: bool,
}

impl Report {
    /// Did it fail to play somewhere, or is something not back? A script wants to know.
    pub fn any_failed(&self) -> bool {
        !self.failed.is_empty() || !self.problems.is_empty()
    }

    /// The whole story in short sentences, one per line.
    pub fn text(&self) -> String {
        let mut lines = Vec::new();
        if !self.heard.is_empty() {
            lines.push(msg!("announce-heard", rooms = names(&self.heard)));
            if self.problems.is_empty() {
                lines.push(msg!("announce-back"));
            }
        }
        lines.extend(self.failed.iter().cloned());
        lines.extend(self.problems.iter().cloned());
        lines.extend(self.notes.iter().cloned());
        lines.join("\n")
    }

    fn merge(&mut self, other: Report) {
        self.heard.extend(other.heard);
        self.failed.extend(other.failed);
        self.problems.extend(other.problems);
        self.notes.extend(other.notes);
        self.stopped |= other.stopped;
        self.declined |= other.declined;
    }
}

/// The rooms that lead their group (a room on its own leads itself), as positions in `rooms`. A member is left out:
/// its leader plays for it. A room that can't say how it is grouped is said, and skipped.
pub fn leaders(rooms: &[&dyn QueueSpeaker]) -> (Vec<usize>, Vec<String>) {
    let (mut lead, mut failed) = (Vec::new(), Vec::new());
    for (i, sp) in rooms.iter().enumerate() {
        match sp.coordinator_of(&sp.player().uuid) {
            Ok(c) if c == sp.player().uuid => lead.push(i),
            Ok(c) => {
                // its leader plays for it, but only when the leader is one of the rooms asked
                if !rooms.iter().any(|r| r.player().uuid == c) {
                    failed.push(msg!("announce-leader-missing", room = clean_text(&sp.player().room)));
                }
            }
            Err(_) => failed.push(msg!("announce-cant-tell-group", room = clean_text(&sp.player().room))),
        }
    }
    (lead, failed)
}

/// The rooms that would hear an announcement and play a session from another app (the Spotify app, AirPlay), which
/// can't be put back afterwards. Read-only: ask about these before `say` or `announce` (see `Options::anyway`).
pub fn cant_put_back(rooms: &[&dyn QueueSpeaker]) -> Vec<CantPutBack> {
    let (lead, _) = leaders(rooms);
    lead.into_iter().filter_map(|i| session::looking(rooms[i])).collect()
}

/// Play `file` in every group led by one of `rooms` (see `leaders`) at the same time, and put each one back.
pub fn announce(rooms: &[&dyn QueueSpeaker], host: &dyn MediaHost, store: &dyn Store, file: &Path, o: &Options) -> Report {
    let mut report = Report::default();
    if !file.is_file() {
        report.failed.push(msg!("play-no-file", file = file.display().to_string()));
        return report;
    }
    let (lead, failed) = leaders(rooms);
    report.failed.extend(failed);
    if let [only] = lead[..] {
        // a bug that panics is said, never carried up to the caller
        let part = catch_unwind(AssertUnwindSafe(|| one(rooms[only], host, store, file, o)))
            .unwrap_or_else(|_| Report { failed: vec![msg!("announce-internal", room = clean_text(&rooms[only].player().room))], ..Report::default() });
        report.merge(part);
        return report;
    }
    let parts: Vec<Report> = std::thread::scope(|s| {
        let running: Vec<_> = lead.iter().map(|&i| (i, s.spawn(move || one(rooms[i], host, store, file, o)))).collect();
        running
            .into_iter()
            .map(|(i, h)| h.join().unwrap_or_else(|_| Report { failed: vec![msg!("announce-internal", room = clean_text(&rooms[i].player().room))], ..Report::default() }))
            .collect()
    });
    for p in parts {
        report.merge(p);
    }
    report
}

/// What a room had, in memory, with everything the speaker said about it.
struct Before {
    media: Media,
    track: Option<usize>,
    position: Option<Duration>,
    playing: bool,
    /// The rooms that play with this one, this room not among them.
    members: Vec<Player>,
    /// Shuffle, repeat and crossfade of the queue, when a queue played.
    modes: Option<crate::domain::playmode::Modes>,
}

/// How the playing ended.
enum Ended {
    Finished,
    Stopped,
    TooLong,
    /// Someone started something else in the room: it is theirs now.
    Taken,
}

/// Is this the announcement: our file's address, or any address of our own file server? A speaker may show our
/// http address with another scheme (x-rincon-mp3radio://...), which is still our file.
fn is_ours(uri: &str, url: &str, ours: Option<&str>) -> bool {
    fn after_scheme(s: &str) -> &str {
        s.split_once("://").map_or(s, |(_, rest)| rest)
    }
    uri == url || same_address(uri, url) || ours.is_some_and(|o| !o.is_empty() && (uri.starts_with(o) || after_scheme(uri).starts_with(after_scheme(o))))
}

fn one(sp: &dyn QueueSpeaker, host: &dyn MediaHost, store: &dyn Store, file: &Path, o: &Options) -> Report {
    let mut r = Report::default();
    let room = clean_text(&sp.player().room);
    let uuid = sp.player().uuid.clone();
    // a loop that holds the room (the automatic profiles, the ceilings) lets go of it for us, and takes it back after
    let (_lock, lent) = match super::lease::take_room(store, &uuid) {
        Ok((LockOutcome::Got(lock), lent)) => (lock, lent),
        Ok((LockOutcome::HeldHere, _)) => {
            r.failed.push(msg!("announce-busy-here", room = room.as_str()));
            return r;
        }
        Ok((LockOutcome::HeldElsewhere, _)) => {
            r.failed.push(msg!("announce-busy", room = room.as_str()));
            return r;
        }
        Err(e) => {
            r.failed.push(msg!("announce-cant-lock", room = room.as_str(), why = e.to_string()));
            return r;
        }
    };
    // a clock rule's profile that is on stays on: this would have to put it back first
    if let Some(said) = recover::held_by_clock(sp, store) {
        r.failed.push(said);
        return r;
    }
    // a note from a run that died comes first: its speaker is put back before we look at it again. When a loop lent us
    // the room, its own note is not a dead run's and is left alone; a note of a job that died on this room is ours to put back.
    match recover::recover_for_job(sp, store, lent) {
        Recovery::Nothing | Recovery::Done(None) => {}
        Recovery::Done(Some(said)) => r.notes.push(said),
        Recovery::Pending(said) => {
            r.failed.push(msg!("announce-pending", said = said));
            return r;
        }
    }
    // a Ctrl-C that came while we were looking for the speaker: no sound follows it
    if o.stop.load(Ordering::SeqCst) {
        r.stopped = true;
        return r;
    }
    let ours = host.url_prefix(&sp.player().address);
    let (now, media) = match (playback::now(sp, ours.as_deref()), sp.media()) {
        (Ok(n), Ok(m)) => (n, m),
        _ => {
            r.failed.push(msg!("announce-cant-read", room = room.as_str()));
            return r;
        }
    };
    // a session from another app can't be loaded again: nothing has changed yet, so the room is left alone
    if let Err(c) = session::check(sp, o.anyway) {
        r.failed.push(c.to_string());
        return r;
    }
    let on_queue = media.uri.trim().to_ascii_lowercase().starts_with("x-rincon-queue:");
    let track = if on_queue { sp.current_track().ok().flatten() } else { None };
    let (heard, members) = who_hears(sp);
    // the place in what plays is only worth going back to when it has a length or is a queue
    let position = now.position.filter(|_| track.is_some() || now.duration.is_some());
    let modes = super::playmode::keep(sp, &media.uri);
    let before = Before { media, track, position, playing: matches!(now.state, Play::Playing | Play::Busy), members, modes };
    let mut raised: Vec<Raised> = Vec::new();
    // A room's volume ceiling holds for an announcement too: it plays at the ceiling at most, with the volume asked or
    // with the volume the room has. A ceiling that can't be read must not read as "no ceiling", so nothing is played.
    let limits = match store.load_ceilings() {
        Ok(l) => l,
        Err(e) => {
            r.failed.push(msg!("announce-ceiling-unread", room = room.as_str(), why = e.to_string()));
            return r;
        }
    };
    for p in &heard {
        let limit = ceiling::of(&limits, &p.uuid);
        // nothing asked and no ceiling: the room plays at its own volume and nothing is read
        if o.volume.is_none() && limit.is_none() {
            continue;
        }
        let fixed = sp.room_has_fixed_volume(p) == Some(true);
        // a fixed volume ignores the change, so the announcement could not be held to the level asked: nothing has changed yet
        if o.volume.is_some() && fixed {
            r.failed.push(msg!("announce-volume-fixed", room = clean_text(&p.room), flag = "--volume"));
            return r;
        }
        match sp.room_volume(p) {
            Ok(was) => {
                let asked = o.volume.unwrap_or(was);
                let set = ceiling::capped(asked, limit);
                if set < asked {
                    r.notes.push(msg!("announce-capped", room = clean_text(&p.room), level = set));
                }
                if was != set {
                    if fixed {
                        r.failed.push(msg!("ceiling-volume-fixed", room = clean_text(&p.room)));
                        return r;
                    }
                    raised.push(Raised { room: p.clone(), was, set });
                }
            }
            Err(_) => {
                // without it we can't know that the announcement is not louder than allowed: nothing has changed yet
                r.failed.push(msg!("announce-volume-unread", room = clean_text(&p.room)));
                return r;
            }
        }
    }
    let served = match host.serve_file(file, &sp.player().address) {
        Ok(s) => s,
        Err(e) => {
            r.failed.push(msg!("announce-cant-serve", why = e.to_string()));
            return r;
        }
    };
    let title = file.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "audio".into());
    // Written before the first change, taken away once everything is back. If this process is killed in
    // between, the next start puts back what it finds still ours.
    let note = Note {
        room: uuid.clone(),
        name: room.clone(),
        since: recover::unix_now(),
        job: Job::Announce(Box::new(Announce { volumes: raised.clone(), ours: ours.clone(), back: back_of(&before.media, &Session::of(&before.media.uri).map_or_else(|| now.source.word(), Session::word), before.track, before.position), playing: before.playing })),
    };
    // without the note a kill could leave the speaker changed, so nothing is changed
    if let Err(e) = store.save_note_for(lent, &note) {
        r.failed.push(recover::refuse_no_note(&e.to_string()));
        return r;
    }
    // whatever happens inside, including a bug that panics, we get here and put the speaker back
    // what each raised room really reads at once we set it: a volume limit can keep it lower than asked
    let mut achieved: Vec<i64> = raised.iter().map(|x| x.set).collect();
    let mut started = false;
    let played = catch_unwind(AssertUnwindSafe(|| play(sp, &*served, &title, &room, &raised, &mut achieved, &mut started, ours.as_deref(), o)))
        .unwrap_or_else(|_| Err(msg!("announce-internal", room = room.as_str())));
    match played {
        Ok(Ended::Finished | Ended::Taken) => r.heard = names_of(&heard),
        Ok(Ended::Stopped) => {
            r.heard = names_of(&heard);
            r.stopped = true;
        }
        Ok(Ended::TooLong) => {
            r.heard = names_of(&heard);
            r.notes.push(msg!("announce-too-long", room = room.as_str(), seconds = (o.longest.as_secs() as i64)));
        }
        Err(why) => r.failed.push(why),
    }
    let clean = put_back(sp, store, &limits, &mut r, &before, &raised, &achieved, started, ours.as_deref(), served.url(), &room);
    if clean {
        if let Err(e) = store.clear_note_for(lent, &uuid) {
            r.notes.push(msg!("announce-note-stays", why = e.to_string()));
        }
    }
    r
}

fn names_of(players: &[Player]) -> Vec<String> {
    players.iter().map(|p| clean_text(&p.room)).collect()
}

/// Every room that hears the announcement (this room first), and the ones that play with it. A group that
/// can't be read is this room alone: nothing is regrouped, so nothing needs to be put back either.
fn who_hears(sp: &dyn QueueSpeaker) -> (Vec<Player>, Vec<Player>) {
    let me = sp.player().clone();
    let members: Vec<Player> = sp
        .layout_rooms()
        .map(|rooms| rooms.into_iter().filter(|p| p.uuid != me.uuid && sp.coordinator_of(&p.uuid).is_ok_and(|c| c == me.uuid)).collect())
        .unwrap_or_default();
    let heard = std::iter::once(me).chain(members.iter().cloned()).collect();
    (heard, members)
}

/// Raise the volume, start the file and wait until it ends. Err: why it did not play. `achieved` gets the volume each
/// raised room reads at once it is set.
#[allow(clippy::too_many_arguments)]
fn play(sp: &dyn QueueSpeaker, served: &dyn Served, title: &str, room: &str, raised: &[Raised], achieved: &mut [i64], sent: &mut bool, ours: Option<&str>, o: &Options) -> Result<Ended, String> {
    // a Ctrl-C right before the first change: no sound follows it
    if o.stop.load(Ordering::SeqCst) {
        return Ok(Ended::Stopped);
    }
    for (i, x) in raised.iter().enumerate() {
        let set = retry(|| sp.set_room_volume(&x.room, x.set));
        // read it back: the speaker may have said yes and stayed where it was
        let now = sp.room_volume(&x.room);
        let louder = match (&set, &now) {
            (_, Ok(v)) => *v > x.set,
            // can't tell: only a room that was louder than asked is a risk
            _ => x.was > x.set,
        };
        if louder {
            // it would play louder than asked: not at all
            return Err(msg!("announce-volume-failed", room = clean_text(&x.room.room), level = x.set));
        }
        // a room that stays quieter than asked still plays: a doorbell that stays silent is worse than one that is too quiet
        achieved[i] = now.unwrap_or(x.set);
    }
    if o.stop.load(Ordering::SeqCst) {
        return Ok(Ended::Stopped);
    }
    *sent = true;
    sp.play_url(served.url(), title).map_err(|e| msg!("announce-refused", room = room, why = e.to_string()))?;
    let t0 = Instant::now();
    let mut started = false;
    // right after the start a speaker may still show the old source for a moment: that is not someone else
    let (mut seen_ours, mut foreign_polls) = (false, 0);
    loop {
        if o.stop.load(Ordering::SeqCst) {
            return Ok(Ended::Stopped);
        }
        let mut old_source = false;
        // someone started something else (from the Sonos app, say): it is theirs, and we stop waiting
        if let Ok(m) = sp.media() {
            if m.uri.is_empty() {
            } else if is_ours(&m.uri, served.url(), ours) {
                (seen_ours, foreign_polls) = (true, 0);
            } else if seen_ours || foreign_polls >= LAG_POLLS {
                return Ok(Ended::Taken);
            } else {
                foreign_polls += 1;
                old_source = true;
            }
        }
        let state = sp.transport().unwrap_or_default();
        // the speaker asked for the file: it played, even if it was over between two looks
        started |= served.first_fetch_ms() > 0;
        // while it still shows the old source, its state and its place are those of the old source too
        let over = !old_source && matches!(state.as_str(), "STOPPED" | "PAUSED_PLAYBACK" | "NO_MEDIA_PRESENT");
        // or the place in it moved
        if !started && over && sp.now_playing().is_ok_and(|n| n.position.is_some_and(|p| !p.is_zero())) {
            started = true;
        }
        if started && over {
            return Ok(Ended::Finished);
        }
        if !started && t0.elapsed() > o.start_within {
            return Err(msg!("announce-silent", room = room, firewall = firewall_text()));
        }
        if t0.elapsed() > o.longest {
            return Ok(Ended::TooLong);
        }
        sleep(o.poll);
    }
}

/// Put the source of a room back: the address, the track and the place in it, and play it again when it played.
/// A room that was paused or stopped stays that way. Shared with the put-back after a kill.
pub fn put_source_back(sp: &dyn Speaker, media: &Media, track: Option<usize>, position: Option<Duration>, play: bool) -> R<()> {
    retry(|| sp.set_media(media))?;
    if let Some(n) = track {
        retry(|| sp.seek_track(n))?;
    }
    if let Some(p) = position.filter(|p| !p.is_zero()) {
        // a place that can't be found again is not worth failing the rest for
        let _ = sp.seek(p);
    }
    if play {
        sp.play()?;
    }
    Ok(())
}

/// A step of the put-back that may break: a panic in it is said, and the next room and the next step still happen.
fn guarded(r: &mut Report, room: &str, step: impl FnOnce(&mut Report)) {
    if catch_unwind(AssertUnwindSafe(|| step(r))).is_err() {
        r.problems.push(msg!("announce-internal-room", room = room));
    }
}

/// Everything back, in the order that keeps the music from coming back loud: the announcement stops, the volumes,
/// the source, and the group last (joining takes on what the other room plays). A room that someone else started
/// something in is not stopped, and a volume someone else changed is left alone, like after a kill. True when
/// nothing is left to do.
#[allow(clippy::too_many_arguments)]
fn put_back(sp: &dyn QueueSpeaker, store: &dyn Store, limits: &[ceiling::Ceiling], r: &mut Report, before: &Before, raised: &[Raised], achieved: &[i64], sent: bool, ours: Option<&str>, url: &str, room: &str) -> bool {
    // only when the file was sent is there an announcement to stop and a source to load again
    let mut taken = false;
    if sent {
        guarded(r, room, |_| {
            let now = sp.media().map(|m| m.uri).ok();
            taken = now.as_deref().is_some_and(|u| !u.is_empty() && !is_ours(u, url, ours) && u != before.media.uri);
            if !taken {
                let _ = sp.stop();
            }
        });
    }
    for (i, x) in raised.iter().enumerate() {
        let name = clean_text(&x.room.room);
        // never above the ceiling as it stands now: one set or lowered while the announcement played counts (a file that
        // can't be read keeps the ceiling seen at the start)
        let back = ceiling::capped(x.was, super::ceiling::standing_or(store, &x.room.uuid, ceiling::of(limits, &x.room.uuid)));
        guarded(r, &name, |r| match sp.room_volume(&x.room) {
            Ok(v) if v == achieved[i] && v != back => {
                let _ = retry(|| sp.set_room_volume(&x.room, back));
                match sp.room_volume(&x.room) {
                    Ok(v) if v == back => {
                        // it is not back at what it was: say why, or a quieter room looks like a fault
                        if back < x.was {
                            r.notes.push(msg!("announce-volume-limited", room = name.as_str(), level = back, was = x.was));
                        }
                    }
                    Ok(v) => r.problems.push(msg!("announce-not-back-volume", room = name.as_str(), got = v, want = back)),
                    Err(_) => r.problems.push(msg!("announce-cant-check-volume", room = name.as_str())),
                }
            }
            // only when the announcement itself had the room at that level: a volume turned by hand to it is the person's
            Ok(v) if v == back && v == achieved[i] && back < x.was => r.notes.push(msg!("announce-volume-limited", room = name.as_str(), level = back, was = x.was)),
            Ok(v) if v == back || v == x.was => {}
            Ok(v) => r.notes.push(msg!("announce-volume-theirs", room = name.as_str(), got = v)),
            Err(_) => r.problems.push(msg!("announce-cant-check-volume", room = name.as_str())),
        });
    }
    guarded(r, room, |r| {
        if !sent || before.media.uri.is_empty() {
            // nothing was loaded before, so there is nothing to load again
        } else if taken {
            r.notes.push(msg!("announce-changed", room = room));
        } else {
            let label = clean_text(&crate::domain::player::label_after_word(&before.media.uri));
            match put_source_back(sp, &before.media, before.track, before.position, before.playing) {
                Err(e) => r.problems.push(msg!("announce-not-back-source", room = room, label = label.as_str(), why = e.to_string())),
                Ok(()) => match sp.media().map(|m| m.uri) {
                    Ok(u) if is_ours(&u, url, ours) => r.problems.push(msg!("announce-still-ours", room = room)),
                    Ok(_) => r.problems.extend(super::playmode::restore(sp, before.modes.as_ref(), room)),
                    Err(_) => r.problems.push(msg!("announce-cant-check-source", room = room)),
                },
            }
        }
    });
    guarded(r, room, |r| {
        if !sent {
            return;
        }
        let gone: Vec<Player> = before.members.iter().filter(|m| sp.coordinator_of(&m.uuid).is_ok_and(|c| c != sp.player().uuid)).cloned().collect();
        if !gone.is_empty() {
            match regroup::put_back(sp, &Layout::Leads(gone)) {
                Ok(said) => r.notes.push(said),
                Err(by_hand) => r.problems.push(by_hand),
            }
        }
    });
    r.problems.is_empty()
}

/// The longest message we say out loud.
pub const LONGEST_MESSAGE: usize = 1000;

/// Say `text` with the voice of this computer and announce it. The sound file is made in `folder`.
pub fn say(voice: &dyn Voice, folder: &Path, text: &str, rooms: &[&dyn QueueSpeaker], host: &dyn MediaHost, store: &dyn Store, o: &Options) -> R<Report> {
    let text = text.trim();
    if text.chars().count() > LONGEST_MESSAGE {
        return Err(msg!("announce-message-too-long", max = (LONGEST_MESSAGE as i64)).into());
    }
    let file = match voice.speak(text, folder, o.stop) {
        Ok(f) => f,
        // Ctrl-C while the voice was still working: nothing was played, so nothing needs to be put back
        Err(_) if o.stop.load(Ordering::SeqCst) => return Ok(Report { stopped: true, ..Report::default() }),
        Err(e) => return Err(e),
    };
    Ok(announce(rooms, host, store, &file, o))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeHost, FakeSpeaker, FakeVoice, MemStore};
    use crate::domain::playmode::{Mode, Modes};
    use crate::domain::{NowPlaying, Source};
    use std::path::PathBuf;
    use std::sync::atomic::AtomicUsize;
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    fn song(name: &str) -> PathBuf {
        let f = std::env::temp_dir().join(format!("sonostune-announce-{}-{name}", std::process::id()));
        std::fs::write(&f, b"ID3").unwrap();
        f
    }

    type Hook = Arc<dyn Fn(&str, usize) + Send + Sync>;

    /// A file server whose files, each time the use case asks whether the speaker fetched, call `hook` with how
    /// many times that was. It says the speaker fetched at once, unless `silent`.
    struct Hooked {
        hook: Hook,
        silent: bool,
    }

    struct HookedFile {
        url: String,
        speaker: String,
        asked: AtomicUsize,
        hook: Hook,
        silent: bool,
    }

    impl Served for HookedFile {
        fn url(&self) -> &str {
            &self.url
        }
        fn first_fetch_ms(&self) -> u64 {
            (self.hook)(&self.speaker, self.asked.fetch_add(1, Ordering::SeqCst) + 1);
            u64::from(!self.silent)
        }
    }

    impl MediaHost for Hooked {
        fn serve_list(&self, _: &[std::path::PathBuf], _: &str) -> R<Box<dyn crate::app::ports::ServedList>> {
            unreachable!("an announcement is one file")
        }
        fn serve_file(&self, file: &Path, speaker: &str) -> R<Box<dyn Served>> {
            Ok(Box::new(HookedFile { speaker: speaker.into(), url: format!("http://192.0.2.9:5000/{}", file.file_name().unwrap().to_string_lossy()), asked: AtomicUsize::new(0), hook: self.hook.clone(), silent: self.silent }))
        }
        fn serve_bytes(&self, _: &str, _: Vec<u8>, _: &str) -> R<Box<dyn Served>> {
            unreachable!("an announcement is one file")
        }
        fn url_prefix(&self, _: &str) -> Option<String> {
            Some("http://192.0.2.9:".into())
        }
    }

    /// The speaker finishes the announcement the second time it is asked.
    fn ends_when_asked_twice(sp: &Arc<FakeSpeaker>) -> Hooked {
        let sp = sp.clone();
        Hooked { hook: Arc::new(move |_, n| if n >= 2 { sp.stop().unwrap() }), silent: false }
    }

    fn quick(volume: Option<i64>, stop: &AtomicBool) -> Options<'_> {
        Options { volume, stop, poll: Duration::from_millis(1), start_within: Duration::from_millis(150), longest: Duration::from_secs(5), anyway: false }
    }

    /// A room playing track 3 of its queue, 95 seconds in, at volume 20.
    fn music() -> Arc<FakeSpeaker> {
        let sp = Arc::new(FakeSpeaker::new());
        sp.fill_queue(5);
        sp.play_from_queue_at(3);
        sp.edit(|s| {
            s.volume = 20;
            s.transport = "PLAYING".into();
        });
        sp.set_now(NowPlaying { uri: "x-file-cifs://nas/old/2.mp3".into(), state: Play::Playing, position: Some(Duration::from_secs(95)), duration: Some(Duration::from_secs(200)), ..Default::default() }.with_source(Source::Queue));
        sp
    }

    fn rooms(sp: &Arc<FakeSpeaker>) -> [&dyn QueueSpeaker; 1] {
        [&**sp]
    }

    fn back_on_the_music(sp: &FakeSpeaker, store: &MemStore) {
        assert_eq!(sp.media().unwrap().uri, sp.player().queue_uri());
        assert_eq!(sp.current_track().unwrap(), Some(3));
        assert_eq!(sp.actions().iter().rev().take(2).cloned().collect::<Vec<_>>(), ["play", "seek 95"]);
        assert_eq!(sp.state().volume, 20);
        assert_eq!(store.note_count(), 0, "everything is back, so the note is gone");
        assert!(sp.changes().is_empty(), "nobody changed groups");
    }

    #[test]
    fn a_measurement_cannot_start_in_a_room_while_an_announcement_plays_in_it() {
        let (sp, store, stop) = (music(), Arc::new(MemStore::default()), AtomicBool::new(false));
        let uuid = sp.player().uuid.clone();
        let refused = Arc::new(Mutex::new(Vec::new()));
        let host = {
            let (store, refused, uuid) = (store.clone(), refused.clone(), uuid.clone());
            let sp = sp.clone();
            Hooked { hook: Arc::new(move |_, n| {
                if n == 1 {
                    refused.lock().unwrap().push(crate::app::auto::measure_guard(&*store, &uuid, "Fake Room").is_err());
                }
                if n >= 2 {
                    sp.stop().unwrap();
                }
            }), silent: false }
        };
        let song = song("lock.mp3");
        let r = announce(&rooms(&sp), &host, &*store, &song, &quick(Some(50), &stop));
        let _ = std::fs::remove_file(&song);
        assert!(!r.any_failed(), "{}", r.text());
        assert_eq!(*refused.lock().unwrap(), [true], "the room's lock is ours while it plays");
        assert!(crate::app::auto::measure_guard(&*store, &uuid, "Fake Room").is_ok(), "free again once it is back");
    }

    #[test]
    fn music_in_the_queue_comes_back_at_its_track_its_place_and_its_volume() {
        let (sp, store, stop) = (music(), Arc::new(MemStore::default()), AtomicBool::new(false));
        let during = Arc::new(Mutex::new(Vec::new()));
        let host = {
            let (sp, store_has, during) = (sp.clone(), store.clone(), during.clone());
            Hooked { hook: Arc::new(move |_, n| {
                if n == 1 {
                    during.lock().unwrap().push((sp.state().volume, store_has.note_count()));
                }
                if n >= 2 {
                    sp.stop().unwrap();
                }
            }), silent: false }
        };
        let song = song("queue.mp3");
        let r = announce(&rooms(&sp), &host, &*store, &song, &quick(Some(50), &stop));
        let _ = std::fs::remove_file(&song);
        assert!(!r.any_failed(), "{}", r.text());
        assert_eq!(r.heard, ["Fake Room"]);
        assert_eq!(*during.lock().unwrap(), [(50, 1)], "it was loud and a note was kept while it played");
        back_on_the_music(&sp, &store);
    }

    #[test]
    fn shuffle_repeat_and_crossfade_come_back_with_the_queue_after_an_announcement() {
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        sp.have_modes("SHUFFLE_REPEAT_ONE", true);
        sp.modes_reset_by_media(true);
        let host = {
            let sp = sp.clone();
            Hooked { hook: Arc::new(move |_, n| if n >= 2 { sp.stop().unwrap() }), silent: false }
        };
        let song = song("modes.mp3");
        let r = announce(&rooms(&sp), &host, &store, &song, &quick(Some(50), &stop));
        let _ = std::fs::remove_file(&song);
        assert!(!r.any_failed() && r.problems.is_empty(), "{}", r.text());
        assert_eq!(sp.modes_now(), Modes { mode: Mode::from_speaker("SHUFFLE_REPEAT_ONE"), crossfade: true });
    }

    #[test]
    fn a_queue_that_would_not_take_shuffle_back_is_said_and_a_radio_station_gets_no_mode_written() {
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        sp.have_modes("SHUFFLE", false);
        sp.modes_reset_by_media(true);
        let host = {
            let sp = sp.clone();
            Hooked { hook: Arc::new(move |_, n| if n >= 2 { sp.stop().unwrap(); sp.fail_mode_writes(9) }), silent: false }
        };
        let file = song("modes-fail.mp3");
        let r = announce(&rooms(&sp), &host, &store, &file, &quick(Some(50), &stop));
        let _ = std::fs::remove_file(&file);
        assert!(r.problems.iter().any(|p| p.contains(&msg!("playmode-not-back", room = "Fake Room"))), "{}", r.text());
        // a radio station: no queue, so nothing is kept and nothing is written
        let radio = music();
        radio.set_media(&Media { uri: "x-sonosapi-stream:s1?sid=254".into(), meta: String::new() }).unwrap();
        radio.set_now(NowPlaying { title: "Radio".into(), state: Play::Playing, ..Default::default() }.with_source(Source::Radio));
        let host = {
            let radio = radio.clone();
            Hooked { hook: Arc::new(move |_, n| if n >= 2 { radio.stop().unwrap() }), silent: false }
        };
        let file = song("modes-radio.mp3");
        let _ = announce(&rooms(&radio), &host, &MemStore::default(), &file, &quick(Some(50), &AtomicBool::new(false)));
        let _ = std::fs::remove_file(&file);
        assert!(radio.mode_log().is_empty(), "{:?}", radio.mode_log());
    }

    #[test]
    fn the_note_kept_while_it_plays_holds_no_description_of_the_music() {
        let (sp, store, stop) = (music(), Arc::new(MemStore::default()), AtomicBool::new(false));
        sp.set_media(&Media { uri: sp.player().queue_uri(), meta: "<DIDL-Lite>SECRET-ACCOUNT-TOKEN</DIDL-Lite>".into() }).unwrap();
        let seen = Arc::new(Mutex::new(String::new()));
        let host = {
            let (sp, store, seen) = (sp.clone(), store.clone(), seen.clone());
            Hooked { hook: Arc::new(move |_, n| {
                if n == 1 {
                    *seen.lock().unwrap() = store.note_text(&sp.player().uuid).unwrap();
                } else {
                    sp.stop().unwrap();
                }
            }), silent: false }
        };
        let song = song("secret.mp3");
        announce(&rooms(&sp), &host, &*store, &song, &quick(None, &stop));
        let _ = std::fs::remove_file(&song);
        let note = seen.lock().unwrap().clone();
        assert!(note.contains("x-rincon-queue:") && note.contains("\"track\": 3"), "{note}");
        assert!(!note.contains("SECRET") && !note.contains("DIDL"), "the speaker's own description is never written: {note}");
        assert_eq!(sp.media().unwrap().meta, "<DIDL-Lite>SECRET-ACCOUNT-TOKEN</DIDL-Lite>", "but the live put-back uses all of it");
    }

    #[test]
    fn tv_sound_comes_back_as_tv_sound() {
        let (sp, store, stop) = (Arc::new(FakeSpeaker::new()), MemStore::default(), AtomicBool::new(false));
        let tv = sp.player().tv_uri();
        let song = song("tv.mp3");
        let r = announce(&rooms(&sp), &ends_when_asked_twice(&sp), &store, &song, &quick(None, &stop));
        let _ = std::fs::remove_file(&song);
        assert!(!r.any_failed(), "{}", r.text());
        assert_eq!(sp.media().unwrap().uri, tv);
        assert_eq!(sp.transport().unwrap(), "PLAYING", "the TV plays again");
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_radio_station_starts_again_with_everything_the_speaker_said_about_it() {
        let (sp, store, stop) = (Arc::new(FakeSpeaker::new()), MemStore::default(), AtomicBool::new(false));
        let radio = Media { uri: "x-sonosapi-stream:s1234?sid=254".into(), meta: "<DIDL-Lite>station</DIDL-Lite>".into() };
        sp.set_media(&radio).unwrap();
        sp.play().unwrap();
        sp.set_now(NowPlaying { uri: radio.uri.clone(), state: Play::Playing, position: Some(Duration::from_secs(4000)), ..Default::default() }.with_source(Source::Radio));
        let song = song("radio.mp3");
        let r = announce(&rooms(&sp), &ends_when_asked_twice(&sp), &store, &song, &quick(None, &stop));
        let _ = std::fs::remove_file(&song);
        assert!(!r.any_failed(), "{}", r.text());
        assert_eq!(sp.media().unwrap(), radio);
        assert_eq!(sp.transport().unwrap(), "PLAYING");
        assert!(!sp.actions().iter().any(|a| a.starts_with("seek")), "a live station has no place to go back to: {:?}", sp.actions());
    }

    #[test]
    fn a_room_that_was_paused_stays_paused() {
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        sp.edit(|s| s.transport = "PAUSED_PLAYBACK".into());
        sp.set_now(NowPlaying { state: Play::Paused, ..sp.now_playing().unwrap() });
        let song = song("paused.mp3");
        let r = announce(&rooms(&sp), &ends_when_asked_twice(&sp), &store, &song, &quick(None, &stop));
        let _ = std::fs::remove_file(&song);
        assert!(!r.any_failed(), "{}", r.text());
        assert_eq!(sp.media().unwrap().uri, sp.player().queue_uri());
        assert_eq!(sp.current_track().unwrap(), Some(3));
        assert_ne!(sp.actions().last().unwrap(), "play", "it was not playing before, so it does not play now: {:?}", sp.actions());
    }

    #[test]
    fn pressing_stop_ends_the_announcement_and_puts_everything_back() {
        let (sp, store, stop) = (music(), MemStore::default(), Arc::new(AtomicBool::new(false)));
        let host = {
            let stop = stop.clone();
            Hooked { hook: Arc::new(move |_, n| if n == 2 { stop.store(true, Ordering::SeqCst) }), silent: false }
        };
        let song = song("stop.mp3");
        let r = announce(&rooms(&sp), &host, &store, &song, &quick(Some(60), &stop));
        let _ = std::fs::remove_file(&song);
        assert!(r.stopped && !r.any_failed(), "{}", r.text());
        back_on_the_music(&sp, &store);
    }

    #[test]
    fn a_speaker_that_refuses_the_file_is_put_back_and_the_person_is_told_what_to_do() {
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        sp.edit(|s| s.transport = "PAUSED_PLAYBACK".into());
        sp.set_now(NowPlaying { state: Play::Paused, ..sp.now_playing().unwrap() });
        sp.fail_buttons(true);
        let song = song("refused.mp3");
        let r = announce(&rooms(&sp), &ends_when_asked_twice(&sp), &store, &song, &quick(Some(60), &stop));
        let _ = std::fs::remove_file(&song);
        assert!(r.heard.is_empty() && r.failed.len() == 1, "{}", r.text());
        assert!(r.failed[0].contains("Fake Room wouldn't play the announcement") && r.failed[0].contains("try again"), "{}", r.failed[0]);
        assert_eq!(sp.state().volume, 20, "the volume was never left raised");
        assert_eq!(sp.media().unwrap().uri, sp.player().queue_uri());
        assert_eq!(sp.current_track().unwrap(), Some(3));
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_file_that_cant_be_shared_changes_nothing_at_all() {
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        let host = FakeHost { fail: true, ..FakeHost::default() };
        let song = song("noshare.mp3");
        let r = announce(&rooms(&sp), &host, &store, &song, &quick(Some(60), &stop));
        let _ = std::fs::remove_file(&song);
        assert!(r.failed[0].contains("Couldn't share the sound") && r.failed[0].contains("try again"), "{}", r.failed[0]);
        assert!(sp.writes().is_empty() && sp.actions().is_empty() && sp.queue_log().is_empty());
        assert_eq!((sp.state().volume, store.note_count()), (20, 0));
    }

    #[test]
    fn a_clock_rules_profile_that_is_on_is_not_put_back_by_an_announcement() {
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        store.hold_by_clock(&sp.player().uuid);
        let song = song("clockrule.mp3");
        let r = announce(&rooms(&sp), &FakeHost::default(), &store, &song, &quick(Some(60), &stop));
        let _ = std::fs::remove_file(&song);
        assert!(r.failed[0].contains("A profile from a clock rule is on") && r.failed[0].contains("nothing was changed"), "{}", r.failed[0]);
        assert!(sp.writes().is_empty() && sp.actions().is_empty() && sp.queue_log().is_empty());
        assert_eq!((sp.state().volume, store.note_count()), (20, 1));
    }

    #[test]
    fn without_a_note_the_announcement_does_not_start() {
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        store.fail_note_saves.store(true, Ordering::SeqCst);
        let song = song("nonote.mp3");
        let r = announce(&rooms(&sp), &FakeHost::default(), &store, &song, &quick(Some(60), &stop));
        let _ = std::fs::remove_file(&song);
        assert!(r.failed[0].contains("nothing was changed") && r.failed[0].contains("try again"), "{}", r.failed[0]);
        assert!(sp.writes().is_empty() && sp.actions().is_empty() && sp.queue_log().is_empty());
        assert_eq!((sp.state().volume, store.note_count()), (20, 0));
    }

    #[test]
    fn a_missing_file_is_named_before_anything_is_touched() {
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        let r = announce(&rooms(&sp), &FakeHost::default(), &store, Path::new("/nope/doorbell.mp3"), &quick(Some(60), &stop));
        assert!(r.failed[0].contains("/nope/doorbell.mp3"), "{}", r.failed[0]);
        assert!(sp.writes().is_empty() && sp.actions().is_empty());
    }

    #[test]
    fn a_speaker_that_never_asks_for_the_file_gets_the_firewall_hint_and_is_put_back() {
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        let host = Hooked { hook: Arc::new(|_, _| {}), silent: true };
        let song = song("silent.mp3");
        let r = announce(&rooms(&sp), &host, &store, &song, &quick(Some(60), &stop));
        let _ = std::fs::remove_file(&song);
        assert!(r.failed.len() == 1 && r.failed[0].contains("never asked") && r.failed[0].contains("firewall"), "{}", r.text());
        back_on_the_music(&sp, &store);
    }

    #[test]
    fn an_announcement_that_runs_too_long_is_stopped_and_everything_is_put_back() {
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        let host = Hooked { hook: Arc::new(|_, _| {}), silent: false };
        let song = song("long.mp3");
        let o = Options { longest: Duration::from_millis(20), ..quick(Some(60), &stop) };
        let r = announce(&rooms(&sp), &host, &store, &song, &o);
        let _ = std::fs::remove_file(&song);
        assert!(!r.any_failed() && r.notes.iter().any(|n| n.contains("ran longer than")), "{}", r.text());
        back_on_the_music(&sp, &store);
    }

    #[test]
    fn a_bug_in_the_middle_still_puts_everything_back() {
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        let host = Hooked { hook: Arc::new(|_, _| panic!("a bug while it plays")), silent: false };
        let song = song("panic.mp3");
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| announce(&rooms(&sp), &host, &store, &song, &quick(Some(60), &stop))));
        let _ = std::fs::remove_file(&song);
        let r = r.expect("the bug is caught inside, and said");
        assert!(r.failed.iter().any(|f| f.contains("Something went wrong inside sonostune")), "{}", r.text());
        back_on_the_music(&sp, &store);
    }

    #[test]
    fn something_someone_else_started_meanwhile_is_left_alone_and_not_stopped() {
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        let other = Media { uri: "x-sonosapi-stream:s999".into(), meta: String::new() };
        let host = {
            let (sp, other) = (sp.clone(), other.clone());
            Hooked { hook: Arc::new(move |_, n| if n == 2 { sp.set_media(&other).unwrap(); sp.play().unwrap(); }), silent: false }
        };
        let song = song("theirs.mp3");
        let t0 = Instant::now();
        let o = Options { longest: Duration::from_secs(60), ..quick(Some(60), &stop) };
        let r = announce(&rooms(&sp), &host, &store, &song, &o);
        let _ = std::fs::remove_file(&song);
        assert!(t0.elapsed() < Duration::from_secs(5), "the wait ended as soon as the address was not ours");
        assert!(!r.any_failed() && r.notes.iter().any(|n| n.contains("left it alone")), "{}", r.text());
        assert_eq!(sp.media().unwrap(), other);
        assert_eq!(sp.transport().unwrap(), "PLAYING", "their stream was not stopped");
        assert_eq!(sp.state().volume, 20, "the volume still goes back");
    }

    #[test]
    fn a_speaker_that_shows_our_address_with_another_scheme_is_still_ours() {
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        sp.rewrite_urls(true);
        let song = song("scheme.mp3");
        let r = announce(&rooms(&sp), &ends_when_asked_twice(&sp), &store, &song, &quick(Some(50), &stop));
        let _ = std::fs::remove_file(&song);
        assert!(!r.any_failed() && !r.notes.iter().any(|n| n.contains("left it alone")), "{}", r.text());
        assert_eq!(r.heard, ["Fake Room"]);
        back_on_the_music(&sp, &store);
    }

    #[test]
    fn a_speaker_slow_to_show_the_announcement_is_not_taken_for_someone_else_starting_something() {
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        sp.lag_after_play_url(2);
        let early_stops = Arc::new(Mutex::new(Vec::new()));
        let host = {
            let (sp, early_stops) = (sp.clone(), early_stops.clone());
            Hooked { hook: Arc::new(move |_, n| {
                early_stops.lock().unwrap().push(sp.actions().contains(&"stop".to_string()));
                if n >= 2 {
                    sp.stop().unwrap();
                }
            }), silent: false }
        };
        let song = song("lag.mp3");
        let r = announce(&rooms(&sp), &host, &store, &song, &quick(Some(50), &stop));
        let _ = std::fs::remove_file(&song);
        assert!(!r.any_failed(), "{}", r.text());
        let early_stops = early_stops.lock().unwrap();
        assert!(early_stops.len() >= 2 && early_stops.iter().all(|stopped| !stopped), "the speech was not cut while the speaker caught up: {early_stops:?}");
        back_on_the_music(&sp, &store);
    }

    #[test]
    fn the_old_source_that_still_shows_as_stopped_does_not_end_the_announcement() {
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        sp.lag_after_play_url(2);
        let asked = Arc::new(AtomicUsize::new(0));
        let host = {
            let (sp, asked) = (sp.clone(), asked.clone());
            Hooked { hook: Arc::new(move |_, n| {
                asked.store(n, Ordering::SeqCst);
                // this runs at the end of a look, so it sets what the next look sees. The second look sees the old source, and
                // that one stands still. The third sees the announcement play, and the fourth sees it over.
                let state = if n == 2 { "PLAYING" } else { "STOPPED" };
                sp.edit(|s| s.transport = state.into());
            }), silent: false }
        };
        let song = song("lag-stopped.mp3");
        let r = announce(&rooms(&sp), &host, &store, &song, &quick(Some(50), &stop));
        let _ = std::fs::remove_file(&song);
        assert!(!r.any_failed(), "{}", r.text());
        assert!(asked.load(Ordering::SeqCst) >= 4, "it was cut after {} looks", asked.load(Ordering::SeqCst));
        back_on_the_music(&sp, &store);
    }

    #[test]
    fn a_speaker_that_never_shows_the_announcement_ends_the_wait_after_a_few_looks() {
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        // the speaker never shows our address: the wait ends after a few looks
        sp.lag_after_play_url(1000);
        let song = song("never.mp3");
        let t0 = Instant::now();
        let o = Options { longest: Duration::from_secs(60), ..quick(Some(60), &stop) };
        let r = announce(&rooms(&sp), &Hooked { hook: Arc::new(|_, _| {}), silent: false }, &store, &song, &o);
        let _ = std::fs::remove_file(&song);
        assert!(t0.elapsed() < Duration::from_secs(5), "the wait still ends");
        assert!(!r.any_failed(), "{}", r.text());
    }

    #[test]
    fn a_room_that_reads_no_volume_gets_no_announcement_when_a_volume_was_asked() {
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        sp.fail_volume_reads(true);
        let song = song("unread.mp3");
        let r = announce(&rooms(&sp), &FakeHost::default(), &store, &song, &quick(Some(30), &stop));
        let _ = std::fs::remove_file(&song);
        assert!(r.failed.len() == 1 && r.failed[0].contains("Couldn't read the volume of Fake Room, so nothing was played") && r.failed[0].contains("try again"), "{}", r.text());
        assert!(sp.writes().is_empty() && sp.actions().is_empty() && store.note_count() == 0);
        // without --volume nothing is read, so nothing stops it
        let r = announce(&rooms(&sp), &ends_when_asked_twice(&sp), &store, &song_again(), &quick(None, &stop));
        assert!(!r.any_failed(), "{}", r.text());
    }

    #[test]
    fn an_announcement_never_plays_above_the_ceiling_of_the_room() {
        let (sp, store, stop) = (music(), Arc::new(MemStore::default()), AtomicBool::new(false));
        store.save_ceilings(&[crate::domain::ceiling::Ceiling { uuid: sp.player().uuid.clone(), room: "Fake Room".into(), level: 35 }]).unwrap();
        let during = Arc::new(Mutex::new(Vec::new()));
        let host = {
            let (sp, during) = (sp.clone(), during.clone());
            Hooked { hook: Arc::new(move |_, n| {
                during.lock().unwrap().push(sp.state().volume);
                if n >= 2 {
                    sp.stop().unwrap();
                }
            }), silent: false }
        };
        let song = song("ceiling-cap.mp3");
        let r = announce(&rooms(&sp), &host, &*store, &song, &quick(Some(80), &stop));
        let _ = std::fs::remove_file(&song);
        assert!(!r.any_failed(), "{}", r.text());
        assert!(during.lock().unwrap().iter().all(|v| *v == 35), "{:?}", during.lock().unwrap());
        assert!(r.notes.iter().any(|n| n.contains("Fake Room") && n.contains("35")), "{}", r.text());
        assert_eq!(sp.state().volume, 20, "and the volume is back");
        // a volume under the ceiling is left as asked, and says nothing
        let song = self::song("ceiling-under.mp3");
        let r = announce(&rooms(&sp), &ends_when_asked_twice(&sp), &*store, &song, &quick(Some(30), &stop));
        let _ = std::fs::remove_file(&song);
        assert!(r.notes.is_empty(), "{}", r.text());
    }

    #[test]
    fn a_ceiling_that_cannot_be_read_plays_nothing() {
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        store.fail_ceiling_loads.store(true, Ordering::SeqCst);
        let song = song("ceiling-unread.mp3");
        let r = announce(&rooms(&sp), &FakeHost::default(), &store, &song, &quick(Some(30), &stop));
        let _ = std::fs::remove_file(&song);
        assert!(r.failed.len() == 1 && r.failed[0].contains("volume limit of Fake Room") && r.failed[0].contains("try again"), "{}", r.text());
        assert!(sp.writes().is_empty() && sp.actions().is_empty() && store.note_count() == 0);
        // also when no volume was asked: the room's own volume could be over its ceiling
        let song = self::song("ceiling-unread-own.mp3");
        let r = announce(&rooms(&sp), &FakeHost::default(), &store, &song, &quick(None, &stop));
        let _ = std::fs::remove_file(&song);
        assert!(r.failed.len() == 1 && r.failed[0].contains("volume limit of Fake Room"), "{}", r.text());
        assert!(sp.writes().is_empty() && sp.actions().is_empty() && store.note_count() == 0);
    }

    #[test]
    fn a_room_above_its_ceiling_is_lowered_for_the_announcement_when_no_volume_was_asked_and_put_back() {
        let (sp, store, stop) = (music(), Arc::new(MemStore::default()), AtomicBool::new(false));
        // the room plays at 20 and its ceiling is lower
        store.save_ceilings(&[crate::domain::ceiling::Ceiling { uuid: sp.player().uuid.clone(), room: "Fake Room".into(), level: 12 }]).unwrap();
        let during = Arc::new(Mutex::new(Vec::new()));
        let host = {
            let (sp, during) = (sp.clone(), during.clone());
            Hooked { hook: Arc::new(move |_, n| {
                during.lock().unwrap().push(sp.state().volume);
                if n >= 2 {
                    sp.stop().unwrap();
                }
            }), silent: false }
        };
        let song = song("ceiling-own.mp3");
        let r = announce(&rooms(&sp), &host, &*store, &song, &quick(None, &stop));
        let _ = std::fs::remove_file(&song);
        assert!(!r.any_failed(), "{}", r.text());
        assert!(during.lock().unwrap().iter().all(|v| *v == 12), "{:?}", during.lock().unwrap());
        assert!(r.notes.iter().any(|n| n.contains("Fake Room") && n.contains("12")), "{}", r.text());
        assert_eq!(sp.state().volume, 12, "and it is back, but never above its ceiling");
        assert!(r.notes.iter().any(|n| n.contains("Fake Room is at volume 12 now, not 20")), "{}", r.text());
        // a room under its ceiling is left alone
        store.save_ceilings(&[crate::domain::ceiling::Ceiling { uuid: sp.player().uuid.clone(), room: "Fake Room".into(), level: 50 }]).unwrap();
        let writes = sp.writes().len();
        let song = self::song("ceiling-own-under.mp3");
        let r = announce(&rooms(&sp), &ends_when_asked_twice(&sp), &*store, &song, &quick(None, &stop));
        let _ = std::fs::remove_file(&song);
        assert!(r.notes.is_empty() && sp.writes().len() == writes, "{}", r.text());
    }

    #[test]
    fn a_ceiling_lowered_while_an_announcement_plays_holds_the_volume_that_is_put_back() {
        let stop = AtomicBool::new(false);
        let run = |name: &str, during: fn(&MemStore)| {
            let (sp, store) = (music(), Arc::new(MemStore::default()));
            store.save_ceilings(&[crate::domain::ceiling::Ceiling { uuid: sp.player().uuid.clone(), room: "Fake Room".into(), level: 50 }]).unwrap();
            let host = {
                let (sp, store) = (sp.clone(), store.clone());
                Hooked { hook: Arc::new(move |_, n| {
                    if n == 1 {
                        during(&store);
                    }
                    if n >= 2 {
                        sp.stop().unwrap();
                    }
                }), silent: false }
            };
            let song = song(name);
            let r = announce(&rooms(&sp), &host, &*store, &song, &quick(Some(40), &stop));
            let _ = std::fs::remove_file(&song);
            (sp.state().volume, r.text(), r.any_failed(), store.note_count())
        };
        // lowered to 10 while it played: the room (it had 20) goes back to 10
        let (volume, said, failed, notes) = run("ceiling-mid.mp3", |store| {
            let uuid = FakeSpeaker::new().player().uuid.clone();
            store.save_ceilings(&[crate::domain::ceiling::Ceiling { uuid, room: "Fake Room".into(), level: 10 }]).unwrap();
        });
        assert_eq!((volume, failed, notes), (10, false, 0), "{said}");
        assert!(said.contains("Fake Room is at volume 10 now, not 20"), "{said}");
        // the file can't be read at the end: it goes back to 20 (the ceiling seen at the start was 50)
        let (volume, said, failed, notes) = run("ceiling-unread-end.mp3", |store| store.fail_ceiling_loads.store(true, Ordering::SeqCst));
        assert_eq!((volume, failed, notes), (20, false, 0), "{said}");
        assert!(!said.contains("is at volume"), "{said}");
    }

    #[test]
    fn a_ceiling_file_that_cannot_be_read_at_the_end_holds_the_volume_under_the_ceiling_seen_at_the_start() {
        let (sp, store, stop) = (music(), Arc::new(MemStore::default()), AtomicBool::new(false));
        // the room plays at 20 and its ceiling at the start is 12: it is lowered for the announcement
        store.save_ceilings(&[crate::domain::ceiling::Ceiling { uuid: sp.player().uuid.clone(), room: "Fake Room".into(), level: 12 }]).unwrap();
        let host = {
            let (sp, store) = (sp.clone(), store.clone());
            Hooked { hook: Arc::new(move |_, n| {
                if n == 1 {
                    store.fail_ceiling_loads.store(true, Ordering::SeqCst);
                }
                if n >= 2 {
                    sp.stop().unwrap();
                }
            }), silent: false }
        };
        let song = song("ceiling-unread-below.mp3");
        let r = announce(&rooms(&sp), &host, &*store, &song, &quick(None, &stop));
        let _ = std::fs::remove_file(&song);
        assert!(!r.any_failed(), "{}", r.text());
        assert_eq!(sp.state().volume, 12, "never back above the ceiling seen at the start: {}", r.text());
    }

    #[test]
    fn a_volume_turned_by_hand_to_the_limited_level_is_not_said_to_be_held_back_by_the_limit() {
        let (sp, store, stop) = (music(), Arc::new(MemStore::default()), AtomicBool::new(false));
        store.save_ceilings(&[crate::domain::ceiling::Ceiling { uuid: sp.player().uuid.clone(), room: "Fake Room".into(), level: 50 }]).unwrap();
        let host = {
            let (sp, store) = (sp.clone(), store.clone());
            Hooked { hook: Arc::new(move |_, n| {
                if n == 1 {
                    // the ceiling comes down to 10, and someone turns the room to exactly 10 themselves
                    store.save_ceilings(&[crate::domain::ceiling::Ceiling { uuid: sp.player().uuid.clone(), room: "Fake Room".into(), level: 10 }]).unwrap();
                    sp.edit(|s| s.volume = 10);
                }
                if n >= 2 {
                    sp.stop().unwrap();
                }
            }), silent: false }
        };
        let song = song("ceiling-by-hand.mp3");
        let r = announce(&rooms(&sp), &host, &*store, &song, &quick(Some(40), &stop));
        let _ = std::fs::remove_file(&song);
        assert_eq!(sp.state().volume, 10, "{}", r.text());
        assert!(!r.text().contains("because of its volume limit") && !r.text().contains("is at volume"), "{}", r.text());
    }

    #[test]
    fn a_fixed_volume_above_its_ceiling_plays_nothing_when_no_volume_was_asked() {
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        sp.edit(|s| s.caps.fixed_volume = true);
        store.save_ceilings(&[crate::domain::ceiling::Ceiling { uuid: sp.player().uuid.clone(), room: "Fake Room".into(), level: 12 }]).unwrap();
        let song = song("ceiling-fixed.mp3");
        let r = announce(&rooms(&sp), &FakeHost::default(), &store, &song, &quick(None, &stop));
        let _ = std::fs::remove_file(&song);
        assert!(r.failed.len() == 1 && r.failed[0].contains("volume of Fake Room is fixed") && r.failed[0].contains("ceiling"), "{}", r.text());
        assert!(sp.writes().is_empty() && sp.actions().is_empty() && store.note_count() == 0);
    }

    fn song_again() -> PathBuf {
        song("again.mp3")
    }

    #[test]
    fn a_room_above_the_volume_asked_that_cannot_be_lowered_plays_nothing() {
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        sp.fail_volume_of("RINCON_FAKE01400");
        let song = song("louder.mp3");
        let r = announce(&rooms(&sp), &FakeHost::default(), &store, &song, &quick(Some(10), &stop));
        assert!(r.heard.is_empty() && r.failed.len() == 1, "{}", r.text());
        assert!(r.failed[0].contains("Couldn't set the volume of Fake Room to 10") && r.failed[0].contains("try again"), "{}", r.failed[0]);
        assert_eq!((sp.state().volume, sp.media().unwrap().uri, store.note_count()), (20, sp.player().queue_uri(), 0));
        assert!(sp.actions().is_empty(), "nothing was stopped or loaded again: {:?}", sp.actions());
        // a room that stays quieter than asked still plays
        let sp2 = music();
        sp2.fail_volume_of("RINCON_FAKE01400");
        let r = announce(&rooms(&sp2), &ends_when_asked_twice(&sp2), &MemStore::default(), &song, &quick(Some(60), &stop));
        let _ = std::fs::remove_file(&song);
        assert!(!r.any_failed() && r.heard == ["Fake Room"], "{}", r.text());
    }

    #[test]
    fn a_ctrl_c_before_the_first_change_plays_nothing_and_raises_nothing() {
        let (sp, store) = (music(), MemStore::default());
        let stop = AtomicBool::new(true);
        let song = song("early-stop.mp3");
        let r = announce(&rooms(&sp), &FakeHost::default(), &store, &song, &quick(Some(60), &stop));
        let _ = std::fs::remove_file(&song);
        assert!(r.stopped && !r.any_failed() && r.heard.is_empty(), "{}", r.text());
        assert!(sp.writes().is_empty() && sp.actions().is_empty() && sp.queue_log().is_empty());
        assert_eq!((sp.state().volume, sp.transport().unwrap().as_str(), store.note_count()), (20, "PLAYING", 0));
    }

    #[test]
    fn a_volume_that_stays_above_the_one_asked_plays_nothing_and_leaves_the_music_alone() {
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        sp.stick_volume(true);
        let song = song("stuck-loud.mp3");
        let r = announce(&rooms(&sp), &FakeHost::default(), &store, &song, &quick(Some(10), &stop));
        let _ = std::fs::remove_file(&song);
        assert!(r.heard.is_empty() && r.failed.len() == 1 && r.failed[0].contains("Couldn't set the volume of Fake Room to 10"), "{}", r.text());
        assert!(sp.actions().is_empty() && sp.queue_log().is_empty(), "nothing was stopped or loaded again: {:?} {:?}", sp.actions(), sp.queue_log());
        assert_eq!((sp.transport().unwrap().as_str(), sp.state().volume, store.note_count()), ("PLAYING", 20, 0));
    }

    #[test]
    fn a_bug_before_the_file_is_sent_is_caught_for_a_single_group_too() {
        struct Boom;
        impl MediaHost for Boom {
            fn serve_list(&self, _: &[std::path::PathBuf], _: &str) -> R<Box<dyn crate::app::ports::ServedList>> {
                unreachable!()
            }
            fn serve_file(&self, _: &Path, _: &str) -> R<Box<dyn Served>> {
                panic!("a bug in the file server")
            }
            fn serve_bytes(&self, _: &str, _: Vec<u8>, _: &str) -> R<Box<dyn Served>> {
                unreachable!()
            }
            fn url_prefix(&self, _: &str) -> Option<String> {
                None
            }
        }
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        let song = song("boom.mp3");
        let r = announce(&rooms(&sp), &Boom, &store, &song, &quick(None, &stop));
        let _ = std::fs::remove_file(&song);
        assert!(r.failed.iter().any(|f| f.contains("Something went wrong inside sonostune")), "{}", r.text());
        assert!(sp.actions().is_empty() && sp.writes().is_empty());
    }

    #[test]
    fn a_volume_someone_changed_while_it_played_is_left_alone() {
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        let host = {
            let sp = sp.clone();
            Hooked { hook: Arc::new(move |_, n| if n == 2 { sp.edit(|s| s.volume = 35); sp.stop().unwrap(); }), silent: false }
        };
        let song = song("theirs-volume.mp3");
        let r = announce(&rooms(&sp), &host, &store, &song, &quick(Some(60), &stop));
        let _ = std::fs::remove_file(&song);
        assert!(!r.any_failed() && r.notes.iter().any(|n| n.contains("was changed while the announcement played") && n.contains("35")), "{}", r.text());
        assert_eq!(sp.state().volume, 35);
        assert_eq!(store.note_count(), 0, "nothing of ours is left to put back");
    }

    #[test]
    fn a_bug_while_one_room_goes_back_does_not_skip_the_rest() {
        let (sp, kitchen, den) = house();
        let (store, stop) = (MemStore::default(), AtomicBool::new(false));
        sp.set_media(&Media { uri: sp.player().queue_uri(), meta: String::new() }).unwrap();
        sp.fill_queue(3);
        sp.play_from_queue_at(2);
        let host = {
            let sp = sp.clone();
            Hooked { hook: Arc::new(move |_, n| if n == 2 { sp.panic_on_volume(true); sp.stop().unwrap(); }), silent: false }
        };
        let song = song("panic-room.mp3");
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| announce(&rooms(&sp), &host, &store, &song, &quick(Some(55), &stop))));
        let _ = std::fs::remove_file(&song);
        sp.panic_on_volume(false);
        let r = r.expect("the bugs are caught inside");
        let said = r.problems.iter().filter(|p| p.contains("Something went wrong while putting")).count();
        assert_eq!(said, 3, "one for each room: {}", r.text());
        assert!(r.problems.iter().any(|p| p.contains("Kitchen")) && r.problems.iter().any(|p| p.contains("Den")));
        assert_eq!(sp.media().unwrap().uri, sp.player().queue_uri(), "the source still went back");
        assert_eq!(store.note_count(), 1, "something is not back, so the note stays");
        let _ = (kitchen, den);
    }

    #[test]
    fn a_sound_that_ended_between_two_looks_is_not_blamed_on_the_firewall() {
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        // the speaker asked for the file, played it and stopped before we looked
        let host = {
            let sp = sp.clone();
            Hooked { hook: Arc::new(move |_, _| sp.stop().unwrap()), silent: false }
        };
        let song = song("quick.mp3");
        let r = announce(&rooms(&sp), &host, &store, &song, &quick(Some(40), &stop));
        assert!(!r.any_failed() && r.heard == ["Fake Room"], "{}", r.text());
        back_on_the_music(&sp, &store);
        // no fetch counted, but the place in the file moved
        let sp = music();
        let host = {
            let sp = sp.clone();
            Hooked { hook: Arc::new(move |_, _| { sp.stop().unwrap(); sp.set_now(NowPlaying { position: Some(Duration::from_secs(2)), ..sp.now_playing().unwrap() }); }), silent: true }
        };
        let r = announce(&rooms(&sp), &host, &MemStore::default(), &song, &quick(None, &stop));
        let _ = std::fs::remove_file(&song);
        assert!(!r.any_failed() && r.heard == ["Fake Room"], "{}", r.text());
    }

    #[test]
    fn a_group_whose_leader_is_not_among_the_rooms_is_said() {
        let member = Arc::new(FakeSpeaker::with_player(Player { address: "192.0.2.11".into(), uuid: "RINCON_KITCHEN".into(), room: "Kitchen".into() }));
        member.set_coordinator("RINCON_KITCHEN", "RINCON_LIVING");
        let only: [&dyn QueueSpeaker; 1] = [&*member];
        let (lead, failed) = leaders(&only);
        assert!(lead.is_empty() && failed.len() == 1 && failed[0].contains("Couldn't find the room that leads the group of Kitchen"), "{failed:?}");
    }

    #[test]
    fn pressing_stop_while_the_voice_works_plays_nothing() {
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        let r = say(&FakeVoice::interrupted(), &std::env::temp_dir(), "hello", &rooms(&sp), &FakeHost::default(), &store, &quick(Some(50), &stop)).unwrap();
        assert!(r.stopped && !r.any_failed() && r.heard.is_empty(), "{}", r.text());
        assert!(sp.writes().is_empty() && sp.actions().is_empty());
    }

    #[test]
    fn a_volume_that_does_not_come_back_is_said_with_what_to_do_and_the_note_stays() {
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        sp.volume_ceiling(30);
        let song = song("ceiling.mp3");
        let r = announce(&rooms(&sp), &ends_when_asked_twice(&sp), &store, &song, &quick(Some(60), &stop));
        let _ = std::fs::remove_file(&song);
        // the speaker kept it at 30 while it played, then went back to 20: nothing wrong
        assert!(!r.any_failed(), "{}", r.text());
        sp.volume_ceiling(100);
        let r = {
            let sp2 = sp.clone();
            let host = Hooked { hook: Arc::new(move |_, n| if n >= 2 { sp2.stop().unwrap(); sp2.fail_volume_of("RINCON_FAKE01400"); }), silent: false };
            let song = self::song("stuck.mp3");
            let r = announce(&rooms(&sp), &host, &store, &song, &quick(Some(60), &stop));
            let _ = std::fs::remove_file(&song);
            r
        };
        assert!(r.problems.iter().any(|p| p.contains("The volume in Fake Room") || p.contains("Couldn't check the volume")), "{}", r.text());
        assert_eq!(store.note_count(), 1, "something is not back, so the note stays for the next start");
    }

    /// Living Room leads Kitchen and Den.
    fn house() -> (Arc<FakeSpeaker>, Player, Player) {
        let p = |room: &str, uuid: &str, ip: &str| Player { address: ip.into(), uuid: uuid.into(), room: room.into() };
        let (living, kitchen, den) = (p("Living Room", "RINCON_LIVING", "192.0.2.10"), p("Kitchen", "RINCON_KITCHEN", "192.0.2.11"), p("Den", "RINCON_DEN", "192.0.2.12"));
        let sp = Arc::new(FakeSpeaker::with_player(living.clone()));
        for (m, l) in [("RINCON_KITCHEN", "RINCON_LIVING"), ("RINCON_DEN", "RINCON_LIVING")] {
            sp.set_coordinator(m, l);
        }
        sp.set_layout_rooms(vec![living, kitchen.clone(), den.clone()]);
        sp.edit(|s| {
            s.grouped_with = vec!["Kitchen".into(), "Den".into()];
            s.volume = 30;
        });
        sp.set_room_volume(&kitchen, 15).unwrap();
        sp.set_room_volume(&den, 40).unwrap();
        (sp, kitchen, den)
    }

    #[test]
    fn a_fixed_volume_refuses_a_volume_up_front_and_nothing_is_changed() {
        let (store, stop) = (MemStore::default(), AtomicBool::new(false));
        // this room
        let sp = music();
        sp.edit(|s| s.caps.fixed_volume = true);
        let song = song("fixed.mp3");
        let r = announce(&rooms(&sp), &FakeHost::default(), &store, &song, &quick(Some(50), &stop));
        assert!(r.failed[0].contains("volume of Fake Room is fixed") && r.failed[0].contains("--volume") && r.failed[0].contains("Sonos app"), "{}", r.failed[0]);
        assert!(r.heard.is_empty() && sp.actions().is_empty() && sp.writes().is_empty() && store.note_count() == 0);
        // without a volume asked for it plays, as a fixed room has always done
        let sp = music();
        sp.edit(|s| s.caps.fixed_volume = true);
        let r = announce(&rooms(&sp), &ends_when_asked_twice(&sp), &store, &song, &quick(None, &stop));
        assert!(!r.any_failed(), "{}", r.text());
        // another room of the group
        let (sp, _kitchen, den) = house();
        sp.fix_volume_of(&den.uuid);
        let before = sp.state().volume;
        let r = announce(&rooms(&sp), &FakeHost::default(), &store, &song, &quick(Some(55), &stop));
        let _ = std::fs::remove_file(&song);
        assert!(r.failed[0].contains("volume of Den is fixed"), "{}", r.failed[0]);
        assert!(sp.writes().is_empty() && sp.actions().is_empty() && sp.state().volume == before && store.note_count() == 0);
    }

    #[test]
    fn a_group_hears_it_through_its_leader_and_every_room_gets_its_own_volume_back() {
        let (sp, kitchen, den) = house();
        let (store, stop) = (MemStore::default(), AtomicBool::new(false));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let host = {
            let (sp, seen, kitchen, den) = (sp.clone(), seen.clone(), kitchen.clone(), den.clone());
            Hooked { hook: Arc::new(move |_, n| {
                if n == 1 {
                    seen.lock().unwrap().push((sp.state().volume, sp.volume_of(&kitchen.uuid), sp.volume_of(&den.uuid)));
                } else {
                    sp.stop().unwrap();
                }
            }), silent: false }
        };
        let song = song("group.mp3");
        let r = announce(&rooms(&sp), &host, &store, &song, &quick(Some(55), &stop));
        let _ = std::fs::remove_file(&song);
        assert!(!r.any_failed(), "{}", r.text());
        assert_eq!(r.heard, ["Living Room", "Kitchen", "Den"]);
        assert_eq!(*seen.lock().unwrap(), [(55, 55, 55)]);
        assert_eq!((sp.state().volume, sp.volume_of(&kitchen.uuid), sp.volume_of(&den.uuid)), (30, 15, 40), "each room goes back to its own level, not one level for all");
        assert!(sp.changes().is_empty(), "the group was never taken apart: {:?}", sp.changes());
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_room_that_left_the_group_while_it_played_is_joined_again() {
        let (sp, kitchen, _) = house();
        let (store, stop) = (MemStore::default(), AtomicBool::new(false));
        let host = {
            let (sp, kitchen) = (sp.clone(), kitchen.clone());
            Hooked { hook: Arc::new(move |_, n| if n == 2 { sp.leave_room(&kitchen).unwrap(); sp.stop().unwrap(); }), silent: false }
        };
        let song = song("kicked.mp3");
        let r = announce(&rooms(&sp), &host, &store, &song, &quick(None, &stop));
        let _ = std::fs::remove_file(&song);
        assert!(!r.any_failed(), "{}", r.text());
        assert_eq!(sp.coordinator_of(&kitchen.uuid).unwrap(), "RINCON_LIVING");
        assert_eq!(sp.changes(), ["RINCON_KITCHEN leaves", "RINCON_KITCHEN joins RINCON_LIVING"]);
    }

    #[test]
    fn a_room_that_cannot_be_joined_again_says_how_to_do_it_by_hand() {
        let (sp, kitchen, _) = house();
        let (store, stop) = (MemStore::default(), AtomicBool::new(false));
        let host = {
            let (sp, kitchen) = (sp.clone(), kitchen.clone());
            Hooked { hook: Arc::new(move |_, n| if n == 2 { sp.leave_room(&kitchen).unwrap(); sp.stop().unwrap(); sp.fail_join(true); }), silent: false }
        };
        let song = song("lost.mp3");
        let r = announce(&rooms(&sp), &host, &store, &song, &quick(None, &stop));
        let _ = std::fs::remove_file(&song);
        assert!(r.problems.iter().any(|p| p.contains("Kitchen")), "{}", r.text());
        assert_eq!(store.note_count(), 1);
    }

    #[test]
    fn every_room_announces_through_its_leader_only() {
        let (sp, kitchen, den) = house();
        // a second house on its own: a room alone
        let attic = Player { address: "192.0.2.20".into(), uuid: "RINCON_ATTIC".into(), room: "Attic".into() };
        let alone = Arc::new(FakeSpeaker::with_player(attic));
        alone.edit(|s| s.volume = 25);
        let both: [&dyn QueueSpeaker; 2] = [&*sp, &*alone];
        let (lead, failed) = leaders(&both);
        assert_eq!((lead, failed.len()), (vec![0, 1], 0));
        // Kitchen as a member is not a leader: asked about itself it says Living Room
        let member = Arc::new(FakeSpeaker::with_player(kitchen.clone()));
        member.set_coordinator("RINCON_KITCHEN", "RINCON_LIVING");
        let three: [&dyn QueueSpeaker; 3] = [&*sp, &*member, &*alone];
        assert_eq!(leaders(&three).0, vec![0, 2], "a member plays what its leader plays");
        let _ = den;
        // both groups play at once and both come back
        let (store, stop) = (MemStore::default(), AtomicBool::new(false));
        let host = {
            let (a, b) = (sp.clone(), alone.clone());
            Hooked { hook: Arc::new(move |at, n| if n >= 2 { let _ = if at == "192.0.2.10" { a.stop() } else { b.stop() }; }), silent: false }
        };
        let song = song("all.mp3");
        let r = announce(&three, &host, &store, &song, &quick(Some(50), &stop));
        let _ = std::fs::remove_file(&song);
        assert!(!r.any_failed(), "{}", r.text());
        assert_eq!(r.heard.len(), 4, "{:?}", r.heard);
        assert_eq!((sp.state().volume, alone.state().volume), (30, 25));
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_room_that_cannot_say_how_it_is_grouped_is_skipped_and_said() {
        let sp = Arc::new(FakeSpeaker::new());
        sp.fail_coordinator(true);
        let (store, stop) = (MemStore::default(), AtomicBool::new(false));
        let song = song("skip.mp3");
        let r = announce(&rooms(&sp), &FakeHost::default(), &store, &song, &quick(None, &stop));
        let _ = std::fs::remove_file(&song);
        assert!(r.failed[0].contains("Couldn't tell which rooms play together with Fake Room") && r.failed[0].contains("Try again"), "{}", r.failed[0]);
        assert!(sp.actions().is_empty());
    }

    #[test]
    fn a_loop_that_holds_the_room_makes_room_for_the_announcement_and_carries_on() {
        use crate::app::auto::{Channel, Handle};
        use crate::app::live::Pace;
        let (sp, store, stop) = (music(), Arc::new(MemStore::default()), AtomicBool::new(false));
        let uuid = sp.player().uuid.clone();
        crate::app::ceiling::set(&*sp, &*store, Some(70), crate::app::ceiling::Via::Window).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let looping = Handle::start_ceilings(sp.clone(), store.clone(), Box::new(Channel::new(rx, Pace::default())), Box::new(|_| {}), None);
        let until = Instant::now() + Duration::from_secs(5);
        while !store.lock_held(&uuid) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(2));
        }
        let song = song("lent.mp3");
        let r = announce(&rooms(&sp), &FakeHost::default(), &*store, &song, &quick(Some(50), &stop));
        let _ = std::fs::remove_file(&song);
        assert!(!r.any_failed(), "{}", r.text());
        assert_eq!(r.heard.len(), 1, "{:?}", r.heard);
        assert_eq!(sp.state().volume, 20, "the volume is back");
        let until = Instant::now() + Duration::from_secs(5);
        while !store.lock_held(&uuid) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(store.lock_held(&uuid), "the loop has the room again");
        sp.edit(|s| s.volume = 95);
        tx.send(()).unwrap();
        let until = Instant::now() + Duration::from_secs(5);
        while sp.state().volume != 70 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(sp.state().volume, 70, "and keeps the ceiling");
        looping.finish();
    }

    #[test]
    fn a_room_that_something_here_has_and_another_sonostune_has_say_different_things() {
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        let held = store.lock_auto(&sp.player().uuid).unwrap().got().unwrap();
        let song = song("here.mp3");
        let r = announce(&rooms(&sp), &FakeHost::default(), &store, &song, &quick(Some(60), &stop));
        assert!(r.failed[0].contains("in this sonostune") && r.failed[0].contains("try again"), "{}", r.failed[0]);
        drop(held);
        store.foreign.lock().unwrap().push(sp.player().uuid.clone());
        let r = announce(&rooms(&sp), &FakeHost::default(), &store, &song, &quick(Some(60), &stop));
        let _ = std::fs::remove_file(&song);
        assert!(r.failed[0].contains("Another sonostune") && r.failed[0].contains("try again"), "{}", r.failed[0]);
        assert!(sp.writes().is_empty() && sp.actions().is_empty());
    }

    #[test]
    fn a_room_busy_with_something_else_is_left_alone() {
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        let _held = store.lock_auto(&sp.player().uuid).unwrap().got().unwrap();
        let song = song("busy.mp3");
        let r = announce(&rooms(&sp), &FakeHost::default(), &store, &song, &quick(Some(60), &stop));
        let _ = std::fs::remove_file(&song);
        assert!(r.failed[0].contains("busy") && r.failed[0].contains("try again"), "{}", r.failed[0]);
        assert!(sp.writes().is_empty() && sp.actions().is_empty());
    }

    #[test]
    fn a_note_from_a_run_that_died_is_dealt_with_first() {
        use crate::domain::note::{Back, Job, Note};
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        let me = sp.player().clone();
        let a = Announce { volumes: vec![Raised { room: me.clone(), was: 20, set: 60 }], ours: Some("http://192.0.2.9:".into()), back: Back::Nothing, playing: true };
        store.save_note(&Note { room: me.uuid.clone(), name: "Fake Room".into(), since: recover::unix_now(), job: Job::Announce(Box::new(a)) }).unwrap();
        sp.edit(|s| s.volume = 60);
        let song = song("after-kill.mp3");
        let r = announce(&rooms(&sp), &ends_when_asked_twice(&sp), &store, &song, &quick(None, &stop));
        let _ = std::fs::remove_file(&song);
        assert!(!r.any_failed(), "{}", r.text());
        assert!(r.notes.iter().any(|n| n.contains("Last time an announcement in Fake Room ended before it finished")), "{}", r.text());
        assert_eq!(sp.state().volume, 20);
    }

    #[test]
    fn saying_a_message_makes_a_sound_file_and_announces_it() {
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        let voice = FakeVoice::default();
        let folder = std::env::temp_dir();
        let r = say(&voice, &folder, "  Dinner is ready  ", &rooms(&sp), &ends_when_asked_twice(&sp), &store, &quick(Some(50), &stop)).unwrap();
        assert!(!r.any_failed(), "{}", r.text());
        assert_eq!(voice.said(), ["Dinner is ready"]);
        back_on_the_music(&sp, &store);
    }

    #[test]
    fn a_message_that_is_too_long_and_a_voice_that_fails_touch_nothing() {
        let (sp, store, stop) = (music(), MemStore::default(), AtomicBool::new(false));
        let voice = FakeVoice::default();
        let long = "word ".repeat(300);
        let e = say(&voice, &std::env::temp_dir(), &long, &rooms(&sp), &FakeHost::default(), &store, &quick(None, &stop)).unwrap_err().to_string();
        assert!(e.contains("too long") && e.contains("1000"), "{e}");
        assert!(voice.said().is_empty(), "nothing was spoken");
        let broken = FakeVoice::failing();
        let e = say(&broken, &std::env::temp_dir(), "hi", &rooms(&sp), &FakeHost::default(), &store, &quick(None, &stop)).unwrap_err().to_string();
        assert!(e.contains("No voice"), "{e}");
        assert!(sp.writes().is_empty() && sp.actions().is_empty());
    }

    const SPOTIFY: &str = "x-sonos-vli:RINCON_FAKE01400:2,spotify:6f3a9c";

    /// A room that plays the Spotify app, at volume 20.
    fn app_session() -> Arc<FakeSpeaker> {
        let sp = Arc::new(FakeSpeaker::new());
        sp.edit(|s| s.volume = 20);
        sp.plays_session(SPOTIFY);
        sp.set_now(NowPlaying { uri: SPOTIFY.into(), state: Play::Playing, ..Default::default() });
        sp
    }

    #[test]
    fn a_room_that_cant_be_put_back_is_left_alone_unless_the_person_said_go_on() {
        let (sp, store, stop) = (app_session(), MemStore::default(), AtomicBool::new(false));
        let song = song("session.mp3");
        let r = announce(&rooms(&sp), &ends_when_asked_twice(&sp), &store, &song, &quick(Some(50), &stop));
        let _ = std::fs::remove_file(&song);
        assert!(r.any_failed() && r.heard.is_empty(), "{}", r.text());
        let said = r.text();
        assert!(said.contains("Spotify") && said.contains("can't put it back") && said.contains("--anyway"), "{said}");
        assert!(!said.contains("6f3a9c"), "the address is never shown: {said}");
        assert_eq!(sp.media().unwrap().uri, SPOTIFY);
        assert_eq!(sp.state().volume, 20, "no volume was written");
        assert!(sp.writes().is_empty() && sp.actions().is_empty(), "nothing was played or stopped: {:?}", sp.actions());
        assert_eq!(store.note_count(), 0, "no note: nothing changed");
    }

    #[test]
    fn the_rooms_to_ask_about_are_the_ones_that_play_a_session() {
        let (app, music) = (app_session(), music());
        assert_eq!(cant_put_back(&rooms(&app)).len(), 1);
        assert_eq!(cant_put_back(&rooms(&app))[0].session, Session::SpotifyApp);
        assert!(cant_put_back(&rooms(&music)).is_empty(), "a queue can be loaded again");
    }

    #[test]
    fn a_radio_or_a_web_stream_that_cannot_be_put_back_is_named_by_its_word_and_never_its_address() {
        for (uri, source, en_tail, nl_tail) in [
            ("x-sonosapi-stream:s24861?sid=254&flags=8224&sn=0", Source::Radio, "the radio", "de radio"),
            ("http://192.0.2.5:5000/stream?token=secret", Source::Stream, "an internet stream", "een internetstream"),
        ] {
            let said = || {
                let (sp, store, stop) = (Arc::new(FakeSpeaker::new()), MemStore::default(), AtomicBool::new(false));
                sp.edit(|s| s.volume = 20);
                sp.set_media(&Media { uri: uri.into(), meta: String::new() }).unwrap();
                sp.set_now(NowPlaying { uri: uri.into(), state: Play::Playing, ..Default::default() }.with_source(source.clone()));
                // the announcement is loaded another way, so the first source change is the put-back
                sp.fail_set_media_from(1);
                let song = song("radio-back.mp3");
                let r = announce(&rooms(&sp), &ends_when_asked_twice(&sp), &store, &song, &quick(Some(50), &stop));
                let _ = std::fs::remove_file(&song);
                r.problems.join(" ")
            };
            let en = said();
            assert!(en.contains(&format!("did not go back to {en_tail} (")), "{en}");
            let nl = crate::i18n::tests::in_language("nl", said);
            assert!(nl.contains(&format!("is niet teruggegaan naar {nl_tail} (")), "{nl}");
            for text in [&en, &nl] {
                assert!(!text.contains("x-sonosapi") && !text.contains("sid=") && !text.contains("token") && !text.contains("192.0.2.5"), "{text}");
            }
        }
    }

    #[test]
    fn going_on_anyway_plays_and_names_the_source_that_did_not_come_back() {
        let (sp, store, stop) = (app_session(), MemStore::default(), AtomicBool::new(false));
        let song = song("session-anyway.mp3");
        let o = Options { anyway: true, ..quick(Some(50), &stop) };
        let r = announce(&rooms(&sp), &ends_when_asked_twice(&sp), &store, &song, &o);
        let _ = std::fs::remove_file(&song);
        assert_eq!(r.heard, ["Fake Room"], "it played");
        assert_eq!(sp.state().volume, 20, "the volume is back");
        assert_eq!(r.problems.len(), 1, "{}", r.text());
        assert!(r.problems[0].contains("did not go back to Spotify") && r.problems[0].contains("Sonos app"), "{}", r.problems[0]);
        assert!(!r.text().contains("6f3a9c") && !r.text().contains("x-sonos-vli"), "the address is never shown: {}", r.text());
        // the note that stays names the kind, never the address
        let note = store.note_text(&sp.player().uuid).unwrap();
        assert!(note.contains("Spotify") && !note.contains("6f3a9c") && !note.contains("vli"), "{note}");
    }

}
