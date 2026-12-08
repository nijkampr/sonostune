//! The volume of a room, and of the group it plays in. A room that plays together with others moves
//! the whole group (through the room that leads it) and keeps the balance between the rooms. `RoomOnly`
//! moves just this room, `LevelAll` puts every room at the same level. A room on its own is the plain
//! `control::change`, so it behaves as it always did.

use super::coded::{Code, Coded};
use super::control::{change, finish};
use super::ports::{GroupStep, Speaker, Store};
use crate::domain::now::clean_text;
use crate::domain::{Player, Setting, Value};
use crate::i18n::{list_and, msg};
use crate::R;

/// The level a person typed (0 to 100; more is 100, and what is not a number is refused in plain words).
pub fn parse(raw: &str) -> R<i64> {
    match Setting::Volume.parse(raw)? {
        Value::Level(n) => Ok(n),
        _ => Err(msg!("setting-level-bad", name = "volume", min = 0, max = 100, raw = raw).into()),
    }
}

/// What a volume change applies to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// The whole group when the room is in one, with the balance between the rooms kept.
    Group,
    /// This room's own volume, whatever group it is in.
    RoomOnly,
    /// Every room of the group at the same volume.
    LevelAll,
}

/// The rooms that play together with this one.
#[derive(Clone, Debug)]
pub struct Group {
    /// The room that leads the group: the only one that is asked for the group volume.
    pub lead: Player,
    /// Every room of the group, this one and the lead included.
    pub rooms: Vec<Player>,
}

/// How loud the group and each of its rooms are.
#[derive(Clone, Debug)]
pub struct Levels {
    pub group: i64,
    pub rooms: Vec<(Player, i64)>,
}

/// The group this room plays in, asked fresh. None when it plays on its own, and also when the speakers
/// can't say: a volume change then does what it always did, on this room.
pub fn group_of(sp: &dyn Speaker) -> Option<Group> {
    let me = sp.player();
    if sp.grouped_with().ok()?.is_empty() {
        return None;
    }
    let rooms = sp.layout_rooms().ok()?;
    let lead_uuid = sp.coordinator_of(&me.uuid).ok()?;
    let lead = rooms.iter().find(|p| p.uuid == lead_uuid)?.clone();
    let rooms: Vec<Player> = rooms.into_iter().filter(|p| p.uuid == lead_uuid || sp.coordinator_of(&p.uuid).is_ok_and(|c| c == lead_uuid)).collect();
    (rooms.len() > 1 && rooms.iter().any(|p| p.uuid == me.uuid)).then_some(Group { lead, rooms })
}

/// The level of the group and of each room in it. None when the room is alone or a level can't be read.
pub fn levels(sp: &dyn Speaker) -> Option<Levels> {
    let g = group_of(sp)?;
    let group = sp.group_volume(&g.lead).ok()?;
    let rooms = g.rooms.iter().map(|p| Some((p.clone(), sp.room_volume(p).ok()?))).collect::<Option<Vec<_>>>()?;
    Some(Levels { group, rooms })
}

fn names(rooms: &[Player]) -> String {
    list_and(&rooms.iter().map(|p| clean_text(&p.room)).collect::<Vec<_>>())
}

/// How loud every room of the group is now, read before a change that starts a new undo step. None when a level
/// can't be read: that leaves no step at all, as everywhere else, because an old step would undo too much.
fn read_levels(sp: &dyn Speaker, g: &Group) -> Option<Vec<(String, i64)>> {
    g.rooms.iter().map(|p| Some((p.uuid.clone(), sp.room_volume(p).ok()?))).collect()
}

/// Keep those levels as this room's undo step. Only called once the change went through (at least in part): a change
/// that never happened must not take away the step for the one before it. `before` is None when this change
/// does not start a step (the middle of a slider drag).
fn keep_levels(sp: &dyn Speaker, store: &dyn Store, lead: &Player, before: Option<Option<Vec<(String, i64)>>>) {
    let Some(before) = before else { return };
    let me = &sp.player().uuid;
    store.clear_undo(me);
    store.clear_group_undo(me);
    if let Some(volumes) = before {
        if store.save_group_undo(me, &GroupStep { lead: lead.uuid.clone(), volumes }).is_err() {
            store.clear_group_undo(me);
        }
    }
}

/// Set the volume. With `undoable`, how loud each room was is kept first so `undo` can put every room back.
pub fn set(sp: &dyn Speaker, store: &dyn Store, volume: i64, way: Way, undoable: bool) -> R<String> {
    let volume = volume.clamp(0, 100);
    let group = if way == Way::RoomOnly { None } else { group_of(sp) };
    let Some(g) = group else {
        return change(sp, store, Setting::Volume, Value::Level(volume), undoable);
    };
    let before = undoable.then(|| read_levels(sp, &g));
    let rooms = names(&g.rooms);
    if way == Way::LevelAll {
        let failed: Vec<String> = g
            .rooms
            .iter()
            .filter_map(|p| sp.set_room_volume(p, volume).err().map(|e| msg!("control-write-failed", name = clean_text(&p.room), why = e.to_string())))
            .collect();
        // nothing was set: nothing changed, so the step before this one is still the last change
        if failed.len() < g.rooms.len() {
            keep_levels(sp, store, &g.lead, before);
        }
        return finish(
            msg!("volume-level-all-done", volume = volume, rooms = rooms.as_str()),
            msg!("volume-level-all-partly", volume = volume),
            msg!("volume-level-all-then"),
            &failed,
        );
    }
    // Sonos wants the snapshot before every change: it is how the rooms keep their balance
    sp.snapshot_group_volume(&g.lead)?;
    sp.set_group_volume(&g.lead, volume)?;
    keep_levels(sp, store, &g.lead, before);
    Ok(msg!("volume-group-set", volume = volume, rooms = rooms.as_str()))
}

/// How far one press of a volume button moves the level, on the 0 to 100 scale.
pub const STEP: i64 = 2;

/// One press of a volume button: `by` points up (or down when negative) from where the volume is now, for the whole
/// group when the room plays in one. Stays between 0 and 100. At the top or the bottom nothing is written, and it says so.
/// Not undoable: a button press is not an edit.
// TODO(#37, PR #113): once the key limit from fast volume is on main, a step must stop at it too, as the keys do.
pub fn step(sp: &dyn Speaker, store: &dyn Store, by: i64) -> R<String> {
    let now = match levels(sp) {
        Some(l) => l.group,
        None => sp.read()?.volume,
    };
    let to = (now + by).clamp(0, 100);
    if to == now {
        return Ok(msg!("volume-step-at-limit", volume = now));
    }
    set(sp, store, to, Way::Group, false)
}

/// Set the volume of one room of the group, from any room of it (the window's slider for each room).
/// This room's own is the plain change; another room's keeps how loud every room was as this room's undo step.
pub fn set_room(sp: &dyn Speaker, store: &dyn Store, room: &Player, volume: i64, undoable: bool) -> R<String> {
    let volume = volume.clamp(0, 100);
    if room.uuid == sp.player().uuid {
        return change(sp, store, Setting::Volume, Value::Level(volume), undoable);
    }
    let group = group_of(sp);
    let before = group.as_ref().and_then(|g| undoable.then(|| read_levels(sp, g)));
    sp.set_room_volume(room, volume)?;
    match &group {
        Some(g) => keep_levels(sp, store, &g.lead, before),
        // a change the group step doesn't cover: the step before it would undo the wrong thing
        None if undoable => {
            store.clear_undo(&sp.player().uuid);
            store.clear_group_undo(&sp.player().uuid);
        }
        None => {}
    }
    Ok(msg!("volume-room-set", volume = volume, room = clean_text(&room.room)))
}

/// Put every room back to the volumes of a group step. Who leads whom is decided first, for every room, before
/// anything is written: if the layout can't say, nothing is changed. Only rooms that the lead of that step still leads are
/// touched, and none when this room is not one of them. A room someone moved to another group, or took out, is left alone
/// and said so. If a write fails partway, the message says which rooms were put back and which were not.
pub fn undo_group(sp: &dyn Speaker, step: &GroupStep) -> R<String> {
    let me = sp.player();
    let cant_tell = || Coded::boxed(Code::Failed, msg!("volume-undo-cant-see-group"));
    let rooms = sp.layout_rooms().map_err(|_| Coded::boxed(Code::Failed, msg!("volume-undo-cant-see-rooms")))?;
    let led_by_then = |p: &Player| -> R<bool> { Ok(sp.coordinator_of(&p.uuid).map_err(|_| cant_tell())? == step.lead) };
    if !led_by_then(me)? {
        return Err(Coded::boxed(Code::Failed, msg!("volume-undo-left-group", room = clean_text(&me.room))));
    }
    // decide everything first
    enum Plan<'a> {
        Set(&'a Player, i64),
        Left(&'a Player),
        Gone,
    }
    let mut plan = Vec::new();
    for (uuid, volume) in &step.volumes {
        plan.push(match rooms.iter().find(|p| p.uuid == *uuid).or(Some(me).filter(|m| m.uuid == *uuid)) {
            Some(p) if !led_by_then(p)? => Plan::Left(p),
            Some(p) => Plan::Set(p, *volume),
            None => Plan::Gone,
        });
    }
    // then write
    let (mut done, mut failed) = (Vec::new(), Vec::new());
    for p in plan {
        match p {
            Plan::Set(p, volume) => match sp.set_room_volume(p, volume) {
                Ok(()) => done.push(p.clone()),
                Err(e) => failed.push(msg!("control-write-failed", name = clean_text(&p.room), why = e.to_string())),
            },
            Plan::Left(p) => failed.push(msg!("volume-undo-room-moved", room = clean_text(&p.room))),
            Plan::Gone => failed.push(msg!("volume-undo-room-gone")),
        }
    }
    let partly = if done.is_empty() { msg!("volume-undo-partly-none") } else { msg!("volume-undo-partly", rooms = names(&done)) };
    finish(msg!("control-undone"), partly, msg!("control-undo-then"), &failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::coded::code_of;
    use crate::app::control;
    use crate::app::fakes::{FakeSpeaker, MemStore};

    fn room(name: &str) -> Player {
        Player { address: format!("192.0.2.{}", name.len()), uuid: format!("RINCON_{}", name.to_uppercase()), room: name.into() }
    }

    /// Kitchen (the room we talk to), Den (the lead) and Living, at 10, 20 and 30.
    fn trio() -> (FakeSpeaker, MemStore, [Player; 3]) {
        let rooms = [room("Kitchen"), room("Den"), room("Living")];
        let sp = FakeSpeaker::with_player(rooms[0].clone());
        sp.group_at(&rooms[1], &[(&rooms[0], 10), (&rooms[1], 20), (&rooms[2], 30)]);
        (sp, MemStore::default(), rooms)
    }

    fn levels_of(sp: &FakeSpeaker, rooms: &[Player; 3]) -> Vec<i64> {
        rooms.iter().map(|p| sp.volume_of(&p.uuid)).collect()
    }

    #[test]
    fn a_step_moves_one_room_up_and_down_and_stops_at_the_ends() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        assert_eq!(sp.state().volume, 12);
        step(&sp, &store, STEP).unwrap();
        assert_eq!(sp.state().volume, 12 + STEP);
        step(&sp, &store, -STEP).unwrap();
        step(&sp, &store, -STEP).unwrap();
        assert_eq!(sp.state().volume, 12 - STEP);
        // the bottom: one short of a full step still goes down to 0, and at 0 nothing is written
        sp.edit(|s| s.volume = 1);
        step(&sp, &store, -STEP).unwrap();
        assert_eq!(sp.state().volume, 0);
        let writes = sp.writes().iter().filter(|w| **w == Setting::Volume).count();
        let said = step(&sp, &store, -STEP).unwrap();
        assert!(said.contains("already 0"), "{said}");
        assert_eq!(sp.writes().iter().filter(|w| **w == Setting::Volume).count(), writes, "nothing was sent at the bottom");
        // the top
        sp.edit(|s| s.volume = 99);
        step(&sp, &store, STEP).unwrap();
        assert_eq!(sp.state().volume, 100);
        let writes = sp.writes().iter().filter(|w| **w == Setting::Volume).count();
        assert!(step(&sp, &store, STEP).unwrap().contains("already 100"));
        assert_eq!(sp.writes().iter().filter(|w| **w == Setting::Volume).count(), writes, "nothing was sent at the top");
    }

    #[test]
    fn a_step_in_a_group_moves_the_whole_group_and_keeps_the_balance() {
        let (sp, store, rooms) = trio();
        step(&sp, &store, 10).unwrap();
        assert_eq!(sp.group_log(), ["snapshot RINCON_DEN", "set RINCON_DEN 30"], "the group was at 20");
        assert_eq!(levels_of(&sp, &rooms), [15, 30, 45]);
    }

    #[test]
    fn a_step_that_cannot_read_the_volume_changes_nothing_and_leaves_no_undo_step() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.fail_reads(true);
        assert!(step(&sp, &store, STEP).is_err());
        sp.fail_reads(false);
        assert_eq!(sp.state().volume, 12);
        assert_eq!(code_of(&*control::undo(&sp, &store).unwrap_err()), Code::NothingToUndo);
    }

    #[test]
    fn the_group_is_found_from_a_room_that_does_not_lead_it() {
        let (sp, _, rooms) = trio();
        let g = group_of(&sp).unwrap();
        assert_eq!(g.lead, rooms[1]);
        assert_eq!(g.rooms.len(), 3);
    }

    #[test]
    fn a_group_change_goes_to_the_lead_only_and_takes_a_snapshot_first() {
        let (sp, store, rooms) = trio();
        let said = set(&sp, &store, 40, Way::Group, true).unwrap();
        assert_eq!(sp.group_log(), ["snapshot RINCON_DEN", "set RINCON_DEN 40"], "the lead, never the room we asked");
        assert!(said.contains("40") && said.contains("Kitchen, Den and Living"), "{said}");
        assert_eq!(levels_of(&sp, &rooms), [20, 40, 60], "10, 20 and 30 doubled: the balance is kept");
    }

    #[test]
    fn every_group_change_takes_its_own_snapshot() {
        let (sp, store, rooms) = trio();
        set(&sp, &store, 40, Way::Group, true).unwrap();
        sp.set_room_volume(&rooms[2], 10).unwrap(); // someone moves Living by hand: the next change starts from there
        set(&sp, &store, 20, Way::Group, false).unwrap();
        assert_eq!(sp.group_log().iter().filter(|c| c.starts_with("snapshot")).count(), 2);
        assert_eq!(levels_of(&sp, &rooms), [17, 34, 9], "20, 40 and 10 scaled to a group of 20; a stale snapshot would give 10, 20 and 30");
    }

    #[test]
    fn room_only_moves_this_room_and_never_asks_for_the_group() {
        let (sp, store, rooms) = trio();
        set(&sp, &store, 15, Way::RoomOnly, true).unwrap();
        assert!(sp.group_log().is_empty());
        assert_eq!(levels_of(&sp, &rooms), [15, 20, 30]);
    }

    #[test]
    fn level_all_puts_every_room_at_the_same_volume() {
        let (sp, store, rooms) = trio();
        let said = set(&sp, &store, 25, Way::LevelAll, true).unwrap();
        assert_eq!(levels_of(&sp, &rooms), [25, 25, 25]);
        assert!(sp.group_log().is_empty(), "rooms are set one by one, not as a group");
        assert!(said.contains("25"), "{said}");
    }

    #[test]
    fn level_all_that_misses_a_room_says_which_and_what_to_do() {
        let (sp, store, rooms) = trio();
        sp.fail_volume_of(&rooms[2].uuid);
        let e = set(&sp, &store, 25, Way::LevelAll, true).unwrap_err();
        assert_eq!(code_of(&*e), Code::PartlyDone);
        let text = e.to_string();
        assert!(text.contains("Living") && text.contains("undo"), "{text}");
        assert_eq!(levels_of(&sp, &rooms), [25, 25, 30], "the others were still set");
    }

    #[test]
    fn a_room_on_its_own_does_what_it_always_did() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let alone = set(&sp, &store, 30, Way::Group, true).unwrap();
        let plain = control::change(&FakeSpeaker::new(), &MemStore::default(), Setting::Volume, Value::Level(30), true).unwrap();
        assert_eq!(alone, plain);
        assert_eq!(sp.state().volume, 30);
        assert!(sp.group_log().is_empty());
        set(&sp, &store, 31, Way::LevelAll, true).unwrap();
        assert_eq!(sp.state().volume, 31, "level all on a room alone is just that room");
        assert!(sp.group_log().is_empty());
        control::undo(&sp, &store).unwrap();
        assert_eq!(sp.state().volume, 30, "undo is the sound from before the last change, as ever");
    }

    #[test]
    fn a_room_that_cannot_tell_if_it_is_grouped_is_treated_as_alone() {
        let (sp, store, rooms) = trio();
        sp.fail_group_check(true);
        set(&sp, &store, 40, Way::Group, true).unwrap();
        assert_eq!(levels_of(&sp, &rooms), [40, 20, 30]);
        assert!(sp.group_log().is_empty());
    }

    #[test]
    fn undo_puts_every_room_of_the_group_back() {
        let (sp, store, rooms) = trio();
        set(&sp, &store, 40, Way::Group, true).unwrap();
        assert_eq!(levels_of(&sp, &rooms), [20, 40, 60]);
        control::undo(&sp, &store).unwrap();
        assert_eq!(levels_of(&sp, &rooms), [10, 20, 30]);
        set(&sp, &store, 25, Way::LevelAll, true).unwrap();
        control::undo(&sp, &store).unwrap();
        assert_eq!(levels_of(&sp, &rooms), [10, 20, 30], "level all undoes too");
    }

    #[test]
    fn a_burst_keeps_the_volumes_from_before_the_first_change() {
        let (sp, store, rooms) = trio();
        set(&sp, &store, 40, Way::Group, true).unwrap();
        set(&sp, &store, 50, Way::Group, false).unwrap(); // the slider is still moving
        control::undo(&sp, &store).unwrap();
        assert_eq!(levels_of(&sp, &rooms), [10, 20, 30]);
    }

    #[test]
    fn a_later_single_room_change_replaces_the_group_step() {
        let (sp, store, rooms) = trio();
        set(&sp, &store, 40, Way::Group, true).unwrap();
        control::change_text(&sp, &store, "bass", "3", true).unwrap();
        control::undo(&sp, &store).unwrap();
        assert_eq!(sp.state().bass, 1, "the last change is what undo puts back");
        assert_eq!(levels_of(&sp, &rooms), [20, 40, 60], "not the group: that step is gone");
    }

    #[test]
    fn a_group_change_replaces_an_older_sound_step() {
        let (sp, store, rooms) = trio();
        control::change_text(&sp, &store, "bass", "3", true).unwrap();
        set(&sp, &store, 40, Way::Group, true).unwrap();
        control::undo(&sp, &store).unwrap();
        assert_eq!(sp.state().bass, 3, "the bass change is not the last one");
        assert_eq!(levels_of(&sp, &rooms), [10, 20, 30]);
    }

    #[test]
    fn undo_says_which_room_it_could_not_put_back() {
        let (sp, store, rooms) = trio();
        set(&sp, &store, 40, Way::Group, true).unwrap();
        sp.fail_volume_of(&rooms[2].uuid);
        let e = control::undo(&sp, &store).unwrap_err();
        assert_eq!(code_of(&*e), Code::PartlyDone);
        assert!(e.to_string().contains("Living"), "{e}");
        assert_eq!(levels_of(&sp, &rooms), [10, 20, 60]);
    }

    #[test]
    fn a_room_that_left_the_group_is_left_alone_by_undo() {
        let (sp, store, rooms) = trio();
        set(&sp, &store, 40, Way::Group, true).unwrap();
        sp.set_layout_rooms(vec![rooms[0].clone(), rooms[1].clone()]);
        let e = control::undo(&sp, &store).unwrap_err();
        assert!(e.to_string().contains("isn't in the house"), "{e}");
        assert_eq!(levels_of(&sp, &rooms), [10, 20, 60]);
    }

    #[test]
    fn a_room_in_another_group_or_alone_is_left_alone_by_undo() {
        let (sp, store, rooms) = trio();
        set(&sp, &store, 40, Way::Group, true).unwrap();
        // Living is still in the house but plays with Kitchen's lead no more: alone
        sp.join_room(&rooms[2], &rooms[2].uuid).unwrap();
        assert_eq!(sp.coordinator_of(&rooms[2].uuid).unwrap(), rooms[2].uuid);
        let e = control::undo(&sp, &store).unwrap_err();
        assert_eq!(code_of(&*e), Code::PartlyDone);
        assert!(e.to_string().contains("Living") && e.to_string().contains("isn't in the group any more"), "{e}");
        assert_eq!(levels_of(&sp, &rooms), [10, 20, 60], "Kitchen and Den are back, Living stays where it is");
    }

    #[test]
    fn a_room_set_when_the_group_cannot_be_seen_leaves_no_stale_step() {
        let (sp, store, rooms) = trio();
        set(&sp, &store, 40, Way::Group, true).unwrap();
        sp.fail_group_check(true);
        set_room(&sp, &store, &rooms[2], 5, true).unwrap();
        sp.fail_group_check(false);
        let e = control::undo(&sp, &store).unwrap_err();
        assert_eq!(code_of(&*e), Code::NothingToUndo, "the group step is not the last change any more");
        assert_eq!(levels_of(&sp, &rooms), [20, 40, 5]);
    }

    #[test]
    fn undo_writes_nothing_when_the_layout_cannot_be_read() {
        let (sp, store, rooms) = trio();
        set(&sp, &store, 40, Way::Group, true).unwrap();
        sp.no_layout();
        let e = control::undo(&sp, &store).unwrap_err();
        assert!(e.to_string().contains("were not put back") && e.to_string().contains("run sonostune undo again"), "{e}");
        assert_eq!(levels_of(&sp, &rooms), [20, 40, 60]);
    }

    #[test]
    fn a_write_that_fails_partway_says_who_was_put_back_and_who_was_not() {
        let (sp, store, rooms) = trio();
        set(&sp, &store, 40, Way::Group, true).unwrap();
        sp.fail_volume_of(&rooms[2].uuid);
        let e = control::undo(&sp, &store).unwrap_err();
        assert_eq!(code_of(&*e), Code::PartlyDone);
        let text = e.to_string();
        assert!(text.contains("put back: Kitchen and Den") && text.contains("Living"), "{text}");
        assert!(!text.contains("no volumes were put back"), "{text}");
        assert_eq!(levels_of(&sp, &rooms), [10, 20, 60]);
    }

    #[test]
    fn a_level_all_that_sets_no_room_keeps_the_step_before_it() {
        let (sp, store, rooms) = trio();
        control::change_text(&sp, &store, "bass", "3", true).unwrap();
        for p in &rooms {
            sp.fail_volume_of(&p.uuid);
        }
        let e = set(&sp, &store, 25, Way::LevelAll, true).unwrap_err();
        assert_eq!(code_of(&*e), Code::PartlyDone);
        assert_eq!(levels_of(&sp, &rooms), [10, 20, 30]);
        control::undo(&sp, &store).unwrap();
        assert_eq!(sp.state().bass, 1, "nothing changed, so the bass step is still the last change");
    }

    #[test]
    fn undo_touches_nothing_when_it_cannot_tell_who_leads() {
        let (sp, store, rooms) = trio();
        set(&sp, &store, 40, Way::Group, true).unwrap();
        sp.fail_coordinator(true);
        let e = control::undo(&sp, &store).unwrap_err();
        assert!(e.to_string().contains("Try again"), "{e}");
        assert_eq!(levels_of(&sp, &rooms), [20, 40, 60], "no room was touched");
        sp.fail_coordinator(false);
        control::undo(&sp, &store).unwrap();
        assert_eq!(levels_of(&sp, &rooms), [10, 20, 30], "the step is still there for the next try");
    }

    #[test]
    fn undo_touches_nothing_when_this_room_joined_another_group_with_a_former_mate() {
        let (sp, store, rooms) = trio();
        set(&sp, &store, 40, Way::Group, true).unwrap();
        // Kitchen now plays with Living (who leads itself), not with Den
        sp.join(&rooms[2].uuid).unwrap();
        let e = control::undo(&sp, &store).unwrap_err();
        assert!(e.to_string().contains("Kitchen") && e.to_string().contains("no volumes were put back"), "{e}");
        assert_eq!(levels_of(&sp, &rooms), [20, 40, 60], "not even Living, a former mate, was set");
    }

    #[test]
    fn a_failed_group_change_keeps_the_step_before_it() {
        let (sp, store, rooms) = trio();
        control::change_text(&sp, &store, "bass", "3", true).unwrap();
        sp.fail_group_volume(true);
        assert!(set(&sp, &store, 40, Way::Group, true).is_err());
        sp.fail_group_volume(false);
        control::undo(&sp, &store).unwrap();
        assert_eq!(sp.state().bass, 1, "the bass step is still the last change that happened");
        assert_eq!(levels_of(&sp, &rooms), [10, 20, 30]);
    }

    #[test]
    fn a_failed_group_change_says_so_and_leaves_the_rooms() {
        let (sp, store, rooms) = trio();
        sp.fail_group_volume(true);
        assert!(set(&sp, &store, 40, Way::Group, true).is_err());
        assert_eq!(levels_of(&sp, &rooms), [10, 20, 30]);
    }

    #[test]
    fn no_step_when_a_level_could_not_be_read() {
        let (sp, store, rooms) = trio();
        set(&sp, &store, 40, Way::Group, true).unwrap();
        sp.fail_reads(true);
        // the volumes can't be kept, so the old step must not stay: it would undo more than the last change
        set(&sp, &store, 50, Way::Group, true).unwrap();
        sp.fail_reads(false);
        assert_eq!(levels_of(&sp, &rooms), [25, 50, 75], "the change itself still went through");
        let e = control::undo(&sp, &store).unwrap_err();
        assert_eq!(code_of(&*e), Code::NothingToUndo);
    }

    #[test]
    fn one_room_of_the_group_can_be_set_from_another() {
        let (sp, store, rooms) = trio();
        let said = set_room(&sp, &store, &rooms[2], 5, true).unwrap();
        assert!(said.contains("Living") && said.contains('5'), "{said}");
        assert_eq!(levels_of(&sp, &rooms), [10, 20, 5]);
        control::undo(&sp, &store).unwrap();
        assert_eq!(levels_of(&sp, &rooms), [10, 20, 30]);
        set_room(&sp, &store, &rooms[0], 7, true).unwrap();
        assert_eq!(levels_of(&sp, &rooms), [7, 20, 30], "this room's own is the plain change");
    }

    #[test]
    fn levels_read_the_group_and_every_room() {
        let (sp, _, rooms) = trio();
        let l = levels(&sp).unwrap();
        assert_eq!(l.group, 20);
        assert_eq!(l.rooms.iter().map(|(p, v)| (p.room.clone(), *v)).collect::<Vec<_>>(), [("Kitchen".into(), 10), ("Den".into(), 20), ("Living".into(), 30)]);
        let alone = FakeSpeaker::new();
        assert!(levels(&alone).is_none(), "{rooms:?}");
    }
}
