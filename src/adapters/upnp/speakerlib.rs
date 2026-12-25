//! A speaker's own music library over UPnP: the shared folder on a computer or a NAS that Sonos reads and indexes.
//! The speaker lists it through the same ContentDirectory service it keeps its favourites in, by group ("A:ALBUM") and
//! by what is inside one ("A:ALBUM/Abbey%20Road"), and a search is written into the id ("A:ALBUM:abbey"). The speaker
//! opens an album or an artist itself when it is handed the container, so we never walk a big library song by song.
//!
//! What the speaker writes is data: a title can be empty, very long, odd characters or XML. Titles are cleaned and cut
//! for showing; the description that goes back to the speaker is the speaker's own, byte for byte.

use super::http::{soap, DIRECTORY};
use super::library::{blocks, decode, res};
use super::mediaserver::{browse_args, said_no, LONGEST, LONGEST_URL, MOST_PAGE};
use super::xml::{attr, tag, tag_raw};
use crate::app::ports::{MediaServer, SaidNo};
use crate::domain::musicserver::{Folder, FolderKind, Listing, Node, Server, Share, Track, Whole};
use crate::domain::now::{clean_text, parse_clock};
use crate::domain::speakerlib::{self, Category, Cant};
use crate::domain::Player;
use crate::i18n::msg;
use crate::R;

/// The most characters of one item's description we hand back: more is not a song, it is a mistake.
const LONGEST_BLOCK: usize = 32 * 1024;

/// What `Server` the library of the speaker `player` is, in a list with music servers.
pub fn server_of(player: &Player) -> Server {
    Server {
        name: msg!("speakerlib-name", room = player.room.as_str()),
        address: player.address.clone(),
        id: format!("{}{}", speakerlib::ID_PREFIX, player.uuid),
        control: DIRECTORY.0.to_string(),
        service: "urn:schemas-upnp-org:service:ContentDirectory:1".into(),
    }
}

pub struct UpnpSpeakerLibrary {
    player: Player,
    server: Server,
}

impl UpnpSpeakerLibrary {
    pub fn new(player: Player) -> Self {
        let server = server_of(&player);
        UpnpSpeakerLibrary { player, server }
    }

    fn ask(&self, args: &str) -> R<String> {
        soap(&self.player.address, DIRECTORY, "Browse", args).map_err(|e| said_no(&self.server.name, e))
    }
}

impl MediaServer for UpnpSpeakerLibrary {
    fn server(&self) -> &Server {
        &self.server
    }

    fn browse(&self, id: &str, start: usize, count: usize) -> R<Listing> {
        if id == "0" {
            let nodes = speakerlib::top();
            return Ok(Listing { returned: nodes.len(), total: nodes.len(), nodes, ..Default::default() });
        }
        let count = count.clamp(1, MOST_PAGE);
        let body = self.ask(&browse_args(id, start, count))?;
        listing(&body, count)
    }

    fn share(&self) -> R<Share> {
        // a speaker with no library may answer "no such object" instead of "0 matches": both mean nothing is there
        let total = match self.ask(&browse_args(Category::Tracks.id(), 0, 1)) {
            Ok(body) => tag(&body, "TotalMatches").and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(0),
            Err(e) if e.downcast_ref::<SaidNo>().is_some() => 0,
            Err(e) => return Err(e),
        };
        let indexing = soap(&self.player.address, DIRECTORY, "GetShareIndexInProgress", "")
            .ok()
            .and_then(|b| tag(&b, "IsIndexing"))
            .is_some_and(|v| v.trim() != "0");
        Ok(match (total > 0, indexing) {
            (true, false) => Share::Ready,
            (_, true) => Share::Updating,
            (false, false) => Share::Missing,
        })
    }

    fn whole(&self, id: &str) -> R<Option<Whole>> {
        // the groups and searches are too big to queue as one: the speaker would be asked for the whole library
        if crate::app::speakerlib::is_too_much(id) {
            return Err(crate::app::speakerlib::too_much(&self.server, id));
        }
        let body = self.ask(&metadata_args(id))?;
        let didl = tag(&body, "Result").ok_or_else(|| msg!("upnp-reply-missing", tag = "Result", action = "Browse"))?;
        let header = didl.find("<DIDL-Lite").and_then(|i| didl[i..].find('>').map(|j| didl[i..=i + j].to_string()));
        let Some(block) = blocks(&didl).into_iter().next() else { return Ok(None) };
        let title = title_of(block);
        // the speaker's own address and description when it gave them; ours only for a folder it didn't describe
        let media = match (res(block), header) {
            (Some(uri), Some(h)) if uri.len() <= LONGEST_URL && block.len() <= LONGEST_BLOCK && !uri.chars().any(char::is_control) => crate::domain::Media { uri, meta: format!("{h}{block}</DIDL-Lite>") },
            _ if block.starts_with("<container") => speakerlib::whole_from_id(&self.player.uuid, id, &title, kind_of(block, id)),
            _ => return Ok(None),
        };
        Ok(Some(Whole { media, title }))
    }

    fn search_id(&self, id: &str, words: &str) -> Option<Result<String, Cant>> {
        Some(speakerlib::search_id(id, words))
    }

    fn song(&self, id: &str) -> R<Option<Track>> {
        let not_a_song = || -> Box<dyn std::error::Error + Send + Sync> { Box::new(SaidNo(msg!("speakerlib-not-a-song", server = clean_text(&self.server.name), command = format!("sonostune library {}", crate::app::regroup::shell_word(&clean_text(&self.server.name)))))) };
        if !speakerlib::is_song_id(id) {
            return Err(not_a_song());
        }
        // the address and the description are the speaker's own, read for this id, never made from what was typed
        let body = self.ask(&metadata_args(id))?;
        let didl = tag(&body, "Result").ok_or_else(|| msg!("upnp-reply-missing", tag = "Result", action = "Browse"))?;
        let header = didl.find("<DIDL-Lite").and_then(|i| didl[i..].find('>').map(|j| didl[i..=i + j].to_string())).unwrap_or_else(|| DIDL_OPEN.to_string());
        match blocks(&didl).into_iter().next().and_then(|b| node(&header, b)) {
            Some(Node::Track(t)) if t.id == id => Ok(Some(t)),
            _ => Err(not_a_song()),
        }
    }

    fn is_speakers_library(&self) -> bool {
        true
    }
}

/// The question for one object by its id (not for what is in it).
fn metadata_args(id: &str) -> String {
    format!("<ObjectID>{}</ObjectID><BrowseFlag>BrowseMetadata</BrowseFlag><Filter>*</Filter><StartingIndex>0</StartingIndex><RequestedCount>1</RequestedCount><SortCriteria></SortCriteria>", super::xml::escape(id))
}

/// The title of an element, cleaned and cut for showing. An empty one gets a name that says so.
fn title_of(block: &str) -> String {
    let t = tag_raw(block, "dc:title").map(|t| clean_text(&decode(t)).chars().take(LONGEST).collect::<String>()).unwrap_or_default();
    if t.is_empty() { msg!("server-no-name") } else { t }
}

fn kind_of(block: &str, id: &str) -> FolderKind {
    let class = tag_raw(block, "upnp:class").map(decode).unwrap_or_default();
    match class.as_str() {
        c if c.contains("musicAlbum") => FolderKind::Album,
        c if c.contains("musicArtist") => FolderKind::Artist,
        c if c.contains("playlistContainer") => FolderKind::Playlist,
        c if c.contains("genre") => FolderKind::Genre,
        c if c.contains("composer") => FolderKind::Composer,
        _ => speakerlib::kind_of_id(id),
    }
}

/// The answer to a Browse as a page. `max` is what was asked for: a speaker that sends more is cut short.
pub fn listing(body: &str, max: usize) -> R<Listing> {
    let didl = tag(body, "Result").ok_or_else(|| msg!("upnp-reply-missing", tag = "Result", action = "Browse"))?;
    let header = didl.find("<DIDL-Lite").and_then(|i| didl[i..].find('>').map(|j| didl[i..=i + j].to_string())).unwrap_or_else(|| DIDL_OPEN.to_string());
    let mut all = blocks(&didl);
    all.truncate(max);
    let mut out = Listing { returned: all.len(), ..Default::default() };
    for b in all {
        match node(&header, b) {
            Some(n) => out.nodes.push(n),
            None => out.skipped += 1,
        }
    }
    out.total = tag(body, "TotalMatches").and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(0);
    Ok(out)
}

const DIDL_OPEN: &str = "<DIDL-Lite xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\" \
xmlns:r=\"urn:schemas-rinconnetworks-com:metadata-1-0/\" xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\">";

/// What one <item> or <container> is, or None when it is nothing we can show or play.
fn node(header: &str, block: &str) -> Option<Node> {
    let open = block.split('>').next().unwrap_or("");
    let id = attr(open, "id").filter(|i| !i.is_empty() && i.chars().count() <= LONGEST && !i.chars().any(char::is_control))?;
    let art = tag_raw(block, "upnp:albumArtURI").map(|a| decode(a).trim().to_string()).filter(|a| !a.is_empty() && a.len() <= LONGEST_URL && !a.chars().any(char::is_control));
    if block.starts_with("<container") {
        let kind = kind_of(block, &id);
        return Some(Node::Folder(Folder { title: title_of(block), kind, count: attr(open, "childCount").and_then(|c| c.trim().parse().ok()), art, id }));
    }
    let class = tag_raw(block, "upnp:class").map(decode).unwrap_or_default();
    if !(class.is_empty() || class == "object.item" || class.starts_with("object.item.audioItem")) || block.len() > LONGEST_BLOCK {
        return None;
    }
    let uri = res(block).filter(|u| u.len() <= LONGEST_URL && !u.chars().any(char::is_control))?;
    let res_open = block.find("<res ").map(|i| &block[i..i + block[i..].find('>').unwrap_or(0)]).unwrap_or("");
    let text = |name: &str| tag_raw(block, name).map(|t| clean_text(&decode(t)).chars().take(LONGEST).collect::<String>()).unwrap_or_default();
    let artist = Some(text("dc:creator")).filter(|a| !a.is_empty()).unwrap_or_else(|| text("upnp:artist"));
    Some(Node::Track(Track {
        title: title_of(block),
        artist,
        album: text("upnp:album"),
        number: Some(text("upnp:originalTrackNumber")).and_then(|n| n.parse().ok()),
        duration: attr(res_open, "duration").and_then(|d| parse_clock(&d)),
        protocol: attr(res_open, "protocolInfo").unwrap_or_default().chars().take(LONGEST).collect(),
        // the speaker's own description of the song, whole: it wants it back as it wrote it
        meta: format!("{header}{block}</DIDL-Lite>"),
        uri,
        art,
        id,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NS: &str = "xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\" xmlns:r=\"urn:schemas-rinconnetworks-com:metadata-1-0/\" xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\"";

    /// A Browse answer the way the speaker writes it: the DIDL-Lite document escaped inside the SOAP body.
    fn answer(items: &str, returned: usize, total: usize) -> String {
        let didl = format!("<DIDL-Lite {NS}>{items}</DIDL-Lite>");
        let escaped = didl.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
        format!("<u:BrowseResponse><Result>{escaped}</Result><NumberReturned>{returned}</NumberReturned><TotalMatches>{total}</TotalMatches><UpdateID>7</UpdateID></u:BrowseResponse>")
    }

    const ALBUM: &str = "<container id=\"A:ALBUM/Abbey%20Road\" parentID=\"A:ALBUM\" restricted=\"true\" childCount=\"17\"><dc:title>Abbey Road</dc:title><upnp:class>object.container.album.musicAlbum</upnp:class><res protocolInfo=\"x-rincon-playlist:*:*:*\">x-rincon-playlist:RINCON_000E58AB01400#A:ALBUM/Abbey%20Road</res><upnp:albumArtURI>/getaa?u=x-file-cifs%3a%2f%2fnas%2fmusic%2f01.mp3&amp;v=1</upnp:albumArtURI></container>";
    const SONG: &str = "<item id=\"S://nas/music/Beatles/Abbey%20Road/01.mp3\" parentID=\"A:ALBUM/Abbey%20Road\" restricted=\"true\"><res protocolInfo=\"x-file-cifs:*:audio/mpeg:*\" duration=\"0:04:19\">x-file-cifs://nas/music/Beatles/Abbey%20Road/01.mp3</res><dc:title>Come Together</dc:title><upnp:class>object.item.audioItem.musicTrack</upnp:class><dc:creator>The Beatles</dc:creator><upnp:album>Abbey Road</upnp:album><upnp:originalTrackNumber>1</upnp:originalTrackNumber></item>";

    #[test]
    fn an_album_and_a_song_are_read_the_way_the_speaker_writes_them() {
        let l = listing(&answer(&format!("{ALBUM}{SONG}"), 2, 2), 100).unwrap();
        assert_eq!((l.returned, l.total, l.skipped, l.nodes.len()), (2, 2, 0, 2));
        let Node::Folder(f) = &l.nodes[0] else { panic!("an album is a folder") };
        assert_eq!((f.id.as_str(), f.title.as_str(), f.kind, f.count), ("A:ALBUM/Abbey%20Road", "Abbey Road", FolderKind::Album, Some(17)));
        assert_eq!(f.art.as_deref(), Some("/getaa?u=x-file-cifs%3a%2f%2fnas%2fmusic%2f01.mp3&v=1"), "the entity is read once");
        let Node::Track(t) = &l.nodes[1] else { panic!("a song is a track") };
        assert_eq!((t.title.as_str(), t.artist.as_str(), t.album.as_str(), t.number), ("Come Together", "The Beatles", "Abbey Road", Some(1)));
        assert_eq!(t.uri, "x-file-cifs://nas/music/Beatles/Abbey%20Road/01.mp3");
        assert_eq!(t.duration.map(|d| d.as_secs()), Some(259));
        assert_eq!(t.protocol, "x-file-cifs:*:audio/mpeg:*");
        assert!(t.meta.starts_with("<DIDL-Lite ") && t.meta.contains(SONG) && t.meta.ends_with("</DIDL-Lite>"), "{}", t.meta);
    }

    #[test]
    fn things_that_are_not_songs_or_folders_are_counted_and_left_out() {
        let video = "<item id=\"V1\"><res protocolInfo=\"x-file-cifs:*:video/mp4:*\">x-file-cifs://nas/a.mp4</res><dc:title>Film</dc:title><upnp:class>object.item.videoItem</upnp:class></item>";
        let no_address = "<item id=\"N1\"><dc:title>No address</dc:title><upnp:class>object.item.audioItem.musicTrack</upnp:class></item>";
        let no_id = "<item><res protocolInfo=\"x:*:audio/mpeg:*\">x-file-cifs://nas/b.mp3</res><dc:title>No id</dc:title></item>";
        let l = listing(&answer(&format!("{video}{no_address}{no_id}{SONG}"), 4, 4), 100).unwrap();
        assert_eq!((l.nodes.len(), l.skipped, l.returned), (1, 3, 4));
    }

    #[test]
    fn titles_are_data_empty_long_odd_or_xml() {
        let empty = "<container id=\"A:ARTIST/x\"><dc:title></dc:title><upnp:class>object.container.person.musicArtist</upnp:class></container>";
        let long = format!("<container id=\"A:ARTIST/y\"><dc:title>{}</dc:title></container>", "n".repeat(5000));
        let odd = "<container id=\"A:ARTIST/z\"><dc:title>&lt;b&gt;Bold&lt;/b&gt; &amp; \u{202e}evil\u{7}\u{200b}</dc:title></container>";
        let l = listing(&answer(&format!("{empty}{long}{odd}"), 3, 3), 100).unwrap();
        let titles: Vec<&str> = l.nodes.iter().map(|n| n.title()).collect();
        assert_eq!(titles[0], msg!("server-no-name"), "an empty title says so");
        assert_eq!(titles[1].chars().count(), LONGEST, "a very long one is cut");
        assert_eq!(titles[2], "<b>Bold</b> & evil", "XML in a title is text, and hidden marks are gone");
    }

    #[test]
    fn an_id_that_is_too_long_or_has_control_characters_is_left_out() {
        let long = format!("<container id=\"A:ARTIST/{}\"><dc:title>x</dc:title></container>", "a".repeat(LONGEST + 1));
        let ctl = "<container id=\"A:ARTIST/a\u{7}b\"><dc:title>x</dc:title></container>";
        let l = listing(&answer(&format!("{long}{ctl}{ALBUM}"), 3, 3), 100).unwrap();
        assert_eq!((l.nodes.len(), l.skipped), (1, 2));
    }

    #[test]
    fn a_speaker_that_sends_more_than_asked_is_cut_short() {
        let l = listing(&answer(&format!("{ALBUM}{ALBUM}{ALBUM}"), 3, 3), 2).unwrap();
        assert_eq!((l.nodes.len(), l.returned), (2, 2));
    }

    #[test]
    fn an_answer_without_a_result_is_an_error_and_without_counts_the_total_is_zero() {
        assert!(listing("<u:BrowseResponse></u:BrowseResponse>", 10).is_err());
        let body = "<Result>&lt;DIDL-Lite&gt;&lt;/DIDL-Lite&gt;</Result>";
        let l = listing(body, 10).unwrap();
        assert_eq!((l.nodes.len(), l.total, l.returned), (0, 0, 0));
    }

    #[test]
    fn a_folder_without_a_class_is_a_kind_by_where_it_sits() {
        let genre = "<container id=\"A:GENRE/Rock\"><dc:title>Rock</dc:title></container>";
        let l = listing(&answer(genre, 1, 1), 10).unwrap();
        assert!(matches!(&l.nodes[0], Node::Folder(f) if f.kind == FolderKind::Genre));
    }

    #[test]
    fn the_speakers_own_library_is_a_server_with_its_own_kind_of_id() {
        let p = Player::new("192.0.2.10", "RINCON_AB01400", "Kitchen");
        let s = server_of(&p);
        assert_eq!((s.name.as_str(), s.address.as_str(), s.id.as_str()), ("Sonos library on Kitchen", "192.0.2.10", "sonos-library:RINCON_AB01400"));
        assert!(speakerlib::is_speakers(&s.id));
        let lib = UpnpSpeakerLibrary::new(p);
        let top = lib.browse("0", 0, 100).unwrap();
        assert_eq!((top.nodes.len(), top.total), (7, 7), "the top needs no question to the speaker");
    }

    #[test]
    fn the_groups_are_too_much_to_queue_as_one_and_say_what_to_do() {
        let lib = UpnpSpeakerLibrary::new(Player::new("192.0.2.10", "RINCON_AB01400", "Kitchen"));
        for id in ["0", "A:ALBUM", "A:TRACKS"] {
            let e = lib.whole(id).unwrap_err().to_string();
            assert!(e.contains("far too much") && e.contains(&format!("sonostune library {}", crate::app::regroup::shell_word("Sonos library on Kitchen"))) && !e.contains("A:"), "{id}: {e}");
        }
        let e = lib.whole("A:ALBUM:abbey").unwrap_err().to_string();
        assert!(e.contains("far too many") && e.contains("\"abbey\"") && !e.contains("A:ALBUM"), "{e}");
    }
}
