//! Playing from a music server on the home network (a NAS, Plex, Jellyfin, minidlna):
//! find the servers, browse their folders, and put an album or a song on the speaker.
//!
//! The server keeps the music and the speaker fetches each song from it by itself, so
//! sonostune can be closed once the songs are in the speaker's queue. Nothing here signs in
//! anywhere: a server that asks for a password isn't one we can read.

use super::ports::{MediaServer, QueueSpeaker, SaidNo, Servers};
use super::queue::{self, Mode, Replacing};
use crate::domain::library::pick_by;
use crate::domain::musicserver::{self, elsewhere_note, Node, Server, Track};
use crate::domain::now::clean_text;
use crate::domain::Media;
use crate::R;
use std::time::{Duration, Instant};

/// What to say when no server answers.
pub const NO_SERVER: &str = "No music server found on this network. If you have a NAS or a media server app, turn on media sharing in its settings (it may be called DLNA, UPnP or media server). Make sure it is on the same network as this computer, then try again.";

/// How many things to ask for at a time.
const PAGE: usize = 100;
/// The most things we read in one folder (a sanity limit).
const MOST: usize = 2000;
/// The most songs one command puts on the speaker (its queue holds 1000).
pub const MOST_SONGS: usize = 500;
/// How many folders deep we look for songs below an artist or a folder.
const DEPTH: usize = 3;
/// How many folders we open to collect the songs of one.
const MOST_FOLDERS: usize = 100;

/// Every music server that answers, by name. None found is an error that says what to do.
pub fn servers(finder: &dyn Servers) -> R<Vec<Server>> {
    let list = finder.find().map_err(|e| format!("Couldn't look for music servers: {e}. Check this computer is on your network, then try again."))?;
    if list.is_empty() {
        return Err(NO_SERVER.into());
    }
    Ok(list)
}

/// Pick a server by its number in the list (starting at 1) or by its name.
pub fn pick_server<'a>(list: &'a [Server], query: &str) -> Result<&'a Server, String> {
    pick_by(list, |s| &s.name, "server", query, NO_SERVER.into(), "Run sonostune library to see the list.".into())
}

/// A server that can't be answered: said no (kept as it is) or not reachable (told what to do).
fn failed(server: &Server, e: Box<dyn std::error::Error + Send + Sync>) -> Box<dyn std::error::Error + Send + Sync> {
    if e.downcast_ref::<SaidNo>().is_some() {
        return e;
    }
    format!("Couldn't reach {}: {e}. Check it is on and on the same network, then try again.", clean_text(&server.name)).into()
}

/// Everything in one folder.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Children {
    pub nodes: Vec<Node>,
    /// How many the server says there are (at least as many as we have).
    pub total: usize,
    /// Things that aren't songs we can play (video, pictures).
    pub skipped: usize,
    /// Songs left out because the server gave their addresses on another machine than its own.
    pub elsewhere: usize,
    /// The server has more than we read.
    pub truncated: bool,
}

/// Everything in folder `id` ("0" is the top), a page at a time, in the server's own order.
pub fn children(ms: &dyn MediaServer, id: &str) -> R<Children> {
    children_until(ms, id, None)
}

/// The most time collecting the songs of one folder may take (many folders and pages, on a slow NAS).
const WALK_LIMIT: Duration = Duration::from_secs(60);

fn took_too_long(ms: &dyn MediaServer) -> Box<dyn std::error::Error + Send + Sync> {
    format!("Reading the songs from {} took too long. Pick a smaller folder, such as one album, then try again.", clean_text(&ms.server().name)).into()
}

/// `children`, giving up with a sentence once `until` has passed (checked before each page).
fn children_until(ms: &dyn MediaServer, id: &str, until: Option<Instant>) -> R<Children> {
    let mut out = Children::default();
    let mut start = 0;
    let mut first: Option<String> = None;
    loop {
        if until.is_some_and(|u| Instant::now() >= u) {
            return Err(took_too_long(ms));
        }
        let page = ms.browse(id, start, PAGE).map_err(|e| failed(ms.server(), e))?;
        // a server that ignores where the page starts would hand us the same page again and again
        let now = page.nodes.first().map(|n| n.id().to_string());
        if start > 0 && now.is_some() && now == first {
            break;
        }
        first = now;
        out.skipped += page.skipped;
        out.elsewhere += page.elsewhere;
        out.nodes.extend(page.nodes);
        out.total = out.total.max(page.total);
        // the server's own count says where the next page starts: some may have been left out
        start += page.returned;
        // a total of 0 with songs in the answer means the server doesn't say: ask until it runs out
        if page.returned == 0 || (page.total > 0 && start >= page.total) {
            break;
        }
        if start >= MOST {
            out.truncated = true;
            break;
        }
    }
    out.total = out.total.max(out.nodes.len());
    Ok(out)
}

/// Where a path from the top of a server leads.
#[derive(Debug, PartialEq, Eq)]
pub enum Target {
    Folder { id: String, title: String },
    Track(Track),
}

/// Follow a path of names or numbers from the top ("Music/Beatles/2" or "AC/DC/Back in Black"),
/// one folder at a time. An empty path is the top.
pub fn resolve(ms: &dyn MediaServer, path: &str) -> R<Target> {
    let (mut id, mut title) = ("0".to_string(), clean_text(&ms.server().name));
    let mut rest = path.trim().trim_matches('/');
    while !rest.is_empty() {
        let kids = children(ms, &id)?;
        let (i, after) = musicserver::step(&kids.nodes, rest).map_err(|e| format!("In {title}: {e}"))?;
        match kids.nodes[i].clone() {
            Node::Folder(f) => {
                (id, title, rest) = (f.id, clean_text(&f.title), after);
            }
            Node::Track(t) => {
                if !after.is_empty() {
                    return Err(format!("\"{}\" is a song, so there is nothing inside it. Leave off \"{after}\".", clean_text(&t.title)).into());
                }
                return Ok(Target::Track(t));
            }
        }
    }
    Ok(Target::Folder { id, title })
}

/// What a look at a server shows: a folder and what is in it, or one song.
#[derive(Debug, PartialEq, Eq)]
pub enum View {
    Folder { id: String, title: String, children: Children },
    Song(Track),
}

/// Look where a path (or a folder id) leads.
pub fn look(ms: &dyn MediaServer, path: Option<&str>, id: Option<&str>) -> R<View> {
    let target = match id {
        Some(id) => Target::Folder { id: id.to_string(), title: id.to_string() },
        None => resolve(ms, path.unwrap_or(""))?,
    };
    Ok(match target {
        Target::Track(t) => View::Song(t),
        Target::Folder { id, title } => View::Folder { children: children(ms, &id)?, id, title },
    })
}

/// The songs below a folder, in order, ready to play.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Songs {
    pub tracks: Vec<Track>,
    /// Things that were not songs the speaker can play.
    pub left_out: usize,
    /// Songs left out because the server gave their addresses on another machine than its own.
    pub elsewhere: usize,
    /// There were more songs than we take (or folders too deep): this is the first part.
    pub more: bool,
}

/// Every song in a folder: the songs in it in the server's order, and the folders in it
/// (an artist's albums) opened where they stand in that order, a few levels down.
pub fn songs(ms: &dyn MediaServer, folder: &str) -> R<Songs> {
    songs_within(ms, folder, WALK_LIMIT)
}

/// `songs` in no more than `limit`: a walk that takes longer is an error, not half an album.
pub fn songs_within(ms: &dyn MediaServer, folder: &str, limit: Duration) -> R<Songs> {
    let mut out = Songs::default();
    let mut opened = 0;
    walk(ms, folder, 0, &mut out, &mut opened, Instant::now() + limit)?;
    Ok(out)
}

fn walk(ms: &dyn MediaServer, id: &str, depth: usize, out: &mut Songs, opened: &mut usize, until: Instant) -> R<()> {
    let kids = children_until(ms, id, Some(until))?;
    out.left_out += kids.skipped;
    out.elsewhere += kids.elsewhere;
    out.more |= kids.truncated;
    for n in kids.nodes {
        if out.tracks.len() >= MOST_SONGS {
            out.more = true;
            return Ok(());
        }
        match n {
            Node::Track(t) => out.tracks.push(t),
            Node::Folder(f) if depth < DEPTH && *opened < MOST_FOLDERS => {
                *opened += 1;
                walk(ms, &f.id, depth + 1, out, opened, until)?;
            }
            Node::Folder(_) => out.more = true,
        }
    }
    Ok(())
}

/// What a person picked, ready to start.
#[derive(Debug, PartialEq, Eq)]
pub struct Playable {
    pub title: String,
    pub tracks: Vec<Track>,
    /// A single song, picked by name: playing it doesn't touch the queue.
    pub one: bool,
    pub left_out: usize,
    pub more: bool,
    /// The server it comes from.
    pub from: String,
    /// What to say when songs were left out for their addresses (see `elsewhere_note`).
    pub elsewhere: Option<String>,
}

pub fn prepare(ms: &dyn MediaServer, target: Target) -> R<Playable> {
    let from = clean_text(&ms.server().name);
    match target {
        Target::Track(t) => Ok(Playable { title: clean_text(&t.title), tracks: vec![t], one: true, left_out: 0, more: false, from, elsewhere: None }),
        Target::Folder { id, title } => {
            let s = songs(ms, &id)?;
            let elsewhere = (s.elsewhere > 0).then(|| elsewhere_note(s.elsewhere, ms.server()));
            if s.tracks.is_empty() {
                let why = elsewhere.map(|e| format!(" {e}")).unwrap_or_default();
                return Err(format!("There are no songs in \"{title}\" that the speaker can play.{why} Pick another folder: run sonostune library to look around.").into());
            }
            Ok(Playable { title, tracks: s.tracks, one: false, left_out: s.left_out, more: s.more, from, elsewhere })
        }
    }
}

/// What `start` did.
#[derive(Debug, PartialEq, Eq)]
pub enum Started {
    Done(Done),
    /// Nothing was changed: playing this would replace the songs in the queue, so ask first
    /// (`Replacing::question` has the words).
    Replaces(Replacing),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Done {
    pub room: String,
    pub title: String,
    pub tracks: usize,
    pub mode: Mode,
    /// One song, pointed at directly: the queue wasn't used.
    pub direct: bool,
    pub left_out: usize,
    pub more: bool,
    pub from: String,
    pub elsewhere: Option<String>,
}

impl Done {
    /// What was done, for a person.
    pub fn words(&self) -> String {
        let n = format!("{} {}", self.tracks, if self.tracks == 1 { "song" } else { "songs" });
        let mut s = match (self.direct, self.mode) {
            (true, _) => format!("Playing {} in {}.", clean_text(&self.title), self.room),
            (false, Mode::Replace) => format!("Put {n} from \"{}\" in the queue in {} and started it.", clean_text(&self.title), self.room),
            (false, Mode::Add) => format!("Added {n} from \"{}\" to the end of the queue in {}. What was playing carries on.", clean_text(&self.title), self.room),
        };
        if self.left_out > 0 {
            s += &format!(" Left out: {} {} the speaker can't play (video or pictures).", self.left_out, if self.left_out == 1 { "thing" } else { "things" });
        }
        if let Some(e) = &self.elsewhere {
            s += &format!(" {e}");
        }
        if self.more {
            s += &format!(" That is the first {MOST_SONGS} songs: there are more than the speaker's queue should hold.");
        }
        s
    }
}

fn media(t: &Track) -> Media {
    Media { uri: t.uri.clone(), meta: t.meta.clone() }
}

fn sentence<E: std::fmt::Display + ?Sized>(e: &E) -> String {
    let t = e.to_string();
    if t.ends_with('.') { t } else { format!("{t}.") }
}

/// Start `what` on the speaker. `Mode::Replace` plays it now: a folder empties the queue, fills it and plays
/// from the first song (unless `agreed`, that asks first when the queue holds songs, and then changes nothing);
/// one song is pointed at directly. `Mode::Add` puts the songs at the end of the queue and leaves what plays alone.
/// The caller picked the room that leads its group (see `leader::lead`).
pub fn start(sp: &dyn QueueSpeaker, what: &Playable, mode: Mode, agreed: bool) -> R<Started> {
    let room = sp.player().room.clone();
    let name = clean_text(&what.title);
    let done = |direct| Done { room: room.clone(), title: what.title.clone(), tracks: what.tracks.len(), mode, direct, left_out: what.left_out, more: what.more, from: what.from.clone(), elsewhere: what.elsewhere.clone() };
    if what.one && mode == Mode::Replace {
        // an answer of no from the speaker: the usual advice (sign in to a music service) doesn't fit a music server
        sp.play_media(&media(&what.tracks[0])).map_err(|e| -> Box<dyn std::error::Error + Send + Sync> {
            if e.downcast_ref::<SaidNo>().is_some() { format!("The speaker wouldn't play \"{name}\" from {}. Check that {} is on and that the speaker can reach it, then try again.", what.from, what.from).into() } else { e }
        })?;
        return Ok(Started::Done(done(true)));
    }
    if let Some(replacing) = queue::prepare(sp, mode, agreed)? {
        return Ok(Started::Replaces(replacing));
    }
    let items: Vec<Media> = what.tracks.iter().map(media).collect();
    if mode == Mode::Replace {
        sp.clear_queue().map_err(|e| format!("Couldn't empty the queue in {room}: {e}"))?;
    }
    sp.add_media_to_queue(&items).map_err(|e| match mode {
        Mode::Replace => format!("The queue in {room} was emptied, but \"{name}\" didn't all go in: {} Play it again to fill the queue.", sentence(&*e)),
        Mode::Add => format!("Not every song of \"{name}\" went into the queue in {room}: {} Some may have been added, so check the queue in the Sonos app.", sentence(&*e)),
    })?;
    if mode == Mode::Replace {
        sp.play_queue().map_err(|e| format!("\"{name}\" is in the queue in {room}, but it wouldn't start: {} Check the speaker is on, then play it again.", sentence(&*e)))?;
    }
    Ok(Started::Done(done(false)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeMediaServer, FakeServers, FakeSpeaker};
    use crate::app::ports::Speaker;
    use crate::domain::musicserver::{Folder, FolderKind};
    use std::sync::Arc;

    fn folder(id: &str, title: &str, kind: FolderKind) -> Node {
        Node::Folder(Folder { id: id.into(), title: title.into(), kind, count: None })
    }

    fn song(id: &str, title: &str) -> Node {
        Node::Track(Track { id: id.into(), title: title.into(), uri: format!("http://192.0.2.50:8200/{id}.flac"), protocol: "http-get:*:audio/flac:*".into(), meta: format!("<DIDL-Lite>{id}</DIDL-Lite>"), ..Default::default() })
    }

    fn album(n: usize) -> Vec<Node> {
        (1..=n).map(|i| song(&format!("t{i}"), &format!("Track {i}"))).collect()
    }

    /// A server with: Music > Beatles > Abbey Road (40 songs), Music > AC/DC > (Back in Black: 3 songs), a loose song and a folder with nothing.
    fn nas() -> FakeMediaServer {
        let s = FakeMediaServer::new("Synology");
        s.put("0", vec![folder("music", "Music", FolderKind::Folder), song("loose", "Loose song"), folder("empty", "Empty", FolderKind::Folder)]);
        s.put("music", vec![folder("beatles", "Beatles", FolderKind::Artist), folder("acdc", "AC/DC", FolderKind::Artist)]);
        s.put("beatles", vec![folder("abbey", "Abbey Road", FolderKind::Album)]);
        s.put("abbey", album(40));
        s.put("acdc", vec![folder("bib", "Back in Black", FolderKind::Album)]);
        s.put("bib", vec![song("b1", "Hells Bells"), song("b2", "Shoot to Thrill"), song("b3", "What Do You Do for Money Honey")]);
        s
    }

    fn uris(sp: &FakeSpeaker) -> Vec<String> {
        sp.queued_items().into_iter().map(|m| m.uri).collect()
    }

    #[test]
    fn no_server_says_what_to_turn_on_and_a_search_that_fails_says_what_to_check() {
        let none = FakeServers::default();
        let e = servers(&none).unwrap_err().to_string();
        assert!(e.contains("turn on media sharing") && e.contains("NAS") && e.contains("try again"), "{e}");
        let broken = FakeServers { fail: true, ..Default::default() };
        let e = servers(&broken).unwrap_err().to_string();
        assert!(e.contains("Couldn't look") && e.contains("try again"), "{e}");
    }

    #[test]
    fn a_server_is_picked_by_number_or_name() {
        let net = FakeServers { list: vec![Arc::new(FakeMediaServer::new("Synology")), Arc::new(FakeMediaServer::new("Plex at home"))], ..Default::default() };
        let l = servers(&net).unwrap();
        assert_eq!(pick_server(&l, "2").unwrap().name, "Plex at home");
        assert_eq!(pick_server(&l, "syno").unwrap().name, "Synology");
        let e = pick_server(&l, "nope").unwrap_err();
        assert!(e.contains("sonostune library"), "{e}");
    }

    #[test]
    fn every_page_is_read_in_order_until_the_servers_count_is_reached() {
        let s = FakeMediaServer::new("S");
        s.put("0", album(25));
        s.list_at_most(7);
        let c = children(&s, "0").unwrap();
        assert_eq!(c.nodes.iter().map(|n| n.title().to_string()).collect::<Vec<_>>(), (1..=25).map(|i| format!("Track {i}")).collect::<Vec<_>>());
        assert_eq!(s.asked().iter().map(|a| a.1).collect::<Vec<_>>(), [0, 7, 14, 21], "each page starts where the last one ended");
        assert!(!c.truncated);
        assert_eq!(c.total, 25);
    }

    #[test]
    fn a_server_that_does_not_know_its_total_is_read_until_it_runs_out() {
        let s = FakeMediaServer::new("S");
        s.put("0", album(250));
        s.say_no_total();
        s.list_at_most(100);
        let c = children(&s, "0").unwrap();
        assert_eq!(c.nodes.len(), 250);
        assert_eq!(c.total, 250);
    }

    #[test]
    fn a_huge_folder_is_cut_at_the_cap_and_says_so() {
        let s = FakeMediaServer::new("S");
        s.put("0", album(2600));
        let c = children(&s, "0").unwrap();
        assert_eq!(c.nodes.len(), MOST);
        assert!(c.truncated);
        assert_eq!(c.total, 2600);
        assert!(s.asked().len() <= MOST / PAGE);
    }

    #[test]
    fn a_server_that_ignores_where_the_page_starts_does_not_loop_or_repeat() {
        let s = FakeMediaServer::new("S");
        s.put("0", album(250));
        s.ignore_start();
        s.list_at_most(100);
        let c = children(&s, "0").unwrap();
        assert_eq!(c.nodes.len(), 100, "the repeated page is dropped");
        assert_eq!(s.asked().len(), 2);
    }

    #[test]
    fn an_empty_folder_is_empty_and_a_page_of_nothing_ends_the_loop() {
        let s = FakeMediaServer::new("S");
        s.put("0", vec![]);
        let c = children(&s, "0").unwrap();
        assert!(c.nodes.is_empty());
        assert_eq!(s.asked().len(), 1);
    }

    #[test]
    fn a_path_leads_by_names_numbers_and_names_with_a_slash() {
        let s = nas();
        assert_eq!(resolve(&s, "").unwrap(), Target::Folder { id: "0".into(), title: "Synology".into() });
        assert_eq!(resolve(&s, "/").unwrap(), Target::Folder { id: "0".into(), title: "Synology".into() });
        assert_eq!(resolve(&s, "music/beatles/abbey").unwrap(), Target::Folder { id: "abbey".into(), title: "Abbey Road".into() });
        assert_eq!(resolve(&s, "1/1/1/").unwrap(), Target::Folder { id: "abbey".into(), title: "Abbey Road".into() });
        assert_eq!(resolve(&s, "Music/AC/DC/Back in Black").unwrap(), Target::Folder { id: "bib".into(), title: "Back in Black".into() });
        assert!(matches!(resolve(&s, "Music/AC/DC/Back in Black/2").unwrap(), Target::Track(t) if t.title == "Shoot to Thrill"));
        assert!(matches!(resolve(&s, "loose").unwrap(), Target::Track(t) if t.id == "loose"));
    }

    #[test]
    fn a_path_that_leads_nowhere_says_where_it_stopped() {
        let s = nas();
        let e = resolve(&s, "Music/Metal").unwrap_err().to_string();
        assert!(e.contains("In Music") && e.contains("\"Metal\"") && e.contains("without that last part"), "{e}");
        let e = resolve(&s, "loose/more").unwrap_err().to_string();
        assert!(e.contains("is a song") && e.contains("Leave off \"more\""), "{e}");
        let e = resolve(&s, "Music/9").unwrap_err().to_string();
        assert!(e.contains("number 9") && e.contains("You have 2"), "{e}");
    }

    #[test]
    fn a_whole_album_comes_in_the_servers_order_across_pages() {
        let s = nas();
        s.list_at_most(7);
        let p = prepare(&s, resolve(&s, "Music/Beatles/Abbey Road").unwrap()).unwrap();
        assert_eq!(p.tracks.len(), 40);
        assert_eq!(p.tracks.iter().map(|t| t.id.clone()).collect::<Vec<_>>(), (1..=40).map(|i| format!("t{i}")).collect::<Vec<_>>());
        assert_eq!((p.one, p.left_out, p.more, p.title.as_str(), p.from.as_str()), (false, 0, false, "Abbey Road", "Synology"));
    }

    #[test]
    fn an_artist_opens_its_albums_where_they_stand_in_the_list() {
        let s = nas();
        s.put("beatles", vec![song("intro", "Intro"), folder("abbey", "Abbey Road", FolderKind::Album), song("outro", "Outro")]);
        let p = prepare(&s, resolve(&s, "Music/Beatles").unwrap()).unwrap();
        let ids: Vec<&str> = p.tracks.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids.first(), Some(&"intro"));
        assert_eq!(ids[1], "t1");
        assert_eq!(ids[40], "t40");
        assert_eq!(ids.last(), Some(&"outro"));
        assert_eq!(ids.len(), 42);
    }

    #[test]
    fn folders_that_nest_too_deep_or_hold_too_much_are_cut_and_say_so() {
        let s = FakeMediaServer::new("S");
        // a chain of folders that never ends
        s.put("0", vec![song("a", "A"), folder("f0", "f0", FolderKind::Folder)]);
        for i in 0..10 {
            s.put(&format!("f{i}"), vec![song(&format!("s{i}"), "S"), folder(&format!("f{}", i + 1), "next", FolderKind::Folder)]);
        }
        let p = prepare(&s, Target::Folder { id: "0".into(), title: "Top".into() }).unwrap();
        assert_eq!(p.tracks.len(), 1 + DEPTH, "the songs of the top and of {DEPTH} folders down");
        assert!(p.more);
        let big = FakeMediaServer::new("S");
        big.put("0", album(MOST_SONGS + 50));
        let p = prepare(&big, Target::Folder { id: "0".into(), title: "Big".into() }).unwrap();
        assert_eq!(p.tracks.len(), MOST_SONGS);
        assert!(p.more);
    }

    #[test]
    fn a_walk_that_takes_too_long_is_an_error_with_what_to_do_not_half_an_album() {
        let s = nas();
        let e = songs_within(&s, "abbey", Duration::ZERO).unwrap_err().to_string();
        assert!(e.contains("took too long") && e.contains("Synology") && e.contains("smaller folder") && e.contains("try again"), "{e}");
        assert!(s.asked().is_empty(), "no time, no question");
        assert_eq!(songs_within(&s, "abbey", Duration::from_secs(30)).unwrap().tracks.len(), 40);
    }

    #[test]
    fn songs_on_another_machine_are_explained_and_a_folder_of_only_those_says_so() {
        let s = nas();
        s.put("far", vec![]);
        s.put("0", vec![folder("far", "Far", FolderKind::Album)]);
        s.say_elsewhere("far", 2);
        let e = prepare(&s, resolve(&s, "Far").unwrap()).unwrap_err().to_string();
        assert!(e.contains("no songs in \"Far\"") && e.contains("2 songs were left out") && e.contains("another machine") && e.contains("192.0.2.50"), "{e}");
        s.put("mixed", vec![song("m1", "Here")]);
        s.put("0", vec![folder("mixed", "Mixed", FolderKind::Album)]);
        s.say_elsewhere("mixed", 1);
        let p = prepare(&s, resolve(&s, "Mixed").unwrap()).unwrap();
        let note = p.elsewhere.clone().unwrap();
        assert!(note.starts_with("1 song was left out") && note.contains("base address setting"), "{note}");
        let sp = FakeSpeaker::new();
        let Started::Done(d) = start(&sp, &p, Mode::Replace, true).unwrap() else { panic!() };
        assert!(d.words().contains(&note), "{}", d.words());
    }

    #[test]
    fn a_folder_with_no_songs_is_refused_with_what_to_do() {
        let s = nas();
        let e = prepare(&s, resolve(&s, "Empty").unwrap()).unwrap_err().to_string();
        assert!(e.contains("no songs in \"Empty\"") && e.contains("sonostune library"), "{e}");
    }

    #[test]
    fn a_server_that_is_gone_is_told_in_plain_words_and_one_that_says_no_is_left_as_it_is() {
        let s = nas();
        s.go_away();
        let e = children(&s, "0").unwrap_err().to_string();
        assert!(e.contains("Couldn't reach Synology") && e.contains("same network") && e.contains("try again"), "{e}");
        let s = nas();
        s.forget("music");
        let e = resolve(&s, "Music/Beatles").unwrap_err();
        assert!(e.downcast_ref::<SaidNo>().is_some() && e.to_string().contains("no longer has that folder"), "{e}");
    }

    #[test]
    fn playing_an_album_empties_the_queue_fills_it_in_order_and_plays_from_the_first_song() {
        let (s, sp) = (nas(), FakeSpeaker::new());
        let p = prepare(&s, resolve(&s, "Music/AC/DC/Back in Black").unwrap()).unwrap();
        let Started::Done(d) = start(&sp, &p, Mode::Replace, false).unwrap() else { panic!("an empty queue is not asked about") };
        assert_eq!(sp.queue_log(), ["clear", "add media 3", "play queue"]);
        assert_eq!(uris(&sp), ["http://192.0.2.50:8200/b1.flac", "http://192.0.2.50:8200/b2.flac", "http://192.0.2.50:8200/b3.flac"]);
        assert_eq!(sp.queued_items()[1].meta, "<DIDL-Lite>b2</DIDL-Lite>", "each song goes with its own description");
        assert_eq!(sp.media().unwrap().uri, sp.player().queue_uri());
        assert!(d.words().contains("Put 3 songs from \"Back in Black\" in the queue in") && d.words().contains("started it"), "{}", d.words());
    }

    #[test]
    fn replacing_a_queue_with_songs_asks_first_and_changes_nothing() {
        let (s, sp) = (nas(), FakeSpeaker::new());
        sp.fill_queue(4);
        let p = prepare(&s, resolve(&s, "Music/AC/DC/Back in Black").unwrap()).unwrap();
        let Started::Replaces(r) = start(&sp, &p, Mode::Replace, false).unwrap() else { panic!("must ask") };
        assert_eq!(r.tracks, 4);
        assert!(sp.queue_log().is_empty() && sp.queue().len() == 4);
        assert!(matches!(start(&sp, &p, Mode::Replace, true).unwrap(), Started::Done(_)));
        assert_eq!(sp.queue_log(), ["clear", "add media 3", "play queue"]);
    }

    #[test]
    fn adding_asks_nothing_and_leaves_what_plays_alone() {
        let (s, sp) = (nas(), FakeSpeaker::new());
        sp.fill_queue(4);
        let p = prepare(&s, resolve(&s, "Music/AC/DC/Back in Black").unwrap()).unwrap();
        let Started::Done(d) = start(&sp, &p, Mode::Add, false).unwrap() else { panic!() };
        assert_eq!(sp.queue_log(), ["add media 3"]);
        assert_eq!(sp.queue().len(), 7);
        assert_eq!(sp.media().unwrap().uri, sp.player().tv_uri(), "no source change, no play");
        assert!(d.words().contains("Added 3 songs") && d.words().contains("carries on"), "{}", d.words());
    }

    #[test]
    fn one_song_is_played_directly_and_added_to_the_queue_when_asked() {
        let (s, sp) = (nas(), FakeSpeaker::new());
        sp.fill_queue(4);
        let p = prepare(&s, resolve(&s, "loose").unwrap()).unwrap();
        assert!(p.one);
        let Started::Done(d) = start(&sp, &p, Mode::Replace, false).unwrap() else { panic!("a single song never asks") };
        assert!(d.direct && sp.queue_log().is_empty() && sp.queue().len() == 4, "the queue is left alone");
        assert_eq!(sp.media().unwrap().uri, "http://192.0.2.50:8200/loose.flac");
        assert!(d.words().starts_with("Playing Loose song in"), "{}", d.words());
        start(&sp, &p, Mode::Add, false).unwrap();
        assert_eq!(sp.queue_log(), ["add media 1"]);
    }

    #[test]
    fn one_song_the_speaker_refuses_is_not_blamed_on_a_music_service() {
        let (s, sp) = (nas(), FakeSpeaker::new());
        let p = prepare(&s, resolve(&s, "loose").unwrap()).unwrap();
        sp.refuse_queue(true);
        let e = start(&sp, &p, Mode::Replace, false).unwrap_err().to_string();
        assert!(!e.contains("signed in"), "{e}");
        assert!(e.contains("Synology") && e.contains("try again"), "{e}");
    }

    #[test]
    fn a_room_that_follows_another_is_refused_before_anything_changes() {
        let (s, sp) = (nas(), FakeSpeaker::new());
        sp.set_coordinator("RINCON_FAKE01400", "RINCON_OTHER");
        let p = prepare(&s, resolve(&s, "Music/AC/DC/Back in Black").unwrap()).unwrap();
        for mode in [Mode::Replace, Mode::Add] {
            let e = start(&sp, &p, mode, true).unwrap_err().to_string();
            assert!(e.contains("plays together") && e.contains("sonostune ungroup"), "{e}");
        }
        assert!(sp.queue_log().is_empty());
    }

    #[test]
    fn a_failure_after_the_queue_was_emptied_says_so_and_what_to_do() {
        let (s, sp) = (nas(), FakeSpeaker::new());
        let p = prepare(&s, resolve(&s, "Music/AC/DC/Back in Black").unwrap()).unwrap();
        sp.fail_add(true);
        let e = start(&sp, &p, Mode::Replace, true).unwrap_err().to_string();
        assert!(e.contains("was emptied") && e.contains("Play it again"), "{e}");
        let e = start(&sp, &p, Mode::Add, true).unwrap_err().to_string();
        assert!(e.contains("Some may have been added") && e.contains("Sonos app"), "{e}");
        sp.fail_add(false);
        sp.cut_buttons(true);
        let e = start(&sp, &p, Mode::Replace, true).unwrap_err().to_string();
        assert!(e.contains("wouldn't start") && e.contains("play it again"), "{e}");
    }

    #[test]
    fn what_was_left_out_and_cut_is_said() {
        let d = Done { room: "Kitchen".into(), title: "T".into(), tracks: 500, mode: Mode::Replace, direct: false, left_out: 2, more: true, from: "S".into(), elsewhere: Some("1 song was left out: X.".into()) };
        let w = d.words();
        assert!(w.contains("Left out: 2 things") && w.contains("first 500 songs") && w.contains("1 song was left out: X."), "{w}");
    }
}
