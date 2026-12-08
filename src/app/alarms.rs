//! Alarms: list them, make one, turn one on or off, remove one.
//!
//! The speaker's own alarms are used, so the Sonos app shows the same ones.
//! Times are the speaker's own clock; nothing here reads this computer's.

use super::favourites;
use super::ports::{AlarmClock, SaidNo, Speaker, Store};
use crate::domain::alarm::{Alarm, Program, Recurrence, TimeOfDay};
use crate::domain::library::{self, Entry};
use crate::domain::now::clean_text;
use crate::domain::Player;
use crate::i18n::msg;
use crate::R;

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
            Row { alarm, room }
        })
        .collect();
    rows.sort_by_cached_key(|r| (r.room.is_some(), r.room.clone(), r.alarm.start.clone(), r.alarm.id.parse::<u64>().unwrap_or(u64::MAX), r.alarm.id.clone()));
    Ok(Listing { rows, unreadable: found.unreadable })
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
    Ok(make(ac, me, time, days, volume, program)?.0.join(" "))
}

/// `add`, in the sentences it says and the number the speaker gave the alarm (empty when it gave none).
pub(super) fn make(ac: &dyn AlarmClock, me: &Player, time: TimeOfDay, days: &Recurrence, volume: u8, program: Option<&Program>) -> R<(Vec<String>, String)> {
    let mut alarm = Alarm::new(time, days, &me.uuid, volume);
    if let Some(p) = program {
        alarm = alarm.with_program(p);
    }
    alarm.id = ac.create(&alarm).map_err(|e| next_step(e))?;
    let id = alarm.id.clone();
    let row = Row { alarm, room: Some(clean_text(&me.room)) };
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
/// above a ceiling nobody could read.
pub fn add_under(ac: &dyn AlarmClock, store: &dyn Store, me: &Player, time: TimeOfDay, days: &Recurrence, volume: u8, program: Option<&Program>) -> R<String> {
    let cap = super::ceiling::standing(store, &me.uuid)?.map(|c| c.clamp(0, 100) as u8);
    let (rings_at, capped) = match cap {
        Some(c) if volume > c => (c, true),
        _ => (volume, false),
    };
    let said = add(ac, me, time, days, rings_at, program)?;
    Ok(if capped { format!("{said} {}", msg!("alarm-volume-capped", asked = i64::from(volume), level = i64::from(rings_at), room = clean_text(&me.room))) } else { said })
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
    use crate::app::ports::Speaker;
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
        let said = add_under(&sp, &store, sp.player(), at(7, 0), &Recurrence::Daily, 60, None).unwrap();
        assert!(said.contains("at volume 25") && said.contains("asked for volume 60") && said.contains("ceiling of 25"), "{said}");
        let quiet = add_under(&sp, &store, sp.player(), at(7, 5), &Recurrence::Daily, 10, None).unwrap();
        assert!(quiet.contains("at volume 10") && !quiet.contains("ceiling"), "{quiet}");
        let at_it = add_under(&sp, &store, sp.player(), at(7, 10), &Recurrence::Daily, 25, None).unwrap();
        assert!(!at_it.contains("ceiling"), "{at_it}");
        let volumes: Vec<u8> = list(&sp, sp.player()).unwrap().rows.iter().map(|r| r.alarm.volume.parse().unwrap()).collect();
        assert_eq!(volumes, [25, 10, 25]);
        // no ceiling: as asked
        let free = add_under(&sp, &MemStore::default(), sp.player(), at(8, 0), &Recurrence::Daily, 60, None).unwrap();
        assert!(free.contains("at volume 60"), "{free}");
    }

    #[test]
    fn an_alarm_is_not_made_when_the_ceilings_cannot_be_read() {
        use crate::app::fakes::MemStore;
        use std::sync::atomic::Ordering;
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        store.fail_ceiling_loads.store(true, Ordering::SeqCst);
        let e = add_under(&sp, &store, sp.player(), at(7, 0), &Recurrence::Daily, 60, None).unwrap_err().to_string();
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
}
