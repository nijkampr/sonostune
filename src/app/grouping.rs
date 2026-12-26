//! Grouping rooms: one room joins another, or leaves its group. Every refusal
//! is made here, in plain words, before the speaker is asked to change anything.

use super::connect::{noted, pick_list, several_called};
use super::ports::Speaker;
use crate::domain::now::clean_text;
use crate::domain::player::{find_room, is_tv, Found};
use crate::domain::Player;
use crate::i18n::{list_and, msg};
use crate::R;

/// Make the room of `sp` play together with the room called `target`. `rooms`
/// is every room on the network. When the target is a member of a group, the
/// group's coordinator is what gets joined, so the whole group comes along.
pub fn group(sp: &dyn Speaker, rooms: &[Player], target: &str) -> R<String> {
    let me = sp.player();
    let mine = clean_text(&me.room);
    let other = find_other(me, rooms, target)?;
    let theirs = clean_text(&other.room);
    let cant_check = |_| -> Box<dyn std::error::Error + Send + Sync> {
        msg!("group-cant-check", room = mine.as_str()).into()
    };
    if sp.grouped_with().map_err(cant_check)?.iter().any(|n| n.eq_ignore_ascii_case(other.room.trim())) {
        return Err(msg!("group-already", room = mine.as_str(), other = theirs.as_str()).into());
    }
    let lead = sp
        .coordinator_of(&other.uuid)
        .map_err(|_| msg!("group-no-layout", other = theirs.as_str()))?;
    // joining plays what the other room plays: a soundbar on the TV loses the TV sound
    let was_tv = sp.media().is_ok_and(|m| is_tv(&m.uri));
    if let Err(e) = sp.join(&lead) {
        let (stands, grouped) = where_it_stands(sp, &mine);
        // it may have joined after all: then the TV sound is gone too
        let tv = if was_tv && grouped { format!(" {}", tv_gone(&mine)) } else { String::new() };
        return Err(format!("{} {stands}{tv}", msg!("group-join-unsure", room = mine.as_str(), other = theirs.as_str(), why = e.to_string())).into());
    }
    let said = match sp.grouped_with() {
        Ok(mates) if !mates.is_empty() => msg!("group-now-with", room = mine.as_str(), rooms = names(&mates)),
        _ => msg!("group-joined", room = mine.as_str(), other = theirs.as_str()),
    };
    Ok(if was_tv { format!("{said} {}", tv_gone(&mine)) } else { said })
}

/// The room called `target` among the other rooms of the network, or the sentence on why there is none: nothing is said to
/// any speaker. Used by every command that names a room to bring together with `me`.
pub(super) fn find_other(me: &Player, rooms: &[Player], target: &str) -> R<Player> {
    let mine = clean_text(&me.room);
    // a room that has this room's name is another room (two speakers can be called the same): only its id or address picks it
    let others: Vec<&Player> = rooms.iter().filter(|p| p.uuid != me.uuid).collect();
    let wanted = target.trim();
    let (list, twins) = pick_list(rooms, me);
    if wanted.is_empty() {
        return Err(noted(msg!("group-say-which", room = mine.as_str(), rooms = list.as_str()), twins).into());
    }
    if wanted.eq_ignore_ascii_case(me.room.trim()) && !others.iter().any(|p| p.uuid == wanted || p.address == wanted) {
        return Err(noted(msg!("group-join-itself", room = mine.as_str(), rooms = list.as_str()), twins).into());
    }
    let pool: Vec<Player> = others.iter().map(|p| (*p).clone()).collect();
    let other = match find_room(&pool, wanted) {
        Found::One(p) => p,
        // the same name on two rooms: the address or id says which, as everywhere else
        Found::Several(same) => return Err(several_called(wanted, &same)),
        Found::Nobody => {
        return Err(if others.is_empty() {
            msg!("group-no-other-room", wanted = wanted, room = mine.as_str())
        } else {
            noted(msg!("rooms-no-room", wanted = wanted, rooms = list.as_str()), twins)
        }
        .into());
        }
    };
    Ok(other.clone())
}

/// Said after a join that took the TV sound away.
pub fn tv_gone(room: &str) -> String {
    msg!("group-tv-gone", room = room)
}

/// What the layout says now, after a change we aren't sure about.
fn where_it_stands(sp: &dyn Speaker, mine: &str) -> (String, bool) {
    match sp.grouped_with() {
        Ok(mates) if mates.is_empty() => (msg!("group-alone", room = mine), false),
        Ok(mates) => (msg!("group-is-with", room = mine, rooms = names(&mates)), true),
        Err(_) => (msg!("group-check-app"), false),
    }
}

/// Take the room of `sp` out of its group.
pub fn ungroup(sp: &dyn Speaker) -> R<String> {
    let mine = clean_text(&sp.player().room);
    let mates = sp.grouped_with().map_err(|_| msg!("group-cant-check", room = mine.as_str()))?;
    if mates.is_empty() {
        return Ok(msg!("group-not-grouped", room = mine.as_str()));
    }
    if let Err(e) = sp.leave() {
        return Err(format!("{} {}", msg!("group-leave-unsure", room = mine.as_str(), why = e.to_string()), where_it_stands(sp, &mine).0).into());
    }
    Ok(match sp.grouped_with() {
        Ok(mates) if mates.is_empty() => msg!("group-now-alone", room = mine.as_str()),
        Ok(mates) => Err(msg!("group-still", room = mine.as_str(), rooms = names(&mates)))?,
        Err(_) => Err(msg!("group-leave-unchecked", room = mine.as_str()))?,
    })
}

/// "A", "A and B", "A, B and C".
/// "Kitchen", "Kitchen and Den", "Kitchen, Den and Bath".
pub fn names(list: &[String]) -> String {
    list_and(&list.iter().map(|n| clean_text(n)).collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::FakeSpeaker;

    fn p(room: &str, uuid: &str) -> Player {
        Player { address: "192.0.2.9".into(), uuid: uuid.into(), room: room.into() }
    }

    /// The fake is "Fake Room" (RINCON_FAKE01400); two other rooms exist.
    fn rooms() -> Vec<Player> {
        vec![p("Fake Room", "RINCON_FAKE01400"), p("Kitchen", "RINCON_K"), p("Office", "RINCON_O")]
    }

    /// A speaker that is playing a file, not the TV.
    fn on_music() -> FakeSpeaker {
        let sp = FakeSpeaker::new();
        sp.set_media(&crate::domain::Media { uri: "http://192.0.2.5/song.mp3".into(), meta: String::new() }).unwrap();
        sp
    }

    fn err(r: R<String>) -> String {
        r.unwrap_err().to_string()
    }

    #[test]
    fn two_rooms_with_the_asked_for_name_are_not_picked_by_luck() {
        let sp = on_music();
        let mut all = rooms();
        all.push(Player { address: "192.0.2.77".into(), uuid: "RINCON_K2".into(), room: "kitchen".into() });
        let e = group(&sp, &all, "KITCHEN").unwrap_err();
        assert_eq!(crate::app::coded::code_of(&*e), crate::app::coded::Code::DuplicateRoom);
        assert!(e.to_string().contains("--room <address or id>") && e.to_string().contains("RINCON_K2") && e.to_string().contains("RINCON_K"), "{e}");
        assert!(sp.grouped_with().unwrap().is_empty(), "nobody joined");
        assert!(group(&sp, &all, "RINCON_K2").is_ok(), "an id says which");
    }

    #[test]
    fn the_rooms_to_pick_from_leave_this_room_out_and_a_twin_shows_its_address() {
        let sp = on_music();
        let plain = err(group(&sp, &rooms(), ""));
        assert!(plain.ends_with("Rooms: Kitchen, Office") && !plain.contains("same name"), "this room is not in its own list: {plain}");
        let mut all = rooms();
        all.push(Player { address: "192.0.2.88".into(), uuid: "RINCON_F2".into(), room: "Fake Room".into() });
        for said in [err(group(&sp, &all, "")), err(group(&sp, &all, "fake room"))] {
            assert!(said.contains("Fake Room (192.0.2.88)") && said.contains("Kitchen") && said.contains("same name") && said.contains("address"), "{said}");
        }
        let nobody = err(group(&sp, &all, "Garage"));
        assert!(nobody.contains("Fake Room (192.0.2.88)") && nobody.contains("same name"), "{nobody}");
    }

    #[test]
    fn a_room_with_the_same_name_as_this_one_is_another_room_and_an_id_picks_it() {
        let sp = on_music();
        sp.will_group_with(&["Fake Room"]);
        let mut all = rooms();
        all.push(p("Fake Room", "RINCON_F2"));
        // the name alone is this room's own: it is never guessed to be the other one
        assert!(group(&sp, &all, "Fake Room").is_err());
        assert!(sp.changes().is_empty());
        // the id says which
        assert!(group(&sp, &all, "RINCON_F2").is_ok());
        assert_eq!(sp.changes(), ["join RINCON_F2"]);
    }

    #[test]
    fn joining_a_room_says_who_it_plays_with_now() {
        let sp = on_music();
        sp.will_group_with(&["Kitchen"]);
        assert_eq!(group(&sp, &rooms(), "kitchen").unwrap(), "Fake Room now plays together with Kitchen.");
        assert_eq!(sp.changes(), ["join RINCON_K"]);
    }

    #[test]
    fn joining_a_member_joins_the_groups_coordinator() {
        let sp = on_music();
        sp.set_coordinator("RINCON_O", "RINCON_K"); // Office follows Kitchen
        sp.will_group_with(&["Kitchen", "Office"]);
        assert_eq!(group(&sp, &rooms(), "Office").unwrap(), "Fake Room now plays together with Kitchen and Office.");
        assert_eq!(sp.changes(), ["join RINCON_K"], "the coordinator, not the member we named");
    }

    #[test]
    fn joining_from_the_tv_says_the_tv_sound_is_off_and_how_to_get_it_back() {
        let sp = FakeSpeaker::new(); // idles on the TV input
        sp.will_group_with(&["Kitchen"]);
        let said = group(&sp, &rooms(), "Kitchen").unwrap();
        assert_eq!(said, format!("Fake Room now plays together with Kitchen. {}", tv_gone("Fake Room")));
        assert!(said.contains("Fake Room's TV sound is off"));
        assert!(said.contains("sonostune ungroup") && said.contains("sonostune tv"));
    }

    #[test]
    fn three_other_rooms_read_in_a_row() {
        assert_eq!(names(&["A".into(), "B".into(), "C".into()]), "A, B and C");
    }

    #[test]
    fn a_room_cannot_join_itself() {
        let sp = FakeSpeaker::new();
        let e = err(group(&sp, &rooms(), " fake room "));
        assert!(e.contains("can't join itself") && e.contains("Kitchen, Office"), "{e}");
        assert!(sp.changes().is_empty());
    }

    #[test]
    fn an_unknown_room_lists_the_rooms_there_are() {
        let sp = FakeSpeaker::new();
        let e = err(group(&sp, &rooms(), "Garage"));
        assert_eq!(e, "there's no room called 'Garage' here. Rooms: Kitchen, Office");
        assert!(sp.changes().is_empty());
    }

    #[test]
    fn no_other_rooms_says_so_and_what_to_check() {
        let sp = FakeSpeaker::new();
        let e = err(group(&sp, &rooms()[..1], "Kitchen"));
        assert!(e.contains("no other room") && e.contains("Wi-Fi"), "{e}");
        let e = err(group(&sp, &rooms(), "  "));
        assert!(e.contains("say which room") && e.contains("Kitchen, Office"), "{e}");
    }

    #[test]
    fn a_room_already_in_that_group_is_left_alone() {
        let sp = FakeSpeaker::new();
        sp.edit(|s| s.grouped_with = vec!["Kitchen".into()]);
        let e = err(group(&sp, &rooms(), "kitchen"));
        assert_eq!(e, "Fake Room already plays together with Kitchen. Nothing changed.");
        assert!(sp.changes().is_empty());
    }

    #[test]
    fn a_layout_we_cannot_read_changes_nothing() {
        let sp = FakeSpeaker::new();
        sp.fail_group_check(true);
        let e = err(group(&sp, &rooms(), "Kitchen"));
        assert!(e.contains("Couldn't check") && e.contains("try again"), "{e}");
        assert!(sp.changes().is_empty());
    }

    #[test]
    fn a_failed_join_says_it_is_not_sure_and_reads_where_things_stand() {
        let sp = on_music();
        sp.fail_group_change(true);
        let e = err(group(&sp, &rooms(), "Kitchen"));
        assert!(e.contains("Couldn't be sure that Fake Room joined Kitchen") && e.ends_with("Fake Room plays on its own."), "{e}");
        sp.edit(|s| s.grouped_with = vec!["Den".into(), "Office".into()]);
        let e = err(group(&sp, &rooms(), "Kitchen"));
        assert!(e.ends_with("Fake Room is now in a group with Den and Office."), "{e}");
        sp.edit(|s| s.grouped_with = Vec::new());
        sp.fail_group_check(true);
        // the layout can't be read at all: say so before anything is sent
        assert!(err(group(&sp, &rooms(), "Kitchen")).contains("Couldn't check"));
        assert!(sp.changes().is_empty());
    }

    #[test]
    fn a_failed_join_that_did_join_from_the_tv_says_the_tv_sound_is_off() {
        let sp = FakeSpeaker::new(); // on the TV
        sp.fail_group_change(true);
        sp.edit(|s| s.grouped_with = vec!["Kitchen".into()]);
        let e = err(group(&sp, &rooms(), "Office"));
        assert!(e.ends_with(&tv_gone("Fake Room")), "{e}");
        sp.edit(|s| s.grouped_with = Vec::new());
        assert!(!err(group(&sp, &rooms(), "Office")).contains("TV sound"), "not grouped: nothing was lost");
    }

    #[test]
    fn a_coordinator_missing_from_the_layout_says_so() {
        let sp = on_music();
        sp.fail_coordinator(true);
        let e = err(group(&sp, &rooms(), "Kitchen"));
        assert!(e.contains("Couldn't find Kitchen in the room layout") && e.contains("try again"), "{e}");
        assert!(sp.changes().is_empty());
    }

    #[test]
    fn ungrouping_a_grouped_room() {
        let sp = FakeSpeaker::new();
        sp.edit(|s| s.grouped_with = vec!["Kitchen".into()]);
        assert_eq!(ungroup(&sp).unwrap(), "Fake Room now plays on its own.");
        assert_eq!(sp.changes(), ["leave"]);
        assert!(sp.grouped_with().unwrap().is_empty());
        // the state is read again, not assumed
        sp.edit(|s| s.grouped_with = vec!["Kitchen".into()]);
        sp.stay_grouped(true);
        assert!(err(ungroup(&sp)).starts_with("Fake Room still plays together with Kitchen."), "an unfinished ungroup is an error");
    }

    #[test]
    fn ungrouping_a_room_that_is_alone_does_nothing() {
        let sp = FakeSpeaker::new();
        assert_eq!(ungroup(&sp).unwrap(), "Fake Room isn't grouped with any other room. Nothing changed.");
        assert!(sp.changes().is_empty());
    }

    #[test]
    fn ungrouping_failures_say_what_to_do() {
        let sp = FakeSpeaker::new();
        sp.edit(|s| s.grouped_with = vec!["Kitchen".into()]);
        sp.fail_group_change(true);
        let e = err(ungroup(&sp));
        assert!(e.contains("Couldn't be sure that Fake Room left its group") && e.ends_with("Fake Room is now in a group with Kitchen."), "{e}");
        sp.fail_group_check(true);
        assert!(err(ungroup(&sp)).contains("Couldn't check"));
    }
}
