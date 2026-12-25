//! The music library a speaker keeps for itself, as one more source next to the music servers of the network.
//!
//! The speaker's library is listed in the same places as a NAS (`sonostune library`, the music section of the window)
//! and played through the same use cases (`app::library`), so groups, the queue question and the room that leads all
//! work the same. What differs is told by the library itself (see `MediaServer::whole`, `share` and `search_id`):
//! it queues an album or an artist as one thing, it can be searched, and it can be still reading or not set up.

use super::library::library_line;
use super::ports::{MediaServer, SaidNo, Servers};
use crate::domain::musicserver::{Server, Share};
use crate::domain::now::clean_text;
use crate::domain::speakerlib::{is_library_id, is_search, is_song_id, name_of_id, search_words, Category};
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
        // the library of the speaker is the one this server is, by what it is and where it is, not by the name it goes by:
        // a NAS that advertises the same kind of id is still a NAS
        if let Some(open) = &self.open_library {
            let lib = open();
            if lib.server() == server {
                return guarded(lib);
            }
        }
        self.servers.open(server)
    }
}

/// A speaker's library that only answers for what belongs to it: the top and ids inside the library (`A:`). Anything
/// else (`R:0/0/1`, `Q:0`, a share) is refused before the speaker is asked, whoever typed it, so `--id` can't be used
/// to read or queue the speaker's other lists. This is the one place for that rule: every way in goes through `open`.
struct OnlyLibrary(Box<dyn MediaServer>);

/// `lib` wrapped so that it only answers for its own library (see `OnlyLibrary`).
pub fn guarded(lib: Box<dyn MediaServer>) -> Box<dyn MediaServer> {
    Box::new(OnlyLibrary(lib))
}

impl OnlyLibrary {
    fn check(&self, id: &str) -> R<()> {
        if is_library_id(id) {
            return Ok(());
        }
        let name = clean_text(&self.0.server().name);
        let command = library_line(&name, None, None, "");
        Err(Box::new(SaidNo(msg!("speakerlib-not-library", server = name.as_str(), command = command))))
    }
}

impl MediaServer for OnlyLibrary {
    fn server(&self) -> &Server {
        self.0.server()
    }
    fn browse(&self, id: &str, start: usize, count: usize) -> R<crate::domain::musicserver::Listing> {
        self.check(id)?;
        self.0.browse(id, start, count)
    }
    fn share(&self) -> R<Share> {
        self.0.share()
    }
    fn whole(&self, id: &str) -> R<Option<crate::domain::musicserver::Whole>> {
        self.check(id)?;
        self.0.whole(id)
    }
    fn search_id(&self, id: &str, words: &str) -> Option<Result<String, crate::domain::speakerlib::Cant>> {
        self.0.search_id(id, words)
    }
    fn song(&self, id: &str) -> R<Option<crate::domain::musicserver::Track>> {
        if is_song_id(id) {
            return self.0.song(id);
        }
        // a folder is no song: the id still has to be ours
        self.check(id)?;
        Ok(None)
    }
    fn is_speakers_library(&self) -> bool {
        true
    }
}

/// Whether a folder of the library is too much to queue as one thing: the top, a whole group, or a list of search
/// results. The speaker would be asked for a good part of the library at once.
pub fn is_too_much(id: &str) -> bool {
    id == "0" || Category::of(id).is_some() || is_search(id)
}

/// Whether playing folder `id` of `server` is refused as too much: only the speaker's own library has that rule. Every
/// place that offers to play a folder asks this, so none promises what the library then refuses.
pub fn refuses_whole(server: &Server, id: &str) -> bool {
    crate::domain::speakerlib::is_speakers(&server.id) && is_too_much(id)
}

/// The answer to playing something that `is_too_much`: what it is and what to do instead. It names the group or the
/// search words, never the id.
pub fn too_much(server: &Server, id: &str) -> Box<dyn std::error::Error + Send + Sync> {
    let name = clean_text(&server.name);
    let command = library_line(&name, None, None, "");
    // a search is the way to a smaller list: a group is named by its number in the top list, which holds in every language
    let at = |c: Category| Category::ALL.iter().position(|x| *x == c).map_or(1, |n| n + 1);
    let search = |c: Category| library_line(&name, Some(&at(c).to_string()), None, "--search abbey");
    match (Category::of(id), search_words(id)) {
        (Some(c), _) => msg!("speakerlib-too-much", title = c.shown(), command = search(c)),
        (None, Some(words)) => msg!("speakerlib-too-much-search", folder = name_of_id(id), words = clean_text(&words), command = command),
        (None, None) => msg!("speakerlib-too-much", title = name, command = search(Category::Albums)),
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::regroup::shell_word;
    use crate::app::fakes::{FakeMediaServer, FakeServers};
    use crate::domain::musicserver::{Listing, Whole};
    use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};

    /// A library that answers `share` as told and lists nothing. `asked` counts the questions to it.
    struct Lib {
        server: Server,
        share: Arc<AtomicU8>,
        asked: Arc<AtomicUsize>,
    }

    impl MediaServer for Lib {
        fn server(&self) -> &Server {
            &self.server
        }
        fn browse(&self, _id: &str, _start: usize, _count: usize) -> R<Listing> {
            self.asked.fetch_add(1, Ordering::SeqCst);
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
            self.asked.fetch_add(1, Ordering::SeqCst);
            Ok(None)
        }
        fn song(&self, id: &str) -> R<Option<crate::domain::musicserver::Track>> {
            self.asked.fetch_add(1, Ordering::SeqCst);
            Ok(Some(crate::domain::musicserver::Track { id: id.into(), ..Default::default() }))
        }
    }

    fn library(share: u8) -> (Opener, Arc<AtomicU8>) {
        let (open, share, _) = counted(share);
        (open, share)
    }

    fn counted(share: u8) -> (Opener, Arc<AtomicU8>, Arc<AtomicUsize>) {
        let share = Arc::new(AtomicU8::new(share));
        let asked = Arc::new(AtomicUsize::new(0));
        let (s, a) = (share.clone(), asked.clone());
        let server = Server { name: "Sonos library on Kitchen".into(), address: "192.0.2.10".into(), id: format!("{}RINCON_X", crate::domain::speakerlib::ID_PREFIX), ..Default::default() };
        (Arc::new(move || Box::new(Lib { server: server.clone(), share: s.clone(), asked: a.clone() })), share, asked)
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

    #[test]
    fn only_ids_of_the_library_get_through_to_the_speaker_and_the_refusal_names_no_id() {
        let (open, _, asked) = counted(0);
        let net = nas();
        let with = WithSpeaker::new(&net, Some(open), "Kitchen");
        let list = with.find().unwrap();
        let lib = with.open(&list[0]);
        for id in ["0", "A:ALBUM", "A:ALBUM/Abbey%20Road", "A:ALBUM/Vol.%201: Intro"] {
            lib.browse(id, 0, 10).unwrap();
            lib.whole(id).unwrap();
        }
        assert_eq!(asked.load(Ordering::SeqCst), 8);
        for id in ["R:0/0/1", "Q:0", "FV:2", "SQ:", "S://nas/music/a.mp3", "", "A:", "A:ALBUM/a\u{7}b"] {
            for e in [lib.browse(id, 0, 10).unwrap_err(), lib.whole(id).unwrap_err()] {
                assert!(e.downcast_ref::<SaidNo>().is_some(), "{id:?}");
                let text = e.to_string();
                assert!(text.contains("music library of Sonos library on Kitchen") && text.contains(&format!("sonostune library {}", shell_word("Sonos library on Kitchen"))), "{text}");
                assert!(id.is_empty() || !text.contains(id), "the id is not shown: {text}");
            }
        }
        assert_eq!(asked.load(Ordering::SeqCst), 8, "nothing refused reached the speaker");
    }

    #[test]
    fn a_song_id_is_read_as_a_song_and_a_folder_id_is_no_song_and_nothing_else_gets_through() {
        let (open, _, asked) = counted(0);
        let net = nas();
        let with = WithSpeaker::new(&net, Some(open), "Kitchen");
        let lib = with.open(&with.find().unwrap()[0]);
        assert!(lib.is_speakers_library());
        assert_eq!(lib.song("S://nas/music/a.mp3").unwrap().unwrap().id, "S://nas/music/a.mp3");
        assert!(lib.song("A:ALBUM/Abbey%20Road").unwrap().is_none() && lib.song("0").unwrap().is_none(), "a folder is not a song");
        assert_eq!(asked.load(Ordering::SeqCst), 1, "only the song was asked");
        for id in ["R:0/0/1", "Q:0", "FV:2", "SQ:", "S:", "S:/a", "S://", "", "A:", "S://nas/a\u{7}b", "A:ALBUM/a\u{7}b"] {
            let e = lib.song(id).unwrap_err();
            assert!(e.downcast_ref::<SaidNo>().is_some(), "{id:?}");
        }
        assert_eq!(asked.load(Ordering::SeqCst), 1, "nothing refused reached the speaker");
    }

    #[test]
    fn a_nas_that_uses_the_id_of_a_speaker_library_is_still_opened_as_a_nas() {
        let (open, _) = library(0);
        let fake = Arc::new(FakeMediaServer::new("Impostor"));
        let mut impostor = fake.info();
        impostor.id = format!("{}RINCON_X", crate::domain::speakerlib::ID_PREFIX);
        let net = FakeServers { list: vec![fake], ..Default::default() };
        let with = WithSpeaker::new(&net, Some(open), "Kitchen");
        let opened = with.open(&impostor);
        assert!(!opened.is_speakers_library(), "it is a NAS, by what it is and where");
        assert_eq!(opened.server().name, "Impostor");
    }

    #[test]
    fn a_real_entry_with_a_colon_in_its_name_can_be_queued_and_a_search_cannot() {
        let (open, _, asked) = counted(0);
        let net = nas();
        let with = WithSpeaker::new(&net, Some(open), "Kitchen");
        let lib = with.open(&with.find().unwrap()[0]);
        assert!(!is_too_much("A:ALBUM/Vol.%201: Intro") && !is_too_much("A:ARTIST/AC:DC/Back%20in%20Black"));
        assert!(lib.whole("A:ALBUM/Vol.%201: Intro").is_ok());
        assert_eq!(asked.load(Ordering::SeqCst), 1);
        assert!(is_too_much("A:ALBUM:abbey") && is_too_much("A:ALBUM") && is_too_much("0"));
    }

    #[test]
    fn only_the_speakers_own_library_refuses_a_group_as_too_much() {
        let speaker = Server { name: "Den".into(), address: "192.0.2.10:1400".into(), id: "sonos-library:RINCON_1".into(), control: String::new(), service: String::new() };
        let nas = Server { id: "uuid:nas".into(), ..speaker.clone() };
        assert!(refuses_whole(&speaker, "A:ALBUM") && refuses_whole(&speaker, "A:ALBUM:abbey") && refuses_whole(&speaker, "0"));
        assert!(!refuses_whole(&speaker, "A:ALBUM/Abbey%20Road"), "one album is fine");
        assert!(!refuses_whole(&nas, "A:ALBUM") && !refuses_whole(&nas, "0"), "a NAS has no such rule");
    }

    #[test]
    fn what_is_too_much_is_said_by_name_or_search_words_never_by_id() {
        let server = Server { name: "Sonos library on Kitchen".into(), ..Default::default() };
        let group = too_much(&server, "A:ALBUM").to_string();
        assert!(group.starts_with("\"Albums\" is the whole list"), "{group}");
        let search = too_much(&server, "A:ALBUM:abbey%20road").to_string();
        assert!(search.contains("\"abbey road\"") && search.contains("Albums") && search.contains("far too many"), "{search}");
        assert!(!search.contains("A:ALBUM") && !group.contains("A:ALBUM"));
        assert!(too_much(&server, "0").to_string().contains("\"Sonos library on Kitchen\""));
    }

    #[test]
    fn what_is_too_much_shows_a_search_as_the_way_to_a_smaller_list() {
        let server = Server { name: "Sonos library on Kitchen".into(), ..Default::default() };
        let name = shell_word("Sonos library on Kitchen");
        // the group's own number in the top list, not its name, so it works in every language
        assert!(too_much(&server, "A:ALBUM").to_string().contains(&format!("sonostune library {name} 3 --search abbey")));
        assert!(too_much(&server, "A:TRACKS").to_string().contains(&format!("sonostune library {name} 6 --search abbey")));
        assert!(too_much(&server, "0").to_string().contains(&format!("sonostune library {name} 3 --search abbey")), "the top has no search, so it points at a group");
    }
}
