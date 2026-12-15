//! The rooms of the house at a glance, for the phone's Rooms page: whether each room plays, and which rooms it plays together with.
//! Only reads. Every room is asked on its own, so one that does not answer is marked and the others still show.

use super::playback::Open;
use super::ports::Speaker;
use crate::domain::{Play, Player};

/// What a room is doing, as far as its speaker says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoomState {
    Playing,
    Paused,
    /// Stopped, or nothing to play.
    Quiet,
    /// The speaker did not answer.
    Unreachable,
}

/// One room of the house.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomLine {
    pub room: Player,
    pub state: RoomState,
    /// The other rooms that play together with this one, in the order of the list. Empty when it plays on its own, and when the layout can't be read.
    pub with: Vec<Player>,
}

/// Look at every room of `rooms` (the whole house, this room among them). `sp` is this room's speaker, which also answers for the layout;
/// `open` opens the speaker of another room. A room that follows another shows what the room it follows is doing.
pub fn glance(sp: &dyn Speaker, rooms: &[Player], open: Open) -> Vec<RoomLine> {
    let me = sp.player();
    // the same unit heard twice is one room; two rooms with the same name are two
    let mut list: Vec<&Player> = Vec::new();
    for p in rooms {
        if !list.iter().any(|q| q.uuid == p.uuid) {
            list.push(p);
        }
    }
    let leads: Vec<Option<String>> = list.iter().map(|p| sp.coordinator_of(&p.uuid).ok()).collect();
    let own: Vec<RoomState> = list
        .iter()
        .map(|p| {
            let asked = if p.uuid == me.uuid { sp.transport() } else { open((*p).clone()).transport() };
            match asked {
                Ok(t) => match Play::from_transport(&t) {
                    Play::Playing | Play::Busy => RoomState::Playing,
                    Play::Paused => RoomState::Paused,
                    Play::Stopped => RoomState::Quiet,
                },
                Err(_) => RoomState::Unreachable,
            }
        })
        .collect();
    list.iter()
        .enumerate()
        .map(|(i, p)| {
            let with = match &leads[i] {
                Some(lead) => list.iter().enumerate().filter(|(j, q)| *j != i && leads[*j].as_ref() == Some(lead) && q.uuid != p.uuid).map(|(_, q)| (*q).clone()).collect(),
                None => Vec::new(),
            };
            // a member plays what its leader plays, when the leader answers
            let state = match (&leads[i], own[i]) {
                (_, RoomState::Unreachable) => RoomState::Unreachable,
                (Some(lead), _) if *lead != p.uuid => list.iter().position(|q| q.uuid == *lead).map(|k| own[k]).filter(|s| *s != RoomState::Unreachable).unwrap_or(own[i]),
                (_, s) => s,
            };
            RoomLine { room: (*p).clone(), state, with }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::FakeSpeaker;
    use crate::domain::NowPlaying;

    const ME: &str = "RINCON_FAKE01400";

    fn p(room: &str, uuid: &str) -> Player {
        Player { address: format!("192.0.2.{}", uuid.len()), uuid: uuid.into(), room: room.into() }
    }

    fn rooms() -> Vec<Player> {
        vec![p("Fake Room", ME), p("Kitchen", "RINCON_K"), p("Office", "RINCON_O")]
    }

    fn transport_of(t: &'static str) -> impl Fn(Player) -> Box<dyn Speaker> {
        move |player| {
            let other = FakeSpeaker::with_player(player);
            other.edit(|s| s.transport = t.into());
            Box::new(other)
        }
    }

    fn me(transport: &str) -> FakeSpeaker {
        let sp = FakeSpeaker::new();
        sp.set_now(NowPlaying::default());
        sp.edit(|s| s.transport = transport.into());
        sp
    }

    #[test]
    fn every_room_says_whether_it_plays_pauses_or_has_nothing() {
        let sp = me("PLAYING");
        let seen = glance(&sp, &rooms(), &|player| {
            let other = FakeSpeaker::with_player(player.clone());
            other.edit(|s| s.transport = if player.room == "Kitchen" { "PAUSED_PLAYBACK".into() } else { "STOPPED".into() });
            Box::new(other)
        });
        assert_eq!(seen.iter().map(|l| (l.room.room.as_str(), l.state)).collect::<Vec<_>>(), [("Fake Room", RoomState::Playing), ("Kitchen", RoomState::Paused), ("Office", RoomState::Quiet)]);
        assert!(seen.iter().all(|l| l.with.is_empty()), "nobody plays together");
    }

    #[test]
    fn starting_up_counts_as_playing() {
        let seen = glance(&me("TRANSITIONING"), &rooms()[..1], &transport_of("STOPPED"));
        assert_eq!(seen[0].state, RoomState::Playing);
    }

    #[test]
    fn a_room_that_does_not_answer_is_marked_and_the_others_still_show() {
        let sp = me("PLAYING");
        let seen = glance(&sp, &rooms(), &|player| {
            let other = FakeSpeaker::with_player(player.clone());
            other.edit(|s| s.transport = "STOPPED".into());
            other.fail_transport(player.room == "Kitchen");
            Box::new(other)
        });
        assert_eq!(seen[1].state, RoomState::Unreachable);
        assert_eq!(seen[0].state, RoomState::Playing);
        assert_eq!(seen[2].state, RoomState::Quiet);
    }

    #[test]
    fn this_room_not_answering_is_marked_too() {
        let sp = me("PLAYING");
        sp.fail_transport(true);
        let seen = glance(&sp, &rooms(), &transport_of("PLAYING"));
        assert_eq!(seen[0].state, RoomState::Unreachable);
        assert_eq!(seen[1].state, RoomState::Playing);
    }

    #[test]
    fn rooms_that_play_together_name_each_other_and_a_member_shows_what_its_leader_does() {
        let sp = me("PAUSED_PLAYBACK");
        sp.set_coordinator("RINCON_K", ME);
        // Kitchen itself says "stopped": it follows Fake Room, which is paused
        let seen = glance(&sp, &rooms(), &transport_of("STOPPED"));
        assert_eq!(seen[0].with.iter().map(|q| q.room.as_str()).collect::<Vec<_>>(), ["Kitchen"]);
        assert_eq!(seen[1].with.iter().map(|q| q.room.as_str()).collect::<Vec<_>>(), ["Fake Room"]);
        assert!(seen[2].with.is_empty());
        assert_eq!((seen[0].state, seen[1].state, seen[2].state), (RoomState::Paused, RoomState::Paused, RoomState::Quiet));
    }

    #[test]
    fn a_leader_that_does_not_answer_leaves_the_member_with_its_own_word() {
        let sp = me("PLAYING");
        sp.fail_transport(true);
        sp.set_coordinator("RINCON_K", ME);
        let seen = glance(&sp, &rooms(), &transport_of("PAUSED_PLAYBACK"));
        assert_eq!(seen[0].state, RoomState::Unreachable);
        assert_eq!(seen[1].state, RoomState::Paused);
    }

    #[test]
    fn a_layout_that_can_not_be_read_still_gives_every_room_its_state() {
        let sp = me("PLAYING");
        sp.fail_coordinator(true);
        let seen = glance(&sp, &rooms(), &transport_of("PAUSED_PLAYBACK"));
        assert!(seen.iter().all(|l| l.with.is_empty()));
        assert_eq!(seen[1].state, RoomState::Paused);
    }

    #[test]
    fn two_rooms_with_the_same_name_stay_two_rooms_and_one_unit_heard_twice_is_one() {
        let sp = me("PLAYING");
        let mut all = rooms();
        all.push(p("Kitchen", "RINCON_K2"));
        all.push(p("Kitchen", "RINCON_K2"));
        let seen = glance(&sp, &all, &transport_of("STOPPED"));
        assert_eq!(seen.iter().filter(|l| l.room.room == "Kitchen").map(|l| l.room.uuid.as_str()).collect::<Vec<_>>(), ["RINCON_K", "RINCON_K2"]);
        assert_eq!(seen.len(), 4);
    }
}
