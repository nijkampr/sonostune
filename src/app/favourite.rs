//! The favourite room, for the buttons that work without the window: the phone's home screen widget and its quick
//! settings tile (#40). The favourite room is the room last used: the one the window kept in the settings folder.
//! Every command is one use case that already exists, run on that room. Nothing here searches the network: a speaker
//! that moved is a message that says to open sonostune, not a search that needs the multicast lock.

use super::coded::{Code, Coded};
use super::ports::{Network, Speaker, Store};
use super::{control, playback, volume};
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
    /// Play what is paused, pause what plays.
    Toggle,
    Louder,
    Quieter,
    /// Flip night sound.
    Night,
    /// Flip speech enhancement.
    Speech,
}

impl Command {
    /// The word the phone's Java code sends. An unknown word is None.
    pub fn parse(word: &str) -> Option<Command> {
        Some(match word.trim() {
            "now" => Command::Now,
            "status" => Command::Status,
            "toggle" => Command::Toggle,
            "louder" => Command::Louder,
            "quieter" => Command::Quieter,
            "night" => Command::Night,
            "speech" => Command::Speech,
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
pub fn kept(store: &dyn Store, net: &dyn Network) -> R<Player> {
    let Some(last) = store.remembered() else { return Err(Coded::boxed(Code::NoSpeaker, msg!("widget-no-speaker"))) };
    net.resolve(last.address.trim())
}

/// Run one command on the room's speaker. A change is never undoable: a button press is not an edit.
pub fn run(sp: &dyn Speaker, store: &dyn Store, command: Command) -> R<Answer> {
    Ok(match command {
        Command::Now => Answer::Now(playback::now(sp, None)?),
        Command::Status => Answer::Status(sp.read()?),
        Command::Toggle => Answer::Done(playback::toggle(sp, None)?),
        Command::Louder => Answer::Done(volume::step(sp, store, volume::STEP)?),
        Command::Quieter => Answer::Done(volume::step(sp, store, -volume::STEP)?),
        Command::Night => Answer::Done(control::toggle(sp, store, Setting::Night)?),
        Command::Speech => Answer::Done(control::toggle(sp, store, Setting::Speech)?),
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

    fn room() -> Player {
        Player { address: "192.0.2.49".into(), uuid: "RINCON_FAKE01400".into(), room: "Den".into() }
    }

    #[test]
    fn the_words_the_phone_sends_are_known_and_others_are_not() {
        for (w, c) in [("now", Command::Now), ("status", Command::Status), ("toggle", Command::Toggle), ("louder", Command::Louder), ("quieter", Command::Quieter), ("night", Command::Night), ("speech", Command::Speech)] {
            assert_eq!(Command::parse(w), Some(c));
        }
        for w in ["", "Toggle", "play", "volume 5", "night on"] {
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
    fn each_command_runs_its_use_case_and_a_press_leaves_no_undo_step() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.set_now(NowPlaying { state: Play::Playing, ..Default::default() }.with_source(Source::Spotify));
        assert!(matches!(run(&sp, &store, Command::Now).unwrap(), Answer::Now(n) if n.state == Play::Playing));
        assert!(matches!(run(&sp, &store, Command::Status).unwrap(), Answer::Status(s) if s.volume == 12));
        assert!(matches!(run(&sp, &store, Command::Toggle).unwrap(), Answer::Done(_)));
        assert_eq!(sp.actions(), ["pause"]);
        run(&sp, &store, Command::Louder).unwrap();
        run(&sp, &store, Command::Louder).unwrap();
        run(&sp, &store, Command::Quieter).unwrap();
        assert_eq!(sp.state().volume, 12 + volume::STEP);
        run(&sp, &store, Command::Night).unwrap();
        run(&sp, &store, Command::Speech).unwrap();
        assert!(sp.state().night);
        assert_eq!(sp.state().speech, Speech::High);
        assert_eq!(code_of(&*control::undo(&sp, &store).unwrap_err()), Code::NothingToUndo);
    }

    #[test]
    fn a_failed_read_is_an_error_for_every_command() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.fail_reads(true);
        for c in [Command::Now, Command::Status, Command::Toggle, Command::Louder, Command::Quieter, Command::Night, Command::Speech] {
            assert!(run(&sp, &store, c).is_err(), "{c:?}");
        }
        assert!(sp.actions().is_empty());
    }
}
