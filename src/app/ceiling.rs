//! A volume ceiling per room: the most a room's volume may be while sonostune runs. A look at the room reads its
//! volume, and when it is above the ceiling it is lowered. The ceiling only ever lowers a volume: it never raises one,
//! only ever sets a volume to the ceiling itself (and only when it read a volume above it), and taking it away sends
//! nothing to the speaker. Rooms in a group each keep their own ceiling.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::auto::{Wake, FAST};
use super::lease::{Lease, Lent};
use super::ports::{locked_change, Speaker, Store};
use super::recover::Told;
use crate::domain::ceiling::{self, Ceiling};
use crate::domain::now::clean_text;
use crate::domain::{Player, Setting, Sound, Value};
use crate::i18n::{list_and, msg};
use crate::R;

/// What a person types to keep the ceilings: with no window open, this keeps running and holds them.
const WATCH: &str = "sonostune ceiling watch";

/// The name of the lock that keeps two programs from changing the ceilings at the same moment.
const LIST: &str = "ceilings";

/// Who is asking, so the message says the right way to keep the ceiling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Via {
    /// The command line: keeping it means leaving `sonostune ceiling watch` (or auto) running.
    Terminal,
    /// The window: it keeps the ceiling while it is open, or the background service runs.
    Window,
    /// The phone: only while the app is open, there is no background service.
    Phone,
}

/// Set the ceiling of the room `sp` talks to, or take it away with None. Nothing is sent to the speaker, so taking
/// it away changes nothing there, and a volume above a new ceiling comes down when sonostune looks next.
pub fn set(sp: &dyn Speaker, store: &dyn Store, level: Option<i64>, via: Via) -> R<String> {
    let me = sp.player();
    let room = clean_text(&me.room);
    // a ceiling is kept by lowering the volume, which a fixed volume ignores: nothing is saved
    if level.is_some() && sp.has_fixed_volume() == Some(true) {
        return Err(Box::new(VolumeFixed { room: room.clone() }));
    }
    // read, changed and written under the file's lock, so that two programs never write over each other's change
    let had = locked_change(store, LIST, || {
        let kept = store.load_ceilings()?;
        // a ceiling that would not fit is said, never dropped after "ceiling set"
        if level.is_some() && ceiling::full_for(&kept, &me.uuid) {
            return Err(msg!("ceiling-too-many", room = room.as_str(), max = (ceiling::MAX_KEPT as i64), list_command = "sonostune ceiling", command = "sonostune ceiling off").into());
        }
        let had = ceiling::of(&kept, &me.uuid).is_some();
        store.save_ceilings(&ceiling::with(&kept, &me.uuid, &me.room, level))?;
        Ok(had)
    })?;
    Ok(match level {
        Some(level) => {
            let said = match via {
                Via::Terminal => msg!("ceiling-set", room = room.as_str(), level = level, command = WATCH, service = super::service::INSTALL),
                Via::Window => msg!("ceiling-set-window", room = room.as_str(), level = level),
                Via::Phone => msg!("ceiling-set-phone", room = room.as_str(), level = level),
            };
            match sp.room_volume(me).ok().filter(|v| *v > level) {
                Some(volume) => format!("{said} {}", msg!("ceiling-set-above", volume = volume, level = level)),
                None => said,
            }
        }
        None if had => msg!("ceiling-off", room = room.as_str()),
        None => msg!("ceiling-none-here", room = room.as_str()),
    })
}

/// The ceilings that are set, for every room.
pub fn all(store: &dyn Store) -> R<Vec<Ceiling>> {
    store.load_ceilings()
}

/// The ceilings in words, with how long they work.
pub fn show(store: &dyn Store) -> R<String> {
    let list = all(store)?;
    if list.is_empty() {
        return Ok(msg!("ceiling-none-set", command = "sonostune ceiling 40"));
    }
    let each: Vec<String> = list.iter().map(|c| msg!("ceiling-item", room = clean_text(&c.room), level = c.level)).collect();
    Ok(msg!("ceiling-list", list = list_and(&each), command = WATCH, service = super::service::INSTALL))
}

/// The ceiling kept for this room, on its own. A file that can't be read is an error that says what to do
/// (never "no ceiling"): what writes a volume under it must stop rather than guess.
pub fn standing(store: &dyn Store, uuid: &str) -> R<Option<i64>> {
    Ok(ceiling::of(&store.load_ceilings()?, uuid))
}

/// The ceiling that holds a volume a job writes on its way or puts back at its end: the one that stands now, so a ceiling set or
/// lowered while the job ran counts. A file that can't be read does not stop the put-back (that matters more, as for a note in
/// `recover`): the ceiling the job saw at its start (`seen`) holds then.
pub fn standing_or(store: &dyn Store, uuid: &str, seen: Option<i64>) -> Option<i64> {
    standing(store, uuid).unwrap_or(seen)
}

/// A sound that is about to be written, with the volume in it held under `limit`. Anything else is left alone.
pub fn cap_sound(sound: &mut Sound, limit: Option<i64>) {
    for (s, v) in sound.iter_mut() {
        if let (Setting::Volume, Value::Level(n)) = (*s, *v) {
            *v = Value::Level(ceiling::capped(n, limit));
        }
    }
}

/// A ceiling that can't be kept because the room's volume is fixed. Typed, so the loop says it once as it is.
#[derive(Debug)]
pub struct VolumeFixed {
    pub room: String,
}

impl std::fmt::Display for VolumeFixed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&msg!("ceiling-volume-fixed", room = self.room.as_str()))
    }
}

impl std::error::Error for VolumeFixed {}

/// Look at one room, and lower it to `limit` when it is above. The volume is set to the limit, not stepped down by what
/// we saw: two of us (the window and a `ceiling watch`) that both saw 60 must not both take 20 off. The worst case
/// is a person who turned it below the limit in the same few milliseconds, who gets the limit back, never less.
/// None when it was fine.
pub fn pull(sp: &dyn Speaker, room: &Player, limit: i64) -> R<Option<String>> {
    let was = sp.room_volume(room)?;
    if was <= limit {
        return Ok(None);
    }
    // a fixed volume ignores the change: say so instead of trying again at every look
    if sp.room_last_known_fixed(room) == Some(true) {
        return Err(Box::new(VolumeFixed { room: clean_text(&room.room) }));
    }
    sp.set_room_volume(room, limit)?;
    let name = clean_text(&room.room);
    if sp.room_volume(room)? > limit {
        return Err(msg!("ceiling-not-taken", room = name.as_str(), level = limit).into());
    }
    Ok(Some(msg!("ceiling-pulled", room = name.as_str(), from = was, to = limit)))
}

/// Keeps the ceilings, a look at a time, and says a trouble once while it lasts.
#[derive(Default)]
pub struct Guard {
    /// The troubles of the last look.
    troubles: Vec<String>,
}

impl Guard {
    /// One look at every room that has a ceiling. `rule` is the ceiling a rule sets for the room `sp` talks to
    /// while it is in charge; the lower of it and the room's own counts. Returns what to tell the person.
    pub fn look(&mut self, sp: &dyn Speaker, store: &dyn Store, rule: Option<i64>) -> Vec<String> {
        let me = sp.player();
        let mut troubles: Vec<String> = Vec::new();
        let kept = store.load_ceilings().unwrap_or_else(|e| {
            troubles.push(e.to_string());
            Vec::new()
        });
        let mut limits: Vec<(Player, i64)> = Vec::new();
        if let Some(own) = ceiling::lowest(ceiling::of(&kept, &me.uuid), rule) {
            limits.push((me.clone(), own));
        }
        let others: Vec<&Ceiling> = kept.iter().filter(|c| c.uuid != me.uuid).collect();
        if !others.is_empty() {
            match sp.layout_rooms() {
                Ok(rooms) => {
                    for c in others {
                        match rooms.iter().find(|p| p.uuid == c.uuid) {
                            Some(p) => limits.push((p.clone(), c.level)),
                            None => troubles.push(msg!("ceiling-room-missing", room = clean_text(&c.room))),
                        }
                    }
                }
                Err(_) => troubles.push(msg!("ceiling-cant-see-rooms")),
            }
        }
        let mut news: Vec<String> = Vec::new();
        for (room, limit) in limits {
            match pull(sp, &room, limit) {
                Ok(Some(said)) => news.push(said),
                Ok(None) => {}
                // said as it is, and once while it lasts, not wrapped in "could not check it"
                Err(e) if e.downcast_ref::<VolumeFixed>().is_some() => troubles.push(e.to_string()),
                Err(e) => troubles.push(msg!("ceiling-cant-check", room = clean_text(&room.room), why = e.to_string())),
            }
        }
        news.extend(troubles.iter().filter(|t| !self.troubles.contains(t)).cloned());
        self.troubles = troubles;
        news
    }
}

/// Keep the ceilings until `stop` is set, saying what happens. Nothing is changed on the speaker except a volume
/// that is above its ceiling, so there is nothing to put back on the way out. With a `lease` the room is let go of
/// for a job that asks for it (a fade, an announcement), and nothing is looked at meanwhile.
pub fn run(sp: &dyn Speaker, store: &dyn Store, stop: &AtomicBool, tick: Duration, wake: &mut dyn Wake, lease: Option<&Lease>, say: &mut dyn FnMut(Told)) {
    let mut guard = Guard::default();
    let mut dead_job = super::lease::DeadJob::default();
    let (mut notice, mut last) = (true, None::<Instant>);
    while !stop.load(Ordering::SeqCst) {
        match lease.map(|l| l.make_room(stop)) {
            Some(Lent::Back) => {
                // a job that died while it had the room left a note of its own: it is put back first
                dead_job.look(sp, store, true, say);
                notice = true;
            }
            Some(Lent::Lost) => return,
            _ => {}
        }
        dead_job.look(sp, store, false, say);
        if notice || last.is_none_or(|t| t.elapsed() >= wake.every(FAST)) {
            last = Some(Instant::now());
            for m in guard.look(sp, store, None) {
                say(Told::News(m));
            }
        }
        if let Some(n) = wake.note() {
            say(Told::News(n));
        }
        notice = wake.wait(tick);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeSpeaker, MemStore};
    use std::sync::atomic::AtomicUsize;

    fn room(name: &str) -> Player {
        Player { address: "192.0.2.9".into(), uuid: format!("RINCON_{}", name.to_uppercase()), room: name.into() }
    }

    /// Kitchen (the room we talk to), Den (the lead) and Living, at 10, 20 and 30.
    fn trio() -> (FakeSpeaker, MemStore, [Player; 3]) {
        let rooms = [room("Kitchen"), room("Den"), room("Living")];
        let sp = FakeSpeaker::with_player(rooms[0].clone());
        sp.group_at(&rooms[1], &[(&rooms[0], 10), (&rooms[1], 20), (&rooms[2], 30)]);
        (sp, MemStore::default(), rooms)
    }

    fn levels(sp: &FakeSpeaker, rooms: &[Player; 3]) -> Vec<i64> {
        rooms.iter().map(|p| sp.volume_of(&p.uuid)).collect()
    }

    #[test]
    fn a_ceiling_is_kept_and_says_it_works_only_while_sonostune_runs() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.volume = 20);
        let said = set(&sp, &store, Some(40), Via::Terminal).unwrap();
        assert!(said.contains("40") && said.contains("while sonostune is running") && said.contains("sonostune ceiling watch"), "{said}");
        assert!(!said.contains("comes down"), "20 is under 40: {said}");
        assert_eq!(standing(&store, &sp.player().uuid).unwrap(), Some(40));
        assert!(sp.writes().is_empty(), "setting a ceiling sends nothing to the speaker");
    }

    #[test]
    fn a_fixed_volume_refuses_a_ceiling_and_keeps_none() {
        let (sp, store) = (FakeSpeaker::new().with_fixed_volume(), MemStore::default());
        let e = set(&sp, &store, Some(40), Via::Terminal).unwrap_err().to_string();
        assert!(e.contains("volume of Fake Room is fixed") && e.contains("Sonos app") && e.contains("try again"), "{e}");
        assert_eq!(standing(&store, &sp.player().uuid).unwrap(), None, "nothing was saved");
        assert!(sp.writes().is_empty());
        // taking a ceiling away is still allowed: a ceiling from before the volume was fixed can go
        assert!(set(&sp, &store, None, Via::Terminal).is_ok());
    }

    #[test]
    fn the_loop_says_a_fixed_room_once_as_it_is_and_not_as_a_check_that_failed() {
        let (sp, store, rooms) = trio();
        store.save_ceilings(&ceiling::with(&[], &rooms[1].uuid, &rooms[1].room, Some(10))).unwrap();
        sp.fix_volume_of(&rooms[1].uuid);
        let mut guard = Guard::default();
        let first = guard.look(&sp, &store, None);
        assert_eq!(first.len(), 1, "{first:?}");
        assert!(first[0].contains("volume of Den is fixed") && !first[0].contains("Couldn't") && !first[0].contains("check"), "{first:?}");
        assert!(guard.look(&sp, &store, None).is_empty(), "not said again while it lasts");
        assert!(sp.writes().is_empty() && levels(&sp, &rooms) == [10, 20, 30]);
    }

    #[test]
    fn a_ceiling_left_on_a_fixed_room_says_so_and_sends_nothing() {
        let (sp, _, rooms) = trio();
        sp.fix_volume_of(&rooms[1].uuid);
        let e = pull(&sp, &rooms[1], 10).unwrap_err().to_string();
        assert!(e.contains("volume of Den is fixed"), "{e}");
        assert_eq!(levels(&sp, &rooms), [10, 20, 30]);
        assert!(sp.writes().is_empty());
        // a room that is not fixed is pulled down as before
        assert!(pull(&sp, &rooms[2], 10).unwrap().is_some());
    }

    #[test]
    fn a_ceiling_under_the_volume_says_it_will_come_down_and_sends_nothing_yet() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.volume = 55);
        let said = set(&sp, &store, Some(40), Via::Terminal).unwrap();
        assert!(said.contains("55") && said.contains("comes down to 40"), "{said}");
        assert_eq!(sp.state().volume, 55);
        assert!(sp.writes().is_empty());
    }

    #[test]
    fn turning_it_off_changes_nothing_on_the_speaker() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.volume = 55);
        set(&sp, &store, Some(40), Via::Terminal).unwrap();
        let said = set(&sp, &store, None, Via::Terminal).unwrap();
        assert!(said.contains("off") && said.contains("as it is"), "{said}");
        assert_eq!((sp.state().volume, standing(&store, &sp.player().uuid).unwrap()), (55, None));
        assert!(sp.writes().is_empty() && sp.step_log().is_empty());
        let again = set(&sp, &store, None, Via::Terminal).unwrap();
        assert!(again.contains("had no ceiling"), "{again}");
        assert!(Guard::default().look(&sp, &store, None).is_empty());
        assert_eq!(sp.state().volume, 55, "no ceiling, no pulling");
    }

    #[test]
    fn a_ceiling_changed_by_another_program_between_the_read_and_the_write_is_not_lost() {
        let (sp, store, rooms) = trio();
        let held = match store.lock_raw(LIST).unwrap() {
            crate::app::ports::LockOutcome::Got(lock) => lock,
            _ => panic!("the lock should be free"),
        };
        std::thread::scope(|s| {
            let ours = s.spawn(|| set(&sp, &store, Some(15), Via::Terminal).unwrap());
            std::thread::sleep(Duration::from_millis(150));
            store.save_ceilings(&ceiling::with(&[], &rooms[2].uuid, &rooms[2].room, Some(25))).unwrap();
            drop(held);
            ours.join().unwrap();
        });
        assert_eq!(standing(&store, &rooms[0].uuid).unwrap(), Some(15));
        assert_eq!(standing(&store, &rooms[2].uuid).unwrap(), Some(25), "the other program's ceiling is kept");
    }

    #[test]
    fn a_ceiling_that_cannot_get_the_lock_is_not_saved() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        store.fail_locks.store(true, Ordering::SeqCst);
        assert!(set(&sp, &store, Some(40), Via::Terminal).is_err());
        assert!(store.load_ceilings().unwrap().is_empty());
    }

    #[test]
    fn a_ceiling_is_refused_when_the_file_cannot_be_read_so_nothing_is_overwritten() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        store.fail_ceiling_loads.store(true, Ordering::SeqCst);
        assert!(set(&sp, &store, Some(40), Via::Terminal).unwrap_err().to_string().contains("ceilings.txt"));
        assert!(show(&store).is_err());
    }

    #[test]
    fn a_speaker_that_gets_louder_by_itself_is_pulled_back_every_time() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.volume = 30);
        set(&sp, &store, Some(40), Via::Terminal).unwrap();
        let mut guard = Guard::default();
        assert!(guard.look(&sp, &store, None).is_empty(), "under the ceiling: left alone");
        assert_eq!(sp.state().volume, 30);
        for loud in [41, 75, 100] {
            sp.edit(|s| s.volume = loud);
            let said = guard.look(&sp, &store, None);
            assert_eq!(sp.state().volume, 40, "from {loud}");
            assert_eq!(said.len(), 1);
            assert!(said[0].contains(&loud.to_string()) && said[0].contains("40"), "{said:?}");
        }
        assert!(guard.look(&sp, &store, None).is_empty(), "at the ceiling is fine");
        assert_eq!(sp.state().volume, 40);
    }

    #[test]
    fn it_never_raises_a_volume_and_only_ever_sets_the_ceiling() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.volume = 10);
        set(&sp, &store, Some(40), Via::Terminal).unwrap();
        let mut guard = Guard::default();
        for quiet in [0, 1, 10, 39, 40] {
            sp.edit(|s| s.volume = quiet);
            guard.look(&sp, &store, None);
            assert_eq!(sp.state().volume, quiet, "{quiet} is under or at the ceiling");
        }
        assert!(sp.writes().is_empty(), "nothing was sent for a volume under or at the ceiling");
        sp.edit(|s| s.volume = 60);
        guard.look(&sp, &store, None);
        assert_eq!(sp.values_written(Setting::Volume), [Value::Level(40)], "one set, to the ceiling and nothing else");
        assert!(sp.writes().iter().all(|w| *w == Setting::Volume), "only the volume was touched");
    }

    #[test]
    fn a_volume_that_changes_between_the_read_and_the_write_ends_at_the_ceiling_not_below_it() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        set(&sp, &store, Some(40), Via::Terminal).unwrap();
        // two guards on one room: both read 60, the other one gets there first and the volume is 40 when we write
        sp.edit(|s| s.volume = 60);
        sp.change_after_next_read(40);
        Guard::default().look(&sp, &store, None);
        assert_eq!(sp.state().volume, 40, "never 20");
        // a person turns it down at the same moment: the worst case is the ceiling, never less
        sp.edit(|s| s.volume = 60);
        sp.change_after_next_read(25);
        Guard::default().look(&sp, &store, None);
        assert_eq!(sp.state().volume, 40);
        // and two guards one after the other leave it where the first one put it
        sp.edit(|s| s.volume = 90);
        let (a, b) = (Guard::default().look(&sp, &store, None), Guard::default().look(&sp, &store, None));
        assert_eq!((a.len(), b.len(), sp.state().volume), (1, 0, 40));
    }

    #[test]
    fn a_ceiling_for_a_room_past_the_limit_is_refused_and_says_what_to_do() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let full: Vec<crate::domain::ceiling::Ceiling> = (0..crate::domain::ceiling::MAX_KEPT).map(|i| crate::domain::ceiling::Ceiling { uuid: format!("RINCON_{i}"), room: "R".into(), level: 10 }).collect();
        store.save_ceilings(&full).unwrap();
        let e = set(&sp, &store, Some(30), Via::Terminal).unwrap_err().to_string();
        assert!(e.contains("No ceiling was set") && e.contains("64") && e.contains("sonostune ceiling off"), "{e}");
        assert_eq!(store.load_ceilings().unwrap(), full, "the list is as it was");
        // "off" is never refused
        set(&FakeSpeaker::new(), &store, None, Via::Terminal).unwrap();
    }

    #[test]
    fn each_room_of_a_group_keeps_its_own_ceiling() {
        let (sp, store, rooms) = trio();
        let for_room = |p: &Player, level| {
            let list = ceiling::with(&store.load_ceilings().unwrap(), &p.uuid, &p.room, Some(level));
            store.save_ceilings(&list).unwrap();
        };
        for_room(&rooms[0], 15);
        for_room(&rooms[2], 25);
        // the group is turned up from the Sonos app: every room by the same factor
        sp.set_room_volume(&rooms[0], 30).unwrap();
        sp.set_room_volume(&rooms[1], 40).unwrap();
        sp.set_room_volume(&rooms[2], 60).unwrap();
        let said = Guard::default().look(&sp, &store, None);
        assert_eq!(levels(&sp, &rooms), [15, 40, 25], "Den has no ceiling and keeps its volume");
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(said.iter().any(|s| s.contains("Kitchen")) && said.iter().any(|s| s.contains("Living")), "{said:?}");
    }

    #[test]
    fn a_room_that_cannot_be_found_or_read_is_said_once_and_the_others_are_still_kept() {
        let (sp, store, rooms) = trio();
        let list = ceiling::with(&ceiling::with(&ceiling::with(&[], &rooms[0].uuid, "Kitchen", Some(15)), &rooms[2].uuid, "Living", Some(25)), "RINCON_GONE", "Attic", Some(20));
        store.save_ceilings(&list).unwrap();
        sp.set_room_volume(&rooms[0], 50).unwrap();
        sp.set_room_volume(&rooms[2], 50).unwrap();
        sp.fail_volume_of(&rooms[2].uuid); // setting Living fails; reading it does not
        let mut guard = Guard::default();
        let first = guard.look(&sp, &store, None);
        assert_eq!(sp.volume_of(&rooms[0].uuid), 15, "Kitchen was kept");
        assert!(first.iter().any(|s| s.contains("Attic")), "{first:?}");
        assert!(first.iter().any(|s| s.contains("Living")), "{first:?}");
        sp.set_room_volume(&rooms[0], 50).unwrap();
        let second = guard.look(&sp, &store, None);
        assert_eq!(second.len(), 1, "only the new pull, the same trouble is not said again: {second:?}");
        assert_eq!(sp.volume_of(&rooms[0].uuid), 15);
    }

    #[test]
    fn a_ceiling_file_that_cannot_be_read_is_said_once_and_a_rule_ceiling_still_holds() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        store.fail_ceiling_loads.store(true, Ordering::SeqCst);
        sp.edit(|s| s.volume = 80);
        let mut guard = Guard::default();
        let first = guard.look(&sp, &store, Some(30));
        assert_eq!(sp.state().volume, 30, "the rule's ceiling holds without the file");
        assert!(first.iter().any(|s| s.contains("ceilings.txt")), "{first:?}");
        sp.edit(|s| s.volume = 80);
        assert_eq!(guard.look(&sp, &store, Some(30)).len(), 1, "only the pull is news the second time");
    }

    #[test]
    fn the_lower_of_the_room_ceiling_and_the_rule_ceiling_counts() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        set(&sp, &store, Some(40), Via::Terminal).unwrap();
        for (rule, want) in [(Some(30), 30), (Some(60), 40), (None, 40)] {
            sp.edit(|s| s.volume = 90);
            Guard::default().look(&sp, &store, rule);
            assert_eq!(sp.state().volume, want, "{rule:?}");
        }
    }

    #[test]
    fn a_speaker_that_does_not_come_down_is_said_with_what_to_do() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.volume = 90);
        set(&sp, &store, Some(40), Via::Terminal).unwrap();
        sp.fail_volume_of(&sp.player().uuid.clone());
        let said = Guard::default().look(&sp, &store, None);
        assert_eq!(sp.state().volume, 90);
        assert!(said.iter().any(|s| s.contains("Couldn't keep the ceiling")), "{said:?}");
    }

    #[test]
    fn the_loop_keeps_looking_until_stopped_and_stopping_changes_nothing() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.volume = 90);
        set(&sp, &store, Some(40), Via::Terminal).unwrap();
        let stop = AtomicBool::new(false);
        let looks = AtomicUsize::new(0);
        let mut told: Vec<String> = Vec::new();
        run(&sp, &store, &stop, Duration::from_millis(1), &mut crate::app::fakes::FakeWake::default(), None, &mut |m| {
            told.push(m.text().to_string());
            // the speaker gets louder by itself again, then we stop
            if looks.fetch_add(1, Ordering::SeqCst) == 0 {
                sp.edit(|s| s.volume = 70);
            } else {
                stop.store(true, Ordering::SeqCst);
            }
        });
        assert_eq!(told.len(), 2, "{told:?}");
        assert_eq!(sp.state().volume, 40, "the pull is the only change, and it stays after the loop ends");
    }

    #[test]
    fn a_sound_about_to_be_written_is_held_under_the_ceiling_and_nothing_else_changes() {
        let mut sound: Sound = vec![(Setting::Volume, Value::Level(70)), (Setting::Sub, Value::Level(70)), (Setting::Night, Value::On(true))];
        cap_sound(&mut sound, Some(40));
        assert_eq!(sound, [(Setting::Volume, Value::Level(40)), (Setting::Sub, Value::Level(70)), (Setting::Night, Value::On(true))]);
        let mut quiet: Sound = vec![(Setting::Volume, Value::Level(12))];
        cap_sound(&mut quiet, Some(40));
        assert_eq!(quiet, [(Setting::Volume, Value::Level(12))], "never raised");
        cap_sound(&mut quiet, None);
        assert_eq!(quiet, [(Setting::Volume, Value::Level(12))]);
    }

    #[test]
    fn the_list_says_each_room_and_that_it_works_while_sonostune_runs() {
        let store = MemStore::default();
        assert!(show(&store).unwrap().contains("sonostune ceiling 40"));
        let list = ceiling::with(&ceiling::with(&[], "RINCON_1", "Kids", Some(25)), "RINCON_2", "Den", Some(50));
        store.save_ceilings(&list).unwrap();
        let said = show(&store).unwrap();
        assert!(said.contains("Kids at 25") && said.contains("Den at 50") && said.contains("while sonostune is running"), "{said}");
    }

    #[test]
    fn a_ceiling_file_that_cannot_be_read_is_an_error_and_never_no_ceiling() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        set(&sp, &store, Some(40), Via::Terminal).unwrap();
        assert_eq!(standing(&store, &sp.player().uuid).unwrap(), Some(40));
        store.fail_ceiling_loads.store(true, Ordering::SeqCst);
        let e = standing(&store, &sp.player().uuid).unwrap_err().to_string();
        assert!(e.contains("ceilings.txt"), "{e}");
    }

    #[test]
    fn the_phone_message_never_names_the_background_service() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let said = set(&sp, &store, Some(40), Via::Phone).unwrap();
        assert!(said.contains("while sonostune is open") && !said.contains("service") && !said.contains("sonostune ceiling watch"), "{said}");
    }

    #[test]
    fn the_window_message_does_not_send_the_person_to_the_terminal() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.volume = 55);
        let said = set(&sp, &store, Some(40), Via::Window).unwrap();
        assert!(said.contains("window is open") && !said.contains("sonostune ceiling watch"), "{said}");
        assert!(said.contains("comes down to 40"), "{said}");
    }
}
