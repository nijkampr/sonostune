//! The favourite room, for the buttons that work without the window: the phone's home screen widget and its quick
//! settings tile (#40). The favourite room is the room last used: the one the window kept in the settings folder.
//! Every command is one use case that already exists, run on that room. Nothing here searches the network: a speaker
//! that moved is a message that says to open sonostune, not a search that needs the multicast lock.

use super::coded::{Code, Coded};
use super::fast_volume::{key_request, Want, STEP};
use super::playback::{self, Open};
use super::ports::{Network, Speaker, Store};
use super::volume::{self, Way};
use super::control;
use crate::domain::{NowPlaying, Player, Setting, State};
use crate::i18n::msg;
use crate::R;

/// What a button asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// What plays now.
    Now,
    /// The sound settings (the widget reads the night sound and speech switches from here).
    Status,
    /// Play. The button said Play, so the room was not playing when it was drawn. If it plays now, nothing is sent.
    Play,
    /// Pause. The button said Pause, so the room was playing when it was drawn. If it doesn't now, nothing is sent.
    Pause,
    /// One step louder (the same step as the window's plus button).
    Louder,
    Quieter,
    /// Night sound on. The button said On, so it was off when it was drawn. If it is on now, nothing is sent.
    NightOn,
    NightOff,
    /// Speech enhancement on, with the same rule.
    SpeechOn,
    SpeechOff,
}

impl Command {
    /// The word the phone's Java code sends. An unknown word is None.
    pub fn parse(word: &str) -> Option<Command> {
        Some(match word.trim() {
            "now" => Command::Now,
            "status" => Command::Status,
            "play" => Command::Play,
            "pause" => Command::Pause,
            "louder" => Command::Louder,
            "quieter" => Command::Quieter,
            "night_on" => Command::NightOn,
            "night_off" => Command::NightOff,
            "speech_on" => Command::SpeechOn,
            "speech_off" => Command::SpeechOff,
            _ => return None,
        })
    }
}

/// What came back, for the caller to say in its own words.
pub enum Answer {
    Now(NowPlaying),
    Status(State),
    /// A change was made: the sentence that says so.
    Done(String),
}

/// The room last used, asked fresh at its address so its name is the speaker's own today. With no room kept the message says
/// to open sonostune and pick one. A speaker that no longer answers there gets the network's own message.
/// It must be the same room: another speaker at that address (the router handed it out again) is refused, and nothing is sent to it.
pub fn kept(store: &dyn Store, net: &dyn Network) -> R<Player> {
    let Some(last) = store.remembered() else { return Err(Coded::boxed(Code::NoSpeaker, msg!("widget-no-speaker"))) };
    let found = net.resolve(last.address.trim())?;
    if found.uuid != last.uuid {
        return Err(Coded::boxed(Code::NoSpeaker, msg!("widget-room-changed", room = last.room.as_str())));
    }
    Ok(found)
}

/// Do what the button showed. `play` is true for the Play button, false for Pause. The room's own state is read first, and when
/// it is not what the button was drawn for (someone else pressed play or pause since) nothing is sent: the answer says so, and
/// the caller draws the real state. A room that plays together with another gets the button on the leader, as the command
/// line does, and the state is the leader's.
fn press_play(sp: &dyn Speaker, open: Open, play: bool) -> R<String> {
    Ok(match playback::act_to_state(sp, &|_| None, &Vec::new, open, play)? {
        Some(said) => said,
        None if play => msg!("widget-already-playing"),
        None => msg!("widget-not-playing"),
    })
}

/// One press of a volume button, held to the limit for the phone's volume keys (#37) when one is set: going up never passes
/// it and never lowers the volume, going down always works. A press at the limit changes nothing and says so. The whole group
/// moves when the room plays in one. The speaker does the adding, so it goes from where the volume is now.
fn press_volume(sp: &dyn Speaker, store: &dyn Store, delta: i64) -> R<String> {
    let level = match volume::levels(sp) {
        Some(l) => l.group,
        None => sp.read()?.volume,
    };
    let limit = store.load_key_limit();
    match key_request(level, delta, limit) {
        None => Ok(msg!("widget-at-limit", limit = limit.unwrap_or(100))),
        Some(Want::Level(to)) => volume::set(sp, store, to, Way::Group, false),
        Some(Want::Shift(by)) => volume::step(sp, store, by, Way::Group, false),
    }
}

/// Run one command on the room's speaker. A change is never undoable: a button press is not an edit.
/// `open` opens the speaker of another room, for a room that plays together with it.
pub fn run(sp: &dyn Speaker, store: &dyn Store, open: Open, command: Command) -> R<Answer> {
    Ok(match command {
        Command::Now => Answer::Now(playback::now_following(sp, &|_| None, &Vec::new, open)?),
        Command::Status => Answer::Status(sp.read()?),
        Command::Play => Answer::Done(press_play(sp, open, true)?),
        Command::Pause => Answer::Done(press_play(sp, open, false)?),
        Command::Louder => Answer::Done(press_volume(sp, store, STEP)?),
        Command::Quieter => Answer::Done(press_volume(sp, store, -STEP)?),
        Command::NightOn => Answer::Done(control::switch(sp, store, Setting::Night, true)?),
        Command::NightOff => Answer::Done(control::switch(sp, store, Setting::Night, false)?),
        Command::SpeechOn => Answer::Done(control::switch(sp, store, Setting::Speech, true)?),
        Command::SpeechOff => Answer::Done(control::switch(sp, store, Setting::Speech, false)?),
    })
}

/// The word was not one of ours: a bug in the phone's side, so the advice is to update.
pub fn unknown() -> Box<dyn std::error::Error + Send + Sync> {
    Coded::boxed(Code::Bug, msg!("widget-unknown-command"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::coded::code_of;
    use crate::app::fakes::{FakeNet, FakeSpeaker, MemStore};
    use crate::domain::{Play, Source, Speech};
    use std::sync::Arc;

    fn room() -> Player {
        Player { address: "192.0.2.49".into(), uuid: "RINCON_FAKE01400".into(), room: "Den".into() }
    }

    /// For a room that plays alone: opening another room is a bug.
    fn alone(_: Player) -> Box<dyn Speaker> {
        panic!("nothing to open")
    }

    fn playing(state: Play, source: Source) -> NowPlaying {
        NowPlaying { state, ..Default::default() }.with_source(source)
    }

    fn music(state: Play) -> FakeSpeaker {
        let sp = FakeSpeaker::new();
        sp.set_now(playing(state, Source::Spotify));
        sp
    }

    fn said(a: Answer) -> String {
        match a {
            Answer::Done(said) => said,
            _ => panic!("a press says what it did"),
        }
    }

    /// A room that follows Kitchen, and Kitchen, which leads.
    fn member_and_leader() -> (FakeSpeaker, Arc<FakeSpeaker>) {
        let member = FakeSpeaker::new();
        member.set_now(playing(Play::Playing, Source::Following("RINCON_KITCHEN".into())));
        let kitchen = Player { address: "192.0.2.7".into(), uuid: "RINCON_KITCHEN".into(), room: "Kitchen".into() };
        let leader = Arc::new(FakeSpeaker::with_player(kitchen.clone()));
        leader.set_now(playing(Play::Playing, Source::Spotify));
        member.set_layout_rooms(vec![kitchen]);
        (member, leader)
    }

    #[test]
    fn the_words_the_phone_sends_are_known_and_others_are_not() {
        for (w, c) in [("now", Command::Now), ("status", Command::Status), ("play", Command::Play), ("pause", Command::Pause), ("louder", Command::Louder), ("quieter", Command::Quieter), ("night_on", Command::NightOn), ("night_off", Command::NightOff), ("speech_on", Command::SpeechOn), ("speech_off", Command::SpeechOff)] {
            assert_eq!(Command::parse(w), Some(c));
        }
        // there is no blind toggle: a press says which way it goes
        for w in ["", "toggle", "Play", "volume 5", "night on", "night", "speech"] {
            assert_eq!(Command::parse(w), None, "{w:?}");
        }
        assert_eq!(code_of(&*unknown()), Code::Bug);
    }

    #[test]
    fn the_favourite_room_is_the_one_kept_last_and_is_asked_at_its_address() {
        let (store, net) = (MemStore::default(), FakeNet::new(vec![room()]));
        store.remember(&Player { room: "Old name".into(), ..room() });
        assert_eq!(kept(&store, &net).unwrap().room, "Den", "the speaker's own name today, not the kept one");
    }

    #[test]
    fn another_speaker_at_the_kept_address_is_refused_and_says_to_open_sonostune() {
        // the router handed the address to a different speaker
        let other = Player { uuid: "RINCON_SOMEONE_ELSE".into(), room: "Bedroom".into(), ..room() };
        let (store, net) = (MemStore::default(), FakeNet::new(vec![other]));
        store.remember(&room());
        let e = kept(&store, &net).unwrap_err();
        assert_eq!(code_of(&*e), Code::NoSpeaker);
        assert!(e.to_string().contains("Den") && e.to_string().contains("Open sonostune"), "{e}");
    }

    #[test]
    fn with_no_room_kept_it_says_to_open_sonostune_and_asks_nobody() {
        let (store, net) = (MemStore::default(), FakeNet::new(vec![room()]));
        let e = kept(&store, &net).unwrap_err();
        assert_eq!(code_of(&*e), Code::NoSpeaker);
        assert!(e.to_string().contains("Open sonostune"), "{e}");
    }

    #[test]
    fn a_kept_room_that_does_not_answer_is_an_error_and_nothing_else_is_tried() {
        let (store, net) = (MemStore::default(), FakeNet::new(vec![]));
        store.remember(&room());
        assert!(kept(&store, &net).is_err());
    }

    #[test]
    fn pause_and_play_do_what_the_button_showed() {
        let store = MemStore::default();
        let sp = music(Play::Playing);
        assert!(said(run(&sp, &store, &alone, Command::Pause).unwrap()).contains("paused"));
        assert_eq!(sp.actions(), ["pause"]);
        sp.set_now(playing(Play::Paused, Source::Spotify));
        assert!(said(run(&sp, &store, &alone, Command::Play).unwrap()).contains("playing on"));
        sp.set_now(playing(Play::Stopped, Source::Spotify));
        run(&sp, &store, &alone, Command::Play).unwrap();
        assert_eq!(sp.actions(), ["pause", "play", "play"]);
    }

    #[test]
    fn a_stale_button_sends_nothing_and_says_what_is_true() {
        let store = MemStore::default();
        // the widget said Pause, but someone already paused it
        let sp = music(Play::Paused);
        let said1 = said(run(&sp, &store, &alone, Command::Pause).unwrap());
        assert!(said1.contains("not playing"), "{said1}");
        // and the widget said Play, but it plays already
        let sp = music(Play::Playing);
        let said2 = said(run(&sp, &store, &alone, Command::Play).unwrap());
        assert!(said2.contains("already playing"), "{said2}");
        // stopped is not playing either
        let sp = music(Play::Stopped);
        run(&sp, &store, &alone, Command::Pause).unwrap();
        assert!(sp.actions().is_empty(), "nothing was sent in any of the three");
    }

    #[test]
    fn play_and_pause_on_the_tv_are_refused_before_the_speaker_is_asked_and_a_failed_read_presses_nothing() {
        let store = MemStore::default();
        let sp = FakeSpeaker::new();
        sp.set_now(playing(Play::Paused, Source::Tv));
        let e = run(&sp, &store, &alone, Command::Play).err().expect("refused").to_string();
        assert!(e.starts_with("The TV input"), "{e}");
        assert!(sp.actions().is_empty());
        let sp = music(Play::Playing);
        sp.fail_reads(true);
        assert!(run(&sp, &store, &alone, Command::Pause).is_err());
        assert!(sp.actions().is_empty());
    }

    #[test]
    fn a_room_that_follows_another_shows_its_leader_and_gets_the_button_on_the_leader() {
        let store = MemStore::default();
        let (member, leader) = member_and_leader();
        let open = |_: Player| -> Box<dyn Speaker> { Box::new(leader.clone()) };
        match run(&member, &store, &open, Command::Now).unwrap() {
            Answer::Now(n) => assert_eq!((n.source, n.state), (Source::Spotify, Play::Playing), "what the leader plays"),
            _ => panic!("now answers with what plays"),
        }
        let said = said(run(&member, &store, &open, Command::Pause).unwrap());
        assert!(said.contains("Kitchen"), "the answer names the leader: {said}");
        assert_eq!(leader.actions(), ["pause"]);
        assert!(member.actions().is_empty(), "a member has no buttons of its own");
        // the leader is paused now: a stale Pause sends nothing, from the member's widget as well
        leader.set_now(playing(Play::Paused, Source::Spotify));
        run(&member, &store, &open, Command::Pause).unwrap();
        assert_eq!(leader.actions(), ["pause"]);
    }

    #[test]
    fn a_stale_switch_button_sends_nothing_and_says_what_is_true() {
        // the widget drew "night sound: off" and "speech: on", but both were changed since
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| {
            s.night = true;
            s.speech = Speech::Medium;
        });
        assert!(said(run(&sp, &store, &alone, Command::NightOn).unwrap()).contains("already on"));
        assert!(said(run(&sp, &store, &alone, Command::SpeechOn).unwrap()).contains("already on"));
        sp.edit(|s| {
            s.night = false;
            s.speech = Speech::Off;
        });
        assert!(said(run(&sp, &store, &alone, Command::NightOff).unwrap()).contains("already off"));
        assert!(said(run(&sp, &store, &alone, Command::SpeechOff).unwrap()).contains("already off"));
        assert!(sp.writes().is_empty(), "nothing was written");
    }

    #[test]
    fn a_follower_whose_leader_cannot_be_read_sends_nothing() {
        let store = MemStore::default();
        for (leader_state, word) in [(Play::Playing, Command::Pause), (Play::Playing, Command::Play), (Play::Paused, Command::Play), (Play::Paused, Command::Pause)] {
            let (member, leader) = member_and_leader();
            leader.set_now(playing(leader_state, Source::Spotify));
            leader.fail_reads(true);
            let open = |_: Player| -> Box<dyn Speaker> { Box::new(leader.clone()) };
            let e = run(&member, &store, &open, word).err().expect("a follower whose leader can't be read is an error").to_string();
            assert!(e.contains("room that leads the group"), "the answer says the lead couldn't be read, not what the member shows: {e}");
            assert!(leader.actions().is_empty() && member.actions().is_empty(), "{word:?} with the leader {leader_state:?}: nothing may be sent");
        }
    }

    #[test]
    fn each_other_command_runs_its_use_case_and_a_press_leaves_no_undo_step() {
        let (sp, store) = (music(Play::Playing), MemStore::default());
        assert!(matches!(run(&sp, &store, &alone, Command::Now).unwrap(), Answer::Now(n) if n.state == Play::Playing));
        assert!(matches!(run(&sp, &store, &alone, Command::Status).unwrap(), Answer::Status(s) if s.volume == 12));
        run(&sp, &store, &alone, Command::Louder).unwrap();
        run(&sp, &store, &alone, Command::Louder).unwrap();
        run(&sp, &store, &alone, Command::Quieter).unwrap();
        assert_eq!(sp.state().volume, 12 + STEP);
        run(&sp, &store, &alone, Command::NightOn).unwrap();
        run(&sp, &store, &alone, Command::SpeechOn).unwrap();
        assert!(sp.state().night);
        assert_eq!(sp.state().speech, Speech::High);
        run(&sp, &store, &alone, Command::NightOff).unwrap();
        run(&sp, &store, &alone, Command::SpeechOff).unwrap();
        assert!(!sp.state().night);
        assert_eq!(sp.state().speech, Speech::Off);
        assert_eq!(code_of(&*control::undo(&sp, &store).unwrap_err()), Code::NothingToUndo);
    }

    #[test]
    fn a_volume_press_is_one_step_like_the_window_and_never_goes_past_the_key_limit_going_up() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        assert_eq!(STEP, 1, "the same step as the window's plus and minus");
        run(&sp, &store, &alone, Command::Louder).unwrap();
        assert_eq!(sp.state().volume, 13);
        run(&sp, &store, &alone, Command::Quieter).unwrap();
        run(&sp, &store, &alone, Command::Quieter).unwrap();
        assert_eq!(sp.state().volume, 11);
        store.save_key_limit(Some(13)).unwrap();
        sp.edit(|s| s.volume = 12);
        run(&sp, &store, &alone, Command::Louder).unwrap();
        assert_eq!(sp.state().volume, 13);
        let writes = sp.writes().len();
        let said = said(run(&sp, &store, &alone, Command::Louder).unwrap());
        assert!(said.contains("13") && said.contains("limit") && !said.contains("slider"), "{said}");
        assert_eq!(sp.writes().len(), writes, "nothing was sent at the limit");
        // above the limit a press up never lowers the volume, and down always works
        sp.edit(|s| s.volume = 40);
        run(&sp, &store, &alone, Command::Louder).unwrap();
        assert_eq!(sp.state().volume, 40);
        run(&sp, &store, &alone, Command::Quieter).unwrap();
        assert_eq!(sp.state().volume, 39);
    }

    #[test]
    fn a_volume_press_in_a_group_moves_the_whole_group() {
        let rooms = ["Kitchen", "Den", "Living"].map(|n| Player { address: format!("192.0.2.{}", n.len()), uuid: format!("RINCON_{}", n.to_uppercase()), room: n.into() });
        let (sp, store) = (FakeSpeaker::with_player(rooms[0].clone()), MemStore::default());
        sp.group_at(&rooms[1], &[(&rooms[0], 10), (&rooms[1], 20), (&rooms[2], 30)]);
        run(&sp, &store, &alone, Command::Louder).unwrap();
        assert_eq!(sp.group_log(), ["snapshot RINCON_DEN", "step RINCON_DEN +1"], "the lead, never the room we asked");
        assert_eq!(code_of(&*control::undo(&sp, &store).unwrap_err()), Code::NothingToUndo, "a press is not an edit");
    }

    #[test]
    fn a_failed_read_is_an_error_for_every_command() {
        let (sp, store) = (music(Play::Playing), MemStore::default());
        sp.fail_reads(true);
        for c in [Command::Now, Command::Status, Command::Play, Command::Pause, Command::Louder, Command::Quieter, Command::NightOn, Command::NightOff, Command::SpeechOn, Command::SpeechOff] {
            assert!(run(&sp, &store, &alone, c).is_err(), "{c:?}");
        }
        assert!(sp.actions().is_empty());
    }
}
