//! Music servers on the network (a NAS, Plex, Jellyfin, minidlna: anything that shares
//! music the way a media server does). An SSDP search finds them, the device's own
//! description gives its name and where to ask, and Browse lists folders and songs.
//!
//! Everything a server sends is treated as untrusted: pages and lists have a size cap, a
//! name is cut short and cleaned, an address must be plain http(s), and the description we
//! hand the speaker is built here from the fields we read, never copied from the server.

use std::collections::HashMap;
use std::net::{IpAddr, ToSocketAddrs};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::discovery::{msearch, Answer};
use super::http::{endpoint, get, soap_error, soap_to, CONNECT};
use super::library::{blocks, decode};
use super::xml::{attr, didl_music, escape, tag, tag_raw};
use crate::app::ports::{MediaServer, SaidNo, Servers};
use crate::domain::musicserver::{Folder, FolderKind, Listing, Node, Server, Track};
use crate::domain::now::{clean_text, parse_clock};
use crate::i18n::msg;
use crate::R;

/// What the search asks for.
const SEARCH: &str = "urn:schemas-upnp-org:device:MediaServer:1";
/// The most servers we ask for a description.
const MOST_SERVERS: usize = 12;
/// The longest name, id or address we keep (characters).
pub(super) const LONGEST: usize = 256;
pub(super) const LONGEST_URL: usize = 2048;

pub struct UpnpServers;

impl Servers for UpnpServers {
    fn find(&self) -> R<Vec<Server>> {
        let started = Instant::now();
        let answers = msearch(SEARCH, Duration::from_secs(3))?;
        let (found, timed_out) = read_descriptions(&answers, started, FIND_LIMIT, |address, path| get(address, path, CONNECT));
        if found.is_empty() && timed_out {
            return Err(msg!("server-find-slow").into());
        }
        Ok(found)
    }

    fn open(&self, server: &Server) -> Box<dyn MediaServer> {
        Box::new(UpnpMediaServer::new(server.clone()))
    }
}

/// The most time looking for servers may take, the search included. Servers found by then are kept.
const FIND_LIMIT: Duration = Duration::from_secs(30);

/// The servers that the answers to a search describe, asked one after the other until \`limit\` has passed
/// since \`started\`. The second is whether time ran out before every answer was looked at.
fn read_descriptions(answers: &[Answer], started: Instant, limit: Duration, ask: impl Fn(&str, &str) -> R<String>) -> (Vec<Server>, bool) {
    let mut found: Vec<Server> = Vec::new();
    let mut asked: Vec<String> = Vec::new();
    for a in answers.iter().filter(|a| worth_asking(a)) {
        let Some((address, path)) = a.location.as_deref().and_then(split_location) else { continue };
        // the description must come from the device that answered
        if endpoint(&address).0 != a.from || asked.contains(&format!("{address}{path}")) {
            continue;
        }
        if started.elapsed() >= limit {
            return (found, true);
        }
        asked.push(format!("{address}{path}"));
        if asked.len() > MOST_SERVERS {
            break;
        }
        let Ok(xml) = ask(&address, &path) else { continue };
        if let Some(s) = describe(&address, &path, &xml) {
            if !found.iter().any(|f| f.id == s.id || (f.address == s.address && f.control == s.control)) {
                found.push(s);
            }
        }
    }
    found.sort_by_key(|s| s.name.to_lowercase());
    (found, false)
}

/// A Sonos speaker answers this search too, with its own list. That list is not a music server.
fn worth_asking(a: &Answer) -> bool {
    !a.text.to_lowercase().contains("sonos")
}

/// `http://192.168.1.5:8200/rootDesc.xml` to (`192.168.1.5:8200`, `/rootDesc.xml`). The port is
/// always there: 80 when the address has none. Only plain http.
pub fn split_location(url: &str) -> Option<(String, String)> {
    let rest = url.trim().strip_prefix("http://")?;
    let (hostport, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if hostport.is_empty() || hostport.contains(['@', ' ']) || path.len() > LONGEST_URL || path.chars().any(char::is_control) {
        return None;
    }
    let address = match hostport.rsplit_once(':') {
        // a bad port, and an IPv6 address (which the speaker side doesn't take either), are refused
        Some((h, p)) if h.is_empty() || h.contains(':') || h.starts_with('[') || p.parse::<u16>().is_err() => return None,
        Some(_) => hostport.to_string(),
        None => format!("{hostport}:80"),
    };
    Some((address, path.to_string()))
}

/// The server a device description says it is: its name, its unique name and where to ask for a listing.
/// None for a device that has no listing service, and for a Sonos speaker.
pub fn describe(address: &str, path: &str, xml: &str) -> Option<Server> {
    // the first of each is the device's own
    let device = xml;
    let maker = tag(device, "manufacturer").unwrap_or_default().to_lowercase();
    if maker.contains("sonos") {
        return None;
    }
    let (control, service) = control_of(address, path, xml)?;
    let cut = |s: String| clean_text(&s).chars().take(LONGEST).collect::<String>();
    let host = endpoint(address).0.to_string();
    let name = [tag(device, "friendlyName"), tag(device, "modelName")].into_iter().flatten().map(cut).find(|n| !n.is_empty()).unwrap_or_else(|| msg!("server-name-fallback", host = host));
    let id = tag(device, "UDN").map(cut).filter(|u| !u.is_empty()).unwrap_or_else(|| format!("{address}{control}"));
    Some(Server { name, address: address.to_string(), id, control, service })
}

/// The path and full type of the listing service (ContentDirectory, any version) in a description.
fn control_of(address: &str, path: &str, xml: &str) -> Option<(String, String)> {
    let base = tag(xml, "URLBase").and_then(|b| split_location(&b));
    for block in xml.split("<service>").skip(1) {
        let block = block.split("</service>").next().unwrap_or("");
        let kind = tag(block, "serviceType").unwrap_or_default();
        let kind = kind.trim();
        if !kind.contains(":service:ContentDirectory:") || kind.len() > LONGEST || kind.chars().any(|c| c.is_control() || c == '"') {
            continue;
        }
        let url = tag(block, "controlURL")?;
        return Some((resolve(address, path, base.as_ref(), url.trim())?, kind.to_string()));
    }
    None
}

/// A control address from a description, as a path on the device. An address that points at another
/// machine is refused: a server may not send us to ask someone else.
fn resolve(address: &str, path: &str, base: Option<&(String, String)>, url: &str) -> Option<String> {
    if url.is_empty() || url.len() > LONGEST_URL || url.chars().any(|c| c.is_control() || c == ' ') {
        return None;
    }
    if url.starts_with("http://") {
        let (a, p) = split_location(url)?;
        return (a == address).then_some(p);
    }
    if url.starts_with('/') {
        return Some(url.to_string());
    }
    // relative: to the base the description names, or to the folder the description came from
    let (where_, dir) = match base {
        Some((a, p)) => (a.as_str(), p.as_str()),
        None => (address, path),
    };
    if where_ != address {
        return None;
    }
    let dir = &dir[..=dir.rfind('/')?];
    Some(format!("{dir}{url}"))
}

/// The most time looking up the names a server's song addresses use may take, all together.
const LOOKUP_BUDGET: Duration = Duration::from_secs(8);
/// The most time one name may take.
const LOOKUP_ONE: Duration = Duration::from_secs(3);

/// What a name lookup said. Unknown: it ran out of time, so nothing is known about the name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lookup {
    Yes,
    No,
    Unknown,
}

type Resolver = Box<dyn Fn(&str, &str, Duration) -> Lookup + Send + Sync>;

pub struct UpnpMediaServer {
    server: Server,
    /// Looks a name up: does it turn into the address? Tests put their own in.
    resolver: Resolver,
    /// What each name in a song address turned out to be: this server's machine or not. Looked up once per name.
    names: Mutex<HashMap<String, bool>>,
    /// The time spent looking names up so far.
    spent: Mutex<Duration>,
}

impl UpnpMediaServer {
    pub fn new(server: Server) -> Self {
        UpnpMediaServer { server, resolver: Box::new(resolves_to), names: Mutex::default(), spent: Mutex::default() }
    }

    #[cfg(test)]
    fn with_resolver(mut self, resolver: Resolver) -> Self {
        self.resolver = resolver;
        self
    }

    /// Whether a song address with this host is on the server's own machine: the same address, or a name
    /// that turns into it (servers write their own name in song addresses when they have a base address set).
    /// A name is looked up once, within the time left for lookups; out of time it counts as another machine for now, and is not remembered as one.
    fn is_mine(&self, host: &str) -> bool {
        let mine = endpoint(&self.server.address).0;
        if host.eq_ignore_ascii_case(mine) {
            return true;
        }
        if host.parse::<IpAddr>().is_ok() || host.is_empty() {
            return false;
        }
        let key = host.to_lowercase();
        if let Some(known) = self.names.lock().unwrap().get(&key) {
            return *known;
        }
        let left = LOOKUP_BUDGET.saturating_sub(*self.spent.lock().unwrap());
        let started = Instant::now();
        let answer = (self.resolver)(host, mine, left.min(LOOKUP_ONE));
        *self.spent.lock().unwrap() += started.elapsed();
        // out of time says nothing about the name: it counts as another machine now and is asked again later
        if answer == Lookup::Unknown {
            return false;
        }
        let answer = answer == Lookup::Yes;
        self.names.lock().unwrap().insert(key, answer);
        answer
    }
}

/// Whether `name` turns into the address `mine` (one of its answers is enough), in no more than `within`.
fn resolves_to(name: &str, mine: &str, within: Duration) -> Lookup {
    // a name lookup goes out to the network: none in the demo
    if crate::adapters::demo::refuse().is_err() || crate::adapters::demo::refuse_off_computer(name).is_err() {
        return Lookup::No;
    }
    if within.is_zero() {
        return Lookup::Unknown;
    }
    let Ok(mine) = mine.parse::<IpAddr>() else { return Lookup::No };
    let (tx, rx) = std::sync::mpsc::channel();
    let name = name.to_string();
    std::thread::spawn(move || {
        let _ = tx.send((name.as_str(), 0).to_socket_addrs().map(|a| a.map(|s| s.ip()).collect::<Vec<_>>()).unwrap_or_default());
    });
    match rx.recv_timeout(within) {
        Ok(ips) if ips.contains(&mine) => Lookup::Yes,
        Ok(_) => Lookup::No,
        Err(_) => Lookup::Unknown,
    }
}

impl MediaServer for UpnpMediaServer {
    fn server(&self) -> &Server {
        &self.server
    }

    fn browse(&self, id: &str, start: usize, count: usize) -> R<Listing> {
        let count = count.clamp(1, MOST_PAGE);
        let args = browse_args(id, start, count);
        let body = soap_to(&self.server.address, &self.server.control, &self.server.service, "Browse", &args).map_err(|e| said_no(&self.server.name, e))?;
        listing(&body, count, &|host| self.is_mine(host))
    }
}

/// The most things asked for in one question.
pub const MOST_PAGE: usize = 200;

pub fn browse_args(id: &str, start: usize, count: usize) -> String {
    format!(
        "<ObjectID>{}</ObjectID><BrowseFlag>BrowseDirectChildren</BrowseFlag><Filter>*</Filter><StartingIndex>{start}</StartingIndex><RequestedCount>{count}</RequestedCount><SortCriteria></SortCriteria>",
        escape(id)
    )
}

/// An answer of the server that says no, in words for a person. Not being able to reach it stays as it is.
pub(super) fn said_no(name: &str, e: Box<dyn std::error::Error + Send + Sync>) -> Box<dyn std::error::Error + Send + Sync> {
    let Some(s) = soap_error(e.as_ref()) else { return e };
    let words = match s.upnp {
        Some(701) => msg!("server-gone", name = name),
        _ => msg!("server-cant-list", name = name),
    };
    Box::new(SaidNo(words))
}

/// The answer to a Browse as a page. `max` is what was asked for: a server that sends more is cut short.
pub fn listing(body: &str, max: usize, mine: &dyn Fn(&str) -> bool) -> R<Listing> {
    let didl = tag(body, "Result").ok_or_else(|| msg!("upnp-reply-missing", tag = "Result", action = "Browse"))?;
    let mut all = blocks(&didl);
    all.truncate(max);
    let mut out = Listing { returned: all.len(), ..Default::default() };
    for b in all {
        match node(b, mine) {
            Ok(n) => out.nodes.push(n),
            Err(Skip::Elsewhere) => out.elsewhere += 1,
            Err(Skip::Other) => out.skipped += 1,
        }
    }
    out.total = tag(body, "TotalMatches").and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(0);
    Ok(out)
}

/// Why something in a listing isn't shown.
enum Skip {
    /// Not something we can show or play: video, a picture, no address.
    Other,
    /// A song whose address is on another machine than the server.
    Elsewhere,
}

/// What one <item> or <container> is, or why it isn't something we can show or play.
fn node(block: &str, mine: &dyn Fn(&str) -> bool) -> Result<Node, Skip> {
    let open = block.split('>').next().unwrap_or("");
    let id = attr(open, "id").filter(|i| !i.is_empty() && i.chars().count() <= LONGEST && !i.chars().any(char::is_control)).ok_or(Skip::Other)?;
    let text = |name: &str| tag_raw(block, name).map(|t| clean_text(&decode(t)).chars().take(LONGEST).collect::<String>()).unwrap_or_default();
    let class = text("upnp:class");
    let title = Some(text("dc:title")).filter(|t| !t.is_empty()).unwrap_or_else(|| msg!("server-no-name"));
    if block.starts_with("<container") {
        let kind = match class.as_str() {
            c if c.contains("musicAlbum") => FolderKind::Album,
            c if c.contains("musicArtist") => FolderKind::Artist,
            c if c.contains("playlistContainer") => FolderKind::Playlist,
            c if c.contains("genre") => FolderKind::Genre,
            _ => FolderKind::Folder,
        };
        return Ok(Node::Folder(Folder { id, title, kind, count: attr(open, "childCount").and_then(|c| c.trim().parse().ok()), art: None }));
    }
    if !(class.is_empty() || class == "object.item" || class.starts_with("object.item.audioItem")) {
        return Err(Skip::Other);
    }
    let (uri, protocol, duration) = match playable(block, mine) {
        Res::Found(u, p, d) => (u, p, d),
        Res::Elsewhere => return Err(Skip::Elsewhere),
        Res::Nothing => return Err(Skip::Other),
    };
    let artist = Some(text("dc:creator")).filter(|a| !a.is_empty()).unwrap_or_else(|| text("upnp:artist"));
    let mut t = Track {
        id,
        title,
        artist,
        album: text("upnp:album"),
        number: Some(text("upnp:originalTrackNumber")).and_then(|n| n.parse().ok()),
        duration,
        uri,
        protocol,
        meta: String::new(),
        art: None,
    };
    t.meta = didl_music(&t);
    Ok(Node::Track(t))
}

/// What an item's addresses came to.
enum Res {
    Found(String, String, Option<Duration>),
    /// Audio at plain http(s) addresses, but none of them on the server's own machine.
    Elsewhere,
    Nothing,
}

/// The address, kind and length of the best <res> of an item: one that is audio, plain http(s) and on the
/// server's own machine (an address on another machine is not the server's music, and the speaker would be sent there).
/// A raw PCM stream the server makes up on the fly (audio/L16) only counts when there is nothing else.
fn playable(block: &str, mine: &dyn Fn(&str) -> bool) -> Res {
    let mut best: Option<(bool, String, String, Option<Duration>)> = None;
    let mut elsewhere = false;
    let mut from = 0;
    while let Some(i) = block[from..].find("<res") {
        let start = from + i;
        from = start + 4;
        let Some(len) = block[start..].find('>') else { break };
        let open = &block[start..start + len];
        // a <resMD or <result is not a <res; a <res .../> has no address
        if !matches!(open[4..].chars().next(), None | Some(' ')) || open.ends_with('/') {
            continue;
        }
        let Some(end) = block[start + len..].find("</res>") else { break };
        let url = block[start + len + 1..start + len + end].trim();
        from = start + len + end;
        let protocol = attr(open, "protocolInfo").unwrap_or_default();
        let mime = protocol.split(':').nth(2).unwrap_or("").to_lowercase();
        let Some(uri) = good_url(&crate::adapters::upnp::xml::unescape(url)) else { continue };
        if !mime.starts_with("audio/") || protocol.chars().count() > LONGEST || protocol.chars().any(char::is_control) {
            continue;
        }
        if !mine(url_host(&uri)) {
            elsewhere = true;
            continue;
        }
        let duration = attr(open, "duration").and_then(|d| parse_clock(&d));
        let raw = mime.starts_with("audio/l16");
        if best.as_ref().is_none_or(|(was_raw, ..)| *was_raw && !raw) {
            best = Some((raw, uri, protocol, duration));
        }
    }
    match best {
        Some((_, u, p, d)) => Res::Found(u, p, d),
        None if elsewhere => Res::Elsewhere,
        None => Res::Nothing,
    }
}

/// The host of an http(s) address, without user, port or path. Empty when it has none.
fn url_host(url: &str) -> &str {
    let rest = url.strip_prefix("http://").or_else(|| url.strip_prefix("https://")).unwrap_or("");
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    // a name with a user in front is somebody else's address wearing ours
    if authority.contains('@') {
        return "";
    }
    authority.rsplit_once(':').filter(|(h, p)| !h.contains(':') && p.chars().all(|c| c.is_ascii_digit())).map_or(authority, |(h, _)| h)
}

/// An address the speaker may be sent: plain http or https, with a host, no control characters.
/// A space in it is written as %20 (the speaker's list of addresses is separated by spaces).
fn good_url(url: &str) -> Option<String> {
    let url = url.trim();
    let rest = url.strip_prefix("http://").or_else(|| url.strip_prefix("https://"))?;
    if rest.is_empty() || rest.starts_with('/') || url.len() > LONGEST_URL || url.chars().any(char::is_control) {
        return None;
    }
    Some(url.replace(' ', "%20"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A name is not looked up in a test (a lookup goes out to the network), with or without SONOSTUNE_NO_NETWORK.
    #[test]
    fn a_test_does_not_look_a_name_up() {
        let started = std::time::Instant::now();
        assert_eq!(resolves_to("example.org", "93.184.216.34", Duration::from_secs(5)), Lookup::No);
        assert!(started.elapsed() < Duration::from_millis(200), "a lookup was made: {:?}", started.elapsed());
    }
    use crate::adapters::upnp::xml::escape;
    use crate::domain::musicserver::Node;

    const NS: &str = "xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\" xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\"";

    /// The host a test server answers as.
    fn is(host: &'static str) -> impl Fn(&str) -> bool {
        move |h| h.eq_ignore_ascii_case(host)
    }

    fn reply(items: &str, total: Option<usize>) -> String {
        let t = total.map(|t| format!("<TotalMatches>{t}</TotalMatches>")).unwrap_or_default();
        format!("<Result>{}</Result><NumberReturned>9</NumberReturned>{t}<UpdateID>1</UpdateID>", escape(&format!("<DIDL-Lite {NS}>{items}</DIDL-Lite>")))
    }

    fn song(n: usize, title: &str, res: &str) -> String {
        format!(
            "<item id=\"s{n}\" parentID=\"a1\" restricted=\"1\"><dc:title>{title}</dc:title><dc:creator>The Band</dc:creator><upnp:album>Live</upnp:album>\
<upnp:originalTrackNumber>{n}</upnp:originalTrackNumber><upnp:class>object.item.audioItem.musicTrack</upnp:class>{res}</item>"
        )
    }

    fn res(url: &str, mime: &str, dur: &str) -> String {
        format!("<res protocolInfo=\"http-get:*:{mime}:*\" duration=\"{dur}\">{url}</res>")
    }

    #[test]
    fn folders_and_songs_come_out_in_order_with_their_names() {
        let items = format!(
            "<container id=\"c1\" parentID=\"0\" childCount=\"12\"><dc:title>Abbey Road</dc:title><upnp:class>object.container.album.musicAlbum</upnp:class></container>{}\
<container id=\"c2\" parentID=\"0\"><dc:title>Beatles</dc:title><upnp:class>object.container.person.musicArtist</upnp:class></container>",
            song(1, "Come Together &amp; more", &res("http://192.0.2.5:8200/MediaItems/1.flac", "audio/flac", "0:04:19.000"))
        );
        let p = listing(&reply(&items, Some(3)), 100, &is("192.0.2.5")).unwrap();
        assert_eq!((p.returned, p.total, p.skipped, p.nodes.len()), (3, 3, 0, 3));
        let Node::Folder(f) = &p.nodes[0] else { panic!() };
        assert_eq!((f.id.as_str(), f.title.as_str(), f.kind, f.count), ("c1", "Abbey Road", FolderKind::Album, Some(12)));
        let Node::Track(t) = &p.nodes[1] else { panic!() };
        assert_eq!((t.title.as_str(), t.artist.as_str(), t.album.as_str(), t.number), ("Come Together & more", "The Band", "Live", Some(1)));
        assert_eq!(t.duration, Some(Duration::from_secs(259)));
        assert_eq!(t.uri, "http://192.0.2.5:8200/MediaItems/1.flac");
        assert_eq!(tag(&t.meta, "res").as_deref(), Some("http://192.0.2.5:8200/MediaItems/1.flac"));
        assert!(t.meta.contains("protocolInfo=\"http-get:*:audio/flac:*\"") && t.meta.contains("duration=\"0:04:19\""), "{}", t.meta);
        assert_eq!(tag(&t.meta, "dc:title").as_deref(), Some("Come Together & more"));
        let Node::Folder(a) = &p.nodes[2] else { panic!() };
        assert_eq!((a.kind, a.count), (FolderKind::Artist, None));
    }

    #[test]
    fn a_self_closing_folder_does_not_swallow_the_next_one() {
        let items = "<container id=\"c1\" parentID=\"0\"/><container id=\"c2\" parentID=\"0\"><dc:title>Two</dc:title></container>";
        let p = listing(&reply(items, Some(2)), 100, &is("h")).unwrap();
        assert_eq!(p.nodes.iter().map(|n| n.id().to_string()).collect::<Vec<_>>(), ["c1", "c2"]);
        assert_eq!(p.nodes[0].title(), "(no name)");
        assert_eq!(p.nodes[1].title(), "Two");
    }

    #[test]
    fn video_pictures_and_odd_addresses_are_left_out_and_counted() {
        let video = "<item id=\"v\"><dc:title>Film</dc:title><upnp:class>object.item.videoItem</upnp:class><res protocolInfo=\"http-get:*:video/mp4:*\">http://h/v.mp4</res></item>";
        let picture_res = song(2, "Not audio", &res("http://h/p.jpg", "image/jpeg", "0:00:01"));
        let ftp = song(3, "ftp", &res("ftp://h/a.mp3", "audio/mpeg", "0:00:01"));
        let no_res = song(4, "No address", "");
        let empty_res = song(5, "Empty", "<res protocolInfo=\"http-get:*:audio/mpeg:*\"/>");
        let javascript = song(6, "Script", &res("javascript:alert(1)", "audio/mpeg", "0:00:01"));
        let fine = song(7, "Fine", &res("http://h/a b.mp3", "audio/mpeg", "0:00:01"));
        let p = listing(&reply(&[video.to_string(), picture_res, ftp, no_res, empty_res, javascript, fine].concat(), Some(7)), 100, &is("h")).unwrap();
        assert_eq!((p.returned, p.skipped, p.nodes.len()), (7, 6, 1));
        let Node::Track(t) = &p.nodes[0] else { panic!() };
        assert_eq!(t.uri, "http://h/a%20b.mp3", "a space would end the address early in the speaker's list");
    }

    #[test]
    fn an_address_on_another_machine_is_left_out_and_counted() {
        let fine = song(1, "Fine", &res("http://nas.local:8200/a.mp3", "audio/mpeg", "0:00:01"));
        let other = song(2, "Elsewhere", &res("http://192.0.2.99/a.mp3", "audio/mpeg", "0:00:01"));
        let user = song(3, "Trick", &res("http://evil@nas.local/a.mp3", "audio/mpeg", "0:00:01"));
        let lookalike = song(4, "Lookalike", &res("http://nas.local.evil.example/a.mp3", "audio/mpeg", "0:00:01"));
        let https = song(5, "Https", &res("https://NAS.local/a.mp3", "audio/mpeg", "0:00:01"));
        let p = listing(&reply(&[fine, other, user, lookalike, https].concat(), Some(5)), 10, &is("nas.local")).unwrap();
        assert_eq!(p.nodes.iter().map(|n| n.title().to_string()).collect::<Vec<_>>(), ["Fine", "Https"]);
        assert_eq!((p.returned, p.skipped, p.elsewhere), (5, 0, 3), "these are not video or pictures: they are counted on their own");
    }

    fn server_at(address: &str) -> UpnpMediaServer {
        UpnpMediaServer::new(Server { name: "Jellyfin".into(), address: address.into(), ..Default::default() })
    }

    #[test]
    fn a_name_in_a_song_address_is_kept_when_it_turns_into_the_servers_own_address() {
        let ms = server_at("127.0.0.1:8096");
        assert!(ms.is_mine("127.0.0.1"));
        assert!(ms.is_mine("localhost"), "a name that turns into this address");
        assert!(ms.is_mine("LocalHost"), "a name is looked up once, whatever its case");
        assert_eq!(ms.names.lock().unwrap().len(), 1);
        assert!(!ms.is_mine("192.0.2.99"), "another address is not looked up");
        // a name that turns into something else, or into nothing
        let other = server_at("192.0.2.5:8096");
        assert!(!other.is_mine("localhost"));
        assert!(!ms.is_mine("no-such-name.invalid"));
        assert!(!ms.is_mine(""));
        // out of time for lookups: a name counts as another machine and nothing is asked
        let spent = server_at("127.0.0.1:8096");
        *spent.spent.lock().unwrap() = LOOKUP_BUDGET;
        assert!(!spent.is_mine("localhost"));
    }

    #[test]
    fn a_lookup_that_ran_out_of_time_is_not_remembered_as_another_machine() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let asked = std::sync::Arc::new(AtomicUsize::new(0));
        let said = asked.clone();
        let ms = server_at("192.0.2.5:8096").with_resolver(Box::new(move |_, _, _| if said.fetch_add(1, Ordering::SeqCst) == 0 { Lookup::Unknown } else { Lookup::Yes }));
        assert!(!ms.is_mine("nas.local"), "this time it counts as another machine");
        assert!(ms.names.lock().unwrap().is_empty(), "but nothing is remembered about the name");
        assert!(ms.is_mine("nas.local"), "the next time it is asked again, and now it is ours");
        assert!(ms.is_mine("NAS.local"), "an answer is remembered");
        assert_eq!(asked.load(Ordering::SeqCst), 2);
        // a real no is remembered
        let no = server_at("192.0.2.5:8096").with_resolver(Box::new(|_, _, _| Lookup::No));
        assert!(!no.is_mine("other.local"));
        assert_eq!(no.names.lock().unwrap().get("other.local"), Some(&false));
    }

    #[test]
    fn songs_with_a_name_for_the_server_play_and_songs_for_another_machine_are_counted_apart() {
        let ms = server_at("127.0.0.1:8096");
        let by_name = song(1, "By name", &res("http://localhost:8096/a.mp3", "audio/mpeg", "0:00:01"));
        let by_ip = song(2, "By address", &res("http://127.0.0.1:8096/b.mp3", "audio/mpeg", "0:00:01"));
        let other = song(3, "Elsewhere", &res("http://nas-two.invalid:8096/c.mp3", "audio/mpeg", "0:00:01"));
        let p = listing(&reply(&[by_name, by_ip, other].concat(), Some(3)), 10, &|h| ms.is_mine(h)).unwrap();
        assert_eq!(p.nodes.iter().map(|n| n.title().to_string()).collect::<Vec<_>>(), ["By name", "By address"]);
        assert_eq!((p.skipped, p.elsewhere), (0, 1));
    }

    fn answer_from(n: usize) -> Answer {
        let ip = format!("192.0.2.{n}");
        crate::adapters::upnp::discovery::answer(&format!("HTTP/1.1 200 OK\r\nLOCATION: http://{ip}:8200/d.xml\r\n\r\n"), &ip)
    }

    #[test]
    fn looking_at_descriptions_stops_at_the_limit_and_says_so() {
        let answers: Vec<Answer> = (1..=6).map(answer_from).collect();
        let ask = |a: &str, _: &str| {
            std::thread::sleep(Duration::from_millis(60));
            Ok(description("", "/c", CD).replace("uuid:abc-123", &format!("uuid:{a}")))
        };
        let (found, timed_out) = read_descriptions(&answers, Instant::now(), Duration::from_millis(150), ask);
        assert!(timed_out);
        assert!(!found.is_empty() && found.len() < 6, "{}", found.len());
        let (found, timed_out) = read_descriptions(&answers, Instant::now(), Duration::from_secs(30), ask);
        assert!(!timed_out);
        assert_eq!(found.len(), 6);
        // a limit that has already passed looks at nothing
        let (found, timed_out) = read_descriptions(&answers, Instant::now(), Duration::ZERO, ask);
        assert!((found.len(), timed_out) == (0, true));
    }

    #[test]
    fn a_description_that_cannot_be_read_is_skipped_and_the_same_one_is_not_asked_twice() {
        let mut answers = vec![answer_from(1), answer_from(1), answer_from(2)];
        answers.push(crate::adapters::upnp::discovery::answer("HTTP/1.1 200 OK\r\nLOCATION: http://192.0.2.9:8200/d.xml\r\n\r\n", "192.0.2.77"));
        let asked = std::cell::RefCell::new(Vec::new());
        let ask = |a: &str, _: &str| {
            asked.borrow_mut().push(a.to_string());
            if a.starts_with("192.0.2.1:") { Err("refused".into()) } else { Ok(description("", "/c", CD)) }
        };
        let (found, timed_out) = read_descriptions(&answers, Instant::now(), Duration::from_secs(30), ask);
        assert_eq!((found.len(), timed_out), (1, false));
        assert_eq!(*asked.borrow(), ["192.0.2.1:8200", "192.0.2.2:8200"], "once each, and not for a Location that points at another machine");
    }

    #[test]
    fn the_original_file_beats_a_raw_stream_the_server_makes_up() {
        let both = format!("{}{}", res("http://h/raw", "audio/L16;rate=44100;channels=2", "0:01:00"), res("http://h/orig.flac", "audio/flac", "0:01:00"));
        let Node::Track(t) = &listing(&reply(&song(1, "T", &both), Some(1)), 10, &is("h")).unwrap().nodes[0] else { panic!() };
        assert_eq!(t.uri, "http://h/orig.flac");
        let only_raw = res("http://h/raw", "audio/L16;rate=44100;channels=2", "0:01:00");
        let Node::Track(t) = &listing(&reply(&song(1, "T", &only_raw), Some(1)), 10, &is("h")).unwrap().nodes[0] else { panic!() };
        assert_eq!(t.uri, "http://h/raw");
    }

    #[test]
    fn markup_in_names_cannot_add_elements_to_what_the_speaker_gets() {
        let title = "a&lt;/dc:title&gt;&lt;evil/&gt; &amp;amp; \u{202e}x";
        let tricky = "<res protocolInfo=\"http-get:*:audio/x&quot;&gt;&lt;evil/&gt;:*\" duration=\"0:00:01\">http://h/a.mp3?x=1&amp;y=\"2\"</res>";
        let Node::Track(t) = &listing(&reply(&song(1, title, tricky), Some(1)), 10, &is("h")).unwrap().nodes[0] else { panic!() };
        assert!(!t.meta.contains("<evil/>") && !t.meta.contains('\u{202e}'), "{}", t.meta);
        assert_eq!(tag(&t.meta, "dc:title").as_deref(), Some("a</dc:title><evil/> &amp; x"));
        assert_eq!(tag(&t.meta, "res").as_deref(), Some("http://h/a.mp3?x=1&y=\"2\""));
    }

    #[test]
    fn a_title_with_entities_is_read_once() {
        let Node::Track(t) = &listing(&reply(&song(1, "Rock &amp;amp; Roll", &res("http://h/a.mp3", "audio/mpeg", "0:00:01")), Some(1)), 10, &is("h")).unwrap().nodes[0] else { panic!() };
        assert_eq!(t.title, "Rock &amp; Roll");
    }

    #[test]
    fn a_server_that_sends_more_than_asked_is_cut_short() {
        let items: String = (0..10).map(|n| song(n, "T", &res("http://h/a.mp3", "audio/mpeg", "0:00:01"))).collect();
        let p = listing(&reply(&items, Some(10)), 4, &is("h")).unwrap();
        assert_eq!((p.returned, p.nodes.len()), (4, 4));
    }

    #[test]
    fn an_unknown_total_is_zero_and_a_missing_result_is_an_error() {
        let p = listing(&reply("", None), 10, &is("h")).unwrap();
        assert_eq!((p.returned, p.total), (0, 0));
        assert!(listing("<NumberReturned>0</NumberReturned>", 10, &is("h")).unwrap_err().to_string().contains("Result"));
    }

    #[test]
    fn a_cut_off_document_gives_what_came_before_the_cut() {
        let good = song(1, "One", &res("http://h/a.mp3", "audio/mpeg", "0:00:01"));
        let cut = "<item id=\"s2\"><dc:title>Two</dc:title>";
        let body = format!("<Result>{}</Result><TotalMatches>2</TotalMatches>", escape(&format!("<DIDL-Lite {NS}>{good}{cut}")));
        let p = listing(&body, 10, &is("h")).unwrap();
        assert_eq!(p.nodes.len(), 1);
        assert_eq!(p.nodes[0].title(), "One");
    }

    #[test]
    fn things_without_an_id_are_left_out_and_long_names_are_cut() {
        let long = "x".repeat(1000);
        let items = format!("<item><dc:title>No id</dc:title></item><container id=\"c\"><dc:title>{long}</dc:title></container>");
        let p = listing(&reply(&items, Some(2)), 10, &is("h")).unwrap();
        assert_eq!((p.nodes.len(), p.skipped), (1, 1));
        assert_eq!(p.nodes[0].title().chars().count(), LONGEST);
    }

    #[test]
    fn browsing_escapes_the_folder_id_and_counts_from_zero() {
        let a = browse_args("a<b>&\"", 100, 50);
        assert_eq!(tag(&a, "ObjectID").as_deref(), Some("a<b>&\""));
        assert!(!a.contains("<b>"));
        assert_eq!((tag(&a, "StartingIndex").as_deref(), tag(&a, "RequestedCount").as_deref(), tag(&a, "BrowseFlag").as_deref()), (Some("100"), Some("50"), Some("BrowseDirectChildren")));
    }

    #[test]
    fn a_location_always_has_a_port() {
        assert_eq!(split_location("http://192.0.2.5:8200/rootDesc.xml"), Some(("192.0.2.5:8200".into(), "/rootDesc.xml".into())));
        assert_eq!(split_location("http://192.0.2.5/desc.xml"), Some(("192.0.2.5:80".into(), "/desc.xml".into())));
        assert_eq!(split_location("http://192.0.2.5"), Some(("192.0.2.5:80".into(), "/".into())));
        assert_eq!(split_location("https://192.0.2.5/x"), None);
        assert_eq!(split_location("http:///x"), None);
        assert_eq!(split_location("http://user@192.0.2.5/x"), None);
        assert_eq!(split_location("http://[fe80::1]/x"), None);
        assert_eq!(split_location("http://h:99999/x"), None);
    }

    fn description(extra: &str, control: &str, kind: &str) -> String {
        format!(
            "<root xmlns=\"urn:schemas-upnp-org:device-1-0\">{extra}<device><deviceType>urn:schemas-upnp-org:device:MediaServer:1</deviceType><friendlyName>Synology &amp; Co</friendlyName>\
<manufacturer>Synology</manufacturer><modelName>DS220</modelName><UDN>uuid:abc-123</UDN><serviceList>\
<service><serviceType>urn:schemas-upnp-org:service:ConnectionManager:1</serviceType><controlURL>/cm/control</controlURL></service>\
<service><serviceType>{kind}</serviceType><controlURL>{control}</controlURL></service></serviceList></device></root>"
        )
    }

    const CD: &str = "urn:schemas-upnp-org:service:ContentDirectory:1";

    #[test]
    fn a_description_gives_the_name_the_id_and_where_to_ask() {
        let s = describe("192.0.2.5:8200", "/rootDesc.xml", &description("", "/ctl/ContentDir", CD)).unwrap();
        assert_eq!((s.name.as_str(), s.id.as_str(), s.control.as_str(), s.service.as_str(), s.address.as_str()), ("Synology & Co", "uuid:abc-123", "/ctl/ContentDir", CD, "192.0.2.5:8200"));
        let two = description("", "/ctl", "urn:schemas-upnp-org:service:ContentDirectory:2");
        assert_eq!(describe("h:1", "/d.xml", &two).unwrap().service, "urn:schemas-upnp-org:service:ContentDirectory:2", "the version it speaks is the one we ask in");
    }

    #[test]
    fn the_control_address_may_be_relative_or_absolute_but_never_another_machine() {
        let at = |control: &str, extra: &str| describe("192.0.2.5:8200", "/upnp/rootDesc.xml", &description(extra, control, CD)).map(|s| s.control);
        assert_eq!(at("ctl/ContentDir", ""), Some("/upnp/ctl/ContentDir".into()));
        assert_eq!(at("/ctl/ContentDir", ""), Some("/ctl/ContentDir".into()));
        assert_eq!(at("http://192.0.2.5:8200/ctl/c", ""), Some("/ctl/c".into()));
        assert_eq!(at("http://192.0.2.99:8200/ctl/c", ""), None);
        assert_eq!(at("http://192.0.2.5/ctl/c", ""), None, "another port is another service");
        assert_eq!(at("ctl/c", "<URLBase>http://192.0.2.5:8200/base/</URLBase>"), Some("/base/ctl/c".into()));
        assert_eq!(at("ctl/c", "<URLBase>http://192.0.2.77:8200/base/</URLBase>"), None);
        assert_eq!(at("", ""), None);
        assert_eq!(at("/a b", ""), None);
    }

    #[test]
    fn a_device_with_no_listing_service_and_a_sonos_speaker_are_not_music_servers() {
        let no_dir = "<root><device><friendlyName>TV</friendlyName><serviceList><service><serviceType>urn:schemas-upnp-org:service:AVTransport:1</serviceType><controlURL>/x</controlURL></service></serviceList></device></root>";
        assert!(describe("h:1", "/d.xml", no_dir).is_none());
        let sonos = description("", "/MediaServer/ContentDirectory/Control", CD).replace("Synology", "Sonos, Inc.");
        assert!(describe("h:1", "/d.xml", &sonos).is_none());
    }

    #[test]
    fn a_server_with_no_name_is_named_after_where_it_is() {
        let x = description("", "/c", CD).replace("<friendlyName>Synology &amp; Co</friendlyName>", "").replace("<modelName>DS220</modelName>", "");
        assert_eq!(describe("192.0.2.5:8200", "/d.xml", &x).unwrap().name, "Music server at 192.0.2.5");
    }

    #[test]
    fn a_sonos_answer_is_not_asked_about_its_description() {
        let sonos = crate::adapters::upnp::discovery::answer("HTTP/1.1 200 OK\r\nSERVER: Linux UPnP/1.0 Sonos/80.1 (ZPS9)\r\nLOCATION: http://192.0.2.9:1400/xml/device_description.xml\r\n\r\n", "192.0.2.9");
        assert!(!worth_asking(&sonos));
        let nas = crate::adapters::upnp::discovery::answer("HTTP/1.1 200 OK\r\nSERVER: Linux/4.4 UPnP/1.0 DLNADOC/1.50 MiniDLNA/1.3\r\nLOCATION: http://192.0.2.5:8200/rootDesc.xml\r\n\r\n", "192.0.2.5");
        assert!(worth_asking(&nas));
    }

    #[test]
    fn a_server_that_says_no_is_put_in_plain_words_and_a_server_that_is_gone_is_left_alone() {
        use crate::adapters::upnp::http::SoapError;
        let gone: Box<dyn std::error::Error + Send + Sync> = Box::new(SoapError { action: "Browse".into(), http: 500, upnp: Some(701) });
        let e = said_no("Synology", gone);
        assert!(e.downcast_ref::<SaidNo>().unwrap().0.contains("no longer has that folder"));
        let other: Box<dyn std::error::Error + Send + Sync> = Box::new(SoapError { action: "Browse".into(), http: 500, upnp: Some(720) });
        assert!(said_no("Synology", other).to_string().contains("media sharing"));
        let down = crate::app::ports::Unreachable::boxed("192.0.2.5", "connection refused");
        assert!(said_no("Synology", down).downcast_ref::<SaidNo>().is_none());
    }
}
