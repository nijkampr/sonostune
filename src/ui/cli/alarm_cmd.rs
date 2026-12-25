//! Alarms on the command line.

use super::*;
use crate::i18n::list_and;

/// Make an alarm from what was typed. Everything typed is read, and the favourite looked up (one that is
/// gone, or that matches twice, is said), before the speaker is asked to make anything.
pub(super) fn alarm_add(sp: &UpnpSpeaker, time: &str, days: &str, volume: &str, play: Option<&str>, soft: Option<&str>, with: &[String]) -> R<String> {
    let (time, days, volume) = (TimeOfDay::parse_typed(time)?, Recurrence::parse_typed(days)?, parse_volume(volume)?);
    let length = soft.map(crate::domain::fade::parse).transpose()?;
    let program = play.map(|q| alarms::resolve(sp, q)).transpose()?;
    let with = alarms::parse_rooms(with);
    if length.is_some() && !with.is_empty() {
        return Err(msg!("alarm-with-soft").into());
    }
    match length {
        Some(length) => crate::app::soft::add(sp, &FileStore::open(), sp.player(), time, &days, volume, program.as_ref(), length),
        None => alarms::add_under(sp, &FileStore::open(), sp.player(), time, &days, volume, program.as_ref(), &with),
    }
}

/// `alarm edit`: everything typed is read, and the favourite looked up, before the speaker is asked to change anything.
#[allow(clippy::too_many_arguments)]
pub(super) fn alarm_edit(sp: &UpnpSpeaker, id: &str, time: Option<&str>, days: Option<&str>, volume: Option<&str>, play: Option<&str>, chime: bool, length: Option<&str>, soft: Option<&str>, no_soft: bool, with: &[String], no_with: bool, in_room: Option<&str>) -> R<String> {
    let change = alarms::Change {
        time: time.map(TimeOfDay::parse_typed).transpose()?,
        days: days.map(Recurrence::parse_typed).transpose()?,
        volume: volume.map(parse_volume).transpose()?,
        music: match (play, chime) {
            (Some(q), _) => Some(Some(alarms::resolve(sp, q)?)),
            (None, true) => Some(None),
            (None, false) => None,
        },
        length: length.map(crate::domain::alarm::parse_length).transpose()?,
        soft: match (soft, no_soft) {
            (Some(s), _) => Some(Some(crate::domain::fade::parse(s)?)),
            (None, true) => Some(None),
            (None, false) => None,
        },
        with: if no_with { Some(Vec::new()) } else if with.is_empty() { None } else { Some(alarms::parse_rooms(with)) },
        room: in_room.map(str::to_string),
    };
    alarms::edit_under(sp, &FileStore::open(), sp.player(), id, None, &change, crate::app::soft::Where::Command)
}

/// `alarm snooze`: the alarm that rings in this room now, for 10 minutes unless a length is given.
pub(super) fn alarm_snooze(sp: &UpnpSpeaker, length: Option<&str>) -> R<String> {
    let minutes = length.map(crate::domain::alarm::parse_snooze).transpose()?.unwrap_or(10);
    alarms::snooze(sp, &FileStore::open(), sp.player(), minutes)
}

/// `alarm soft`: bring soft alarms up from quiet when they ring, in the foreground until Ctrl-C.
pub(super) fn alarm_soft_run(room: Option<&str>, store: &FileStore) -> R<()> {
    use crate::app::fade::{Pace, Waiting};
    use crate::app::soft;
    let sp = speaker(room)?;
    let room_name = clean_text(&sp.player().room);
    // the background service brings soft alarms up already: two climbs would only get in each other's way
    if crate::app::service::running(store) {
        return Err(crate::app::service::keeps_room(&room_name).into());
    }
    // alarms that were removed in the Sonos app are forgotten first; a failure here costs nothing
    let _ = soft::prune(&sp, store, &sp.player().uuid);
    if !store.load_soft()?.iter().any(|s| s.room == sp.player().uuid) {
        return Err(msg!("cli-soft-none", room = room_name.as_str(), command = "sonostune alarm add 07:00 --volume 30 --soft 10m").into());
    }
    let stop = fade_stop_flag(&sp)?;
    println!("{}", msg!("cli-soft-header", room = room_name.as_str()));
    let (mut watch, pace) = (soft::Watch::default(), Waiting(&stop));
    loop {
        soft::step(&sp, &sp, store, &mut watch, &pace, &mut |m| println!("{m}"));
        if !pace.wait(Duration::from_secs(5)) {
            return Ok(());
        }
    }
}

/// Where else an alarm rings: the rooms the rules group with it, or the speaker's own word that grouped rooms are included.
pub(crate) fn alarm_also(r: &alarms::Row) -> Option<String> {
    match (r.with.is_empty(), r.alarm.linked()) {
        (false, _) => Some(msg!("cli-alarm-also", rooms = list_and(&r.with))),
        (true, true) => Some(msg!("cli-alarm-also-grouped")),
        (true, false) => None,
    }
}

/// The alarms as lines of text: number, on or off, time, days, what it plays, and the room when it isn't this one.
pub(super) fn alarm_table(l: &alarms::Listing) -> String {
    let mut out = String::new();
    if l.rows.is_empty() {
        out += &format!("{}\n{}\n", msg!("cli-alarms-none"), msg!("cli-alarms-add", command = "sonostune alarm add 07:30 --days weekdays"));
    }
    let id_w = l.rows.iter().map(|r| r.alarm.id.chars().count()).max().unwrap_or(1);
    let time_w = l.rows.iter().map(|r| r.alarm.time_words().chars().count()).max().unwrap_or(5);
    let days_w = l.rows.iter().map(|r| r.alarm.days().words().chars().count()).max().unwrap_or(4);
    let (on, off) = (msg!("cli-alarm-on"), msg!("cli-alarm-off"));
    let state_w = on.chars().count().max(off.chars().count());
    for r in &l.rows {
        let a = &r.alarm;
        let volume = a.volume_percent().map(|v| msg!("cli-alarm-volume", volume = v.to_string())).unwrap_or_default();
        let room = r.room.as_ref().map(|n| format!("   {}", msg!("cli-alarm-in", room = n.as_str()))).unwrap_or_default();
        let also = alarm_also(r).map(|t| format!("   {t}")).unwrap_or_default();
        let state = if a.enabled { &on } else { &off };
        out += &format!("  {:>id_w$}  {state:state_w$}  {:time_w$}  {:days_w$}  {}{volume}{room}{also}\n", a.id, a.time_words(), a.days().words(), a.plays());
    }
    if l.unreadable > 0 {
        out += &format!("\n  {}\n", msg!("cli-alarms-unreadable", count = (l.unreadable as i64)));
    }
    if !l.rows.is_empty() {
        out += &format!("\n  {}\n", msg!("cli-alarms-footer", command = "sonostune alarm on|off|remove <number>"));
    }
    out
}
