//! What a rule does to groups: this room joins another room's group, or leads a group that other rooms join,
//! and the way back. Everything is worked out and checked before the speaker is asked to change anything, so a
//! rule that can't be put back is refused instead of started. The loop (app/auto.rs) keeps the note and decides
//! when to undo; this file only knows how.
//!
//! A group is only taken apart while it is still the one the rule made ([plan_group]): a room that someone
//! moved since is left where they put it.

use super::regroup::{self, Layout};
use super::retry::retry;
use super::ports::Speaker;
use crate::domain::auto::{Action, Rule};
use crate::domain::note::{layout_intact, plan_group, GroupJob, GroupPlan, Moved};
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
                    if !under(&t.uuid)?.is_empty() {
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

/// The commands that put what this job changed back by hand.
fn by_hand(sp: &dyn Speaker, g: &GroupJob) -> String {
    let mine = clean_text(&sp.player().room);
    let mut commands: Vec<String> = Vec::new();
    for m in &g.moved {
        let room = clean_text(&m.room.room);
        commands.push(match &m.back {
            Some(b) => format!("sonostune --room \"{room}\" group \"{}\"", clean_text(&b.room)),
            None => format!("sonostune --room \"{room}\" ungroup"),
        });
    }
    if g.joined {
        commands.push(format!("sonostune --room \"{mine}\" ungroup"));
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
    if st.grouped_with.is_empty() {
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
