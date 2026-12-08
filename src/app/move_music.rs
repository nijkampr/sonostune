//! Move the music to another room: what plays here goes on in the other room and stops here.
//!
//! The room that plays leads its group, and the lead can be handed to another room: the music, the place in
//! it and the queue go along, and the old leader leaves and plays on its own. So the other room first joins
//! this room's group, at this room's volume, and then takes over the lead. Nothing is copied or kept: not a
//! queue, not a radio station's address. Whatever fails half way, both rooms are put back as they were, also
//! when something panics (the guard below does it on the way out).

use super::grouping::names;
use super::playback::{self, Open, Ours};
use super::ports::Speaker;
use crate::domain::now::clean_text;
use crate::domain::player::{find_room, Found};
use crate::domain::{Play, Player, Source};
use crate::i18n::{list_comma, msg};
use crate::R;

use super::connect::several_called;

/// Move what the room of `sp` plays to the room called `target`. `rooms` is every room on the network.
pub fn move_music(sp: &dyn Speaker, rooms: &[Player], ours: Ours, open: Open, target: &str) -> R<String> {
    let me = sp.player();
    let mine = clean_text(&me.room);
    let others: Vec<Player> = rooms.iter().filter(|p| p.uuid != me.uuid && p.room != me.room).cloned().collect();
    let list = || list_comma(&others.iter().map(|p| clean_text(&p.room)).collect::<Vec<_>>());
    let wanted = target.trim();
    if wanted.is_empty() {
        return Err(msg!("move-say-which", rooms = list()).into());
    }
    if wanted.eq_ignore_ascii_case(me.room.trim()) {
        return Err(msg!("move-itself", room = mine.as_str(), rooms = list()).into());
    }
    let to = match find_room(&others, wanted) {
        Found::One(p) => p.clone(),
        Found::Several(same) => return Err(several_called(wanted, &same)),
        Found::Nobody => {
            return Err(if others.is_empty() { msg!("move-no-other-room", wanted = wanted) } else { msg!("rooms-no-room", wanted = wanted, rooms = list()) }.into());
        }
    };
    let theirs = clean_text(&to.room);
    let cant = || -> Box<dyn std::error::Error + Send + Sync> { msg!("move-cant-check", room = mine.as_str()).into() };
    let cant_theirs = || -> Box<dyn std::error::Error + Send + Sync> { msg!("move-target-cant-check", other = theirs.as_str()).into() };

    // a room that follows another plays that room's music: the move starts there
    let lead = sp.coordinator_of(&me.uuid).map_err(|_| cant())?;
    if lead != me.uuid {
        let lead_room = rooms.iter().find(|p| p.uuid == lead).map(|p| clean_text(&p.room)).unwrap_or_default();
        let command = format!("sonostune --room \"{lead_room}\" move \"{theirs}\"");
        return Err(msg!("move-follows", room = mine.as_str(), lead = lead_room.as_str(), command = command).into());
    }

    // what can't move, said before anything changes
    let n = playback::now(sp, ours(sp).as_deref())?;
    match &n.source {
        Source::Tv => return Err(msg!("move-tv", room = mine.as_str()).into()),
        Source::LineIn => return Err(msg!("move-line-in", room = mine.as_str()).into()),
        Source::Nothing => return Err(msg!("move-nothing", room = mine.as_str()).into()),
        Source::Following(_) => return Err(cant()),
        _ => {}
    }

    // the other room: in this group already, or on its own and quiet. A room with a group of its own, or music of its own, is not ours to take over.
    let their_lead = sp.coordinator_of(&to.uuid).map_err(|_| cant_theirs())?;
    let was_with_us = their_lead == me.uuid;
    if !was_with_us {
        if their_lead != to.uuid || leads_others(sp, rooms, &to, &me.uuid).map_err(|_| cant_theirs())? {
            let command = format!("sonostune --room \"{theirs}\" ungroup");
            return Err(msg!("move-target-grouped", other = theirs.as_str(), command = command).into());
        }
        let busy = playback::now(&*open(to.clone()), None).map_err(|_| cant_theirs())?;
        if matches!(busy.state, Play::Playing | Play::Busy) {
            return Err(msg!("move-target-busy", other = theirs.as_str()).into());
        }
    }
    let mates: Vec<String> = sp.grouped_with().map_err(|_| cant())?.into_iter().filter(|m| !m.trim().eq_ignore_ascii_case(to.room.trim())).collect();
    let volume = sp.room_volume(me).map_err(|_| cant())?;
    let their_volume = sp.room_volume(&to).map_err(|_| cant_theirs())?;

    let mut undo = Undo { sp, me, to: &to, was_with_us, their_volume, volume_set: false, joined: false, handed: false, armed: true };
    let fail = |undo: &mut Undo, why: String| -> Box<dyn std::error::Error + Send + Sync> {
        if undo.put_back() {
            msg!("move-failed-back", other = theirs.as_str(), why = why).into()
        } else {
            msg!("move-failed-stuck", room = mine.as_str(), other = theirs.as_str(), why = why).into()
        }
    };

    // the other room is silent while it is alone, so its volume is set before anything can be heard
    if let Err(e) = sp.set_room_volume(&to, volume) {
        return Err(fail(&mut undo, e.to_string()));
    }
    undo.volume_set = true;
    if !was_with_us {
        if let Err(e) = sp.join_room(&to, &me.uuid) {
            // it may have joined after all
            undo.joined = true;
            return Err(fail(&mut undo, e.to_string()));
        }
        undo.joined = true;
    }
    let handed = sp.hand_over(me, &to.uuid);
    // trust the layout, not the answer: a refusal may have come after the lead moved
    let leads = sp.coordinator_of(&to.uuid).is_ok_and(|c| c == to.uuid);
    undo.handed = leads;
    if let Err(e) = handed {
        return Err(fail(&mut undo, e.to_string()));
    }
    let alone = sp.coordinator_of(&me.uuid).is_ok_and(|c| c == me.uuid);
    if !(leads && alone) {
        return Err(fail(&mut undo, msg!("move-not-confirmed")));
    }
    undo.armed = false;

    // this room is on its own now: make sure it is quiet
    let _ = sp.stop();
    let said = msg!("move-done", room = mine.as_str(), other = theirs.as_str(), volume = volume);
    Ok(if mates.is_empty() { said } else { format!("{said} {}", msg!("move-done-with", rooms = names(&mates), other = theirs.as_str())) })
}

/// Does another room follow `to`? `not` is the unit of the room the music comes from, which doesn't count.
fn leads_others(sp: &dyn Speaker, rooms: &[Player], to: &Player, not: &str) -> R<bool> {
    for p in rooms.iter().filter(|p| p.uuid != to.uuid && p.uuid != not) {
        if sp.coordinator_of(&p.uuid)? == to.uuid {
            return Ok(true);
        }
    }
    Ok(false)
}

/// What to put back if the move doesn't finish. Dropping it before it was defused puts the rooms back too
/// (a panic is a way out as well).
struct Undo<'a> {
    sp: &'a dyn Speaker,
    me: &'a Player,
    to: &'a Player,
    was_with_us: bool,
    their_volume: i64,
    volume_set: bool,
    joined: bool,
    handed: bool,
    armed: bool,
}

impl Undo<'_> {
    /// Put both rooms back, as far as it goes. True when everything is as it was.
    fn put_back(&mut self) -> bool {
        self.armed = false;
        let mut all = true;
        if self.handed {
            // the lead goes back to this room, and the other room is where it was
            let back = self.sp.join_room(self.me, &self.to.uuid).and_then(|_| self.sp.hand_over(self.to, &self.me.uuid));
            all &= back.is_ok();
            if back.is_ok() {
                self.handed = false;
                if self.was_with_us {
                    all &= self.sp.join_room(self.to, &self.me.uuid).is_ok();
                }
            }
        } else if self.joined && !self.was_with_us {
            let out = self.sp.leave_room(self.to);
            all &= out.is_ok();
        }
        if self.volume_set {
            let back = self.sp.set_room_volume(self.to, self.their_volume);
            all &= back.is_ok();
        }
        all
    }
}

impl Drop for Undo<'_> {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.put_back()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::FakeSpeaker;
    use crate::domain::NowPlaying;

    const ME: &str = "RINCON_FAKE01400";

    fn p(room: &str, uuid: &str) -> Player {
        Player { address: "192.0.2.9".into(), uuid: uuid.into(), room: room.into() }
    }

    fn rooms() -> Vec<Player> {
        vec![p("Fake Room", ME), p("Kitchen", "RINCON_K"), p("Office", "RINCON_O")]
    }

    /// The fake is "Fake Room", playing from `source` at volume 30; Kitchen is quiet at 10 and Office at 5.
    fn house(source: Source) -> FakeSpeaker {
        let sp = FakeSpeaker::new();
        sp.set_now(NowPlaying { source, state: Play::Playing, ..NowPlaying::default() });
        sp.edit(|s| s.volume = 30);
        sp.set_room_volume(&p("Kitchen", "RINCON_K"), 10).unwrap();
        sp.set_room_volume(&p("Office", "RINCON_O"), 5).unwrap();
        sp
    }

    fn quiet(player: Player) -> Box<dyn Speaker> {
        let other = FakeSpeaker::with_player(player);
        other.set_now(NowPlaying { state: Play::Stopped, ..NowPlaying::default() });
        Box::new(other)
    }

    fn go(sp: &FakeSpeaker, to: &str) -> R<String> {
        move_music(sp, &rooms(), &|_| None, &quiet, to)
    }

    fn kitchen() -> Player {
        p("Kitchen", "RINCON_K")
    }

    fn lead_of(sp: &FakeSpeaker, uuid: &str) -> String {
        sp.coordinator_of(uuid).unwrap()
    }

    #[test]
    fn music_of_every_kind_moves_and_this_room_goes_quiet() {
        for source in [Source::Queue, Source::Radio, Source::Spotify, Source::File, Source::Stream] {
            let sp = house(source.clone());
            let said = go(&sp, "kitchen").unwrap();
            assert_eq!(said, "The music moved from Fake Room to Kitchen, at volume 30. Fake Room is quiet and plays on its own now.", "{source:?}");
            assert_eq!(sp.changes(), ["RINCON_K joins RINCON_FAKE01400", "RINCON_FAKE01400 hands over to RINCON_K"], "{source:?}");
            assert_eq!(lead_of(&sp, "RINCON_K"), "RINCON_K");
            assert_eq!(lead_of(&sp, ME), ME, "{source:?}: out of the group");
            assert!(sp.grouped_with().unwrap().is_empty());
            assert_eq!(sp.volume_of("RINCON_K"), 30, "the volume went along");
            assert_eq!(sp.volume_of(ME), 30, "this room's own volume is left alone");
            assert_eq!(sp.state().transport, "STOPPED", "{source:?}");
        }
    }

    #[test]
    fn the_tv_and_a_line_in_can_not_move_and_nothing_changes() {
        for (source, words) in [(Source::Tv, "TV sound can't move"), (Source::LineIn, "line-in"), (Source::Nothing, "nothing to move")] {
            let sp = house(source);
            let e = go(&sp, "Kitchen").unwrap_err().to_string();
            assert!(e.contains(words), "{e}");
            assert!(sp.changes().is_empty(), "no group change was asked");
            assert_eq!(sp.volume_of("RINCON_K"), 10);
        }
    }

    #[test]
    fn a_failed_join_leaves_both_rooms_as_they_were() {
        let sp = house(Source::Queue);
        sp.fail_join(true);
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.contains("Couldn't move the music to Kitchen") && e.ends_with("Both rooms are as they were."), "{e}");
        assert_eq!(sp.volume_of("RINCON_K"), 10, "Kitchen's own volume is back");
        assert_eq!(lead_of(&sp, "RINCON_K"), "RINCON_K");
        assert_eq!(lead_of(&sp, ME), ME);
        assert!(sp.grouped_with().unwrap().is_empty());
    }

    #[test]
    fn a_refused_hand_over_takes_the_other_room_out_again() {
        let sp = house(Source::Queue);
        sp.fail_hand_over(true);
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.ends_with("Both rooms are as they were."), "{e}");
        assert_eq!(sp.changes(), ["RINCON_K joins RINCON_FAKE01400", "RINCON_K leaves"]);
        assert_eq!(sp.volume_of("RINCON_K"), 10);
        assert_eq!(lead_of(&sp, "RINCON_K"), "RINCON_K");
        assert!(sp.grouped_with().unwrap().is_empty(), "this room still plays alone");
    }

    #[test]
    fn a_hand_over_that_did_nothing_is_not_believed() {
        let sp = house(Source::Queue);
        sp.ignore_hand_over(true);
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.contains("didn't hand the music over") && e.ends_with("Both rooms are as they were."), "{e}");
        assert_eq!(lead_of(&sp, "RINCON_K"), "RINCON_K", "Kitchen is out of our group again");
        assert_eq!(sp.volume_of("RINCON_K"), 10);
        assert_ne!(sp.state().transport, "STOPPED", "this room was never stopped");
    }

    #[test]
    fn when_putting_back_fails_too_it_says_where_to_look() {
        let sp = house(Source::Queue);
        sp.fail_hand_over(true);
        sp.fail_leave_room(true);
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.contains("couldn't put the rooms back as they were") && e.contains("Check the Sonos app"), "{e}");
        assert!(!e.contains("Both rooms are as they were"), "{e}");
    }

    #[test]
    fn a_panic_on_the_way_still_puts_the_other_room_back() {
        let sp = house(Source::Queue);
        sp.panic_hand_over(true);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| go(&sp, "Kitchen")));
        assert!(result.is_err(), "the panic went on");
        assert_eq!(lead_of(&sp, "RINCON_K"), "RINCON_K", "Kitchen is out of the group");
        assert_eq!(sp.volume_of("RINCON_K"), 10);
        assert_eq!(lead_of(&sp, ME), ME);
    }

    #[test]
    fn a_room_in_another_group_is_left_alone() {
        let sp = house(Source::Queue);
        sp.join_room(&kitchen(), "RINCON_O").unwrap();
        let before = sp.changes();
        // Kitchen follows Office
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.contains("Kitchen plays together with other rooms") && e.contains("sonostune --room \"Kitchen\" ungroup"), "{e}");
        // Office leads Kitchen
        let e = go(&sp, "Office").unwrap_err().to_string();
        assert!(e.contains("Office plays together with other rooms"), "{e}");
        assert_eq!(sp.changes(), before, "nothing was asked of any speaker");
        assert_eq!(sp.volume_of("RINCON_K"), 10);
        assert_eq!(sp.volume_of("RINCON_O"), 5);
    }

    #[test]
    fn a_room_that_plays_already_is_not_taken_over() {
        let sp = house(Source::Queue);
        let busy = |player: Player| -> Box<dyn Speaker> {
            let other = FakeSpeaker::with_player(player);
            other.set_now(NowPlaying { source: Source::Radio, state: Play::Playing, ..NowPlaying::default() });
            Box::new(other)
        };
        let e = move_music(&sp, &rooms(), &|_| None, &busy, "Kitchen").unwrap_err().to_string();
        assert!(e.contains("Kitchen is playing something already") && e.contains("Nothing was changed"), "{e}");
        assert!(sp.changes().is_empty());
    }

    #[test]
    fn a_room_that_is_in_this_group_already_just_takes_the_lead() {
        let sp = house(Source::Queue);
        sp.join_room(&kitchen(), ME).unwrap();
        let said = go(&sp, "Kitchen").unwrap();
        assert!(said.starts_with("The music moved from Fake Room to Kitchen"), "{said}");
        assert_eq!(lead_of(&sp, "RINCON_K"), "RINCON_K");
        assert_eq!(lead_of(&sp, ME), ME);
        assert_eq!(sp.changes().last().unwrap(), "RINCON_FAKE01400 hands over to RINCON_K");
        assert_eq!(sp.changes().len(), 2, "it didn't join again: {:?}", sp.changes());
    }

    #[test]
    fn rooms_that_followed_this_room_follow_the_new_one() {
        let sp = house(Source::Queue);
        sp.join_room(&p("Office", "RINCON_O"), ME).unwrap();
        let said = go(&sp, "Kitchen").unwrap();
        assert!(said.ends_with("Office still plays together with Kitchen."), "{said}");
        assert_eq!(lead_of(&sp, "RINCON_O"), "RINCON_K");
        assert_eq!(lead_of(&sp, ME), ME);
    }

    #[test]
    fn a_refused_hand_over_keeps_a_room_that_was_in_the_group() {
        let sp = house(Source::Queue);
        sp.join_room(&kitchen(), ME).unwrap();
        sp.fail_hand_over(true);
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.ends_with("Both rooms are as they were."), "{e}");
        assert_eq!(lead_of(&sp, "RINCON_K"), ME, "it was in the group before and still is");
        assert_eq!(sp.volume_of("RINCON_K"), 10);
    }

    #[test]
    fn a_room_that_plays_with_another_sends_you_to_the_leader() {
        let sp = house(Source::Queue);
        sp.join("RINCON_O").unwrap();
        let before = sp.changes();
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.contains("Fake Room plays together with Office") && e.contains("sonostune --room \"Office\" move \"Kitchen\""), "{e}");
        assert_eq!(sp.changes(), before);
    }

    #[test]
    fn rooms_that_do_not_work_are_refused_before_anything_changes() {
        let sp = house(Source::Queue);
        assert!(go(&sp, "  ").unwrap_err().to_string().contains("Say which room the music should move to. Rooms: "));
        assert!(go(&sp, "fake room").unwrap_err().to_string().contains("already"));
        assert!(go(&sp, "Garage").unwrap_err().to_string().contains("no room called 'Garage'"));
        let alone = move_music(&sp, &[p("Fake Room", ME)], &|_| None, &quiet, "Garage").unwrap_err().to_string();
        assert!(alone.contains("no other room to move the music to"), "{alone}");
        let mut twice = rooms();
        twice.push(p("kitchen", "RINCON_K2"));
        let e = move_music(&sp, &twice, &|_| None, &quiet, "KITCHEN").unwrap_err();
        assert_eq!(crate::app::coded::code_of(&*e), crate::app::coded::Code::DuplicateRoom);
        assert!(sp.changes().is_empty());
    }

    #[test]
    fn a_speaker_that_can_not_be_read_stops_the_move_before_it_starts() {
        let sp = house(Source::Queue);
        sp.fail_group_check(true);
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.contains("nothing was moved") && e.contains("try again"), "{e}");
        assert!(sp.changes().is_empty());
    }

    #[test]
    fn a_volume_that_will_not_set_stops_the_move_and_changes_no_group() {
        let sp = house(Source::Queue);
        sp.fail_volume_of("RINCON_K");
        let e = go(&sp, "Kitchen").unwrap_err().to_string();
        assert!(e.ends_with("Both rooms are as they were."), "{e}");
        assert!(sp.changes().is_empty());
    }

    /// The put-back after the lead was handed over: the lead goes back, and so does a room that was in the group.
    #[test]
    fn handing_the_lead_back_restores_both_rooms() {
        for was_with_us in [false, true] {
            let sp = house(Source::Queue);
            let (me, k) = (sp.player().clone(), kitchen());
            sp.join_room(&k, ME).unwrap();
            sp.hand_over(&me, "RINCON_K").unwrap();
            let mut undo = Undo { sp: &sp, me: &me, to: &k, was_with_us, their_volume: 10, volume_set: true, joined: true, handed: true, armed: true };
            assert!(undo.put_back());
            assert_eq!(lead_of(&sp, ME), ME);
            assert_eq!(lead_of(&sp, "RINCON_K"), if was_with_us { ME.to_string() } else { "RINCON_K".to_string() });
            assert_eq!(sp.volume_of("RINCON_K"), 10);
        }
    }
}
