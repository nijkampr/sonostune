//! The music library a speaker keeps for itself: the shared folder on a computer or a NAS that Sonos reads and indexes.
//! The speaker lists it by category (artists, albums, genres, ...) through its ContentDirectory service. This file is
//! the pure part: the categories and their ids, how a search is written into an id, and what the speaker is handed to
//! queue a whole album or artist. No network here.

use super::musicserver::{Folder, FolderKind, Node};
use super::Media;
use crate::i18n::msg;

/// What a speaker's own library is called in `Server::id`, followed by the room's unit id.
pub const ID_PREFIX: &str = "sonos-library:";

/// The longest search we send (characters).
pub const LONGEST_SEARCH: usize = 100;

/// The groups the speaker sorts its library into. The ids are the speaker's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Artists,
    AlbumArtists,
    Albums,
    Genres,
    Composers,
    Tracks,
    Playlists,
}

impl Category {
    pub const ALL: [Category; 7] = [Category::Artists, Category::AlbumArtists, Category::Albums, Category::Genres, Category::Composers, Category::Tracks, Category::Playlists];

    /// The speaker's id for the whole group.
    pub fn id(self) -> &'static str {
        match self {
            Category::Artists => "A:ARTIST",
            Category::AlbumArtists => "A:ALBUMARTIST",
            Category::Albums => "A:ALBUM",
            Category::Genres => "A:GENRE",
            Category::Composers => "A:COMPOSER",
            Category::Tracks => "A:TRACKS",
            Category::Playlists => "A:PLAYLISTS",
        }
    }

    /// The name of the group for a person, in the language.
    pub fn shown(self) -> String {
        match self {
            Category::Artists => msg!("speakerlib-artists"),
            Category::AlbumArtists => msg!("speakerlib-album-artists"),
            Category::Albums => msg!("speakerlib-albums"),
            Category::Genres => msg!("speakerlib-genres"),
            Category::Composers => msg!("speakerlib-composers"),
            Category::Tracks => msg!("speakerlib-tracks"),
            Category::Playlists => msg!("speakerlib-playlists"),
        }
    }

    /// The group with this id, when it is one of the seven (and not something inside one).
    pub fn of(id: &str) -> Option<Category> {
        Category::ALL.into_iter().find(|c| c.id() == id)
    }
}

/// `%XX` read back into text (invalid pieces stay as they are).
pub fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match (b[i], b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(v)) => {
                out.push(v);
                i += 3;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// What a folder is called when all we have is its id, for a person: the name of a group, the last step of a path
/// (`A:ALBUM/Abbey%20Road` is "Abbey Road"), the group a search was made in. An id that fits none of these is returned as it is.
pub fn name_of_id(id: &str) -> String {
    if let Some(c) = Category::of(id) {
        return c.shown();
    }
    // a search: named by the group it looked in
    if is_search(id) {
        return name_of_id(&id[..id[2..].find(':').map_or(2, |at| at + 2)]);
    }
    if id.starts_with("A:") {
        if let Some((_, last)) = id.rsplit_once('/') {
            let name = unescape(last);
            if !name.trim().is_empty() {
                return name;
            }
        }
    }
    id.to_string()
}

/// Whether `id` is the list of results of a search (`A:ALBUM:abbey`). A search is only ever made from a group, so its colon
/// is in the first step of the id, before any slash. A colon further on (`A:ALBUM/Vol.%201: Intro`) is part of a name.
pub fn is_search(id: &str) -> bool {
    id.split('/').next().and_then(|first| first.get(2..)).is_some_and(|rest| rest.contains(':'))
}

/// What a search id looked for, as text (`A:ALBUM:abbey%20road` is "abbey road"). None for an id that is not a search.
pub fn search_words(id: &str) -> Option<String> {
    if !is_search(id) {
        return None;
    }
    id[2..].split_once(':').map(|(_, words)| unescape(words))
}

/// The most characters of an id we take: the same as the most we keep of an id the speaker lists.
pub const LONGEST_ID: usize = 256;

/// Whether `id` is something this feature hands out: the top ("0") or an id inside the library (`A:`). Anything else
/// (the speaker's queue, its favourites, a share) is not ours to browse or queue, whoever typed it. A song id
/// (`is_song_id`) is not a folder: it is read with `song`, not listed.
pub fn is_library_id(id: &str) -> bool {
    (id == "0" || (id.starts_with("A:") && id.len() > 2)) && fits(id)
}

/// Whether `id` is the id of one song of the library, as the speaker lists songs (`S://nas/music/a.mp3`): `S:`, then
/// `//` and something after it. The speaker is asked about it and the answer decides; the id is never made into an address.
pub fn is_song_id(id: &str) -> bool {
    id.strip_prefix("S://").is_some_and(|rest| !rest.is_empty()) && fits(id)
}

fn fits(id: &str) -> bool {
    id.chars().count() <= LONGEST_ID && !id.chars().any(char::is_control)
}

/// The top of the library: the seven groups, as folders.
pub fn top() -> Vec<Node> {
    Category::ALL.into_iter().map(|c| Node::Folder(Folder { id: c.id().into(), title: c.shown(), kind: FolderKind::Folder, count: None, art: None })).collect()
}

/// Whether this server is a speaker's own library (see `ID_PREFIX`).
pub fn is_speakers(id: &str) -> bool {
    id.starts_with(ID_PREFIX)
}

/// A piece of text as the speaker wants it in an id: everything but letters, digits and `-._~` as `%XX` (so a slash or a
/// colon in a name can never be taken for a step or for the start of a search).
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Why a search can't be made.
#[derive(Debug, PartialEq, Eq)]
pub enum Cant {
    /// Nothing to look for.
    Empty,
    /// More than `LONGEST_SEARCH` characters.
    TooLong,
    /// Searching is done inside one of the groups (or something in it), not from the top.
    NotHere,
    /// The folder is itself a search result.
    AlreadySearch,
}

/// The id that lists what in folder `id` matches `words`: the id, a colon, and the words as the speaker wants them.
/// Only a group of the library (`A:ALBUM`) can be searched: a folder further down could not be told from a name with a
/// colon in it, and a search is not searched again.
pub fn search_id(id: &str, words: &str) -> Result<String, Cant> {
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    if words.is_empty() || words.chars().any(char::is_control) {
        return Err(Cant::Empty);
    }
    if words.chars().count() > LONGEST_SEARCH {
        return Err(Cant::TooLong);
    }
    if is_search(id) {
        return Err(Cant::AlreadySearch);
    }
    if Category::of(id).is_none() {
        return Err(Cant::NotHere);
    }
    Ok(format!("{id}:{}", escape(&words)))
}

/// What the speaker is given to put a whole container of its library in the queue: the container's own address when it
/// listed one, else the one a speaker's queue takes for any folder of its library.
///
/// `unit` is the room that was browsed, not the one that plays: any player of the household can serve its own library to
/// the queue of another, and a group's queue is the leader's. A group was not tried on a real speaker.
pub fn queue_uri(unit: &str, id: &str) -> String {
    format!("x-rincon-playlist:{unit}#{id}")
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

/// The description that goes with a container's address, for a container we know only by its id and name. A speaker
/// that listed the container gave its own description, which is better and is used instead.
pub fn container_meta(id: &str, title: &str, kind: FolderKind) -> String {
    let class = match kind {
        FolderKind::Album => "object.container.album.musicAlbum",
        FolderKind::Artist => "object.container.person.musicArtist",
        FolderKind::Playlist => "object.container.playlistContainer",
        FolderKind::Genre => "object.container.genre.musicGenre",
        FolderKind::Composer => "object.container.person.composer",
        FolderKind::Folder => "object.container",
    };
    let parent = id.rsplit_once('/').map_or("A:", |(p, _)| p);
    format!(
        "<DIDL-Lite xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\" xmlns:r=\"urn:schemas-rinconnetworks-com:metadata-1-0/\" xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\">\
<container id=\"{}\" parentID=\"{}\" restricted=\"true\"><dc:title>{}</dc:title><upnp:class>{class}</upnp:class>\
<desc id=\"cdudn\" nameSpace=\"urn:schemas-rinconnetworks-com:metadata-1-0/\">RINCON_AssociatedZPUDN</desc></container></DIDL-Lite>",
        xml(id),
        xml(parent),
        xml(title)
    )
}

/// A container of the library, ready to queue, when the speaker didn't list its own address and description.
pub fn whole_from_id(unit: &str, id: &str, title: &str, kind: FolderKind) -> Media {
    Media { uri: queue_uri(unit, id), meta: container_meta(id, title, kind) }
}

/// What kind of folder an id is, when the speaker's own class says nothing: the group it sits right under.
pub fn kind_of_id(id: &str) -> FolderKind {
    let mut parts = id.splitn(3, '/');
    let (root, first, deeper) = (parts.next().unwrap_or(""), parts.next(), parts.next());
    match (Category::of(root), first, deeper) {
        (Some(Category::Genres), Some(_), None) => FolderKind::Genre,
        (Some(Category::Composers), Some(_), None) => FolderKind::Composer,
        (Some(Category::Artists | Category::AlbumArtists), Some(_), None) => FolderKind::Artist,
        (Some(Category::Albums), Some(_), None) => FolderKind::Album,
        (Some(Category::Playlists), Some(_), None) => FolderKind::Playlist,
        _ => FolderKind::Folder,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seven_groups_have_the_speakers_own_ids() {
        let ids: Vec<&str> = Category::ALL.iter().map(|c| c.id()).collect();
        assert_eq!(ids, ["A:ARTIST", "A:ALBUMARTIST", "A:ALBUM", "A:GENRE", "A:COMPOSER", "A:TRACKS", "A:PLAYLISTS"]);
        assert_eq!(Category::of("A:ALBUM"), Some(Category::Albums));
        assert_eq!(Category::of("A:ALBUM/Abbey%20Road"), None);
        assert_eq!(top().len(), 7);
        assert!(top().iter().all(|n| matches!(n, Node::Folder(f) if Category::of(&f.id).is_some() && !f.title.is_empty())));
    }

    #[test]
    fn a_search_is_the_id_a_colon_and_the_words_escaped() {
        assert_eq!(search_id("A:ALBUM", "Abbey Road").unwrap(), "A:ALBUM:Abbey%20Road");
        assert_eq!(search_id("A:ALBUMARTIST", "come  together").unwrap(), "A:ALBUMARTIST:come%20together", "blanks are tidied");
        assert_eq!(search_id("A:TRACKS", "AC/DC: Back").unwrap(), "A:TRACKS:AC%2FDC%3A%20Back", "a slash or colon in the words can't change the place");
        assert_eq!(search_id("A:TRACKS", "Sigur Rós").unwrap(), "A:TRACKS:Sigur%20R%C3%B3s");
        assert_eq!(search_id("A:TRACKS", "a&b<c>\"'").unwrap(), "A:TRACKS:a%26b%3Cc%3E%22%27", "nothing XML-like goes through");
    }

    #[test]
    fn a_search_that_cant_be_made_says_why() {
        assert_eq!(search_id("A:ALBUM", "   "), Err(Cant::Empty));
        assert_eq!(search_id("A:ALBUM", "a\u{0}b"), Err(Cant::Empty));
        assert_eq!(search_id("A:ALBUM", &"x".repeat(LONGEST_SEARCH + 1)), Err(Cant::TooLong));
        assert!(search_id("A:ALBUM", &"x".repeat(LONGEST_SEARCH)).is_ok());
        assert_eq!(search_id("0", "x"), Err(Cant::NotHere));
        assert_eq!(search_id("A:", "x"), Err(Cant::NotHere));
        assert_eq!(search_id("S://nas/music", "x"), Err(Cant::NotHere));
        assert_eq!(search_id("A:ALBUM:abbey", "x"), Err(Cant::AlreadySearch));
        assert_eq!(search_id("A:ALBUM/Abbey%20Road", "x"), Err(Cant::NotHere), "only a group is searched");
    }

    #[test]
    fn a_search_is_told_from_a_name_with_a_colon_in_it() {
        assert!(is_search("A:ALBUM:abbey") && is_search("A:TRACKS:AC%2FDC"));
        assert!(!is_search("A:ALBUM") && !is_search("0") && !is_search("A:"));
        assert!(!is_search("A:ALBUM/Vol.%201: Intro"), "a bare colon in a name is a name");
        assert!(!is_search("A:ARTIST/Beatles/Vol.%201: Intro"));
        assert_eq!(name_of_id("A:ALBUM/Vol.%201: Intro"), "Vol. 1: Intro");
    }

    #[test]
    fn the_words_of_a_search_are_read_back() {
        assert_eq!(search_words("A:ALBUM:abbey%20road").as_deref(), Some("abbey road"));
        assert_eq!(search_words("A:TRACKS:AC%2FDC%3A%20Back").as_deref(), Some("AC/DC: Back"));
        assert_eq!(search_words("A:ALBUM"), None);
        assert_eq!(search_words("A:ALBUM/Vol.%201: Intro"), None);
    }

    #[test]
    fn only_the_top_and_the_library_are_ours() {
        for id in ["0", "A:ALBUM", "A:ALBUM/Abbey%20Road", "A:ALBUM:abbey", "A:ALBUM/Vol.%201: Intro"] {
            assert!(is_library_id(id), "{id}");
        }
        for id in ["", "A:", "R:0/0/1", "Q:0", "FV:2", "SQ:", "S://nas/music/a.mp3", "a:ALBUM", "A:AL\u{7}BUM", "1"] {
            assert!(!is_library_id(id), "{id:?}");
        }
    }

    #[test]
    fn a_song_id_is_s_colon_slash_slash_and_something_and_nothing_else_is() {
        for id in ["S://nas/music/a.mp3", "S://demo-nas/music/2.flac", "S://x"] {
            assert!(is_song_id(id), "{id}");
            assert!(!is_library_id(id), "a song is not a folder to list: {id}");
        }
        let long = format!("S://{}", "a".repeat(LONGEST_ID));
        for id in ["", "S:", "S:/", "S://", "S:nas/a.mp3", "s://nas/a.mp3", "R:0/0/1", "Q:0", "SQ:1", "FV:2", "A:ALBUM", "0", "S://nas/a\u{7}b", "S://nas/a\nb", long.as_str()] {
            assert!(!is_song_id(id), "{id:?}");
        }
        assert!(!is_library_id(&format!("A:{}", "a".repeat(LONGEST_ID))), "an overlong id is refused too");
    }

    #[test]
    fn an_escaped_name_keeps_the_unreserved_marks_and_nothing_else() {
        assert_eq!(escape("a-b_c.d~e"), "a-b_c.d~e");
        assert_eq!(escape("50%"), "50%25");
        assert_eq!(escape(""), "");
        assert_eq!(escape("\u{1F3B5}"), "%F0%9F%8E%B5");
    }

    #[test]
    fn a_container_we_only_know_by_id_is_queued_the_way_the_speaker_queues_its_own() {
        let m = whole_from_id("RINCON_ABC01400", "A:ALBUM/Abbey%20Road", "Abbey <Road> & \"Co\"", FolderKind::Album);
        assert_eq!(m.uri, "x-rincon-playlist:RINCON_ABC01400#A:ALBUM/Abbey%20Road");
        assert!(m.meta.contains("<container id=\"A:ALBUM/Abbey%20Road\" parentID=\"A:ALBUM\" restricted=\"true\">"), "{}", m.meta);
        assert!(m.meta.contains("<dc:title>Abbey &lt;Road&gt; &amp; &quot;Co&quot;</dc:title>"), "a title with XML in it is escaped: {}", m.meta);
        assert!(m.meta.contains("object.container.album.musicAlbum"));
        assert!(container_meta("A:GENRE/Rock", "Rock", FolderKind::Genre).contains("parentID=\"A:GENRE\""));
        assert!(container_meta("A:ARTIST", "x", FolderKind::Folder).contains("parentID=\"A:\""));
    }

    #[test]
    fn the_kind_of_a_folder_comes_from_where_it_sits() {
        assert_eq!(kind_of_id("A:GENRE/Rock"), FolderKind::Genre);
        assert_eq!(kind_of_id("A:COMPOSER/Bach"), FolderKind::Composer);
        assert_eq!(kind_of_id("A:ALBUMARTIST/Beatles"), FolderKind::Artist);
        assert_eq!(kind_of_id("A:ALBUMARTIST/Beatles/Abbey%20Road"), FolderKind::Folder, "deeper down the class has to say");
        assert_eq!(kind_of_id("A:ALBUM/Abbey%20Road"), FolderKind::Album);
        assert_eq!(kind_of_id("A:PLAYLISTS/x"), FolderKind::Playlist);
        assert_eq!(kind_of_id("A:ALBUM"), FolderKind::Folder);
        assert_eq!(kind_of_id("0"), FolderKind::Folder);
    }

    #[test]
    fn a_folder_known_only_by_its_id_is_named_for_a_person() {
        assert_eq!(name_of_id("A:ALBUM"), "Albums");
        assert_eq!(name_of_id("A:ALBUM:harbour"), "Albums", "a search is named by its group");
        assert_eq!(name_of_id("A:ALBUM/Abbey%20Road"), "Abbey Road");
        assert_eq!(name_of_id("A:ALBUMARTIST/AC%2FDC/Back%20in%20Black"), "Back in Black");
        assert_eq!(name_of_id("A:ALBUM/"), "A:ALBUM/", "nothing to name it by: the id");
        assert_eq!(name_of_id("57"), "57");
    }
}
