//! A music server on the home network (a NAS, a media server app): what it
//! lists and what a person can pick from it. Pure data and rules, no network.
//! The server keeps the music; the speaker fetches each song from it itself.

use std::time::Duration;

use crate::i18n::msg;

/// A music server found on the network.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Server {
    /// The name its owner gave it ("Synology", "Living room NAS").
    pub name: String,
    /// Where it listens, always with a port: `192.168.1.5:8200`.
    pub address: String,
    /// Its unique name on the network, to tell two servers on one machine apart.
    pub id: String,
    /// The path it answers listing questions on.
    pub control: String,
    /// The version of the listing service it speaks, as it wrote it (for the questions we send).
    pub service: String,
}

/// What a folder holds, in a word a person knows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FolderKind {
    Album,
    Artist,
    Playlist,
    Genre,
    /// A composer (only a speaker's own library has them).
    Composer,
    #[default]
    Folder,
}

impl FolderKind {
    /// The word for a person, in the language. `label` is the fixed English word (`--json` shows it).
    pub fn shown(self) -> String {
        match self {
            FolderKind::Album => msg!("kind-album"),
            FolderKind::Artist => msg!("kind-artist"),
            FolderKind::Playlist => msg!("kind-playlist"),
            FolderKind::Genre => msg!("kind-genre"),
            FolderKind::Composer => msg!("kind-composer"),
            FolderKind::Folder => msg!("kind-folder"),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            FolderKind::Album => "album",
            FolderKind::Artist => "artist",
            FolderKind::Playlist => "playlist",
            FolderKind::Genre => "genre",
            FolderKind::Composer => "composer",
            FolderKind::Folder => "folder",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Folder {
    pub id: String,
    pub title: String,
    pub kind: FolderKind,
    /// How many things it holds, when the server says.
    pub count: Option<usize>,
    /// Where its picture is, as the server wrote it (often only a path on the speaker). Not safe to fetch as it is:
    /// `domain::now::art_url` and the art fetch decide what may be asked for.
    pub art: Option<String>,
}

/// One song on a server.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// The number on the album, when the server says.
    pub number: Option<u32>,
    pub duration: Option<Duration>,
    /// Where the speaker fetches it: an http address.
    pub uri: String,
    /// The kind of file, as the server wrote it (`http-get:*:audio/flac:*`).
    pub protocol: String,
    /// What the speaker is given with the address so it can show the names (a small XML document).
    pub meta: String,
    /// Where its picture is, as the server wrote it (see `Folder::art`).
    pub art: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    Folder(Folder),
    Track(Track),
}

impl Node {
    pub fn title(&self) -> &str {
        match self {
            Node::Folder(f) => &f.title,
            Node::Track(t) => &t.title,
        }
    }

    pub fn id(&self) -> &str {
        match self {
            Node::Folder(f) => &f.id,
            Node::Track(t) => &t.id,
        }
    }

    /// The word for a person, in the language.
    pub fn shown(&self) -> String {
        match self {
            Node::Folder(f) => f.kind.shown(),
            Node::Track(_) => msg!("kind-song"),
        }
    }

    /// "album", "song", ... the fixed English word (`--json` shows it).
    pub fn label(&self) -> &'static str {
        match self {
            Node::Folder(f) => f.kind.label(),
            Node::Track(_) => "song",
        }
    }
}

/// One page of what a server listed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    pub nodes: Vec<Node>,
    /// How many things the server put in this answer (some may be left out of `nodes`: video, pictures).
    pub returned: usize,
    /// How many there are in all.
    pub total: usize,
    /// How many of the returned things were left out because they aren't songs we can play.
    pub skipped: usize,
    /// How many songs were left out because the server gave their addresses on another machine than its own.
    pub elsewhere: usize,
}

/// A whole folder the server can hand to the speaker as one thing to queue (a speaker's own library does: the speaker
/// opens an album or an artist itself, so there is no limit on songs and no walk through the folders).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Whole {
    pub media: crate::domain::Media,
    /// The folder's name, for what we say about it.
    pub title: String,
}

/// How far a speaker's own music library is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Share {
    /// Nothing in the way (also what a server that is not a speaker's library always is).
    Ready,
    /// The speaker is still reading the shared folder, so the lists can be short.
    Updating,
    /// No library is set up, or it holds no songs.
    Missing,
}

impl Server {
    /// Its address without the port.
    pub fn host(&self) -> &str {
        self.address.rsplit_once(':').map_or(self.address.as_str(), |(h, _)| h)
    }
}

/// What to tell when songs were left out because the server gave their addresses on another machine.
pub fn elsewhere_note(n: usize, server: &Server) -> String {
    msg!("musicserver-elsewhere", count = (n as i64), server = server.name.as_str(), host = server.host())
}

/// The shortest text for a time: 3:21, or 1:02:03.
pub fn length(d: Duration) -> String {
    let s = d.as_secs();
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// Where in the tree a path leads: one step per name, numbers allowed.
/// Looks for the longest title first, so "AC/DC" is one step, and a name that is
/// a number ("1999") is a name before it is a place in the list.
/// Returns the index of the child and what is left of the path.
pub fn step<'a>(children: &[Node], rest: &'a str) -> Result<(usize, &'a str), String> {
    let low = rest.to_lowercase();
    let mut best: Option<(usize, usize)> = None;
    for (i, c) in children.iter().enumerate() {
        let t = c.title().trim().to_lowercase();
        if t.is_empty() {
            continue;
        }
        if (low == t || low.starts_with(&format!("{t}/"))) && best.is_none_or(|(_, l)| t.len() > l) {
            best = Some((i, t.len()));
        }
    }
    if let Some((i, _)) = best {
        // lowercasing can change a length: cut the original at the same number of characters
        let chars = children[i].title().trim().chars().count();
        let cut = rest.char_indices().nth(chars).map_or(rest.len(), |(b, _)| b);
        return Ok((i, rest[cut..].trim_start_matches('/')));
    }
    let (first, after) = rest.split_once('/').unwrap_or((rest, ""));
    let i = super::library::pick_index(children, Node::title, "item", first, msg!("pick-empty-here"), msg!("pick-see-back"))?;
    Ok((i, after))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(title: &str) -> Node {
        Node::Folder(Folder { id: format!("id-{title}"), title: title.into(), ..Default::default() })
    }

    #[test]
    fn a_name_with_a_slash_is_one_step() {
        let l = [folder("AC"), folder("AC/DC"), folder("Abba")];
        assert_eq!(step(&l, "AC/DC/Back in Black").unwrap(), (1, "Back in Black"));
        assert_eq!(step(&l, "ac/dc").unwrap(), (1, ""));
        assert_eq!(step(&l, "AC/Other").unwrap(), (0, "Other"));
    }

    #[test]
    fn a_number_or_a_part_of_a_name_picks_one() {
        let l = [folder("Jazz"), folder("Rock"), folder("1999")];
        assert_eq!(step(&l, "2/x").unwrap(), (1, "x"));
        assert_eq!(step(&l, "roc").unwrap(), (1, ""));
        assert_eq!(step(&l, "1999").unwrap(), (2, ""), "a name that is a number is a name first");
        assert_eq!(step(&l, "1").unwrap(), (0, ""));
    }

    #[test]
    fn a_name_that_fits_nothing_or_two_says_what_to_do() {
        let l = [folder("Morning Jazz"), folder("Evening Jazz")];
        assert!(step(&l, "jazz").unwrap_err().contains("More than one"));
        assert!(step(&l, "metal").unwrap_err().contains("\"metal\""));
        assert!(step(&[], "x").unwrap_err().contains("nothing here"));
        assert!(step(&l, "9").unwrap_err().contains("number 9"));
    }

    #[test]
    fn songs_on_another_machine_are_explained_with_what_to_do() {
        let s = Server { name: "Jellyfin".into(), address: "192.168.1.5:8096".into(), ..Default::default() };
        let one = elsewhere_note(1, &s);
        assert!(one.starts_with("1 song was left out") && one.contains("another machine") && one.contains("base address setting") && one.contains("192.168.1.5"), "{one}");
        assert!(elsewhere_note(4, &s).starts_with("4 songs were left out"));
        assert_eq!(s.host(), "192.168.1.5");
    }

    #[test]
    fn a_length_reads_like_a_clock() {
        assert_eq!(length(Duration::from_secs(201)), "3:21");
        assert_eq!(length(Duration::from_secs(3723)), "1:02:03");
        assert_eq!(length(Duration::from_secs(5)), "0:05");
    }
}
