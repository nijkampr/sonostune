//! The music the speaker keeps for itself: Sonos favourites and Sonos
//! playlists. We only list them and hand them back to the speaker the way it
//! gave them to us; no account and no streaming service is involved.

use crate::i18n::{list_comma, msg};

/// What a favourite or playlist is, in a word a person knows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    Radio,
    Playlist,
    Album,
    Artist,
    Song,
    /// A music service's own list or something we can't name.
    #[default]
    Music,
}

impl Kind {
    /// The word for a person, in the language. `label` is the fixed English word (`--json` shows it).
    pub fn shown(self) -> String {
        match self {
            Kind::Radio => msg!("kind-radio"),
            Kind::Playlist => msg!("kind-playlist"),
            Kind::Album => msg!("kind-album"),
            Kind::Artist => msg!("kind-artist"),
            Kind::Song => msg!("kind-song"),
            Kind::Music => msg!("kind-music"),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Radio => "radio",
            Kind::Playlist => "playlist",
            Kind::Album => "album",
            Kind::Artist => "artist",
            Kind::Song => "song",
            Kind::Music => "music",
        }
    }
}

/// How the speaker wants an entry started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// Point the speaker at it and press play: a radio station, one song.
    Direct,
    /// Put it in the speaker's queue and play the queue: a playlist, an
    /// album, anything that holds more than one song.
    Queue,
}

/// One favourite or one Sonos playlist, as the speaker listed it. `Debug` leaves out the address and the description:
/// they can carry a music service's account details.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Entry {
    /// The speaker's own id, like FV:2/13.
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Where the picture is, as the speaker wrote it (often only a path).
    pub art: Option<String>,
    /// The service it comes from, when the speaker says ("TuneIn Radio", "Spotify").
    pub service: String,
    /// The address to play, exactly as listed.
    pub uri: String,
    /// What goes with the address, exactly as listed: a favourite's own
    /// description of what it points at, or a playlist's own entry.
    pub meta: String,
    pub kind: Kind,
}

impl std::fmt::Debug for Entry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Entry").field("id", &self.id).field("title", &self.title).field("kind", &self.kind).field("service", &self.service).finish_non_exhaustive()
    }
}

impl Entry {
    pub fn how(&self) -> How {
        how(&self.uri, self.kind)
    }

    /// Whether it can wait in the queue: a list, an album, or one song that is a file or a service's track. A radio station,
    /// a line-in, the TV and any other single stream can't: they play now or not at all.
    pub fn can_queue(&self) -> bool {
        if self.how() == How::Queue {
            return true;
        }
        let uri = self.uri.trim().to_ascii_lowercase();
        let one_stream = STREAMS.iter().any(|s| uri.starts_with(s)) || uri.starts_with("x-rincon-stream:") || uri.starts_with("x-sonos-htastream:") || uri.starts_with("x-rincon:") || uri.starts_with("x-sonos-vli:");
        self.kind == Kind::Song && !one_stream
    }
}

/// One page of what the speaker listed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub entries: Vec<Entry>,
    /// How many entries the speaker put in this answer (some may not be playable and are left out of `entries`).
    pub returned: usize,
    /// How many there are in all.
    pub total: usize,
}

const STREAMS: [&str; 7] = ["x-sonosapi-stream:", "x-sonosapi-radio:", "x-sonosapi-hls:", "x-rincon-mp3radio:", "x-sonosapi-hls-static:", "aac:", "hls-radio:"];

/// What an address and the kind of thing it points at say it is.
/// `class` is the UPnP class of the thing itself (the favourite's inner one).
pub fn classify(uri: &str, class: &str) -> Kind {
    let uri = uri.trim().to_ascii_lowercase();
    let class = class.to_ascii_lowercase();
    if class.contains("audiobroadcast") || STREAMS.iter().any(|s| uri.starts_with(s)) {
        Kind::Radio
    } else if class.contains("playlistcontainer") || uri.contains("savedqueues.rsq") {
        Kind::Playlist
    } else if class.contains("musicalbum") {
        Kind::Album
    } else if class.contains("musicartist") {
        Kind::Artist
    } else if class.contains(".container") || uri.starts_with("x-rincon-cpcontainer:") || uri.starts_with("x-rincon-playlist:") {
        Kind::Music
    } else if class.contains("audioitem") || class.contains("musictrack") {
        Kind::Song
    } else {
        Kind::Music
    }
}

fn how(uri: &str, kind: Kind) -> How {
    let uri = uri.trim().to_ascii_lowercase();
    let container = uri.starts_with("x-rincon-cpcontainer:") || uri.starts_with("x-rincon-playlist:") || uri.contains("savedqueues.rsq");
    match kind {
        Kind::Playlist | Kind::Album | Kind::Artist => How::Queue,
        _ if container => How::Queue,
        _ => How::Direct,
    }
}

/// Pick one entry by its number in the list (starting at 1) or by its name.
/// A name matches in full first (ignoring capitals), then as part of a name;
/// it has to match exactly one. `noun` is "favourite" or "playlist", a key the messages choose their words by.
pub fn pick<'a>(list: &'a [Entry], noun: &str, query: &str) -> Result<&'a Entry, String> {
    pick_by(list, |e| &e.title, noun, query, msg!("pick-empty", noun = noun), msg!("library-see-list", command = format!("sonostune {noun}s")))
}

/// The same for any list of named things. `empty` is the sentence for an empty list and
/// `see` the one that says where to look at the list, added to the messages that need it.
pub fn pick_by<'a, T>(list: &'a [T], name: impl Fn(&T) -> &str, noun: &str, query: &str, empty: String, see: String) -> Result<&'a T, String> {
    pick_index(list, name, noun, query, empty, see).map(|i| &list[i])
}

/// Like `pick_by`, but says where in the list.
pub fn pick_index<T>(list: &[T], name: impl Fn(&T) -> &str, noun: &str, query: &str, empty: String, see: String) -> Result<usize, String> {
    let q = query.trim();
    if list.is_empty() {
        return Err(empty);
    }
    if let Ok(n) = q.parse::<usize>() {
        if (1..=list.len()).contains(&n) {
            return Ok(n - 1);
        }
        if !list.iter().any(|e| name(e).trim().eq_ignore_ascii_case(q)) {
            return Err(msg!("pick-no-number", noun = noun, number = (n as i64), count = (list.len() as i64), see = see));
        }
    }
    let low = q.to_lowercase();
    if low.is_empty() {
        return Err(msg!("pick-say-which", noun = noun, see = see));
    }
    let exact: Vec<usize> = (0..list.len()).filter(|&i| name(&list[i]).trim().to_lowercase() == low).collect();
    let found = if exact.is_empty() { (0..list.len()).filter(|&i| name(&list[i]).to_lowercase().contains(&low)).collect() } else { exact };
    match found.as_slice() {
        [] => Err(msg!("pick-none-called", noun = noun, query = q, see = see)),
        [i] => Ok(*i),
        many => {
            let names: Vec<String> = many.iter().take(6).map(|&i| format!("{}) {}", i + 1, name(&list[i]))).collect();
            Err(msg!("pick-several", noun = noun, query = q, names = list_comma(&names)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_never_shows_its_address_or_description_in_debug_text() {
        let e = Entry { title: "Radio".into(), uri: "x-sonosapi-stream:s1?sid=254&sn=SECRET1".into(), meta: "<desc id=\"cdudn\">SECRET2</desc>".into(), ..Default::default() };
        let text = format!("{e:?} {:#?}", vec![&e]);
        assert!(text.contains("Radio") && !text.contains("SECRET") && !text.contains("cdudn") && !text.contains("sid=254"), "{text}");
    }

    #[test]
    fn only_lists_and_single_songs_can_wait_in_the_queue() {
        let entry = |uri: &str, kind| Entry { uri: uri.into(), kind, ..Default::default() };
        assert!(entry("x-rincon-cpcontainer:1006206cspotify%3aplaylist%3a1?sid=9", Kind::Playlist).can_queue());
        assert!(entry("x-rincon-cpcontainer:1004206calbum", Kind::Album).can_queue());
        assert!(entry("file:///jffs/settings/savedqueues.rsq#5", Kind::Playlist).can_queue());
        assert!(entry("x-sonos-spotify:spotify%3atrack%3a1?sid=9", Kind::Song).can_queue());
        // one stream, or something that isn't music in a list
        assert!(!entry("x-sonosapi-stream:s1?sid=254", Kind::Radio).can_queue());
        assert!(!entry("x-sonosapi-stream:s1?sid=254", Kind::Song).can_queue(), "a stream called a song is still a stream");
        assert!(!entry("x-rincon-stream:RINCON_X01400", Kind::Song).can_queue(), "line-in");
        assert!(!entry("x-sonos-htastream:RINCON_X:spdif", Kind::Song).can_queue(), "the TV");
        assert!(!entry("x-rincon:RINCON_OTHER", Kind::Music).can_queue());
        assert!(!entry("something-we-dont-know:1", Kind::Music).can_queue(), "when we can't tell, we don't offer it");
    }

    fn e(title: &str) -> Entry {
        Entry { title: title.into(), ..Default::default() }
    }

    #[test]
    fn what_an_address_and_a_class_say_it_is() {
        assert_eq!(classify("x-sonosapi-stream:s6534?sid=254&flags=8224&sn=0", "object.item.audioItem.audioBroadcast"), Kind::Radio);
        assert_eq!(classify("x-sonosapi-radio:ST%3a123?sid=9", ""), Kind::Radio);
        assert_eq!(classify("x-rincon-cpcontainer:1006206cspotify%3aplaylist%3a37i9", "object.container.playlistContainer"), Kind::Playlist);
        assert_eq!(classify("x-rincon-cpcontainer:1004206cspotify%3aalbum%3a1", "object.container.album.musicAlbum"), Kind::Album);
        assert_eq!(classify("x-rincon-cpcontainer:1005206c", "object.container.person.musicArtist"), Kind::Artist);
        assert_eq!(classify("x-sonos-spotify:spotify%3atrack%3a1?sid=9", "object.item.audioItem.musicTrack"), Kind::Song);
        assert_eq!(classify("file:///jffs/settings/savedqueues.rsq#4", "object.container.playlistContainer"), Kind::Playlist);
        assert_eq!(classify("x-rincon-cpcontainer:1006206c", ""), Kind::Music, "a container with no class is still a list");
        assert_eq!(classify("", ""), Kind::Music);
    }

    #[test]
    fn lists_go_to_the_queue_and_single_things_play_directly() {
        let at = |uri: &str, kind| Entry { uri: uri.into(), kind, ..Default::default() }.how();
        assert_eq!(at("x-sonosapi-stream:s1", Kind::Radio), How::Direct);
        assert_eq!(at("x-sonos-spotify:spotify%3atrack%3a1", Kind::Song), How::Direct);
        assert_eq!(at("x-rincon-cpcontainer:10", Kind::Playlist), How::Queue);
        assert_eq!(at("x-rincon-cpcontainer:10", Kind::Music), How::Queue);
        assert_eq!(at("file:///jffs/settings/savedqueues.rsq#4", Kind::Playlist), How::Queue);
        assert_eq!(at("x-rincon-playlist:RINCON_X#A:3", Kind::Music), How::Queue);
        assert_eq!(at("x-rincon-cpcontainer:10", Kind::Album), How::Queue);
    }

    #[test]
    fn a_number_picks_from_the_list() {
        let l = [e("Radio 2"), e("Jazz"), e("Focus")];
        assert_eq!(pick(&l, "favourite", "1").unwrap().title, "Radio 2");
        assert_eq!(pick(&l, "favourite", " 3 ").unwrap().title, "Focus");
        let no = pick(&l, "favourite", "4").unwrap_err();
        assert!(no.contains("number 4") && no.contains("You have 3") && no.contains("sonostune favourites"), "{no}");
        assert!(pick(&l, "favourite", "0").unwrap_err().contains("number 0"));
    }

    #[test]
    fn a_name_matches_whole_first_then_in_part() {
        let l = [e("Jazz"), e("Jazz Classics"), e("Focus")];
        assert_eq!(pick(&l, "playlist", "jazz").unwrap().title, "Jazz", "the whole name wins over a longer one");
        assert_eq!(pick(&l, "playlist", "classic").unwrap().title, "Jazz Classics");
        assert_eq!(pick(&l, "playlist", "  FOCUS ").unwrap().title, "Focus");
    }

    #[test]
    fn a_name_that_fits_two_lists_them_and_a_missing_one_says_what_to_do() {
        let l = [e("Morning Jazz"), e("Evening Jazz"), e("Focus")];
        let two = pick(&l, "playlist", "jazz").unwrap_err();
        assert!(two.contains("1) Morning Jazz") && two.contains("2) Evening Jazz") && two.contains("number"), "{two}");
        let none = pick(&l, "playlist", "metal").unwrap_err();
        assert!(none.contains("\"metal\"") && none.contains("sonostune playlists"), "{none}");
        assert!(pick(&l, "playlist", "  ").unwrap_err().contains("number or its name"));
        assert!(pick(&[], "favourite", "1").unwrap_err().contains("Sonos app"));
    }

    #[test]
    fn a_title_that_is_a_number_can_still_be_asked_for_by_name() {
        let l = [e("1999"), e("Focus")];
        assert_eq!(pick(&l, "favourite", "1999").unwrap().title, "1999");
        assert_eq!(pick(&l, "favourite", "2").unwrap().title, "Focus");
    }
}
