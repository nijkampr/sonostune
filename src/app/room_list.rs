//! The rooms of the house at a glance, for the phone's Rooms page: whether each room plays, and which rooms it plays together with.
//! Only reads. The layout is read once, the rooms are asked at the same time, and one look has a time limit: a room that has not answered by then
//! is marked as not reachable and the others still show. A room that is slow keeps its thread until its own call ends, and the number of threads
//! out is counted and capped, so a house of dead speakers can't pile them up.

use super::ports::Speaker;
use crate::domain::now::clean_text;
use crate::domain::{Play, Player};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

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

/// Opens the speaker of another room, from any thread.
pub type Opener = Arc<dyn Fn(Player) -> Box<dyn Speaker> + Send + Sync>;

/// How a look is kept in bounds.
#[derive(Clone)]
pub struct Look {
    /// The whole look, from the first room asked.
    pub limit: Duration,
    /// The rooms being asked now, across looks. A room is not asked while this many are out.
    pub running: Arc<AtomicUsize>,
    pub cap: usize,
}

/// How long a room may take to answer in a look.
pub const ROOM_LIMIT: Duration = Duration::from_secs(4);
/// How many rooms a look asks at once; more are shown as not reachable.
pub const ROOMS_CAP: usize = 16;

impl Look {
    pub fn new() -> Look {
        Look { limit: ROOM_LIMIT, running: Arc::new(AtomicUsize::new(0)), cap: ROOMS_CAP }
    }

    /// A room is still being asked from an earlier look: no new look starts yet.
    pub fn busy(&self) -> bool {
        self.running.load(Ordering::SeqCst) > 0
    }
}

impl Default for Look {
    fn default() -> Self {
        Self::new()
    }
}

/// Counts one room being asked, and takes the count back however the thread ends.
struct Out(Arc<AtomicUsize>);

impl Drop for Out {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn state_of(asked: crate::R<String>) -> RoomState {
    match asked {
        Ok(t) => match Play::from_transport(&t) {
            Play::Playing | Play::Busy => RoomState::Playing,
            Play::Paused => RoomState::Paused,
            Play::Stopped => RoomState::Quiet,
        },
        Err(_) => RoomState::Unreachable,
    }
}

/// The rooms of the house as one reading of the layout said: each room and the unit that leads its group (None when the layout does not say).
#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub rooms: Vec<Player>,
    pub leads: Vec<Option<String>>,
}

impl Layout {
    /// The same unit heard twice is one room; two rooms with the same name are two. `leads` goes with `rooms`, one for each.
    pub fn new(rooms: Vec<Player>, leads: Vec<Option<String>>) -> Layout {
        let mut out = Layout::default();
        for (i, p) in rooms.into_iter().enumerate() {
            if !out.rooms.iter().any(|q| q.uuid == p.uuid) {
                out.rooms.push(p);
                out.leads.push(leads.get(i).cloned().flatten());
            }
        }
        out
    }
}

/// Look at every room of the layout (this room among them), all at the same time on threads of their own. Every room gets all of `look.limit`,
/// counted from when the questions go out; one that has not answered by then is marked as not reachable. A room that follows another shows what
/// the room it follows is doing. `open` opens the speaker of a room.
pub fn glance(layout: &Layout, open: &Opener, look: &Look) -> Vec<RoomLine> {
    let (list, leads) = (&layout.rooms, &layout.leads);
    let mut own: Vec<Option<RoomState>> = vec![None; list.len()];
    let (tx, rx) = channel();
    let mut waiting = 0;
    for (i, p) in list.iter().enumerate() {
        if look.running.load(Ordering::SeqCst) >= look.cap {
            // too many are out already: this one is not asked, and says it did not answer
            own[i] = Some(RoomState::Unreachable);
        } else {
            look.running.fetch_add(1, Ordering::SeqCst);
            let (guard, tx, open, p) = (Out(look.running.clone()), tx.clone(), open.clone(), p.clone());
            std::thread::spawn(move || {
                let _out = guard;
                let state = state_of(open(p).transport());
                let _ = tx.send((i, state));
            });
            waiting += 1;
        }
    }
    drop(tx);
    let started = Instant::now();
    while waiting > 0 {
        match rx.recv_timeout(look.limit.saturating_sub(started.elapsed())) {
            Ok((i, state)) => {
                own[i] = Some(state);
                waiting -= 1;
            }
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break,
        }
    }
    let own: Vec<RoomState> = own.into_iter().map(|s| s.unwrap_or(RoomState::Unreachable)).collect();
    list.iter()
        .enumerate()
        .map(|(i, p)| {
            let with = match &leads[i] {
                Some(lead) => list.iter().enumerate().filter(|(j, q)| *j != i && leads[*j].as_ref() == Some(lead) && q.uuid != p.uuid).map(|(_, q)| q.clone()).collect(),
                None => Vec::new(),
            };
            // a member plays what its leader plays, when the leader answers
            let state = match (&leads[i], own[i]) {
                (_, RoomState::Unreachable) => RoomState::Unreachable,
                (Some(lead), _) if *lead != p.uuid => list.iter().position(|q| q.uuid == *lead).map(|k| own[k]).filter(|s| *s != RoomState::Unreachable).unwrap_or(own[i]),
                (_, s) => s,
            };
            RoomLine { room: p.clone(), state, with }
        })
        .collect()
}

/// The whole look: read the layout (one reading, which gets `layout_limit` and no more), then ask every room. None when the layout can't be read in time,
/// or lists no room: the page keeps what it had and says it may be out of date.
pub fn look_at_the_house(read_layout: impl FnOnce() -> crate::R<Layout> + Send + 'static, layout_limit: Duration, open: &Opener, look: &Look) -> Option<Vec<RoomLine>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(read_layout().ok());
    });
    let layout = rx.recv_timeout(layout_limit).ok()??;
    if layout.rooms.is_empty() {
        return None;
    }
    Some(glance(&layout, open, look))
}

/// A room of the house for the page: what the last look said about it, and whether it plays together with the room that is controlled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub room: Player,
    /// None while nothing is known yet.
    pub state: Option<RoomState>,
    /// The other rooms it plays together with (for a room that is not in this room's group, what it says about itself).
    pub with: Vec<Player>,
    /// In the group of the room that is controlled (that room included).
    pub together: bool,
}

/// The rooms to list, in the order to show them: the room that is controlled first, then the rooms that play together with it, then the rest A to Z.
/// `glance` is what the last look at the house said (it may be empty: nothing is known yet, and `known` is the list of rooms the window has).
/// `here_group` is the names the room itself says it plays together with: the newest word, but only a name. Who plays together is decided by id
/// wherever an id is known: from the look when it agrees with the room's own words, else from the names, and a name that two rooms have is only
/// settled by an id (one the last look listed in the group, or one in `joined`, a room this window just joined). Two rooms with one name are never
/// both taken for it. `lost`: the room that is controlled can't be reached.
pub fn members(here: &Player, here_group: &[String], glance: &[RoomLine], known: &[Player], joined: &[String], lost: bool) -> Vec<Member> {
    let mut all: Vec<(Player, Option<RoomState>, Vec<Player>)> = if glance.is_empty() {
        let mut v: Vec<(Player, Option<RoomState>, Vec<Player>)> = Vec::new();
        for p in known {
            if !v.iter().any(|(q, _, _)| q.uuid == p.uuid) {
                v.push((p.clone(), None, Vec::new()));
            }
        }
        v
    } else {
        glance.iter().map(|l| (l.room.clone(), Some(l.state), l.with.clone())).collect()
    };
    if !all.iter().any(|(p, _, _)| p.uuid == here.uuid) {
        all.push((here.clone(), None, Vec::new()));
    }
    let said = |n: &str, p: &Player| crate::domain::rooms::same(n, &p.room);
    let listed: Vec<String> = match all.iter().find(|(p, _, _)| p.uuid == here.uuid) {
        Some((_, Some(_), with)) => with.iter().map(|p| p.uuid.clone()).collect(),
        _ => Vec::new(),
    };
    let look_agrees = listed.len() == here_group.len()
        && listed.iter().all(|id| all.iter().any(|(p, _, _)| p.uuid == *id && here_group.iter().any(|n| said(n, p))));
    let mates: Vec<String> = if look_agrees {
        listed
    } else {
        // by name; a name that more rooms have than the room says is settled by an id that is known, never guessed
        let mut taken: Vec<String> = Vec::new();
        let mut names: Vec<&String> = here_group.iter().collect();
        names.dedup_by(|a, b| crate::domain::rooms::same(a, b));
        for n in names {
            let wanted = here_group.iter().filter(|g| crate::domain::rooms::same(g, n)).count();
            let fits: Vec<&Player> = all.iter().map(|(p, _, _)| p).filter(|p| p.uuid != here.uuid && said(n, p)).collect();
            if fits.len() <= wanted {
                taken.extend(fits.iter().map(|p| p.uuid.clone()));
            } else {
                let known_ids = fits.iter().filter(|p| listed.contains(&p.uuid) || joined.contains(&p.uuid)).take(wanted);
                taken.extend(known_ids.map(|p| p.uuid.clone()));
            }
        }
        taken
    };
    let mut out: Vec<Member> = all
        .into_iter()
        .map(|(room, state, with)| {
            let is_here = room.uuid == here.uuid;
            Member { together: is_here || mates.contains(&room.uuid), state: if is_here && lost { Some(RoomState::Unreachable) } else { state }, room, with }
        })
        .collect();
    out.sort_by_key(|m| (m.room.uuid != here.uuid, !m.together, clean_text(&m.room.room).to_lowercase(), m.room.uuid.clone()));
    out
}

/// What can be done with the room that is controlled, by the unit id of the rooms to pick.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choices {
    /// Rooms to play together with: every other room that answers and is not in the group already.
    pub join: Vec<String>,
    /// The room plays together with others, and can leave.
    pub leave: bool,
    /// Rooms to take the music from: not a room that plays nothing, and not one that does not answer.
    pub move_here: Vec<String>,
    /// Rooms to send the music to (only when what plays here can move: not the TV, not a line-in).
    pub move_to: Vec<String>,
    /// Other rooms that have a line-in.
    pub line_in: Vec<String>,
}

/// Who can be picked for each action of the room `here`. `line_in_rooms` are the rooms that have a line-in.
pub fn choices(members: &[Member], here: &str, line_in_rooms: &[Player], can_move: bool) -> Choices {
    let others: Vec<&Member> = members.iter().filter(|m| m.room.uuid != here && m.state != Some(RoomState::Unreachable)).collect();
    let id = |m: &&Member| m.room.uuid.clone();
    Choices {
        join: others.iter().filter(|m| !m.together).map(id).collect(),
        leave: members.iter().any(|m| m.together && m.room.uuid != here),
        move_here: others.iter().filter(|m| m.state != Some(RoomState::Quiet)).map(id).collect(),
        move_to: if can_move { others.iter().map(id).collect() } else { Vec::new() },
        line_in: others.iter().filter(|m| line_in_rooms.iter().any(|p| p.uuid == m.room.uuid)).map(id).collect(),
    }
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

    fn transport_of(t: &'static str) -> Opener {
        Arc::new(move |player| {
            let other = FakeSpeaker::with_player(player);
            other.edit(|s| s.transport = t.into());
            Box::new(other)
        })
    }

    fn look() -> Look {
        Look::new()
    }

    /// The layout `sp` reports for these rooms, and a way to open every room: this room is `sp`, the others are what `other` makes.
    fn layout_of(sp: &FakeSpeaker, rooms: &[Player]) -> Layout {
        Layout::new(rooms.to_vec(), rooms.iter().map(|p| sp.coordinator_of(&p.uuid).ok()).collect())
    }

    fn run(sp: FakeSpeaker, rooms: &[Player], other: &Opener, look: &Look) -> Vec<RoomLine> {
        let layout = layout_of(&sp, rooms);
        let (sp, other) = (Arc::new(sp), other.clone());
        let open: Opener = Arc::new(move |p| if p.uuid == ME { Box::new(sp.clone()) } else { other(p) });
        glance(&layout, &open, look)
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
        let seen = run(sp, &rooms(), &(Arc::new(|player: Player| -> Box<dyn Speaker> {
            let other = FakeSpeaker::with_player(player.clone());
            other.edit(|s| s.transport = if player.room == "Kitchen" { "PAUSED_PLAYBACK".into() } else { "STOPPED".into() });
            Box::new(other)
        }) as Opener), &look());
        assert_eq!(seen.iter().map(|l| (l.room.room.as_str(), l.state)).collect::<Vec<_>>(), [("Fake Room", RoomState::Playing), ("Kitchen", RoomState::Paused), ("Office", RoomState::Quiet)]);
        assert!(seen.iter().all(|l| l.with.is_empty()), "nobody plays together");
    }

    #[test]
    fn starting_up_counts_as_playing() {
        let seen = run(me("TRANSITIONING"), &rooms()[..1], &transport_of("STOPPED"), &look());
        assert_eq!(seen[0].state, RoomState::Playing);
    }

    #[test]
    fn a_room_that_does_not_answer_is_marked_and_the_others_still_show() {
        let sp = me("PLAYING");
        let seen = run(sp, &rooms(), &(Arc::new(|player: Player| -> Box<dyn Speaker> {
            let other = FakeSpeaker::with_player(player.clone());
            other.edit(|s| s.transport = "STOPPED".into());
            other.fail_transport(player.room == "Kitchen");
            Box::new(other)
        }) as Opener), &look());
        assert_eq!(seen[1].state, RoomState::Unreachable);
        assert_eq!(seen[0].state, RoomState::Playing);
        assert_eq!(seen[2].state, RoomState::Quiet);
    }

    #[test]
    fn this_room_not_answering_is_marked_too() {
        let sp = me("PLAYING");
        sp.fail_transport(true);
        let seen = run(sp, &rooms(), &transport_of("PLAYING"), &look());
        assert_eq!(seen[0].state, RoomState::Unreachable);
        assert_eq!(seen[1].state, RoomState::Playing);
    }

    #[test]
    fn rooms_that_play_together_name_each_other_and_a_member_shows_what_its_leader_does() {
        let sp = me("PAUSED_PLAYBACK");
        sp.set_coordinator("RINCON_K", ME);
        // Kitchen itself says "stopped": it follows Fake Room, which is paused
        let seen = run(sp, &rooms(), &transport_of("STOPPED"), &look());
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
        let seen = run(sp, &rooms(), &transport_of("PAUSED_PLAYBACK"), &look());
        assert_eq!(seen[0].state, RoomState::Unreachable);
        assert_eq!(seen[1].state, RoomState::Paused);
    }

    #[test]
    fn a_layout_that_can_not_be_read_still_gives_every_room_its_state() {
        let sp = me("PLAYING");
        sp.fail_coordinator(true);
        let seen = run(sp, &rooms(), &transport_of("PAUSED_PLAYBACK"), &look());
        assert!(seen.iter().all(|l| l.with.is_empty()));
        assert_eq!(seen[1].state, RoomState::Paused);
    }

    #[test]
    fn two_rooms_with_the_same_name_stay_two_rooms_and_one_unit_heard_twice_is_one() {
        let sp = me("PLAYING");
        let mut all = rooms();
        all.push(p("Kitchen", "RINCON_K2"));
        all.push(p("Kitchen", "RINCON_K2"));
        let seen = run(sp, &all, &transport_of("STOPPED"), &look());
        assert_eq!(seen.iter().filter(|l| l.room.room == "Kitchen").map(|l| l.room.uuid.as_str()).collect::<Vec<_>>(), ["RINCON_K", "RINCON_K2"]);
        assert_eq!(seen.len(), 4);
    }

    // --- who is together, and who can be picked

    fn line(room: &Player, state: RoomState, with: &[&Player]) -> RoomLine {
        RoomLine { room: room.clone(), state, with: with.iter().map(|p| (*p).clone()).collect() }
    }

    fn here() -> Player {
        p("Fake Room", ME)
    }

    #[test]
    fn the_room_that_is_controlled_comes_first_then_its_group_then_the_rest_a_to_z() {
        let (k, o, a) = (p("Kitchen", "RINCON_K"), p("Office", "RINCON_O"), p("Attic", "RINCON_A"));
        let seen = vec![line(&o, RoomState::Quiet, &[]), line(&a, RoomState::Paused, &[]), line(&k, RoomState::Playing, &[&here()]), line(&here(), RoomState::Playing, &[&k])];
        let m = members(&here(), &["Kitchen".into()], &seen, &[], &[], false);
        assert_eq!(m.iter().map(|m| m.room.room.as_str()).collect::<Vec<_>>(), ["Fake Room", "Kitchen", "Attic", "Office"]);
        assert_eq!(m.iter().map(|m| m.together).collect::<Vec<_>>(), [true, true, false, false]);
    }

    #[test]
    fn with_no_look_yet_the_known_rooms_are_listed_with_nothing_known_and_this_room_is_always_there() {
        let m = members(&here(), &[], &[], &[p("Kitchen", "RINCON_K"), p("Kitchen", "RINCON_K")], &[], false);
        assert_eq!(m.len(), 2, "a unit heard twice is one room, and this room is added");
        assert!(m.iter().all(|m| m.state.is_none()));
    }

    #[test]
    fn two_rooms_with_one_name_are_not_both_together_after_a_join() {
        let (k1, k2) = (p("Kitchen", "RINCON_K1"), p("Kitchen", "RINCON_K2"));
        // the look is from before the join: nobody plays together. The room now says it plays with "Kitchen".
        let stale = vec![line(&here(), RoomState::Playing, &[]), line(&k1, RoomState::Paused, &[]), line(&k2, RoomState::Paused, &[])];
        let said = ["Kitchen".to_string()];
        // no id is known: neither is taken for it, rather than both
        let m = members(&here(), &said, &stale, &[], &[], false);
        assert_eq!(m.iter().filter(|m| m.together && m.room.uuid != ME).count(), 0);
        // the window joined the second one: that id settles it
        let m = members(&here(), &said, &stale, &[], &["RINCON_K2".into()], false);
        let together: Vec<&str> = m.iter().filter(|m| m.together && m.room.uuid != ME).map(|m| m.room.uuid.as_str()).collect();
        assert_eq!(together, ["RINCON_K2"]);
        // a look that knows the group by id wins over the names
        let fresh = vec![line(&here(), RoomState::Playing, &[&k1]), line(&k1, RoomState::Playing, &[&here()]), line(&k2, RoomState::Paused, &[])];
        let m = members(&here(), &said, &fresh, &[], &[], false);
        assert_eq!(m.iter().filter(|m| m.together && m.room.uuid != ME).map(|m| m.room.uuid.as_str()).collect::<Vec<_>>(), ["RINCON_K1"]);
    }

    #[test]
    fn a_name_that_one_room_has_is_enough_when_the_look_is_old() {
        let (k, o) = (p("Kitchen", "RINCON_K"), p("Office", "RINCON_O"));
        let stale = vec![line(&here(), RoomState::Playing, &[]), line(&k, RoomState::Paused, &[]), line(&o, RoomState::Quiet, &[])];
        let m = members(&here(), &["kitchen ".into()], &stale, &[], &[], false);
        assert_eq!(m.iter().filter(|m| m.together).map(|m| m.room.uuid.as_str()).collect::<Vec<_>>(), [ME, "RINCON_K"]);
    }

    #[test]
    fn a_room_that_is_controlled_and_lost_is_listed_as_not_reachable() {
        let m = members(&here(), &[], &[line(&here(), RoomState::Playing, &[])], &[], &[], true);
        assert_eq!(m[0].state, Some(RoomState::Unreachable));
    }

    fn house() -> Vec<Member> {
        let (k, d, b, a) = (p("Kitchen", "RINCON_K"), p("Den", "RINCON_D"), p("Bedroom", "RINCON_B"), p("Attic", "RINCON_A"));
        let seen = vec![
            line(&here(), RoomState::Playing, &[&k]),
            line(&k, RoomState::Playing, &[&here()]),
            line(&d, RoomState::Paused, &[]),
            line(&b, RoomState::Quiet, &[]),
            line(&a, RoomState::Unreachable, &[]),
        ];
        members(&here(), &["Kitchen".into()], &seen, &[], &[], false)
    }

    #[test]
    fn only_rooms_outside_the_group_that_answer_can_be_joined() {
        let c = choices(&house(), ME, &[], true);
        assert_eq!(c.join, ["RINCON_B", "RINCON_D"], "not Kitchen (together already), not Attic (does not answer)");
        assert!(c.leave, "the room plays with Kitchen");
    }

    #[test]
    fn the_music_can_be_taken_from_a_room_that_plays_or_is_paused_and_not_from_a_quiet_one() {
        let c = choices(&house(), ME, &[], true);
        assert_eq!(c.move_here, ["RINCON_K", "RINCON_D"]);
    }

    #[test]
    fn the_music_can_go_to_any_room_that_answers_only_when_what_plays_can_move() {
        assert_eq!(choices(&house(), ME, &[], true).move_to, ["RINCON_K", "RINCON_B", "RINCON_D"]);
        assert!(choices(&house(), ME, &[], false).move_to.is_empty(), "the TV and a line-in do not move");
    }

    #[test]
    fn a_line_in_is_offered_for_other_rooms_that_have_one_and_answer() {
        let with = [p("Den", "RINCON_D"), p("Attic", "RINCON_A")];
        assert_eq!(choices(&house(), ME, &with, true).line_in, ["RINCON_D"]);
    }

    #[test]
    fn alone_there_is_nothing_to_pick_and_nothing_to_leave() {
        let alone = members(&here(), &[], &[line(&here(), RoomState::Playing, &[])], &[], &[], false);
        assert_eq!(choices(&alone, ME, &[], true), Choices::default());
    }

    // --- the look is kept in bounds

    fn slow(who: &'static str, ms: u64) -> Opener {
        Arc::new(move |player| {
            if player.room == who {
                std::thread::sleep(Duration::from_millis(ms));
            }
            let other = FakeSpeaker::with_player(player.clone());
            other.edit(|s| s.transport = "PLAYING".into());
            other.fail_transport(player.room.starts_with("Dead"));
            Box::new(other)
        })
    }

    fn wait_until(what: &str, mut ok: impl FnMut() -> bool) {
        let by = Instant::now() + Duration::from_secs(5);
        while !ok() {
            assert!(Instant::now() < by, "{what}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_slow_room_is_not_reachable_when_the_limit_is_up_and_the_others_show_normally() {
        let mut all = rooms();
        all.extend([p("Dead 1", "RINCON_D1"), p("Dead 2", "RINCON_D2"), p("Slow", "RINCON_S")]);
        let look = Look { limit: Duration::from_millis(200), running: Arc::new(AtomicUsize::new(0)), cap: 16 };
        let began = Instant::now();
        let seen = run(me("PLAYING"), &all, &slow("Slow", 1500), &look);
        assert!(began.elapsed() < Duration::from_millis(1200), "the look took {:?}", began.elapsed());
        let state = |room: &str| seen.iter().find(|l| l.room.room == room).unwrap().state;
        assert_eq!((state("Slow"), state("Dead 1"), state("Dead 2")), (RoomState::Unreachable, RoomState::Unreachable, RoomState::Unreachable));
        assert_eq!((state("Fake Room"), state("Kitchen"), state("Office")), (RoomState::Playing, RoomState::Playing, RoomState::Playing));
        // the slow room still has its thread out: the count says so, and a look can see it is busy
        assert!(look.busy());
        wait_until("the slow room's thread ends and is counted out", || !look.busy());
    }

    #[test]
    fn the_rooms_are_asked_at_the_same_time_not_one_after_the_other() {
        let mut all = rooms();
        all.extend((0..6).map(|i| p(&format!("Slow {i}"), &format!("RINCON_S{i}"))));
        let opener: Opener = Arc::new(|player| {
            std::thread::sleep(Duration::from_millis(300));
            let other = FakeSpeaker::with_player(player);
            other.edit(|s| s.transport = "PLAYING".into());
            Box::new(other)
        });
        let began = Instant::now();
        let seen = run(me("PLAYING"), &all, &opener, &look());
        assert!(began.elapsed() < Duration::from_millis(1200), "8 rooms of 300 ms took {:?}", began.elapsed());
        assert!(seen.iter().all(|l| l.state == RoomState::Playing));
    }

    #[test]
    fn no_more_rooms_are_asked_than_the_cap_while_threads_are_out_and_the_rest_do_not_answer() {
        let mut all = rooms();
        all.extend((0..6).map(|i| p(&format!("Slow {i}"), &format!("RINCON_S{i}"))));
        let look = Look { limit: Duration::from_millis(100), running: Arc::new(AtomicUsize::new(0)), cap: 3 };
        let opener: Opener = Arc::new(|player| {
            std::thread::sleep(Duration::from_millis(600));
            Box::new(FakeSpeaker::with_player(player))
        });
        let seen = run(me("PLAYING"), &all, &opener, &look);
        assert!(look.running.load(Ordering::SeqCst) <= 3, "{} out", look.running.load(Ordering::SeqCst));
        assert_eq!(seen.iter().filter(|l| l.state == RoomState::Unreachable).count(), 8, "every room but this one: three timed out, the rest were not asked");
        // a second look while the first has threads out starts none more, and nothing piles up
        let again = run(me("PLAYING"), &all, &opener, &look);
        assert!(look.running.load(Ordering::SeqCst) <= 3);
        assert_eq!(again.len(), 9);
        wait_until("every thread ends", || !look.busy());
    }

    /// Opens this room slowly (it answers after `ms`), the others at once.
    fn slow_me(ms: u64, transport: &'static str) -> Opener {
        Arc::new(move |player| {
            if player.uuid == ME {
                std::thread::sleep(Duration::from_millis(ms));
            }
            let s = FakeSpeaker::with_player(player);
            s.edit(|s| s.transport = transport.into());
            Box::new(s)
        })
    }

    #[test]
    fn this_room_answering_slowly_costs_the_other_rooms_nothing() {
        let sp = me("PLAYING");
        let layout = layout_of(&sp, &rooms());
        let look = Look { limit: Duration::from_millis(300), ..Look::new() };
        let began = Instant::now();
        let seen = glance(&layout, &slow_me(2000, "PLAYING"), &look);
        assert!(began.elapsed() < Duration::from_millis(1500), "waited {:?}", began.elapsed());
        assert_eq!(seen.iter().map(|l| l.state).collect::<Vec<_>>(), [RoomState::Unreachable, RoomState::Playing, RoomState::Playing], "only this room is not reachable");
        wait_until("the slow thread ends", || !look.busy());
    }

    fn ok_layout() -> crate::R<Layout> {
        Ok(Layout::new(rooms(), vec![None; 3]))
    }

    #[test]
    fn a_layout_that_comes_in_time_is_looked_at() {
        let seen = look_at_the_house(ok_layout, Duration::from_secs(2), &transport_of("PLAYING"), &look()).expect("a look");
        assert_eq!(seen.len(), 3);
        assert!(seen.iter().all(|l| l.state == RoomState::Playing));
    }

    #[test]
    fn a_layout_that_fails_is_a_failed_look_and_no_room_is_asked() {
        let asked = Arc::new(AtomicUsize::new(0));
        let a = asked.clone();
        let open: Opener = Arc::new(move |p| {
            a.fetch_add(1, Ordering::SeqCst);
            Box::new(FakeSpeaker::with_player(p))
        });
        assert!(look_at_the_house(|| Err("GetZoneGroupState failed".into()), Duration::from_secs(2), &open, &look()).is_none());
        assert!(look_at_the_house(|| Ok(Layout::default()), Duration::from_secs(2), &open, &look()).is_none(), "a layout without rooms says nothing");
        assert_eq!(asked.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_layout_that_takes_too_long_is_a_failed_look_at_its_own_limit() {
        let began = Instant::now();
        let seen = look_at_the_house(
            || {
                std::thread::sleep(Duration::from_millis(1500));
                ok_layout()
            },
            Duration::from_millis(150),
            &transport_of("PLAYING"),
            &look(),
        );
        assert!(seen.is_none());
        assert!(began.elapsed() < Duration::from_millis(1000), "gave up after {:?}", began.elapsed());
    }

    #[test]
    fn every_room_gets_its_full_time_counted_from_when_the_questions_go_out() {
        // the layout took most of its limit; the rooms still have all of theirs. Layout 0.6 s + room 1.1 s is over the room limit of 1.5 s
        // if the count began with the layout, and every wait is 0.4 s or more short of its limit, so a slow runner does not tip it
        let began = Instant::now();
        let look = Look { limit: Duration::from_millis(1500), ..Look::new() };
        let slow: Opener = Arc::new(|player| {
            std::thread::sleep(Duration::from_millis(1100));
            let s = FakeSpeaker::with_player(player);
            s.edit(|s| s.transport = "PLAYING".into());
            Box::new(s)
        });
        let seen = look_at_the_house(
            || {
                std::thread::sleep(Duration::from_millis(600));
                ok_layout()
            },
            Duration::from_millis(1000),
            &slow,
            &look,
        )
        .expect("a look");
        assert!(seen.iter().all(|l| l.state == RoomState::Playing), "{seen:?} after {:?}", began.elapsed());
    }
}
