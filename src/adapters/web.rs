//! Looking at web links: ask a server for its headers (and for a small
//! playlist, its text) before the speaker is given the link. Each call
//! gets the time that is left of the whole check (redirects and reading
//! included), so a server that never finishes can't hold us up.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ureq::config::Config;
use ureq::http::Uri;
use ureq::tls::{TlsConfig, TlsProvider};
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};
use ureq::{Agent, Error};

use crate::app::ports::{slow, Probe, Web, WebPage};
use crate::i18n::msg;
use crate::domain::link::Link;
use crate::R;

const REDIRECTS: u32 = 4;
/// An answer and the link it came from, or the error and the link it happened at.
type Opened = Result<(ureq::http::Response<ureq::Body>, Link), Box<(Error, Link)>>;
/// The most of a playlist we read.
const MAX_PLAYLIST: u64 = 256 * 1024;
/// The most of an old radio server's answer we read: its headers, never the sound.
const MAX_ICY_HEADERS: usize = 16 * 1024;
fn stopped_text() -> String {
    msg!("web-stopped")
}
fn old_server() -> String {
    msg!("web-old-server")
}

pub struct WebLinks;

/// The mark on the error of a name that led to this network or this computer, so `said` can tell it from any other.
#[derive(Debug)]
struct Blocked;

impl std::fmt::Display for Blocked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the name leads to this network")
    }
}

impl std::error::Error for Blocked {}

fn is_blocked(e: &Error) -> bool {
    matches!(e, Error::Io(io) if io.get_ref().is_some_and(|r| r.is::<Blocked>()))
}

/// The name lookup of every web check. It looks a name up like any other, and then refuses a name that leads to this
/// network or this computer (a link on the internet may not make us knock on a router or a local service, however it
/// is spelled or pointed there by its DNS) unless the person's own link already lives here. It sits in the connection
/// itself, so the address that was checked is the address that is used.
#[derive(Debug)]
struct Guarded<R> {
    inner: R,
    /// The link the person gave lives on this network or this computer, so its redirects may go there too.
    allow_local: bool,
    /// What counts as this network. A parameter only so a test can use an address that is safe to connect to.
    local: fn(std::net::IpAddr) -> bool,
}

impl<R: Resolver> Resolver for Guarded<R> {
    fn resolve(&self, uri: &Uri, config: &Config, timeout: NextTimeout) -> Result<ResolvedSocketAddrs, Error> {
        let addrs = self.inner.resolve(uri, config, timeout)?;
        // the person's own proxy is theirs to choose, and it may well sit on this network
        let is_proxy = config.proxy().is_some_and(|p| p.host().eq_ignore_ascii_case(uri.host().unwrap_or_default()));
        // one address on this network is enough to refuse the name: the connection may try any of them
        if self.allow_local || is_proxy || !addrs.iter().any(|a| (self.local)(a.ip())) {
            return Ok(addrs);
        }
        Err(Error::Io(std::io::Error::new(std::io::ErrorKind::PermissionDenied, Blocked)))
    }
}

/// Whether an address is this computer or on this network (or unspecified, which connects to this computer).
fn local_ip(ip: std::net::IpAddr) -> bool {
    if let std::net::IpAddr::V6(v6) = ip {
        let s = v6.segments();
        // an IPv4 address inside an IPv6 one: the NAT64 range 64:ff9b::/96 and the old IPv4-compatible form ::a.b.c.d
        if (s[..6] == [0x64, 0xff9b, 0, 0, 0, 0] || s[..6] == [0; 6]) && local_ip(std::net::Ipv4Addr::new((s[6] >> 8) as u8, s[6] as u8, (s[7] >> 8) as u8, s[7] as u8).into()) {
            return true;
        }
    }
    ip.is_unspecified() || crate::adapters::upnp::http::is_not_public_ip(ip)
}

/// Whether the person's own link already lives here: an address on this network, `localhost`, or a short name of
/// the kind a home network gives its machines (`nas`, `nas.local`, `nas.lan`). Their redirects may go anywhere.
fn lives_here(link: &Link) -> bool {
    let host = link.host.trim_end_matches('.').to_ascii_lowercase();
    // a single label counts only without a trailing dot: "nas" is a home name, "ai." is a top-level domain on the internet
    let single = !host.contains('.') && !link.host.ends_with('.');
    on_this_network(&host) || single || [".local", ".lan", ".home", ".internal", ".home.arpa", ".localdomain"].iter().any(|s| host.ends_with(s))
}

impl WebLinks {
    fn agent_with(&self, within: Duration, resolver: impl Resolver) -> Agent {
        // ring (plain C, builds the same everywhere) instead of aws-lc-rs (needs cmake); rustls marks it deprecated
        // for lacking post-quantum key exchange, which a radio link doesn't need
        #[allow(deprecated)]
        let provider = rustls::crypto::ring::default_provider();
        let tls = TlsConfig::builder().provider(TlsProvider::Rustls).unversioned_rustls_crypto_provider(Arc::new(provider)).build();
        let config = Agent::config_builder()
            .timeout_global(Some(within))
            // redirects are followed by hand, so each hop can be checked
            .max_redirects(0)
            .http_status_as_error(false)
            .user_agent("sonostune")
            .tls_config(tls)
            .build();
        Agent::with_parts(config, DefaultConnector::default(), resolver)
    }

    /// One GET, with the redirects followed (at most `REDIRECTS`, each checked by `redirect_allowed`), all inside
    /// `end`. Gives the answer and the link it came from, or the error and the link it happened at.
    fn open(&self, link: &Link, end: Instant) -> Opened {
        let allow_local = lives_here(link);
        self.open_via(link, end, |_| Guarded { inner: DefaultResolver::default(), allow_local, local: local_ip })
    }

    /// `open` with the name lookup of each hop made by `lookup` (the link of the hop is given), for tests.
    fn open_via<R: Resolver>(&self, link: &Link, end: Instant, lookup: impl Fn(&Link) -> R) -> Opened {
        let mut at = link.clone();
        for _ in 0..=REDIRECTS {
            let left = end.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()).ok_or_else(|| Box::new((Error::Timeout(ureq::Timeout::Global), at.clone())))?;
            let answer = self.agent_with(left, lookup(&at)).get(&at.url).call().map_err(|e| Box::new((e, at.clone())))?;
            if !answer.status().is_redirection() {
                return Ok((answer, at));
            }
            let Some(next) = header(&answer, "location") else { return Ok((answer, at)) };
            let next = follow(&at, &next).filter(|n| redirect_allowed(link, n)).ok_or_else(|| Box::new((Error::RedirectFailed, at.clone())))?;
            at = next;
        }
        Err(Box::new((Error::TooManyRedirects, at)))
    }

    /// One GET. The body is not read here: a stream never ends, so it is dropped (and the connection closed) unharmed.
    fn get(&self, link: &Link, within: Duration) -> R<ureq::http::Response<ureq::Body>> {
        let answer = self.open(link, Instant::now() + within).map_err(|b| said(&b.1, b.0))?.0;
        self.checked(answer)
    }

    fn checked(&self, answer: ureq::http::Response<ureq::Body>) -> R<ureq::http::Response<ureq::Body>> {
        match answer.status().as_u16() {
            200..=299 => Ok(answer),
            404 | 410 => Err(msg!("web-nothing-there").into()),
            401 | 403 => Err(msg!("web-denied", code = answer.status().as_u16().to_string()).into()),
            code => Err(msg!("web-site-error", code = code.to_string()).into()),
        }
    }
}

/// What went wrong in words that don't blame the wrong thing.
fn said(link: &Link, e: Error) -> String {
    match e {
        Error::Timeout(_) => slow(),
        // the link we parsed ourselves is fine, so a bad address here came from a redirect
        Error::TooManyRedirects | Error::RedirectFailed | Error::BadUri(_) | Error::RequireHttpsOnly(_) => msg!("web-redirect"),
        e if is_blocked(&e) => msg!("web-private", host = link.host.as_str()),
        Error::HostNotFound => msg!("web-host-not-found", host = link.host.as_str()),
        Error::Tls(_) | Error::Rustls(_) | Error::Pem(_) => msg!("web-not-safe", host = link.host.as_str()),
        Error::Protocol(_) | Error::Http(_) | Error::LargeResponseHeader(..) => old_server(),
        Error::Io(e) => msg!("web-cant-open", host = link.host.as_str(), why = crate::i18n::io_reason(&e)),
        e => msg!("web-cant-open", host = link.host.as_str(), why = e.to_string()),
    }
}

/// Where a redirect from `at` leads, as a link: a whole address, one that starts with `//` or `/`, or one next to this one.
fn follow(at: &Link, location: &str) -> Option<Link> {
    let location = location.trim();
    let scheme = if at.https { "https" } else { "http" };
    let rest = at.url.split_once("://")?.1;
    let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    let full = if location.get(..7).is_some_and(|p| p.eq_ignore_ascii_case("http://")) || location.get(..8).is_some_and(|p| p.eq_ignore_ascii_case("https://")) {
        location.to_string()
    } else if let Some(r) = location.strip_prefix("//") {
        format!("{scheme}://{r}")
    } else if location.starts_with('/') {
        format!("{scheme}://{authority}{location}")
    } else if location.contains("://") || location.is_empty() {
        return None;
    } else {
        let dir = at.path.split('?').next().unwrap_or("/");
        let dir = &dir[..dir.rfind('/').map_or(0, |i| i + 1)];
        format!("{scheme}://{authority}{dir}{location}")
    };
    crate::domain::link::parse(&full).ok()
}

/// A link on the internet may not send us to a machine on this network or this computer: that is how a public
/// page could make us knock on a router or a local service. A link that is itself on this network may go anywhere.
fn redirect_allowed(from: &Link, to: &Link) -> bool {
    !on_this_network(&to.host) || lives_here(from)
}

fn on_this_network(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let local = |ip| ip == std::net::IpAddr::from([0, 0, 0, 0]) || crate::adapters::upnp::http::is_not_public_ip(ip);
    host == "localhost"
        || host.ends_with(".localhost")
        || host.parse::<std::net::IpAddr>().is_ok_and(local)
        // 127.1, 2130706433 and 0x7f.1 are not IP literals to Rust but are 127.0.0.1 to the system's lookup
        || crate::adapters::upnp::http::legacy_ipv4(&host).is_some_and(|v4| local(v4.into()))
}

/// Whether ureq gave up because the answer wasn't HTTP (Shoutcast version 1 answers "ICY 200 OK").
fn not_http(e: &Error) -> bool {
    matches!(e, Error::Protocol(_) | Error::Http(_) | Error::LargeResponseHeader(..))
}

/// The headers of an "ICY 200 OK" answer, read by hand: ureq refuses them. One GET over plain TCP, headers only (at most
/// 16 KB), inside what is left of the check's time. A secure link keeps the refusal: no station is known to do this over TLS.
fn icy_probe(link: &Link, end: Instant, allow_local: bool) -> R<Probe> {
    if link.https {
        return Err(old_server().into());
    }
    let left = || end.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()).ok_or_else(slow);
    let open = |e: std::io::Error| msg!("web-cant-open", host = link.host.as_str(), why = crate::i18n::io_reason(&e));
    // the lookup gets what is left of the check's time, not as long as the system takes
    let addrs = match crate::adapters::upnp::http::resolve_within(&link.host, link.port, left()?) {
        Ok(found) => found,
        Err(e) if e.kind() == std::io::ErrorKind::TimedOut => return Err(slow().into()),
        Err(e) => return Err(open(e).into()),
    };
    // the same rule as for every other web check: a name on the internet may not lead to this network
    if !allow_local && addrs.iter().any(|a| local_ip(a.ip())) {
        return Err(msg!("web-private", host = link.host.as_str()).into());
    }
    let mut last = None;
    let mut stream = None;
    for a in addrs {
        match TcpStream::connect_timeout(&a, left()?) {
            Ok(s) => {
                stream = Some(s);
                break;
            }
            Err(e) => last = Some(e),
        }
    }
    let mut stream = stream.ok_or_else(|| last.map(open).unwrap_or_else(old_server))?;
    let host = if link.host.contains(':') { format!("[{}]:{}", link.host, link.port) } else { format!("{}:{}", link.host, link.port) };
    let stopped = |e: std::io::Error| if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) { slow() } else { stopped_text() };
    stream.set_write_timeout(Some(left()?)).map_err(stopped)?;
    stream.write_all(format!("GET {} HTTP/1.0\r\nHost: {host}\r\nUser-Agent: sonostune\r\nIcy-MetaData: 0\r\nConnection: close\r\n\r\n", link.path).as_bytes()).map_err(stopped)?;
    let mut got = Vec::new();
    let mut buf = [0u8; 1024];
    while !got.windows(4).any(|w| w == b"\r\n\r\n") && !got.windows(2).any(|w| w == b"\n\n") {
        if got.len() >= MAX_ICY_HEADERS {
            return Err(old_server().into());
        }
        // each wait is cut to what is left, so a server that drips can't hold us past the deadline
        // (a connection that was already reset can refuse a new time limit on macOS: same as a failed read)
        stream.set_read_timeout(Some(left()?)).map_err(stopped)?;
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => got.extend_from_slice(&buf[..n]),
            Err(e) => return Err(stopped(e).into()),
        }
    }
    parse_icy(&String::from_utf8_lossy(&got))
}

/// What an "ICY 200 OK" answer's headers say, as far as the check needs. Pure: the text is all it looks at.
fn parse_icy(text: &str) -> R<Probe> {
    let mut lines = text.lines();
    let status = lines.next().unwrap_or("").trim();
    if !(status.starts_with("ICY 2") || status.starts_with("icy 2")) {
        return Err(old_server().into());
    }
    let header = |name: &str| {
        lines.clone().take_while(|l| !l.trim().is_empty()).find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim().eq_ignore_ascii_case(name).then(|| v.trim().to_string())
        })
    };
    let (content_type, station, bitrate) = (header("content-type"), header("icy-name"), header("icy-br"));
    // many version 1 servers send no content type at all: a name or a bitrate is how a stream announces itself
    let content_type = content_type.filter(|c| !c.is_empty()).or_else(|| (station.is_some() || bitrate.is_some()).then(|| "audio/mpeg".to_string()));
    match content_type {
        Some(_) => Ok(Probe { content_type, station }),
        None => Err(msg!("web-not-sound").into()),
    }
}

fn header(answer: &ureq::http::Response<ureq::Body>, name: &str) -> Option<String> {
    answer.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_string)
}

impl Web for WebLinks {
    fn probe(&self, link: &Link, within: Duration) -> R<Probe> {
        crate::adapters::demo::refuse()?;
        crate::adapters::demo::refuse_off_computer(&link.host)?;
        let end = Instant::now() + within;
        let answer = match self.open(link, end) {
            Err(b) if not_http(&b.0) => return icy_probe(&b.1, end, lives_here(link)),
            Err(b) => return Err(said(&b.1, b.0).into()),
            Ok((answer, _)) => self.checked(answer)?,
        };
        Ok(Probe { content_type: header(&answer, "content-type"), station: header(&answer, "icy-name") })
    }

    fn read_playlist(&self, link: &Link, within: Duration) -> R<WebPage> {
        crate::adapters::demo::refuse()?;
        crate::adapters::demo::refuse_off_computer(&link.host)?;
        let mut answer = self.get(link, within)?;
        let content_type = header(&answer, "content-type");
        let body = answer.body_mut().with_config().limit(MAX_PLAYLIST).read_to_vec().map_err(|e| match e {
            Error::BodyExceedsLimit(_) => msg!("web-playlist-too-big"),
            e => said(link, e),
        })?;
        Ok(WebPage { content_type, text: String::from_utf8_lossy(&body).to_string() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::link;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::Instant;

    /// A server on this computer that answers each connection with the next reply, then closes. Never leaves the machine.
    fn serve(replies: Vec<String>) -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for reply in replies {
                let Ok((mut c, _)) = l.accept() else { return };
                let mut req = [0u8; 2048];
                let _ = c.read(&mut req);
                let _ = c.write_all(reply.as_bytes());
            }
        });
        port
    }

    fn at(port: u16, path: &str) -> Link {
        link::parse(&format!("http://127.0.0.1:{port}{path}")).unwrap()
    }

    /// Longer than any test needs.
    const LONG: Duration = Duration::from_secs(8);

    #[test]
    fn the_headers_of_a_stream_say_its_type_and_name_and_the_stream_is_not_read() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            let mut req = [0u8; 2048];
            let _ = c.read(&mut req);
            let _ = c.write_all(b"HTTP/1.0 200 OK\r\nicy-name: Jazz FM\r\nContent-Type: audio/mpeg\r\n\r\n");
            // a stream that never ends: we must be gone long before it does
            while c.write_all(&[0u8; 1024]).is_ok() {
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        let t = Instant::now();
        let p = WebLinks.probe(&at(port, "/live"), LONG).unwrap();
        assert_eq!((p.content_type.as_deref(), p.station.as_deref()), (Some("audio/mpeg"), Some("Jazz FM")));
        assert!(t.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn a_web_page_shows_as_html() {
        let port = serve(vec!["HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: 6\r\n\r\n<html>".into()]);
        let p = WebLinks.probe(&at(port, "/"), LONG).unwrap();
        assert!(link::content_of(p.content_type.as_deref().unwrap()).is_err());
    }

    #[test]
    fn a_redirect_is_followed_and_a_playlist_is_read_with_its_type() {
        let port = serve(vec!["HTTP/1.1 302 Found\r\nLocation: /real.m3u\r\nContent-Length: 0\r\n\r\n".into(), "HTTP/1.0 200 OK\r\nContent-Type: audio/x-mpegurl\r\n\r\n#EXTM3U\nhttp://s.example/live\n".into()]);
        let page = WebLinks.read_playlist(&at(port, "/go"), LONG).unwrap();
        assert_eq!((page.content_type.as_deref(), page.text.as_str()), (Some("audio/x-mpegurl"), "#EXTM3U\nhttp://s.example/live\n"));
    }

    #[test]
    fn a_missing_page_and_a_locked_one_say_what_to_do() {
        let port = serve(vec!["HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".into(), "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n".into(), "HTTP/1.1 500 Oops\r\nContent-Length: 0\r\n\r\n".into()]);
        let e = WebLinks.probe(&at(port, "/a"), LONG).unwrap_err().to_string();
        assert!(e.contains("nothing at that link") && e.contains("try again"), "{e}");
        let e = WebLinks.probe(&at(port, "/a"), LONG).unwrap_err().to_string();
        assert!(e.contains("wouldn't let us in"), "{e}");
        let e = WebLinks.probe(&at(port, "/a"), LONG).unwrap_err().to_string();
        assert!(e.contains("error (500)"), "{e}");
    }

    #[test]
    fn icy_headers_are_read_without_a_network() {
        let p = parse_icy("ICY 200 OK\r\nICY-NAME: Old Jazz\r\nContent-Type: Audio/AAC\r\n\r\nbody: ignored").unwrap();
        assert_eq!((p.content_type.as_deref(), p.station.as_deref()), (Some("Audio/AAC"), Some("Old Jazz")));
        let p = parse_icy("ICY 200 OK\nicy-name: LF only\n\n").unwrap();
        assert_eq!((p.content_type.as_deref(), p.station.as_deref()), (Some("audio/mpeg"), Some("LF only")));
        let p = parse_icy("ICY 200 OK\r\nContent-Type: \r\nicy-br: 96\r\n\r\n").unwrap();
        assert_eq!(p.content_type.as_deref(), Some("audio/mpeg"));
        assert!(parse_icy("ICY 200 OK\r\nContent-Type: text/html\r\n\r\n").is_ok(), "the type check is the caller's");
        assert!(parse_icy("ICY 200 OK\r\n\r\n").unwrap_err().to_string().contains("not with a sound stream"));
        assert_eq!(parse_icy("HTTP/1.1 200 OK\r\nicy-name: x\r\n\r\n").unwrap_err().to_string(), old_server());
        assert_eq!(parse_icy("ICY 404 Not Found\r\nicy-name: x\r\n\r\n").unwrap_err().to_string(), old_server());
        assert_eq!(parse_icy("").unwrap_err().to_string(), old_server());
    }

    #[test]
    fn a_very_long_or_messy_station_name_becomes_a_short_clean_title() {
        let port = icy_port(icy(&format!("icy-name: \x07Jazz\t\u{202e}FM {}\r\n", "x".repeat(5000))));
        let l = at(port, "/");
        let p = WebLinks.probe(&l, LONG).unwrap();
        let title = l.title(p.station.as_deref());
        assert!(title.chars().count() <= 80 && title.starts_with("Jazz") && !title.chars().any(|c| c.is_control() || c == '\u{202e}'), "{title}");
    }

    #[test]
    fn a_connection_that_is_reset_is_not_called_slow() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for _ in 0..2 {
                let Ok((mut c, _)) = l.accept() else { return };
                // read the request, then answer ICY and close with unread data pending so the system sends a reset
                let mut req = [0u8; 2048];
                let _ = c.read(&mut req);
                let _ = c.write_all(b"ICY 200 OK\r\n");
                std::thread::sleep(Duration::from_millis(100));
                drop(c);
            }
        });
        let e = WebLinks.probe(&at(port, "/"), LONG).unwrap_err().to_string();
        assert!(!e.contains("in time"), "{e}");
    }

    const ICY_NAME: &str = "icy-name: Old Jazz\r\n";

    fn icy(headers: &str) -> String {
        format!("ICY 200 OK\r\n{headers}\r\n")
    }

    /// ureq turns the first connection away, so the hand-made check needs the answer a second time.
    fn icy_port(reply: String) -> u16 {
        serve(vec![reply.clone(), reply])
    }

    #[test]
    fn an_icy_answer_with_an_audio_type_passes_and_names_the_station() {
        let port = icy_port(icy(&format!("{ICY_NAME}Content-Type: audio/mpeg\r\nicy-br: 128\r\n")));
        let p = WebLinks.probe(&at(port, "/live"), LONG).unwrap();
        assert_eq!((p.content_type.as_deref(), p.station.as_deref()), (Some("audio/mpeg"), Some("Old Jazz")));
    }

    #[test]
    fn an_icy_answer_with_no_type_but_a_name_or_bitrate_is_taken_as_mp3() {
        let p = WebLinks.probe(&at(icy_port(icy(ICY_NAME)), "/"), LONG).unwrap();
        assert_eq!((p.content_type.as_deref(), p.station.as_deref()), (Some("audio/mpeg"), Some("Old Jazz")));
        let p = WebLinks.probe(&at(icy_port(icy("icy-br: 64\r\n")), "/"), LONG).unwrap();
        assert_eq!((p.content_type.as_deref(), p.station), (Some("audio/mpeg"), None));
    }

    #[test]
    fn an_icy_answer_that_is_not_audio_is_still_refused() {
        let p = WebLinks.probe(&at(icy_port(icy("Content-Type: text/html\r\n")), "/"), LONG).unwrap();
        assert!(link::content_of(p.content_type.as_deref().unwrap()).is_err());
        let e = WebLinks.probe(&at(icy_port(icy("")), "/"), LONG).unwrap_err().to_string();
        assert!(e.contains("not with a sound stream") && e.contains("Look for"), "{e}");
    }

    #[test]
    fn an_icy_stream_is_not_read_past_its_headers() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for _ in 0..2 {
                let Ok((mut c, _)) = l.accept() else { return };
                std::thread::spawn(move || {
                    let mut req = [0u8; 2048];
                    let _ = c.read(&mut req);
                    let _ = c.write_all(b"ICY 200 OK\r\nicy-name: Old Jazz\r\nContent-Type: audio/mpeg\r\n\r\n");
                    while c.write_all(&[0u8; 1024]).is_ok() {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                });
            }
        });
        let t = Instant::now();
        assert!(WebLinks.probe(&at(port, "/live"), LONG).is_ok());
        assert!(t.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn an_icy_server_that_drips_ends_at_the_one_deadline() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for _ in 0..2 {
                let Ok((mut c, _)) = l.accept() else { return };
                std::thread::spawn(move || {
                    let mut req = [0u8; 2048];
                    let _ = c.read(&mut req);
                    let _ = c.write_all(b"ICY 200 OK\r\n");
                    while c.write_all(b"X-Slow: a\r\n").is_ok() {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                });
            }
        });
        let t = Instant::now();
        let e = WebLinks.probe(&at(port, "/"), Duration::from_millis(700)).unwrap_err().to_string();
        assert!(e.starts_with("That link didn't answer in time.") && e.contains("try again"), "{e}");
        assert!(t.elapsed() < Duration::from_secs(4), "{:?}", t.elapsed());
    }

    #[test]
    fn an_old_radio_server_that_breaks_the_connection_is_said_to_have_stopped() {
        for first in [&b""[..], b"ICY 200 OK\r\nicy-na"] {
            let port = crate::adapters::upnp::http::tests::serve_then_reset(first);
            let e = icy_probe(&at(port, "/"), Instant::now() + LONG, true).err().unwrap().to_string();
            assert_eq!(e, stopped_text(), "{first:?}");
        }
    }

    #[test]
    fn a_huge_icy_header_is_cut_off() {
        let port = icy_port(format!("ICY 200 OK\r\n{}", "x-a: b\r\n".repeat(4000)));
        let e = WebLinks.probe(&at(port, "/"), LONG).unwrap_err().to_string();
        assert!(e.contains("old kind of radio server"), "{e}");
    }

    #[test]
    fn something_that_is_not_a_web_server_does_not_blame_the_link_text() {
        let port = serve(vec!["hello there\r\n\r\n".into(); 2]);
        let e = WebLinks.probe(&at(port, "/"), LONG).unwrap_err().to_string();
        assert_eq!(e, "That station uses an old kind of radio server this check can't read yet. Look for another stream link for the station.");
    }

    #[test]
    fn a_closed_port_says_it_could_not_open_the_link() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        drop(l);
        let e = WebLinks.probe(&at(port, "/"), LONG).unwrap_err().to_string();
        assert!(e.starts_with("Couldn't open 127.0.0.1") && e.contains("try again"), "{e}");
    }

    fn l(u: &str) -> Link {
        link::parse(u).unwrap()
    }

    #[test]
    fn a_redirect_is_read_whole_absolute_or_relative() {
        let at = l("https://radio.example:8443/live/stream.mp3?x=1");
        assert_eq!(follow(&at, "https://cdn.example/a").unwrap().url, "https://cdn.example/a");
        assert_eq!(follow(&at, "HTTP://cdn.example/a").unwrap().url, "http://cdn.example/a");
        assert_eq!(follow(&at, "//cdn.example/a").unwrap().url, "https://cdn.example/a");
        assert_eq!(follow(&at, "/other").unwrap().url, "https://radio.example:8443/other");
        assert_eq!(follow(&at, "next.mp3").unwrap().url, "https://radio.example:8443/live/next.mp3");
        assert!(follow(&at, "").is_none() && follow(&at, "ftp://x/y").is_none() && follow(&at, "a b").is_none());
    }

    #[test]
    fn a_link_on_the_internet_may_not_send_us_to_this_network() {
        let public = l("https://radio.example/live");
        for to in ["http://192.168.1.1/admin", "http://127.0.0.1:8080/x", "http://localhost/x", "http://sub.localhost/x", "http://[::1]/x", "http://10.0.0.5/x", "http://169.254.169.254/x", "http://0.0.0.0/x", "http://LOCALHOST./x", "http://127.1/x", "http://2130706433/x", "http://0x7f.1/x", "http://0177.0.0.1/x", "http://0xc0a80101/x", "http://100.64.0.9/x"] {
            assert!(!redirect_allowed(&public, &l(to)), "{to}");
        }
        for to in ["http://cdn.example/x", "https://8.8.8.8/x", "http://radio.example/other"] {
            assert!(redirect_allowed(&public, &l(to)), "{to}");
        }
        // a station on this network (a NAS, an own server) may send us anywhere
        assert!(redirect_allowed(&l("http://192.168.1.9:8000/live"), &l("http://192.168.1.1/x")));
        assert!(redirect_allowed(&l("http://127.0.0.1:8000/live"), &l("http://localhost/x")));
    }

    /// A made-up name lookup: each name leads to the addresses it was given, and nothing is asked of the network.
    #[derive(Debug)]
    struct Fake(Vec<(&'static str, std::net::SocketAddr)>);

    impl Resolver for Fake {
        fn resolve(&self, uri: &Uri, _: &Config, _: NextTimeout) -> Result<ResolvedSocketAddrs, Error> {
            let mut out = DefaultResolver::default().empty();
            self.0.iter().filter(|(n, _)| *n == uri.host().unwrap()).for_each(|(_, a)| out.push(*a));
            if out.is_empty() { Err(Error::HostNotFound) } else { Ok(out) }
        }
    }

    fn ip(s: &str, port: u16) -> std::net::SocketAddr {
        std::net::SocketAddr::new(s.parse().unwrap(), port)
    }

    fn resolve(r: &impl Resolver, host: &str) -> Result<ResolvedSocketAddrs, Error> {
        r.resolve(&format!("http://{host}/x").parse().unwrap(), &Config::default(), NextTimeout::default())
    }

    #[test]
    fn a_name_that_leads_to_this_network_is_refused_unless_the_link_lives_here() {
        // an IPv4 address inside an IPv6 one counts as that IPv4 address
        for (text, local) in [("64:ff9b::a00:5", true), ("64:ff9b::c0a8:101", true), ("64:ff9b::7f00:1", true), ("64:ff9b::808:808", false), ("::a00:5", true), ("::c0a8:101", true), ("::808:808", false), ("2001:db8::a00:5", false)] {
            assert_eq!(local_ip(text.parse().unwrap()), local, "{text}");
        }
        let names = || Fake(vec![("pub.example", ip("93.184.216.34", 80)), ("router.example", ip("192.168.1.1", 80)), ("mixed.example", ip("93.184.216.34", 80)), ("loop.example", ip("127.0.0.1", 80)), ("v6.example", ip("fd00::1", 80)), ("mapped.example", ip("::ffff:10.0.0.5", 80)), ("zero.example", ip("0.0.0.0", 80))]);
        let guard = |allow_local| Guarded { inner: names(), allow_local, local: local_ip };
        assert!(resolve(&guard(false), "pub.example").is_ok());
        for host in ["router.example", "loop.example", "v6.example", "mapped.example", "zero.example"] {
            assert!(is_blocked(&resolve(&guard(false), host).unwrap_err()), "{host}");
            assert!(resolve(&guard(true), host).is_ok(), "{host}: a link that lives here may go anywhere");
        }
        // one address on this network is enough to refuse the name
        let mixed = Guarded { inner: Fake(vec![("mixed.example", ip("93.184.216.34", 80)), ("mixed.example", ip("10.1.2.3", 80))]), allow_local: false, local: local_ip };
        assert!(is_blocked(&resolve(&mixed, "mixed.example").unwrap_err()));
        // a name that does not exist is still the old error, not a refusal
        assert!(!is_blocked(&resolve(&guard(false), "nowhere.example").unwrap_err()));
    }

    #[test]
    fn addresses_set_aside_for_other_uses_are_not_the_internet_either() {
        for host in ["224.0.0.1", "255.255.255.255", "240.0.0.1", "192.0.0.9", "198.18.0.1", "[fec0::1]", "[ff02::1]", "[64:ff9b:1::1]", "[2002:c0a8:0101::]"] {
            assert!(on_this_network(host.trim_matches(['[', ']'])), "{host}");
            assert!(local_ip(host.trim_matches(['[', ']']).parse().unwrap()), "{host}");
        }
        assert!(!on_this_network("8.8.8.8") && !on_this_network("2002:0808:0808::1"));
    }

    #[test]
    fn a_link_that_lives_here_is_one_on_this_network_or_with_a_home_name() {
        for yes in ["http://192.168.1.9/x", "http://127.0.0.1:8000/x", "http://localhost/x", "http://nas/x", "http://nas.local:8000/x", "http://Nas.LAN./x", "http://box.home.arpa/x"] {
            assert!(lives_here(&l(yes)), "{yes}");
        }
        for no in ["http://ai./x", "http://nas./x", "https://radio.example/x", "http://8.8.8.8/x", "http://nas.example.com/x", "http://192.168.1.9.evil.example/x"] {
            assert!(!lives_here(&l(no)), "{no}");
        }
        // so a name on the internet can't send us to a home name, but a home name may send us anywhere
        assert!(!redirect_allowed(&l("http://radio.example/x"), &l("http://192.168.1.1/x")));
        assert!(redirect_allowed(&l("http://nas/x"), &l("http://192.168.1.1/x")));
    }

    #[test]
    fn a_link_that_cannot_be_opened_says_why_in_the_language_of_the_run() {
        // bound and let go: nothing listens there
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let link = link::parse(&format!("http://127.0.0.1:{port}/live")).unwrap();
        crate::i18n::tests::in_language("nl", || {
            let refused = std::io::Error::from(std::io::ErrorKind::ConnectionRefused);
            assert_eq!(said(&link, Error::Io(refused)), msg!("web-cant-open", host = "127.0.0.1", why = "het weigerde de verbinding"));
            let e = icy_probe(&link, Instant::now() + LONG, true).err().unwrap().to_string();
            assert!(!e.contains("os error") && e != msg!("web-old-server"), "{e}");
        });
    }

    #[test]
    fn a_first_address_that_resolves_to_this_network_is_refused_before_anything_is_sent() {
        // the name resolves to this computer, where a server waits: it must never be asked
        let port = serve(vec!["HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\n\r\n".into()]);
        let link = link::parse(&format!("http://radio.example:{port}/live")).unwrap();
        let lookup = |_: &Link| Guarded { inner: Fake(vec![("radio.example", ip("127.0.0.1", port))]), allow_local: lives_here(&link), local: local_ip };
        let e = WebLinks.open_via(&link, Instant::now() + LONG, lookup).unwrap_err();
        assert!(is_blocked(&e.0), "{:?}", e.0);
        let said = said(&e.1, e.0);
        assert!(said.starts_with("radio.example leads to a device on your own network") && said.contains("Otherwise try the station's direct stream link."), "{said}");
    }

    #[test]
    fn a_redirect_to_a_name_that_resolves_to_this_network_is_refused() {
        // the first name leads to this computer's test server, which only the made-up router address makes "local" here
        let port = serve(vec!["HTTP/1.1 302 Found\r\nLocation: http://evil.example/x\r\nContent-Length: 0\r\n\r\n".into()]);
        let link = link::parse(&format!("http://radio.example:{port}/live")).unwrap();
        fn only_the_router(ip: std::net::IpAddr) -> bool {
            ip == "192.168.1.1".parse::<std::net::IpAddr>().unwrap()
        }
        let lookup = |_: &Link| Guarded { inner: Fake(vec![("radio.example", ip("127.0.0.1", port)), ("evil.example", ip("192.168.1.1", 80))]), allow_local: false, local: only_the_router };
        let e = WebLinks.open_via(&link, Instant::now() + LONG, lookup).unwrap_err();
        assert!(is_blocked(&e.0), "{:?}", e.0);
        assert_eq!(e.1.host, "evil.example", "refused at the second hop, before anything was sent to it");
        // a name on this network that the person gave may be followed to the same place
        let port = serve(vec!["HTTP/1.1 302 Found\r\nLocation: http://evil.example/x\r\nContent-Length: 0\r\n\r\n".into(), "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nContent-Length: 0\r\n\r\n".into()]);
        let link = link::parse(&format!("http://nas:{port}/live")).unwrap();
        assert!(lives_here(&link));
        let lookup = |_: &Link| Guarded { inner: Fake(vec![("nas", ip("127.0.0.1", port)), ("evil.example", ip("127.0.0.1", port))]), allow_local: true, local: local_ip };
        assert!(WebLinks.open_via(&link, Instant::now() + LONG, lookup).is_ok());
    }

    #[test]
    fn endless_redirects_end_with_a_sentence_that_does_not_blame_the_link() {
        let port = serve(vec!["HTTP/1.1 302 Found\r\nLocation: /a\r\nContent-Length: 0\r\n\r\n".into(); 8]);
        assert_eq!(WebLinks.probe(&at(port, "/a"), LONG).unwrap_err().to_string(), "That link sends us somewhere we can't follow. Try the station's direct stream link.");
    }

    #[test]
    fn a_redirect_to_something_unusable_does_not_blame_the_link_either() {
        let port = serve(vec!["HTTP/1.1 302 Found\r\nLocation: ftp://s.example/x\r\nContent-Length: 0\r\n\r\n".into()]);
        let e = WebLinks.probe(&at(port, "/a"), LONG).unwrap_err().to_string();
        assert_eq!(e, "That link sends us somewhere we can't follow. Try the station's direct stream link.");
    }

    #[test]
    fn a_server_that_drips_bytes_ends_in_a_plain_message_at_the_deadline() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            let mut req = [0u8; 2048];
            let _ = c.read(&mut req);
            // a header that never ends: one byte at a time, each well inside any per-read timeout
            let _ = c.write_all(b"HTTP/1.1 200 OK\r\n");
            while c.write_all(b"X-Slow: a\r\n").is_ok() {
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        let t = Instant::now();
        let e = WebLinks.probe(&at(port, "/"), Duration::from_millis(700)).unwrap_err().to_string();
        assert!(e.starts_with("That link didn't answer in time.") && e.contains("try again"), "{e}");
        assert!(t.elapsed() < Duration::from_secs(4), "{:?}", t.elapsed());
    }

    #[test]
    fn a_playlist_body_that_drips_or_is_huge_is_cut_off() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            let mut req = [0u8; 2048];
            let _ = c.read(&mut req);
            let _ = c.write_all(b"HTTP/1.0 200 OK\r\nContent-Type: audio/x-mpegurl\r\n\r\n");
            while c.write_all(b"#x\n").is_ok() {
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        let e = WebLinks.read_playlist(&at(port, "/a.m3u"), Duration::from_millis(700)).unwrap_err().to_string();
        assert!(e.starts_with("That link didn't answer in time."), "{e}");

        let big = format!("HTTP/1.0 200 OK\r\nContent-Type: audio/x-mpegurl\r\n\r\n{}", "#".repeat(300 * 1024));
        let port = serve(vec![big]);
        let e = WebLinks.read_playlist(&at(port, "/a.m3u"), LONG).unwrap_err().to_string();
        assert!(e.contains("far bigger than a list of stations") && e.contains("direct stream link"), "{e}");
    }

    #[test]
    fn a_secure_link_to_a_server_that_does_not_speak_tls_says_so() {
        let port = serve(vec!["HTTP/1.1 200 OK\r\n\r\n".into()]);
        let l = link::parse(&format!("https://127.0.0.1:{port}/live")).unwrap();
        let e = WebLinks.probe(&l, LONG).unwrap_err().to_string();
        assert!(!e.is_empty() && e.contains("127.0.0.1"), "{e}");
    }
}
