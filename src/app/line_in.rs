//! Switch a room to a line-in: its own, or the one on another room. Only where the speaker has one.
//!
//! Switching the source is what the person asked for, so it is not put back afterwards. What is put back is
//! the half-done case: if the room switched but could not start, it goes back to what it had before (the
//! source, the place in the queue and whether it played), also when something panics. Nothing is held
//! across a write to the speaker: what is kept is plain values in this function.

use super::connect::{noted, pick_list, several_called};
use super::playback::Open;
use super::ports::QueueSpeaker;
use crate::domain::now::clean_text;
use crate::domain::player::{find_room, is_tv, Found};
use crate::domain::{Media, Player};
use crate::i18n::msg;
use crate::R;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// The line-in of the room with this id, as a source.
fn line_in_uri(uuid: &str) -> String {
    format!("x-rincon-stream:{uuid}")
}

/// Puts the source back, and then its shuffle, repeat and crossfade, when something panics between the switch and the end. A panic
/// is a bug, and the person is better off on what they had than on a line-in nobody asked about.
struct PutBack<'a> {
    sp: &'a dyn QueueSpeaker,
    before: Option<Media>,
    /// Shuffle, repeat and crossfade of the queue that was playing, and the room they belong to: put back after the source.
    modes: Option<crate::domain::playmode::Modes>,
    room: String,
}

impl Drop for PutBack<'_> {
    fn drop(&mut self) {
        if let (Some(before), true) = (self.before.take(), std::thread::panicking()) {
            // the TV input idles in PLAYING and stays silent until the TV talks, but it only gets there with a play
            // (a panic while unwinding would abort the program: the put-back is tried, and its own panic is let go)
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if self.sp.set_media(&before).is_ok() {
                    if is_tv(&before.uri) {
                        let _ = self.sp.play();
                    }
                    let _ = super::playmode::restore(self.sp, self.modes.as_ref(), &self.room);
                }
            }));
        }
    }
}

/// Make the room of `sp` play a line-in. `from` is the room whose line-in it is; none means this room's own.
/// `rooms` is every room on the network (only needed for `from`). A session from another app (the Spotify app, AirPlay)
/// can't be put back: the room is left as it is and the error says so (see `session`), unless `anyway` is on.
pub fn select_line_in(sp: &dyn QueueSpeaker, rooms: &[Player], open: Open, from: Option<&str>) -> R<String> {
    select_line_in_with(sp, rooms, open, from, false)
}

/// [select_line_in], which goes on when `anyway` although what plays can't be put back.
pub fn select_line_in_with(sp: &dyn QueueSpeaker, rooms: &[Player], open: Open, from: Option<&str>, anyway: bool) -> R<String> {
    let me = sp.player();
    let mine = clean_text(&me.room);
    let cant = || msg!("line-in-cant-check", room = mine.as_str());
    match sp.has_line_in() {
        Some(true) => {}
        Some(false) => return Err(msg!("line-in-none", room = mine.as_str()).into()),
        None => return Err(cant().into()),
    }

    // whose line-in: this room's own, or another room's
    let wanted = from.map(str::trim).filter(|w| !w.is_empty());
    let source = match wanted {
        None => me.clone(),
        Some(w) => match find_room(rooms, w) {
            Found::One(p) => p.clone(),
            Found::Several(same) => return Err(several_called(w, &same)),
            Found::Nobody => {
                let (list, twins) = pick_list(rooms, me);
                return Err(noted(msg!("rooms-no-room", wanted = w, rooms = list.as_str()), twins).into());
            }
        },
    };
    let theirs = clean_text(&source.room);
    let own = source.uuid == me.uuid;
    if !own {
        match open(source.clone()).has_line_in() {
            Some(true) => {}
            Some(false) => return Err(msg!("line-in-source-none", room = theirs.as_str()).into()),
            None => return Err(msg!("line-in-cant-check", room = theirs.as_str()).into()),
        }
    }

    // a room that follows another one takes its source from that room: the switch starts there
    let lead = sp.coordinator_of(&me.uuid).map_err(|_| cant())?;
    if lead != me.uuid {
        let lead_room = rooms.iter().find(|p| p.uuid == lead).map(|p| clean_text(&p.room)).unwrap_or_default();
        // a lead whose name we don't have gets no command: it would say --room ""
        if lead_room.is_empty() {
            return Err(msg!("line-in-follows-unnamed", room = mine.as_str()).into());
        }
        let lead_word = super::regroup::shell_word(&lead_room);
        let command = if own { format!("sonostune --room {lead_word} line-in") } else { format!("sonostune --room {lead_word} line-in --from {}", super::regroup::shell_word(theirs.as_str())) };
        return Err(msg!("line-in-follows", room = mine.as_str(), lead = lead_room.as_str(), command = command).into());
    }

    // a session from another app is not put back if the switch fails: said before anything changes
    super::session::check(sp, anyway)?;
    // what the room has now, kept in memory only, to put back if the switch does not finish: the source,
    // whether it plays, and the place in the queue whenever the source is the queue
    let before = sp.media().map_err(|_| cant())?;
    let state = sp.transport().map_err(|_| cant())?;
    let was_playing = ["PLAYING", "TRANSITIONING"].iter().any(|s| state.eq_ignore_ascii_case(s));
    let track = if before.uri == me.queue_uri() { sp.current_track().ok().flatten() } else { None };
    let modes = super::playmode::keep(sp, &before.uri);
    // the speaker's answer to the switch may have been lost on its way: it can have switched all the same
    sp.set_media(&Media { uri: line_in_uri(&source.uuid), meta: String::new() }).map_err(|e| msg!("line-in-refused", room = mine.as_str(), why = e.to_string()))?;
    let mut guard = PutBack { sp, before: Some(before.clone()), modes: modes.clone(), room: mine.clone() };
    let started = sp.play();
    guard.before = None;
    if let Err(e) = started {
        let why = e.to_string();
        let room = mine.as_str();
        // the source first, then the place in the queue, then play again when it played before
        // the queue is back: so are its shuffle, repeat and crossfade, or the person is told they may not be
        let with_modes = |said: String| match super::playmode::restore(sp, modes.as_ref(), room) {
            Some(not_back) => format!("{said} {not_back}"),
            None => said,
        };
        let text = if sp.set_media(&before).is_err() {
            msg!("line-in-not-started-stuck", room = room, why = why)
        } else if track.is_some_and(|n| sp.queue_to_track(n).is_err()) {
            msg!("line-in-not-started-track", room = room, why = why)
        } else if !was_playing && !is_tv(&before.uri) {
            with_modes(msg!("line-in-not-started-back", room = room, why = why))
        } else if sp.play().is_ok() {
            // a TV input is played again even when it read as stopped: it only gets back to the TV by playing, and it is
            // silent until the TV talks (measure puts it back the same way)
            with_modes(msg!("line-in-not-started-playing", room = room, why = why))
        } else {
            with_modes(msg!("line-in-not-started-stopped", room = room, why = why))
        };
        return Err(text.into());
    }
    Ok(if own { msg!("line-in-source") } else { msg!("line-in-source-from", room = theirs.as_str()) })
}

/// How long a room that could not be asked is left alone before it is asked again.
const UNKNOWN_FOR: Duration = Duration::from_secs(60);

/// What is known of each room's line-in, by room id. A yes or a no does not change while we run. A room
/// that could not be asked is not asked again for a while, so a stalled room costs its timeout once.
#[derive(Default)]
pub struct LineIns {
    seen: HashMap<String, (Option<bool>, Instant)>,
}

/// The rooms of `rooms` (other than `me`) that have a line-in, for a choice that only lists those. A room
/// that can't be asked counts as having one: the switch itself says if it hasn't. Only rooms that are new,
/// or were unknown for a minute, are asked.
pub fn rooms_with_line_in(rooms: &[Player], me: &Player, open: Open, known: &mut LineIns, now: Instant) -> Vec<Player> {
    known.seen.retain(|id, _| rooms.iter().any(|p| &p.uuid == id));
    let mut found = Vec::new();
    for p in rooms.iter().filter(|p| p.uuid != me.uuid) {
        let answer = match known.seen.get(&p.uuid) {
            Some((Some(yes), _)) => Some(*yes),
            Some((None, at)) if now.saturating_duration_since(*at) < UNKNOWN_FOR => None,
            _ => {
                let a = open(p.clone()).has_line_in();
                known.seen.insert(p.uuid.clone(), (a, now));
                a
            }
        };
        if answer != Some(false) {
            found.push(p.clone());
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::FakeSpeaker;
    use crate::app::ports::Speaker;
    use crate::domain::Capabilities;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    fn room(name: &str, id: &str) -> Player {
        Player { address: "192.0.2.50".into(), uuid: id.into(), room: name.into() }
    }
    fn no_line_in(sp: &FakeSpeaker) {
        sp.edit(|s| s.caps = Capabilities { line_in: false, ..s.caps });
    }

    #[test]
    fn a_room_with_a_line_in_switches_to_its_own_and_plays() {
        let sp = FakeSpeaker::with_room("Den");
        let said = select_line_in(&sp, &[], &|_| unreachable!(), None).unwrap();
        assert_eq!(said, "source -> line-in");
        assert_eq!(sp.media().unwrap().uri, "x-rincon-stream:RINCON_FAKE01400");
        assert_eq!(sp.actions(), ["play"]);
    }

    #[test]
    fn a_line_in_that_does_not_start_puts_the_queue_back_with_its_shuffle_repeat_and_crossfade() {
        let sp = FakeSpeaker::with_room("Den");
        sp.set_media(&crate::domain::Media { uri: sp.player().queue_uri(), meta: String::new() }).unwrap();
        sp.have_modes("SHUFFLE_REPEAT_ONE", true);
        sp.modes_reset_by_media(true);
        sp.fail_next_plays(1);
        let e = select_line_in(&sp, &[], &|_| unreachable!(), None).unwrap_err().to_string();
        assert!(e.contains("could not start it") && !e.contains(&msg!("playmode-not-back", room = "Den")), "{e}");
        assert_eq!(sp.media().unwrap().uri, sp.player().queue_uri());
        assert_eq!(sp.modes_now().mode.for_speaker(), "SHUFFLE_REPEAT_ONE");
        assert!(sp.modes_now().crossfade);
        // a speaker that will not take them back is told to the person, who is told to check
        let sp = FakeSpeaker::with_room("Den");
        sp.set_media(&crate::domain::Media { uri: sp.player().queue_uri(), meta: String::new() }).unwrap();
        sp.have_modes("SHUFFLE", false);
        sp.modes_reset_by_media(true);
        sp.fail_next_plays(1);
        sp.fail_mode_writes(9);
        let e = select_line_in(&sp, &[], &|_| unreachable!(), None).unwrap_err().to_string();
        assert!(e.contains(&msg!("playmode-not-back", room = "Den")), "{e}");
    }

    #[test]
    fn a_room_without_a_line_in_is_told_so_and_nothing_changes() {
        let sp = FakeSpeaker::with_room("Den");
        no_line_in(&sp);
        let before = sp.media().unwrap();
        let e = select_line_in(&sp, &[], &|_| unreachable!(), None).unwrap_err().to_string();
        assert!(e.contains("Den has no line-in") && e.contains("Sonos app"), "{e}");
        assert_eq!(sp.media().unwrap(), before);
        assert!(sp.actions().is_empty());
    }

    #[test]
    fn another_rooms_line_in_plays_here() {
        let (sp, shed) = (FakeSpeaker::with_room("Den"), Arc::new(FakeSpeaker::with_player(room("Shed", "RINCON_SHED"))));
        let rooms = [sp.player().clone(), shed.player().clone()];
        let said = select_line_in(&sp, &rooms, &|_| Box::new(shed.clone()), Some("shed")).unwrap();
        assert_eq!(said, "source -> the line-in of Shed");
        assert_eq!(sp.media().unwrap().uri, "x-rincon-stream:RINCON_SHED");
        assert_eq!(shed.media().unwrap().uri, shed.player().tv_uri(), "the other room is left alone");
        assert!(shed.actions().is_empty());
    }

    #[test]
    fn naming_this_room_is_its_own_line_in() {
        let sp = FakeSpeaker::with_room("Den");
        let rooms = [sp.player().clone()];
        select_line_in(&sp, &rooms, &|_| unreachable!(), Some("Den")).unwrap();
        assert_eq!(sp.media().unwrap().uri, "x-rincon-stream:RINCON_FAKE01400");
    }

    #[test]
    fn a_room_that_has_no_line_in_can_not_be_the_source() {
        let (sp, shed) = (FakeSpeaker::with_room("Den"), Arc::new(FakeSpeaker::with_player(room("Shed", "RINCON_SHED"))));
        no_line_in(&shed);
        let before = sp.media().unwrap();
        let e = select_line_in(&sp, &[sp.player().clone(), shed.player().clone()], &|_| Box::new(shed.clone()), Some("Shed")).unwrap_err().to_string();
        assert!(e.contains("Shed has no line-in") && e.contains("Nothing was changed"), "{e}");
        assert_eq!(sp.media().unwrap(), before);
    }

    #[test]
    fn an_unknown_room_says_which_rooms_there_are() {
        let sp = FakeSpeaker::with_room("Den");
        let e = select_line_in(&sp, &[sp.player().clone(), room("Shed", "RINCON_SHED")], &|_| unreachable!(), Some("Attic")).unwrap_err().to_string();
        assert!(e.contains("no room called 'Attic'") && e.contains("Shed"), "{e}");
        assert_eq!(sp.media().unwrap().uri, sp.player().tv_uri());
    }

    #[test]
    fn a_source_room_that_can_not_be_asked_changes_nothing() {
        let (sp, shed) = (FakeSpeaker::with_room("Den"), Arc::new(FakeSpeaker::with_player(room("Shed", "RINCON_SHED"))));
        shed.fail_reads(true);
        let e = select_line_in(&sp, &[sp.player().clone(), shed.player().clone()], &|_| Box::new(shed.clone()), Some("Shed")).unwrap_err().to_string();
        assert!(e.contains("Couldn't check Shed"), "{e}");
        assert_eq!(sp.media().unwrap().uri, sp.player().tv_uri());
    }

    #[test]
    fn a_room_that_follows_another_says_where_to_switch() {
        let sp = FakeSpeaker::with_room("Den");
        let lead = room("Shed", "RINCON_SHED");
        sp.set_coordinator(&sp.player().uuid.clone(), &lead.uuid);
        let e = select_line_in(&sp, &[sp.player().clone(), lead], &|_| unreachable!(), None).unwrap_err().to_string();
        assert!(e.contains("Den plays together with Shed") && e.contains(&format!("sonostune --room {} line-in", crate::app::regroup::shell_word("Shed"))), "{e}");
        assert_eq!(sp.media().unwrap().uri, sp.player().tv_uri());
    }

    fn followers() -> (FakeSpeaker, Player) {
        let sp = FakeSpeaker::with_room("Den");
        let lead = room("Shed", "RINCON_SHED");
        sp.set_coordinator(&sp.player().uuid.clone(), &lead.uuid);
        (sp, lead)
    }

    #[test]
    fn a_follower_whose_lead_has_no_name_gets_no_command_with_an_empty_room() {
        let (sp, _) = followers();
        // the lead is not among the rooms we know
        let e = select_line_in(&sp, &[sp.player().clone()], &|_| unreachable!(), None).unwrap_err().to_string();
        assert!(e.contains("plays together with another room") && e.contains("room that leads the group"), "{e}");
        assert!(!e.contains("--room"), "no command for a lead we can't name: {e}");
        assert_eq!(sp.media().unwrap().uri, sp.player().tv_uri());
    }

    #[test]
    fn a_follower_asked_for_another_rooms_line_in_gets_the_command_with_from() {
        let (sp, lead) = followers();
        let attic = Arc::new(FakeSpeaker::with_player(room("Attic", "RINCON_ATTIC")));
        let rooms = [sp.player().clone(), lead, attic.player().clone()];
        let e = select_line_in(&sp, &rooms, &|_| Box::new(attic.clone()), Some("Attic")).unwrap_err().to_string();
        assert!(e.contains(&format!("sonostune --room {} line-in --from {}", crate::app::regroup::shell_word("Shed"), crate::app::regroup::shell_word("Attic"))), "{e}");
    }

    #[test]
    fn a_room_that_would_not_start_goes_back_to_what_it_played_and_plays_again() {
        let sp = FakeSpeaker::with_room("Den");
        let before = sp.media().unwrap();
        sp.fail_next_plays(1);
        let e = select_line_in(&sp, &[], &|_| unreachable!(), None).unwrap_err().to_string();
        assert!(e.contains("could not start it") && e.contains("put back on what it played before, and it plays again"), "{e}");
        assert_eq!(sp.media().unwrap(), before, "back on the source it had");
        assert_eq!(sp.transport().unwrap(), "PLAYING");
    }

    #[test]
    fn a_stopped_room_that_would_not_start_goes_back_and_stays_stopped() {
        let sp = FakeSpeaker::with_room("Den");
        sp.set_media(&Media { uri: sp.player().queue_uri(), meta: String::new() }).unwrap();
        sp.edit(|s| s.transport = "STOPPED".into());
        let before = sp.media().unwrap();
        sp.fail_next_plays(1);
        let e = select_line_in(&sp, &[], &|_| unreachable!(), None).unwrap_err().to_string();
        assert!(e.contains("it is stopped, as it was"), "{e}");
        assert_eq!(sp.media().unwrap(), before);
        assert_eq!(sp.transport().unwrap(), "STOPPED", "no sound was made to put it back");
        assert!(sp.actions().is_empty());
    }

    #[test]
    fn a_tv_input_that_read_as_stopped_is_played_again_when_it_is_put_back() {
        let sp = FakeSpeaker::with_room("Den");
        assert_eq!(sp.media().unwrap().uri, sp.player().tv_uri(), "the room is on the TV");
        sp.edit(|s| s.transport = "STOPPED".into());
        sp.fail_next_plays(1);
        let e = select_line_in(&sp, &[], &|_| unreachable!(), None).unwrap_err().to_string();
        assert!(e.contains("could not start it") && e.contains("it plays again"), "{e}");
        assert_eq!(sp.media().unwrap().uri, sp.player().tv_uri(), "back on the TV input");
        assert_eq!(sp.transport().unwrap(), "PLAYING", "the TV input is played again: it is silent until the TV talks");
    }

    #[test]
    fn a_panic_after_the_switch_puts_a_tv_input_back_and_plays_it_again() {
        let sp = FakeSpeaker::with_room("Den");
        let before = sp.media().unwrap();
        assert_eq!(before.uri, sp.player().tv_uri());
        sp.edit(|s| s.transport = "STOPPED".into());
        // the first play (the line-in's) panics; the put-back's own play works
        sp.panic_on_next_play();
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| select_line_in(&sp, &[], &|_| unreachable!(), None)));
        assert!(r.is_err(), "the panic went on");
        assert_eq!(sp.media().unwrap(), before, "back on the TV input");
        assert_eq!(sp.transport().unwrap(), "PLAYING", "and played again, which a TV input needs");
        // a put-back whose own play panics too is let go, not an abort
        let sp = FakeSpeaker::with_room("Den");
        sp.panic_on_play(true);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| select_line_in(&sp, &[], &|_| unreachable!(), None)));
        assert!(r.is_err());
        assert_eq!(sp.media().unwrap(), before);
    }

    #[test]
    fn a_room_that_played_its_queue_goes_back_to_the_same_track() {
        let sp = FakeSpeaker::with_room("Den");
        sp.fill_queue(5);
        sp.play_from_queue_at(3);
        sp.edit(|s| s.transport = "PLAYING".into());
        sp.fail_next_plays(1);
        let e = select_line_in(&sp, &[], &|_| unreachable!(), None).unwrap_err().to_string();
        assert!(e.contains("plays again"), "{e}");
        assert_eq!(sp.media().unwrap().uri, sp.player().queue_uri());
        assert_eq!(sp.current_track().unwrap(), Some(3), "the place in the queue is kept");
        assert_eq!(sp.actions(), ["play"], "played again once, on that track");
    }

    #[test]
    fn a_room_that_can_not_play_again_after_going_back_says_it_is_stopped() {
        let sp = FakeSpeaker::with_room("Den");
        let before = sp.media().unwrap();
        sp.fail_buttons(true);
        let e = select_line_in(&sp, &[], &|_| unreachable!(), None).unwrap_err().to_string();
        assert!(e.contains("put back on what it played before, but it is stopped") && e.contains("Press play"), "{e}");
        assert_eq!(sp.media().unwrap(), before, "back on the source it had");
    }

    #[test]
    fn a_room_that_can_not_be_put_back_says_so() {
        let sp = FakeSpeaker::with_room("Den");
        sp.fail_next_plays(1);
        sp.fail_set_media_from(2); // the switch goes through, putting it back does not
        let e = select_line_in(&sp, &[], &|_| unreachable!(), None).unwrap_err().to_string();
        assert!(e.contains("could not start it") && e.contains("could not be put back either") && e.contains("Sonos app"), "{e}");
        assert_eq!(sp.media().unwrap().uri, "x-rincon-stream:RINCON_FAKE01400", "left on the line-in, and said so");
    }

    #[test]
    fn a_speaker_that_refuses_the_switch_says_what_to_try_and_keeps_its_source() {
        let sp = FakeSpeaker::with_room("Den");
        let before = sp.media().unwrap();
        sp.fail_set_media_from(1);
        let e = select_line_in(&sp, &[], &|_| unreachable!(), None).unwrap_err().to_string();
        assert!(e.contains("would not switch to the line-in") && e.contains("may have switched anyway") && e.contains("Try again") && e.ends_with("right now."), "{e}");
        assert_eq!(sp.media().unwrap(), before);
        assert!(sp.actions().is_empty());
    }

    #[test]
    fn a_room_that_can_not_be_read_is_not_changed_and_says_what_to_try() {
        let sp = FakeSpeaker::with_room("Den");
        sp.fail_media(true);
        let e = select_line_in(&sp, &[], &|_| unreachable!(), None).unwrap_err().to_string();
        assert!(e.contains("Couldn't check Den") && e.contains("try again"), "{e}");
    }

    #[test]
    fn the_choice_lists_only_other_rooms_that_have_a_line_in_and_asks_each_room_once() {
        let (me, shed) = (FakeSpeaker::with_room("Den"), Arc::new(FakeSpeaker::with_player(room("Shed", "RINCON_SHED"))));
        let attic = Arc::new(FakeSpeaker::with_player(room("Attic", "RINCON_ATTIC")));
        no_line_in(&attic);
        let rooms = [me.player().clone(), shed.player().clone(), attic.player().clone()];
        let asked = std::cell::RefCell::new(Vec::new());
        let open = |p: Player| -> Box<dyn Speaker> {
            asked.borrow_mut().push(p.room.clone());
            if p.room == "Shed" { Box::new(shed.clone()) } else { Box::new(attic.clone()) }
        };
        let (mut known, now) = (LineIns::default(), Instant::now());
        let found = rooms_with_line_in(&rooms, me.player(), &open, &mut known, now);
        assert_eq!(found.iter().map(|p| p.room.as_str()).collect::<Vec<_>>(), ["Shed"]);
        rooms_with_line_in(&rooms, me.player(), &open, &mut known, now + Duration::from_secs(600));
        assert_eq!(asked.borrow().len(), 2, "a yes and a no are kept: nobody is asked again");
    }

    #[test]
    fn a_room_that_can_not_be_asked_is_listed_and_left_alone_for_a_minute() {
        let (me, shed) = (FakeSpeaker::with_room("Den"), Arc::new(FakeSpeaker::with_player(room("Shed", "RINCON_SHED"))));
        shed.fail_reads(true);
        let rooms = [me.player().clone(), shed.player().clone()];
        let asked = std::cell::Cell::new(0);
        let open = |_: Player| -> Box<dyn Speaker> {
            asked.set(asked.get() + 1);
            Box::new(shed.clone())
        };
        let (mut known, now) = (LineIns::default(), Instant::now());
        assert_eq!(rooms_with_line_in(&rooms, me.player(), &open, &mut known, now).len(), 1, "unknown counts as having one");
        rooms_with_line_in(&rooms, me.player(), &open, &mut known, now + Duration::from_secs(30));
        assert_eq!(asked.get(), 1, "not asked again within the minute");
        shed.fail_reads(false);
        no_line_in(&shed);
        let found = rooms_with_line_in(&rooms, me.player(), &open, &mut known, now + Duration::from_secs(61));
        assert_eq!((asked.get(), found.len()), (2, 0), "asked again after the minute, and now it says no");
    }

    #[test]
    fn a_room_that_left_the_house_is_forgotten() {
        let (me, shed) = (FakeSpeaker::with_room("Den"), Arc::new(FakeSpeaker::with_player(room("Shed", "RINCON_SHED"))));
        let open = |_: Player| -> Box<dyn Speaker> { Box::new(shed.clone()) };
        let mut known = LineIns::default();
        rooms_with_line_in(&[me.player().clone(), shed.player().clone()], me.player(), &open, &mut known, Instant::now());
        rooms_with_line_in(&[me.player().clone()], me.player(), &open, &mut known, Instant::now());
        assert!(known.seen.is_empty());
    }

    #[test]
    fn a_stopped_room_on_its_queue_keeps_its_track_and_makes_no_sound() {
        let sp = FakeSpeaker::with_room("Den");
        sp.fill_queue(5);
        sp.play_from_queue_at(4);
        sp.edit(|s| s.transport = "PAUSED_PLAYBACK".into());
        sp.fail_next_plays(1);
        let e = select_line_in(&sp, &[], &|_| unreachable!(), None).unwrap_err().to_string();
        assert!(e.contains("stopped, as it was"), "{e}");
        assert_eq!(sp.current_track().unwrap(), Some(4));
        assert!(sp.actions().is_empty(), "nothing was played to put it back");
    }

    #[test]
    fn a_room_that_is_starting_up_counts_as_playing() {
        let sp = FakeSpeaker::with_room("Den");
        sp.edit(|s| s.transport = "TRANSITIONING".into());
        sp.fail_next_plays(1);
        let e = select_line_in(&sp, &[], &|_| unreachable!(), None).unwrap_err().to_string();
        assert!(e.contains("it plays again"), "{e}");
    }

    #[test]
    fn a_queue_track_that_can_not_be_found_again_says_so() {
        let sp = FakeSpeaker::with_room("Den");
        sp.fill_queue(5);
        sp.play_from_queue_at(2);
        sp.edit(|s| s.transport = "PLAYING".into());
        sp.fail_next_plays(1);
        sp.fail_to_track(true);
        let e = select_line_in(&sp, &[], &|_| unreachable!(), None).unwrap_err().to_string();
        assert!(e.contains("not on the track it was on") && e.contains("pick the track again"), "{e}");
        assert_eq!(sp.media().unwrap().uri, sp.player().queue_uri(), "at least back on the queue");
    }

    #[test]
    fn a_transport_that_can_not_be_read_changes_nothing() {
        let sp = FakeSpeaker::with_room("Den");
        sp.fail_transport(true);
        let e = select_line_in(&sp, &[], &|_| unreachable!(), None).unwrap_err().to_string();
        assert!(e.contains("Couldn't check Den"), "{e}");
        assert_eq!(sp.media().unwrap().uri, sp.player().tv_uri());
    }

    #[test]
    fn a_layout_that_can_not_be_read_changes_nothing() {
        let sp = FakeSpeaker::with_room("Den");
        sp.fail_coordinator(true);
        let e = select_line_in(&sp, &[], &|_| unreachable!(), None).unwrap_err().to_string();
        assert!(e.contains("Couldn't check Den"), "{e}");
        assert_eq!(sp.media().unwrap().uri, sp.player().tv_uri());
    }

    #[test]
    fn a_room_that_can_not_say_if_it_has_a_line_in_is_not_switched() {
        let sp = FakeSpeaker::with_room("Den");
        sp.fail_reads(true);
        let e = select_line_in(&sp, &[], &|_| unreachable!(), None).unwrap_err().to_string();
        assert!(e.contains("Couldn't check Den"), "{e}");
    }

    #[test]
    fn two_rooms_with_the_same_name_are_not_guessed_between() {
        let sp = FakeSpeaker::with_room("Den");
        let rooms = [sp.player().clone(), room("Shed", "RINCON_A"), room("Shed", "RINCON_B")];
        let e = select_line_in(&sp, &rooms, &|_| unreachable!(), Some("Shed")).unwrap_err().to_string();
        assert!(e.contains("Shed") && e.contains("RINCON_A") && e.contains("RINCON_B"), "{e}");
        assert_eq!(sp.media().unwrap().uri, sp.player().tv_uri());
    }

    #[test]
    fn a_panic_after_the_switch_puts_the_source_back() {
        let sp = FakeSpeaker::with_room("Den");
        let before = sp.media().unwrap();
        sp.panic_on_play(true);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| select_line_in(&sp, &[], &|_| unreachable!(), None)));
        assert!(r.is_err(), "the panic went on");
        assert_eq!(sp.media().unwrap(), before, "back on what it had");
    }

    #[test]
    fn a_panic_after_the_switch_puts_the_modes_back_after_the_source() {
        let sp = FakeSpeaker::with_room("Den");
        sp.set_media(&crate::domain::Media { uri: sp.player().queue_uri(), meta: String::new() }).unwrap();
        sp.have_modes("SHUFFLE_REPEAT_ONE", true);
        sp.panic_on_play(true);
        sp.modes_reset_by_media(true);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| select_line_in(&sp, &[], &|_| unreachable!(), None)));
        assert!(r.is_err(), "the panic went on");
        assert_eq!(sp.modes_now().mode.for_speaker(), "SHUFFLE_REPEAT_ONE", "{:?}", sp.mode_log());
        assert!(sp.modes_now().crossfade);
    }

    #[test]
    fn a_session_from_another_app_is_not_interrupted_without_a_yes() {
        use crate::app::coded::{code_of, Code};
        let sp = FakeSpeaker::with_room("Den");
        sp.plays_session("x-sonos-vli:RINCON_FAKE01400:2,spotify:6f3a9c");
        let e = select_line_in(&sp, &[], &|_| unreachable!(), None).unwrap_err();
        assert_eq!(code_of(&*e), Code::CantPutBack);
        assert!(e.to_string().contains("Spotify") && e.to_string().contains("--anyway"), "{e}");
        assert_eq!(sp.media().unwrap().uri, "x-sonos-vli:RINCON_FAKE01400:2,spotify:6f3a9c", "the source was not touched");
        assert!(sp.actions().is_empty(), "{:?}", sp.actions());
    }

    #[test]
    fn going_on_anyway_switches_to_the_line_in() {
        let sp = FakeSpeaker::with_room("Den");
        sp.plays_session("x-sonos-vli:RINCON_FAKE01400:2,spotify:6f3a9c");
        assert_eq!(select_line_in_with(&sp, &[], &|_| unreachable!(), None, true).unwrap(), "source -> line-in");
        assert_eq!(sp.media().unwrap().uri, "x-rincon-stream:RINCON_FAKE01400");
    }

}
