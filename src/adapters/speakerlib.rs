//! Which music library a speaker's library source talks to: the speaker's own over UPnP, or in the demo a small made-up one
//! that lives in memory (the demo opens no connection and plays no sound).

use super::upnp::speakerlib::{server_of, UpnpSpeakerLibrary};
use crate::app::ports::{MediaServer, SaidNo};
use crate::app::speakerlib::Opener;
use crate::domain::musicserver::{Folder, FolderKind, Listing, Node, Server, Share, Track, Whole};
use crate::domain::speakerlib::{self, escape, unescape, Category, Cant};
use crate::domain::Player;
use crate::i18n::msg;
use crate::R;
use std::sync::Arc;
use std::time::Duration;

/// A way to open the library of `player`'s speaker, as the demo or the real one.
pub fn opener(player: Player) -> Opener {
    Arc::new(move || -> Box<dyn MediaServer> {
        // the library answers only for its own ids (see `app::speakerlib::guarded`), real or demo
        if super::demo::active() {
            crate::app::speakerlib::guarded(Box::new(DemoLibrary::new(player.clone())))
        } else {
            crate::app::speakerlib::guarded(Box::new(UpnpSpeakerLibrary::new(player.clone())))
        }
    })
}

/// One song of the made-up library.
struct Song {
    artist: &'static str,
    album: &'static str,
    genre: &'static str,
    title: &'static str,
}

const SONGS: &[Song] = &[
    Song { artist: "Nina Alder", album: "Harbour Lights", genre: "Folk", title: "Low Tide" },
    Song { artist: "Nina Alder", album: "Harbour Lights", genre: "Folk", title: "Paper Boats" },
    Song { artist: "Nina Alder", album: "Harbour Lights", genre: "Folk", title: "Salt and Rope" },
    Song { artist: "Nina Alder", album: "Harbour Lights", genre: "Folk", title: "Last Ferry" },
    Song { artist: "Nina Alder", album: "Small Hours", genre: "Folk", title: "Kettle" },
    Song { artist: "Nina Alder", album: "Small Hours", genre: "Folk", title: "The Window Seat" },
    Song { artist: "The Lantern Club", album: "Night Market", genre: "Pop", title: "Paper Lanterns" },
    Song { artist: "The Lantern Club", album: "Night Market", genre: "Pop", title: "Seven Stalls" },
    Song { artist: "The Lantern Club", album: "Night Market", genre: "Pop", title: "Closing Time" },
    Song { artist: "Kofi Mensah", album: "Blue Room", genre: "Jazz", title: "Blue Room" },
    Song { artist: "Kofi Mensah", album: "Blue Room", genre: "Jazz", title: "Slow Rain" },
    Song { artist: "Kofi Mensah", album: "Blue Room", genre: "Jazz", title: "Late Train Home" },
];

/// What the demo's songs and folders are called, never real music.
pub struct DemoLibrary {
    player: Player,
    server: Server,
}

impl DemoLibrary {
    pub fn new(player: Player) -> Self {
        let server = server_of(&player);
        DemoLibrary { player, server }
    }

    fn song_node(&self, n: usize, s: &Song, id: String) -> Node {
        let uri = format!("x-file-cifs://demo-nas/music/{}.flac", n + 1);
        let meta = format!(
            "<DIDL-Lite xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\" xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\"><item id=\"{id}\" restricted=\"true\"><dc:title>{}</dc:title><upnp:class>object.item.audioItem.musicTrack</upnp:class></item></DIDL-Lite>",
            s.title
        );
        let number = SONGS.iter().filter(|o| o.album == s.album).position(|o| o.title == s.title).map(|p| p as u32 + 1);
        Node::Track(Track { id, title: s.title.into(), artist: s.artist.into(), album: s.album.into(), number, duration: Some(Duration::from_secs(150 + 17 * (n as u64 % 9))), uri, protocol: "x-file-cifs:*:audio/flac:*".into(), meta, art: None })
    }

    fn songs(&self, keep: impl Fn(&Song) -> bool) -> Vec<Node> {
        SONGS.iter().enumerate().filter(|(_, s)| keep(s)).map(|(n, s)| self.song_node(n, s, format!("S://demo-nas/music/{}.flac", n + 1))).collect()
    }

    fn folders(&self, names: Vec<(&'static str, usize)>, base: &str, kind: FolderKind) -> Vec<Node> {
        names.into_iter().map(|(name, count)| Node::Folder(Folder { id: format!("{base}/{}", escape(name)), title: name.into(), kind, count: Some(count), art: None })).collect()
    }

    /// Each distinct value of `field` in the order it first shows, with how many songs hold it.
    fn distinct(&self, field: fn(&Song) -> &'static str, keep: impl Fn(&Song) -> bool) -> Vec<(&'static str, usize)> {
        let mut out: Vec<(&'static str, usize)> = Vec::new();
        for s in SONGS.iter().filter(|s| keep(s)) {
            match out.iter_mut().find(|(n, _)| *n == field(s)) {
                Some((_, c)) => *c += 1,
                None => out.push((field(s), 1)),
            }
        }
        out
    }

    /// What is in folder `id`. None: no such folder.
    fn list(&self, id: &str) -> Option<Vec<Node>> {
        let (base, term) = match id.get(2..).and_then(|r| r.find(':')) {
            Some(i) => (&id[..i + 2], Some(unescape(&id[i + 3..]).to_lowercase())),
            None => (id, None),
        };
        let mut parts = base.split('/');
        let root = parts.next()?;
        let (first, second) = (parts.next().map(unescape), parts.next().map(unescape));
        let hit = |name: &str| term.as_ref().is_none_or(|t| name.to_lowercase().contains(t));
        let nodes = match (Category::of(root)?, first, second) {
            (Category::Artists | Category::AlbumArtists, None, _) => self.folders(self.distinct(|s| s.artist, |s| hit(s.artist)), root, FolderKind::Artist),
            (c @ (Category::Artists | Category::AlbumArtists), Some(artist), None) => {
                let albums = self.distinct(|s| s.album, |s| s.artist == artist);
                self.folders(albums, &format!("{}/{}", c.id(), escape(&artist)), FolderKind::Album)
            }
            (Category::Artists | Category::AlbumArtists, Some(artist), Some(album)) => self.songs(|s| s.artist == artist && s.album == album),
            (Category::Albums, None, _) => self.folders(self.distinct(|s| s.album, |s| hit(s.album)), root, FolderKind::Album),
            (Category::Albums, Some(album), _) => self.songs(|s| s.album == album),
            (Category::Genres, None, _) => self.folders(self.distinct(|s| s.genre, |s| hit(s.genre)), root, FolderKind::Genre),
            (Category::Genres, Some(genre), _) => self.folders(self.distinct(|s| s.album, |s| s.genre == genre), "A:ALBUM", FolderKind::Album),
            (Category::Composers, _, _) => Vec::new(),
            (Category::Tracks, None, _) => {
                let mut all = self.songs(|_| true);
                all.retain(|n| hit(n.title()));
                all
            }
            (Category::Tracks, Some(_), _) => return None,
            (Category::Playlists, None, _) if term.is_none() => vec![Node::Folder(Folder { id: "A:PLAYLISTS/Sunday%20morning".into(), title: "Sunday morning".into(), kind: FolderKind::Playlist, count: Some(4), art: None })],
            (Category::Playlists, None, _) => Vec::new(),
            (Category::Playlists, Some(_), _) => self.songs(|s| s.title.len() % 3 == 0).into_iter().take(4).collect(),
        };
        Some(nodes)
    }
}

impl MediaServer for DemoLibrary {
    fn server(&self) -> &Server {
        &self.server
    }

    fn browse(&self, id: &str, start: usize, count: usize) -> R<Listing> {
        let all = if id == "0" { speakerlib::top() } else { self.list(id).ok_or_else(|| Box::new(SaidNo(msg!("server-gone", name = self.server.name.as_str()))) as Box<dyn std::error::Error + Send + Sync>)? };
        let nodes: Vec<Node> = all.iter().skip(start).take(count).cloned().collect();
        Ok(Listing { returned: nodes.len(), total: all.len(), nodes, ..Default::default() })
    }

    fn share(&self) -> R<Share> {
        Ok(Share::Ready)
    }

    fn whole(&self, id: &str) -> R<Option<Whole>> {
        if crate::app::speakerlib::is_too_much(id) {
            return Err(crate::app::speakerlib::too_much(&self.server, id));
        }
        let title = unescape(id.rsplit('/').next().unwrap_or(id));
        Ok(Some(Whole { media: speakerlib::whole_from_id(&self.player.uuid, id, &title, speakerlib::kind_of_id(id)), title }))
    }

    fn search_id(&self, id: &str, words: &str) -> Option<Result<String, Cant>> {
        Some(speakerlib::search_id(id, words))
    }

    fn song(&self, id: &str) -> R<Option<Track>> {
        let found = (1..=SONGS.len()).find(|n| id == format!("S://demo-nas/music/{n}.flac"));
        if let Some(Node::Track(t)) = found.map(|n| self.song_node(n - 1, &SONGS[n - 1], id.to_string())) {
            return Ok(Some(t));
        }
        Err(Box::new(SaidNo(msg!("speakerlib-not-a-song", server = self.server.name.as_str(), command = crate::app::library::library_line(&self.server.name, None, None, "")))))
    }

    fn is_speakers_library(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lib() -> DemoLibrary {
        DemoLibrary::new(crate::adapters::demo::player())
    }

    #[test]
    fn what_is_no_song_says_a_command_that_is_quoted_for_the_shell() {
        let name = r#"Sonos library on The "$Den""#;
        let lib = DemoLibrary::new(Player { room: r#"The "$Den""#.into(), ..crate::adapters::demo::player() });
        let e = lib.song("S://nothing").unwrap_err().to_string();
        assert!(e.contains(&crate::app::library::library_line(name, None, None, "")), "{e}");
    }

    fn titles(l: &Listing) -> Vec<&str> {
        l.nodes.iter().map(|n| n.title()).collect()
    }

    #[test]
    fn the_demo_library_has_the_seven_groups_and_a_few_albums_and_songs() {
        let l = lib();
        assert_eq!(l.browse("0", 0, 100).unwrap().nodes.len(), 7);
        assert_eq!(titles(&l.browse("A:ALBUM", 0, 100).unwrap()), ["Harbour Lights", "Small Hours", "Night Market", "Blue Room"]);
        assert_eq!(titles(&l.browse("A:ARTIST", 0, 100).unwrap()), ["Nina Alder", "The Lantern Club", "Kofi Mensah"]);
        assert_eq!(titles(&l.browse("A:ARTIST/Nina%20Alder", 0, 100).unwrap()), ["Harbour Lights", "Small Hours"]);
        assert_eq!(titles(&l.browse("A:ARTIST/Nina%20Alder/Small%20Hours", 0, 100).unwrap()), ["Kettle", "The Window Seat"]);
        assert_eq!(l.browse("A:TRACKS", 0, 100).unwrap().total, 12);
        assert_eq!(titles(&l.browse("A:GENRE", 0, 100).unwrap()), ["Folk", "Pop", "Jazz"]);
        assert!(l.browse("A:PLAYLISTS/Sunday%20morning", 0, 100).unwrap().nodes.len() <= 4);
    }

    #[test]
    fn pages_come_from_where_they_start() {
        let l = lib();
        let page = l.browse("A:TRACKS", 10, 100).unwrap();
        assert_eq!((page.returned, page.total), (2, 12));
        assert_eq!(l.browse("A:TRACKS", 0, 5).unwrap().returned, 5);
    }

    #[test]
    fn a_search_finds_names_with_the_words_in_them_in_any_case() {
        let l = lib();
        assert_eq!(titles(&l.browse("A:ALBUM:harbour", 0, 100).unwrap()), ["Harbour Lights"]);
        assert_eq!(titles(&l.browse("A:TRACKS:PAPER", 0, 100).unwrap()), ["Paper Boats", "Paper Lanterns"]);
        assert_eq!(titles(&l.browse("A:TRACKS:Salt%20and", 0, 100).unwrap()), ["Salt and Rope"]);
        assert!(l.browse("A:ALBUM:nothing%20like%20it", 0, 100).unwrap().nodes.is_empty());
    }

    #[test]
    fn an_unknown_folder_is_a_no_the_person_can_read() {
        let e = lib().browse("A:ELSEWHERE", 0, 10).unwrap_err();
        assert!(e.downcast_ref::<SaidNo>().is_some());
    }

    #[test]
    fn an_album_is_handed_over_whole_and_a_group_is_not() {
        let l = lib();
        let w = l.whole("A:ALBUM/Blue%20Room").unwrap().unwrap();
        assert_eq!(w.title, "Blue Room");
        assert!(w.media.uri.starts_with("x-rincon-playlist:RINCON_DEMO") && w.media.uri.ends_with("#A:ALBUM/Blue%20Room"), "{}", w.media.uri);
        assert!(l.whole("A:TRACKS").is_err() && l.whole("0").is_err());
    }

    #[test]
    fn a_name_with_a_colon_in_it_is_a_real_entry_and_plays_as_one() {
        let l = lib();
        let w = l.whole("A:ALBUM/Vol.%201: Intro").unwrap().unwrap();
        assert_eq!(w.title, "Vol. 1: Intro");
        assert!(l.whole("A:ALBUM:vol").is_err(), "a search is still told apart");
    }

    #[test]
    fn a_whole_folder_is_queued_by_the_room_that_was_browsed() {
        // any player of the household can serve its library to the queue of the room that plays, so the unit is the one browsed
        let p = Player::new("192.0.2.10", "RINCON_BROWSED01400", "Hall");
        let w = DemoLibrary::new(p).whole("A:ALBUM/Blue%20Room").unwrap().unwrap();
        assert!(w.media.uri.starts_with("x-rincon-playlist:RINCON_BROWSED01400#"), "{}", w.media.uri);
    }

    #[test]
    fn only_its_own_ids_get_through_the_opener() {
        let open = opener(crate::adapters::demo::player());
        let lib = open();
        // refused before any question is asked, so no connection is made
        assert!(lib.browse("R:0/0/1", 0, 10).is_err() && lib.whole("Q:0").is_err());
    }

    #[test]
    fn the_demo_library_is_always_ready_and_nothing_in_it_has_an_address_off_this_computer() {
        let l = lib();
        assert_eq!(l.share().unwrap(), Share::Ready);
        for n in l.browse("A:TRACKS", 0, 100).unwrap().nodes {
            let Node::Track(t) = n else { panic!() };
            assert!(t.uri.starts_with("x-file-cifs://demo-nas/"), "{}", t.uri);
            assert!(t.art.is_none());
        }
    }

    #[test]
    fn percent_codes_are_read_back_and_broken_ones_stay() {
        assert_eq!(unescape("a%20b%C3%B3"), "a bó");
        assert_eq!(unescape("100%"), "100%");
        assert_eq!(unescape("%zz"), "%zz");
    }
}
