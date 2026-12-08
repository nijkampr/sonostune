//! Switch a room to a line-in: its own, or the one on another room. Only where the speaker has one.
//!
//! Switching the source is what the person asked for, so it is not put back afterwards. What is put back is
//! the half-done case: if the room switched but could not start, it goes back to what it had before.

use super::connect::several_called;
use super::ports::QueueSpeaker;
use super::playback::Open;
use crate::domain::now::clean_text;
use crate::domain::player::{find_room, Found};
use crate::domain::{Media, Player};
use crate::i18n::{list_comma, msg};
use crate::R;

/// The line-in of the room with this id, as a source.
fn line_in_uri(uuid: &str) -> String {
    format!("x-rincon-stream:{uuid}")
}

/// Make the room of `sp` play a line-in. `from` is the room whose line-in it is; none means this room's own.
/// `rooms` is every room on the network (only needed for `from`).
pub fn select_line_in(sp: &dyn QueueSpeaker, rooms: &[Player], open: Open, from: Option<&str>) -> R<String> {
    let me = sp.player();
    let mine = clean_text(&me.room);
    let st = sp.read()?;
    if !st.caps.line_in {
        return Err(msg!("line-in-none", room = mine.as_str()).into());
    }

    // whose line-in: this room's own, or another room's
    let wanted = from.map(str::trim).filter(|w| !w.is_empty());
    let source = match wanted {
        None => me.clone(),
        Some(w) => match find_room(rooms, w) {
            Found::One(p) => p.clone(),
            Found::Several(same) => return Err(several_called(w, &same)),
            Found::Nobody => {
                let names: Vec<String> = rooms.iter().map(|p| clean_text(&p.room)).collect();
                return Err(msg!("rooms-no-room", wanted = w, rooms = list_comma(&names)).into());
            }
        },
    };
    let theirs = clean_text(&source.room);
    let own = source.uuid == me.uuid;
    if !own && !open(source.clone()).read().map_err(|_| msg!("line-in-cant-check", room = theirs.as_str()))?.caps.line_in {
        return Err(msg!("line-in-source-none", room = theirs.as_str()).into());
    }

    // a room that follows another one takes its source from that room: the switch starts there
    let lead = sp.coordinator_of(&me.uuid).map_err(|_| msg!("line-in-cant-check", room = mine.as_str()))?;
    if lead != me.uuid {
        let lead_room = rooms.iter().find(|p| p.uuid == lead).map(|p| clean_text(&p.room)).unwrap_or_default();
        // a lead whose name we don't have gets no command: it would say --room ""
        if lead_room.is_empty() {
            return Err(msg!("line-in-follows-unnamed", room = mine.as_str()).into());
        }
        let command = if own { format!("sonostune --room \"{lead_room}\" line-in") } else { format!("sonostune --room \"{lead_room}\" line-in --from \"{theirs}\"") };
        return Err(msg!("line-in-follows", room = mine.as_str(), lead = lead_room.as_str(), command = command).into());
    }

    // what the room has now, kept in memory only, to put back if the switch does not finish: the source,
    // whether it plays, and the place in the queue when it plays from the queue
    let cant = || msg!("line-in-cant-check", room = mine.as_str());
    let before = sp.media().map_err(|_| cant())?;
    let was_playing = sp.transport().map_err(|_| cant())?.eq_ignore_ascii_case("PLAYING");
    let track = if was_playing && before.uri == me.queue_uri() { sp.current_track().ok().flatten() } else { None };
    sp.set_media(&Media { uri: line_in_uri(&source.uuid), meta: String::new() }).map_err(|e| msg!("line-in-refused", room = mine.as_str(), why = e.to_string()))?;
    if let Err(e) = sp.play() {
        let why = e.to_string();
        // the source first. Then, only when it played before, play again (on the same track of the queue)
        let text = if sp.set_media(&before).is_err() {
            msg!("line-in-not-started-stuck", room = mine.as_str(), why = why)
        } else if !was_playing {
            msg!("line-in-not-started-back", room = mine.as_str(), why = why)
        } else if match track {
            Some(n) => sp.play_track(n),
            None => sp.play(),
        }
        .is_ok()
        {
            msg!("line-in-not-started-playing", room = mine.as_str(), why = why)
        } else {
            msg!("line-in-not-started-stopped", room = mine.as_str(), why = why)
        };
        return Err(text.into());
    }
    Ok(if own { msg!("line-in-source") } else { msg!("line-in-source-from", room = theirs.as_str()) })
}

/// The rooms of `rooms` (other than `me`) that have a line-in, for a choice that only lists those. A room
/// that can't be asked counts as having one: the switch itself says if it hasn't.
pub fn rooms_with_line_in(rooms: &[Player], me: &Player, open: Open) -> Vec<Player> {
    rooms.iter().filter(|p| p.uuid != me.uuid && open((*p).clone()).has_line_in()).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::FakeSpeaker;
    use crate::app::ports::Speaker;
    use crate::domain::Capabilities;
    use std::sync::Arc;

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
        assert!(e.contains("Den plays together with Shed") && e.contains("sonostune --room \"Shed\" line-in"), "{e}");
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
        assert!(e.contains("sonostune --room \"Shed\" line-in --from \"Attic\""), "{e}");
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
        assert_eq!(sp.queue_log().last().map(String::as_str), Some("play track 3"));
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
        assert!(e.contains("would not switch to the line-in") && e.contains("Nothing was changed") && e.contains("Try again"), "{e}");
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
    fn the_choice_lists_only_other_rooms_that_have_a_line_in() {
        let (me, shed) = (FakeSpeaker::with_room("Den"), Arc::new(FakeSpeaker::with_player(room("Shed", "RINCON_SHED"))));
        let attic = Arc::new(FakeSpeaker::with_player(room("Attic", "RINCON_ATTIC")));
        no_line_in(&attic);
        let rooms = [me.player().clone(), shed.player().clone(), attic.player().clone()];
        let open = |p: Player| -> Box<dyn crate::app::ports::Speaker> { if p.room == "Shed" { Box::new(shed.clone()) } else { Box::new(attic.clone()) } };
        let found = rooms_with_line_in(&rooms, me.player(), &open);
        assert_eq!(found.iter().map(|p| p.room.as_str()).collect::<Vec<_>>(), ["Shed"]);
    }
}
