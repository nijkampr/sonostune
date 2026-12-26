//! What's playing, and the buttons: pause, resume, next, previous, seek.
//! A button the source doesn't have is refused here, in plain words, before
//! the speaker is asked.

use std::time::Duration;

use super::ports::{SaidNo, Speaker};
use super::regroup;
use crate::domain::now::{clean_text, clock};
use crate::domain::{NowPlaying, Play, Player, Source};
use crate::i18n::msg;
use crate::R;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Pause,
    Resume,
    Next,
    Previous,
    Seek(Duration),
}

/// What the speaker is playing. `ours` is how the addresses of our own file
/// server start, so a file we serve reads as a file.
pub fn now(sp: &dyn Speaker, ours: Option<&str>) -> R<NowPlaying> {
    read(sp, ours).map_err(cant_reach)
}

/// `now` with the speaker's own error, not yet turned into words. For work done on another thread than the one
/// that makes the texts: pass the error to `cant_reach` there.
pub(super) fn read(sp: &dyn Speaker, ours: Option<&str>) -> R<NowPlaying> {
    Ok(sp.now_playing()?.with_ours(ours).sanitized())
}

/// A read that failed, in words for a person (see `now`).
pub(super) fn cant_reach(e: Box<dyn std::error::Error + Send + Sync>) -> Box<dyn std::error::Error + Send + Sync> {
    if e.downcast_ref::<SaidNo>().is_some() {
        e
    } else {
        msg!("playback-cant-reach").into()
    }
}

/// Press a button, and say what happened.
pub fn act(sp: &dyn Speaker, ours: Option<&str>, action: Action) -> R<String> {
    act_with(sp, ours, &Vec::new, action)
}

/// Like `act`. `rooms` lists the rooms on the network; it is only asked when
/// the room follows another one, to name that room.
pub fn act_with(sp: &dyn Speaker, ours: Option<&str>, rooms: &dyn Fn() -> Vec<Player>, action: Action) -> R<String> {
    let playing = now(sp, ours)?;
    press(sp, &playing, rooms, action)
}

/// Opens the speaker of another room.
pub type Open<'a> = &'a dyn Fn(Player) -> Box<dyn Speaker>;
/// How the addresses of our own file server start, as this speaker sees them.
pub type Ours<'a> = &'a dyn Fn(&dyn Speaker) -> Option<String>;

/// How long a look at the rooms on the network is kept. A reader that comes back every two seconds would otherwise search the
/// whole network each time its own speaker can't tell where the leader is.
pub const ROOMS_KEPT: Duration = Duration::from_secs(30);

/// The rooms on the network, looked up at most once per `ROOMS_KEPT`. An empty answer is kept too: that is the back-off.
pub struct RoomsCache {
    kept: std::sync::Mutex<Option<(std::time::Instant, Vec<Player>)>>,
}

impl RoomsCache {
    pub fn new() -> RoomsCache {
        RoomsCache { kept: std::sync::Mutex::new(None) }
    }

    /// Drop what is kept, so the next look is a fresh one (a press failed: the addresses may be old).
    pub fn forget(&self) {
        if let Ok(mut kept) = self.kept.lock() {
            *kept = None;
        }
    }

    /// The kept rooms, or `find`'s answer when there are none or they are older than `ROOMS_KEPT` at `now`.
    pub fn get(&self, now: std::time::Instant, find: impl FnOnce() -> Vec<Player>) -> Vec<Player> {
        let Ok(mut kept) = self.kept.lock() else { return find() };
        match &*kept {
            Some((at, rooms)) if now.saturating_duration_since(*at) < ROOMS_KEPT => rooms.clone(),
            _ => {
                let rooms = find();
                *kept = Some((now, rooms.clone()));
                rooms
            }
        }
    }
}

impl Default for RoomsCache {
    fn default() -> Self {
        RoomsCache::new()
    }
}

/// The speaker of the room that `sp` plays together with, when what `sp` shows
/// says it follows one. The room is looked up in the layout `sp` reports, then
/// in `rooms`. None when it isn't following, or the room can't be found.
fn leader_of(sp: &dyn Speaker, n: &NowPlaying, rooms: &dyn Fn() -> Vec<Player>, open: Open) -> Option<Box<dyn Speaker>> {
    let Source::Following(id) = &n.source else { return None };
    let found = sp.layout_rooms().ok().and_then(|r| r.into_iter().find(|p| p.uuid == *id));
    found.or_else(|| rooms().into_iter().find(|p| p.uuid == *id)).map(open)
}

/// What is playing for a room, which for a room that plays together with
/// another is what that other room (the leader) plays. If the leader can't be
/// reached, what `sp` itself shows.
pub fn now_following(sp: &dyn Speaker, ours: Ours, rooms: &dyn Fn() -> Vec<Player>, open: Open) -> R<NowPlaying> {
    now_with_leader(sp, ours, rooms, open).map(|(n, _)| n)
}

/// Like `now_following`, and the name of the room whose music it shows when that is the leader.
pub fn now_with_leader(sp: &dyn Speaker, ours: Ours, rooms: &dyn Fn() -> Vec<Player>, open: Open) -> R<(NowPlaying, Option<String>)> {
    let (n, leader) = now_led(sp, ours, rooms, open)?;
    Ok((n, leader.map(|l| clean_text(&l.player().room))))
}

/// Like `now_following`, and the leader's speaker when what is shown is the leader's.
pub fn now_led(sp: &dyn Speaker, ours: Ours, rooms: &dyn Fn() -> Vec<Player>, open: Open) -> R<(NowPlaying, Option<Box<dyn Speaker>>)> {
    let mine = now(sp, ours(sp).as_deref())?;
    let Some(l) = leader_of(sp, &mine, rooms, open) else { return Ok((mine, None)) };
    Ok(match now(&*l, ours(&*l).as_deref()) {
        Ok(n) => (n, Some(l)),
        Err(_) => (mine, None),
    })
}

/// Like `act_with`, but a room that plays together with another gets the
/// button pressed on the leader (a member has no buttons of its own), and the
/// answer says so.
pub fn act_following(sp: &dyn Speaker, ours: Ours, rooms: &dyn Fn() -> Vec<Player>, open: Open, action: Action) -> R<String> {
    let mine = now(sp, ours(sp).as_deref())?;
    let Some(leader) = leader_of(sp, &mine, rooms, open) else { return press(sp, &mine, rooms, action) };
    let playing = now(&*leader, ours(&*leader).as_deref())?;
    let said = press(&*leader, &playing, rooms, action)?;
    Ok(msg!("playback-with-leader", said = said, room = clean_text(&sp.player().room)))
}

/// A button that says which way it goes (Play or Pause, from what the person was shown): read the state once, and press only when the
/// room is not in that state yet. `Ok(None)` means it already was, and nothing was sent. A room that plays together with another is
/// read and pressed on its leader, as `act_following` does; a leader that can't be read is an error and nothing is sent (never the
/// member's own state, which says only that it follows).
pub fn act_to_state(sp: &dyn Speaker, ours: Ours, rooms: &dyn Fn() -> Vec<Player>, open: Open, play: bool) -> R<Option<String>> {
    let action = if play { Action::Resume } else { Action::Pause };
    let mine = now(sp, ours(sp).as_deref())?;
    match leader_of(sp, &mine, rooms, open) {
        Some(leader) => {
            let theirs = now(&*leader, ours(&*leader).as_deref()).map_err(|_| -> Box<dyn std::error::Error + Send + Sync> { msg!("playback-leader-unreadable").into() })?;
            if (theirs.state == Play::Playing) == play {
                return Ok(None);
            }
            let said = press(&*leader, &theirs, rooms, action)?;
            Ok(Some(msg!("playback-with-leader", said = said, room = clean_text(&sp.player().room))))
        }
        // follows a room that can't be found: the usual refusal says so
        None if matches!(mine.source, Source::Following(_)) => press(sp, &mine, rooms, action).map(Some),
        None if (mine.state == Play::Playing) == play => Ok(None),
        None => press(sp, &mine, rooms, action).map(Some),
    }
}

/// Press a button for what `playing` shows on `sp`.
pub(super) fn press(sp: &dyn Speaker, playing: &NowPlaying, rooms: &dyn Fn() -> Vec<Player>, action: Action) -> R<String> {
    if let Some(why) = refusal(playing, action, rooms) {
        return Err(why.into());
    }
    let room = &clean_text(&sp.player().room);
    Ok(match action {
        Action::Pause => {
            sp.pause().map_err(next_step)?;
            msg!("playback-paused", room = room.as_str())
        }
        Action::Resume => {
            sp.resume().map_err(next_step)?;
            msg!("playback-resumed", room = room.as_str())
        }
        Action::Next => {
            sp.next().map_err(next_step)?;
            msg!("playback-next", room = room.as_str())
        }
        Action::Previous => {
            sp.previous().map_err(next_step)?;
            msg!("playback-previous", room = room.as_str())
        }
        Action::Seek(to) => {
            sp.seek(to).map_err(next_step)?;
            msg!("playback-seeked", time = clock(to), room = room.as_str())
        }
    })
}

/// A button that didn't work, in words for a person. A speaker that answered no
/// has already said what to do; any other failure means it wasn't reached.
/// Raw error text is never shown.
pub(super) fn next_step(e: Box<dyn std::error::Error + Send + Sync>) -> Box<dyn std::error::Error + Send + Sync> {
    if e.downcast_ref::<SaidNo>().is_some() {
        return e;
    }
    msg!("playback-cant-reach").into()
}

/// Why this can't be done with what's playing, if it can't.
pub(super) fn refusal(n: &NowPlaying, action: Action, rooms: &dyn Fn() -> Vec<Player>) -> Option<String> {
    let c = n.controls;
    let allowed = match action {
        Action::Pause | Action::Resume => c.pause,
        Action::Next => c.next,
        Action::Previous => c.previous,
        Action::Seek(_) => c.seek,
    };
    if !allowed {
        return Some(unavailable(&n.source, action, rooms));
    }
    if let (Action::Seek(to), Some(len)) = (action, n.duration) {
        if to > len {
            return Some(msg!("playback-past-end", length = clock(len)));
        }
    }
    None
}

fn unavailable(source: &Source, action: Action, rooms: &dyn Fn() -> Vec<Player>) -> String {
    // the keys of the playback-no-* messages
    let key = match source {
        Source::Tv => "tv",
        Source::LineIn => "line-in",
        Source::Radio => "radio",
        Source::File => "file",
        Source::Stream => "stream",
        Source::Queue => "queue",
        Source::Spotify => "spotify",
        Source::Following(id) => {
            return match rooms().into_iter().find(|p| p.uuid == *id) {
                Some(p) => {
                    let room = clean_text(&p.room);
                    msg!("playback-following", room = room, flag = regroup::option_plain("--room", &p.room_arg()))
                },
                None => msg!("playback-following-other", flag = "--room"),
            };
        }
        Source::Nothing => return msg!("playback-nothing"),
    };
    let instead = match source {
        Source::Tv => msg!("playback-use-tv"),
        Source::LineIn => msg!("playback-use-line-in"),
        _ => msg!("playback-use-app"),
    };
    match action {
        Action::Pause | Action::Resume => msg!("playback-no-pause", source = key, instead = instead),
        Action::Next => msg!("playback-no-next", source = key),
        Action::Previous => msg!("playback-no-previous", source = key),
        Action::Seek(_) => msg!("playback-no-seek", source = key),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::FakeSpeaker;
    use crate::domain::Play;

    fn playing(source: Source) -> NowPlaying {
        NowPlaying { title: "Song".into(), duration: Some(Duration::from_secs(296)), state: Play::Playing, ..Default::default() }.with_source(source)
    }

    fn on(source: Source) -> FakeSpeaker {
        let sp = FakeSpeaker::new();
        sp.set_now(playing(source));
        sp
    }

    #[test]
    fn the_rooms_are_looked_up_once_in_a_while() {
        let cache = RoomsCache::new();
        let calls = std::cell::Cell::new(0);
        let find = || {
            calls.set(calls.get() + 1);
            Vec::new()
        };
        let t0 = std::time::Instant::now();
        cache.get(t0, find);
        cache.get(t0 + Duration::from_secs(2), find);
        cache.get(t0 + ROOMS_KEPT - Duration::from_millis(1), find);
        assert_eq!(calls.get(), 1, "an empty answer is kept too: that is the back-off");
        cache.get(t0 + ROOMS_KEPT, find);
        assert_eq!(calls.get(), 2, "looked up again once it is old");
        cache.get(t0 + ROOMS_KEPT + Duration::from_secs(1), find);
        assert_eq!(calls.get(), 2);
        cache.forget();
        cache.get(t0 + ROOMS_KEPT + Duration::from_secs(2), find);
        assert_eq!(calls.get(), 3, "forgotten: looked up again at once");
    }

    #[test]
    fn what_is_playing_comes_from_the_speaker() {
        let sp = on(Source::Spotify);
        let n = now(&sp, None).unwrap();
        assert_eq!((n.source, n.title.as_str()), (Source::Spotify, "Song"));
        assert!(n.controls.next);
    }

    #[test]
    fn a_file_we_serve_reads_as_a_file() {
        let sp = FakeSpeaker::new();
        sp.set_now(NowPlaying { uri: "http://192.0.2.9:5000/a.flac".into(), ..Default::default() }.with_source(Source::Stream));
        assert_eq!(now(&sp, None).unwrap().source, Source::Stream);
        assert_eq!(now(&sp, Some("http://192.0.2.9:5000/")).unwrap().source, Source::File);
    }

    #[test]
    fn a_failed_read_is_an_error_and_presses_nothing() {
        let sp = on(Source::Queue);
        sp.fail_reads(true);
        let wifi = "Couldn't reach the speaker. Check that it is on and on the same Wi-Fi, then try again.";
        assert_eq!(now(&sp, None).unwrap_err().to_string(), wifi);
        assert_eq!(act(&sp, None, Action::Next).unwrap_err().to_string(), wifi);
        assert!(sp.actions().is_empty());
    }

    #[test]
    fn a_speaker_that_answers_a_read_with_an_error_keeps_its_own_sentence() {
        let sp = FakeSpeaker::new();
        sp.fail_read_answer(true);
        let said = "The speaker couldn't say what it's playing right now. Check the Sonos app, then try again.";
        assert_eq!(now(&sp, None).unwrap_err().to_string(), said);
        assert_eq!(act(&sp, None, Action::Pause).unwrap_err().to_string(), said);
        assert!(sp.actions().is_empty());
    }

    #[test]
    fn each_button_reaches_the_speaker_when_the_source_has_it() {
        let sp = on(Source::Queue);
        assert_eq!(act(&sp, None, Action::Pause).unwrap(), "paused Fake Room");
        assert_eq!(now(&sp, None).unwrap().state, Play::Paused);
        assert_eq!(act(&sp, None, Action::Resume).unwrap(), "playing on Fake Room");
        assert_eq!(act(&sp, None, Action::Next).unwrap(), "next track on Fake Room");
        assert_eq!(act(&sp, None, Action::Previous).unwrap(), "previous track on Fake Room");
        assert_eq!(act(&sp, None, Action::Seek(Duration::from_secs(83))).unwrap(), "jumped to 1:23 on Fake Room");
        assert_eq!(sp.actions(), ["pause", "play", "next", "previous", "seek 83"]);
        assert_eq!(now(&sp, None).unwrap().position, Some(Duration::from_secs(83)));
    }

    #[test]
    fn the_tv_has_no_buttons_and_the_speaker_is_not_asked() {
        let sp = on(Source::Tv);
        let seek = Action::Seek(Duration::from_secs(5));
        for a in [Action::Pause, Action::Resume, Action::Next, Action::Previous, seek] {
            let e = act(&sp, None, a).unwrap_err().to_string();
            assert!(e.starts_with("The TV input"), "{e}");
        }
        assert_eq!(act(&sp, None, Action::Next).unwrap_err().to_string(), "The TV input has no next track.");
        assert!(sp.actions().is_empty(), "nothing was sent to the speaker");
    }

    #[test]
    fn radio_can_pause_but_not_skip_or_seek() {
        let sp = on(Source::Radio);
        assert!(act(&sp, None, Action::Pause).is_ok());
        assert_eq!(act(&sp, None, Action::Seek(Duration::from_secs(5))).unwrap_err().to_string(), "Radio can't jump to a time.");
        assert_eq!(act(&sp, None, Action::Next).unwrap_err().to_string(), "Radio has no next track.");
        assert_eq!(act(&sp, None, Action::Previous).unwrap_err().to_string(), "Radio has no previous track.");
        assert_eq!(sp.actions(), ["pause"]);
    }

    #[test]
    fn a_file_or_stream_can_seek_but_not_skip() {
        let sp = on(Source::File);
        assert!(act(&sp, None, Action::Seek(Duration::from_secs(5))).is_ok());
        assert!(act(&sp, None, Action::Previous).is_err());
        assert_eq!(sp.actions(), ["seek 5"]);
    }

    #[test]
    fn an_unknown_web_address_can_pause_but_not_seek_or_skip() {
        let sp = on(Source::Stream);
        assert!(act(&sp, None, Action::Pause).is_ok());
        assert_eq!(act(&sp, None, Action::Seek(Duration::from_secs(5))).unwrap_err().to_string(), "An internet stream can't jump to a time.");
        assert!(act(&sp, None, Action::Next).is_err());
        assert_eq!(sp.actions(), ["pause"]);
    }

    #[test]
    fn a_room_following_another_points_you_to_that_room() {
        let sp = on(Source::Following("RINCON_OTHER".into()));
        let e = act(&sp, None, Action::Pause).unwrap_err().to_string();
        assert!(e.contains("another room") && e.contains("--room"), "{e}");
        assert!(sp.actions().is_empty());
    }

    #[test]
    fn the_followed_room_is_named_when_it_is_known() {
        let sp = on(Source::Following("RINCON_OTHER".into()));
        let other = Player { address: "192.0.2.7".into(), uuid: "RINCON_OTHER".into(), room: "Kitchen".into() };
        let e = act_with(&sp, None, &|| vec![other.clone()], Action::Next).unwrap_err().to_string();
        assert_eq!(e, "This room is playing what Kitchen plays. Use --room Kitchen to control that room instead.");
        let e = act_with(&sp, None, &|| vec![], Action::Next).unwrap_err().to_string();
        assert!(e.contains("another room") && e.contains("--room"), "unknown room keeps the general wording: {e}");
        let stranger = Player { uuid: "RINCON_ELSE".into(), ..other };
        assert!(act_with(&sp, None, &|| vec![stranger.clone()], Action::Next).unwrap_err().to_string().contains("another room"));
        assert!(sp.actions().is_empty());
    }

    /// A member (Fake Room) that follows Kitchen, which plays Spotify.
    fn member_and_leader() -> (FakeSpeaker, std::sync::Arc<FakeSpeaker>) {
        let member = on(Source::Following("RINCON_KITCHEN".into()));
        let kitchen = Player { address: "192.0.2.7".into(), uuid: "RINCON_KITCHEN".into(), room: "Kitchen".into() };
        let leader = std::sync::Arc::new(FakeSpeaker::with_player(kitchen.clone()));
        leader.set_now(playing(Source::Spotify));
        member.set_layout_rooms(vec![kitchen]);
        (member, leader)
    }

    fn no_ours(_: &dyn Speaker) -> Option<String> {
        None
    }

    #[test]
    fn every_button_for_a_member_is_pressed_on_the_leader() {
        let (member, leader) = member_and_leader();
        let open = |_: Player| -> Box<dyn Speaker> { Box::new(leader.clone()) };
        let nobody = || -> Vec<Player> { panic!("the member's own layout names the leader") };
        for (a, said, did) in [
            (Action::Pause, "paused Kitchen. Fake Room plays together with it.", "pause"),
            (Action::Resume, "playing on Kitchen. Fake Room plays together with it.", "play"),
            (Action::Next, "next track on Kitchen. Fake Room plays together with it.", "next"),
            (Action::Previous, "previous track on Kitchen. Fake Room plays together with it.", "previous"),
            (Action::Seek(Duration::from_secs(5)), "jumped to 0:05 on Kitchen. Fake Room plays together with it.", "seek 5"),
        ] {
            assert_eq!(act_following(&member, &no_ours, &nobody, &open, a).unwrap(), said);
            assert_eq!(leader.actions().last().map(String::as_str), Some(did));
        }
        assert!(member.actions().is_empty(), "the member itself is never pressed");
    }

    #[test]
    fn what_a_member_shows_is_what_the_leader_plays() {
        let (member, leader) = member_and_leader();
        let open = |_: Player| -> Box<dyn Speaker> { Box::new(leader.clone()) };
        let n = now_following(&member, &no_ours, &Vec::new, &open).unwrap();
        assert_eq!((n.source, n.title.as_str()), (Source::Spotify, "Song"));
        assert!(n.controls.next, "so the window shows the buttons");
    }

    #[test]
    fn now_names_the_leader_for_a_member_and_nobody_for_other_rooms() {
        let (member, leader) = member_and_leader();
        let open = |_: Player| -> Box<dyn Speaker> { Box::new(leader.clone()) };
        let (n, who) = now_with_leader(&member, &no_ours, &Vec::new, &open).unwrap();
        assert_eq!((n.source, who.as_deref()), (Source::Spotify, Some("Kitchen")));
        let alone = on(Source::Spotify);
        assert_eq!(now_with_leader(&alone, &no_ours, &Vec::new, &open).unwrap().1, None);
        // a leader that can't be read: what the member shows, and no claim about the leader
        member.set_layout_rooms(vec![]);
        assert_eq!(now_with_leader(&member, &no_ours, &Vec::new, &open).unwrap().1, None);
    }

    #[test]
    fn the_rooms_on_the_network_are_the_fallback_for_finding_the_leader() {
        let (member, leader) = member_and_leader();
        let kitchen = leader.player().clone();
        member.set_layout_rooms(vec![]);
        let open = |_: Player| -> Box<dyn Speaker> { Box::new(leader.clone()) };
        assert!(act_following(&member, &no_ours, &|| vec![kitchen.clone()], &open, Action::Pause).is_ok());
        assert_eq!(leader.actions(), ["pause"]);
    }

    #[test]
    fn a_leader_that_cant_be_found_keeps_the_old_refusal_and_a_leader_that_refuses_says_so() {
        let (member, leader) = member_and_leader();
        let open = |_: Player| -> Box<dyn Speaker> { Box::new(leader.clone()) };
        member.set_layout_rooms(vec![]);
        let e = act_following(&member, &no_ours, &Vec::new, &open, Action::Pause).unwrap_err().to_string();
        assert!(e.contains("another room") && e.contains("--room"), "{e}");
        assert_eq!(now_following(&member, &no_ours, &Vec::new, &open).unwrap().source, Source::Following("RINCON_KITCHEN".into()));
        // the leader plays the TV: it has no buttons, and that is said about the leader's source
        let (member, leader) = member_and_leader();
        leader.set_now(playing(Source::Tv));
        let open = |_: Player| -> Box<dyn Speaker> { Box::new(leader.clone()) };
        let e = act_following(&member, &no_ours, &Vec::new, &open, Action::Next).unwrap_err().to_string();
        assert_eq!(e, "The TV input has no next track.");
        assert!(leader.actions().is_empty() && member.actions().is_empty());
    }

    #[test]
    fn a_room_that_is_not_following_is_pressed_itself_and_never_opens_another() {
        let sp = on(Source::Spotify);
        let open = |_: Player| -> Box<dyn Speaker> { panic!("nothing to open") };
        assert_eq!(act_following(&sp, &no_ours, &Vec::new, &open, Action::Pause).unwrap(), "paused Fake Room");
        assert_eq!(now_following(&sp, &no_ours, &Vec::new, &open).unwrap().source, Source::Spotify);
        assert_eq!(sp.actions(), ["pause"]);
    }

    #[test]
    fn control_characters_from_the_speaker_never_reach_the_caller() {
        let sp = FakeSpeaker::new();
        sp.set_now(NowPlaying { title: "\x1b[2JSong".into(), artist: "Band\x07".into(), ..playing(Source::Radio) });
        let n = now(&sp, None).unwrap();
        assert_eq!((n.title.as_str(), n.artist.as_str()), ("[2JSong", "Band"));
    }

    #[test]
    fn nothing_playing_says_so() {
        let sp = on(Source::Nothing);
        let e = act(&sp, None, Action::Resume).unwrap_err().to_string();
        assert!(e.starts_with("Nothing is playing"), "{e}");
        assert!(sp.actions().is_empty());
    }

    #[test]
    fn seeking_past_the_end_is_refused_but_the_last_second_is_fine() {
        let sp = on(Source::Queue);
        let e = act(&sp, None, Action::Seek(Duration::from_secs(297))).unwrap_err().to_string();
        assert!(e.contains("4:56"), "{e}");
        assert!(sp.actions().is_empty());
        assert!(act(&sp, None, Action::Seek(Duration::from_secs(296))).is_ok());
        assert!(act(&sp, None, Action::Seek(Duration::ZERO)).is_ok());
    }

    #[test]
    fn seeking_without_a_known_length_is_left_to_the_speaker() {
        let sp = FakeSpeaker::new();
        sp.set_now(NowPlaying { duration: None, ..playing(Source::Queue) });
        assert!(act(&sp, None, Action::Seek(Duration::from_secs(9999))).is_ok());
    }

    #[test]
    fn the_tv_and_line_in_say_whose_controls_to_use() {
        let e = act(&on(Source::Tv), None, Action::Pause).unwrap_err().to_string();
        assert_eq!(e, "The TV input can't be paused or resumed from here. Use the TV remote or the Sonos app.");
        let e = act(&on(Source::LineIn), None, Action::Resume).unwrap_err().to_string();
        assert!(e.contains("line-in") && e.ends_with("or the Sonos app."), "{e}");
    }

    #[test]
    fn a_speaker_that_cannot_be_reached_says_to_check_the_wifi() {
        for a in [Action::Pause, Action::Next, Action::Seek(Duration::from_secs(5))] {
            let sp = on(Source::Queue);
            sp.cut_buttons(true);
            let e = act(&sp, None, a).unwrap_err().to_string();
            assert_eq!(e, "Couldn't reach the speaker. Check that it is on and on the same Wi-Fi, then try again.");
            assert!(!e.contains("timed out") && !e.contains("192.0.2"), "no raw text: {e}");
        }
    }

    #[test]
    fn a_rejected_button_says_what_to_do_next_while_reads_still_work() {
        for a in [Action::Pause, Action::Resume, Action::Next, Action::Previous, Action::Seek(Duration::from_secs(5))] {
            let sp = on(Source::Queue);
            sp.fail_buttons(true);
            assert!(now(&sp, None).is_ok(), "reading still works");
            let e = act(&sp, None, a).unwrap_err().to_string();
            assert_eq!(e, "The speaker said no to that button right now. Check the Sonos app, then try again.", "{a:?}");
            assert!(!e.contains("Wi-Fi") && !e.contains("HTTP"), "{a:?}: a no is not a network problem: {e}");
            assert!(sp.actions().is_empty(), "{a:?}: nothing was pressed");
            assert_eq!(now(&sp, None).unwrap().state, Play::Playing, "{a:?}: the state did not change");
        }
        let sp = on(Source::Queue);
        sp.fail_buttons(true);
        sp.fail_buttons(false);
        assert!(act(&sp, None, Action::Pause).is_ok(), "buttons work again");
    }

    #[test]
    fn the_room_hint_is_something_that_can_be_typed() {
        let on_other = |room: &str| {
            let sp = on(Source::Following("RINCON_OTHER".into()));
            let other = Player { address: "192.0.2.7".into(), uuid: "RINCON_OTHER".into(), room: room.into() };
            act_with(&sp, None, &|| vec![other.clone()], Action::Next).unwrap_err().to_string()
        };
        assert!(on_other("Kitchen").ends_with("Use --room Kitchen to control that room instead."));
        let e = on_other("The \"Big\" Room");
        assert!(e.ends_with("Use --room 192.0.2.7 to control that room instead."), "{e}");
        let e = on_other("Kit\x1b[2Jchen");
        assert!(e.ends_with("Use --room 192.0.2.7 to control that room instead."), "{e:?}");
    }

    #[test]
    fn the_line_in_is_explained() {
        let e = act(&on(Source::LineIn), None, Action::Pause).unwrap_err().to_string();
        assert!(e.contains("line-in (a cable plugged into the speaker)"), "{e}");
    }

    #[test]
    fn room_names_from_the_speaker_are_cleaned_before_they_are_shown() {
        let sp = on(Source::Following("RINCON_OTHER".into()));
        let other = Player { address: "192.0.2.7".into(), uuid: "RINCON_OTHER".into(), room: "Kit\x1b[2Jchen\u{202E}".into() };
        let e = act_with(&sp, None, &|| vec![other.clone()], Action::Next).unwrap_err().to_string();
        assert!(e.contains("what Kit[2Jchen plays") && !e.chars().any(|c| c.is_control() || c == '\u{202E}'), "{e:?}");
    }
}
