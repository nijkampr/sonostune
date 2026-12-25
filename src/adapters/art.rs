//! Album art. First one plain HTTP GET from the speaker, with a short deadline and a size limit: only `http://` to the
//! speaker's own IP number, no name lookups, no TLS, no redirects. When the speaker has no picture and the music is
//! from Spotify, the one picture the track details name on Spotify's own server (`https://i.scdn.co`) is fetched
//! instead, over https, with no redirects, no cookies and nothing about the person or the speaker. Art anywhere
//! else is left out and the window shows a plain square. The picture is kept in memory only.

use std::io::Read;
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ureq::tls::{TlsConfig, TlsProvider};
use ureq::Agent;

use super::upnp::http::{body_bytes, complete, endpoint, ip_of, status_code, PORT};
use crate::domain::now::{spotify_art_on_web, ArtAddress};
use crate::domain::Source;
use crate::R;

/// How long the whole fetch may take.
pub const TIMEOUT: Duration = Duration::from_secs(5);
/// The largest picture we take.
pub const MAX_BYTES: u64 = 2 * 1024 * 1024;

/// Where to connect and the path, for an `http://` address whose host is the speaker's own IP number and whose port is
/// the speaker's (1400) or the one it was reached on (`speaker.port()`). A name, any other address (a router, another
/// computer, the internet), any other port or anything else is None, so a picture address that comes in a track's
/// details never causes a lookup or a connection to somewhere else, or knocks on another service of the speaker.
fn target(url: &str, speaker: SocketAddr) -> Option<(SocketAddr, String, String)> {
    let rest = url.get(..7).filter(|p| p.eq_ignore_ascii_case("http://")).map(|_| &url[7..])?;
    let (auth, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if auth.is_empty() || auth.contains('@') || path.contains(|c: char| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let sa = match auth.parse::<SocketAddr>() {
        Ok(sa) => sa,
        Err(_) => SocketAddr::new(auth.trim_start_matches('[').trim_end_matches(']').parse::<IpAddr>().ok()?, 80),
    };
    let port_ok = sa.port() == PORT || sa.port() == speaker.port();
    (port_ok && sa.ip().to_canonical() == speaker.ip().to_canonical()).then(|| (sa, auth.to_string(), path.to_string()))
}

/// The IP number and port in a speaker's address (`192.168.1.20` means port 1400, or `host:port`), when the host is an IP number.
pub fn literal_addr(address: &str) -> Option<SocketAddr> {
    Some(SocketAddr::new(ip_of(address)?, endpoint(address).1))
}

/// The picture's bytes. Errors are for the log only; the window shows a plain
/// square whatever went wrong.
pub fn fetch(url: &str, speaker: SocketAddr, timeout: Duration, max: u64) -> R<Vec<u8>> {
    crate::adapters::demo::refuse()?;
    crate::adapters::demo::refuse_off_computer(&speaker.ip().to_string())?;
    let (sa, auth, path) = target(url, speaker).ok_or("not an http address on the speaker")?;
    let deadline = Instant::now() + timeout;
    let left = || deadline.saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
    let mut s = TcpStream::connect_timeout(&sa, left())?;
    use std::io::Write;
    s.set_write_timeout(Some(left()))?;
    s.write_all(format!("GET {path} HTTP/1.1\r\nHost: {auth}\r\nConnection: close\r\n\r\n").as_bytes())?;
    // the head and chunk sizes come on top of the picture
    let mut buf = Vec::new();
    let mut chunk = [0u8; 16 * 1024];
    loop {
        s.set_read_timeout(Some(left()))?;
        let n = s.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.len() as u64 > max + 4096 {
            return Err("picture is too big".into());
        }
        // a speaker that keeps the connection open after a whole answer is not waited on
        if complete(&buf) {
            break;
        }
        if Instant::now() >= deadline {
            return Err("took too long".into());
        }
    }
    if status_code(&buf) != 200 {
        return Err("the speaker has no picture".into());
    }
    let body = body_bytes(&buf);
    if body.is_empty() || body.len() as u64 > max {
        return Err("no picture, or too big".into());
    }
    Ok(body)
}

/// The https part of fetching a picture, so a test can stand in for the internet.
pub trait WebPicture: Send + Sync {
    /// The bytes at `url`, which has passed `spotify_art_on_web`. Within `within`, at most `max` bytes.
    fn get(&self, url: &str, within: Duration, max: u64) -> R<Vec<u8>>;
}

/// Spotify's picture server, for real.
pub struct SpotifyServer;

/// The agent: https only, no redirect, no cookies (the feature is not built), no referrer, a plain name for a
/// user agent. `https_only` is false only in the tests, which talk to a stand-in on this computer.
fn agent(within: Duration, https_only: bool) -> Agent {
    // ring, like the web link check and the version check (see adapters/web.rs)
    #[allow(deprecated)]
    let provider = rustls::crypto::ring::default_provider();
    let tls = TlsConfig::builder().provider(TlsProvider::Rustls).unversioned_rustls_crypto_provider(Arc::new(provider)).build();
    let config = Agent::config_builder().timeout_global(Some(within)).https_only(https_only).max_redirects(0).http_status_as_error(false).user_agent("sonostune").tls_config(tls).build();
    Agent::new_with_config(config)
}

/// One GET with `agent`: only a 200 with a body of at most `max` bytes is a picture. The deadline is the agent's, and
/// covers the connection, the handshake and the whole body. The errors say nothing of the address: they may be logged.
fn get_with(agent: &Agent, url: &str, max: u64) -> R<Vec<u8>> {
    let mut answer = agent.get(url).call().map_err(|e| if matches!(e, ureq::Error::Timeout(_)) { "took too long" } else { "no answer" })?;
    if answer.status().as_u16() != 200 {
        return Err("the server has no picture".into());
    }
    let body = answer.body_mut().with_config().limit(max).read_to_vec().map_err(|e| if matches!(e, ureq::Error::Timeout(_)) { "took too long" } else { "no picture, or too big" })?;
    if body.is_empty() {
        return Err("no picture".into());
    }
    Ok(body)
}

impl WebPicture for SpotifyServer {
    fn get(&self, url: &str, within: Duration, max: u64) -> R<Vec<u8>> {
        crate::adapters::demo::refuse()?;
        crate::adapters::demo::refuse_off_computer("i.scdn.co")?;
        let url = spotify_art_on_web(&Source::Spotify, url).ok_or("not Spotify's picture server")?;
        get_with(&agent(within, true), &url, max)
    }
}

/// The picture for the first address that gives one, tried in the order given. One deadline holds for all of them, and the
/// limit for each. The speaker may use at most half of it when a web address follows, so Spotify's picture server still gets
/// its time when the speaker is slow. `speaker` is None when the speaker's address is a name: its own pictures are then skipped.
pub fn fetch_first(addresses: &[ArtAddress], speaker: Option<SocketAddr>, web: &dyn WebPicture, timeout: Duration, max: u64) -> R<Vec<u8>> {
    crate::adapters::demo::refuse()?;
    let deadline = Instant::now() + timeout;
    let mut last: Box<dyn std::error::Error + Send + Sync> = "no picture address".into();
    for (i, address) in addresses.iter().enumerate() {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err("took too long".into());
        }
        // half of the whole time, and never more than what is left; the whole of it when nothing comes after
        let web_follows = addresses[i + 1..].iter().any(|a| matches!(a, ArtAddress::Web(_)));
        let mine = if web_follows { left.min(timeout / 2) } else { left };
        let got = match address {
            ArtAddress::Speaker(url) => match speaker {
                Some(ip) => fetch(url, ip, mine, max),
                None => Err("the speaker has no IP number".into()),
            },
            // checked again here, so nothing but Spotify's picture host is ever asked, whatever the caller built
            ArtAddress::Web(url) if spotify_art_on_web(&Source::Spotify, url).is_some() => web.get(url, left, max),
            ArtAddress::Web(_) => Err("not Spotify's picture server".into()),
        };
        match got {
            Ok(bytes) => return Ok(bytes),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// A decoded picture: RGBA pixels, four bytes each, and its width and height.
#[cfg(feature = "gui")]
pub struct Picture {
    pub size: [usize; 2],
    pub rgba: Vec<u8>,
}

/// The longest side of a decoded picture: a strip never needs more.
#[cfg(feature = "gui")]
pub const SIDE: u32 = 256;

/// A JPEG or PNG, shrunk to fit `SIDE`. Anything else, a picture cut short or
/// one absurdly large is None.
#[cfg(feature = "gui")]
pub fn decode(bytes: &[u8]) -> Option<Picture> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let mut img = reader.decode().ok()?;
    if img.width() > SIDE || img.height() > SIDE {
        img = img.thumbnail(SIDE, SIDE);
    }
    let rgba = img.to_rgba8();
    Some(Picture { size: [rgba.width() as usize, rgba.height() as usize], rgba: rgba.into_raw() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::{IpAddr, TcpListener};
    use std::thread;

    /// A one-shot server that answers the first request with `reply`.
    fn serve(reply: Vec<u8>, hold: Duration) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        thread::spawn(move || {
            if let Ok((mut c, _)) = l.accept() {
                let mut seen = [0u8; 1024];
                let _ = c.read(&mut seen);
                let _ = c.write_all(&reply);
                thread::sleep(hold);
            }
        });
        format!("http://{addr}/getaa?s=1&u=x")
    }

    fn ok(body: &[u8]) -> Vec<u8> {
        let mut r = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len()).into_bytes();
        r.extend_from_slice(body);
        r
    }

    const NOW: Duration = Duration::from_millis(1);
    const LOOP: IpAddr = IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);
    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }
    fn at(s: &str, port: u16) -> SocketAddr {
        SocketAddr::new(ip(s), port)
    }
    /// The speaker as the tests' one-shot server stands in for it: loopback, on the port the url names.
    fn own(url: &str) -> SocketAddr {
        SocketAddr::new(LOOP, url.rsplit_once(':').and_then(|(_, r)| r.split('/').next()?.parse().ok()).unwrap())
    }

    #[test]
    fn only_http_to_the_speakers_own_ip_is_a_target() {
        let sp = at("192.168.1.20", 1400);
        let ok = |u: &str| target(u, sp).map(|(sa, auth, path)| (sa.to_string(), auth, path));
        assert_eq!(ok("http://192.168.1.20:1400/getaa?s=1"), Some(("192.168.1.20:1400".into(), "192.168.1.20:1400".into(), "/getaa?s=1".into())));
        assert_eq!(target("http://[fe80::1]:1400/x", at("fe80::1", 1400)).map(|t| t.0.to_string()), Some("[fe80::1]:1400".into()));
        assert!(target("http://[::ffff:192.168.1.20]:1400/x", sp).is_some(), "a v4 address in v6 clothes is the same speaker");
        // another computer on the same network, a router, loopback: not the speaker
        for u in ["192.168.1.21", "192.168.1.1", "10.0.0.5", "127.0.0.1", "169.254.1.1", "8.8.8.8"] {
            assert!(target(&format!("http://{u}:1400/x"), sp).is_none(), "{u}");
        }
        assert!(target("http://[fe80::2]:1400/x", at("fe80::1", 1400)).is_none());
    }

    #[test]
    fn only_the_speakers_port_or_the_one_it_was_reached_on_is_a_target() {
        let sp = at("192.168.1.20", 1400);
        // no port means 80, a web server or the speaker's setup page, not its picture service
        for u in ["http://192.168.1.20/x", "http://192.168.1.20:80/x", "http://192.168.1.20:22/x", "http://192.168.1.20:8080/x", "http://192.168.1.20:0/x", "http://[::ffff:192.168.1.20]:3400/x"] {
            assert!(target(u, sp).is_none(), "{u}");
        }
        assert!(target("http://192.168.1.20:1400/x", sp).is_some());
        // a speaker reached on another port (a stand-in on a test port) may also serve from that port, and still from 1400
        let odd = at("192.168.1.20", 5555);
        assert!(target("http://192.168.1.20:5555/x", odd).is_some());
        assert!(target("http://192.168.1.20:1400/x", odd).is_some());
        assert!(target("http://192.168.1.20:5556/x", odd).is_none());
        assert!(target("http://192.168.1.20/x", odd).is_none());
        assert!(target("http://192.168.1.20/x", at("192.168.1.20", 80)).is_some(), "a speaker that was reached on 80 may serve there");
    }

    #[test]
    fn a_complete_answer_is_taken_even_when_the_speaker_keeps_the_connection_open() {
        let url = serve(ok(b"pic"), Duration::from_secs(6));
        let t = Instant::now();
        assert_eq!(fetch(&url, own(&url), Duration::from_secs(5), MAX_BYTES).unwrap(), b"pic");
        assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
    }

    #[test]
    fn a_picture_on_another_port_than_the_speakers_is_not_fetched() {
        // the server is on the speaker's IP number but not on its port: refused before any connection
        let url = serve(ok(b"pic"), NOW);
        assert!(fetch(&url, at("127.0.0.1", 1400), TIMEOUT, MAX_BYTES).is_err());
        assert_eq!(fetch(&url, own(&url), TIMEOUT, MAX_BYTES).unwrap(), b"pic");
    }

    #[test]
    fn names_other_hosts_and_https_are_refused_before_any_network_call() {
        for u in [
            "http://example.com/x",
            "http://localhost:1400/x",
            "http://speaker.local/x",
            "http://8.8.8.8/x",
            "http://127.0.0.2:80/x",
            "https://127.0.0.1/x",
            "https://i.scdn.co/image/abc",
            "ftp://127.0.0.1/x",
            "http:///x",
            "http://user@127.0.0.1/x",
            "http://127.0.0.1/a b",
            "http://127.0.0.1:99999/x",
            "x",
        ] {
            assert!(target(u, at("127.0.0.1", 1400)).is_none(), "{u}");
            let t = Instant::now();
            assert!(fetch(u, at("127.0.0.1", 1400), TIMEOUT, MAX_BYTES).is_err(), "{u}");
            assert!(t.elapsed() < Duration::from_millis(200), "{u} was refused without waiting on the network");
        }
    }

    #[test]
    fn a_picture_from_the_speaker_is_taken_and_one_from_anywhere_else_is_not() {
        let url = serve(ok(b"pic"), NOW);
        assert!(fetch(&url, at("192.168.1.20", 1400), TIMEOUT, MAX_BYTES).is_err(), "the server is on loopback, the speaker is not");
        let url = serve(ok(b"pic"), NOW);
        assert_eq!(fetch(&url, own(&url), TIMEOUT, MAX_BYTES).unwrap(), b"pic");
    }

    #[test]
    fn the_speakers_ip_is_read_from_its_address() {
        assert_eq!(literal_addr("192.168.1.20"), Some(at("192.168.1.20", 1400)));
        assert_eq!(literal_addr("127.0.0.1:5555"), Some(at("127.0.0.1", 5555)));
        assert_eq!(literal_addr("[fe80::1]:1400"), Some(at("fe80::1", 1400)));
        assert_eq!(literal_addr("living-room.local"), None);
    }

    #[test]
    fn a_picture_comes_back_as_bytes_that_are_not_text() {
        let bytes: Vec<u8> = (0..=255u8).collect();
        let url = serve(ok(&bytes), NOW);
        assert_eq!(fetch(&url, own(&url), TIMEOUT, MAX_BYTES).unwrap(), bytes);
    }

    #[test]
    fn a_chunked_picture_is_put_back_together() {
        let r = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\n\xff\xd8\x00\r\n2\r\n\x01\xfe\r\n0\r\n\r\n".to_vec();
        let url = serve(r, NOW);
        assert_eq!(fetch(&url, own(&url), TIMEOUT, MAX_BYTES).unwrap(), vec![0xff, 0xd8, 0x00, 0x01, 0xfe]);
    }

    #[test]
    fn an_answer_that_is_not_200_is_no_picture() {
        let url = serve(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".to_vec(), NOW);
        assert!(fetch(&url, own(&url), TIMEOUT, MAX_BYTES).is_err());
        let url = serve(b"HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/\r\n\r\n".to_vec(), NOW);
        assert!(fetch(&url, own(&url), TIMEOUT, MAX_BYTES).is_err(), "redirects are not followed");
        let url = serve(ok(b""), NOW);
        assert!(fetch(&url, own(&url), TIMEOUT, MAX_BYTES).is_err(), "an empty body is no picture");
    }

    #[test]
    fn a_picture_over_the_limit_is_refused() {
        let url = serve(ok(&vec![7u8; 10_000]), NOW);
        assert!(fetch(&url, own(&url), TIMEOUT, 9_999).is_err());
        let url = serve(ok(&vec![7u8; 10_000]), NOW);
        assert_eq!(fetch(&url, own(&url), TIMEOUT, 10_000).unwrap().len(), 10_000, "exactly the limit is fine");
        // a flood with no end stops at the limit instead of filling memory
        let url = serve(ok(&vec![7u8; 100_000]), NOW);
        assert!(fetch(&url, own(&url), TIMEOUT, 1_000).is_err());
    }

    #[test]
    fn a_host_that_goes_quiet_is_given_up_on() {
        let url = serve(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nab".to_vec(), Duration::from_secs(3));
        let t = Instant::now();
        assert!(fetch(&url, own(&url), Duration::from_millis(300), MAX_BYTES).is_err());
        assert!(t.elapsed() < Duration::from_secs(2), "the deadline holds");
    }

    // the https part: tests talk to a stand-in on this computer with an agent that allows http, and to a fake for the rest

    fn web_get(url: &str, within: Duration, max: u64) -> R<Vec<u8>> {
        get_with(&agent(within, false), url, max)
    }

    #[test]
    fn the_web_agent_is_https_only_and_follows_no_redirect() {
        let a = agent(TIMEOUT, true);
        assert!(a.config().https_only());
        assert_eq!(a.config().max_redirects(), 0);
        // a plain http address is refused without a connection, the real getter checks the host too
        let t = Instant::now();
        assert!(get_with(&a, "http://127.0.0.1:1/image/a", MAX_BYTES).is_err());
        assert!(SpotifyServer.get("http://i.scdn.co/image/a", TIMEOUT, MAX_BYTES).is_err());
        assert!(SpotifyServer.get("https://i.scdn.co.evil.example/image/a", TIMEOUT, MAX_BYTES).is_err());
        assert!(t.elapsed() < Duration::from_millis(500));
    }

    #[test]
    fn a_web_picture_is_taken_when_the_answer_is_200() {
        let url = serve(ok(b"pic"), NOW);
        assert_eq!(web_get(&url, TIMEOUT, MAX_BYTES).unwrap(), b"pic");
    }

    #[test]
    fn a_web_answer_that_is_not_a_picture_is_refused() {
        for reply in [&b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n"[..], b"HTTP/1.1 500 Oops\r\nContent-Length: 2\r\n\r\nno"] {
            let url = serve(reply.to_vec(), NOW);
            assert!(web_get(&url, TIMEOUT, MAX_BYTES).is_err());
        }
        let url = serve(ok(b""), NOW);
        assert!(web_get(&url, TIMEOUT, MAX_BYTES).is_err(), "an empty body is no picture");
    }

    #[test]
    fn a_web_redirect_is_not_followed() {
        // a second server stands in for the place it points at: it must never be asked
        let other = TcpListener::bind("127.0.0.1:0").unwrap();
        other.set_nonblocking(true).unwrap();
        let to = other.local_addr().unwrap();
        let url = serve(format!("HTTP/1.1 302 Found\r\nLocation: http://{to}/x\r\nContent-Length: 0\r\n\r\n").into_bytes(), NOW);
        assert!(web_get(&url, TIMEOUT, MAX_BYTES).is_err());
        thread::sleep(Duration::from_millis(100));
        assert!(other.accept().is_err(), "nobody knocked on the place the redirect named");
    }

    #[test]
    fn a_web_picture_over_the_limit_is_refused() {
        let url = serve(ok(&vec![7u8; 10_000]), NOW);
        assert!(web_get(&url, TIMEOUT, 9_999).is_err());
        let url = serve(ok(&vec![7u8; 10_000]), NOW);
        assert_eq!(web_get(&url, TIMEOUT, 10_000).unwrap().len(), 10_000, "exactly the limit is fine");
        // no length given and no end: it stops at the limit
        let url = serve(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n".iter().copied().chain(std::iter::repeat_n(7u8, 100_000)).collect(), NOW);
        assert!(web_get(&url, TIMEOUT, 1_000).is_err());
    }

    #[test]
    fn a_web_host_that_goes_quiet_is_given_up_on() {
        let url = serve(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nab".to_vec(), Duration::from_secs(3));
        let t = Instant::now();
        assert!(web_get(&url, Duration::from_millis(300), MAX_BYTES).is_err());
        assert!(t.elapsed() < Duration::from_secs(2), "the deadline holds for the body too");
        // and a host that never answers at all
        let silent = serve(Vec::new(), Duration::from_secs(3));
        let t = Instant::now();
        assert!(web_get(&silent, Duration::from_millis(300), MAX_BYTES).is_err());
        assert!(t.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn the_errors_never_hold_the_address() {
        let url = serve(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".to_vec(), NOW);
        let secret = format!("{url}?sn=SECRET");
        for r in [web_get(&secret, TIMEOUT, MAX_BYTES), web_get("http://127.0.0.1:1/x?sn=SECRET", Duration::from_millis(300), MAX_BYTES)] {
            assert!(!r.unwrap_err().to_string().contains("SECRET"));
        }
    }

    use std::sync::Mutex;

    /// Stands in for the internet: gives `reply` and notes every address it was asked for.
    struct FakeWeb {
        reply: Result<Vec<u8>, &'static str>,
        asked: Mutex<Vec<String>>,
        /// The time each of those was given.
        within: Mutex<Vec<Duration>>,
    }
    impl FakeWeb {
        fn new(reply: Result<Vec<u8>, &'static str>) -> FakeWeb {
            FakeWeb { reply, asked: Mutex::new(Vec::new()), within: Mutex::new(Vec::new()) }
        }
        fn given(&self) -> Vec<Duration> {
            self.within.lock().unwrap().clone()
        }
        fn asked(&self) -> Vec<String> {
            self.asked.lock().unwrap().clone()
        }
    }
    impl WebPicture for FakeWeb {
        fn get(&self, url: &str, within: Duration, _: u64) -> R<Vec<u8>> {
            self.asked.lock().unwrap().push(url.to_string());
            self.within.lock().unwrap().push(within);
            self.reply.clone().map_err(|e| e.into())
        }
    }

    const SPOTIFY: &str = "https://i.scdn.co/image/ab67616d";

    #[test]
    fn a_404_from_the_speaker_is_followed_by_spotifys_picture() {
        let gone = serve(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".to_vec(), NOW);
        let web = FakeWeb::new(Ok(b"cover".to_vec()));
        let got = fetch_first(&[ArtAddress::Speaker(gone.clone()), ArtAddress::Web(SPOTIFY.into())], Some(own(&gone)), &web, TIMEOUT, MAX_BYTES);
        assert_eq!(got.unwrap(), b"cover");
        assert_eq!(web.asked(), vec![SPOTIFY.to_string()]);
    }

    #[test]
    fn a_picture_from_the_speaker_means_the_internet_is_not_asked() {
        let url = serve(ok(b"own"), NOW);
        let web = FakeWeb::new(Ok(b"cover".to_vec()));
        assert_eq!(fetch_first(&[ArtAddress::Speaker(url.clone()), ArtAddress::Web(SPOTIFY.into())], Some(own(&url)), &web, TIMEOUT, MAX_BYTES).unwrap(), b"own");
        assert!(web.asked().is_empty());
    }

    #[test]
    fn both_failing_is_an_error_and_a_speaker_without_an_ip_number_goes_straight_to_the_web() {
        let gone = serve(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".to_vec(), NOW);
        let web = FakeWeb::new(Err("no answer"));
        assert!(fetch_first(&[ArtAddress::Speaker(gone.clone()), ArtAddress::Web(SPOTIFY.into())], Some(own(&gone)), &web, TIMEOUT, MAX_BYTES).is_err());
        assert_eq!(web.asked().len(), 1);
        assert!(fetch_first(&[], None, &web, TIMEOUT, MAX_BYTES).is_err());
        let web = FakeWeb::new(Ok(b"cover".to_vec()));
        assert_eq!(fetch_first(&[ArtAddress::Speaker("http://192.168.1.20:1400/x".into()), ArtAddress::Web(SPOTIFY.into())], None, &web, TIMEOUT, MAX_BYTES).unwrap(), b"cover");
    }

    #[test]
    fn a_web_address_that_is_not_spotifys_never_reaches_the_getter() {
        let web = FakeWeb::new(Ok(b"cover".to_vec()));
        for u in ["http://i.scdn.co/image/a", "https://i.scdn.co.evil.example/image/a", "https://example.com/a", "https://user@i.scdn.co/image/a", "https://i.scdn.co:8443/image/a", "http://127.0.0.1:1400/x"] {
            assert!(fetch_first(&[ArtAddress::Web(u.into())], None, &web, TIMEOUT, MAX_BYTES).is_err(), "{u}");
        }
        assert!(web.asked().is_empty());
    }

    #[test]
    fn a_slow_speaker_gets_half_the_time_and_spotify_gets_the_rest() {
        let slow = serve(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nab".to_vec(), Duration::from_secs(3));
        let web = FakeWeb::new(Ok(b"cover".to_vec()));
        let t = Instant::now();
        let got = fetch_first(&[ArtAddress::Speaker(slow.clone()), ArtAddress::Web(SPOTIFY.into())], Some(own(&slow)), &web, Duration::from_millis(600), MAX_BYTES);
        assert_eq!(got.unwrap(), b"cover", "the speaker gave up and the picture server was asked");
        let spent = t.elapsed();
        assert!(spent >= Duration::from_millis(250) && spent < Duration::from_millis(500), "the speaker had about half of 600 ms: {spent:?}");
        assert_eq!(web.asked(), vec![SPOTIFY.to_string()]);
        let given = web.given()[0];
        assert!(given > Duration::from_millis(150) && given <= Duration::from_millis(350), "the picture server got what was left, about half: {given:?}");
    }

    #[test]
    fn a_speaker_with_nothing_after_it_may_use_the_whole_time() {
        let slow = serve(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nab".to_vec(), Duration::from_secs(3));
        let web = FakeWeb::new(Ok(b"cover".to_vec()));
        let t = Instant::now();
        assert!(fetch_first(&[ArtAddress::Speaker(slow.clone())], Some(own(&slow)), &web, Duration::from_millis(600), MAX_BYTES).is_err());
        let spent = t.elapsed();
        assert!(spent >= Duration::from_millis(500) && spent < Duration::from_secs(2), "all 600 ms, then it gives up: {spent:?}");
        assert!(web.asked().is_empty());
    }

    #[test]
    fn one_deadline_holds_for_every_address() {
        let slow = serve(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nab".to_vec(), Duration::from_secs(3));
        let web = FakeWeb::new(Err("no answer"));
        let t = Instant::now();
        // the speaker eats half and the picture server fails at once: the whole is never more than the one deadline
        assert!(fetch_first(&[ArtAddress::Speaker(slow.clone()), ArtAddress::Web(SPOTIFY.into())], Some(own(&slow)), &web, Duration::from_millis(300), MAX_BYTES).is_err());
        assert!(t.elapsed() < Duration::from_secs(2));
        assert_eq!(web.asked(), vec![SPOTIFY.to_string()]);
    }

    #[test]
    fn only_https_addresses_are_used_as_the_fallback_after_the_speaker() {
        let web = FakeWeb::new(Ok(b"cover".to_vec()));
        let gone = serve(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".to_vec(), Duration::ZERO);
        // the same host and path, with the scheme changed or hidden: none of these may reach the getter
        for u in ["http://i.scdn.co/image/ab67616d", "HTTP://i.scdn.co/image/ab67616d", "ftp://i.scdn.co/image/ab67616d", "//i.scdn.co/image/ab67616d", "i.scdn.co/image/ab67616d", " http://i.scdn.co/image/ab67616d"] {
            assert!(fetch_first(&[ArtAddress::Speaker(gone.clone()), ArtAddress::Web(u.into())], Some(own(&gone)), &web, TIMEOUT, MAX_BYTES).is_err(), "{u}");
        }
        assert!(web.asked().is_empty(), "{:?}", web.asked());
        // https, in any case, is the one that is asked
        for u in [SPOTIFY, "HTTPS://I.SCDN.CO/image/ab67616d"] {
            let web = FakeWeb::new(Ok(b"cover".to_vec()));
            assert_eq!(fetch_first(&[ArtAddress::Speaker(gone.clone()), ArtAddress::Web(u.into())], Some(own(&gone)), &web, TIMEOUT, MAX_BYTES).unwrap(), b"cover", "{u}");
            assert_eq!(web.asked().len(), 1, "{u}");
        }
    }

    #[test]
    fn a_dead_address_is_an_error_not_a_hang() {
        assert!(fetch("http://127.0.0.1:1/x", at("127.0.0.1", 1), Duration::from_millis(500), MAX_BYTES).is_err());
    }
}

#[cfg(all(test, feature = "gui"))]
mod decode_tests {
    use super::*;
    use std::io::Cursor;

    fn encoded(w: u32, h: u32, format: image::ImageFormat) -> Vec<u8> {
        let img = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(w, h, image::Rgb([200, 30, 30])));
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    #[test]
    fn png_and_jpeg_decode() {
        let p = decode(&encoded(40, 20, image::ImageFormat::Png)).unwrap();
        assert_eq!((p.size, p.rgba.len()), ([40, 20], 40 * 20 * 4));
        assert_eq!(decode(&encoded(40, 20, image::ImageFormat::Jpeg)).unwrap().size, [40, 20]);
    }

    #[test]
    fn big_pictures_are_shrunk_and_keep_their_shape() {
        let p = decode(&encoded(1024, 512, image::ImageFormat::Png)).unwrap();
        assert_eq!((p.size, p.rgba.len()), ([256, 128], 256 * 128 * 4));
    }

    #[test]
    fn something_that_is_not_a_picture_is_nothing() {
        assert!(decode(b"").is_none());
        assert!(decode(b"<html>not found</html>").is_none());
        let mut cut = encoded(40, 20, image::ImageFormat::Png);
        cut.truncate(30);
        assert!(decode(&cut).is_none(), "a picture cut short is not shown half-drawn");
    }

    #[test]
    fn a_picture_wider_than_the_limit_is_refused() {
        assert!(decode(&encoded(9000, 1, image::ImageFormat::Png)).is_none());
    }
}
