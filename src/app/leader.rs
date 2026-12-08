//! Playing in a group: a room that plays together with others takes music
//! from the room that leads the group. Asking a member to play something of
//! its own takes it out of the group, so a direct play goes to the leader
//! instead and the whole group plays it.

use super::grouping::names;
use super::ports::{Network, Speaker};
use crate::domain::now::clean_text;
use crate::domain::Player;
use crate::i18n::msg;
use crate::R;

/// Who to ask to play, and who plays with it.
#[derive(Debug, PartialEq, Eq)]
pub struct Lead {
    /// The room that leads the group: the room we picked itself when it leads or plays alone.
    pub player: Player,
    /// The rooms that play it, the leader first. Empty for a room on its own.
    rooms: Vec<String>,
    /// The room we picked is a member of the group, not its leader.
    follows: bool,
    picked: String,
}

impl Lead {
    /// "Playing song.flac in Living Room and Kitchen." (without `what`: "Playing in Living Room and Kitchen.").
    /// None for a room on its own, where nothing needs saying.
    pub fn playing(&self, what: &str) -> Option<String> {
        if self.rooms.is_empty() {
            return None;
        }
        let what = clean_text(what);
        Some(if what.is_empty() { msg!("leader-playing", rooms = names(&self.rooms)) } else { msg!("leader-playing-what", what = what, rooms = names(&self.rooms)) })
    }

    /// "Speaking in Living Room and Kitchen." None for a room on its own.
    pub fn speaking(&self) -> Option<String> {
        (!self.rooms.is_empty()).then(|| msg!("leader-speaking", rooms = names(&self.rooms)))
    }

    /// For a queue, when the room we picked is a member: it has no queue of its own, so say whose is used.
    /// "Using Kitchen's queue, because Living Room plays together with Kitchen." None for a leader or a room on its own.
    pub fn queue(&self) -> Option<String> {
        self.follows.then(|| msg!("leader-queue", lead = self.rooms[0].as_str(), room = self.picked.as_str()))
    }
}

/// The room to send a direct play to (a file, a list one track at a time, a
/// favourite, a queue), asked fresh. When the room of `sp` is a member of a
/// group that is the room leading the group, found first in the layout `sp`
/// itself reports, and only when that fails by searching the network (`net`).
/// A room we can't check is refused: guessing could take it out of its group.
pub fn lead(net: &dyn Network, sp: &dyn Speaker) -> R<Lead> {
    let me = sp.player();
    let mine = clean_text(&me.room);
    let cant = |e: &dyn std::fmt::Display| msg!("leader-cant-check", room = mine.as_str(), why = e.to_string());
    let leader = sp.coordinator_of(&me.uuid).map_err(|e| cant(&*e))?;
    if leader == me.uuid {
        // a room that can't say who is with it still plays; it just says less
        let mates = sp.grouped_with().unwrap_or_default();
        let rooms = if mates.is_empty() { Vec::new() } else { room_list(std::iter::once(me.room.clone()).chain(mates)) };
        return Ok(Lead { player: me.clone(), rooms, follows: false, picked: mine });
    }
    let lost = || msg!("leader-lost", room = mine.as_str());
    let from_layout = sp.layout_rooms().ok().and_then(|r| r.into_iter().find(|p| p.uuid == leader));
    let player = match from_layout {
        Some(p) => p,
        None => net.find().map_err(|_| lost())?.into_iter().find(|p| p.uuid == leader).ok_or_else(lost)?,
    };
    let mates = sp.grouped_with().map_err(|e| cant(&*e))?;
    // the leader first, then this room, then the rest
    let rooms = room_list(std::iter::once(player.room.clone()).chain(std::iter::once(me.room.clone())).chain(mates));
    Ok(Lead { player, rooms, follows: true, picked: mine })
}

fn room_list(rooms: impl Iterator<Item = String>) -> Vec<String> {
    let mut list: Vec<String> = Vec::new();
    for r in rooms {
        let r = clean_text(&r);
        if !r.is_empty() && !list.contains(&r) {
            list.push(r);
        }
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeHost, FakeNet, FakeSpeaker, FakeTags};
    use crate::app::favourites::{self, Started};
    use crate::app::play::play_file;
    use crate::app::playlist::{ListPlayer, Step};
    use crate::app::queue::{self, Mode};
    use crate::domain::library::{Entry, Kind};
    use crate::domain::Media;
    use std::path::PathBuf;
    use std::time::Instant;

    fn player(room: &str, uuid: &str, ip: &str) -> Player {
        Player { address: ip.into(), uuid: uuid.into(), room: room.into() }
    }

    /// Kitchen follows Living Room (which leads), and Den follows too. Returns (net, kitchen, living room).
    fn group() -> (FakeNet, FakeSpeaker, FakeSpeaker) {
        let (living, kitchen, den) = (player("Living Room", "RINCON_LIVING", "192.0.2.10"), player("Kitchen", "RINCON_KITCHEN", "192.0.2.11"), player("Den", "RINCON_DEN", "192.0.2.12"));
        let net = FakeNet::new(vec![kitchen.clone(), den, living.clone()]);
        let (k, l) = (FakeSpeaker::with_player(kitchen), FakeSpeaker::with_player(living));
        for sp in [&k, &l] {
            for (member, leader) in [("RINCON_KITCHEN", "RINCON_LIVING"), ("RINCON_DEN", "RINCON_LIVING")] {
                sp.set_coordinator(member, leader);
            }
        }
        k.edit(|s| s.grouped_with = vec!["Living Room".into(), "Den".into()]);
        l.edit(|s| s.grouped_with = vec!["Kitchen".into(), "Den".into()]);
        (net, k, l)
    }

    /// A speaker that plays what we send it: nothing had been sent to `sp`.
    fn untouched(sp: &FakeSpeaker) {
        assert_eq!(sp.media().unwrap().uri, sp.player().tv_uri(), "{} was left alone", sp.player().room);
        assert!(sp.queue_log().is_empty());
        assert!(sp.changes().is_empty());
    }

    fn song(name: &str) -> PathBuf {
        let f = std::env::temp_dir().join(format!("sonostune-lead-{}-{name}", std::process::id()));
        std::fs::write(&f, b"fLaC").unwrap();
        f
    }

    #[test]
    fn a_member_is_sent_to_the_leader_and_the_line_names_everyone() {
        let (net, k, l) = group();
        let lead = lead(&net, &k).unwrap();
        assert_eq!(lead.player, *l.player());
        assert_eq!(lead.playing("song.flac").as_deref(), Some("Playing song.flac in Living Room, Kitchen and Den."));
        assert_eq!(lead.playing("").as_deref(), Some("Playing in Living Room, Kitchen and Den."));
        assert_eq!(lead.queue().as_deref(), Some("Using Living Room's queue, because Kitchen plays together with Living Room."));
    }

    #[test]
    fn the_leader_itself_keeps_its_own_player_and_says_who_is_with_it() {
        let (net, _, l) = group();
        let lead = lead(&net, &l).unwrap();
        assert_eq!(lead.player, *l.player());
        assert_eq!(lead.playing("Jazz").as_deref(), Some("Playing Jazz in Living Room, Kitchen and Den."));
        assert_eq!(lead.queue(), None, "the leader's own queue: no one's queue to explain");
    }

    #[test]
    fn two_rooms_read_as_a_and_b() {
        let (net, k, _) = group();
        k.edit(|s| s.grouped_with = vec!["Living Room".into()]);
        assert_eq!(lead(&net, &k).unwrap().playing("a.flac").as_deref(), Some("Playing a.flac in Living Room and Kitchen."));
    }

    /// A network that must not be searched.
    struct NoSearch;
    impl Network for NoSearch {
        fn find(&self) -> R<Vec<Player>> {
            panic!("the layout of the room itself was enough")
        }
        fn resolve(&self, _: &str) -> R<Player> {
            panic!("not used")
        }
    }

    #[test]
    fn the_leader_comes_from_the_rooms_own_layout_without_searching_the_network() {
        let (net, k, l) = group();
        k.set_layout_rooms(net.find().unwrap());
        assert_eq!(lead(&NoSearch, &k).unwrap().player, *l.player());
    }

    #[test]
    fn the_network_is_searched_when_the_layout_fails_or_does_not_list_the_leader() {
        let (net, k, l) = group();
        // can't say (the default): searched
        assert_eq!(lead(&net, &k).unwrap().player, *l.player());
        // says, but without the leader: searched
        k.set_layout_rooms(vec![k.player().clone()]);
        assert_eq!(lead(&net, &k).unwrap().player, *l.player());
        // neither knows the leader: refused
        let e = lead(&FakeNet::new(vec![]), &k).map(|_| ()).unwrap_err().to_string();
        assert!(e.contains("Couldn't find the room that leads the group"), "{e}");
    }

    #[test]
    fn a_room_on_its_own_says_nothing_and_stays_itself() {
        let sp = FakeSpeaker::new();
        let lead = lead(&FakeNet::new(vec![sp.player().clone()]), &sp).unwrap();
        assert_eq!(lead.player, *sp.player());
        assert_eq!((lead.playing("x"), lead.queue()), (None, None));
    }

    #[test]
    fn a_room_that_cant_be_checked_is_refused_with_what_to_do() {
        let (net, k, _) = group();
        k.fail_coordinator(true);
        let e = lead(&net, &k).map(|_| ()).unwrap_err().to_string();
        assert!(e.contains("Couldn't check whether Kitchen plays together with another room") && e.contains("try again"), "{e}");
        k.fail_coordinator(false);
        k.fail_group_check(true);
        assert!(lead(&net, &k).is_err(), "the check of the group failing is a refusal too");
    }

    #[test]
    fn a_leader_that_is_not_on_the_network_is_refused_not_guessed() {
        let (_, k, _) = group();
        let e = lead(&FakeNet::new(vec![k.player().clone()]), &k).map(|_| ()).unwrap_err().to_string();
        assert!(e.contains("Couldn't find the room that leads the group Kitchen is in") && e.contains("Wi-Fi"), "{e}");
    }

    #[test]
    fn a_file_goes_to_the_leader_and_the_member_is_left_in_its_group() {
        let (net, k, l) = group();
        let f = song("a.flac");
        let sp = if lead(&net, &k).unwrap().player == *l.player() { &l } else { &k };
        let served = play_file(sp, &FakeHost::default(), &f).unwrap();
        let _ = std::fs::remove_file(&f);
        assert_eq!(l.media().unwrap().uri, served.url());
        assert_eq!(l.transport().unwrap(), "PLAYING");
        untouched(&k);
    }

    #[test]
    fn a_list_is_started_on_the_leader_and_watched_there() {
        let (_, k, l) = group();
        let host = FakeHost::default();
        let tracks = vec![song("l1.flac"), song("l2.flac")];
        let (mut list, first) = ListPlayer::start(&l, &host, tracks.clone(), Instant::now()).unwrap();
        assert!(!first.is_over());
        let ours = l.media().unwrap().uri;
        assert!(ours.starts_with("http://192.0.2.9:"), "{ours}");
        // somebody picks something else on the leader: that is a takeover, seen on the leader
        l.set_media(&Media { uri: "x-sonos-spotify:abc".into(), meta: String::new() }).unwrap();
        l.edit(|s| s.transport = "PLAYING".into());
        let mut step = Step::Same;
        for n in 0..6 {
            step = list.poll(&l, &host, Instant::now() + std::time::Duration::from_secs(n)).unwrap();
            if step.is_over() {
                break;
            }
        }
        assert!(step.is_over(), "a takeover of the leader ends the list");
        for t in tracks {
            let _ = std::fs::remove_file(t);
        }
        untouched(&k);
    }

    #[test]
    fn stopping_a_list_stops_the_leader() {
        let (_, k, l) = group();
        let tracks = vec![song("s1.flac")];
        let (mut list, _) = ListPlayer::start(&l, &FakeHost::default(), tracks.clone(), Instant::now()).unwrap();
        assert!(list.quit(&l).unwrap().is_over());
        assert_eq!(l.transport().unwrap(), "STOPPED");
        for t in tracks {
            let _ = std::fs::remove_file(t);
        }
        untouched(&k);
    }

    fn radio() -> Entry {
        Entry { id: "FV:2/1".into(), title: "Station".into(), uri: "x-sonosapi-stream:s1?sid=254".into(), meta: "<DIDL-Lite/>".into(), kind: Kind::Radio, ..Default::default() }
    }

    fn album() -> Entry {
        Entry { id: "FV:2/9".into(), title: "Focus".into(), uri: "x-rincon-cpcontainer:1006206cspotify%3aplaylist%3a1?sid=9".into(), meta: "<DIDL-Lite/>".into(), kind: Kind::Playlist, ..Default::default() }
    }

    #[test]
    fn a_radio_favourite_is_pointed_at_the_leader() {
        let (_, k, l) = group();
        assert_eq!(favourites::start(&l, &radio(), false).unwrap(), Started::Playing);
        assert_eq!(l.media().unwrap().uri, radio().uri);
        untouched(&k);
    }

    #[test]
    fn a_favourite_with_many_songs_goes_in_the_leaders_queue_and_the_question_names_the_leader() {
        let (_, k, l) = group();
        l.fill_queue(4);
        let Started::Replaces(r) = favourites::start(&l, &album(), false).unwrap() else { panic!("should ask") };
        assert_eq!(r.question(), "This replaces the queue in Living Room (4 tracks). Go on? [y/N]");
        assert_eq!(favourites::start(&l, &album(), true).unwrap(), Started::Playing);
        assert_eq!(l.queue_log(), ["clear".to_string(), format!("add item {}", album().uri), "play queue".to_string()]);
        untouched(&k);
    }

    #[test]
    fn a_queue_goes_to_the_leader_and_asks_about_the_leaders_queue() {
        let (_, k, l) = group();
        l.fill_queue(7);
        let ask = queue::prepare(&l, Mode::Replace, false).unwrap().unwrap();
        assert_eq!(ask.question(), "This replaces the queue in Living Room (7 tracks). Go on? [y/N]");
        let tracks: Vec<PathBuf> = (0..2).map(|i| PathBuf::from(format!("/music/0{i}_Song.flac"))).collect();
        let mut q = queue::load(&l, &FakeHost::default(), &FakeTags, &tracks, Mode::Replace).unwrap();
        assert_eq!(l.queue_log(), ["clear", "add 2", "play queue"]);
        assert_eq!(l.media().unwrap().uri, l.player().queue_uri());
        // the queue is watched on the leader: a takeover there ends it
        l.set_media(&Media { uri: "x-sonos-spotify:abc".into(), meta: String::new() }).unwrap();
        assert!(q.poll(&l).is_ok());
        let mut step = queue::QStep::Same;
        for _ in 0..4 {
            step = q.poll(&l).unwrap();
        }
        assert!(step.is_over());
        untouched(&k);
    }

    #[test]
    fn a_queue_sent_to_a_member_is_still_refused_as_a_safety_net() {
        let (_, k, _) = group();
        let e = queue::prepare(&k, Mode::Replace, true).unwrap_err().to_string();
        assert!(e.contains("plays together with another room"), "{e}");
        assert!(k.queue_log().is_empty());
    }
}
