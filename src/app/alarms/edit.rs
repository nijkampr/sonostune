//! Changing an alarm that is already on the speaker, and snoozing the one that rings.
//!
//! A change names only what is to be different: the rest of the alarm goes back to the speaker exactly as the speaker
//! gave it, including what we can't read (the music of a streaming service, a play mode, days we have no word for).
//! An alarm that was made with a soft start or with more rooms has data of ours next to it (an entry in the soft
//! alarms, a rule for the rooms). That changes together with the alarm, under these rules:
//!
//! - everything is looked at before anything is written, so a mistake in the request changes nothing;
//! - our own files are written first and the speaker last, because the speaker is the write that most often fails;
//! - when the speaker does not take the change, our files go back as they were, and when that fails too the answer says
//!   exactly what is out of step and that making the same change again puts it right (the files are always made to
//!   fit the alarm as it will be, never added to);
//! - when the speaker's answer is lost, it is asked again whether it took the change, and the files follow that.

use super::*;
use crate::app::soft;
use crate::domain::soft::Soft;
use std::time::Duration;

/// What a person asked to be different about an alarm. A field that is None stays as the speaker has it.
#[derive(Clone, Debug, Default)]
pub struct Change {
    pub time: Option<TimeOfDay>,
    pub days: Option<Recurrence>,
    /// The volume it rings at (for a soft alarm, the volume it climbs to).
    pub volume: Option<u8>,
    /// What it plays: a favourite, or Some(None) for the Sonos chime.
    pub music: Option<Option<Program>>,
    /// How long it rings, in minutes.
    pub length: Option<u16>,
    /// A soft start over this long, or Some(None) for no soft start.
    pub soft: Option<Option<Duration>>,
    /// The other rooms that ring with it, by name, or Some(empty) for this room alone.
    pub with: Option<Vec<String>>,
    /// The room it rings in, by name.
    pub room: Option<String>,
}

impl Change {
    /// Is nothing asked for?
    pub fn is_empty(&self) -> bool {
        self.time.is_none() && self.days.is_none() && self.volume.is_none() && self.music.is_none() && self.length.is_none() && self.soft.is_none() && self.with.is_none() && self.room.is_none()
    }

    fn rings_with(&self) -> bool {
        self.with.as_ref().is_some_and(|w| !w.is_empty())
    }
}

/// What to put back when the speaker does not take the change.
#[derive(Default)]
struct Undo {
    /// The alarm's entry in the soft alarms before (None when it was not touched).
    soft: Option<Option<Soft>>,
    /// The alarm's own rules before, with their places in the rules file (None when it was not touched).
    rules: Option<Vec<(usize, Rule)>>,
}

use crate::domain::auto::Rule;

/// The rules file with this alarm's own rule replaced by `rule` (or taken away for None), in the place of the first one it
/// had so the order of the rules stays, and at the end for an alarm that had none. The rules of other alarms and the ones
/// written by hand are never touched. Says too whether an earlier rule hides it (the first rule that fits wins).
fn rules_after(rules: &[Rule], alarm: &Alarm, rule: Option<Rule>) -> (Vec<Rule>, bool) {
    let first = rules.iter().position(|r| alarm.owns(r));
    let mut out: Vec<Rule> = rules.iter().filter(|r| !alarm.owns(r)).cloned().collect();
    let mut hidden = false;
    if let Some(rule) = rule {
        let at = first.unwrap_or(out.len()).min(out.len());
        let window = rule.window;
        hidden = out[..at].iter().any(|r| r.trigger == Trigger::Any && window.zip(r.window).is_none_or(|(a, b)| a.overlaps(b)));
        out.insert(at, rule);
    }
    (out, hidden)
}

/// What the speaker has after a write that did not answer well.
#[derive(PartialEq)]
enum Is {
    /// The new alarm: it took the change.
    Changed,
    /// The old alarm: it did not.
    Same,
    Gone,
    Unknown,
}

fn kept_failed(e: Box<dyn std::error::Error + Send + Sync>) -> Box<dyn std::error::Error + Send + Sync> {
    if e.downcast_ref::<crate::app::ports::ListBusy>().is_some() {
        msg!("alarm-edit-busy").into()
    } else {
        msg!("alarm-edit-not-kept", why = e.to_string()).into()
    }
}

/// Change the alarm with this number as `change` says, and say what it came to.
///
/// `expected` is the alarm as the person last saw it (a window that kept a form open): when the speaker has it differently
/// now, or it is gone, nothing is written and the answer says so. The alarm is read again right before the write either way.
/// `runs` says where a soft start would keep climbing, for the words of the answer.
pub fn edit_under(ac: &dyn AlarmClock, store: &dyn Store, me: &Player, id: &str, expected: Option<&Alarm>, change: &Change, runs: soft::Where) -> R<String> {
    if change.is_empty() {
        return Err(msg!("alarm-edit-nothing").into());
    }
    let id = id.trim();
    let found = ac.alarms().map_err(|e| next_step(e))?;
    let Some(old) = found.alarms.into_iter().find(|a| !id.is_empty() && a.id == id) else {
        return Err(if expected.is_some() { msg!("alarm-edit-gone") } else { msg!("alarm-none", id = clean_text(id)) }.into());
    };
    if expected.is_some_and(|e| *e != old) {
        return Err(msg!("alarm-edit-changed").into());
    }
    let house = ac.rooms().ok();
    let room_name = |uuid: &str| -> String {
        if uuid == me.uuid {
            return clean_text(&me.room);
        }
        match house.as_ref().and_then(|h| h.iter().find(|p| p.uuid == uuid)) {
            Some(p) if !clean_text(&p.room).is_empty() => clean_text(&p.room),
            _ => other_room(),
        }
    };
    let here = old.room_uuid == me.uuid;
    let from_its_room = || -> Box<dyn std::error::Error + Send + Sync> {
        let command = format!("sonostune --room {} alarm edit {}", regroup::shell_word(&room_name(&old.room_uuid)), old.id);
        msg!("alarm-edit-from-its-room", room = room_name(&old.room_uuid), command = command).into()
    };
    if !here && (change.soft.is_some() || change.with.is_some()) {
        return Err(from_its_room());
    }

    // the room it moves to, looked up before anything is written
    let target: Option<Player> = match &change.room {
        None => None,
        Some(name) => {
            let all = ac.rooms().map_err(|e| next_step(e))?;
            match find_room(&all, name) {
                Found::One(p) => Some(p.clone()),
                Found::Several(_) => return Err(sentence(&msg!("auto-group-several", wanted = clean_text(name))).into()),
                Found::Nobody => {
                    let rooms = list_comma(&all.iter().map(|p| clean_text(&p.room)).collect::<Vec<_>>());
                    return Err(sentence(&msg!("rooms-no-room", wanted = clean_text(name), rooms = rooms)).into());
                }
            }
        }
    };
    let moving = target.as_ref().filter(|p| p.uuid != old.room_uuid);

    // what is ours next to the alarm, read only when this change can matter to it
    let schedule = change.time.is_some() || change.days.is_some() || change.length.is_some();
    let loud = change.volume.is_some() || change.soft.is_some() || change.rings_with() || moving.is_some();
    let soft_list: Option<Vec<Soft>> = if loud || !here {
        match store.load_soft() {
            Ok(l) => Some(l),
            Err(e) if loud && here => return Err(msg!("alarm-edit-soft-unreadable", why = e.to_string()).into()),
            Err(_) => None,
        }
    } else {
        None
    };
    let soft_now: Option<Soft> = soft_list.as_ref().and_then(|l| l.iter().find(|s| s.id == old.id && s.room == old.room_uuid).cloned());
    let soft_old: Option<Soft> = soft_now.clone().filter(|s| crate::domain::soft::is_ours(&old, s.to));
    let rules_file = if schedule || change.with.is_some() || moving.is_some() || !here {
        match store.load_auto() {
            Ok(f) => Some(f),
            Err(e) if old.linked() || change.with.is_some() => return Err(msg!("alarm-edit-rules-unreadable", why = e.to_string()).into()),
            Err(_) => None,
        }
    } else {
        None
    };
    let rules: &[Rule] = rules_file.as_ref().map(|f| f.rules.as_slice()).unwrap_or(&[]);
    let owned = rules.iter().any(|r| old.owns(r));
    if !here && (schedule || change.volume.is_some() || moving.is_some()) && (soft_old.is_some() || owned) {
        return Err(from_its_room());
    }
    if moving.is_some() && (soft_old.is_some() || owned || change.soft.is_some() || change.with.is_some()) {
        return Err(msg!("alarm-edit-move-linked", id = old.id.as_str()).into());
    }

    // the alarm as it will be
    let mut new = old.clone();
    if let Some(t) = change.time {
        new = new.with_time(t);
    }
    if let Some(d) = &change.days {
        new = new.with_days(d);
    }
    if let Some(m) = change.length {
        new = new.with_minutes(m);
    }
    match &change.music {
        Some(Some(p)) => new = new.with_program(p),
        Some(None) => new = new.with_chime(),
        None => {}
    }
    if let Some(p) = moving {
        new = new.with_room(&p.uuid);
    }

    // the volume, and the soft start that goes with it
    let ring_room = new.room_uuid.clone();
    let ceiling = if loud { crate::app::ceiling::standing(store, &ring_room)?.map(|c| c.clamp(0, 100) as u8) } else { None };
    let mut capped: Option<(u8, u8)> = None;
    let soft_len: Option<Duration> = match change.soft {
        Some(x) => x,
        None => soft_old.as_ref().map(|s| s.length),
    };
    let entry: Option<Soft> = match soft_len {
        Some(length) => {
            let rebuilt = soft_old.is_none() || change.volume.is_some();
            let asked = change.volume.or(soft_old.as_ref().map(|s| s.to)).or(old.volume_percent()).ok_or_else(|| msg!("alarm-edit-soft-needs-volume"))?;
            let to = if rebuilt { ceiling.map_or(asked, |c| asked.min(c)) } else { asked };
            if to < 2 {
                return Err(msg!("soft-volume-low", least = 2_i64, room = clean_text(&me.room)).into());
            }
            if rebuilt {
                if to < asked {
                    capped = Some((asked, to));
                }
                new = new.with_volume(crate::domain::soft::start_for(to));
            }
            Some(Soft { id: old.id.clone(), room: old.room_uuid.clone(), to, length })
        }
        None => {
            // no soft start: a soft alarm that was turned plain rings at the volume it climbed to
            let want = change.volume.or(soft_old.as_ref().map(|s| s.to)).or(if moving.is_some() { old.volume_percent() } else { None });
            if let Some(v) = want {
                let at = ceiling.map_or(v, |c| v.min(c));
                if at < v {
                    capped = Some((v, at));
                }
                new = new.with_volume(at);
            }
            None
        }
    };

    // the rooms that ring with it, and the rule that groups them
    let existing: Vec<String> = if here { old.rooms_with(rules) } else { Vec::new() };
    let rooms: Vec<String> = match &change.with {
        Some(w) if !w.is_empty() => pick_rooms(ac, me, w)?,
        Some(_) => Vec::new(),
        None => existing.clone(),
    };
    let rule: Option<Rule> = if rooms.is_empty() {
        if owned {
            new = new.with_linked(false);
        }
        None
    } else {
        if entry.is_some() {
            return Err(msg!("alarm-with-soft").into());
        }
        new = new.with_linked(true);
        let rule = new.group_rule(&rooms).ok_or_else(|| msg!("alarm-edit-with-once", id = old.id.as_str(), rooms = list_and(&rooms)))?;
        Some(Alarm::switched(&rule, new.enabled))
    };
    let (rules_next, hidden) = rules_after(rules, &new, rule.clone());
    let rules_write = rules_file.is_some() && here && rules_next != rules;
    let soft_write = soft_list.is_some() && here && entry != soft_now;
    if new == old && !soft_write && !rules_write {
        return Ok(msg!("alarm-edit-same", id = old.id.as_str()));
    }

    // our files first
    let mut undo = Undo::default();
    if soft_write {
        match soft::set_entry(store, &old.id, &old.room_uuid, entry.clone()) {
            Ok(before) => undo.soft = Some(before),
            Err(e) => return Err(kept_failed(e)),
        }
    }
    if rules_write {
        let kept = crate::app::ports::locked_change(store, AUTO_LIST, || {
            let mut file = store.load_auto()?;
            let before: Vec<(usize, Rule)> = file.rules.iter().cloned().enumerate().filter(|(_, r)| old.owns(r)).collect();
            file.rules = rules_after(&file.rules, &new, rule.clone()).0;
            store.save_auto(&file).map(|()| before)
        });
        match kept {
            Ok(before) => undo.rules = Some(before),
            Err(e) => {
                let _ = undo_files(store, &old, &undo);
                return Err(kept_failed(e));
            }
        }
    }

    // then the speaker
    if new != old {
        if let Err(e) = ac.update(&new) {
            if undo.soft.is_none() && undo.rules.is_none() {
                return Err(next_step(e));
            }
            // the speaker may have taken it and lost the answer: ask, and let our files follow what it has
            let state = match ac.alarms() {
                Ok(l) => match l.alarms.iter().find(|a| a.id == old.id) {
                    Some(a) if *a == new => Is::Changed,
                    Some(_) => Is::Same,
                    None => Is::Gone,
                },
                Err(_) => Is::Unknown,
            };
            if state != Is::Changed {
                let back = undo_files(store, &old, &undo);
                let command = "sonostune alarm list";
                let mut said = match state {
                    Is::Gone => msg!("alarm-edit-gone"),
                    Is::Unknown => msg!("alarm-edit-unsure", id = old.id.as_str(), command = command),
                    _ => next_step(e).to_string(),
                };
                if let Err(why) = back {
                    said = format!("{said} {}", msg!("alarm-edit-out-of-step", id = old.id.as_str(), why = why.to_string(), command = command));
                }
                return Err(said.into());
            }
        }
    }

    // what was done
    let shown = match &entry {
        Some(s) => new.with_volume(s.to),
        None => new.clone(),
    };
    let plays = match &change.music {
        Some(Some(p)) if !p.title.is_empty() => p.title.clone(),
        Some(Some(_)) => msg!("alarm-plays-chosen"),
        _ => new.plays(),
    };
    let row = Row { alarm: shown, room: (!new.room_uuid.is_empty() && new.room_uuid != me.uuid).then(|| room_name(&new.room_uuid)), with: Vec::new(), soft: None };
    let mut said = vec![msg!("alarm-edit-edited", id = old.id.as_str(), summary = row.summary_plays(plays))];
    if let Some((asked, level)) = capped {
        said.push(if entry.is_some() {
            msg!("soft-capped", asked = i64::from(asked), level = i64::from(level), room = room_name(&ring_room))
        } else {
            msg!("alarm-volume-capped", asked = i64::from(asked), level = i64::from(level), room = room_name(&ring_room))
        });
    }
    match (&entry, &soft_old) {
        (Some(s), before) if before.as_ref() != Some(s) => said.push(soft::added_text(runs, s.to, s.length, crate::domain::soft::start_for(s.to))),
        (None, Some(_)) => said.push(msg!("alarm-edit-not-soft", level = new.volume_percent().map_or(0, i64::from))),
        _ => {}
    }
    if rules_write {
        if rooms.is_empty() {
            said.push(msg!("alarm-with-rule-removed"));
        } else {
            said.extend(with_notes(me, &rooms, hidden));
        }
    }
    if !new.enabled {
        said.push(match runs {
            soft::Where::Command => msg!("alarm-edit-is-off", command = format!("sonostune alarm on {}", old.id)),
            _ => msg!("alarm-edit-is-off-window"),
        });
    }
    if change.days == Some(Recurrence::Once) {
        said.push(msg!("alarm-once-hint"));
    }
    Ok(said.join(" "))
}

/// Put our files back as they were before the change. Only this alarm's entry and rule are touched.
fn undo_files(store: &dyn Store, alarm: &Alarm, undo: &Undo) -> R<()> {
    let mut failed: Option<Box<dyn std::error::Error + Send + Sync>> = None;
    if let Some(before) = &undo.rules {
        let put = crate::app::ports::locked_change(store, AUTO_LIST, || {
            let mut file = store.load_auto()?;
            file.rules.retain(|r| !alarm.owns(r));
            for (at, rule) in before {
                file.rules.insert((*at).min(file.rules.len()), rule.clone());
            }
            store.save_auto(&file)
        });
        failed = put.err();
    }
    if let Some(before) = &undo.soft {
        if let Err(e) = soft::set_entry(store, &alarm.id, &alarm.room_uuid, before.clone()) {
            failed = failed.or(Some(e));
        }
    }
    failed.map_or(Ok(()), Err)
}

/// Silence the alarm that rings in this room now and ring again after `minutes`, and say what that means for this alarm.
/// Nothing ringing is a plain answer, not an error.
///
/// Not tried on a real speaker yet: the speaker's own SnoozeAlarm and GetRunningAlarmProperties (AVTransport) are used,
/// and they are not documented beyond their names.
pub fn snooze(ac: &dyn AlarmClock, store: &dyn Store, me: &Player, minutes: u16) -> R<String> {
    let Some(id) = ac.running_alarm().map_err(|e| next_step(e))? else {
        return Ok(msg!("alarm-snooze-nothing", room = clean_text(&me.room)));
    };
    ac.snooze(minutes).map_err(|e| next_step(e))?;
    let length = crate::domain::sleep::left(Duration::from_secs(u64::from(minutes) * 60));
    let alarm = ac.alarms().ok().and_then(|l| l.alarms.into_iter().find(|a| a.id == id));
    let mut said = vec![match &alarm {
        Some(a) => msg!("alarm-snooze-done", id = id.as_str(), time = a.time_words(), length = length),
        None => msg!("alarm-snooze-done-unknown", length = length),
    }];
    if let Ok(Some(now)) = ac.time_now() {
        let at = (u32::from(now.time.hour) * 60 + u32::from(now.time.minute) + u32::from(minutes)) % 1440;
        said.push(msg!("alarm-snooze-again", at = TimeOfDay { hour: (at / 60) as u8, minute: (at % 60) as u8 }.words()));
    }
    if let Some(a) = alarm.filter(|a| a.room_uuid == me.uuid) {
        if let Some(s) = store.load_soft().ok().and_then(|l| l.into_iter().find(|s| s.id == a.id && s.room == a.room_uuid && crate::domain::soft::is_ours(&a, s.to))) {
            said.push(msg!("alarm-snooze-soft", start = i64::from(crate::domain::soft::start_for(s.to))));
        }
        if let Ok(file) = store.load_auto() {
            let rooms = a.rooms_with(&file.rules);
            if !rooms.is_empty() {
                said.push(msg!("alarm-snooze-with", rooms = list_and(&rooms)));
            }
        }
    }
    Ok(said.join(" "))
}

#[cfg(test)]
mod tests;
