//! Move the music to another room: what plays here goes on in the other room and stops here.
//!
//! The room that plays leads its group, and the lead can be handed to another room: the music, the place in
//! it and the queue go along, and the old leader leaves and plays on its own. So the other room first joins
//! this room's group, at this room's volume, and then takes over the lead. Nothing is copied or kept: not a
//! queue, not a radio station's address. Whatever fails half way, both rooms are put back as they were, also
//! when something panics (the guard below does it on the way out).

use super::grouping::names;
use super::playback::{self, Open, Ours};
use super::ports::{LockOutcome, Speaker, Store};
use crate::domain::now::clean_text;
use crate::domain::player::{find_room, Found};
use crate::domain::ceiling;
use crate::domain::{Play, Player, Source};
use crate::i18n::msg;
use crate::R;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::connect::{noted, pick_list, several_called};

/// Move what the room of `sp` plays to the room called `target`. `rooms` is every room on the network.
/// The room that gets the music is never taken above its own volume ceiling (from `store`). A ceilings file that can't
/// be read stops the move before anything changes, with what to do: it is never taken for "no ceiling". A session from
/// another app (the Spotify app, AirPlay) can't be put back: unless `anyway`, nothing changes and the error says so.
///
/// `stop` is the person's Ctrl-C (or the window closing), looked at between the steps. Before the hand-over is sent it ends the
/// move and puts both rooms back; once it is sent, the move is finished (it takes a moment), so what is left is one of two known
/// states, never half of each. The waits for the speakers to show the change are not cut short by it.
#[allow(clippy::too_many_arguments)]
pub fn move_music(sp: &dyn Speaker, rooms: &[Player], ours: Ours, open: Open, target: &str, store: &dyn Store, anyway: bool, stop: &AtomicBool) -> R<String> {
    move_with(sp, rooms, ours, open, target, store, Settle::default(), anyway, stop)
}

/// How long to wait for the speakers' layout to show the hand-over: they take a moment to report it.
#[derive(Clone, Copy)]
struct Settle {
    every: Duration,
    /// How long between two readings that must agree before a volume is put back.
    apart: Duration,
    /// How many times the layout is read, the first at once.
    tries: usize,
}

impl Default for Settle {
    fn default() -> Self {
        Settle { every: Duration::from_millis(300), apart: Duration::from_millis(600), tries: 17 }
    }
}

/// What the layout says after the hand-over.
enum Look {
    /// The other room leads and this room is on its own.
    Led,
    /// The other room still follows this room: nothing happened.
    Old,
    /// It can't be read, or it says something we didn't expect. Why.
    Unknown(String),
}

fn look(sp: &dyn Speaker, me: &Player, to: &Player) -> Look {
    match (sp.coordinator_of(&to.uuid), sp.coordinator_of(&me.uuid)) {
        (Ok(t), Ok(m)) if t == to.uuid && m == me.uuid => Look::Led,
        (Ok(t), Ok(m)) if t != to.uuid && m == me.uuid => Look::Old,
        (Err(e), _) | (_, Err(e)) => Look::Unknown(e.to_string()),
        _ => Look::Unknown(msg!("move-layout-odd")),
    }
}

/// Read the layout until it shows the hand-over, or the tries are used up. The last reading counts.
fn settle(sp: &dyn Speaker, me: &Player, to: &Player, wait: Settle, tries: usize) -> Look {
    let mut last = Look::Old;
    for i in 0..tries {
        last = look(sp, me, to);
        if matches!(last, Look::Led) {
            break;
        }
        if i + 1 < tries {
            std::thread::sleep(wait.every);
        }
    }
    last
}

#[allow(clippy::too_many_arguments)]
fn move_with(sp: &dyn Speaker, rooms: &[Player], ours: Ours, open: Open, target: &str, store: &dyn Store, wait: Settle, anyway: bool, stop: &AtomicBool) -> R<String> {
    let ceilings = store.load_ceilings()?;
    let me = sp.player();
    let mine = clean_text(&me.room);
    // a room that has this room's name is another room (two speakers can be called the same): only its id or address picks it
    let others: Vec<Player> = rooms.iter().filter(|p| p.uuid != me.uuid).cloned().collect();
    let (list, twins) = pick_list(rooms, me);
    let wanted = target.trim();
    if wanted.is_empty() {
        return Err(noted(msg!("move-say-which", rooms = list.as_str()), twins).into());
    }
    if wanted.eq_ignore_ascii_case(me.room.trim()) && !others.iter().any(|p| p.uuid == wanted || p.address == wanted) {
        return Err(noted(msg!("move-itself", room = mine.as_str(), rooms = list.as_str()), twins).into());
    }
    let to = match find_room(&others, wanted) {
        Found::One(p) => p.clone(),
        Found::Several(same) => return Err(several_called(wanted, &same)),
        Found::Nobody => {
            return Err(if others.is_empty() { msg!("move-no-other-room", wanted = clean_text(wanted)) } else { noted(msg!("rooms-no-room", wanted = clean_text(wanted), rooms = list.as_str()), twins) }.into());
        }
    };
    let theirs = clean_text(&to.room);
    // Both rooms are held while the music moves, so a measurement, a fade or a loop can't change either one meanwhile.
    // Always in one order, so two moves the other way round can't wait on each other.
    let _locks = {
        let mut both = [(me.uuid.as_str(), mine.as_str()), (to.uuid.as_str(), theirs.as_str())];
        both.sort();
        let mut held = Vec::new();
        for (uuid, room) in both {
            match super::service::lock_for_job(store, uuid) {
                Ok(LockOutcome::Got(lock)) => held.push(lock),
                Ok(_) => return Err(msg!("move-room-busy", room = room).into()),
                Err(e) => return Err(msg!("move-room-cant-lock", room = room, why = e.to_string()).into()),
            }
        }
        held
    };
    // Either room may be held by a clock rule's profile, or have a note from something that was cut short: a move would
    // write over it, and its put-back would then write over the move.
    for (uuid, room) in [(me.uuid.as_str(), mine.as_str()), (to.uuid.as_str(), theirs.as_str())] {
        if let Some(said) = super::recover::held_by_clock_room(store, uuid, room) {
            return Err(said.into());
        }
        if !matches!(store.load_note(uuid), Ok(None)) {
            let command = format!("sonostune recover {}", super::regroup::option("--room", room));
            return Err(msg!("move-note-pending", room = room, command = command).into());
        }
    }
    let cant = || -> Box<dyn std::error::Error + Send + Sync> { msg!("move-cant-check", room = mine.as_str()).into() };
    let cant_theirs = || -> Box<dyn std::error::Error + Send + Sync> { msg!("move-target-cant-check", other = theirs.as_str()).into() };

    // a room that follows another plays that room's music: the move starts there
    let lead = sp.coordinator_of(&me.uuid).map_err(|_| cant())?;
    if lead != me.uuid {
        let lead_room = rooms.iter().find(|p| p.uuid == lead).map(|p| clean_text(&p.room)).unwrap_or_default();
        let command = super::regroup::line(&format!("sonostune {} move", super::regroup::option("--room", &lead_room)), theirs.as_str(), "", super::regroup::shell_word);
        return Err(msg!("move-follows", room = mine.as_str(), lead = lead_room.as_str(), command = command).into());
    }

    // what can't move, said before anything changes
    let n = playback::now(sp, ours(sp).as_deref())?;
    match &n.source {
        Source::Tv => return Err(msg!("move-tv", room = mine.as_str()).into()),
        Source::LineIn => return Err(msg!("move-line-in", room = mine.as_str()).into()),
        Source::Nothing => return Err(msg!("move-nothing", room = mine.as_str()).into()),
        _ => {}
    }
    // a session from another app is not put back if the move fails: said before anything changes
    super::session::check_move(sp, anyway)?;

    // the other room: in this group already, or on its own and quiet. A room with a group of its own, or music of its own, is not ours to take over.
    let their_lead = sp.coordinator_of(&to.uuid).map_err(|_| cant_theirs())?;
    let was_with_us = their_lead == me.uuid;
    if !was_with_us {
        if their_lead != to.uuid || leads_others(sp, rooms, &to, &me.uuid).map_err(|_| cant_theirs())? {
            let command = format!("sonostune {} ungroup", super::regroup::option("--room", theirs.as_str()));
            return Err(msg!("move-target-grouped", other = theirs.as_str(), command = command).into());
        }
        let busy = playback::now(&*open(to.clone()), None).map_err(|_| cant_theirs())?;
        // joining takes away what the room plays, and the sound of a TV or a line-in does not come back by itself
        if matches!(busy.source, Source::Tv | Source::LineIn) {
            return Err(msg!("move-target-tv", other = theirs.as_str()).into());
        }
        if matches!(busy.state, Play::Playing | Play::Busy) {
            return Err(msg!("move-target-busy", other = theirs.as_str()).into());
        }
    }
    let mates: Vec<String> = sp.grouped_with().map_err(|_| cant())?.into_iter().filter(|m| !m.trim().eq_ignore_ascii_case(to.room.trim())).collect();
    let volume = sp.room_volume(me).map_err(|_| cant())?;
    let their_volume = sp.room_volume(&to).map_err(|_| cant_theirs())?;
    // the other room gets this room's volume, but never more than its own ceiling: a ceiling only lowers
    let level = ceiling::capped(volume, ceiling::of(&ceilings, &to.uuid));

    let mut undo = Undo { sp, store, seen: ceiling::of(&ceilings, &to.uuid), me, to: &to, was_with_us, restore_volume: None, wait, joined: false, handed: false, armed: true, modes: None, modes_lost: false };
    let fail = |undo: &mut Undo, why: String| -> Box<dyn std::error::Error + Send + Sync> {
        if undo.put_back() {
            let said = msg!("move-failed-back", other = theirs.as_str(), why = why);
            if undo.modes_lost { format!("{said} {}", msg!("playmode-not-back", room = mine.as_str())).into() } else { said.into() }
        } else {
            let mut stuck = msg!("move-failed-stuck", room = mine.as_str(), other = theirs.as_str(), why = why);
            // modes are only saved right before the hand-over, so having them means it was tried and may have dropped them
            if undo.modes.is_some() { stuck = format!("{stuck} {}", msg!("playmode-move-check")); }
            // only said when it is still turned down: a volume that is back needs no word
            if undo.restore_volume.is_some() { format!("{stuck} {}", msg!("move-turned-down", room = mine.as_str(), other = theirs.as_str())).into() } else { stuck.into() }
        }
    };

    // The person pressed stop (Ctrl-C, the window closing): looked at before every step that changes something, up to the hand-over.
    // Whatever was changed is put back, whatever the flag says while that happens: the put-back never looks at it.
    let stopped = |undo: &mut Undo| -> Option<Box<dyn std::error::Error + Send + Sync>> {
        if !stop.load(Ordering::SeqCst) {
            return None;
        }
        if undo.restore_volume.is_none() && !undo.joined {
            return Some(msg!("move-stopped-nothing", room = mine.as_str()).into());
        }
        Some(if undo.put_back() {
            let said = msg!("move-stopped-back", room = mine.as_str(), other = theirs.as_str());
            if undo.modes_lost { format!("{said} {}", msg!("playmode-not-back", room = mine.as_str())).into() } else { said.into() }
        } else {
            // the same put-back once more, as for any other way out that fails
            fail(undo, msg!("move-stop-why"))
        })
    };
    if let Some(e) = stopped(&mut undo) {
        return Err(e);
    }
    if !was_with_us {
        // it joins a group that plays: never louder than this room, whatever it was set to before
        if their_volume > level {
            // noted first: a call that lowers it and then errors or panics still gets put back
            undo.restore_volume = Some(their_volume);
            if let Err(e) = sp.set_room_volume(&to, level) {
                // a refusal that changed nothing needs no putting back: the room is as it was, and we can say so
                if sp.room_volume(&to).is_ok_and(|v| v == their_volume) {
                    undo.restore_volume = None;
                }
                return Err(fail(&mut undo, e.to_string()));
            }
        }
        if let Some(e) = stopped(&mut undo) {
            return Err(e);
        }
        // it may have joined even when the speaker says it didn't
        undo.joined = true;
        if let Err(e) = sp.join_room(&to, &me.uuid) {
            return Err(fail(&mut undo, e.to_string()));
        }
    }
    // the queue goes along with the lead; whether its shuffle, repeat and crossfade do is looked at after
    let modes = sp.media().ok().and_then(|m| super::playmode::keep(sp, &m.uri));
    if let Some(e) = stopped(&mut undo) {
        return Err(e);
    }
    // from here the hand-over may change them, even when it says it failed: every way back puts them right
    undo.modes = modes.clone();
    // past this point the flag is not looked at again: the hand-over is sent, and the move is finished or put back by what the layout shows
    let handed = sp.hand_over(me, &to.uuid);
    // trust the layout, not the answer: it takes a moment to show the change, and a refusal may have come after it
    let seen = settle(sp, me, &to, wait, if handed.is_ok() { wait.tries } else { 1 });
    match seen {
        Look::Led => undo.handed = true,
        Look::Unknown(why) => {
            // we can't tell where things stand: putting back could make it worse
            undo.armed = false;
            let mut unknown = msg!("move-unknown", room = mine.as_str(), other = theirs.as_str(), why = why);
            // the hand-over was sent, so they may be dropped; with nobody known to lead, they are left alone
            if undo.modes.is_some() { unknown = format!("{unknown} {}", msg!("playmode-move-check")); }
            return Err(if undo.restore_volume.is_some() { format!("{unknown} {}", msg!("move-turned-down", room = mine.as_str(), other = theirs.as_str())) } else { unknown }.into());
        }
        Look::Old => {}
    }
    if let Err(e) = handed {
        return Err(fail(&mut undo, e.to_string()));
    }
    if !undo.handed {
        // the layout never showed it: put back, and say the move may still have happened
        // (if this put-back fails, `fail` runs it once more: a retry)
        return Err(if undo.put_back() {
            let said = msg!("move-timed-out", other = theirs.as_str());
            if undo.modes_lost { format!("{said} {}", msg!("playmode-not-back", room = mine.as_str())).into() } else { said.into() }
        } else {
            fail(&mut undo, msg!("move-not-confirmed"))
        });
    }
    undo.armed = false;

    // the other room has the music: now it gets this room's volume (a room that was in the group keeps its own)
    let mut now_at = if was_with_us { their_volume } else { their_volume.min(level) };
    let mut unset = None;
    if !was_with_us {
        match sp.set_room_volume(&to, level) {
            Ok(()) => now_at = level,
            Err(e) => unset = Some(e.to_string()),
        }
    }
    // this room is on its own now: make sure it is quiet, and look, because a stop that didn't take is worse than a word too many
    let _ = sp.stop();
    let quiet = sp.transport().is_ok_and(|t| matches!(Play::from_transport(&t), Play::Stopped | Play::Paused));
    let said = match unset {
        None => msg!("move-done", room = mine.as_str(), other = theirs.as_str(), volume = now_at),
        Some(why) => {
            let command = format!("sonostune {} volume {level}", super::regroup::option("--room", theirs.as_str()));
            msg!("move-done-volume", room = mine.as_str(), other = theirs.as_str(), volume = now_at, why = why, command = command)
        }
    };
    // a panic here must not end a move that worked in silence: the modes of the other room may not be there
    let restored = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| super::playmode::restore(&*open(to.clone()), modes.as_ref(), &theirs)));
    let said = match restored {
        Ok(Some(not_back)) => format!("{said} {not_back}"),
        Err(_) if modes.is_some() => format!("{said} {}", msg!("playmode-not-back", room = clean_text(&theirs))),
        _ => said,
    };
    // pressed after the hand-over was sent: too late to take back, so it was finished (the same two ways out as without a stop)
    let said = if stop.load(Ordering::SeqCst) { format!("{said} {}", msg!("move-stop-too-late")) } else { said };
    let said = format!("{said} {}", if quiet { msg!("move-quiet", room = mine.as_str()) } else { msg!("move-quiet-maybe", room = mine.as_str()) });
    Ok(if mates.is_empty() { said } else { format!("{said} {}", msg!("move-done-with", rooms = names(&mates), other = theirs.as_str())) })
}

/// Does another room follow `to`? `not` is the unit of the room the music comes from, which doesn't count.
fn leads_others(sp: &dyn Speaker, rooms: &[Player], to: &Player, not: &str) -> R<bool> {
    for p in rooms.iter().filter(|p| p.uuid != to.uuid && p.uuid != not) {
        if sp.coordinator_of(&p.uuid)? == to.uuid {
            return Ok(true);
        }
    }
    Ok(false)
}

/// What to put back if the move doesn't finish. Dropping it before it was defused puts the rooms back too
/// (a panic is a way out as well).
struct Undo<'a> {
    sp: &'a dyn Speaker,
    /// Where the ceilings are kept, and the ceiling of the other room as it was when the move began.
    store: &'a dyn Store,
    seen: Option<i64>,
    me: &'a Player,
    to: &'a Player,
    was_with_us: bool,
    /// The other room's volume before we lowered it; None when we didn't, or once it is back.
    restore_volume: Option<i64>,
    wait: Settle,
    joined: bool,
    handed: bool,
    armed: bool,
    /// This room's shuffle, repeat and crossfade before the hand-over: written back when the rooms are put back.
    modes: Option<crate::domain::playmode::Modes>,
    /// The speaker would not take them back.
    modes_lost: bool,
}

impl Undo<'_> {
    /// Put both rooms back, as far as it goes. True when everything is as it was.
    fn put_back(&mut self) -> bool {
        self.armed = false;
        let mut all = true;
        // can the other room get its old volume back? Only a room that is not in this group, and not where the music went.
        let mut out = !self.handed && !self.joined;
        if self.handed {
            // the lead goes back to this room, and the other room is where it was
            let back = self.sp.join_room(self.me, &self.to.uuid).and_then(|_| self.sp.hand_over(self.to, &self.me.uuid));
            all &= back.is_ok();
            if back.is_ok() {
                self.handed = false;
                out = true;
                if self.was_with_us {
                    all &= self.sp.join_room(self.to, &self.me.uuid).is_ok();
                }
            }
        } else if self.joined && !self.was_with_us {
            let left = self.sp.leave_room(self.to);
            all &= left.is_ok();
            out = left.is_ok();
        }
        if let Some(v) = self.restore_volume {
            // never above the ceiling as it stands now (a file that can't be read keeps the one seen at the start)
            let v = ceiling::capped(v, super::ceiling::standing_or(self.store, &self.to.uuid, self.seen));
            // only when the leave or hand-back worked and the layout shows it: a room that plays the music keeps the lower volume
            if out && self.shows_alone() && self.sp.set_room_volume(self.to, v).is_ok() {
                self.restore_volume = None;
            } else {
                all = false;
            }
        }
        // the lead is back (or never left): the queue has the play modes it had. Only what differs is written.
        if all {
            if let Some(was) = self.modes.as_ref() {
                self.modes_lost = super::playmode::put_back(self.sp, was).is_err();
            }
        }
        all
    }

    /// Does the layout show the other room on its own, with the music back at this room? One reading can be
    /// stale, so two in a row, `apart` apart, must agree.
    fn shows_alone(&self) -> bool {
        let mut agreed = 0;
        for i in 0..self.wait.tries.max(1) {
            let alone = self.sp.coordinator_of(&self.to.uuid).is_ok_and(|c| c == self.to.uuid) && self.sp.coordinator_of(&self.me.uuid).is_ok_and(|c| c == self.me.uuid);
            agreed = if alone { agreed + 1 } else { 0 };
            if agreed >= 2 {
                return true;
            }
            if i + 1 < self.wait.tries {
                std::thread::sleep(if alone { self.wait.apart } else { self.wait.every });
            }
        }
        false
    }
}

impl Drop for Undo<'_> {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.put_back()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeSpeaker, MemStore};
    use crate::app::ports::Store;
    use crate::domain::ceiling::Ceiling;
    use crate::domain::NowPlaying;

    const ME: &str = "RINCON_FAKE01400";
    static NEVER: AtomicBool = AtomicBool::new(false);

    fn p(room: &str, uuid: &str) -> Player {
        Player { address: "192.0.2.9".into(), uuid: uuid.into(), room: room.into() }
    }

    fn rooms() -> Vec<Player> {
        vec![p("Fake Room", ME), p("Kitchen", "RINCON_K"), p("Office", "RINCON_O")]
    }

    /// The fake is "Fake Room", playing from `source` at volume 30; Kitchen is quiet at 10 and Office at 5.
    fn house(source: Source) -> FakeSpeaker {
        let sp = FakeSpeaker::new();
        sp.set_now(NowPlaying { source, state: Play::Playing, ..NowPlaying::default() });
        sp.edit(|s| s.volume = 30);
        sp.set_room_volume(&p("Kitchen", "RINCON_K"), 10).unwrap();
        sp.set_room_volume(&p("Office", "RINCON_O"), 5).unwrap();
        sp
    }

    fn quiet(player: Player) -> Box<dyn Speaker> {
        let other = FakeSpeaker::with_player(player);
        other.set_now(NowPlaying { state: Play::Stopped, ..NowPlaying::default() });
        Box::new(other)
    }

    fn fast(tries: usize) -> Settle {
        Settle { every: Duration::from_millis(1), apart: Duration::from_millis(2), tries }
    }

    /// An undo for the other room (Kitchen) that was lowered from `restore`, in the state a test puts it in.
    fn undo_for<'a>(sp: &'a FakeSpeaker, me: &'a Player, to: &'a Player, restore: Option<i64>, joined: bool, handed: bool) -> Undo<'a> {
        // tests that look at ceilings build their own Undo
        let store: &'static MemStore = Box::leak(Box::new(MemStore::default()));
        Undo { sp, store, seen: None, me, to, was_with_us: false, restore_volume: restore, wait: fast(3), joined, handed, armed: true, modes: None, modes_lost: false }
    }

    fn go(sp: &FakeSpeaker, to: &str) -> R<String> {
        move_with(sp, &rooms(), &|_| None, &quiet, to, &MemStore::default(), fast(17), false, &NEVER)
    }

    /// A room that is set to this source and not playing.
    fn on(source: Source) -> impl Fn(Player) -> Box<dyn Speaker> {
        move |player| {
            let other = FakeSpeaker::with_player(player);
            other.set_now(NowPlaying { source: source.clone(), state: Play::Stopped, ..NowPlaying::default() });
            Box::new(other)
        }
    }

    fn kitchen() -> Player {
        p("Kitchen", "RINCON_K")
    }

    fn lead_of(sp: &FakeSpeaker, uuid: &str) -> String {
        sp.coordinator_of(uuid).unwrap()
    }

    /// A queue in the fake room with shuffle and crossfade on, on a speaker that drops them with every hand-over.
    fn queue_with_modes() -> FakeSpeaker {
        let sp = house(Source::Queue);
        sp.set_media(&crate::domain::Media { uri: sp.player().queue_uri(), meta: String::new() }).unwrap();
        sp.have_modes("SHUFFLE_REPEAT_ONE", true);
        sp.modes_reset_by_hand_over(true);
        sp
    }

    #[test]
    fn a_hand_over_that_took_effect_but_was_reported_failed_puts_the_play_modes_back_too() {
        let sp = queue_with_modes();
        let before = sp.modes_now();
        sp.error_after_hand_over(true);
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.ends_with("Both rooms are as they were."), "{e}");
        assert_eq!(lead_of(&sp, "RINCON_K"), "RINCON_K");
        assert_eq!(lead_of(&sp, ME), ME);
        assert_eq!(sp.modes_now(), before, "the hand-back dropped them, and they were written again");
    }

    #[test]
    fn a_play_mode_that_will_not_come_back_after_the_put_back_is_said() {
        let sp = queue_with_modes();
        sp.error_after_hand_over(true);
        sp.fail_mode_writes(9);
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.contains("Both rooms are as they were.") && e.contains(&msg!("playmode-not-back", room = "Fake Room")), "{e}");
    }

    #[test]
    fn a_refused_or_ignored_hand_over_leaves_the_play_modes_alone() {
        for refuse in [true, false] {
            let sp = queue_with_modes();
            let before = sp.modes_now();
            if refuse { sp.fail_hand_over(true) } else { sp.ignore_hand_over(true) }
            assert!(go(&sp, "Kitchen").is_err());
            assert_eq!(sp.modes_now(), before, "nothing moved, nothing dropped");
            assert!(sp.mode_log().is_empty(), "and nothing is written");
        }
    }

    #[test]
    fn a_panic_after_the_hand_over_took_effect_puts_the_play_modes_back() {
        let sp = queue_with_modes();
        let (me, to) = (sp.player(), kitchen());
        let before = sp.modes_now();
        sp.hand_over(me, &to.uuid).unwrap();
        assert_ne!(sp.modes_now(), before, "the fake dropped them");
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut undo = undo_for(&sp, me, &to, None, true, true);
            undo.modes = Some(before.clone());
            panic!("a bug after the hand-over");
        }));
        assert!(result.is_err());
        assert_eq!(lead_of(&sp, ME), ME);
        assert_eq!(sp.modes_now(), before);
    }

    #[test]
    fn the_queue_keeps_shuffle_repeat_and_crossfade_when_the_music_moves() {
        let sp = house(Source::Queue);
        sp.set_media(&crate::domain::Media { uri: sp.player().queue_uri(), meta: String::new() }).unwrap();
        sp.have_modes("SHUFFLE_REPEAT_ONE", true);
        // the other room's queue comes up in its own play mode, as if the speaker dropped them with the hand-over
        let other = std::sync::Arc::new(FakeSpeaker::with_player(kitchen()));
        other.set_now(NowPlaying { state: Play::Stopped, ..NowPlaying::default() });
        let handle = other.clone();
        let open = move |_: Player| -> Box<dyn Speaker> { Box::new(handle.clone()) };
        let said = move_with(&sp, &rooms(), &|_| None, &open, "Kitchen", &MemStore::default(), fast(17), false, &NEVER).unwrap();
        assert!(!said.contains(&msg!("playmode-not-back", room = "Kitchen")), "{said}");
        assert_eq!(other.modes_now(), sp.modes_now(), "the room that has the music has the modes");
        assert_eq!(other.mode_log(), ["mode SHUFFLE_REPEAT_ONE", "crossfade true"]);
        // a room that will not take them is said, and the move still happened
        let sp = house(Source::Queue);
        sp.set_media(&crate::domain::Media { uri: sp.player().queue_uri(), meta: String::new() }).unwrap();
        sp.have_modes("SHUFFLE", false);
        let other = std::sync::Arc::new(FakeSpeaker::with_player(kitchen()));
        other.set_now(NowPlaying { state: Play::Stopped, ..NowPlaying::default() });
        other.fail_mode_writes(9);
        let handle = other.clone();
        let open = move |_: Player| -> Box<dyn Speaker> { Box::new(handle.clone()) };
        let said = move_with(&sp, &rooms(), &|_| None, &open, "Kitchen", &MemStore::default(), fast(17), false, &NEVER).unwrap();
        assert!(said.starts_with("The music moved") && said.contains(&msg!("playmode-not-back", room = "Kitchen")), "{said}");
        // a radio station has none to keep
        let sp = house(Source::Radio);
        sp.set_media(&crate::domain::Media { uri: "x-sonosapi-stream:s1?sid=254".into(), meta: String::new() }).unwrap();
        let other = std::sync::Arc::new(FakeSpeaker::with_player(kitchen()));
        other.set_now(NowPlaying { state: Play::Stopped, ..NowPlaying::default() });
        let handle = other.clone();
        let open = move |_: Player| -> Box<dyn Speaker> { Box::new(handle.clone()) };
        let _ = move_with(&sp, &rooms(), &|_| None, &open, "Kitchen", &MemStore::default(), fast(17), false, &NEVER);
        assert!(other.mode_log().is_empty());
    }

    #[test]
    fn the_room_that_gets_the_music_never_goes_above_its_own_ceiling() {
        let ceilings = MemStore::default();
        ceilings.save_ceilings(&[Ceiling { uuid: "RINCON_K".into(), room: "Kitchen".into(), level: 20 }]).unwrap();
        // this room is at 30, Kitchen is at 10: it gets 20, the most its ceiling allows
        let sp = house(Source::Queue);
        let said = move_with(&sp, &rooms(), &|_| None, &quiet, "Kitchen", &ceilings, fast(17), false, &NEVER).unwrap();
        assert!(said.starts_with("The music moved from Fake Room to Kitchen, at volume 20."), "{said}");
        assert_eq!(sp.volume_of("RINCON_K"), 20);
        assert_eq!(sp.volume_of(ME), 30, "this room is left alone");
        // a quiet source never raises Kitchen above what it had to be: 5 is under 20
        let sp = house(Source::Queue);
        sp.edit(|s| s.volume = 5);
        move_with(&sp, &rooms(), &|_| None, &quiet, "Kitchen", &ceilings, fast(17), false, &NEVER).unwrap();
        assert_eq!(sp.volume_of("RINCON_K"), 5);
        // the ceiling of another room does not count
        let other = MemStore::default();
        other.save_ceilings(&[Ceiling { uuid: "RINCON_O".into(), room: "Office".into(), level: 20 }]).unwrap();
        let sp = house(Source::Queue);
        move_with(&sp, &rooms(), &|_| None, &quiet, "Kitchen", &other, fast(17), false, &NEVER).unwrap();
        assert_eq!(sp.volume_of("RINCON_K"), 30);
    }

    #[test]
    fn a_ceilings_file_that_cannot_be_read_stops_the_move_before_anything_changes() {
        let sp = house(Source::Queue);
        let broken = MemStore::default();
        broken.fail_ceiling_loads.store(true, std::sync::atomic::Ordering::SeqCst);
        let e = move_with(&sp, &rooms(), &|_| None, &quiet, "Kitchen", &broken, fast(17), false, &NEVER).unwrap_err().to_string();
        assert!(e.contains("ceilings.txt"), "{e}");
        assert!(sp.changes().is_empty(), "no join, no hand over: {:?}", sp.changes());
        assert_eq!((sp.volume_of("RINCON_K"), sp.volume_of(ME)), (10, 30));
        assert_eq!(sp.state().transport, "PLAYING", "this room still plays");
    }

    #[test]
    fn the_background_service_is_asked_for_both_rooms_and_gets_them_back() {
        let (sp, store) = (house(Source::Queue), MemStore::default());
        let (done, seen) = crate::app::service::with_service_standing_in(&store, &[ME, "RINCON_K"], || move_with(&sp, &rooms(), &|_| None, &quiet, "Kitchen", &store, fast(17), false, &NEVER));
        assert!(done.is_ok(), "{:?}", done.err().map(|e| e.to_string()));
        assert!(seen.asked && seen.took_back);
    }

    #[test]
    fn a_room_that_something_else_holds_stops_the_move_before_anything_changes() {
        for held in [ME, "RINCON_K"] {
            let (sp, store) = (house(Source::Queue), MemStore::default());
            let busy = store.lock_auto(held).unwrap().got().expect("free");
            let e = move_with(&sp, &rooms(), &|_| None, &quiet, "Kitchen", &store, fast(17), false, &NEVER).unwrap_err().to_string();
            assert!(e.contains("is busy right now") && e.contains("try again") && e.contains("automatic profiles off"), "{e}");
            assert!(sp.changes().is_empty() && sp.writes().is_empty(), "{held}: {:?}", sp.changes());
            assert_eq!((sp.volume_of("RINCON_K"), sp.volume_of(ME), sp.state().transport.as_str()), (10, 30, "PLAYING"));
            // the other room's lock was not kept by the refused move
            let other = if held == ME { "RINCON_K" } else { ME };
            assert!(store.lock_auto(other).unwrap().got().is_some(), "{held}");
            drop(busy);
            move_with(&sp, &rooms(), &|_| None, &quiet, "Kitchen", &store, fast(17), false, &NEVER).unwrap();
            // both are free again once the move is over
            assert!(store.lock_auto(ME).unwrap().got().is_some() && store.lock_auto("RINCON_K").unwrap().got().is_some());
        }
    }

    #[test]
    fn a_note_or_a_clock_rule_in_either_room_stops_the_move_before_anything_changes() {
        use crate::domain::note::{Fade, Job, Note};
        for room in [ME, "RINCON_K"] {
            let (sp, store) = (house(Source::Queue), MemStore::default());
            store.save_note(&Note { room: room.into(), name: "x".into(), since: crate::app::recover::unix_now(), job: Job::Fade(Fade { before: 20, low: 0, high: 20, started: false, restore: true }) }).unwrap();
            let e = move_with(&sp, &rooms(), &|_| None, &quiet, "Kitchen", &store, fast(17), false, &NEVER).unwrap_err().to_string();
            assert!(e.contains("cut short") && e.contains("sonostune recover --room"), "{room}: {e}");
            assert!(sp.changes().is_empty() && sp.writes().is_empty(), "{room}");
            assert_eq!((sp.volume_of("RINCON_K"), sp.volume_of(ME)), (10, 30));
            // the locks were let go
            assert!(store.lock_auto(ME).unwrap().got().is_some() && store.lock_auto("RINCON_K").unwrap().got().is_some());
        }
        for room in [ME, "RINCON_K"] {
            let (sp, store) = (house(Source::Queue), MemStore::default());
            store.hold_by_clock(room);
            let e = move_with(&sp, &rooms(), &|_| None, &quiet, "Kitchen", &store, fast(17), false, &NEVER).unwrap_err().to_string();
            assert!(e.contains("A profile from a clock rule is on"), "{room}: {e}");
            assert!(sp.changes().is_empty() && sp.writes().is_empty(), "{room}");
        }
        // a clock file that can't be read stops it too
        let (sp, store) = (house(Source::Queue), MemStore::default());
        store.fail_clock.store(true, std::sync::atomic::Ordering::SeqCst);
        let e = move_with(&sp, &rooms(), &|_| None, &quiet, "Kitchen", &store, fast(17), false, &NEVER).unwrap_err().to_string();
        assert!(e.contains("Couldn't check whether a clock rule"), "{e}");
        assert!(sp.changes().is_empty());
    }

    #[test]
    fn music_of_every_kind_moves_and_this_room_goes_quiet() {
        for source in [Source::Queue, Source::Radio, Source::Spotify, Source::File, Source::Stream] {
            let sp = house(source.clone());
            let said = go(&sp, "kitchen").unwrap();
            assert_eq!(said, "The music moved from Fake Room to Kitchen, at volume 30. Fake Room is quiet and plays on its own now.", "{source:?}");
            assert_eq!(sp.changes(), ["RINCON_K joins RINCON_FAKE01400", "RINCON_FAKE01400 hands over to RINCON_K"], "{source:?}");
            assert_eq!(lead_of(&sp, "RINCON_K"), "RINCON_K");
            assert_eq!(lead_of(&sp, ME), ME, "{source:?}: out of the group");
            assert!(sp.grouped_with().unwrap().is_empty());
            assert_eq!(sp.volume_of("RINCON_K"), 30, "the volume went along");
            assert_eq!(sp.volume_of(ME), 30, "this room's own volume is left alone");
            assert_eq!(sp.state().transport, "STOPPED", "{source:?}");
        }
    }

    #[test]
    fn the_tv_and_a_line_in_can_not_move_and_nothing_changes() {
        for (source, words) in [(Source::Tv, "TV sound can't move"), (Source::LineIn, "line-in"), (Source::Nothing, "nothing to move")] {
            let sp = house(source);
            let e = go(&sp, "Kitchen").unwrap_err().to_string();
            assert!(e.contains(words), "{e}");
            assert!(sp.changes().is_empty(), "no group change was asked");
            assert_eq!(sp.volume_of("RINCON_K"), 10);
        }
    }

    #[test]
    fn a_failed_join_leaves_both_rooms_as_they_were() {
        let sp = house(Source::Queue);
        sp.fail_join(true);
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.contains("Couldn't move the music to Kitchen") && e.ends_with("Both rooms are as they were."), "{e}");
        assert_eq!(sp.volume_of("RINCON_K"), 10, "Kitchen's own volume is back");
        assert_eq!(lead_of(&sp, "RINCON_K"), "RINCON_K");
        assert_eq!(lead_of(&sp, ME), ME);
        assert!(sp.grouped_with().unwrap().is_empty());
    }

    #[test]
    fn a_refused_hand_over_takes_the_other_room_out_again() {
        let sp = house(Source::Queue);
        sp.fail_hand_over(true);
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.ends_with("Both rooms are as they were."), "{e}");
        assert_eq!(sp.changes(), ["RINCON_K joins RINCON_FAKE01400", "RINCON_K leaves"]);
        assert_eq!(sp.volume_of("RINCON_K"), 10);
        assert_eq!(lead_of(&sp, "RINCON_K"), "RINCON_K");
        assert!(sp.grouped_with().unwrap().is_empty(), "this room still plays alone");
    }

    #[test]
    fn a_hand_over_that_did_nothing_is_not_believed() {
        let sp = house(Source::Queue);
        sp.ignore_hand_over(true);
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert_eq!(e, "The move didn't go through in time, so sonostune put the rooms back. If the music moved anyway, check Kitchen first.");
        assert_eq!(lead_of(&sp, "RINCON_K"), "RINCON_K", "Kitchen is out of our group again");
        assert_eq!(sp.volume_of("RINCON_K"), 10);
        assert_ne!(sp.state().transport, "STOPPED", "this room was never stopped");
    }

    #[test]
    fn when_putting_back_fails_too_it_says_where_to_look() {
        let sp = house(Source::Queue);
        sp.fail_hand_over(true);
        sp.fail_leave_room(true);
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.contains("couldn't put the rooms back as they were") && e.contains("Check the Sonos app"), "{e}");
        assert!(!e.contains("Both rooms are as they were"), "{e}");
        assert!(!e.contains(&msg!("playmode-move-check")), "no modes were saved, so none are mentioned: {e}");
    }

    #[test]
    fn when_the_rooms_do_not_come_back_the_play_modes_are_not_written_and_the_person_is_told_to_check_them() {
        let sp = queue_with_modes();
        sp.fail_hand_over(true);
        sp.fail_leave_room(true);
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.contains("couldn't put the rooms back as they were") && e.contains(&msg!("playmode-move-check")), "{e}");
        assert!(sp.mode_log().is_empty(), "{:?}", sp.mode_log());
    }

    #[test]
    fn a_layout_that_can_not_be_read_leaves_the_play_modes_alone_and_says_to_check_them() {
        let sp = queue_with_modes();
        sp.lose_layout_after_hand_over(true);
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.contains("didn't say whether it worked") && e.contains(&msg!("playmode-move-check")), "{e}");
        assert!(sp.mode_log().is_empty(), "nobody knows who leads, so nothing is written: {:?}", sp.mode_log());
        // no modes saved (a radio station): nothing about them
        let sp = house(Source::Queue);
        sp.lose_layout_after_hand_over(true);
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(!e.contains(&msg!("playmode-move-check")), "{e}");
    }

    #[test]
    fn a_move_that_timed_out_and_cannot_be_put_back_tells_the_person_to_check_the_play_modes() {
        let sp = queue_with_modes();
        sp.ignore_hand_over(true);
        sp.fail_leave_room(true);
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.contains("couldn't put the rooms back as they were") && e.contains(&msg!("playmode-move-check")), "{e}");
        assert!(sp.mode_log().is_empty(), "{:?}", sp.mode_log());
    }

    #[test]
    fn the_play_modes_wait_until_the_rooms_are_back() {
        // the lead stays with the other room: the speaker here no longer holds the queue, so nothing may be written to it
        let sp = queue_with_modes();
        let (me, to) = (sp.player(), kitchen());
        let was = sp.modes_now();
        sp.have_modes("NORMAL", false);
        sp.fail_hand_over(true);
        let mut undo = undo_for(&sp, me, &to, None, true, true);
        undo.modes = Some(was);
        assert!(!undo.put_back());
        assert!(sp.mode_log().is_empty(), "{:?}", sp.mode_log());
        assert!(!undo.modes_lost);
        // and once the rooms are back, the same difference is written
        sp.fail_hand_over(false);
        let mut undo = undo_for(&sp, me, &to, None, true, true);
        undo.modes = Some(crate::domain::playmode::Modes { mode: crate::domain::playmode::Mode::from_speaker("SHUFFLE_REPEAT_ONE"), crossfade: true });
        assert!(undo.put_back());
        assert_eq!(sp.mode_log(), ["mode SHUFFLE_REPEAT_ONE", "crossfade true"]);
    }

    #[test]
    fn a_panic_on_the_way_still_puts_the_other_room_back() {
        let sp = house(Source::Queue);
        sp.panic_hand_over(true);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| go(&sp, "Kitchen")));
        assert!(result.is_err(), "the panic went on");
        assert_eq!(lead_of(&sp, "RINCON_K"), "RINCON_K", "Kitchen is out of the group");
        assert_eq!(sp.volume_of("RINCON_K"), 10);
        assert_eq!(lead_of(&sp, ME), ME);
    }

    #[test]
    fn the_rooms_to_move_to_leave_this_room_out_and_a_twin_shows_its_address() {
        let sp = house(Source::Queue);
        let e = go(&sp, "").unwrap_err().to_string();
        assert!(e.ends_with("Rooms: Kitchen, Office") && !e.contains("same name"), "{e}");
        let mut all = rooms();
        all.push(p("Fake Room", "RINCON_F2"));
        for target in ["", "fake room", "Garage"] {
            let e = move_with(&sp, &all, &|_| None, &quiet, target, &MemStore::default(), fast(3), false, &NEVER).unwrap_err().to_string();
            assert!(e.contains("Fake Room (192.0.2.9)") && e.contains("same name") && e.contains("address"), "{target:?}: {e}");
        }
    }

    #[test]
    fn a_room_with_the_same_name_as_this_one_is_another_room_and_an_id_picks_it() {
        let sp = house(Source::Queue);
        let mut all = rooms();
        all.push(p("Fake Room", "RINCON_F2"));
        let go = |to: &str| move_with(&sp, &all, &|_| None, &quiet, to, &MemStore::default(), fast(17), false, &NEVER);
        // the name alone is this room's own: it is never guessed to be the other one
        assert!(go("Fake Room").is_err());
        assert!(sp.changes().is_empty(), "nothing was asked of any speaker");
        // the id says which
        let said = go("RINCON_F2");
        assert!(said.is_ok(), "{said:?}");
        assert!(sp.changes().iter().any(|c| c.contains("RINCON_F2")), "{:?}", sp.changes());
    }

    #[test]
    fn a_name_typed_or_found_with_a_control_character_reaches_the_screen_without_it() {
        let sp = house(Source::Queue);
        let (a, b) = (p("Den\u{1b}[2J", "RINCON_D1"), p("Den\u{1b}[2J", "RINCON_D2"));
        let all = vec![p("Fake Room", ME), a, b];
        let said = |all: &[Player], to: &str| move_with(&sp, all, &|_| None, &quiet, to, &MemStore::default(), fast(17), false, &NEVER).unwrap_err().to_string();
        let e = said(&all, "Den\u{1b}[2J");
        assert!(e.contains("Den") && !e.chars().any(|c| c.is_control() && c != '\n'), "two rooms of one name: {e:?}");
        let e = said(&all, "Zzz\u{7}\u{1b}[2J");
        assert!(e.contains("Zzz") && !e.chars().any(|c| c.is_control() && c != '\n'), "no such room: {e:?}");
        let e = said(&all[..1], "Zzz\u{7}\u{1b}[2J");
        assert!(e.contains("Zzz") && !e.chars().any(|c| c.is_control() && c != '\n'), "no other room: {e:?}");
    }

    #[test]
    fn a_room_name_with_quotes_is_quoted_for_the_shell_in_the_hint() {
        let sp = house(Source::Queue);
        let den = p("Kids \"Den\" $HOME", "RINCON_K");
        sp.join_room(&den, "RINCON_O").unwrap();
        let all = vec![p("Fake Room", ME), den.clone(), p("Office", "RINCON_O")];
        let e = move_with(&sp, &all, &|_| None, &quiet, "Kids \"Den\" $HOME", &MemStore::default(), fast(17), false, &NEVER).unwrap_err().to_string();
        let word = crate::app::regroup::shell_word(&den.room);
        assert!(e.contains(&format!("sonostune --room {word} ungroup")), "{e}");
        if !cfg!(windows) {
            assert!(e.contains("sonostune --room 'Kids \"Den\" $HOME' ungroup"), "{e}");
        }
    }

    #[test]
    fn a_room_in_another_group_is_left_alone() {
        let sp = house(Source::Queue);
        sp.join_room(&kitchen(), "RINCON_O").unwrap();
        let before = sp.changes();
        // Kitchen follows Office
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.contains("Kitchen plays together with other rooms") && e.contains(&format!("sonostune --room {} ungroup", crate::app::regroup::shell_word("Kitchen"))), "{e}");
        // Office leads Kitchen
        let e = go(&sp, "Office").unwrap_err().to_string();
        assert!(e.contains("Office plays together with other rooms"), "{e}");
        assert_eq!(sp.changes(), before, "nothing was asked of any speaker");
        assert_eq!(sp.volume_of("RINCON_K"), 10);
        assert_eq!(sp.volume_of("RINCON_O"), 5);
    }

    #[test]
    fn a_room_that_plays_already_is_not_taken_over() {
        let sp = house(Source::Queue);
        let busy = |player: Player| -> Box<dyn Speaker> {
            let other = FakeSpeaker::with_player(player);
            other.set_now(NowPlaying { source: Source::Radio, state: Play::Playing, ..NowPlaying::default() });
            Box::new(other)
        };
        let e = move_music(&sp, &rooms(), &|_| None, &busy, "Kitchen", &MemStore::default(), false, &NEVER).unwrap_err().to_string();
        assert!(e.contains("Kitchen is playing something already") && e.contains("Nothing was changed") && e.contains("pause it there first"), "{e}");
        assert!(sp.changes().is_empty());
    }

    #[test]
    fn a_target_that_is_paused_is_enough_for_a_move_and_one_that_plays_is_not() {
        for (state, moves) in [(Play::Paused, true), (Play::Stopped, true), (Play::Playing, false)] {
            let sp = house(Source::Queue);
            let target = move |player: Player| -> Box<dyn Speaker> {
                let other = FakeSpeaker::with_player(player);
                other.set_now(NowPlaying { source: Source::Radio, state, ..NowPlaying::default() });
                Box::new(other)
            };
            let said = move_with(&sp, &rooms(), &|_| None, &target, "Kitchen", &MemStore::default(), fast(17), false, &NEVER);
            assert_eq!(said.is_ok(), moves, "{state:?}: {:?}", said.err().map(|e| e.to_string()));
        }
    }

    #[test]
    fn a_room_that_is_in_this_group_already_just_takes_the_lead() {
        let sp = house(Source::Queue);
        sp.join_room(&kitchen(), ME).unwrap();
        let said = go(&sp, "Kitchen").unwrap();
        assert!(said.starts_with("The music moved from Fake Room to Kitchen"), "{said}");
        assert_eq!(lead_of(&sp, "RINCON_K"), "RINCON_K");
        assert_eq!(lead_of(&sp, ME), ME);
        assert_eq!(sp.changes().last().unwrap(), "RINCON_FAKE01400 hands over to RINCON_K");
        assert_eq!(sp.changes().len(), 2, "it didn't join again: {:?}", sp.changes());
    }

    #[test]
    fn rooms_that_followed_this_room_follow_the_new_one() {
        let sp = house(Source::Queue);
        sp.join_room(&p("Office", "RINCON_O"), ME).unwrap();
        let said = go(&sp, "Kitchen").unwrap();
        assert!(said.ends_with("Office still plays together with Kitchen."), "{said}");
        assert_eq!(lead_of(&sp, "RINCON_O"), "RINCON_K");
        assert_eq!(lead_of(&sp, ME), ME);
    }

    #[test]
    fn a_refused_hand_over_keeps_a_room_that_was_in_the_group() {
        let sp = house(Source::Queue);
        sp.join_room(&kitchen(), ME).unwrap();
        sp.fail_hand_over(true);
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.ends_with("Both rooms are as they were."), "{e}");
        assert_eq!(lead_of(&sp, "RINCON_K"), ME, "it was in the group before and still is");
        assert_eq!(sp.volume_of("RINCON_K"), 10);
    }

    #[test]
    fn a_room_that_plays_with_another_sends_you_to_the_leader() {
        let sp = house(Source::Queue);
        sp.join("RINCON_O").unwrap();
        let before = sp.changes();
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.contains("Fake Room plays together with Office") && e.contains(&format!("sonostune --room {} move {}", crate::app::regroup::shell_word("Office"), crate::app::regroup::shell_word("Kitchen"))), "{e}");
        assert_eq!(sp.changes(), before);
    }

    #[test]
    fn rooms_that_do_not_work_are_refused_before_anything_changes() {
        let sp = house(Source::Queue);
        assert!(go(&sp, "  ").unwrap_err().to_string().contains("Say which room the music should move to. Rooms: "));
        assert!(go(&sp, "fake room").unwrap_err().to_string().contains("already"));
        assert!(go(&sp, "Garage").unwrap_err().to_string().contains("no room called 'Garage'"));
        let alone = move_music(&sp, &[p("Fake Room", ME)], &|_| None, &quiet, "Garage", &MemStore::default(), false, &NEVER).unwrap_err().to_string();
        assert!(alone.contains("no other room to move the music to"), "{alone}");
        let mut twice = rooms();
        twice.push(p("kitchen", "RINCON_K2"));
        let e = move_music(&sp, &twice, &|_| None, &quiet, "KITCHEN", &MemStore::default(), false, &NEVER).unwrap_err();
        assert_eq!(crate::app::coded::code_of(&*e), crate::app::coded::Code::DuplicateRoom);
        assert!(sp.changes().is_empty());
    }

    #[test]
    fn a_speaker_that_can_not_be_read_stops_the_move_before_it_starts() {
        let sp = house(Source::Queue);
        sp.fail_group_check(true);
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.contains("nothing was moved") && e.contains("try again"), "{e}");
        assert!(sp.changes().is_empty());
    }

    #[test]
    fn a_volume_that_will_not_set_after_the_move_says_so_and_the_music_stays() {
        let sp = house(Source::Queue);
        sp.fail_volume_of("RINCON_K");
        let said = go(&sp, "Kitchen").unwrap();
        assert!(said.contains("The music moved from Fake Room to Kitchen") && said.contains("volume didn't change") && said.contains("plays at volume 10"), "{said}");
        assert!(said.contains(&format!("sonostune --room {} volume 30", crate::app::regroup::shell_word("Kitchen"))), "{said}");
        assert_eq!(lead_of(&sp, "RINCON_K"), "RINCON_K");
    }

    #[test]
    fn the_volume_is_set_only_after_the_hand_over_is_confirmed() {
        // the hand-over is refused: the volume was never touched, so it can't be wrong
        let sp = house(Source::Queue);
        sp.fail_hand_over(true);
        let _ = go(&sp, "Kitchen");
        assert_eq!(sp.volume_of("RINCON_K"), 10);
        // a layout that never confirms: same
        let sp = house(Source::Queue);
        sp.ignore_hand_over(true);
        let _ = go(&sp, "Kitchen");
        assert_eq!(sp.volume_of("RINCON_K"), 10);
        // a room that was in the group keeps its own volume
        let sp = house(Source::Queue);
        sp.join_room(&kitchen(), ME).unwrap();
        let said = go(&sp, "Kitchen").unwrap();
        assert!(said.contains("at volume 10"), "{said}");
        assert_eq!(sp.volume_of("RINCON_K"), 10);
    }

    #[test]
    fn a_layout_that_is_slow_to_show_the_hand_over_is_waited_for() {
        let sp = house(Source::Queue);
        // two reads of the layout per look: the third look is the first that shows it
        sp.lag_layout(4);
        let said = go(&sp, "Kitchen").unwrap();
        assert!(said.starts_with("The music moved"), "{said}");
        assert_eq!(sp.volume_of("RINCON_K"), 30);
        assert!(!sp.changes().iter().any(|c| c.ends_with("leaves")), "nothing was put back: {:?}", sp.changes());
        // one that never shows it in time is a hand-over that didn't happen
        let sp = house(Source::Queue);
        sp.lag_layout(1000);
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.starts_with("The move didn't go through in time") && e.ends_with("check Kitchen first."), "{e}");
        assert_eq!(sp.volume_of("RINCON_K"), 10);
    }

    #[test]
    fn a_layout_that_can_not_be_read_is_not_put_back_blindly() {
        let sp = house(Source::Queue);
        sp.lose_layout_after_hand_over(true);
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.contains("didn't say whether it worked") && e.contains("look at Kitchen first, ") && e.contains("then at Fake Room"), "{e}");
        assert!(!e.contains("as they were"), "{e}");
        assert_eq!(sp.changes(), ["RINCON_K joins RINCON_FAKE01400", "RINCON_FAKE01400 hands over to RINCON_K"], "nothing was undone");
        assert_eq!(sp.volume_of("RINCON_K"), 10, "its volume was never touched");
    }

    #[test]
    fn a_room_set_to_the_tv_or_a_line_in_is_not_joined_even_when_it_is_stopped() {
        for source in [Source::Tv, Source::LineIn] {
            let sp = house(Source::Queue);
            let e = move_with(&sp, &rooms(), &|_| None, &on(source), "Kitchen", &MemStore::default(), Settle::default(), false, &NEVER).unwrap_err().to_string();
            assert!(e.contains("Kitchen is set to the TV or a line-in") && e.contains("Nothing was changed"), "{e}");
            assert!(sp.changes().is_empty());
        }
    }

    #[test]
    fn a_failed_put_back_says_which_room_to_look_at_first() {
        let sp = house(Source::Queue);
        sp.fail_hand_over(true);
        sp.fail_leave_room(true);
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.contains("look at Kitchen first") && e.contains("then at Fake Room"), "{e}");
    }

    #[test]
    fn a_louder_room_is_lowered_before_it_joins_and_never_goes_above_this_room() {
        let setup = || {
            let sp = house(Source::Queue);
            sp.edit(|s| s.volume = 20);
            sp.set_room_volume(&kitchen(), 80).unwrap();
            sp
        };
        // it works: Kitchen is never above 20, not even when it joins
        let sp = setup();
        let before = sp.volume_history("RINCON_K").len();
        go(&sp, "Kitchen").unwrap();
        assert_eq!(sp.volume_at_join("RINCON_K"), [20]);
        let seen = sp.volume_history("RINCON_K")[before..].to_vec();
        assert_eq!(seen, [20, 20], "lowered first, set to this room's volume after");
        // it fails after the join: Kitchen was lowered, and goes back to 80 once it is out again
        let sp = setup();
        sp.fail_hand_over(true);
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.ends_with("Both rooms are as they were."), "{e}");
        assert_eq!(sp.volume_at_join("RINCON_K"), [20]);
        assert_eq!(sp.changes(), ["RINCON_K joins RINCON_FAKE01400", "RINCON_K leaves"]);
        assert_eq!(sp.volume_of("RINCON_K"), 80);
        // a quieter room is not raised before it joins
        let sp = house(Source::Queue);
        go(&sp, "Kitchen").unwrap();
        assert_eq!(sp.volume_at_join("RINCON_K"), [10]);
    }

    #[test]
    fn a_room_that_can_not_be_lowered_does_not_join() {
        let sp = house(Source::Queue);
        sp.edit(|s| s.volume = 5);
        sp.fail_volume_of("RINCON_K");
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.ends_with("Both rooms are as they were."), "{e}");
        assert!(sp.changes().is_empty(), "{:?}", sp.changes());
    }

    #[test]
    fn this_room_is_called_quiet_only_when_it_is() {
        let sp = house(Source::Queue);
        let said = go(&sp, "Kitchen").unwrap();
        assert!(said.ends_with("Fake Room is quiet and plays on its own now."), "{said}");
        let sp = house(Source::Queue);
        sp.ignore_stop(true);
        let said = go(&sp, "Kitchen").unwrap();
        assert!(said.contains("The music moved") && said.ends_with("Fake Room should be quiet and plays on its own now. If it still plays, press pause there."), "{said}");
    }

    #[test]
    fn a_lowering_that_errors_after_it_applied_is_still_put_back() {
        let sp = house(Source::Queue);
        sp.edit(|s| s.volume = 20);
        sp.set_room_volume(&kitchen(), 80).unwrap();
        sp.break_volume_once("RINCON_K", false);
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.ends_with("Both rooms are as they were."), "{e}");
        assert_eq!(sp.volume_of("RINCON_K"), 80, "the lowering had applied, and was undone");
        assert!(sp.changes().is_empty(), "it never joined: {:?}", sp.changes());
    }

    #[test]
    fn a_lowering_that_panics_after_it_applied_is_still_put_back() {
        let sp = house(Source::Queue);
        sp.edit(|s| s.volume = 20);
        sp.set_room_volume(&kitchen(), 80).unwrap();
        sp.break_volume_once("RINCON_K", true);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| go(&sp, "Kitchen")));
        assert!(result.is_err());
        assert_eq!(sp.volume_of("RINCON_K"), 80);
    }

    #[test]
    fn a_room_that_could_not_be_taken_out_stays_turned_down_and_we_say_so() {
        let sp = house(Source::Queue);
        sp.edit(|s| s.volume = 20);
        sp.set_room_volume(&kitchen(), 80).unwrap();
        sp.fail_hand_over(true);
        sp.fail_leave_room(true);
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.contains("Kitchen was turned down so it can't be louder than Fake Room") && e.contains("look at Kitchen first"), "{e}");
        assert_eq!(sp.volume_of("RINCON_K"), 20, "still in the group, so it stays low");
    }

    #[test]
    fn a_refusal_that_changed_nothing_needs_no_put_back_and_an_unreadable_one_is_put_back() {
        // the volume didn't move: nothing to restore, so nothing can fail
        let sp = house(Source::Queue);
        sp.edit(|s| s.volume = 20);
        sp.set_room_volume(&kitchen(), 80).unwrap();
        sp.fail_volume_of("RINCON_K");
        let writes = sp.volume_history("RINCON_K").len();
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.ends_with("Both rooms are as they were.") && !e.contains("turned down"), "{e}");
        assert_eq!(sp.volume_history("RINCON_K").len(), writes, "no volume was written");
        // it applied and then the read-back fails: we can't tell, so the old volume goes back
        let sp = house(Source::Queue);
        sp.edit(|s| s.volume = 20);
        sp.set_room_volume(&kitchen(), 80).unwrap();
        sp.break_volume_once("RINCON_K", false);
        sp.fail_reads_after_break();
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.ends_with("Both rooms are as they were."), "{e}");
        assert_eq!(sp.volume_of("RINCON_K"), 80);
    }

    #[test]
    fn when_the_hand_back_fails_after_the_hand_over_the_old_volume_is_not_restored() {
        let sp = house(Source::Queue);
        let (me, k) = (sp.player().clone(), kitchen());
        sp.edit(|s| s.volume = 20);
        sp.set_room_volume(&k, 20).unwrap();
        sp.join_room(&k, ME).unwrap();
        sp.hand_over(&me, "RINCON_K").unwrap();
        sp.fail_hand_over(true);
        let mut undo = undo_for(&sp, &me, &k, Some(80), true, true);
        assert!(!undo.put_back());
        assert_eq!(sp.volume_of("RINCON_K"), 20, "Kitchen leads and plays: it keeps this room's volume");
        assert_eq!(undo.restore_volume, Some(80));
    }

    #[test]
    fn the_turned_down_sentence_is_said_only_when_we_turned_it_down() {
        // lowered, and it can't leave: said
        let sp = house(Source::Queue);
        sp.edit(|s| s.volume = 20);
        sp.set_room_volume(&kitchen(), 80).unwrap();
        sp.fail_hand_over(true);
        sp.fail_leave_room(true);
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.ends_with("Kitchen was turned down so it can't be louder than Fake Room."), "{e}");
        // not lowered (it was quieter), and it can't leave: not said
        let sp = house(Source::Queue);
        sp.fail_hand_over(true);
        sp.fail_leave_room(true);
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.contains("couldn't put the rooms back") && !e.contains("turned down"), "{e}");
        // unknown outcome, lowered: said
        let sp = house(Source::Queue);
        sp.edit(|s| s.volume = 20);
        sp.set_room_volume(&kitchen(), 80).unwrap();
        sp.lose_layout_after_hand_over(true);
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.contains("didn't say whether it worked") && e.ends_with("Kitchen was turned down so it can't be louder than Fake Room."), "{e}");
        // unknown outcome, not lowered: not said
        let sp = house(Source::Queue);
        sp.lose_layout_after_hand_over(true);
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(!e.contains("turned down"), "{e}");
    }

    #[test]
    fn one_stale_alone_reading_is_not_enough_to_restore_the_old_volume() {
        let (me, k) = (house(Source::Queue).player().clone(), kitchen());
        // alone, then not alone (the second room is asked and answers ME, so the first call short-circuits), then alone: never two in a row
        let sp = house(Source::Queue);
        sp.set_room_volume(&k, 20).unwrap();
        sp.script_coordinators(&["RINCON_K", ME, ME]);
        let mut undo = undo_for(&sp, &me, &k, Some(80), false, false);
        assert!(!undo.put_back());
        assert_eq!(sp.volume_of("RINCON_K"), 20, "not restored on one reading");
        assert_eq!(undo.restore_volume, Some(80));
        // two in a row: restored
        let sp = house(Source::Queue);
        sp.set_room_volume(&k, 20).unwrap();
        let mut undo = undo_for(&sp, &me, &k, Some(80), false, false);
        assert!(undo.put_back());
        assert_eq!(sp.volume_of("RINCON_K"), 80);
    }

    /// The put-back after the lead was handed over: the lead goes back, and so does a room that was in the group.
    #[test]
    fn handing_the_lead_back_restores_both_rooms() {
        for was_with_us in [false, true] {
            let sp = house(Source::Queue);
            let (me, k) = (sp.player().clone(), kitchen());
            sp.join_room(&k, ME).unwrap();
            sp.hand_over(&me, "RINCON_K").unwrap();
            let mut undo = Undo { sp: &sp, store: &MemStore::default(), seen: None, me: &me, to: &k, was_with_us, restore_volume: (!was_with_us).then_some(10), wait: fast(3), joined: true, handed: true, armed: true, modes: None, modes_lost: false };
            assert!(undo.put_back());
            assert_eq!(lead_of(&sp, ME), ME);
            assert_eq!(lead_of(&sp, "RINCON_K"), if was_with_us { ME.to_string() } else { "RINCON_K".to_string() });
            assert_eq!(sp.volume_of("RINCON_K"), 10);
        }
    }

    #[test]
    fn a_room_turned_down_for_a_move_is_put_back_under_a_ceiling_set_since() {
        // Kitchen was at 10 and is turned down for the move; a ceiling of 6 is set while the move runs
        let back = |store: &MemStore, seen: Option<i64>| {
            let sp = house(Source::Queue);
            let (me, k) = (sp.player().clone(), kitchen());
            sp.join_room(&k, ME).unwrap();
            sp.hand_over(&me, "RINCON_K").unwrap();
            let mut undo = Undo { sp: &sp, store, seen, me: &me, to: &k, was_with_us: false, restore_volume: Some(10), wait: fast(3), joined: true, handed: true, armed: true, modes: None, modes_lost: false };
            assert!(undo.put_back());
            sp.volume_of("RINCON_K")
        };
        let store = MemStore::default();
        store.save_ceilings(&[Ceiling { uuid: "RINCON_K".into(), room: "Kitchen".into(), level: 6 }]).unwrap();
        assert_eq!(back(&store, None), 6);
        // a ceiling above the old volume changes nothing
        store.save_ceilings(&[Ceiling { uuid: "RINCON_K".into(), room: "Kitchen".into(), level: 40 }]).unwrap();
        assert_eq!(back(&store, None), 10);
        // the file can't be read: it is put back anyway, under the ceiling seen at the start
        store.fail_ceiling_loads.store(true, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(back(&store, Some(8)), 8);
        assert_eq!(back(&store, None), 10);
    }

    #[test]
    fn a_session_from_another_app_is_not_moved_without_a_yes() {
        use crate::app::coded::{code_of, Code};
        let sp = house(Source::Queue);
        sp.plays_session("x-sonos-vli:RINCON_FAKE01400:2,spotify:6f3a9c");
        let e = go(&sp, "Kitchen").unwrap_err();
        assert_eq!(code_of(&*e), Code::CantPutBack);
        assert!(e.to_string().contains("--anyway"), "{e}");
        assert!(sp.changes().is_empty() && sp.writes().is_empty(), "nothing changed: {:?}", sp.changes());
        assert_eq!(lead_of(&sp, "RINCON_K"), "RINCON_K", "Kitchen did not join");
        assert_eq!(sp.volume_of("RINCON_K"), 10);
    }

    #[test]
    fn going_on_anyway_moves_it() {
        let sp = house(Source::Queue);
        sp.plays_session("x-sonos-vli:RINCON_FAKE01400:2,spotify:6f3a9c");
        let said = move_with(&sp, &rooms(), &|_| None, &quiet, "Kitchen", &MemStore::default(), fast(17), true, &NEVER).unwrap();
        assert!(said.contains("Kitchen"), "{said}");
        assert_eq!(lead_of(&sp, "RINCON_K"), "RINCON_K");
        assert_eq!(lead_of(&sp, ME), ME);
    }

    // --- Ctrl-C (and a closing window) in the middle of a move ---

    use std::sync::atomic::AtomicUsize;
    use std::sync::Arc;

    /// A flag that goes up right after the `nth` `step` ("volume", "join", "leave", "hand_over", "stop") took effect on `sp`:
    /// the next look at it is the first one that sees it.
    fn stop_after(sp: &FakeSpeaker, step: &'static str, nth: usize) -> Arc<AtomicBool> {
        let flag = Arc::new(AtomicBool::new(false));
        let (up, seen) = (flag.clone(), AtomicUsize::new(0));
        sp.after_step(move |what| {
            if what == step && seen.fetch_add(1, Ordering::SeqCst) + 1 == nth {
                up.store(true, Ordering::SeqCst);
            }
        });
        flag
    }

    /// A queue that plays here with shuffle and crossfade on (and dropped by every hand-over), Kitchen at 50 so it is turned down to 30
    /// when it joins, and a Kitchen that can show its play modes.
    fn stoppable(was_with_us: bool) -> (FakeSpeaker, Arc<FakeSpeaker>) {
        let sp = queue_with_modes();
        sp.set_room_volume(&kitchen(), 50).unwrap();
        if was_with_us {
            sp.join_room(&kitchen(), ME).unwrap();
        }
        let other = Arc::new(FakeSpeaker::with_player(kitchen()));
        other.set_now(NowPlaying { state: Play::Stopped, ..NowPlaying::default() });
        (sp, other)
    }

    fn run_with_stop(sp: &FakeSpeaker, other: &Arc<FakeSpeaker>, store: &MemStore, flag: &AtomicBool) -> R<String> {
        let handle = other.clone();
        let open = move |_: Player| -> Box<dyn Speaker> { Box::new(handle.clone()) };
        move_with(sp, &rooms(), &|_| None, &open, "Kitchen", store, fast(17), false, flag)
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Ends {
        /// Nothing changed, and it says so.
        Nothing,
        /// Something changed, and it was all put back.
        Back,
        /// The hand-over was sent: the move was finished.
        Moved,
    }

    /// Every place a stop can land: the flag goes up right after the step (or before the first one, `None`), and the next look at it sees it.
    #[test]
    fn a_stop_at_every_step_ends_in_one_of_two_known_states_and_says_which() {
        type Row = (&'static str, bool, Option<(&'static str, usize)>, Ends);
        let rows: [Row; 9] = [
            ("before anything", false, None, Ends::Nothing),
            ("after Kitchen was turned down", false, Some(("volume", 1)), Ends::Back),
            ("after Kitchen joined", false, Some(("join", 1)), Ends::Back),
            ("after the hand-over", false, Some(("hand_over", 1)), Ends::Moved),
            ("after Kitchen got the volume", false, Some(("volume", 2)), Ends::Moved),
            ("after this room was stopped", false, Some(("stop", 1)), Ends::Moved),
            ("a room in the group already, before anything", true, None, Ends::Nothing),
            ("a room in the group already, after the hand-over", true, Some(("hand_over", 1)), Ends::Moved),
            ("a room in the group already, after this room was stopped", true, Some(("stop", 1)), Ends::Moved),
        ];
        for (name, was_with_us, at, ends) in rows {
            let (sp, other) = stoppable(was_with_us);
            let before = sp.modes_now();
            let kitchen_was = sp.volume_of("RINCON_K");
            let set_up = sp.changes().len();
            let flag = match at {
                Some((step, nth)) => stop_after(&sp, step, nth),
                None => Arc::new(AtomicBool::new(true)),
            };
            let store = MemStore::default();
            let res = run_with_stop(&sp, &other, &store, &flag);
            let changes = sp.changes().join(", ");
            assert!(flag.load(Ordering::SeqCst), "{name}: the stop was raised");
            // both rooms are free again, whichever way it ended
            assert!(store.lock_auto(ME).unwrap().got().is_some() && store.lock_auto("RINCON_K").unwrap().got().is_some(), "{name}: the locks are let go");
            match ends {
                Ends::Nothing => {
                    let e = res.unwrap_err().to_string();
                    assert_eq!(e, msg!("move-stopped-nothing", room = "Fake Room"), "{name}");
                    assert_eq!(sp.changes().len(), set_up, "{name}: not one call changed anything: {changes}");
                    assert_eq!(sp.volume_of("RINCON_K"), kitchen_was, "{name}");
                    assert!(sp.mode_log().is_empty() && other.mode_log().is_empty(), "{name}: no play mode was written");
                }
                Ends::Back => {
                    let e = res.unwrap_err().to_string();
                    assert_eq!(e, msg!("move-stopped-back", room = "Fake Room", other = "Kitchen"), "{name}");
                    assert!(!changes.contains("hands over"), "{name}: the hand-over was never sent: {changes}");
                    // stopped before the join: Kitchen never joined, so the put-back had nothing to leave
                    assert!(at != Some(("volume", 1)) || !changes.contains("joins"), "{name}: {changes}");
                    assert_eq!(lead_of(&sp, ME), ME, "{name}");
                    assert_eq!(lead_of(&sp, "RINCON_K"), "RINCON_K", "{name}: Kitchen is on its own again");
                    assert_eq!(sp.volume_of("RINCON_K"), kitchen_was, "{name}: Kitchen is as loud as it was");
                    assert_eq!(sp.modes_now(), before, "{name}");
                    assert!(sp.mode_log().is_empty() && other.mode_log().is_empty(), "{name}: no play mode was written");
                }
                Ends::Moved => {
                    let said = res.unwrap();
                    assert!(said.starts_with("The music moved from Fake Room to Kitchen, at volume"), "{name}: {said}");
                    assert!(said.contains(&msg!("move-stop-too-late")), "{name}: says the stop came too late: {said}");
                    assert!(changes.contains("hands over to RINCON_K"), "{name}: {changes}");
                    assert!(said.contains(&msg!("move-quiet", room = "Fake Room")), "{name}: {said}");
                    // Kitchen's queue has the play modes, as after a move that was not stopped
                    assert_eq!(other.modes_now(), before, "{name}");
                    if !was_with_us {
                        assert_eq!(sp.volume_of("RINCON_K"), 30, "{name}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_stop_that_cannot_put_everything_back_says_so_and_names_the_stop() {
        let (sp, other) = stoppable(false);
        sp.fail_leave_room(true);
        let flag = stop_after(&sp, "join", 1);
        let e = run_with_stop(&sp, &other, &MemStore::default(), &flag).unwrap_err().to_string();
        let stuck = msg!("move-failed-stuck", room = "Fake Room", other = "Kitchen", why = msg!("move-stop-why"));
        assert!(e.starts_with(&stuck), "{e}");
        assert!(e.contains(&msg!("move-turned-down", room = "Fake Room", other = "Kitchen")), "Kitchen is still turned down: {e}");
        assert_eq!(sp.volume_of("RINCON_K"), 30);
    }

    #[test]
    fn the_put_back_is_not_cut_short_by_the_stop_that_asked_for_it() {
        // the layout is slow to show the change: the put-back waits for it, with the flag up the whole time
        for slow in [0, 3] {
            let (sp, other) = stoppable(false);
            sp.lag_layout(slow);
            let flag = stop_after(&sp, "join", 1);
            let e = run_with_stop(&sp, &other, &MemStore::default(), &flag).unwrap_err().to_string();
            assert_eq!(e, msg!("move-stopped-back", room = "Fake Room", other = "Kitchen"), "lag {slow}");
            assert_eq!(sp.volume_of("RINCON_K"), 50, "lag {slow}: Kitchen's volume came back");
        }
    }

    #[test]
    fn a_stop_during_the_wait_for_the_hand_over_does_not_leave_the_outcome_unknown() {
        // the speakers take a few readings to show the hand-over; the stop is already up while they are read
        let (sp, other) = stoppable(false);
        sp.lag_layout(4);
        let flag = stop_after(&sp, "hand_over", 1);
        let said = run_with_stop(&sp, &other, &MemStore::default(), &flag).unwrap();
        assert!(said.starts_with("The music moved from Fake Room to Kitchen"), "{said}");
        assert!(said.contains(&msg!("move-stop-too-late")), "{said}");
    }

    #[test]
    fn a_stop_that_was_never_pressed_changes_nothing_about_a_move() {
        let (sp, other) = stoppable(false);
        let said = run_with_stop(&sp, &other, &MemStore::default(), &AtomicBool::new(false)).unwrap();
        assert!(!said.contains(&msg!("move-stop-too-late")), "{said}");
    }

    #[test]
    fn a_panic_while_the_play_modes_are_written_to_the_other_room_is_said() {
        let (sp, _) = stoppable(false);
        let calls = Arc::new(AtomicUsize::new(0));
        let seen = calls.clone();
        // the first look at Kitchen (is it quiet?) works; the one that writes the play modes panics
        let open = move |_: Player| -> Box<dyn Speaker> {
            if seen.fetch_add(1, Ordering::SeqCst) == 0 {
                quiet(kitchen())
            } else {
                panic!("a bug while the play modes are written")
            }
        };
        let said = move_with(&sp, &rooms(), &|_| None, &open, "Kitchen", &MemStore::default(), fast(17), false, &NEVER).unwrap();
        assert!(said.starts_with("The music moved from Fake Room to Kitchen"), "{said}");
        assert!(said.contains(&msg!("playmode-not-back", room = "Kitchen")), "{said}");
    }
}
