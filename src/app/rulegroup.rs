//! What a rule does to groups: this room joins another room's group, or leads a group that other rooms join,
//! and the way back. Everything is worked out and checked before the speaker is asked to change anything, so a
//! rule that can't be put back is refused instead of started. The loop (app/auto.rs) keeps the note and decides
//! when to undo; this file only knows how.
//!
//! A group is only taken apart while it is still the one the rule made ([plan_group]): a room that someone
//! moved since is left where they put it.

use super::regroup::{self, Layout};
use super::retry::retry;
use super::ports::{job_slot, Speaker, Store};
use crate::domain::auto::{Action, Rule};
use crate::domain::note::{layout_intact, plan_group, GroupJob, GroupPlan, Job, Moved};
use crate::domain::now::clean_text;
use crate::domain::player::{find_room, Found};
use crate::domain::{Player, Setting, State, Value};
use crate::i18n::{list_and, list_comma, msg, sentence};

/// What a rule is going to change, found out before anything is changed.
pub struct Plan {
    /// What the note must say before the first change. `ours` is what the room is expected to read after it.
    pub job: GroupJob,
    how: How,
}

enum How {
    /// Join the group led by this room's unit id.
    Join { lead: String },
    /// Leave the group first when this room follows another, then bring these rooms in.
    Lead { leave: bool },
}

/// What a rule's grouping came to.
pub struct Ran {
    /// What was changed, as the speaker reads it now: none when nothing was.
    pub job: Option<GroupJob>,
    /// The rooms that did not join.
    pub failed: Vec<String>,
}

fn cant(rule: &Rule, why: String) -> String {
    msg!("auto-cant-group", rule = rule.says(), why = sentence(&why))
}

/// Look at the rooms and decide what the rule would do. None: the rooms play together as the rule wants already.
/// Err: a sentence that says what is wrong and what to do; nothing was changed.
pub fn prepare(sp: &dyn Speaker, rule: &Rule) -> Result<Option<Plan>, String> {
    let me = sp.player();
    let mine = clean_text(&me.room);
    let no_say = |rule: &Rule| cant(rule, msg!("regroup-cant-say", room = mine.as_str()));
    let rooms = sp.layout_rooms().map_err(|_| no_say(rule))?;
    let pool: Vec<Player> = rooms.iter().filter(|p| p.uuid != me.uuid && !p.room.trim().eq_ignore_ascii_case(me.room.trim())).cloned().collect();
    let coord = |uuid: &str| sp.coordinator_of(uuid).map_err(|_| no_say(rule));
    let find = |name: &str| -> Result<Player, String> {
        if name.trim().eq_ignore_ascii_case(me.room.trim()) {
            return Err(cant(rule, msg!("auto-group-itself", room = mine.as_str())));
        }
        match find_room(&pool, name) {
            Found::One(p) => Ok(p.clone()),
            Found::Several(_) => Err(cant(rule, msg!("auto-group-several", wanted = name))),
            Found::Nobody => Err(cant(rule, msg!("rooms-no-room", wanted = name, rooms = list_comma(&pool.iter().map(|p| clean_text(&p.room)).collect::<Vec<_>>())))),
        }
    };
    let mates = sp.grouped_with().map_err(|_| no_say(rule))?;
    let mine_lead = coord(&me.uuid)?;
    let was = |mates: &[String]| -> Result<Option<Layout>, String> {
        if mates.is_empty() {
            return Ok(None);
        }
        regroup::remember(sp, mates).map(Some).map_err(|e| cant(rule, e.to_string()))
    };
    // the rooms that play under this unit now, other than this room
    let under = |lead: &str| -> Result<Vec<Player>, String> {
        let mut found = Vec::new();
        for p in rooms.iter().filter(|p| p.uuid != me.uuid) {
            if coord(&p.uuid)? == lead {
                found.push(p.clone());
            }
        }
        Ok(found)
    };
    let names = |ps: &[Player]| -> Vec<String> { ps.iter().map(|p| clean_text(&p.room)).collect() };
    match &rule.action {
        Action::Join(name) => {
            let other = find(name)?;
            let lead = coord(&other.uuid)?;
            if lead == mine_lead {
                return Ok(None);
            }
            let ours = names(&under(&lead)?);
            let was = was(&mates)?;
            Ok(Some(Plan { job: GroupJob { was, joined: true, moved: Vec::new(), ours }, how: How::Join { lead } }))
        }
        Action::Lead(wanted) => {
            let mut targets: Vec<Player> = Vec::new();
            for name in wanted {
                let t = find(name)?;
                if !targets.iter().any(|x| x.uuid == t.uuid) {
                    targets.push(t);
                }
            }
            let follows = mine_lead != me.uuid;
            let mut moved = Vec::new();
            for t in targets {
                let c = coord(&t.uuid)?;
                if c == me.uuid {
                    continue;
                }
                let back = if c == t.uuid {
                    if under(&t.uuid)?.iter().any(|p| p.uuid != t.uuid) {
                        return Err(cant(rule, msg!("auto-group-leads", room = clean_text(&t.room))));
                    }
                    None
                } else {
                    Some(rooms.iter().find(|p| p.uuid == c).cloned().ok_or_else(|| no_say(rule))?)
                };
                moved.push(Moved { room: t, back });
            }
            if moved.is_empty() && !follows {
                return Ok(None);
            }
            let was = was(&mates)?;
            let mut ours = if follows { Vec::new() } else { names(&under(&me.uuid)?) };
            ours.extend(moved.iter().map(|m| clean_text(&m.room.room)));
            Ok(Some(Plan { job: GroupJob { was, joined: false, moved, ours }, how: How::Lead { leave: follows } }))
        }
        Action::Profile(_) | Action::Nothing => Ok(None),
    }
}

/// A group rule (a lead, or a join that moves this room) leaves a room alone that another room's rule has moved already (its
/// note says so): two rules would each record the other's grouping as the one to go back to. Err: a sentence that says so; nothing was changed. The caller
/// holds the grouping lock, so no other rule is between its look and its note at this moment.
pub fn taken(store: &dyn Store, sp: &dyn Speaker, rule: &Rule, plan: &Plan) -> Result<(), String> {
    let me = &sp.player().uuid;
    // the rooms this rule would move: the ones a lead brings in, or this room itself when it joins another group
    let mut moving: Vec<(String, String)> = plan.job.moved.iter().map(|m| (m.room.uuid.clone(), m.room.room.clone())).collect();
    if plan.job.joined {
        moving.push((me.clone(), sp.player().room.clone()));
    }
    for other in store.remembered_house().iter().filter(|p| p.uuid != *me) {
        for slot in [other.uuid.clone(), job_slot(&other.uuid)] {
            let Ok(Some(note)) = store.load_note(&slot) else { continue };
            let Job::Auto { group: Some(g), .. } = &note.job else { continue };
            if let Some((_, name)) = moving.iter().find(|(uuid, _)| g.moved.iter().any(|x| x.room.uuid == *uuid)) {
                return Err(cant(rule, msg!("auto-group-taken", room = clean_text(name), other = clean_text(&other.room))));
            }
        }
    }
    Ok(())
}

/// Do it. Ok: what was changed (nothing, when every room refused). Err: nothing changed.
pub fn run(sp: &dyn Speaker, rule: &Rule, plan: Plan) -> Result<Ran, String> {
    let me = sp.player();
    let mine = clean_text(&me.room);
    let refused = || msg!("auto-group-failed", room = mine.as_str());
    let mut job = plan.job;
    let mut failed = Vec::new();
    match plan.how {
        How::Join { lead } => {
            let r = retry(|| sp.join(&lead));
            // a refusal can still have gone through: the layout says
            if sp.coordinator_of(&me.uuid).map_or(r.is_ok(), |c| c != lead) {
                return Err(cant(rule, refused()));
            }
        }
        How::Lead { leave } => {
            if leave {
                retry(|| sp.leave()).map_err(|_| cant(rule, refused()))?;
            }
            let mut joined = Vec::new();
            for m in std::mem::take(&mut job.moved) {
                let r = retry(|| sp.join_room(&m.room, &me.uuid));
                if sp.coordinator_of(&m.room.uuid).map_or(r.is_ok(), |c| c != me.uuid) {
                    failed.push(clean_text(&m.room.room));
                } else {
                    joined.push(m);
                }
            }
            job.moved = joined;
            if job.moved.is_empty() && !leave {
                return Err(cant(rule, refused()));
            }
        }
    }
    // what the room reads now is what the note keeps as ours; the guess stands only when it can't be read
    if let Ok(now) = sp.grouped_with() {
        job.ours = now;
    } else {
        job.ours.retain(|n| !failed.contains(n));
    }
    Ok(Ran { job: Some(job), failed })
}

/// What undoing a group came to.
pub enum Undone {
    /// Taken apart, and the old group put back.
    Done,
    /// The room is where it was before the rule: nothing to do.
    Nothing,
    /// Someone grouped it differently since, so it is left alone. The rooms it plays with now.
    Theirs(Vec<String>),
    /// Not all done: what is still to put back (a try that failed halfway keeps only the rest), and what to do by hand.
    Stuck { left: GroupJob, hand: String },
}

fn names_of(ps: &[Player]) -> Vec<String> {
    ps.iter().map(|p| clean_text(&p.room)).collect()
}

/// A room name as one word of a command to paste.
fn quoted(name: &str) -> String {
    regroup::shell_word(&clean_text(name))
}

/// The commands that put what this job changed back by hand.
pub fn by_hand(sp: &dyn Speaker, g: &GroupJob) -> String {
    let mine = clean_text(&sp.player().room);
    let mut commands: Vec<String> = Vec::new();
    for m in &g.moved {
        let room = quoted(&m.room.room);
        commands.push(match &m.back {
            Some(b) => format!("sonostune --room {room} group {}", quoted(&b.room)),
            None => format!("sonostune --room {room} ungroup"),
        });
    }
    if g.joined {
        commands.push(format!("sonostune --room {} ungroup", quoted(&mine)));
    }
    let own = match &g.was {
        Some(l) if g.joined || matches!(l, Layout::Follows(_)) => Some(regroup::join_hint(&mine, l)),
        _ => None,
    };
    let first = (!commands.is_empty()).then(|| msg!("regroup-join-again", commands = list_and(&commands)));
    let parts: Vec<String> = first.into_iter().chain(own).collect();
    if parts.is_empty() {
        msg!("group-check-app")
    } else {
        parts.join(" ")
    }
}

/// Put back what a rule grouped. `patient`: the way out, which tries each call three times; otherwise one try.
pub fn undo(sp: &dyn Speaker, g: &GroupJob, patient: bool) -> Undone {
    let uuid = sp.player().uuid.clone();
    let once = |f: &dyn Fn() -> crate::R<()>| if patient { retry(f) } else { f() };
    let Ok(mates) = (if patient { retry(|| sp.grouped_with()) } else { sp.grouped_with() }) else {
        return Undone::Stuck { left: g.clone(), hand: by_hand(sp, g) };
    };
    match plan_group(g, &mates) {
        GroupPlan::Back => Undone::Nothing,
        GroupPlan::Theirs => Undone::Theirs(mates),
        GroupPlan::Undo => {
            let mut still = Vec::new();
            for m in &g.moved {
                // only a room that still follows this one is ours to move
                if matches!(sp.coordinator_of(&m.room.uuid), Ok(c) if c != uuid) {
                    continue;
                }
                let r = match &m.back {
                    Some(b) => once(&|| sp.join_room(&m.room, &b.uuid)),
                    None => once(&|| sp.leave_room(&m.room)),
                };
                if r.is_err() {
                    still.push(m.clone());
                }
            }
            let mut stuck = !still.is_empty();
            if g.joined && !stuck && !mates.is_empty() && once(&|| sp.leave()).is_err() {
                stuck = true;
            }
            let back = g.was.as_ref().filter(|l| g.joined || matches!(l, Layout::Follows(_)));
            if let (false, Some(l)) = (stuck, back) {
                stuck = regroup::put_back(sp, l).is_err();
            }
            if !stuck {
                return Undone::Done;
            }
            let left = GroupJob { moved: still, ours: sp.grouped_with().unwrap_or(mates), ..g.clone() };
            let hand = by_hand(sp, &left);
            Undone::Stuck { left, hand }
        }
    }
}

/// The group a room had when last seen, for a TV rule that puts it back.
#[derive(Clone, Debug)]
pub struct Seen {
    pub layout: Layout,
    pub mates: Vec<String>,
    pub volume: i64,
}

/// A look at the speaker: remember the group it is in, and how loud the room is. Asks the speaker about the
/// layout only when the rooms changed since the last look.
pub fn look(sp: &dyn Speaker, st: &State, seen: &mut Option<Seen>) {
    // a layout that could not be read keeps the last look: it is not a room that left its group
    if st.layout_unread || st.grouped_with.is_empty() {
        return;
    }
    match seen {
        Some(s) if s.mates == st.grouped_with => s.volume = st.volume,
        _ => *seen = regroup::remember(sp, &st.grouped_with).ok().map(|layout| Seen { layout, mates: st.grouped_with.clone(), volume: st.volume }),
    }
}

/// The TV is off: put the room back in the group it was in, at the volume from before, if it is still on its own.
pub fn rejoin(sp: &dyn Speaker, seen: &Seen) -> Option<String> {
    let mine = clean_text(&sp.player().room);
    let mates = match sp.grouped_with() {
        Ok(m) => m,
        Err(_) => return Some(msg!("group-cant-check", room = mine.as_str())),
    };
    if !mates.is_empty() {
        // someone grouped it since (or it is back already): not ours to touch
        return (!layout_intact(&seen.layout, &mates)).then(|| msg!("auto-regroup-theirs", room = mine.as_str(), rooms = list_and(&mates)));
    }
    if let Err(hand) = regroup::put_back(sp, &seen.layout) {
        return Some(hand);
    }
    let level = Value::Level(seen.volume);
    let volume_failed = sp.read().is_ok_and(|st| st.volume != seen.volume) && retry(|| sp.write(Setting::Volume, level)).is_err();
    let said = match &seen.layout {
        Layout::Follows(p) => msg!("auto-regrouped-follows", room = mine.as_str(), other = clean_text(&p.room), level = seen.volume),
        Layout::Leads(ms) => msg!("auto-regrouped-leads", room = mine.as_str(), rooms = list_and(&names_of(ms)), level = seen.volume),
    };
    Some(if volume_failed { format!("{said} {}", msg!("auto-couldnt-set", list = Setting::Volume.name())) } else { said })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;

    use super::*;
    use crate::app::auto::{run, Auto, Env, GRACE};
    use crate::app::fakes::{FakeClock, FakeSpeaker, FakeWake, FixedWall, MemStore};
    use crate::app::ports::Store;
    use crate::app::recover::{self, Recovery};
    use crate::domain::auto::{AutoFile, Rule};
    use crate::domain::note::{GroupJob, Job, Moved, Note};
    use crate::domain::{AudioFormat, Player};

    const KITCHEN: &str = "RINCON_K";
    const OFFICE: &str = "RINCON_O";
    const ME: &str = "RINCON_FAKE01400";
    /// 06:55 and 12:00.
    const EARLY: u16 = 6 * 60 + 55;
    const NOON: u16 = 12 * 60;

    fn room(name: &str, uuid: &str) -> Player {
        Player { address: format!("192.0.2.{}", uuid.len() + name.len()), uuid: uuid.into(), room: name.into() }
    }
    fn at(secs: u64) -> Duration {
        Duration::from_secs(secs)
    }
    fn rules(lines: &[&str]) -> Vec<Rule> {
        lines.iter().map(|l| Rule::parse_line(l).unwrap()).collect()
    }

    /// Three rooms: the speaker under test ("Fake Room"), Kitchen and Office, each on its own.
    fn trio() -> (FakeSpeaker, MemStore) {
        let sp = FakeSpeaker::new();
        let rooms = vec![sp.player().clone(), room("Kitchen", KITCHEN), room("Office", OFFICE)];
        for p in &rooms {
            sp.knows(&p.address, &p.uuid);
        }
        sp.set_layout_rooms(rooms);
        (sp, MemStore::default())
    }

    /// Kitchen leads, Office follows it, and the room under test is alone.
    fn kitchen_group(sp: &FakeSpeaker) {
        sp.set_coordinator(OFFICE, KITCHEN);
        sp.will_group_with(&["Kitchen", "Office"]);
    }

    /// The room under test follows Kitchen, with Office in the group too, at volume 20.
    fn in_the_group(sp: &FakeSpeaker) {
        kitchen_group(sp);
        sp.set_coordinator(ME, KITCHEN);
        sp.edit(|s| {
            s.grouped_with = vec!["Kitchen".into(), "Office".into()];
            s.volume = 20;
        });
    }

    /// What Sonos does when the TV starts: the soundbar leaves the group.
    fn pulled_out(sp: &FakeSpeaker) {
        sp.set_coordinator(ME, ME);
        sp.edit(|s| s.grouped_with = Vec::new());
    }

    fn mates(sp: &FakeSpeaker) -> Vec<String> {
        sp.state().grouped_with
    }

    fn said_by(r: Recovery) -> String {
        match r {
            Recovery::Done(Some(m)) => m,
            other => panic!("expected a message, got {other:?}"),
        }
    }

    // ------------------------------------------------------------ a rule that joins a group

    #[test]
    fn a_join_rule_puts_the_room_in_the_group_and_the_end_of_the_rule_takes_it_out_again() {
        let (sp, store) = trio();
        kitchen_group(&sp);
        let r = rules(&["any 06:55-07:30 +join Kitchen"]);
        let mut auto = Auto::default();
        let said = auto.tick(&sp, &store, &r, EARLY, at(0)).unwrap().unwrap();
        assert!(said.starts_with("Grouped by itself: Fake Room now plays together with Kitchen and Office"), "{said}");
        assert_eq!(mates(&sp), ["Kitchen", "Office"]);
        assert_eq!(store.note_count(), 1, "the note says what the rule did");
        // the rule is over: after the grace the room is on its own again
        assert_eq!(auto.tick(&sp, &store, &r, NOON, at(10)).unwrap(), None);
        let said = auto.tick(&sp, &store, &r, NOON, at(10) + GRACE).unwrap().unwrap();
        assert!(said.contains("The rule is over: the group is put back"), "{said}");
        assert_eq!(sp.changes(), [format!("join {KITCHEN}"), "leave".to_string()]);
        assert!(mates(&sp).is_empty());
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_join_whose_note_cannot_be_kept_does_not_group_and_is_tried_again() {
        let (sp, store) = trio();
        kitchen_group(&sp);
        store.fail_note_saves.store(true, std::sync::atomic::Ordering::SeqCst);
        let r = rules(&["any 06:55-07:30 +join Kitchen"]);
        let mut auto = Auto::default();
        let e = auto.tick(&sp, &store, &r, EARLY, at(0)).unwrap_err().to_string();
        assert!(e.contains("nothing was changed"), "{e}");
        assert!(sp.changes().is_empty() && mates(&sp).is_empty());
        store.fail_note_saves.store(false, std::sync::atomic::Ordering::SeqCst);
        auto.tick(&sp, &store, &r, EARLY, at(2)).unwrap();
        assert_eq!(mates(&sp), ["Kitchen", "Office"]);
    }

    #[test]
    fn a_room_that_was_in_a_group_goes_back_to_it_when_the_rule_ends() {
        let (sp, store) = trio();
        // it followed Office, and Kitchen leads its own group
        sp.set_coordinator(ME, OFFICE);
        sp.edit(|s| s.grouped_with = vec!["Office".into()]);
        sp.will_group_with(&["Kitchen"]);
        let r = rules(&["any 06:55-07:30 +join Kitchen"]);
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &r, EARLY, at(0)).unwrap();
        assert_eq!(mates(&sp), ["Kitchen"]);
        sp.will_group_with(&["Office"]);
        let said = auto.finish(&sp, &store).unwrap();
        assert!(said.contains("The rule is over"), "{said}");
        assert_eq!(sp.changes(), [format!("join {KITCHEN}"), "leave".to_string(), format!("join {OFFICE}")]);
        assert_eq!(mates(&sp), ["Office"]);
    }

    #[test]
    fn a_room_already_in_that_group_is_left_alone() {
        let (sp, store) = trio();
        in_the_group(&sp);
        let said = Auto::default().tick(&sp, &store, &rules(&["any +join Kitchen"]), NOON, at(0)).unwrap().unwrap();
        assert!(said.contains("already plays together as the rule says"), "{said}");
        assert!(sp.changes().is_empty());
        assert_eq!(store.note_count(), 0, "nothing was changed, so nothing is noted");
    }

    #[test]
    fn a_rule_for_a_room_that_is_not_there_changes_nothing_and_says_what_to_do() {
        let (sp, store) = trio();
        let e = Auto::default().tick(&sp, &store, &rules(&["any +join Garage"]), NOON, at(0)).unwrap_err().to_string();
        assert!(e.contains("no room called 'Garage'") && e.contains("Kitchen, Office") && e.contains("Change or remove that rule"), "{e}");
        let e = Auto::default().tick(&sp, &store, &rules(&["any +join fake room"]), NOON, at(0)).unwrap_err().to_string();
        assert!(e.contains("can't group Fake Room with itself"), "{e}");
        assert!(sp.changes().is_empty());
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_join_the_speaker_refuses_is_said_and_leaves_no_note() {
        let (sp, store) = trio();
        kitchen_group(&sp);
        sp.fail_join(true);
        let e = Auto::default().tick(&sp, &store, &rules(&["any +join Kitchen"]), NOON, at(0)).unwrap_err().to_string();
        assert!(e.contains("could not be grouped") && e.contains("same Wi-Fi"), "{e}");
        assert_eq!(store.note_count(), 0);
    }

    // ------------------------------------------------------------ the other ways out of a join

    #[test]
    fn stopping_puts_the_group_back() {
        let (sp, store) = trio();
        kitchen_group(&sp);
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["any +join Kitchen"]), NOON, at(0)).unwrap();
        assert!(auto.switched());
        auto.finish(&sp, &store).unwrap();
        assert!(mates(&sp).is_empty());
        assert_eq!(store.note_count(), 0);
        let (sp, store) = trio();
        kitchen_group(&sp);
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["any +join Kitchen"]), NOON, at(0)).unwrap();
        let said = auto.stand_down(&sp, &store, at(5)).unwrap();
        assert!(said.contains("Automatic profiles are off") && said.contains("put back"), "{said}");
        assert!(mates(&sp).is_empty(), "switching the loop off is a way out too");
    }

    #[test]
    fn a_group_that_cannot_be_put_back_is_said_with_what_to_type_and_the_note_stays_until_it_is() {
        let (sp, store) = trio();
        kitchen_group(&sp);
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["any +join Kitchen"]), NOON, at(0)).unwrap();
        sp.fail_group_change(true);
        let said = auto.finish(&sp, &store).unwrap();
        assert!(said.contains("Couldn't put the group back for Fake Room") && said.contains(&format!("sonostune --room {} ungroup", regroup::shell_word("Fake Room"))), "{said}");
        assert_eq!(store.note_count(), 1, "what is left stays in the note");
        sp.fail_group_change(false);
        let said = said_by(recover::recover_locked(&sp, &store));
        assert!(said.contains("Put back: the group"), "{said}");
        assert!(mates(&sp).is_empty());
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_panic_inside_the_loop_still_puts_the_group_back() {
        let (sp, store) = trio();
        kitchen_group(&sp);
        store.save_auto(&AutoFile { on: true, rules: rules(&["any +join Kitchen"]), unread: vec![] }).unwrap();
        let (wall, clock, stop) = (FixedWall::at(NOON), FakeClock::default(), AtomicBool::new(false));
        let env = Env { sp: &sp, store: &store, wall: &wall, clock: &clock, stop: &stop, tick: Duration::from_millis(1), gated: false, window: false, switched: None, lease: None };
        let mut boom = true;
        let mut said = Vec::new();
        let res = run(&env, &mut FakeWake::default(), &mut |m| {
            let m = m.text().to_string();
            if m.starts_with("Grouped by itself") && std::mem::take(&mut boom) {
                panic!("a bug in the code that says things");
            }
            said.push(m);
        });
        assert!(res.unwrap_err().to_string().contains("internal error"));
        assert!(mates(&sp).is_empty());
        assert!(said.iter().any(|m| m.contains("The rule is over")), "{said:?}");
    }

    #[test]
    fn a_kill_in_the_middle_of_a_group_is_put_back_by_the_next_start() {
        let (sp, store) = trio();
        kitchen_group(&sp);
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["any +join Kitchen"]), NOON, at(0)).unwrap();
        drop(auto); // killed: nothing was put back
        assert_eq!(mates(&sp), ["Kitchen", "Office"]);
        let said = said_by(recover::recover_locked(&sp, &store));
        assert!(said.contains("Put back: the group"), "{said}");
        assert!(mates(&sp).is_empty());
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_kill_between_the_note_and_the_join_finds_the_room_where_it_was_and_changes_nothing() {
        let (sp, store) = trio();
        kitchen_group(&sp);
        let plan = prepare(&sp, &rules(&["any +join Kitchen"])[0]).unwrap().unwrap();
        let note = crate::domain::note::Note { room: ME.into(), name: "Fake Room".into(), since: recover::unix_now(), job: Job::Auto { before: vec![], wrote: vec![], group: Some(plan.job.clone()), played: None } };
        store.save_note(&note).unwrap();
        // killed before the join: the room is on its own, as the note says it was
        assert_eq!(recover::recover_locked(&sp, &store), Recovery::Done(None));
        assert!(sp.changes().is_empty(), "{:?}", sp.changes());
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_group_the_person_changed_meanwhile_is_left_alone_when_the_rule_ends() {
        let (sp, store) = trio();
        kitchen_group(&sp);
        let mut auto = Auto::default();
        let r = rules(&["any +join Kitchen"]);
        auto.tick(&sp, &store, &r, NOON, at(0)).unwrap();
        // someone adds a room by hand
        sp.edit(|s| s.grouped_with.push("Den".into()));
        // the loop notices and does not fight it
        assert_eq!(auto.tick(&sp, &store, &r, NOON, at(5)).unwrap(), None);
        let said = auto.finish(&sp, &store).unwrap();
        assert!(said.contains("The group was left alone, because it changed since") && said.contains("Kitchen, Office and Den"), "{said}");
        assert_eq!(sp.changes(), [format!("join {KITCHEN}")], "no leave");
        assert_eq!(store.note_count(), 0, "nothing of ours is left to put back");
    }

    #[test]
    fn a_group_the_person_changed_before_a_restart_is_left_alone_by_the_recovery() {
        let (sp, store) = trio();
        kitchen_group(&sp);
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["any +join Kitchen"]), NOON, at(0)).unwrap();
        drop(auto);
        sp.edit(|s| s.grouped_with = vec!["Den".into()]);
        let said = said_by(recover::recover_locked(&sp, &store));
        assert!(said.contains("Left alone, because it changed since") && said.contains("grouped with Den"), "{said}");
        assert_eq!(sp.changes(), [format!("join {KITCHEN}")], "no leave");
        assert_eq!(store.note_count(), 0);
    }

    // ------------------------------------------------------------ a rule that leads a group

    #[test]
    fn a_lead_rule_brings_the_rooms_in_and_sends_them_back_when_it_ends() {
        let (sp, store) = trio();
        let r = rules(&["any 06:55-07:30 +lead Kitchen, Office"]);
        let mut auto = Auto::default();
        let said = auto.tick(&sp, &store, &r, EARLY, at(0)).unwrap().unwrap();
        assert!(said.starts_with("Grouped by itself: Fake Room now plays together with Kitchen and Office"), "{said}");
        auto.tick(&sp, &store, &r, NOON, at(10)).unwrap();
        auto.tick(&sp, &store, &r, NOON, at(10) + GRACE).unwrap();
        assert_eq!(sp.changes(), [format!("{KITCHEN} joins {ME}"), format!("{OFFICE} joins {ME}"), format!("{KITCHEN} leaves"), format!("{OFFICE} leaves")]);
        assert!(mates(&sp).is_empty());
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_room_that_was_in_another_group_goes_back_there() {
        let (sp, store) = trio();
        sp.set_coordinator(KITCHEN, OFFICE);
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["any +lead Kitchen"]), NOON, at(0)).unwrap();
        auto.finish(&sp, &store).unwrap();
        assert_eq!(sp.changes(), [format!("{KITCHEN} joins {ME}"), format!("{KITCHEN} joins {OFFICE}")]);
    }

    #[test]
    fn a_lead_rule_leaves_a_room_alone_that_the_rule_of_another_room_moved_already() {
        let (sp, store) = trio();
        store.remember_house(&[sp.player().clone(), room("Kitchen", KITCHEN), room("Office", OFFICE)]);
        // Office leads Kitchen by a rule of its own: its note says so
        let moved = Moved { room: room("Kitchen", KITCHEN), back: None };
        let group = GroupJob { was: None, joined: false, moved: vec![moved], ours: vec!["Kitchen".into()] };
        store.save_note(&Note { room: OFFICE.into(), name: "Office".into(), since: recover::unix_now(), job: Job::Auto { before: Vec::new(), wrote: Vec::new(), group: Some(group), played: None } }).unwrap();
        let e = Auto::default().tick(&sp, &store, &rules(&["any +lead Kitchen"]), NOON, at(0)).unwrap_err().to_string();
        assert!(e.contains("Kitchen is in a group that the rule of Office made") && e.contains("Change or remove that rule"), "{e}");
        assert!(sp.changes().is_empty(), "nothing was moved");
        assert_eq!(store.note_count(), 1, "and no second note was written");
        // a room the other rule did not move is still fine
        let said = Auto::default().tick(&sp, &store, &rules(&["any +lead Office"]), NOON, at(0)).unwrap().unwrap();
        assert!(said.starts_with("Grouped by itself"), "{said}");
    }

    #[test]
    fn a_lead_rule_takes_the_grouping_lock_for_its_look_and_gives_it_back() {
        let (sp, store) = trio();
        let r = rules(&["any +lead Kitchen"]);
        // another rule is in the middle of moving rooms: this one does not move anything, says so once, and is not held
        let busy = store.lock_raw("grouping").unwrap().got().unwrap();
        let mut auto = Auto::default();
        let said = auto.tick(&sp, &store, &r, NOON, at(0)).unwrap().unwrap();
        assert!(said.contains("Another rule was moving rooms at the same moment") && said.contains("tries again"), "{said}");
        assert!(sp.changes().is_empty());
        assert_eq!(auto.tick(&sp, &store, &r, NOON, at(1)).unwrap(), None, "said once");
        // the other rule is done: a later look groups
        drop(busy);
        let said = auto.tick(&sp, &store, &r, NOON, at(2)).unwrap().unwrap();
        assert!(said.starts_with("Grouped by itself"), "{said}");
        assert_eq!(sp.changes(), [format!("{KITCHEN} joins {ME}")]);
        assert!(store.lock_raw("grouping").unwrap().got().is_some(), "the lock went at the end of the look");
        auto.finish(&sp, &store);
    }

    #[test]
    fn a_busy_lock_is_said_again_when_the_rule_is_another_one() {
        let (sp, store) = trio();
        let _busy = store.lock_raw("grouping").unwrap().got().unwrap();
        let mut auto = Auto::default();
        assert!(auto.tick(&sp, &store, &rules(&["any +lead Kitchen"]), NOON, at(0)).unwrap().is_some());
        assert_eq!(auto.tick(&sp, &store, &rules(&["any +lead Kitchen"]), NOON, at(1)).unwrap(), None);
        assert!(auto.tick(&sp, &store, &rules(&["any +lead Office"]), NOON, at(2)).unwrap().is_some(), "another rule is told again");
    }

    #[test]
    fn a_join_rule_is_refused_when_a_lead_rule_of_another_room_moved_this_room_already() {
        let (sp, store) = trio();
        kitchen_group(&sp);
        store.remember_house(&[sp.player().clone(), room("Kitchen", KITCHEN), room("Office", OFFICE)]);
        // Office leads this room by a rule of its own: its note says so
        let moved = Moved { room: sp.player().clone(), back: None };
        let group = GroupJob { was: None, joined: false, moved: vec![moved], ours: vec![] };
        store.save_note(&Note { room: OFFICE.into(), name: "Office".into(), since: recover::unix_now(), job: Job::Auto { before: Vec::new(), wrote: Vec::new(), group: Some(group), played: None } }).unwrap();
        let e = Auto::default().tick(&sp, &store, &rules(&["any +join Kitchen"]), NOON, at(0)).unwrap_err().to_string();
        assert!(e.contains("is in a group that the rule of Office made"), "{e}");
        assert!(sp.changes().is_empty());
    }

    #[test]
    fn a_lead_rule_will_not_take_a_room_that_leads_a_group_of_its_own() {
        let (sp, store) = trio();
        sp.set_coordinator(OFFICE, KITCHEN); // Kitchen leads Office
        let e = Auto::default().tick(&sp, &store, &rules(&["any +lead Kitchen"]), NOON, at(0)).unwrap_err().to_string();
        assert!(e.contains("Kitchen leads a group of its own") && e.contains("Take it out of its group first"), "{e}");
        assert!(sp.changes().is_empty());
    }

    #[test]
    fn a_kill_in_the_middle_of_a_lead_is_put_back_and_a_room_moved_since_is_not_touched() {
        let (sp, store) = trio();
        let r = rules(&["any +lead Kitchen, Office"]);
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &r, NOON, at(0)).unwrap();
        drop(auto);
        let said = said_by(recover::recover_locked(&sp, &store));
        assert!(said.contains("Put back: the group"), "{said}");
        assert!(mates(&sp).is_empty());
        // again, and this time Office was moved to another group while sonostune was away
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &r, NOON, at(0)).unwrap();
        drop(auto);
        sp.edit(|s| s.grouped_with = vec!["Kitchen".into()]);
        let said = said_by(recover::recover_locked(&sp, &store));
        assert!(said.contains("Left alone"), "{said}");
    }

    #[test]
    fn rooms_in_the_note_are_only_moved_when_the_devices_at_their_old_addresses_are_still_those_rooms() {
        let (sp, store) = trio();
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["any +lead Kitchen"]), NOON, at(0)).unwrap();
        drop(auto);
        sp.nobody_answers();
        let said = said_by(recover::recover_locked(&sp, &store));
        assert!(said.contains("nothing answered at Kitchen's old address") && said.contains(&format!("sonostune --room {} ungroup", regroup::shell_word("Kitchen"))), "{said}");
        assert_eq!(sp.changes(), [format!("{KITCHEN} joins {ME}")], "nothing was moved on a guess");
    }

    // ------------------------------------------------------------ the TV takes the soundbar out of its group

    fn tv_on(sp: &FakeSpeaker) {
        sp.edit(|s| s.format = AudioFormat(59));
    }
    fn tv_off(sp: &FakeSpeaker) {
        sp.edit(|s| s.format = AudioFormat(0));
    }

    /// The soundbar is in the group, the TV starts and Sonos takes it out, the TV is turned up, then it ends.
    fn a_tv_evening(sp: &FakeSpeaker, store: &MemStore, auto: &mut Auto, r: &[Rule]) {
        in_the_group(sp);
        tv_off(sp);
        assert_eq!(auto.tick(sp, store, r, NOON, at(0)).unwrap(), None, "the last look before the TV: still in the group");
        pulled_out(sp);
        tv_on(sp);
        auto.tick(sp, store, r, NOON, at(10)).unwrap();
        sp.edit(|s| s.volume = 40); // louder for the film
        tv_off(sp);
    }

    #[test]
    fn a_tv_rule_puts_the_room_back_in_the_group_it_was_in_at_the_volume_from_before() {
        let (sp, store) = trio();
        let r = rules(&["tv +regroup"]);
        let mut auto = Auto::default();
        a_tv_evening(&sp, &store, &mut auto, &r);
        sp.will_group_with(&["Kitchen", "Office"]);
        assert_eq!(auto.tick(&sp, &store, &r, NOON, at(100)).unwrap(), None, "the grace first");
        let said = auto.tick(&sp, &store, &r, NOON, at(100) + GRACE).unwrap().unwrap();
        assert!(said.contains("The TV is off: Fake Room is back with Kitchen, at volume 20"), "{said}");
        assert_eq!(mates(&sp), ["Kitchen", "Office"]);
        assert_eq!(sp.state().volume, 20);
        assert_eq!(sp.changes(), [format!("join {KITCHEN}")]);
    }

    #[test]
    fn stopping_while_the_tv_is_on_does_not_put_the_room_back_and_take_the_tv_sound_away() {
        let (sp, store) = trio();
        let r = rules(&["tv +regroup"]);
        let mut auto = Auto::default();
        in_the_group(&sp);
        tv_off(&sp);
        auto.tick(&sp, &store, &r, NOON, at(0)).unwrap();
        pulled_out(&sp);
        tv_on(&sp);
        auto.tick(&sp, &store, &r, NOON, at(10)).unwrap();
        auto.finish(&sp, &store);
        assert!(sp.changes().is_empty(), "{:?}", sp.changes());
        assert!(mates(&sp).is_empty());
    }

    #[test]
    fn a_room_someone_grouped_while_the_tv_was_on_is_not_moved_back() {
        let (sp, store) = trio();
        let r = rules(&["tv +regroup"]);
        let mut auto = Auto::default();
        a_tv_evening(&sp, &store, &mut auto, &r);
        sp.edit(|s| s.grouped_with = vec!["Den".into()]);
        auto.tick(&sp, &store, &r, NOON, at(100)).unwrap();
        let said = auto.tick(&sp, &store, &r, NOON, at(100) + GRACE).unwrap().unwrap();
        assert!(said.contains("plays together with Den now, so it was not put back in its old group"), "{said}");
        assert!(sp.changes().is_empty());
    }

    #[test]
    fn a_room_that_was_on_its_own_before_the_tv_is_not_put_in_a_group() {
        let (sp, store) = trio();
        let r = rules(&["tv +regroup"]);
        let mut auto = Auto::default();
        kitchen_group(&sp);
        tv_off(&sp);
        auto.tick(&sp, &store, &r, NOON, at(0)).unwrap();
        tv_on(&sp);
        auto.tick(&sp, &store, &r, NOON, at(10)).unwrap();
        tv_off(&sp);
        auto.tick(&sp, &store, &r, NOON, at(100)).unwrap();
        assert_eq!(auto.tick(&sp, &store, &r, NOON, at(100) + GRACE).unwrap(), None);
        assert!(sp.changes().is_empty());
    }

    #[test]
    fn a_room_the_person_took_out_of_the_group_long_before_the_tv_stays_out() {
        let (sp, store) = trio();
        let r = rules(&["tv +regroup"]);
        let mut auto = Auto::default();
        in_the_group(&sp);
        tv_off(&sp);
        auto.tick(&sp, &store, &r, NOON, at(0)).unwrap();
        pulled_out(&sp); // by hand, with the TV off
        auto.tick(&sp, &store, &r, NOON, at(60)).unwrap();
        kitchen_group(&sp);
        tv_on(&sp);
        auto.tick(&sp, &store, &r, NOON, at(3600)).unwrap();
        tv_off(&sp);
        auto.tick(&sp, &store, &r, NOON, at(3700)).unwrap();
        auto.tick(&sp, &store, &r, NOON, at(3700) + GRACE).unwrap();
        assert!(sp.changes().is_empty());
    }

    #[test]
    fn the_next_rule_waits_until_the_old_group_is_put_back_and_then_starts_from_the_original_group() {
        let (sp, store) = trio();
        // the room follows Office
        sp.set_coordinator(ME, OFFICE);
        sp.edit(|s| s.grouped_with = vec!["Office".into()]);
        sp.will_group_with(&["Kitchen"]);
        let r = rules(&["any 06:00-07:00 +join Kitchen", "any 07:00-08:00 +lead Kitchen"]);
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &r, 6 * 60 + 30, at(0)).unwrap();
        assert_eq!(mates(&sp), ["Kitchen"]);
        // the second rule comes in, and taking the first one apart fails
        sp.fail_group_change(true);
        let said = auto.tick(&sp, &store, &r, 7 * 60 + 30, at(100)).unwrap().unwrap();
        assert!(said.contains("Couldn't put the group back"), "{said}");
        assert_eq!(auto.tick(&sp, &store, &r, 7 * 60 + 30, at(101)).unwrap(), None, "not tried again before the pause");
        sp.fail_group_change(false);
        sp.will_group_with(&["Office"]);
        assert_eq!(sp.changes(), [format!("join {KITCHEN}")], "the second rule has not started");
        let said = auto.tick(&sp, &store, &r, 7 * 60 + 30, at(100) + crate::app::auto::RETRY).unwrap().unwrap();
        assert!(said.contains("put back") && said.contains("Grouped by itself"), "{said}");
        assert_eq!(sp.changes(), [format!("join {KITCHEN}"), "leave".to_string(), format!("join {OFFICE}"), "leave".to_string(), format!("{KITCHEN} joins {ME}")]);
        // the second rule ends: the room goes back to the group it was in before the first rule
        auto.tick(&sp, &store, &r, NOON, at(200)).unwrap();
        auto.tick(&sp, &store, &r, NOON, at(200) + GRACE).unwrap();
        assert_eq!(mates(&sp), ["Office"]);
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_group_that_is_still_to_be_put_back_also_holds_up_a_profile_rule() {
        let (sp, store) = trio();
        kitchen_group(&sp);
        let r = rules(&["any 06:00-07:00 +join Kitchen", "any 07:00-08:00 late"]);
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &r, 6 * 60 + 30, at(0)).unwrap();
        sp.fail_group_change(true);
        auto.tick(&sp, &store, &r, 7 * 60 + 30, at(100)).unwrap();
        assert!(!sp.state().night, "the profile waits");
        sp.fail_group_change(false);
        auto.tick(&sp, &store, &r, 7 * 60 + 30, at(100) + crate::app::auto::RETRY).unwrap();
        assert!(sp.state().night && mates(&sp).is_empty());
    }

    #[test]
    fn the_bar_leaving_a_look_before_the_tv_source_shows_is_still_put_back() {
        let (sp, store) = trio();
        let r = rules(&["tv +regroup"]);
        let mut auto = Auto::default();
        in_the_group(&sp);
        tv_off(&sp);
        auto.tick(&sp, &store, &r, NOON, at(0)).unwrap();
        pulled_out(&sp); // Sonos pulls the bar out first
        auto.tick(&sp, &store, &r, NOON, at(2)).unwrap();
        tv_on(&sp); // and the TV source shows a look later
        auto.tick(&sp, &store, &r, NOON, at(4)).unwrap();
        tv_off(&sp);
        sp.will_group_with(&["Kitchen", "Office"]);
        auto.tick(&sp, &store, &r, NOON, at(100)).unwrap();
        let said = auto.tick(&sp, &store, &r, NOON, at(100) + GRACE).unwrap().unwrap();
        assert!(said.contains("is back with Kitchen"), "{said}");
    }

    #[test]
    fn a_layout_that_cannot_be_read_is_not_the_bar_leaving_its_group() {
        let go = |layout_failing: bool| {
            let (sp, store) = trio();
            let r = rules(&["tv +regroup"]);
            let mut auto = Auto::default();
            in_the_group(&sp);
            tv_off(&sp);
            auto.tick(&sp, &store, &r, NOON, at(0)).unwrap(); // the group is seen
            sp.fail_group_check(layout_failing);
            tv_on(&sp);
            auto.tick(&sp, &store, &r, NOON, at(5)).unwrap(); // the TV rule begins, and the layout can't be read
            sp.fail_group_check(false);
            pulled_out(&sp); // much later the person ungroups the room
            auto.tick(&sp, &store, &r, NOON, at(100)).unwrap();
            tv_off(&sp);
            sp.will_group_with(&["Kitchen", "Office"]);
            auto.tick(&sp, &store, &r, NOON, at(200)).unwrap();
            auto.tick(&sp, &store, &r, NOON, at(200) + GRACE).unwrap();
            sp.changes()
        };
        assert!(go(false).is_empty(), "the person ungrouped it: it stays out");
        assert!(go(true).is_empty(), "an unreadable layout at the start of the rule is not 'Sonos took the bar out': nothing is put back");
    }

    #[test]
    fn a_look_at_a_layout_that_could_not_be_read_keeps_the_last_group() {
        let (sp, _store) = trio();
        in_the_group(&sp);
        let mut seen = None;
        look(&sp, &sp.read().unwrap(), &mut seen);
        let kept = seen.clone().expect("the group is seen");
        sp.fail_group_check(true);
        look(&sp, &sp.read().unwrap(), &mut seen);
        assert_eq!(seen.map(|s| s.mates), Some(kept.mates), "kept");
    }

    #[test]
    fn the_hint_for_a_room_with_odd_characters_is_safe_to_paste() {
        let sp = FakeSpeaker::new();
        for name in ["Living Room", "Tom's Den", "Den!", "Costs $5", r#"The "Den""#] {
            let g = GroupJob { was: None, joined: true, moved: vec![Moved { room: room(name, "RINCON_T"), back: None }], ours: Vec::new() };
            let hint = by_hand(&sp, &g);
            assert!(hint.contains(&format!("--room {} ungroup", regroup::shell_word(name))), "{name}: {hint}");
        }
        if !cfg!(windows) {
            let g = GroupJob { was: None, joined: true, moved: vec![Moved { room: room("Tom's \"Den\" $HOME!", "RINCON_T"), back: Some(room("It's", "RINCON_I")) }], ours: Vec::new() };
            let hint = by_hand(&sp, &g);
            assert!(hint.contains(r#"--room 'Tom'\''s "Den" $HOME!' group 'It'\''s'"#), "{hint}");
        }
    }

    /// Grouped at 0, alone from `alone_at`, the TV rule comes in at `tv_at`, and ends. What the room did.
    fn tv_after_a_pull(alone_at: u64, tv_at: u64) -> Vec<String> {
        let (sp, store) = trio();
        let r = rules(&["tv +regroup"]);
        let mut auto = Auto::default();
        in_the_group(&sp);
        tv_off(&sp);
        auto.tick(&sp, &store, &r, NOON, at(0)).unwrap();
        pulled_out(&sp);
        auto.tick(&sp, &store, &r, NOON, at(alone_at)).unwrap();
        tv_on(&sp);
        auto.tick(&sp, &store, &r, NOON, at(tv_at)).unwrap();
        tv_off(&sp);
        sp.will_group_with(&["Kitchen", "Office"]);
        auto.tick(&sp, &store, &r, NOON, at(tv_at + 100)).unwrap();
        auto.tick(&sp, &store, &r, NOON, at(tv_at + 100) + GRACE).unwrap();
        sp.changes()
    }

    #[test]
    fn a_room_taken_out_ten_seconds_before_the_tv_is_put_back_and_eleven_is_not() {
        assert_eq!(tv_after_a_pull(1, 11), [format!("join {KITCHEN}")], "ten seconds after it was first seen alone");
        assert!(tv_after_a_pull(1, 12).is_empty(), "one second more is the person's doing");
    }

    #[test]
    fn a_person_ungrouping_twenty_seconds_before_the_tv_is_not_regrouped() {
        assert!(tv_after_a_pull(1, 21).is_empty());
    }

    #[test]
    fn changing_the_rules_forgets_how_long_the_room_has_been_alone() {
        let (sp, store) = trio();
        let mut auto = Auto::default();
        in_the_group(&sp);
        tv_off(&sp);
        let a = rules(&["tv +regroup"]);
        auto.tick(&sp, &store, &a, NOON, at(0)).unwrap();
        pulled_out(&sp);
        auto.tick(&sp, &store, &a, NOON, at(1)).unwrap();
        // the rules change a minute later: the clock for "alone" starts again, so the TV a few seconds on counts
        let b = rules(&["tv Film +regroup"]);
        auto.tick(&sp, &store, &b, NOON, at(60)).unwrap();
        tv_on(&sp);
        auto.tick(&sp, &store, &b, NOON, at(65)).unwrap();
        tv_off(&sp);
        sp.will_group_with(&["Kitchen", "Office"]);
        auto.tick(&sp, &store, &b, NOON, at(200)).unwrap();
        auto.tick(&sp, &store, &b, NOON, at(200) + GRACE).unwrap();
        assert_eq!(sp.changes(), [format!("join {KITCHEN}")]);
    }
}
