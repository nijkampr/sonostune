//! Turning the sound of a room off or on, without touching its volume. A room that plays in a group goes by the
//! group (every room of it, through the room that leads it), the same choice `volume` makes; `Way::RoomOnly` is
//! this room alone. Nothing here runs by itself: profiles, rules and measuring leave the mute as it is.

use super::ceiling;
use super::ports::{Speaker, Store};
use super::volume::{group_of, Way};
use crate::domain::now::clean_text;
use crate::domain::Player;
use crate::i18n::{list_and, msg};
use crate::R;

/// Turn the sound of this room, or of its group, off (`muted`) or on. Turning it on never brings back a volume
/// above the room's ceiling: a room above its ceiling is turned down to it first, and when that does not work
/// the sound stays off. The status line says so.
pub fn set(sp: &dyn Speaker, store: &dyn Store, muted: bool, way: Way) -> R<String> {
    let group = if way == Way::Group { group_of(sp) } else { None };
    let rooms: Vec<Player> = match &group {
        Some(g) => g.rooms.clone(),
        None => vec![sp.player().clone()],
    };
    let pulled = if muted { Vec::new() } else { hold_under_ceilings(sp, store, &rooms)? };
    let done = match &group {
        Some(g) => sp.set_group_mute(&g.lead, muted),
        None => sp.set_room_mute(sp.player(), muted),
    };
    done.map_err(|e| failed(muted, &e.to_string()))?;
    let said = match (group, muted) {
        (Some(g), true) => msg!("mute-group-on", rooms = names(&g.rooms)),
        (Some(g), false) => msg!("mute-group-off", rooms = names(&g.rooms)),
        (None, true) => msg!("mute-done-on"),
        (None, false) => msg!("mute-done-off"),
    };
    Ok(with(pulled, said))
}

/// Turn the sound of one room of the group off or on (see `set` for the ceiling).
pub fn set_room(sp: &dyn Speaker, store: &dyn Store, room: &Player, muted: bool) -> R<String> {
    let pulled = if muted { Vec::new() } else { hold_under_ceilings(sp, store, std::slice::from_ref(room))? };
    sp.set_room_mute(room, muted).map_err(|e| failed(muted, &e.to_string()))?;
    Ok(with(pulled, if muted { msg!("mute-done-on") } else { msg!("mute-done-off") }))
}

/// Bring every room that is above its ceiling down to it, before its sound comes back. What was done, one
/// sentence per room. An unreadable ceiling file, a fixed volume or a refused write is an error.
fn hold_under_ceilings(sp: &dyn Speaker, store: &dyn Store, rooms: &[Player]) -> R<Vec<String>> {
    let mut said = Vec::new();
    for room in rooms {
        if let Some(limit) = ceiling::standing(store, &room.uuid)? {
            let pulled = ceiling::pull(sp, room, limit).map_err(|e| failed(false, &e.to_string()))?;
            said.extend(pulled);
        }
    }
    Ok(said)
}

fn with(mut before: Vec<String>, said: String) -> String {
    before.push(said);
    before.join(" ")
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
    use crate::app::ports::Store;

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
        assert_eq!(set(&sp, &MemStore::default(), true, Way::Group).unwrap(), msg!("mute-done-on"));
        assert!(sp.muted(&sp.player().uuid));
        assert_eq!(set(&sp, &MemStore::default(), false, Way::Group).unwrap(), msg!("mute-done-off"));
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
        let said = set(&sp, &MemStore::default(), false, Way::Group).unwrap();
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
        set(&sp, &MemStore::default(), false, Way::RoomOnly).unwrap();
        assert!(!sp.muted(&rooms[0].uuid));
        assert!(sp.muted(&rooms[1].uuid) && sp.muted(&rooms[2].uuid));
    }

    #[test]
    fn one_room_of_a_group_can_be_unmuted() {
        let (sp, rooms) = trio();
        sp.set_room_mute(&rooms[2], true).unwrap();
        assert_eq!(set_room(&sp, &MemStore::default(), &rooms[2], false).unwrap(), msg!("mute-done-off"));
        assert!(!sp.muted(&rooms[2].uuid));
    }

    #[test]
    fn a_refusal_says_what_to_do_next_and_leaves_the_sound_as_it_was() {
        let sp = FakeSpeaker::new();
        set(&sp, &MemStore::default(), true, Way::Group).unwrap();
        sp.fail_all_writes(true);
        let e = set(&sp, &MemStore::default(), false, Way::Group).unwrap_err().to_string();
        assert!(e.contains("try again") && e.contains("SetMute failed"), "{e}");
        assert!(sp.muted(&sp.player().uuid));
        let e = set(&sp, &MemStore::default(), true, Way::Group).unwrap_err().to_string();
        assert_eq!(e, msg!("mute-failed-on", why = "SetMute failed (HTTP 500)"));
    }

    #[test]
    fn a_failed_group_call_is_not_taken_for_a_success() {
        let (sp, rooms) = trio();
        sp.set_room_mute(&rooms[0], true).unwrap();
        sp.fail_group_volume(true);
        assert!(set(&sp, &MemStore::default(), false, Way::Group).is_err());
        assert!(sp.muted(&rooms[0].uuid));
    }

    #[test]
    fn changing_the_volume_or_a_profile_leaves_the_mute_alone() {
        let sp = FakeSpeaker::new();
        let store = MemStore::default();
        set(&sp, &MemStore::default(), true, Way::Group).unwrap();
        volume::set(&sp, &store, 30, Way::Group, true).unwrap();
        volume::step(&sp, &store, 2, Way::Group, false).unwrap();
        crate::app::control::apply_profile(&sp, &store, "late").unwrap();
        assert!(sp.muted(&sp.player().uuid), "nothing but a request to unmute unmutes");
    }

    fn limit(store: &MemStore, room: &Player, level: i64) {
        let list = crate::domain::ceiling::with(&store.load_ceilings().unwrap(), &room.uuid, &room.room, Some(level));
        store.save_ceilings(&list).unwrap();
    }

    #[test]
    fn a_room_above_its_ceiling_is_turned_down_first_and_then_unmuted() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let me = sp.player().clone();
        sp.set_room_mute(&me, true).unwrap();
        sp.set_room_volume(&me, 70).unwrap();
        limit(&store, &me, 40);
        sp.forget_order();
        let said = set(&sp, &store, false, Way::Group).unwrap();
        assert_eq!(sp.volume_of(&me.uuid), 40);
        assert!(!sp.muted(&me.uuid));
        assert_eq!(sp.order(), ["volume", "mute"], "the volume is down before the sound comes back");
        assert_eq!(said, format!("{} {}", msg!("ceiling-pulled", room = "Fake Room", from = 70, to = 40), msg!("mute-done-off")));
    }

    #[test]
    fn a_room_under_its_ceiling_keeps_its_volume() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let me = sp.player().clone();
        sp.set_room_mute(&me, true).unwrap();
        sp.set_room_volume(&me, 30).unwrap();
        limit(&store, &me, 40);
        sp.forget_order();
        assert_eq!(set(&sp, &store, false, Way::Group).unwrap(), msg!("mute-done-off"));
        assert_eq!((sp.volume_of(&me.uuid), sp.order()), (30, vec!["mute"]));
    }

    #[test]
    fn muting_does_not_touch_the_volume_even_above_the_ceiling() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let me = sp.player().clone();
        sp.set_room_volume(&me, 70).unwrap();
        limit(&store, &me, 40);
        set(&sp, &store, true, Way::Group).unwrap();
        assert_eq!(sp.volume_of(&me.uuid), 70);
    }

    #[test]
    fn a_refused_volume_write_leaves_the_room_muted() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let me = sp.player().clone();
        sp.set_room_mute(&me, true).unwrap();
        sp.set_room_volume(&me, 70).unwrap();
        limit(&store, &me, 40);
        sp.fail_all_writes(true);
        assert!(set(&sp, &store, false, Way::Group).is_err());
        sp.fail_all_writes(false);
        assert!(sp.muted(&me.uuid), "still muted");
        assert_eq!(sp.volume_of(&me.uuid), 70);
    }

    #[test]
    fn a_fixed_volume_above_its_ceiling_stays_muted_and_says_why() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let me = sp.player().clone();
        sp.set_room_mute(&me, true).unwrap();
        sp.set_room_volume(&me, 70).unwrap();
        limit(&store, &me, 40);
        sp.edit(|s| s.caps.fixed_volume = true);
        let e = set(&sp, &store, false, Way::Group).unwrap_err().to_string();
        assert!(e.contains("fixed"), "{e}");
        assert!(sp.muted(&me.uuid));
    }

    #[test]
    fn every_room_of_a_group_is_held_under_its_own_ceiling() {
        let (sp, rooms) = trio();
        let store = MemStore::default();
        for r in &rooms {
            sp.set_room_mute(r, true).unwrap();
        }
        limit(&store, &rooms[1], 15);
        limit(&store, &rooms[2], 50);
        sp.forget_order();
        let said = set(&sp, &store, false, Way::Group).unwrap();
        assert_eq!([sp.volume_of(&rooms[0].uuid), sp.volume_of(&rooms[1].uuid), sp.volume_of(&rooms[2].uuid)], [10, 15, 30]);
        assert!(rooms.iter().all(|r| !sp.muted(&r.uuid)));
        assert_eq!(sp.order().first(), Some(&"volume"));
        assert!(said.contains("Den") && said.contains("15"), "{said}");
    }

    #[test]
    fn one_room_of_a_group_is_held_under_its_ceiling_and_the_others_are_left() {
        let (sp, rooms) = trio();
        let store = MemStore::default();
        sp.set_room_mute(&rooms[2], true).unwrap();
        limit(&store, &rooms[2], 20);
        limit(&store, &rooms[1], 5);
        sp.forget_order();
        set_room(&sp, &store, &rooms[2], false).unwrap();
        assert_eq!([sp.volume_of(&rooms[1].uuid), sp.volume_of(&rooms[2].uuid)], [20, 20]);
        assert_eq!(sp.order(), ["volume", "mute"]);
    }

    #[test]
    fn an_unreadable_ceiling_file_stops_the_unmute() {
        let store = MemStore::default();
        store.fail_ceiling_loads.store(true, std::sync::atomic::Ordering::SeqCst);
        let sp = FakeSpeaker::new();
        let me = sp.player().clone();
        sp.set_room_mute(&me, true).unwrap();
        assert!(set(&sp, &store, false, Way::Group).is_err());
        assert!(sp.muted(&me.uuid));
    }
}
