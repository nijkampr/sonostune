//! Turning the sound of a room off or on, without touching its volume. A room that plays in a group goes by the
//! group (every room of it, through the room that leads it), the same choice `volume` makes; `Way::RoomOnly` is
//! this room alone. Nothing here runs by itself: profiles, rules and measuring leave the mute as it is.

use super::ports::Speaker;
use super::volume::{group_of, Way};
use crate::domain::now::clean_text;
use crate::domain::Player;
use crate::i18n::{list_and, msg};
use crate::R;

/// Turn the sound of this room, or of its group, off (`muted`) or on.
pub fn set(sp: &dyn Speaker, muted: bool, way: Way) -> R<String> {
    let group = if way == Way::Group { group_of(sp) } else { None };
    let done = match &group {
        Some(g) => sp.set_group_mute(&g.lead, muted),
        None => sp.set_room_mute(sp.player(), muted),
    };
    done.map_err(|e| failed(muted, &e.to_string()))?;
    Ok(match (group, muted) {
        (Some(g), true) => msg!("mute-group-on", rooms = names(&g.rooms)),
        (Some(g), false) => msg!("mute-group-off", rooms = names(&g.rooms)),
        (None, true) => msg!("mute-done-on"),
        (None, false) => msg!("mute-done-off"),
    })
}

/// Turn the sound of one room of the group off or on.
pub fn set_room(sp: &dyn Speaker, room: &Player, muted: bool) -> R<String> {
    sp.set_room_mute(room, muted).map_err(|e| failed(muted, &e.to_string()))?;
    Ok(if muted { msg!("mute-done-on") } else { msg!("mute-done-off") })
}

fn failed(muted: bool, why: &str) -> Box<dyn std::error::Error + Send + Sync> {
    (if muted { msg!("mute-failed-on", why = why) } else { msg!("mute-failed-off", why = why) }).into()
}

fn names(rooms: &[Player]) -> String {
    list_and(&rooms.iter().map(|p| clean_text(&p.room)).collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeSpeaker, MemStore};
    use crate::app::volume;

    fn room(name: &str) -> Player {
        Player { address: format!("192.0.2.{}", name.len()), uuid: format!("RINCON_{}", name.to_uppercase()), room: name.into() }
    }

    fn trio() -> (FakeSpeaker, [Player; 3]) {
        let rooms = [room("Kitchen"), room("Den"), room("Living")];
        let sp = FakeSpeaker::with_player(rooms[0].clone());
        sp.group_at(&rooms[1], &[(&rooms[0], 10), (&rooms[1], 20), (&rooms[2], 30)]);
        (sp, rooms)
    }

    #[test]
    fn a_room_on_its_own_is_muted_and_unmuted_and_its_volume_stays() {
        let sp = FakeSpeaker::new();
        let before = sp.volume_of(&sp.player().uuid);
        assert_eq!(set(&sp, true, Way::Group).unwrap(), msg!("mute-done-on"));
        assert!(sp.muted(&sp.player().uuid));
        assert_eq!(set(&sp, false, Way::Group).unwrap(), msg!("mute-done-off"));
        assert!(!sp.muted(&sp.player().uuid));
        assert_eq!(sp.volume_of(&sp.player().uuid), before);
        assert!(sp.volumes_written().is_empty(), "no volume was written");
    }

    #[test]
    fn a_group_is_unmuted_through_its_lead_in_every_room() {
        let (sp, rooms) = trio();
        for r in &rooms {
            sp.set_room_mute(r, true).unwrap();
        }
        let said = set(&sp, false, Way::Group).unwrap();
        assert!(said.contains("Kitchen, Den and Living"), "{said}");
        assert!(rooms.iter().all(|r| !sp.muted(&r.uuid)));
        let reached = sp.reached();
        assert_eq!(reached.last().unwrap(), &format!("set_group_mute {} false", rooms[1].address), "{reached:?}");
    }

    #[test]
    fn room_only_leaves_the_rest_of_the_group_muted() {
        let (sp, rooms) = trio();
        for r in &rooms {
            sp.set_room_mute(r, true).unwrap();
        }
        set(&sp, false, Way::RoomOnly).unwrap();
        assert!(!sp.muted(&rooms[0].uuid));
        assert!(sp.muted(&rooms[1].uuid) && sp.muted(&rooms[2].uuid));
    }

    #[test]
    fn one_room_of_a_group_can_be_unmuted() {
        let (sp, rooms) = trio();
        sp.set_room_mute(&rooms[2], true).unwrap();
        assert_eq!(set_room(&sp, &rooms[2], false).unwrap(), msg!("mute-done-off"));
        assert!(!sp.muted(&rooms[2].uuid));
    }

    #[test]
    fn a_refusal_says_what_to_do_next_and_leaves_the_sound_as_it_was() {
        let sp = FakeSpeaker::new();
        set(&sp, true, Way::Group).unwrap();
        sp.fail_all_writes(true);
        let e = set(&sp, false, Way::Group).unwrap_err().to_string();
        assert!(e.contains("try again") && e.contains("SetMute failed"), "{e}");
        assert!(sp.muted(&sp.player().uuid));
        let e = set(&sp, true, Way::Group).unwrap_err().to_string();
        assert_eq!(e, msg!("mute-failed-on", why = "SetMute failed (HTTP 500)"));
    }

    #[test]
    fn a_failed_group_call_is_not_taken_for_a_success() {
        let (sp, rooms) = trio();
        sp.set_room_mute(&rooms[0], true).unwrap();
        sp.fail_group_volume(true);
        assert!(set(&sp, false, Way::Group).is_err());
        assert!(sp.muted(&rooms[0].uuid));
    }

    #[test]
    fn changing_the_volume_or_a_profile_leaves_the_mute_alone() {
        let sp = FakeSpeaker::new();
        let store = MemStore::default();
        set(&sp, true, Way::Group).unwrap();
        volume::set(&sp, &store, 30, Way::Group, true).unwrap();
        volume::step(&sp, &store, 2, Way::Group, false).unwrap();
        crate::app::control::apply_profile(&sp, &store, "late").unwrap();
        assert!(sp.muted(&sp.player().uuid), "nothing but a request to unmute unmutes");
    }
}
