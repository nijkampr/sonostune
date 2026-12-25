//! Alarms: list them, make one, change one, turn one on or off, snooze the one that rings, remove one.
//!
//! The speaker's own alarms are used, so the Sonos app shows the same ones.
//! Times are the speaker's own clock; nothing here reads this computer's.

use super::favourites;
use super::ports::{AlarmClock, SaidNo, Speaker, Store};
use super::regroup;
use crate::domain::alarm::{Alarm, Program, Recurrence, TimeOfDay, GROUP_BEFORE};
use crate::domain::library::{self, Entry};
use crate::domain::now::clean_text;
use crate::domain::player::{find_room, Found};
use crate::domain::rooms::same;
use crate::domain::auto::Trigger;
use crate::domain::Player;
use crate::i18n::{list_and, list_comma, msg, sentence};
use crate::R;

use super::ports::change_auto;

mod edit;
pub use edit::{edit_under, snooze, Change};

/// What a person is told when the speaker answers no to the list.
pub fn cant_list() -> String {
    msg!("alarm-cant-list")
}
/// What a person is told when the speaker answers no to a change.
pub fn cant_change() -> String {
    msg!("alarm-cant-change")
}
/// Said for an alarm in a room we can't name (switched off, or not on the network right now).
pub fn other_room() -> String {
    msg!("alarm-other-room")
}

/// One alarm, and where it rings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub alarm: Alarm,
    /// None for an alarm in the room we control; the room's name for any other.
    pub room: Option<String>,
    /// The rooms the rules group with this alarm's room for it, by name. Empty when there are no such rules.
    pub with: Vec<String>,
    /// The soft start of this alarm (how loud it climbs to, and over how long), when it is one of ours that is still at its
    /// start volume. Only known for an alarm in this room, and only in `list_with`.
    pub soft: Option<crate::domain::soft::Soft>,
}

impl Row {
    /// "07:00, Mon to Fri, the Sonos chime at volume 25", then the room when it isn't this one.
    pub fn summary(&self) -> String {
        self.summary_plays(self.alarm.plays())
    }

    /// The same, saying `plays` for what it plays.
    fn summary_plays(&self, plays: String) -> String {
        let a = &self.alarm;
        let (time, days) = (a.time_words(), a.days().words());
        match (a.volume_percent(), self.room.as_deref()) {
            (None, None) => msg!("alarm-summary", time = time, days = days, plays = plays),
            (Some(v), None) => msg!("alarm-summary-volume", time = time, days = days, plays = plays, level = (v as i64)),
            (None, Some(room)) => msg!("alarm-summary-room", time = time, days = days, plays = plays, room = room),
            (Some(v), Some(room)) => msg!("alarm-summary-volume-room", time = time, days = days, plays = plays, level = (v as i64), room = room),
        }
    }
}

/// Every alarm in the house: this room's first, then the others by room.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    pub rows: Vec<Row>,
    /// Alarms the speaker listed that we couldn't read, so they can't be shown or changed here.
    pub unreadable: usize,
    /// The other rooms, by name, for choosing which ring with a new alarm. Empty when they can't be told.
    pub rooms: Vec<String>,
    /// The number of the alarm that rings in this room right now, in `list_with`. None when none does, or the speaker can't say.
    pub ringing: Option<String>,
}

pub fn list(ac: &dyn AlarmClock, me: &Player) -> R<Listing> {
    let found = ac.alarms().map_err(|e| next_step(e))?;
    // without names the other rooms still show, just not by name
    let rooms = ac.rooms().unwrap_or_default();
    let mut rows: Vec<Row> = found
        .alarms
        .into_iter()
        .map(|alarm| {
            let room = (alarm.room_uuid != me.uuid).then(|| match rooms.iter().find(|p| p.uuid == alarm.room_uuid) {
                Some(p) if !clean_text(&p.room).is_empty() => clean_text(&p.room),
                _ => other_room(),
            });
            Row { alarm, room, with: Vec::new(), soft: None }
        })
        .collect();
    rows.sort_by_cached_key(|r| (r.room.is_some(), r.room.clone(), r.alarm.start.clone(), r.alarm.id.parse::<u64>().unwrap_or(u64::MAX), r.alarm.id.clone()));
    let mut names: Vec<String> = rooms.iter().filter(|p| p.uuid != me.uuid).map(|p| clean_text(&p.room)).filter(|n| !n.is_empty()).collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup_by(|a, b| same(a, b));
    Ok(Listing { rows, unreadable: found.unreadable, rooms: names, ringing: None })
}

/// `list`, and for each alarm in this room that rings with other rooms, which rooms the rules group with it. A rules
/// file that can't be read leaves the names out.
pub fn list_with(ac: &dyn AlarmClock, store: &dyn Store, me: &Player) -> R<Listing> {
    let mut l = list(ac, me)?;
    if let Ok(file) = store.load_auto() {
        for r in l.rows.iter_mut().filter(|r| r.room.is_none() && r.alarm.linked()) {
            r.with = r.alarm.rooms_with(&file.rules);
        }
    }
    if let Ok(entries) = store.load_soft() {
        for r in l.rows.iter_mut().filter(|r| r.room.is_none()) {
            r.soft = entries.iter().find(|s| s.id == r.alarm.id && s.room == r.alarm.room_uuid && crate::domain::soft::is_ours(&r.alarm, s.to)).cloned();
        }
    }
    // one cheap question: a failure only means there is no Snooze to offer
    l.ringing = ac.running_alarm().ok().flatten().filter(|id| l.rows.iter().any(|r| r.room.is_none() && r.alarm.id == *id));
    Ok(l)
}

/// Find the favourite that was typed (its number or its name), before anything is made. It is looked up on the
/// speaker now, so one that was removed is said so here. The speaker's description of it stays in the
/// returned program, in memory.
pub fn resolve(sp: &dyn Speaker, query: &str) -> R<Program> {
    // what was typed is said back in the answer, so it is cleaned of control characters there
    let list = favourites::favourites(sp)?;
    Ok(Program::from_entry(library::pick(&list, "favourite", query).map_err(|e| clean_text(&e))?))
}

/// The favourite at `index` in `list`, for a window that showed the list and was asked for one by its place in it.
/// `title` is the name the window showed: when the list has changed since and the place no longer holds it,
/// nothing is picked and the answer says to pick again. Two favourites with the same name, or one named "2", are no problem.
pub fn program_at(list: &[Entry], index: usize, title: &str) -> R<Program> {
    match list.get(index) {
        Some(e) if e.title == title => Ok(Program::from_entry(e)),
        _ => Err(msg!("alarm-favourite-changed").into()),
    }
}

/// What the window's pick becomes after the favourites it shows were read again. `pick` is a place in `old` (None is the
/// chime). A list that did not change keeps it. Otherwise the pick is found again by its title, and only when that title is
/// there exactly once: a favourite that is gone, or whose name now appears twice, or a place that was never in `old`, is an
/// error that says to pick again. The chime is never the answer for a pick that was lost.
pub fn keep_pick(old: &[String], pick: Option<usize>, new: &[String]) -> Result<Option<usize>, String> {
    let Some(place) = pick else { return Ok(None) };
    let lost = || msg!("alarm-favourite-changed");
    let title = old.get(place).ok_or_else(lost)?;
    if old == new {
        return Ok(Some(place));
    }
    let mut found = new.iter().enumerate().filter(|(_, t)| *t == title).map(|(i, _)| i);
    match (found.next(), found.next()) {
        (Some(i), None) => Ok(Some(i)),
        _ => Err(lost()),
    }
}

/// What the window sends when "add" is pressed: the place and title of the pick, or nothing for the chime. A place the
/// list doesn't have is an error that says to pick again, never the chime.
pub fn pick_to_add(shown: &[String], pick: Option<usize>) -> Result<Option<(usize, String)>, String> {
    match pick {
        None => Ok(None),
        Some(i) => shown.get(i).map(|t| Some((i, t.clone()))).ok_or_else(|| msg!("alarm-favourite-changed")),
    }
}

/// Make an alarm in this room that plays `program` (the Sonos chime when there is none), and say what was made.
/// The name of the music is said, never its description.
pub fn add(ac: &dyn AlarmClock, me: &Player, time: TimeOfDay, days: &Recurrence, volume: u8, program: Option<&Program>) -> R<String> {
    Ok(make(ac, me, time, days, volume, program, false)?.0.join(" "))
}

/// `add`, in the sentences it says and the number the speaker gave the alarm (empty when it gave none). `linked` turns
/// on the speaker's "include grouped rooms" switch.
pub(super) fn make(ac: &dyn AlarmClock, me: &Player, time: TimeOfDay, days: &Recurrence, volume: u8, program: Option<&Program>, linked: bool) -> R<(Vec<String>, String)> {
    let mut alarm = Alarm::new(time, days, &me.uuid, volume).with_linked(linked);
    if let Some(p) = program {
        alarm = alarm.with_program(p);
    }
    alarm.id = ac.create(&alarm).map_err(|e| next_step(e))?;
    let id = alarm.id.clone();
    let row = Row { alarm, room: Some(clean_text(&me.room)), with: Vec::new(), soft: None };
    let plays = match program {
        Some(p) if !p.title.is_empty() => p.title.clone(),
        Some(_) => msg!("alarm-plays-chosen"),
        None => row.alarm.plays(),
    };
    let summary = row.summary_plays(plays);
    let mut said = vec![match row.alarm.id.as_str() {
        "" => msg!("alarm-added-no-id", summary = summary),
        id => msg!("alarm-added", id = id, summary = summary),
    }];
    said.push(msg!("alarm-stop-hint"));
    if *days == Recurrence::Once {
        said.push(msg!("alarm-once-hint"));
    }
    Ok((said, id))
}

/// `add`, with the alarm's own volume held under the room's volume ceiling when it has one, and a word about it. A
/// ceilings file that can't be read stops it before anything is made: the alarm would ring at a volume that may be
/// above a ceiling nobody could read. `with` names other rooms that ring too (see `add_grouped`); none is this room alone.
#[allow(clippy::too_many_arguments)]
pub fn add_under(ac: &dyn AlarmClock, store: &dyn Store, me: &Player, time: TimeOfDay, days: &Recurrence, volume: u8, program: Option<&Program>, with: &[String]) -> R<String> {
    let cap = super::ceiling::standing(store, &me.uuid)?.map(|c| c.clamp(0, 100) as u8);
    let (rings_at, capped) = match cap {
        Some(c) if volume > c => (c, true),
        _ => (volume, false),
    };
    let said = if with.is_empty() { add(ac, me, time, days, rings_at, program)? } else { add_grouped(ac, store, me, time, days, rings_at, program, with)? };
    Ok(if capped { format!("{said} {}", msg!("alarm-volume-capped", asked = i64::from(volume), level = i64::from(rings_at), room = clean_text(&me.room))) } else { said })
}

/// What was typed after --with: the words are put back together and cut at the commas, so "Kitchen, Bathroom" and
/// "Living Room, Kitchen" both read as the rooms they say.
pub fn parse_rooms(words: &[String]) -> Vec<String> {
    words.join(" ").split(',').map(|r| r.trim().to_string()).filter(|r| !r.is_empty()).collect()
}

/// The rooms that were asked for, by the names the speakers give them. A room that can't be found, that is named
/// twice by the house, or that is this room, is an error that says what to do; nothing is made before this passes.
fn pick_rooms(ac: &dyn AlarmClock, me: &Player, wanted: &[String]) -> R<Vec<String>> {
    let all = ac.rooms().map_err(|e| next_step(e))?;
    let pool: Vec<Player> = all.into_iter().filter(|p| p.uuid != me.uuid && !same(&p.room, &me.room)).collect();
    let mut names: Vec<String> = Vec::new();
    for w in wanted.iter().map(|w| w.trim()).filter(|w| !w.is_empty()) {
        if same(w, &me.room) {
            return Err(msg!("alarm-with-itself", room = clean_text(&me.room)).into());
        }
        let name = match find_room(&pool, w) {
            Found::One(p) => clean_text(&p.room),
            Found::Several(_) => return Err(sentence(&msg!("auto-group-several", wanted = clean_text(w))).into()),
            Found::Nobody => {
                let rooms = list_comma(&pool.iter().map(|p| clean_text(&p.room)).collect::<Vec<_>>());
                return Err(sentence(&msg!("rooms-no-room", wanted = clean_text(w), rooms = rooms)).into());
            }
        };
        if name.contains(',') {
            return Err(msg!("alarm-with-comma", room = name).into());
        }
        if !names.iter().any(|n| same(n, &name)) {
            names.push(name);
        }
    }
    if names.is_empty() {
        return Err(msg!("alarm-with-none").into());
    }
    Ok(names)
}

/// Make an alarm in this room that also rings in `with`: its "include grouped rooms" switch is turned on, and a rule is
/// added that groups those rooms with this one a few minutes before it rings and puts them back when it is over (the
/// rules machinery: app/rulegroup.rs). The grouping only happens while sonostune runs the rules, and the answer says
/// so. Everything is looked at before anything is made, and an alarm whose rule can't be kept is taken away again.
#[allow(clippy::too_many_arguments)]
fn add_grouped(ac: &dyn AlarmClock, store: &dyn Store, me: &Player, time: TimeOfDay, days: &Recurrence, volume: u8, program: Option<&Program>, with: &[String]) -> R<String> {
    let rooms = pick_rooms(ac, me, with)?;
    // a rule repeats every week: for an alarm that rings once it would group the rooms on days nothing rings
    let probe = Alarm::new(time, days, &me.uuid, volume);
    probe.group_rule(&rooms).ok_or_else(|| msg!("alarm-with-once"))?;
    // looked at before anything is made: a rules file that can't be read must not leave an alarm that nothing groups
    store.load_auto()?;
    let (mut said, id) = make(ac, me, time, days, volume, program, true)?;
    // the rule is marked with the alarm's number, so it is found again by that and by nothing else
    let Some(rule) = Alarm { id: id.clone(), ..probe }.group_rule(&rooms).filter(|_| !id.is_empty()) else {
        said.push(msg!("alarm-with-no-id", command = "sonostune alarm remove <number>"));
        return Ok(said.join(" "));
    };
    // the file is read again right before it is written: another sonostune may have changed it while the speaker made the alarm,
    // and only this rule is ours to add
    let window = rule.window;
    let kept = change_auto(store, |file| {
        // the first rule that fits wins: an earlier rule for the same time hides this one
        let hidden = file.rules.iter().any(|r| r.trigger == Trigger::Any && window.zip(r.window).is_none_or(|(a, b)| a.overlaps(b)));
        file.rules.push(rule);
        Ok((hidden, true))
    });
    let hidden = match kept {
        Ok(hidden) => hidden,
        Err(e) => {
            // the alarm would ring in its own room only: take it away again
            let gone = ac.destroy(&id).is_ok();
            let busy = e.downcast_ref::<super::ports::ListBusy>().is_some();
            return Err(if gone && busy { msg!("alarm-with-list-busy") } else if gone { msg!("alarm-with-not-kept", why = e.to_string()) } else { msg!("alarm-with-not-kept-alarm-stays", why = e.to_string(), command = "sonostune alarm list") }.into());
        }
    };
    said.extend(with_notes(me, &rooms, hidden));
    Ok(said.join(" "))
}

/// What a person is told about the rooms that ring with an alarm: which, when they join, and what has to keep running.
fn with_notes(me: &Player, rooms: &[String], hidden: bool) -> Vec<String> {
    let mut said = vec![
        msg!("alarm-with-added", rooms = list_and(rooms), room = clean_text(&me.room), minutes = i64::from(GROUP_BEFORE)),
        msg!("alarm-with-runs", command = format!("sonostune --room {} auto", regroup::shell_word(&clean_text(&me.room)))),
        msg!("alarm-with-service", room = clean_text(&me.room)),
    ];
    if hidden {
        said.push(msg!("alarm-with-hidden", command = "sonostune auto list"));
    }
    said
}

/// Turn an alarm on or off and leave everything else about it as it was.
pub fn set_enabled(ac: &dyn AlarmClock, id: &str, on: bool) -> R<String> {
    let a = find(ac, id)?;
    let key = if on { "is-on" } else { "is-off" };
    if a.enabled == on {
        return Ok(msg!("alarm-already", on = key, id = a.id.as_str(), time = a.time_words(), days = a.days().words()));
    }
    ac.update(&a.with_enabled(on)).map_err(|e| next_step(e))?;
    Ok(msg!("alarm-now", on = key, id = a.id.as_str(), time = a.time_words(), days = a.days().words()))
}

/// `remove`, and the rule that grouped other rooms for the alarm (the one marked with its number) goes too. Rules
/// written by hand are never touched. The alarm is gone either way: a rules file that can't be changed is said, with what to do.
pub fn remove_under(ac: &dyn AlarmClock, store: &dyn Store, me: &Player, id: &str) -> R<String> {
    let a = find(ac, id)?;
    let said = remove(ac, id)?;
    // the marker decides, not the speaker's switch: that may have been turned off in the Sonos app since
    if a.room_uuid != me.uuid {
        return Ok(said);
    }
    let stays = |said: String| Ok(format!("{said} {}", msg!("alarm-with-rule-stays", command = "sonostune auto list")));
    // an alarm that never rang with other rooms has no rule to look for: an unreadable file is only said for one that did
    let removed = change_auto(store, |file| {
        let before = file.rules.len();
        file.rules.retain(|r| !a.owns(r));
        let changed = file.rules.len() != before;
        Ok((changed, changed))
    });
    match removed {
        Ok(true) => Ok(format!("{said} {}", msg!("alarm-with-rule-removed"))),
        Ok(false) => Ok(said),
        Err(_) if a.linked() => stays(said),
        Err(_) => Ok(said),
    }
}

/// `set_enabled`, and the rule that groups other rooms for the alarm is switched on or off with it (kept in the rules
/// file with its rooms, marked `+off`, so turning the alarm on again brings it back). Only an alarm of this room that
/// rings with other rooms has such a rule. A rules file that can't be changed is said, with what to do: until then the
/// rooms still group (when the alarm is turned off) or don't (when it is turned on).
pub fn set_enabled_under(ac: &dyn AlarmClock, store: &dyn Store, me: &Player, id: &str, on: bool) -> R<String> {
    let a = find(ac, id)?;
    let said = set_enabled(ac, id, on)?;
    if a.room_uuid != me.uuid {
        return Ok(said);
    }
    let key = if on { "is-on" } else { "is-off" };
    let stuck = |said: String| Ok(format!("{said} {}", msg!("alarm-with-rule-not-switched", on = key, command = "sonostune auto list")));
    let switched = change_auto(store, |file| {
        let mut changed = false;
        for r in file.rules.iter_mut().filter(|r| a.owns(r) && r.off == on) {
            *r = Alarm::switched(r, on);
            changed = true;
        }
        Ok((changed, changed))
    });
    match switched {
        Ok(true) => Ok(format!("{said} {}", msg!("alarm-with-rule-switched", on = key))),
        Ok(false) => Ok(said),
        Err(_) if a.linked() => stuck(said),
        Err(_) => Ok(said),
    }
}

pub fn remove(ac: &dyn AlarmClock, id: &str) -> R<String> {
    let a = find(ac, id)?;
    ac.destroy(&a.id).map_err(|e| next_step(e))?;
    Ok(msg!("alarm-removed", id = a.id.as_str(), time = a.time_words(), days = a.days().words()))
}

/// The alarm with this number, as the speaker has it now.
fn find(ac: &dyn AlarmClock, id: &str) -> R<Alarm> {
    let id = id.trim();
    let found = ac.alarms().map_err(|e| next_step(e))?;
    found.alarms.into_iter().find(|a| !id.is_empty() && a.id == id).ok_or_else(|| {
        msg!("alarm-none", id = clean_text(id)).into()
    })
}

/// A speaker that answered no has already said what to do; any other failure means it wasn't reached.
fn next_step(e: Box<dyn std::error::Error + Send + Sync>) -> Box<dyn std::error::Error + Send + Sync> {
    if e.downcast_ref::<SaidNo>().is_some() {
        return e;
    }
    msg!("speaker-no-wifi").into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::FakeSpeaker;
    use crate::app::ports::{Speaker, AUTO_LIST};
    use crate::domain::library::Kind;

    fn at(h: u8, m: u8) -> TimeOfDay {
        TimeOfDay { hour: h, minute: m }
    }

    fn other(id: &str, start: &str, room: &str) -> Alarm {
        Alarm { id: id.into(), start: start.into(), ..Alarm::new(at(0, 0), &Recurrence::Daily, room, 30) }
    }

    #[test]
    fn nothing_listed_when_there_are_no_alarms() {
        let sp = FakeSpeaker::new();
        assert_eq!(list(&sp, sp.player()).unwrap(), Listing::default());
    }

    #[test]
    fn an_alarm_is_held_under_the_rooms_ceiling_and_says_so_and_never_raised_to_it() {
        use crate::app::fakes::MemStore;
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        store.save_ceilings(&crate::domain::ceiling::with(&[], &sp.player().uuid, "Fake Room", Some(25))).unwrap();
        let said = add_under(&sp, &store, sp.player(), at(7, 0), &Recurrence::Daily, 60, None, &[]).unwrap();
        assert!(said.contains("at volume 25") && said.contains("asked for volume 60") && said.contains("ceiling of 25"), "{said}");
        let quiet = add_under(&sp, &store, sp.player(), at(7, 5), &Recurrence::Daily, 10, None, &[]).unwrap();
        assert!(quiet.contains("at volume 10") && !quiet.contains("ceiling"), "{quiet}");
        let at_it = add_under(&sp, &store, sp.player(), at(7, 10), &Recurrence::Daily, 25, None, &[]).unwrap();
        assert!(!at_it.contains("ceiling"), "{at_it}");
        let volumes: Vec<u8> = list(&sp, sp.player()).unwrap().rows.iter().map(|r| r.alarm.volume.parse().unwrap()).collect();
        assert_eq!(volumes, [25, 10, 25]);
        // no ceiling: as asked
        let free = add_under(&sp, &MemStore::default(), sp.player(), at(8, 0), &Recurrence::Daily, 60, None, &[]).unwrap();
        assert!(free.contains("at volume 60"), "{free}");
    }

    #[test]
    fn an_alarm_is_not_made_when_the_ceilings_cannot_be_read() {
        use crate::app::fakes::MemStore;
        use std::sync::atomic::Ordering;
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        store.fail_ceiling_loads.store(true, Ordering::SeqCst);
        let e = add_under(&sp, &store, sp.player(), at(7, 0), &Recurrence::Daily, 60, None, &[]).unwrap_err().to_string();
        assert!(e.contains("ceilings.txt"), "{e}");
        assert!(sp.alarm_calls().is_empty(), "nothing was sent: {:?}", sp.alarm_calls());
    }

    #[test]
    fn an_added_alarm_is_in_this_room_and_plays_the_chime() {
        let sp = FakeSpeaker::new();
        let said = add(&sp, sp.player(), at(7, 30), &Recurrence::Weekdays, 20, None).unwrap();
        assert_eq!(said, "added alarm 1: 07:30, Mon to Fri, the Sonos chime at volume 20, in Fake Room. It is on. It rings for up to an hour. To stop it, pause the speaker or run sonostune pause.");
        let l = list(&sp, sp.player()).unwrap();
        assert_eq!(l.rows.len(), 1);
        assert_eq!(l.rows[0].room, None, "this room is not named");
        assert!(l.rows[0].alarm.enabled);
        assert_eq!(l.rows[0].alarm.program_uri, "x-rincon-buzzer:0");
        assert_eq!(l.rows[0].alarm.room_uuid, "RINCON_FAKE01400");
        assert_eq!(l.rows[0].alarm.recurrence, "WEEKDAYS");
        assert_eq!(l.rows[0].summary(), "07:30, Mon to Fri, the Sonos chime at volume 20");
    }

    const TOKEN: &str = "SA_RINCON9999_X_#Svc9999-0-Token";

    /// A favourite as the speaker lists it. Its description carries a made-up service descriptor.
    fn favourite(n: usize, title: &str, kind: Kind) -> Entry {
        Entry {
            id: format!("FV:2/{n}"),
            title: title.into(),
            uri: format!("x-sonosapi-stream:s{n}?sid=254&flags=8224&sn=0"),
            meta: format!("<DIDL-Lite xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><item id=\"R:{n}\"><dc:title>{title}</dc:title><desc id=\"cdudn\">{TOKEN}</desc></item></DIDL-Lite>"),
            kind,
            ..Default::default()
        }
    }

    #[test]
    fn an_alarm_with_a_favourite_hands_the_speaker_its_own_address_and_description_untouched() {
        let sp = FakeSpeaker::new();
        let fav = favourite(3, "Morning radio", Kind::Radio);
        sp.put_library(favourites::FAVOURITES, vec![favourite(1, "Jazz", Kind::Radio), fav.clone()]);
        let p = resolve(&sp, "morning").unwrap();
        let said = add(&sp, sp.player(), at(7, 30), &Recurrence::Weekdays, 20, Some(&p)).unwrap();
        assert_eq!(said, "added alarm 1: 07:30, Mon to Fri, Morning radio at volume 20, in Fake Room. It is on. It rings for up to an hour. To stop it, pause the speaker or run sonostune pause.");
        let made = &sp.stored_alarms()[0];
        assert_eq!((made.program_uri.as_str(), made.program_meta.as_str()), (fav.uri.as_str(), fav.meta.as_str()), "byte for byte");
        assert_eq!((made.recurrence.as_str(), made.play_mode.as_str(), made.include_linked.as_str()), ("WEEKDAYS", "NORMAL", "0"));
        // what the list says is the name and nothing else
        let l = list(&sp, sp.player()).unwrap();
        assert_eq!(l.rows[0].summary(), "07:30, Mon to Fri, Morning radio at volume 20");
        for text in [said, l.rows[0].summary(), format!("{made:?}"), format!("{p:?}")] {
            assert!(!text.contains(TOKEN) && !text.contains("cdudn") && !text.contains("sid=254"), "{text}");
        }
    }

    #[test]
    fn a_favourite_picked_by_number_or_name_is_that_favourite() {
        let sp = FakeSpeaker::new();
        sp.put_library(favourites::FAVOURITES, vec![favourite(1, "Jazz", Kind::Radio), favourite(2, "Rock", Kind::Radio)]);
        let uri_of = |p: &Program| Alarm::new(at(7, 0), &Recurrence::Once, "R", 20).with_program(p).program_uri;
        assert_eq!(uri_of(&resolve(&sp, "2").unwrap()), favourite(2, "Rock", Kind::Radio).uri);
        assert_eq!(uri_of(&resolve(&sp, " rock ").unwrap()), favourite(2, "Rock", Kind::Radio).uri);
    }

    #[test]
    fn the_window_picks_by_place_so_a_title_that_is_a_number_or_a_twin_is_the_right_one() {
        let (a, b, c) = (favourite(1, "2", Kind::Radio), favourite(2, "Jazz", Kind::Radio), favourite(3, "Jazz", Kind::Radio));
        let list = vec![a.clone(), b.clone(), c.clone()];
        let uri_of = |p: Program| Alarm::new(at(7, 0), &Recurrence::Once, "R", 20).with_program(&p).program_uri;
        assert_eq!(uri_of(program_at(&list, 0, "2").unwrap()), a.uri, "a favourite called 2 is not the second one");
        assert_eq!(uri_of(program_at(&list, 1, "Jazz").unwrap()), b.uri);
        assert_eq!(uri_of(program_at(&list, 2, "Jazz").unwrap()), c.uri, "the twin is reachable");
        // by name the twins are refused, by place they are not
        let sp = FakeSpeaker::new();
        sp.put_library(favourites::FAVOURITES, list.clone());
        assert!(resolve(&sp, "Jazz").unwrap_err().to_string().contains("More than one favourite matches"));
        assert_eq!(uri_of(resolve(&sp, "2").unwrap()), b.uri, "typed, 2 is the second place");
    }

    fn names(n: &[&str]) -> Vec<String> {
        n.iter().map(|s| s.to_string()).collect()
    }
    const CHANGED: &str = "The favourites changed on the speaker. Pick the favourite again, then add the alarm.";

    #[test]
    fn a_pick_is_found_again_when_the_list_changes_and_never_becomes_the_chime() {
        let old = names(&["Jazz", "Rock", "Pop"]);
        assert_eq!(keep_pick(&old, None, &names(&["x"])), Ok(None), "the chime stays the chime");
        assert_eq!(keep_pick(&old, Some(1), &old), Ok(Some(1)), "nothing changed");
        assert_eq!(keep_pick(&old, Some(1), &names(&["New", "Jazz", "Rock", "Pop"])), Ok(Some(2)), "it moved one place");
        assert_eq!(keep_pick(&old, Some(1), &names(&["Jazz", "Pop"])), Err(CHANGED.to_string()), "Rock was removed");
        assert_eq!(keep_pick(&old, Some(0), &names(&["Pop", "Rock"])), Err(CHANGED.to_string()), "Jazz is gone");
        assert_eq!(keep_pick(&old, Some(1), &names(&["Rock", "Jazz", "Rock"])), Err(CHANGED.to_string()), "a second Rock appeared: which one was meant?");
        assert_eq!(keep_pick(&old, Some(3), &old), Err(CHANGED.to_string()), "a place the list never had");
        assert_eq!(keep_pick(&old, Some(1), &[]), Err(CHANGED.to_string()), "the list is empty now");
        // twins that were there all along and did not change keep their place; once the list changes they are asked again
        let twins = names(&["Jazz", "Jazz"]);
        assert_eq!(keep_pick(&twins, Some(1), &twins), Ok(Some(1)));
        assert_eq!(keep_pick(&twins, Some(1), &names(&["Jazz", "Jazz", "Rock"])), Err(CHANGED.to_string()));
    }

    #[test]
    fn an_add_with_a_place_the_list_does_not_have_is_an_error_not_the_chime() {
        let shown = names(&["Jazz", "Rock"]);
        assert_eq!(pick_to_add(&shown, None), Ok(None));
        assert_eq!(pick_to_add(&shown, Some(1)), Ok(Some((1, "Rock".to_string()))));
        assert_eq!(pick_to_add(&shown, Some(2)), Err(CHANGED.to_string()));
        assert_eq!(pick_to_add(&[], Some(0)), Err(CHANGED.to_string()));
    }

    #[test]
    fn a_list_that_changed_since_the_window_showed_it_picks_nothing_and_says_so() {
        let list = vec![favourite(1, "Jazz", Kind::Radio), favourite(2, "Rock", Kind::Radio)];
        for (index, title) in [(1, "Jazz"), (5, "Rock"), (0, "Rock\x1b[2J"), (0, "")] {
            let e = program_at(&list, index, title).unwrap_err().to_string();
            assert_eq!(e, "The favourites changed on the speaker. Pick the favourite again, then add the alarm.", "{index} {title:?}");
        }
        assert!(program_at(&[], 0, "Jazz").is_err());
    }

    #[test]
    fn a_favourite_that_is_gone_says_so_and_makes_no_alarm() {
        let sp = FakeSpeaker::new();
        let none = resolve(&sp, "Jazz").unwrap_err().to_string();
        assert_eq!(none, "There are no Sonos favourites yet. Add one in the Sonos app, then try again.");
        sp.put_library(favourites::FAVOURITES, vec![favourite(1, "Jazz", Kind::Radio), favourite(2, "Jazz Classics", Kind::Radio)]);
        let gone = resolve(&sp, "Blues\x1b[2J").unwrap_err().to_string();
        assert!(gone.starts_with("No favourite is called ") && gone.ends_with("Run sonostune favourites to see the list."), "{gone}");
        assert!(!gone.contains('\x1b'));
        assert!(resolve(&sp, "ja").unwrap_err().to_string().contains("More than one favourite matches"), "two match and none is exact");
        assert!(resolve(&sp, "9").unwrap_err().to_string().starts_with("There is no favourite number 9."));
        assert!(sp.stored_alarms().is_empty() && sp.alarm_calls().is_empty());
    }

    #[test]
    fn a_speaker_that_says_no_to_an_alarm_with_music_keeps_its_alarms() {
        let sp = FakeSpeaker::new();
        sp.put_library(favourites::FAVOURITES, vec![favourite(1, "Jazz", Kind::Radio)]);
        let p = resolve(&sp, "Jazz").unwrap();
        sp.refuse_alarm_changes(true);
        assert_eq!(add(&sp, sp.player(), at(7, 0), &Recurrence::Daily, 20, Some(&p)).unwrap_err().to_string(), cant_change());
        assert!(sp.stored_alarms().is_empty());
    }

    #[test]
    fn a_one_off_alarm_says_it_rings_once() {
        let sp = FakeSpeaker::new();
        let said = add(&sp, sp.player(), at(6, 0), &Recurrence::Once, 20, None).unwrap();
        assert!(said.contains("Once") && said.contains("up to an hour") && said.ends_with("It rings once. Add --days daily or --days mon,wed to repeat it."), "{said}");
    }

    #[test]
    fn other_rooms_are_listed_after_this_one_with_their_name() {
        let sp = FakeSpeaker::new();
        sp.set_rooms(&[("RINCON_K", "Kitchen"), ("RINCON_B", "Be\x1b[2Jd")]);
        sp.put_alarm(other("5", "06:00:00", "RINCON_K"));
        sp.put_alarm(other("6", "05:00:00", "RINCON_GONE"));
        sp.put_alarm(other("7", "09:00:00", "RINCON_FAKE01400"));
        sp.put_alarm(other("8", "08:00:00", "RINCON_B"));
        sp.put_alarm(other("9", "06:00:00", "RINCON_FAKE01400"));
        let l = list(&sp, sp.player()).unwrap();
        let shown: Vec<(&str, Option<&str>)> = l.rows.iter().map(|r| (r.alarm.id.as_str(), r.room.as_deref())).collect();
        assert_eq!(
            shown,
            [("9", None), ("7", None), ("8", Some("Be[2Jd")), ("5", Some("Kitchen")), ("6", Some("another room"))],
            "this room first by time, then rooms by name, rooms we can't name last; a room we can't name is plain words, never its code"
        );
        assert_eq!(l.rows[3].summary(), "06:00, Every day, the Sonos chime at volume 30, in Kitchen");
    }

    #[test]
    fn rooms_we_cannot_look_up_do_not_stop_the_list() {
        let sp = FakeSpeaker::new();
        sp.put_alarm(other("5", "06:00:00", "RINCON_K"));
        sp.fail_alarm_rooms(true);
        let l = list(&sp, sp.player()).unwrap();
        assert_eq!(l.rows[0].room.as_deref(), Some("another room"));
    }

    #[test]
    fn alarms_with_no_number_are_counted_not_hidden() {
        let sp = FakeSpeaker::new();
        sp.set_unreadable(2);
        assert_eq!(list(&sp, sp.player()).unwrap().unreadable, 2);
    }

    #[test]
    fn on_and_off_change_only_the_flag() {
        let sp = FakeSpeaker::new();
        let mut a = other("14", "07:00:00", "RINCON_FAKE01400");
        a.program_uri = "x-rincon-cpcontainer:1006206cplaylist%3a1".into();
        a.program_meta = "<DIDL-Lite><dc:title>Morning &amp; Coffee</dc:title></DIDL-Lite>".into();
        a.recurrence = "ON_0123456".into();
        a.duration = "02:00:00".into();
        a.play_mode = "SHUFFLE_NOREPEAT".into();
        a.include_linked = "1".into();
        sp.put_alarm(a.clone());
        assert_eq!(set_enabled(&sp, "14", false).unwrap(), "alarm 14 (07:00, Every day) is now off.");
        assert_eq!(sp.stored_alarms(), [a.with_enabled(false)], "everything else, down to the metadata, is as it was");
        assert_eq!(set_enabled(&sp, " 14 ", true).unwrap(), "alarm 14 (07:00, Every day) is now on.");
        assert_eq!(sp.stored_alarms(), [a.clone()]);
        assert_eq!(sp.alarm_calls(), ["update 14", "update 14"]);
    }

    #[test]
    fn already_on_or_off_is_said_and_not_sent() {
        let sp = FakeSpeaker::new();
        sp.put_alarm(other("14", "07:00:00", "RINCON_FAKE01400"));
        assert_eq!(set_enabled(&sp, "14", true).unwrap(), "alarm 14 (07:00, Every day) is already on.");
        assert!(sp.alarm_calls().is_empty());
    }

    #[test]
    fn removing_takes_it_away_and_says_which() {
        let sp = FakeSpeaker::new();
        sp.put_alarm(other("14", "07:00:00", "RINCON_FAKE01400"));
        sp.put_alarm(other("15", "08:00:00", "RINCON_FAKE01400"));
        assert_eq!(remove(&sp, "14").unwrap(), "removed alarm 14 (07:00, Every day)");
        assert_eq!(sp.stored_alarms().iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["15"]);
        assert_eq!(sp.alarm_calls(), ["destroy 14"]);
    }

    #[test]
    fn an_unknown_number_says_what_to_do_and_changes_nothing() {
        let sp = FakeSpeaker::new();
        sp.put_alarm(other("14", "07:00:00", "RINCON_FAKE01400"));
        for bad in ["99", "", " ", "1x", "14 15", "-1", "\x1b[2J"] {
            for e in [set_enabled(&sp, bad, false).unwrap_err().to_string(), remove(&sp, bad).unwrap_err().to_string()] {
                assert!(e.starts_with("There is no alarm ") && e.ends_with("Run sonostune alarm list to see the alarms."), "{bad:?}: {e}");
                assert!(!e.contains('\x1b'));
            }
        }
        assert_eq!(sp.stored_alarms().len(), 1);
        assert!(sp.alarm_calls().is_empty());
    }

    #[test]
    fn a_speaker_that_says_no_keeps_its_alarms_and_says_what_to_do() {
        let sp = FakeSpeaker::new();
        sp.put_alarm(other("14", "07:00:00", "RINCON_FAKE01400"));
        sp.refuse_alarm_changes(true);
        assert_eq!(add(&sp, sp.player(), at(7, 0), &Recurrence::Daily, 20, None).unwrap_err().to_string(), cant_change());
        assert_eq!(set_enabled(&sp, "14", false).unwrap_err().to_string(), cant_change());
        assert_eq!(remove(&sp, "14").unwrap_err().to_string(), cant_change());
        sp.refuse_alarm_changes(false);
        sp.refuse_alarms(true);
        assert_eq!(list(&sp, sp.player()).unwrap_err().to_string(), cant_list());
        assert_eq!(set_enabled(&sp, "14", false).unwrap_err().to_string(), cant_list(), "it can't even be looked up");
        assert!(cant_change().contains("Sonos app") && cant_list().contains("Sonos app"));
        sp.refuse_alarms(false);
        assert_eq!(sp.stored_alarms().len(), 1);
        assert!(sp.stored_alarms()[0].enabled);
    }

    #[test]
    fn a_speaker_that_cannot_be_reached_says_to_check_the_wifi() {
        let sp = FakeSpeaker::new();
        sp.put_alarm(other("14", "07:00:00", "RINCON_FAKE01400"));
        sp.cut_alarms(true);
        for e in [
            list(&sp, sp.player()).unwrap_err(),
            add(&sp, sp.player(), at(7, 0), &Recurrence::Daily, 20, None).unwrap_err(),
            set_enabled(&sp, "14", false).unwrap_err(),
            remove(&sp, "14").unwrap_err(),
        ] {
            assert_eq!(e.to_string(), msg!("speaker-no-wifi"));
        }
        assert_eq!(sp.stored_alarms().len(), 1);
    }

    #[test]
    fn the_room_name_is_cleaned() {
        let sp = FakeSpeaker::with_room("Kit\x1b[2Jchen");
        let said = add(&sp, sp.player(), at(7, 0), &Recurrence::Daily, 20, None).unwrap();
        assert!(said.contains("in Kit[2Jchen. It is on."), "{said}");
    }

    // ------------------------------------------------------------ an alarm that rings in several rooms

    use crate::app::auto::{Auto, GRACE};
    use crate::app::fakes::MemStore;
    use crate::app::recover::{self, Recovery};
    use crate::domain::auto::Rule;
    use std::sync::atomic::Ordering;
    use std::time::Duration;

    const KITCHEN: &str = "RINCON_K";
    const OFFICE: &str = "RINCON_O";
    const ME: &str = "RINCON_FAKE01400";
    /// 06:57, three minutes before the alarm.
    const BEFORE: u16 = 6 * 60 + 57;

    /// Three rooms, each on its own: the speaker under test ("Fake Room"), Kitchen and Office.
    fn house() -> (FakeSpeaker, MemStore) {
        let sp = FakeSpeaker::new();
        let rooms: Vec<Player> = [(ME, "Fake Room"), (KITCHEN, "Kitchen"), (OFFICE, "Office")]
            .iter()
            .enumerate()
            .map(|(i, (uuid, room))| Player { address: format!("192.0.2.{}", 20 + i), uuid: uuid.to_string(), room: room.to_string() })
            .collect();
        for p in &rooms {
            sp.knows(&p.address, &p.uuid);
        }
        sp.set_layout_rooms(rooms);
        sp.set_rooms(&[(ME, "Fake Room"), (KITCHEN, "Kitchen"), (OFFICE, "Office")]);
        (sp, MemStore::default())
    }

    fn with(rooms: &[&str]) -> Vec<String> {
        rooms.iter().map(|r| r.to_string()).collect()
    }

    fn weekday_alarm(sp: &FakeSpeaker, store: &MemStore, rooms: &[&str]) -> String {
        add_under(sp, store, sp.player(), at(7, 0), &Recurrence::Weekdays, 25, None, &with(rooms)).unwrap()
    }

    fn rules_of(store: &MemStore) -> Vec<String> {
        store.load_auto().unwrap().rules.iter().map(Rule::to_line).collect()
    }

    fn mates(sp: &FakeSpeaker) -> Vec<String> {
        sp.state().grouped_with
    }

    #[test]
    fn what_was_typed_after_with_is_cut_at_the_commas() {
        assert_eq!(parse_rooms(&with(&["Kitchen,", "Bathroom"])), ["Kitchen", "Bathroom"]);
        assert_eq!(parse_rooms(&with(&["Living", "Room,", "Kitchen"])), ["Living Room", "Kitchen"]);
        assert_eq!(parse_rooms(&with(&["Kitchen,Bathroom,"])), ["Kitchen", "Bathroom"]);
        assert!(parse_rooms(&with(&[" , "])).is_empty());
        assert!(parse_rooms(&[]).is_empty());
    }

    #[test]
    fn an_alarm_with_rooms_turns_the_switch_on_and_adds_the_rule_that_groups_them() {
        let (sp, store) = house();
        let said = weekday_alarm(&sp, &store, &["kitchen", "Office"]);
        assert!(said.starts_with("added alarm "), "{said}");
        assert!(said.contains("It also rings in Kitchen and Office. 3 minutes before it starts, they join Fake Room, and afterwards they go back to their own groups."), "{said}");
        let command = format!("sonostune --room {} auto", regroup::shell_word("Fake Room"));
        assert!(said.contains(&format!("keep {command} running on a computer that stays on.")), "{said}");
        assert!(said.contains("the background service instead, it runs the rules only for the room you picked last, so the other rooms join only while Fake Room is that room."), "{said}");
        assert!(!said.contains("Another rule"), "no other rule covers the time: {said}");
        let stored = sp.stored_alarms();
        assert_eq!(stored.len(), 1);
        assert!(stored[0].linked(), "the speaker's switch is on");
        assert_eq!(stored[0].recurrence, "WEEKDAYS");
        assert_eq!(rules_of(&store), ["any 06:57-08:00 +lead Kitchen, Office +days weekdays +alarm 1"]);
    }

    #[test]
    fn a_rule_added_by_another_sonostune_while_the_alarm_is_made_is_not_lost() {
        use crate::app::fakes::Racing;
        let (sp, store) = house();
        let theirs = Rule::parse_line("any 12:00-13:00 late").unwrap();
        let racing = Racing::after_create(&sp, || {
            let mut file = store.load_auto().unwrap();
            file.rules.push(theirs.clone());
            store.save_auto(&file).unwrap();
        });
        add_under(&racing, &store, sp.player(), at(7, 0), &Recurrence::Weekdays, 25, None, &with(&["Kitchen"])).unwrap();
        assert_eq!(rules_of(&store), ["any 12:00-13:00 late", "any 06:57-08:00 +lead Kitchen +days weekdays +alarm 1"], "both rules are kept");
    }

    #[test]
    fn a_lock_that_cannot_be_looked_at_is_not_called_busy_and_the_alarm_goes_away_again() {
        let (sp, store) = house();
        // an earlier alarm with its rule
        weekday_alarm(&sp, &store, &["Kitchen"]);
        let rules = rules_of(&store);
        store.fail_locks.store(true, std::sync::atomic::Ordering::SeqCst);
        let e = add_under(&sp, &store, sp.player(), at(8, 0), &Recurrence::Weekdays, 25, None, &with(&["Office"])).unwrap_err().to_string();
        assert!(e.contains("was not made") && e.contains("settings folder") && e.contains("can't open the lock file"), "{e}");
        assert!(!e.contains("another copy") && !e.contains("Wait a moment"), "waiting would never help: {e}");
        assert_eq!(sp.stored_alarms().iter().map(|a| a.id.clone()).collect::<Vec<_>>(), ["1"], "only the earlier alarm is left");
        assert_eq!(rules_of(&store), rules);
    }

    #[test]
    fn a_rules_file_that_stays_busy_keeps_no_rule_and_takes_the_alarm_away_again() {
        let (sp, store) = house();
        store.foreign.lock().unwrap().push(AUTO_LIST.to_string());
        let e = add_under(&sp, &store, sp.player(), at(7, 0), &Recurrence::Weekdays, 25, None, &with(&["Kitchen"])).unwrap_err().to_string();
        assert!(e.contains("was not made") && e.contains("another copy of sonostune") && e.contains("Wait a moment"), "{e}");
        assert!(!e.contains("settings folder"), "a busy list is not a folder that can't be written: {e}");
        assert!(sp.stored_alarms().is_empty() && rules_of(&store).is_empty());
    }

    #[test]
    fn a_busy_rules_file_leaves_an_earlier_alarm_and_its_rule_alone() {
        let (sp, store) = house();
        weekday_alarm(&sp, &store, &["Kitchen"]);
        let rules = rules_of(&store);
        store.foreign.lock().unwrap().push(AUTO_LIST.to_string());
        let e = add_under(&sp, &store, sp.player(), at(8, 0), &Recurrence::Weekdays, 25, None, &with(&["Office"])).unwrap_err().to_string();
        assert!(e.contains("another copy of sonostune"), "{e}");
        assert_eq!(sp.stored_alarms().iter().map(|a| a.id.clone()).collect::<Vec<_>>(), ["1"]);
        assert_eq!(rules_of(&store), rules);
    }

    #[test]
    fn removing_or_switching_an_alarm_leaves_its_rule_alone_while_the_rules_file_is_in_use() {
        let (sp, store) = house();
        weekday_alarm(&sp, &store, &["Kitchen"]);
        let rules = rules_of(&store);
        store.foreign.lock().unwrap().push(AUTO_LIST.to_string());
        let said = set_enabled_under(&sp, &store, sp.player(), "1", false).unwrap();
        assert!(said.contains("auto list"), "the rule is not switched, and the person is told what to do: {said}");
        assert_eq!(rules_of(&store), rules);
        let said = remove_under(&sp, &store, sp.player(), "1").unwrap();
        assert!(said.contains("auto list"), "{said}");
        assert_eq!(rules_of(&store), rules);
    }

    #[test]
    fn an_alarm_without_rooms_leaves_the_switch_and_the_rules_alone() {
        let (sp, store) = house();
        add_under(&sp, &store, sp.player(), at(7, 0), &Recurrence::Weekdays, 25, None, &[]).unwrap();
        assert!(!sp.stored_alarms()[0].linked());
        assert!(rules_of(&store).is_empty());
        assert_eq!(store.auto_version(), 0);
    }

    #[test]
    fn a_room_that_cannot_be_used_stops_everything_before_an_alarm_is_made() {
        let (sp, store) = house();
        let go = |rooms: &[&str], days: Recurrence| add_under(&sp, &store, sp.player(), at(7, 0), &days, 25, None, &with(rooms)).unwrap_err().to_string();
        let e = go(&["Kitchen", "Garage"], Recurrence::Daily);
        assert!(e.starts_with("there's no room called 'Garage' here. Rooms: Kitchen, Office."), "{e}");
        let e = go(&["fake room"], Recurrence::Daily);
        assert!(e.contains("Fake Room is the room the alarm is in. Name the other rooms"), "{e}");
        let e = go(&[" "], Recurrence::Daily);
        assert!(e.contains("--with needs the names of other rooms"), "{e}");
        let e = go(&["Kitchen"], Recurrence::Once);
        assert!(e.contains("An alarm that rings once can't bring other rooms in") && e.contains("--days weekdays"), "{e}");
        assert!(sp.stored_alarms().is_empty(), "nothing was made");
        assert!(rules_of(&store).is_empty());
    }

    #[test]
    fn two_rooms_with_the_same_name_are_not_guessed() {
        let (sp, store) = house();
        sp.set_rooms(&[(ME, "Fake Room"), (KITCHEN, "Kitchen"), ("RINCON_K2", "kitchen")]);
        let e = add_under(&sp, &store, sp.player(), at(7, 0), &Recurrence::Daily, 25, None, &with(&["Kitchen"])).unwrap_err().to_string();
        assert!(e.contains("two rooms are called 'Kitchen'"), "{e}");
        assert!(sp.stored_alarms().is_empty());
    }

    #[test]
    fn rooms_that_cannot_be_looked_up_say_what_to_do_and_make_nothing() {
        let (sp, store) = house();
        sp.fail_alarm_rooms(true);
        let e = add_under(&sp, &store, sp.player(), at(7, 0), &Recurrence::Daily, 25, None, &with(&["Kitchen"])).unwrap_err().to_string();
        assert_eq!(e, crate::i18n::msg!("speaker-no-wifi"));
        assert!(sp.stored_alarms().is_empty());
    }

    #[test]
    fn rules_that_cannot_be_read_or_kept_leave_no_alarm_behind() {
        let (sp, store) = house();
        store.fail_auto_loads.store(true, Ordering::SeqCst);
        assert!(add_under(&sp, &store, sp.player(), at(7, 0), &Recurrence::Daily, 25, None, &with(&["Kitchen"])).is_err());
        assert!(sp.stored_alarms().is_empty(), "unread rules stop it before anything is made");
        store.fail_auto_loads.store(false, Ordering::SeqCst);
        store.fail_auto_saves.store(true, Ordering::SeqCst);
        let e = add_under(&sp, &store, sp.player(), at(7, 0), &Recurrence::Daily, 25, None, &with(&["Kitchen"])).unwrap_err().to_string();
        assert!(e.starts_with("The alarm was not made, because sonostune couldn't keep the grouping (can't write auto.txt)."), "{e}");
        assert!(sp.stored_alarms().is_empty(), "the alarm is taken away again");
        // and when it can't be taken away either, that is said, with how to find it
        sp.refuse_alarm_destroy(true);
        let e = add_under(&sp, &store, sp.player(), at(7, 0), &Recurrence::Daily, 25, None, &with(&["Kitchen"])).unwrap_err().to_string();
        assert!(e.contains("could not be taken away again") && e.contains("sonostune alarm list"), "{e}");
    }

    #[test]
    fn an_earlier_rule_for_that_time_is_said_and_every_alarm_gets_a_rule_of_its_own() {
        let (sp, store) = house();
        let mut file = store.load_auto().unwrap();
        file.rules.push(Rule::parse_line("any 06:00-09:00 Late").unwrap());
        store.save_auto(&file).unwrap();
        let said = weekday_alarm(&sp, &store, &["Kitchen"]);
        assert!(said.contains("Another rule covers the same time, and the first rule that fits wins") && said.contains("sonostune auto list"), "{said}");
        weekday_alarm(&sp, &store, &["Kitchen"]);
        let rules = rules_of(&store);
        assert_eq!(rules.len(), 3, "each alarm has its own rule: {rules:?}");
        assert!(rules[1].ends_with("+alarm 1") && rules[2].ends_with("+alarm 2"), "{rules:?}");
        assert_eq!(sp.stored_alarms().len(), 2);
    }

    #[test]
    fn the_list_names_the_rooms_an_alarm_rings_in_and_says_so_for_one_made_in_the_sonos_app() {
        let (sp, store) = house();
        weekday_alarm(&sp, &store, &["Kitchen", "Office"]);
        sp.put_alarm(Alarm { id: "90".into(), ..Alarm::new(at(8, 15), &Recurrence::Daily, ME, 20).with_linked(true) });
        sp.put_alarm(Alarm { id: "91".into(), ..Alarm::new(at(9, 0), &Recurrence::Daily, ME, 20) });
        let l = list_with(&sp, &store, sp.player()).unwrap();
        assert_eq!(l.rooms, ["Kitchen", "Office"], "the other rooms, for the window's picker");
        let by = |id: &str| l.rows.iter().find(|r| r.alarm.id == id).unwrap().clone();
        let ours = l.rows.iter().find(|r| r.alarm.time_words() == "07:00").unwrap();
        assert_eq!(ours.with, ["Kitchen", "Office"]);
        assert!(by("90").alarm.linked() && by("90").with.is_empty(), "a switch with no rule of ours: whichever rooms are grouped then");
        assert!(!by("91").alarm.linked() && by("91").with.is_empty());
        // without the rules file the alarm is still listed, just without the names
        store.fail_auto_loads.store(true, Ordering::SeqCst);
        assert!(list_with(&sp, &store, sp.player()).unwrap().rows.iter().all(|r| r.with.is_empty()));
    }

    #[test]
    fn removing_the_alarm_removes_only_its_own_rule() {
        let (sp, store) = house();
        weekday_alarm(&sp, &store, &["Kitchen"]);
        weekday_alarm(&sp, &store, &["Kitchen"]);
        let mut file = store.load_auto().unwrap();
        file.rules.push(Rule::parse_line("any 22:00-23:00 Late").unwrap());
        store.save_auto(&file).unwrap();
        let said = remove_under(&sp, &store, sp.player(), "1").unwrap();
        assert!(said.starts_with("removed alarm") && said.ends_with("The grouping is removed too."), "{said}");
        assert_eq!(rules_of(&store), ["any 06:57-08:00 +lead Kitchen +days weekdays +alarm 2", "any 22:00-23:00 Late"], "the other alarm keeps its rule");
        // an alarm that does not ring with other rooms leaves the rules alone, even when one has its time
        sp.put_alarm(Alarm { id: "71".into(), ..Alarm::new(at(7, 0), &Recurrence::Weekdays, ME, 25) });
        let saves = store.auto_version();
        remove_under(&sp, &store, sp.player(), "71").unwrap();
        assert_eq!(store.auto_version(), saves);
    }

    #[test]
    fn a_rule_written_by_hand_is_never_touched_by_remove_or_off_even_with_the_same_window_days_and_other_rooms() {
        let (sp, store) = house();
        let mut file = store.load_auto().unwrap();
        file.rules.push(Rule::parse_line("any 06:57-08:00 +lead Garage +days weekdays").unwrap());
        store.save_auto(&file).unwrap();
        weekday_alarm(&sp, &store, &["Kitchen"]);
        let hand = "any 06:57-08:00 +lead Garage +days weekdays";
        set_enabled_under(&sp, &store, sp.player(), "1", false).unwrap();
        assert_eq!(rules_of(&store), [hand, "any 06:57-08:00 +lead Kitchen +days weekdays +alarm 1 +off"]);
        set_enabled_under(&sp, &store, sp.player(), "1", true).unwrap();
        remove_under(&sp, &store, sp.player(), "1").unwrap();
        assert_eq!(rules_of(&store), [hand]);
        // an alarm of the Sonos app with the switch on and the same time owns nothing either
        sp.put_alarm(Alarm { id: "9".into(), ..Alarm::new(at(7, 0), &Recurrence::Weekdays, ME, 25).with_linked(true) });
        set_enabled_under(&sp, &store, sp.player(), "9", false).unwrap();
        remove_under(&sp, &store, sp.player(), "9").unwrap();
        assert_eq!(rules_of(&store), [hand]);
    }

    #[test]
    fn the_marker_decides_even_when_the_speakers_switch_was_turned_off_in_the_sonos_app() {
        let (sp, store) = house();
        weekday_alarm(&sp, &store, &["Kitchen"]);
        weekday_alarm(&sp, &store, &["Office"]);
        // the switch of both alarms is turned off in the Sonos app: the rules are still ours
        for a in sp.stored_alarms() {
            sp.update(&a.with_linked(false)).unwrap();
        }
        let said = set_enabled_under(&sp, &store, sp.player(), "1", false).unwrap();
        assert!(said.ends_with("The grouping is switched off too, so the rooms won't join."), "{said}");
        assert!(alarm_rules(&store)[0].off && !alarm_rules(&store)[1].off);
        let said = remove_under(&sp, &store, sp.player(), "2").unwrap();
        assert!(said.ends_with("The grouping is removed too."), "{said}");
        assert_eq!(rules_of(&store), ["any 06:57-08:00 +lead Kitchen +days weekdays +alarm 1 +off"]);
        // with the rules file unreadable it is said for an alarm that had rooms, and not for one that never did
        store.fail_auto_loads.store(true, Ordering::SeqCst);
        sp.put_alarm(Alarm { id: "31".into(), ..Alarm::new(at(9, 30), &Recurrence::Daily, ME, 25).with_linked(true) });
        assert!(remove_under(&sp, &store, sp.player(), "31").unwrap().contains("could not be removed"));
        sp.put_alarm(Alarm { id: "30".into(), ..Alarm::new(at(9, 0), &Recurrence::Daily, ME, 25) });
        assert!(!remove_under(&sp, &store, sp.player(), "30").unwrap().contains("grouping"));
    }

    #[test]
    fn turning_one_alarm_off_never_switches_off_the_rule_another_alarm_needs() {
        let (sp, store) = house();
        weekday_alarm(&sp, &store, &["Kitchen"]);
        weekday_alarm(&sp, &store, &["Kitchen"]);
        set_enabled_under(&sp, &store, sp.player(), "1", false).unwrap();
        let rules = alarm_rules(&store);
        assert!(rules[0].off && !rules[1].off, "{:?}", rules_of(&store));
        let mut auto = Auto::default();
        assert!(tick(&mut auto, &sp, &store, &rules, 1, BEFORE, 0).is_some(), "the other alarm still groups the room");
        assert_eq!(mates(&sp), ["Kitchen"]);
        auto.finish(&sp, &store);
        // and with both off, nothing groups
        set_enabled_under(&sp, &store, sp.player(), "2", false).unwrap();
        let mut auto = Auto::default();
        assert_eq!(tick(&mut auto, &sp, &store, &alarm_rules(&store), 1, BEFORE, 0), None);
    }

    #[test]
    fn turning_the_alarm_off_while_the_rooms_are_grouped_sends_them_back() {
        let (sp, store) = house();
        weekday_alarm(&sp, &store, &["Kitchen", "Office"]);
        let mut auto = Auto::default();
        tick(&mut auto, &sp, &store, &alarm_rules(&store), 1, BEFORE, 0).unwrap();
        assert_eq!(mates(&sp), ["Kitchen", "Office"]);
        // mid-window: the alarm is turned off, and the loop reads the rules again
        set_enabled_under(&sp, &store, sp.player(), "1", false).unwrap();
        let rules = alarm_rules(&store);
        tick(&mut auto, &sp, &store, &rules, 1, 7 * 60 + 5, 10);
        tick(&mut auto, &sp, &store, &rules, 1, 7 * 60 + 5, 10 + GRACE.as_secs());
        assert!(mates(&sp).is_empty(), "{:?}", sp.changes());
        assert_eq!(sp.changes(), [format!("{KITCHEN} joins {ME}"), format!("{OFFICE} joins {ME}"), format!("{KITCHEN} leaves"), format!("{OFFICE} leaves")]);
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn an_alarm_in_another_room_never_takes_a_rule_with_it() {
        let (sp, store) = house();
        weekday_alarm(&sp, &store, &["Kitchen"]);
        sp.put_alarm(Alarm { id: "80".into(), ..Alarm::new(at(7, 0), &Recurrence::Weekdays, KITCHEN, 25).with_linked(true) });
        remove_under(&sp, &store, sp.player(), "80").unwrap();
        assert_eq!(rules_of(&store).len(), 1);
    }

    #[test]
    fn a_rules_file_that_cannot_be_changed_when_an_alarm_is_removed_is_said() {
        let (sp, store) = house();
        weekday_alarm(&sp, &store, &["Kitchen"]);
        store.fail_auto_saves.store(true, Ordering::SeqCst);
        let id = sp.stored_alarms()[0].id.clone();
        let said = remove_under(&sp, &store, sp.player(), &id).unwrap();
        assert!(said.contains("could not be removed") && said.contains("sonostune auto list"), "{said}");
        assert!(sp.stored_alarms().is_empty(), "the alarm is gone either way");
    }

    // ---- the rule the alarm made, in the loop: grouped before the alarm, put back on every way out

    fn tick(auto: &mut Auto, sp: &FakeSpeaker, store: &MemStore, rules: &[Rule], weekday: u8, minute: u16, secs: u64) -> Option<String> {
        auto.weekday = weekday;
        auto.tick(sp, store, rules, minute, Duration::from_secs(secs)).unwrap()
    }

    fn alarm_rules(store: &MemStore) -> Vec<Rule> {
        store.load_auto().unwrap().rules
    }

    #[test]
    fn the_rooms_join_before_the_alarm_and_go_back_when_it_is_over() {
        let (sp, store) = house();
        weekday_alarm(&sp, &store, &["Kitchen", "Office"]);
        let r = alarm_rules(&store);
        let mut auto = Auto::default();
        assert_eq!(tick(&mut auto, &sp, &store, &r, 1, 6 * 60 + 56, 0), None, "a minute too early");
        assert!(mates(&sp).is_empty());
        let said = tick(&mut auto, &sp, &store, &r, 1, BEFORE, 1).unwrap();
        assert!(said.starts_with("Grouped by itself: Fake Room now plays together with Kitchen and Office"), "{said}");
        assert_eq!(mates(&sp), ["Kitchen", "Office"]);
        // still the alarm's time: nothing more happens
        assert_eq!(tick(&mut auto, &sp, &store, &r, 1, 7 * 60 + 30, 2), None);
        // the alarm is over
        tick(&mut auto, &sp, &store, &r, 1, 8 * 60, 3);
        tick(&mut auto, &sp, &store, &r, 1, 8 * 60, 3 + GRACE.as_secs());
        assert!(mates(&sp).is_empty());
        assert_eq!(sp.changes(), [format!("{KITCHEN} joins {ME}"), format!("{OFFICE} joins {ME}"), format!("{KITCHEN} leaves"), format!("{OFFICE} leaves")]);
        assert_eq!(store.note_count(), 0, "nothing is left to put back");
    }

    #[test]
    fn a_weekday_alarm_groups_nothing_on_a_saturday_or_a_sunday() {
        let (sp, store) = house();
        weekday_alarm(&sp, &store, &["Kitchen"]);
        let r = alarm_rules(&store);
        let mut auto = Auto::default();
        for day in [6, 0] {
            assert_eq!(tick(&mut auto, &sp, &store, &r, day, 7 * 60, 0), None);
        }
        assert!(sp.changes().is_empty(), "{:?}", sp.changes());
        for day in 1..=5 {
            let mut auto = Auto::default();
            assert!(tick(&mut auto, &sp, &store, &r, day, 7 * 60, 0).is_some(), "day {day}");
            auto.finish(&sp, &store);
        }
    }

    #[test]
    fn an_alarm_just_after_midnight_groups_on_the_evening_before_it_rings() {
        let (sp, store) = house();
        // 00:01 on Monday to Friday: the rooms join at 23:58 on Sunday to Thursday
        add_under(&sp, &store, sp.player(), at(0, 1), &Recurrence::Weekdays, 25, None, &with(&["Kitchen"])).unwrap();
        let r = alarm_rules(&store);
        assert_eq!(r[0].to_line(), "any 23:58-01:01 +lead Kitchen +days mon,tue,wed,thu,sun +alarm 1");
        for (day, minute, groups) in [(0, 23 * 60 + 58, true), (1, 0, true), (4, 23 * 60 + 58, true), (5, 23 * 60 + 58, false), (6, 0, false), (6, 23 * 60 + 58, false)] {
            let mut auto = Auto::default();
            let said = tick(&mut auto, &sp, &store, &r, day, minute, 0);
            assert_eq!(said.is_some(), groups, "day {day} minute {minute}");
            auto.finish(&sp, &store);
        }
    }

    #[test]
    fn switching_the_rules_off_puts_the_rooms_back_at_once() {
        let (sp, store) = house();
        weekday_alarm(&sp, &store, &["Kitchen", "Office"]);
        let r = alarm_rules(&store);
        let mut auto = Auto::default();
        tick(&mut auto, &sp, &store, &r, 1, BEFORE, 0).unwrap();
        assert_eq!(mates(&sp), ["Kitchen", "Office"]);
        assert!(auto.stand_down(&sp, &store, Duration::from_secs(5)).is_some());
        assert!(mates(&sp).is_empty());
        assert_eq!(sp.changes().iter().filter(|c| c.ends_with("leaves")).count(), 2);
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn stopping_sonostune_puts_the_rooms_back() {
        let (sp, store) = house();
        weekday_alarm(&sp, &store, &["Kitchen", "Office"]);
        let r = alarm_rules(&store);
        let mut auto = Auto::default();
        tick(&mut auto, &sp, &store, &r, 1, BEFORE, 0).unwrap();
        auto.finish(&sp, &store);
        assert!(mates(&sp).is_empty());
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_kill_after_the_rooms_joined_is_put_back_at_the_next_start_and_a_room_moved_since_is_left_alone() {
        let (sp, store) = house();
        weekday_alarm(&sp, &store, &["Kitchen", "Office"]);
        let r = alarm_rules(&store);
        let mut auto = Auto::default();
        tick(&mut auto, &sp, &store, &r, 1, BEFORE, 0).unwrap();
        drop(auto);
        assert_eq!(store.note_count(), 1, "the note says what the rule did");
        match recover::recover_locked(&sp, &store) {
            Recovery::Done(Some(m)) => assert!(m.contains("Put back: the group"), "{m}"),
            other => panic!("{other:?}"),
        }
        assert!(mates(&sp).is_empty());
        // again, and this time somebody put the room in a group of their own meanwhile
        let mut auto = Auto::default();
        tick(&mut auto, &sp, &store, &r, 1, BEFORE, 0).unwrap();
        drop(auto);
        sp.edit(|s| s.grouped_with = vec!["Den".into()]);
        match recover::recover_locked(&sp, &store) {
            Recovery::Done(Some(m)) => assert!(m.contains("Left alone"), "{m}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn rooms_that_would_not_join_leave_the_alarm_and_the_speaker_as_they_were() {
        let (sp, store) = house();
        weekday_alarm(&sp, &store, &["Kitchen", "Office"]);
        let r = alarm_rules(&store);
        sp.fail_join(true);
        let mut auto = Auto::default();
        auto.weekday = 1;
        let told = format!("{:?}", auto.tick(&sp, &store, &r, BEFORE, Duration::ZERO));
        assert!(told.contains("could not be grouped"), "{told}");
        assert!(mates(&sp).is_empty(), "nobody joined");
        assert_eq!(store.note_count(), 0, "nothing to put back");
        assert_eq!(sp.stored_alarms().len(), 1, "the alarm is untouched");
    }

    #[test]
    fn rooms_grouped_by_hand_meanwhile_are_left_where_they_are_when_the_rule_ends() {
        let (sp, store) = house();
        weekday_alarm(&sp, &store, &["Kitchen", "Office"]);
        let r = alarm_rules(&store);
        let mut auto = Auto::default();
        tick(&mut auto, &sp, &store, &r, 1, BEFORE, 0).unwrap();
        sp.edit(|s| s.grouped_with = vec!["Den".into()]);
        tick(&mut auto, &sp, &store, &r, 1, 8 * 60, 5);
        tick(&mut auto, &sp, &store, &r, 1, 8 * 60, 5 + GRACE.as_secs());
        assert!(!sp.changes().iter().any(|c| c.ends_with("leaves")), "{:?}", sp.changes());
    }


    #[test]
    fn turning_the_alarm_off_switches_its_rule_off_and_turning_it_on_brings_it_back() {
        let (sp, store) = house();
        weekday_alarm(&sp, &store, &["Kitchen", "Office"]);
        let id = sp.stored_alarms()[0].id.clone();
        let said = set_enabled_under(&sp, &store, sp.player(), &id, false).unwrap();
        assert!(said.ends_with("The grouping is switched off too, so the rooms won't join."), "{said}");
        assert_eq!(rules_of(&store), ["any 06:57-08:00 +lead Kitchen, Office +days weekdays +alarm 1 +off"], "the rooms are kept");
        // an off rule groups nothing
        let mut auto = Auto::default();
        assert_eq!(tick(&mut auto, &sp, &store, &alarm_rules(&store), 1, BEFORE, 0), None);
        assert!(mates(&sp).is_empty());
        let said = set_enabled_under(&sp, &store, sp.player(), &id, true).unwrap();
        assert!(said.ends_with("The grouping is switched on again."), "{said}");
        assert_eq!(rules_of(&store), ["any 06:57-08:00 +lead Kitchen, Office +days weekdays +alarm 1"]);
        // already on: nothing more to say about the rule
        let said = set_enabled_under(&sp, &store, sp.player(), &id, true).unwrap();
        assert!(!said.contains("rule"), "{said}");
    }

    #[test]
    fn an_alarm_without_rooms_or_in_another_room_leaves_the_rules_alone_when_turned_off() {
        let (sp, store) = house();
        weekday_alarm(&sp, &store, &["Kitchen"]);
        sp.put_alarm(Alarm { id: "60".into(), ..Alarm::new(at(7, 0), &Recurrence::Weekdays, ME, 25) });
        sp.put_alarm(Alarm { id: "61".into(), ..Alarm::new(at(7, 0), &Recurrence::Weekdays, KITCHEN, 25).with_linked(true) });
        let saves = store.auto_version();
        set_enabled_under(&sp, &store, sp.player(), "60", false).unwrap();
        set_enabled_under(&sp, &store, sp.player(), "61", false).unwrap();
        assert_eq!(store.auto_version(), saves);
        assert_eq!(rules_of(&store), ["any 06:57-08:00 +lead Kitchen +days weekdays +alarm 1"]);
    }

    #[test]
    fn a_rules_file_that_cannot_be_changed_when_an_alarm_is_turned_off_says_the_rooms_still_join() {
        let (sp, store) = house();
        weekday_alarm(&sp, &store, &["Kitchen"]);
        let id = sp.stored_alarms()[0].id.clone();
        store.fail_auto_saves.store(true, Ordering::SeqCst);
        let said = set_enabled_under(&sp, &store, sp.player(), &id, false).unwrap();
        assert!(said.contains("could not be switched off, so the rooms still join at that time") && said.contains("sonostune auto list"), "{said}");
        assert!(!sp.stored_alarms()[0].enabled, "the alarm itself is off");
        store.fail_auto_saves.store(false, Ordering::SeqCst);
        store.fail_auto_loads.store(true, Ordering::SeqCst);
        assert!(set_enabled_under(&sp, &store, sp.player(), &id, true).unwrap().contains("could not be switched on"));
    }

    #[test]
    fn removing_an_alarm_does_not_touch_a_rule_written_by_hand_for_the_same_time() {
        let (sp, store) = house();
        let mut file = store.load_auto().unwrap();
        file.rules.push(Rule::parse_line("any 06:57-07:30 +lead Kitchen").unwrap());
        store.save_auto(&file).unwrap();
        sp.put_alarm(Alarm { id: "50".into(), ..Alarm::new(at(7, 0), &Recurrence::Weekdays, ME, 25).with_linked(true) });
        remove_under(&sp, &store, sp.player(), "50").unwrap();
        assert_eq!(rules_of(&store), ["any 06:57-07:30 +lead Kitchen"]);
    }
}
