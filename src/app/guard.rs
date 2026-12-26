//! A speaker that only does what it is told while the device at its address is still the room we mean.
//!
//! Two speakers can swap addresses (a router that restarts hands them out again). The background service keeps a room's
//! address for days, so a write could land in the wrong room. Every room of the service gets its speaker through this: a
//! change goes through only when the address answered as the room not long ago (`confirm_for`), and is asked again when
//! that is longer ago. A read is let through, unless the address is known to belong to another speaker now.
//!
//! Idle looks cost nothing: only a change asks. The put-back when a loop ends is a change, so it asks too. The
//! window that is left is `confirm_for`: a swap in the few seconds after the last answer is not seen until the next one.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::ports::{AlarmClock, Device, Identity, Speaker};
use crate::domain::alarm::{Alarm, AlarmList};
use crate::domain::{AudioFormat, Media, NowPlaying, Player, Setting, State, Value};
use crate::domain::library::Page;
use crate::i18n::msg;
use crate::R;

/// How long an answer counts for a change, in the real service.
pub const CONFIRM_FOR: Duration = Duration::from_secs(5);

/// How long an answer of "the room" still counts when the next look finds the speaker silent: a healthy speaker misses an
/// answer now and then, and a fade or a soft alarm climb must not fail for that. "Another speaker" is never forgiven.
pub const SILENT_FOR: Duration = Duration::from_secs(60);

pub struct Guarded {
    inner: Arc<dyn Device>,
    confirm_for: Duration,
    seen: Mutex<Option<(Instant, Identity)>>,
    /// The last time the address answered as the room, and how long that still counts after a silent look.
    last_same: Mutex<Option<Instant>>,
    silent_for: Duration,
    /// The other rooms (by unit id) that answered as themselves, as they are now, and when.
    others: Mutex<HashMap<String, (Instant, Player)>>,
}

/// Which room is meant by a stored room (its unit id, its address from the layout or from an old note)? The address may
/// belong to another speaker now. Ask the address who answers; when it is not the room, look in the layout of the house
/// (asked fresh) for where the room is now, and use that address only when it answers as the room. A device that is not a
/// Sonos speaker, a layout that can't be read and an address nobody answers at all end in an error: nothing is written.
pub fn confirm_other(sp: &dyn Speaker, room: &Player) -> R<Player> {
    let name = crate::domain::now::clean_text(&room.room);
    if room.uuid == sp.player().uuid {
        return match sp.identity() {
            Identity::Same => Ok(room.clone()),
            Identity::Other => Err(msg!("guard-other-speaker", room = name.as_str()).into()),
            Identity::Silent => Err(msg!("guard-not-confirmed", room = name.as_str()).into()),
        };
    }
    if sp.identify(&room.address).is_ok_and(|id| id == room.uuid) {
        return Ok(room.clone());
    }
    let not_found = || -> crate::R<Player> { Err(msg!("guard-room-not-found", room = name.as_str()).into()) };
    let Ok(layout) = sp.layout_rooms() else { return not_found() };
    match layout.into_iter().find(|p| p.uuid == room.uuid) {
        Some(found) if found.address != room.address && sp.identify(&found.address).is_ok_and(|id| id == room.uuid) => Ok(found),
        _ => not_found(),
    }
}

impl Guarded {
    pub fn new(inner: Arc<dyn Device>, confirm_for: Duration) -> Guarded {
        Guarded { inner, confirm_for, seen: Mutex::new(None), last_same: Mutex::new(None), silent_for: SILENT_FOR, others: Mutex::new(HashMap::new()) }
    }

    /// The same, with its own time for how long a silent look is forgiven (for a test).
    pub fn forgiving(mut self, silent_for: Duration) -> Guarded {
        self.silent_for = silent_for;
        self
    }

    /// Ask the device now, and keep the answer.
    pub fn check(&self) -> Identity {
        let now = self.inner.identity();
        // another speaker at the address ends the forgiveness: only a fresh "same" allows a change again
        {
            let mut same = self.last_same.lock().unwrap();
            match now {
                Identity::Same => *same = Some(Instant::now()),
                Identity::Other => *same = None,
                Identity::Silent => {}
            }
        }
        *self.seen.lock().unwrap() = Some((Instant::now(), now));
        now
    }

    /// The last answer. None: it was never asked.
    pub fn last(&self) -> Option<Identity> {
        self.seen.lock().unwrap().map(|(_, i)| i)
    }

    /// Is a change allowed now? Asks when the last answer is older than `confirm_for`.
    fn may_write(&self) -> R<()> {
        let kept = *self.seen.lock().unwrap();
        let now = match kept {
            Some((at, Identity::Same)) if at.elapsed() < self.confirm_for => Identity::Same,
            _ => self.check(),
        };
        let room = crate::domain::now::clean_text(&self.inner.player().room);
        match now {
            Identity::Same => Ok(()),
            Identity::Other => Err(msg!("guard-other-speaker", room = room.as_str()).into()),
            // a speaker that missed one answer, but said it was the room a moment ago, is still the room
            Identity::Silent if self.last_same.lock().unwrap().is_some_and(|at| at.elapsed() < self.silent_for) => Ok(()),
            Identity::Silent => Err(msg!("guard-not-confirmed", room = room.as_str()).into()),
        }
    }

    /// A change to another room: only after that room's address answered as the room (see `confirm_other`), and then at the
    /// address it has now.
    fn room(&self, room: &Player) -> R<Player> {
        if let Some((at, p)) = self.others.lock().unwrap().get(&room.uuid) {
            if at.elapsed() < self.confirm_for {
                return Ok(p.clone());
            }
        }
        match confirm_other(&*self.inner, room) {
            Ok(found) => {
                self.others.lock().unwrap().insert(room.uuid.clone(), (Instant::now(), found.clone()));
                Ok(found)
            }
            Err(e) => {
                // an address that did not answer as the room: no remembered address of any room is trusted until it is asked again
                self.others.lock().unwrap().clear();
                Err(e)
            }
        }
    }

    /// A read is refused only when the address is known to belong to another speaker.
    fn may_read(&self) -> R<()> {
        if self.last() == Some(Identity::Other) {
            let room = crate::domain::now::clean_text(&self.inner.player().room);
            return Err(msg!("guard-other-speaker", room = room.as_str()).into());
        }
        Ok(())
    }
}

impl Speaker for Guarded {
    fn player(&self) -> &Player { self.inner.player() }
    fn read(&self) -> R<State> { self.may_read()?; self.inner.read() }
    fn write(&self, s: Setting, v: Value) -> R<()> { self.may_write()?; self.inner.write(s, v) }
    fn software(&self) -> Option<String> { self.inner.software() }
    fn input_format(&self) -> R<AudioFormat> { self.may_read()?; self.inner.input_format() }
    fn has_line_in(&self) -> Option<bool> { self.inner.has_line_in() }
    fn battery(&self) -> crate::domain::battery::Reading { if self.may_read().is_err() { return crate::domain::battery::Reading::Unreadable; } self.inner.battery() }
    fn has_fixed_volume(&self) -> Option<bool> { self.inner.has_fixed_volume() }
    fn last_known_fixed(&self) -> Option<bool> { self.inner.last_known_fixed() }
    fn media(&self) -> R<Media> { self.may_read()?; self.inner.media() }
    fn set_media(&self, m: &Media) -> R<()> { self.may_write()?; self.inner.set_media(m) }
    fn play_url(&self, u: &str, t: &str) -> R<()> { self.may_write()?; self.inner.play_url(u, t) }
    fn play_web(&self, u: &str, t: &str, live: bool) -> R<()> { self.may_write()?; self.inner.play_web(u, t, live) }
    fn play(&self) -> R<()> { self.may_write()?; self.inner.play() }
    fn resume(&self) -> R<()> { self.may_write()?; self.inner.resume() }
    fn stop(&self) -> R<()> { self.may_write()?; self.inner.stop() }
    fn transport(&self) -> R<String> { self.may_read()?; self.inner.transport() }
    fn now_playing(&self) -> R<NowPlaying> { self.may_read()?; self.inner.now_playing() }
    fn pause(&self) -> R<()> { self.may_write()?; self.inner.pause() }
    fn next(&self) -> R<()> { self.may_write()?; self.inner.next() }
    fn previous(&self) -> R<()> { self.may_write()?; self.inner.previous() }
    fn seek(&self, to: Duration) -> R<()> { self.may_write()?; self.inner.seek(to) }
    fn seek_track(&self, n: usize) -> R<()> { self.may_write()?; self.inner.seek_track(n) }
    fn grouped_with(&self) -> R<Vec<String>> { self.may_read()?; self.inner.grouped_with() }
    fn coordinator_of(&self, uuid: &str) -> R<String> { self.may_read()?; self.inner.coordinator_of(uuid) }
    fn channels(&self) -> R<crate::domain::channels::Channels> { self.may_read()?; self.inner.channels() }
    fn layout_rooms(&self) -> R<Vec<Player>> { self.inner.layout_rooms() }
    fn identify(&self, a: &str) -> R<String> { self.inner.identify(a) }
    fn identity(&self) -> Identity { self.check() }
    fn join(&self, c: &str) -> R<()> { self.may_write()?; self.inner.join(c) }
    fn leave(&self) -> R<()> { self.may_write()?; self.inner.leave() }
    fn room_volume(&self, r: &Player) -> R<i64> { self.inner.room_volume(r) }
    fn room_has_fixed_volume(&self, r: &Player) -> Option<bool> { self.inner.room_has_fixed_volume(r) }
    fn room_last_known_fixed(&self, r: &Player) -> Option<bool> { self.inner.room_last_known_fixed(r) }
    fn set_room_volume(&self, r: &Player, v: i64) -> R<()> { self.inner.set_room_volume(&self.room(r)?, v) }
    fn group_volume(&self, l: &Player) -> R<i64> { self.inner.group_volume(l) }
    fn snapshot_group_volume(&self, l: &Player) -> R<()> { self.inner.snapshot_group_volume(&self.room(l)?) }
    fn set_group_volume(&self, l: &Player, v: i64) -> R<()> { self.inner.set_group_volume(&self.room(l)?, v) }
    fn step_room_volume(&self, r: &Player, d: i64) -> R<i64> { self.inner.step_room_volume(&self.room(r)?, d) }
    fn step_group_volume(&self, l: &Player, d: i64) -> R<i64> { self.inner.step_group_volume(&self.room(l)?, d) }
    fn set_room_mute(&self, r: &Player, m: bool) -> R<()> { self.inner.set_room_mute(&self.room(r)?, m) }
    fn set_group_mute(&self, l: &Player, m: bool) -> R<()> { self.inner.set_group_mute(&self.room(l)?, m) }
    fn join_room(&self, r: &Player, c: &str) -> R<()> { self.inner.join_room(&self.room(r)?, c) }
    fn leave_room(&self, r: &Player) -> R<()> { self.inner.leave_room(&self.room(r)?) }
    fn hand_over(&self, l: &Player, n: &str) -> R<()> { self.inner.hand_over(&self.room(l)?, n) }
    fn set_sleep_timer(&self, after: Option<Duration>) -> R<()> { self.may_write()?; self.inner.set_sleep_timer(after) }
    fn sleep_timer(&self) -> R<Option<Duration>> { self.may_read()?; self.inner.sleep_timer() }
    fn play_modes(&self) -> R<crate::domain::playmode::Modes> { self.may_read()?; self.inner.play_modes() }
    fn set_play_mode(&self, mode: &crate::domain::playmode::Mode) -> R<()> { self.may_write()?; self.inner.set_play_mode(mode) }
    fn set_crossfade(&self, on: bool) -> R<()> { self.may_write()?; self.inner.set_crossfade(on) }
    fn browse(&self, id: &str, start: usize, count: usize) -> R<Page> { self.inner.browse(id, start, count) }
    fn delete_playlist(&self, id: &str) -> R<()> { self.may_write()?; self.inner.delete_playlist(id) }
    fn play_media(&self, item: &Media) -> R<()> { self.may_write()?; self.inner.play_media(item) }
}

impl AlarmClock for Guarded {
    fn alarms(&self) -> R<AlarmList> { self.may_read()?; self.inner.alarms() }
    fn rooms(&self) -> R<Vec<Player>> { self.inner.rooms() }
    fn create(&self, alarm: &Alarm) -> R<String> { self.may_write()?; self.inner.create(alarm) }
    fn update(&self, alarm: &Alarm) -> R<()> { self.may_write()?; self.inner.update(alarm) }
    fn destroy(&self, id: &str) -> R<()> { self.may_write()?; self.inner.destroy(id) }
    fn time_now(&self) -> R<Option<crate::domain::alarm::SpeakerTime>> { self.may_read()?; self.inner.time_now() }
    fn running_alarm(&self) -> R<Option<String>> { self.may_read()?; self.inner.running_alarm() }
    fn snooze(&self, minutes: u16) -> R<()> { self.may_write()?; self.inner.snooze(minutes) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::FakeSpeaker;
    use crate::domain::Media;

    const THE_ROOM: &str = "Another speaker answers";

    fn room(name: &str, last: u8) -> Player {
        Player::new(&format!("192.0.2.{last}"), &format!("RINCON_{}", name.to_uppercase()), name)
    }

    /// The den, and a guard that asks at every change.
    fn den() -> (Arc<FakeSpeaker>, Guarded) {
        let sp = Arc::new(FakeSpeaker::with_player(room("Den", 60)));
        let g = Guarded::new(sp.clone(), Duration::ZERO);
        (sp, g)
    }

    /// Every method of `Speaker` that changes something, by name, with a call of it. A new method of the trait that is not in
    /// one of the two lists makes `every_method_of_the_speaker_is_decided_here` fail, so it can't be forgotten.
    const WRITES: [&str; 32] = [
        "write", "set_media", "play_url", "play_web", "play", "resume", "stop", "pause", "next", "previous", "seek", "seek_track", "join", "leave", "set_room_volume",
        "snapshot_group_volume", "set_group_volume", "step_room_volume", "step_group_volume", "set_room_mute", "set_group_mute", "join_room", "leave_room", "hand_over", "set_sleep_timer", "play_media", "set_play_mode", "set_crossfade",
        "create", "update", "destroy", "delete_playlist",
    ];
    const READS: [&str; 24] = [
        "player", "read", "software", "input_format", "has_line_in", "battery", "has_fixed_volume", "last_known_fixed", "media", "transport", "now_playing", "grouped_with",
        "coordinator_of", "channels", "layout_rooms", "identify", "identity", "room_volume", "room_has_fixed_volume", "room_last_known_fixed", "group_volume", "sleep_timer", "browse", "play_modes",
    ];

    fn alarm() -> crate::domain::alarm::Alarm {
        use crate::domain::alarm::{Recurrence, TimeOfDay};
        crate::domain::alarm::Alarm::new(TimeOfDay { hour: 7, minute: 0 }, &Recurrence::Daily, "RINCON_DEN", 20)
    }

    fn call_write(g: &Guarded, name: &str) -> Option<R<()>> {
        let me = g.player().clone();
        let media = Media { uri: "x-file-cifs://nas/a.mp3".into(), meta: String::new() };
        Some(match name {
            "write" => g.write(Setting::Volume, Value::Level(10)),
            "set_media" => g.set_media(&media),
            "play_url" => g.play_url("http://192.0.2.9/a.mp3", "A"),
            "play_web" => g.play_web("x-sonosapi-stream:s1", "A", true),
            "play" => g.play(),
            "resume" => g.resume(),
            "stop" => g.stop(),
            "pause" => g.pause(),
            "next" => g.next(),
            "previous" => g.previous(),
            "seek" => g.seek(Duration::from_secs(5)),
            "seek_track" => g.seek_track(2),
            "join" => g.join("RINCON_OFFICE"),
            "leave" => g.leave(),
            "set_room_volume" => g.set_room_volume(&me, 10),
            "snapshot_group_volume" => g.snapshot_group_volume(&me),
            "set_group_volume" => g.set_group_volume(&me, 10),
            "step_room_volume" => g.step_room_volume(&me, 1).map(|_| ()),
            "step_group_volume" => g.step_group_volume(&me, 1).map(|_| ()),
            "set_room_mute" => g.set_room_mute(&me, false),
            "set_group_mute" => g.set_group_mute(&me, false),
            "join_room" => g.join_room(&me, "RINCON_OFFICE"),
            "leave_room" => g.leave_room(&me),
            "hand_over" => g.hand_over(&me, "RINCON_OFFICE"),
            "set_sleep_timer" => g.set_sleep_timer(None),
            "play_media" => g.play_media(&media),
            "set_play_mode" => g.set_play_mode(&crate::domain::playmode::Mode::from_speaker("SHUFFLE")),
            "set_crossfade" => g.set_crossfade(true),
            "delete_playlist" => g.delete_playlist("SQ:5"),
            "create" => g.create(&alarm()).map(|_| ()),
            "update" => g.update(&alarm()),
            "destroy" => g.destroy("1"),
            _ => return None,
        })
    }

    #[test]
    fn every_write_is_refused_while_another_speaker_answers_and_allowed_when_the_room_does() {
        for name in WRITES {
            let (sp, g) = den();
            let before = (sp.writes().len(), sp.changes().len(), sp.actions().len());
            sp.knows(&sp.player().address, "RINCON_KITCHEN");
            let e = call_write(&g, name).unwrap_or_else(|| panic!("{name} has no call in this test")).unwrap_err().to_string();
            assert!(e.contains(THE_ROOM), "{name}: {e}");
            assert_eq!((sp.writes().len(), sp.changes().len(), sp.actions().len()), before, "{name} reached the speaker");
            assert!(sp.reached().is_empty(), "{name}");
            // the den answers as itself: the guard does not stand in the way (the fake may still say no for its own reasons)
            sp.knows(&sp.player().address, &sp.player().uuid);
            let said = call_write(&g, name).unwrap().err().map(|e| e.to_string()).unwrap_or_default();
            assert!(!said.contains(THE_ROOM), "{name}: {said}");
        }
    }

    #[test]
    fn a_silent_answer_refuses_this_time_and_the_next_try_asks_again() {
        let (sp, g) = den();
        sp.go_silent(true);
        let e = g.play().unwrap_err().to_string();
        assert!(e.contains("did not say which speaker"), "{e}");
        assert!(sp.actions().is_empty());
        sp.go_silent(false);
        g.play().unwrap();
        assert_eq!(sp.actions(), ["play"]);
    }

    #[test]
    fn an_answer_counts_for_a_few_seconds_and_a_read_is_refused_only_when_the_address_is_known_to_be_another_speaker() {
        let sp = Arc::new(FakeSpeaker::with_player(room("Den", 60)));
        let g = Guarded::new(sp.clone(), Duration::from_secs(60));
        g.play().unwrap();
        sp.knows(&sp.player().address, "RINCON_KITCHEN");
        g.pause().unwrap();
        assert_eq!(sp.actions(), ["play", "pause"], "inside the time the answer is not asked again");
        assert!(g.read().is_ok(), "a read goes through while nobody knows");
        assert_eq!(g.check(), Identity::Other);
        assert!(g.read().unwrap_err().to_string().contains(THE_ROOM));
        assert!(g.play().is_err());
    }

    #[test]
    fn a_change_to_another_room_goes_only_where_the_room_answers_as_itself() {
        let (sp, g) = den();
        let (office, kitchen) = (room("Office", 62), room("Kitchen", 61));
        sp.set_layout_rooms(vec![sp.player().clone(), kitchen.clone(), office.clone()]);
        sp.knows(&office.address, &office.uuid);
        // the address of the office answers as itself
        g.set_room_volume(&office, 10).unwrap();
        g.join_room(&office, "RINCON_DEN").unwrap();
        assert_eq!(sp.reached(), ["set_room_volume 192.0.2.62", "join_room 192.0.2.62"]);
        // the office and the kitchen swapped addresses: .62 answers as the kitchen now, and the layout does not say where the office is
        let (sp, g) = den();
        sp.set_layout_rooms(vec![sp.player().clone(), kitchen.clone(), office.clone()]);
        sp.knows(&office.address, &kitchen.uuid);
        for name in ["set_room_volume", "join_room", "leave_room", "hand_over", "set_group_volume", "snapshot_group_volume", "step_room_volume", "step_group_volume", "set_room_mute", "set_group_mute"] {
            let r = match name {
                "set_room_volume" => g.set_room_volume(&office, 10),
                "join_room" => g.join_room(&office, "RINCON_DEN"),
                "leave_room" => g.leave_room(&office),
                "hand_over" => g.hand_over(&office, "RINCON_DEN"),
                "set_group_volume" => g.set_group_volume(&office, 10),
                "snapshot_group_volume" => g.snapshot_group_volume(&office),
                "step_room_volume" => g.step_room_volume(&office, 1).map(|_| ()),
                "set_room_mute" => g.set_room_mute(&office, false),
                "set_group_mute" => g.set_group_mute(&office, false),
                _ => g.step_group_volume(&office, 1).map(|_| ()),
            };
            assert!(r.unwrap_err().to_string().contains("could not check which speaker Office is"), "{name}");
        }
        assert!(sp.reached().is_empty() && sp.changes().is_empty(), "nothing was sent: {:?}", sp.reached());
    }

    #[test]
    fn a_room_that_moved_is_changed_at_its_new_address_and_only_when_that_answers_as_the_room() {
        let (sp, g) = den();
        let office = room("Office", 62);
        let moved = Player::new("192.0.2.64", &office.uuid, "Office");
        sp.set_layout_rooms(vec![sp.player().clone(), moved.clone()]);
        // the old address answers as another speaker, and the new one has not answered yet: refused
        sp.knows(&office.address, "RINCON_KITCHEN");
        assert!(g.set_room_volume(&office, 10).is_err());
        // the old address is silent (identify fails) and the new one answers as the office: changed there
        sp.nobody_answers();
        sp.knows(&moved.address, &office.uuid);
        g.set_room_volume(&office, 10).unwrap();
        assert_eq!(sp.reached(), ["set_room_volume 192.0.2.64"]);
    }

    #[test]
    fn nothing_that_is_not_a_sonos_speaker_a_layout_that_cannot_be_read_or_a_silent_address_is_written_to() {
        let (sp, g) = den();
        let office = room("Office", 62);
        // nothing answers at the old address, and the layout can't be read
        let e = g.leave_room(&office).unwrap_err().to_string();
        assert!(e.contains("could not check which speaker Office is"), "{e}");
        // a device that is not a speaker answers with something that is not the office, and the layout does not list the office
        sp.set_layout_rooms(vec![sp.player().clone()]);
        sp.knows(&office.address, "NOT_A_SPEAKER");
        assert!(g.leave_room(&office).is_err());
        assert!(sp.reached().is_empty());
    }

    #[test]
    fn a_home_theatre_is_one_room_and_only_its_main_unit_is_a_room_that_is_written_to() {
        // the layout lists the main unit of each room only: the sub and the rears are not rooms of their own
        let (sp, g) = den();
        let arc = Player::new("192.0.2.70", "RINCON_ARC", "Living room");
        sp.set_layout_rooms(vec![sp.player().clone(), arc.clone()]);
        sp.knows(&arc.address, &arc.uuid);
        g.set_room_volume(&arc, 20).unwrap();
        // a rear speaker has an id of its own that the layout does not list as a room, and its address answers as the arc
        let rear = Player::new("192.0.2.72", "RINCON_REAR", "Living room");
        sp.knows(&rear.address, &arc.uuid);
        assert!(g.set_room_volume(&rear, 20).is_err());
        assert_eq!(sp.reached(), ["set_room_volume 192.0.2.70"]);
    }

    /// The names of the methods in the block that starts at `from`, in a source text with either line ending (a Windows
    /// checkout has \r\n).
    fn methods(source: &str, from: &str) -> Vec<String> {
        let source = source.replace("\r\n", "\n");
        let body = &source[source.find(from).unwrap()..];
        let body = &body[..body.find("\n}\n").unwrap()];
        body.lines().filter_map(|l| l.strip_prefix("    fn ")).map(|l| l.split(['(', '<']).next().unwrap().to_string()).collect()
    }

    #[test]
    fn the_source_reader_works_with_either_line_ending() {
        let text = "pub trait Speaker {\n    fn a(&self);\n    fn b<T>(&self);\n}\nfn c() {}\n";
        assert_eq!(methods(text, "pub trait Speaker"), ["a", "b"]);
        assert_eq!(methods(&text.replace('\n', "\r\n"), "pub trait Speaker"), ["a", "b"]);
    }

    #[test]
    fn a_speaker_that_misses_one_answer_is_still_the_room_for_a_minute_and_another_speaker_never_is() {
        let (sp, _) = den();
        let g = Guarded::new(sp.clone(), Duration::ZERO);
        g.play().unwrap();
        sp.go_silent(true);
        g.pause().unwrap();
        assert_eq!(sp.actions(), ["play", "pause"], "a silent look right after an answer is forgiven");
        // another speaker is refused at once, forgiven or not
        sp.go_silent(false);
        sp.knows(&sp.player().address, "RINCON_KITCHEN");
        assert!(g.stop().unwrap_err().to_string().contains(THE_ROOM));
        // and after the time is over a silent look refuses
        let (sp, _) = den();
        let g = Guarded::new(sp.clone(), Duration::ZERO).forgiving(Duration::ZERO);
        g.play().unwrap();
        sp.go_silent(true);
        assert!(g.pause().unwrap_err().to_string().contains("did not say which speaker"));
        assert_eq!(sp.actions(), ["play"]);
    }

    #[test]
    fn after_another_speaker_answered_only_a_fresh_same_allows_a_change_again() {
        let (sp, _) = den();
        let g = Guarded::new(sp.clone(), Duration::ZERO);
        g.play().unwrap();
        sp.knows(&sp.player().address, "RINCON_KITCHEN");
        assert!(g.pause().is_err());
        // the address goes silent right after: the minute of forgiveness is over, it belongs to the time before the other speaker
        sp.go_silent(true);
        assert!(g.pause().unwrap_err().to_string().contains("did not say which speaker"));
        assert!(g.stop().is_err());
        assert_eq!(sp.actions(), ["play"], "nothing reached the speaker");
        // the room answers as itself again: allowed, and forgiven for a minute again
        sp.go_silent(false);
        sp.knows(&sp.player().address, &sp.player().uuid);
        g.pause().unwrap();
        sp.go_silent(true);
        g.pause().unwrap();
        assert_eq!(sp.actions(), ["play", "pause", "pause"]);
    }

    #[test]
    fn a_remembered_address_of_another_room_goes_when_an_address_answers_as_someone_else() {
        let sp = Arc::new(FakeSpeaker::with_player(room("Den", 60)));
        let g = Guarded::new(sp.clone(), Duration::from_secs(60));
        let (office, kitchen) = (room("Office", 62), room("Kitchen", 61));
        sp.set_layout_rooms(vec![sp.player().clone(), office.clone(), kitchen.clone()]);
        sp.knows(&office.address, &office.uuid);
        sp.knows(&kitchen.address, &kitchen.uuid);
        g.set_room_volume(&office, 10).unwrap();
        g.set_room_volume(&kitchen, 10).unwrap();
        // the kitchen's address now answers as someone else: refused, and the office is asked again too, not trusted from before
        sp.knows(&kitchen.address, "RINCON_STRANGER");
        sp.knows(&office.address, "RINCON_STRANGER2");
        assert!(g.set_room_volume(&Player { uuid: "RINCON_NEW".into(), ..kitchen.clone() }, 10).is_err());
        assert!(g.set_room_volume(&office, 10).is_err(), "the answer remembered for the office is gone");
    }

    #[test]
    fn every_method_of_the_speaker_is_decided_here() {
        let in_trait = methods(include_str!("ports.rs"), "pub trait Speaker");
        let in_guard = methods(include_str!("guard.rs"), "impl Speaker for Guarded");
        let mut decided: Vec<&str> = WRITES.iter().chain(READS.iter()).copied().collect();
        decided.sort_unstable();
        for m in &in_trait {
            assert!(in_guard.contains(m), "Speaker::{m} is not forwarded by Guarded: it would run the trait's default, unguarded");
            assert!(decided.binary_search(&m.as_str()).is_ok(), "Speaker::{m} is in neither WRITES nor READS: decide whether it changes something, and test it");
        }
        for w in WRITES {
            assert!(call_write(&den().1, w).is_some(), "{w} has no call");
        }
    }
}
