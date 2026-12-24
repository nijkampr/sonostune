//! The music library a speaker keeps for itself, as one more source next to the music servers of the network.
//!
//! The speaker's library is listed in the same places as a NAS (`sonostune library`, the music section of the window)
//! and played through the same use cases (`app::library`), so groups, the queue question and the room that leads all
//! work the same. What differs is told by the library itself (see `MediaServer::whole`, `share` and `search_id`):
//! it queues an album or an artist as one thing, it can be searched, and it can be still reading or not set up.

use super::ports::{MediaServer, Servers};
use crate::domain::musicserver::{Server, Share};
use crate::domain::now::clean_text;
use crate::domain::speakerlib::{is_speakers, Category};
use crate::i18n::msg;
use crate::R;
use std::sync::{Arc, Mutex};

/// Opens the library of the room we talk to.
pub type Opener = Arc<dyn Fn() -> Box<dyn MediaServer> + Send + Sync>;

/// The music servers of the network and, first, the library of the speaker when it has one.
/// `find` keeps what it learned about the library for `note`.
pub struct WithSpeaker<'a> {
    servers: &'a dyn Servers,
    open_library: Option<Opener>,
    room: String,
    note: Mutex<Option<String>>,
}

impl<'a> WithSpeaker<'a> {
    /// `open_library` is None when there is no speaker to ask (none found, or we are not allowed to look): then
    /// this is only the servers.
    pub fn new(servers: &'a dyn Servers, open_library: Option<Opener>, room: &str) -> Self {
        WithSpeaker { servers, open_library, room: room.to_string(), note: Mutex::new(None) }
    }

    /// What to tell a person about the library after `find`: it is not set up, or the speaker is still reading it.
    /// None when it is fine or could not be asked.
    pub fn note(&self) -> Option<String> {
        self.note.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set_note(&self, text: Option<String>) {
        *self.note.lock().unwrap_or_else(|e| e.into_inner()) = text;
    }
}

impl Servers for WithSpeaker<'_> {
    fn find(&self) -> R<Vec<Server>> {
        self.set_note(None);
        let mut mine = Vec::new();
        if let Some(open) = &self.open_library {
            let lib = open();
            // a speaker that can't be asked is no reason to fail the search for servers
            match lib.share() {
                Ok(Share::Ready) => mine.push(lib.server().clone()),
                Ok(Share::Updating) => {
                    mine.push(lib.server().clone());
                    self.set_note(Some(msg!("speakerlib-updating", room = self.room.as_str())));
                }
                Ok(Share::Missing) => self.set_note(Some(msg!("speakerlib-missing", room = self.room.as_str()))),
                Err(_) => {}
            }
        }
        let others = self.servers.find();
        match others {
            Ok(list) => {
                mine.extend(list);
                Ok(mine)
            }
            // the library of the speaker is still something to show when the search of the network failed
            Err(_) if !mine.is_empty() => Ok(mine),
            Err(e) => Err(e),
        }
    }

    fn open(&self, server: &Server) -> Box<dyn MediaServer> {
        match (&self.open_library, is_speakers(&server.id)) {
            (Some(open), true) => open(),
            _ => self.servers.open(server),
        }
    }
}

/// Whether a folder of the library is too much to queue as one thing: the top, a whole group, or a list of search
/// results. The speaker would be asked for a good part of the library at once.
pub fn is_too_much(id: &str) -> bool {
    id == "0" || Category::of(id).is_some() || id.get(2..).is_some_and(|rest| rest.contains(':'))
}

/// The answer to playing something that `is_too_much`: what it is and what to do instead.
pub fn too_much(server: &Server, id: &str) -> Box<dyn std::error::Error + Send + Sync> {
    let name = clean_text(&server.name);
    let title = match Category::of(id) {
        Some(c) => c.shown(),
        None if id == "0" => name.clone(),
        None => clean_text(id),
    };
    let command = format!("sonostune library {}", if name.contains(' ') { format!("\"{name}\"") } else { name });
    msg!("speakerlib-too-much", title = title, command = command).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeMediaServer, FakeServers};
    use crate::domain::musicserver::{Listing, Whole};
    use std::sync::atomic::{AtomicU8, Ordering};

    /// A library that answers `share` as told and lists nothing.
    struct Lib {
        server: Server,
        share: Arc<AtomicU8>,
    }

    impl MediaServer for Lib {
        fn server(&self) -> &Server {
            &self.server
        }
        fn browse(&self, _id: &str, _start: usize, _count: usize) -> R<Listing> {
            Ok(Listing::default())
        }
        fn share(&self) -> R<Share> {
            match self.share.load(Ordering::SeqCst) {
                0 => Ok(Share::Ready),
                1 => Ok(Share::Updating),
                2 => Ok(Share::Missing),
                _ => Err("not now".into()),
            }
        }
        fn whole(&self, _id: &str) -> R<Option<Whole>> {
            Ok(None)
        }
    }

    fn library(share: u8) -> (Opener, Arc<AtomicU8>) {
        let share = Arc::new(AtomicU8::new(share));
        let s = share.clone();
        let server = Server { name: "Sonos library on Kitchen".into(), address: "192.0.2.10".into(), id: format!("{}RINCON_X", crate::domain::speakerlib::ID_PREFIX), ..Default::default() };
        (Arc::new(move || Box::new(Lib { server: server.clone(), share: s.clone() })), share)
    }

    fn nas() -> FakeServers {
        FakeServers { list: vec![Arc::new(FakeMediaServer::new("Synology"))], ..Default::default() }
    }

    #[test]
    fn a_library_that_is_ready_comes_first_in_the_list_without_a_note() {
        let (open, _) = library(0);
        let net = nas();
        let with = WithSpeaker::new(&net, Some(open), "Kitchen");
        let list = with.find().unwrap();
        assert_eq!(list.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Sonos library on Kitchen", "Synology"]);
        assert_eq!(with.note(), None);
    }

    #[test]
    fn a_library_that_is_not_set_up_is_left_out_and_said_in_one_sentence() {
        let (open, _) = library(2);
        let net = nas();
        let with = WithSpeaker::new(&net, Some(open), "Kitchen");
        let list = with.find().unwrap();
        assert_eq!(list.len(), 1, "only the server of the network");
        let note = with.note().unwrap();
        assert!(note.starts_with("Kitchen has no music library set up.") && note.contains("Music Library"), "{note}");
    }

    #[test]
    fn a_library_that_is_still_reading_is_listed_with_a_note() {
        let (open, _) = library(1);
        let net = nas();
        let with = WithSpeaker::new(&net, Some(open), "Kitchen");
        assert_eq!(with.find().unwrap().len(), 2);
        assert!(with.note().unwrap().contains("still reading"));
    }

    #[test]
    fn a_speaker_that_cannot_be_asked_changes_nothing_and_a_later_find_forgets_the_old_note() {
        let (open, share) = library(2);
        let net = nas();
        let with = WithSpeaker::new(&net, Some(open), "Kitchen");
        with.find().unwrap();
        assert!(with.note().is_some());
        share.store(9, Ordering::SeqCst);
        assert_eq!(with.find().unwrap().len(), 1);
        assert_eq!(with.note(), None, "the note belongs to the last look");
    }

    #[test]
    fn with_no_speaker_it_is_only_the_servers() {
        let net = nas();
        let with = WithSpeaker::new(&net, None, "");
        assert_eq!(with.find().unwrap().len(), 1);
        assert_eq!(with.note(), None);
    }

    #[test]
    fn the_library_is_still_there_when_the_search_of_the_network_fails() {
        let (open, _) = library(0);
        let net = FakeServers { fail: true, ..Default::default() };
        let with = WithSpeaker::new(&net, Some(open), "Kitchen");
        assert_eq!(with.find().unwrap().len(), 1);
        let (open, _) = library(2);
        let with = WithSpeaker::new(&net, Some(open), "Kitchen");
        assert!(with.find().is_err(), "nothing at all is still an error");
    }

    #[test]
    fn opening_the_library_asks_the_speaker_and_any_other_server_the_network() {
        let (open, _) = library(0);
        let net = nas();
        let with = WithSpeaker::new(&net, Some(open), "Kitchen");
        let list = with.find().unwrap();
        assert!(with.open(&list[0]).server().name.starts_with("Sonos library"));
        assert_eq!(with.open(&list[1]).server().name, "Synology");
    }
}
