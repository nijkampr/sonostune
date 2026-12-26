//! Errors a script can tell apart. The message is for a person; the code is for a program, and
//! stays the same from one version to the next. The set is closed: a new code is a new feature.

use super::ports::SaidNo;
use super::queue_edit::QueueChanged;
use super::upnp_off::UpnpOff;

/// Why a command failed, in a word a script can switch on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code {
    /// No speaker answered on the network.
    NoSpeaker,
    /// The room asked for isn't there.
    NoSuchRoom,
    /// Several rooms and none picked yet.
    SeveralRooms,
    /// Two rooms have the name asked for.
    DuplicateRoom,
    /// A question that needs a yes, and no one to ask.
    NeedsYes,
    /// Some of the changes were made and some were not.
    PartlyDone,
    /// A backup was read, but none of its rooms can be used, so nothing was put back.
    NothingRestored,
    /// There is no undo step for this room.
    NothingToUndo,
    /// The undo step for this room can't be read.
    UndoUnreadable,
    /// A listening test needs music playing, and nothing is.
    NothingPlaying,
    /// A session from another app (the Spotify app, AirPlay) plays, sonostune can't put it back, and the person did not say to go on.
    CantPutBack,
    /// The speaker (or a music server) refused the request.
    SpeakerSaidNo,
    /// The speaker was found, but its UPnP switch in the Sonos app is off.
    UpnpOff,
    /// The command line could not be read.
    Usage,
    /// `--json` with a command that has no JSON answer.
    NotForJson,
    /// `remove` found no saved profile with that name.
    NoSuchProfile,
    /// `remove` was refused because an automatic rule uses the profile. Nothing was removed.
    ProfileInUse,
    /// A bug in sonostune.
    Bug,
    /// Anything else.
    Failed,
}

impl Code {
    /// Every code, as docs/scripts.md lists them.
    pub const ALL: [Code; 19] = [
        Code::NoSpeaker,
        Code::NoSuchRoom,
        Code::SeveralRooms,
        Code::DuplicateRoom,
        Code::NeedsYes,
        Code::PartlyDone,
        Code::NothingRestored,
        Code::NothingToUndo,
        Code::UndoUnreadable,
        Code::NothingPlaying,
        Code::CantPutBack,
        Code::SpeakerSaidNo,
        Code::UpnpOff,
        Code::Usage,
        Code::NotForJson,
        Code::NoSuchProfile,
        Code::ProfileInUse,
        Code::Bug,
        Code::Failed,
    ];

    /// The word in `error.code`.
    pub fn word(self) -> &'static str {
        match self {
            Code::NoSpeaker => "no_speaker",
            Code::NoSuchRoom => "no_such_room",
            Code::SeveralRooms => "several_rooms",
            Code::DuplicateRoom => "duplicate_room",
            Code::NeedsYes => "needs_yes",
            Code::PartlyDone => "partly_done",
            Code::NothingRestored => "nothing_restored",
            Code::NothingToUndo => "nothing_to_undo",
            Code::UndoUnreadable => "undo_unreadable",
            Code::NothingPlaying => "nothing_playing",
            Code::CantPutBack => "cant_put_back",
            Code::SpeakerSaidNo => "speaker_said_no",
            Code::UpnpOff => "upnp_off",
            Code::Usage => "usage",
            Code::NotForJson => "not_for_json",
            Code::NoSuchProfile => "no_such_profile",
            Code::ProfileInUse => "profile_in_use",
            Code::Bug => "bug",
            Code::Failed => "failed",
        }
    }
}

/// An error that carries its code. It prints as its message, like any other.
#[derive(Debug)]
pub struct Coded(pub Code, pub String);

impl Coded {
    /// Ready to return from a function that gives `R`.
    pub fn boxed(code: Code, message: impl Into<String>) -> Box<dyn std::error::Error + Send + Sync> {
        Box::new(Coded(code, message.into()))
    }
}

impl std::fmt::Display for Coded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

impl std::error::Error for Coded {}

/// A command that would ask a question where nobody can be asked (`--json`). It keeps what the change would do apart from what to do
/// about it: the notice holds titles and rooms, which can have a full stop of their own ("Mr. Blue Sky"), so it is never cut in two.
#[derive(Debug)]
pub struct Unasked {
    pub notice: String,
    pub advice: String,
}

impl std::fmt::Display for Unasked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.notice, self.advice)
    }
}

impl std::error::Error for Unasked {}

/// A refusal that has its own words for the window and the phone, which name no command, option or file where the command line does.
/// Found by type: `control::window_text` gives `window`, `Display` (the command line) gives `command_line`.
#[derive(Debug)]
pub struct Worded {
    pub code: Code,
    pub command_line: String,
    pub window: String,
}

impl Worded {
    pub fn boxed(code: Code, command_line: String, window: String) -> Box<dyn std::error::Error + Send + Sync> {
        Box::new(Worded { code, command_line, window })
    }
}

impl std::fmt::Display for Worded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.command_line)
    }
}

impl std::error::Error for Worded {}

/// Nothing answered when we searched the network. Typed on its own, apart from a typed address that nobody answered
/// at (a `Coded` with the same code), so the command line can give the "use an address" tip only for a search.
#[derive(Debug)]
pub struct Searched {
    /// The whole text, for the command line and `--json`.
    pub text: String,
    /// The first sentence alone, for a window that keeps the checklist apart.
    pub short: String,
    /// The checklist that goes with `short`; none when the text is one reason (a phone).
    pub details: Option<String>,
}

impl std::fmt::Display for Searched {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

impl std::error::Error for Searched {}

/// The code of any error: the one it carries, or `speaker_said_no` for a refusal, or `failed`.
pub fn code_of(e: &(dyn std::error::Error + 'static)) -> Code {
    if let Some(c) = e.downcast_ref::<Coded>() {
        c.0
    } else if let Some(w) = e.downcast_ref::<Worded>() {
        w.code
    } else if e.downcast_ref::<Unasked>().is_some() {
        Code::NeedsYes
    } else if e.downcast_ref::<Searched>().is_some() {
        Code::NoSpeaker
    } else if e.downcast_ref::<super::session::CantPutBack>().is_some() || e.downcast_ref::<super::session::CantPutBackMany>().is_some() {
        Code::CantPutBack
    } else if e.downcast_ref::<UpnpOff>().is_some() {
        Code::UpnpOff
    } else if e.downcast_ref::<SaidNo>().is_some() || e.downcast_ref::<QueueChanged>().is_some_and(|c| c.refused) {
        Code::SpeakerSaidNo
    } else {
        Code::Failed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_coded_error_prints_as_its_message_and_keeps_its_code() {
        let e = Coded::boxed(Code::NeedsYes, "Add --yes.");
        assert_eq!(e.to_string(), "Add --yes.");
        assert_eq!(code_of(&*e), Code::NeedsYes);
    }

    #[test]
    fn other_errors_are_a_refusal_or_plain_failure() {
        assert_eq!(code_of(&SaidNo("no".into())), Code::SpeakerSaidNo);
        // a queue that changed under the person is a refusal too, as before it had its own type
        assert_eq!(code_of(&QueueChanged { refused: true }), Code::SpeakerSaidNo);
        assert_eq!(code_of(&QueueChanged { refused: false }), Code::Failed, "the list changing while it was read stays a plain failure");
        assert_eq!(code_of(&UpnpOff), Code::UpnpOff);
        let c = super::super::session::CantPutBack { room: "Den".into(), session: crate::domain::Session::AirPlay, moving: false };
        assert_eq!(code_of(&c), Code::CantPutBack);
        let plain: Box<dyn std::error::Error + Send + Sync> = "boom".into();
        assert_eq!(code_of(&*plain), Code::Failed);
    }

    #[test]
    fn the_words_are_unique_and_lower_snake_case() {
        let words: Vec<&str> = Code::ALL.iter().map(|c| c.word()).collect();
        for (i, w) in words.iter().enumerate() {
            assert!(w.chars().all(|c| c.is_ascii_lowercase() || c == '_'), "{w}");
            assert!(!words[i + 1..].contains(w), "{w} twice");
        }
    }
}
