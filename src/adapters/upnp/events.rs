//! The speaker's own notices (UPnP events), over plain `std`.
//!
//! We open a small web server on our address on the network that reaches the
//! speaker, ask the speaker to send its notices there, and turn each one into
//! a `()`. The notice's content is never read: it only says "something
//! changed", and the caller reads the speaker the way it always did.
//!
//! The server is as small as it can be. It listens on one address (never on
//! all of them), takes connections from the speaker's address only, and
//! answers a NOTIFY to our secret path with a subscription id (SID) we hold.
//! Everything else is turned away, and what is read is capped in size and time.

use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use super::http::{endpoint, status_code};
use crate::adapters::fileserver::{base_url, lan_ip_toward, secret, speaker_ip};
use crate::app::ports::{EventService, Events, Subscription};
use crate::R;

/// What we ask the speaker for. It may give less.
const ASK: u64 = 600;
const MAX_HEAD: usize = 8 * 1024;
const MAX_BODY: usize = 64 * 1024;
/// A speaker uses one or two at a time.
const MAX_CONNECTIONS: usize = 4;
/// The whole of one request has to arrive within this.
const READ_FOR: Duration = Duration::from_secs(2);
/// Talking to the speaker (subscribing, renewing, saying goodbye).
const CALL_FOR: Duration = Duration::from_secs(2);

fn path_of(service: EventService) -> &'static str {
    match service {
        EventService::Transport => "/MediaRenderer/AVTransport/Event",
        EventService::Rendering => "/MediaRenderer/RenderingControl/Event",
    }
}

/// The speaker at `address`.
pub struct UpnpEvents {
    speaker: String,
}

impl UpnpEvents {
    pub fn new(address: &str) -> Self {
        UpnpEvents { speaker: address.to_string() }
    }
}

impl Events for UpnpEvents {
    fn subscribe(&self, services: &[EventService]) -> R<Box<dyn Subscription>> {
        let (ip, from) = (lan_ip_toward(&self.speaker)?, speaker_ip(&self.speaker)?);
        let listener = Listener::start(ip, from)?;
        let mut sub = UpnpSubscription { speaker: self.speaker.clone(), listener, held: Vec::new(), timeout: Duration::from_secs(ASK), ended: false };
        for &service in services {
            // dropping `sub` on the way out lets go of what was got so far
            sub.subscribe(service)?;
        }
        Ok(Box::new(sub))
    }
}

struct UpnpSubscription {
    speaker: String,
    listener: Listener,
    /// What the speaker gave us: one SID per service.
    held: Vec<(EventService, String)>,
    timeout: Duration,
    ended: bool,
}

impl UpnpSubscription {
    fn subscribe(&mut self, service: EventService) -> R<()> {
        let callback = format!("<{}>", self.listener.callback());
        let ask = format!("Second-{ASK}");
        let head = call(&self.speaker, "SUBSCRIBE", path_of(service), &[("CALLBACK", &callback), ("NT", "upnp:event"), ("TIMEOUT", &ask)])?;
        let sid = header(&head, "sid").ok_or("the speaker gave no subscription id")?;
        // known before anything else, so a notice can't beat us to it
        self.listener.allow(&sid);
        let given = granted(&head);
        self.timeout = if self.held.is_empty() { given } else { self.timeout.min(given) };
        self.held.push((service, sid));
        Ok(())
    }
}

/// How long the speaker said it keeps a subscription ("Second-600").
fn granted(head: &str) -> Duration {
    let secs = header(head, "timeout").and_then(|t| t.strip_prefix("Second-").and_then(|s| s.trim().parse::<u64>().ok()));
    Duration::from_secs(secs.unwrap_or(ASK).max(2))
}

impl Subscription for UpnpSubscription {
    fn changes(&self) -> &Receiver<()> {
        &self.listener.notices
    }

    fn timeout(&self) -> Duration {
        self.timeout
    }

    fn renew(&mut self) -> R<()> {
        let ask = format!("Second-{ASK}");
        let mut least: Option<Duration> = None;
        for (service, sid) in &self.held {
            let head = call(&self.speaker, "SUBSCRIBE", path_of(*service), &[("SID", sid), ("TIMEOUT", &ask)])?;
            let given = granted(&head);
            least = Some(least.map_or(given, |l| l.min(given)));
        }
        if let Some(l) = least {
            self.timeout = l;
        }
        Ok(())
    }

    fn shutdown(&mut self) {
        if std::mem::replace(&mut self.ended, true) {
            return;
        }
        for (service, sid) in std::mem::take(&mut self.held) {
            let _ = call(&self.speaker, "UNSUBSCRIBE", path_of(service), &[("SID", &sid)]);
            self.listener.forget(&sid);
        }
        self.listener.stop();
    }
}

impl Drop for UpnpSubscription {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// One request to the speaker; the head of the answer (status line and
/// headers) if it said yes.
fn call(speaker: &str, method: &str, path: &str, headers: &[(&str, &str)]) -> R<String> {
    let (host, port) = endpoint(speaker);
    let sa = (speaker_ip(speaker)?, port);
    let mut s = TcpStream::connect_timeout(&SocketAddr::from(sa), CALL_FOR).map_err(|e| format!("can't reach {host}: {e}"))?;
    s.set_read_timeout(Some(CALL_FOR))?;
    s.set_write_timeout(Some(CALL_FOR))?;
    let mut req = format!("{method} {path} HTTP/1.1\r\nHOST: {host}:{port}\r\n");
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("Content-Length: 0\r\nConnection: close\r\n\r\n");
    s.write_all(req.as_bytes())?;
    let mut buf = Vec::new();
    s.take(MAX_HEAD as u64).read_to_end(&mut buf)?;
    let code = status_code(&buf);
    if code != 200 {
        return Err(format!("{method} {path} answered HTTP {code}").into());
    }
    let text = String::from_utf8_lossy(&buf).to_string();
    Ok(text.split("\r\n\r\n").next().unwrap_or("").to_string())
}

/// A header's value in the head of a request or an answer (the name in lower case).
fn header(head: &str, name: &str) -> Option<String> {
    head.lines().skip(1).find_map(|l| {
        let (k, v) = l.split_once(':')?;
        (k.trim().eq_ignore_ascii_case(name)).then(|| v.trim().to_string())
    })
}

/// The little web server the speaker sends its notices to.
pub struct Listener {
    ip: IpAddr,
    port: u16,
    path: String,
    sids: Arc<Mutex<HashSet<String>>>,
    notices: Receiver<()>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

/// What the accept loop shares with each connection.
struct Shared {
    path: String,
    sids: Arc<Mutex<HashSet<String>>>,
    busy: AtomicUsize,
}

impl Listener {
    /// Listen on `bind` (one address, a port the system picks) and take
    /// connections from `from` only.
    pub fn start(bind: IpAddr, from: IpAddr) -> R<Listener> {
        let socket = TcpListener::bind(SocketAddr::new(bind, 0)).map_err(|e| format!("couldn't open a port for the speaker's notices: {e}"))?;
        socket.set_nonblocking(true)?;
        let port = socket.local_addr()?.port();
        let path = format!("/notify/{}", secret());
        let sids: Arc<Mutex<HashSet<String>>> = Arc::default();
        let shared = Arc::new(Shared { path: path.clone(), sids: sids.clone(), busy: AtomicUsize::new(0) });
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, notices) = channel();
        let quit = stop.clone();
        let thread = thread::spawn(move || {
            while !quit.load(Ordering::SeqCst) {
                match socket.accept() {
                    Ok((conn, peer)) => {
                        if peer.ip() != from || shared.busy.load(Ordering::SeqCst) >= MAX_CONNECTIONS {
                            continue; // dropped: closed without a word
                        }
                        shared.busy.fetch_add(1, Ordering::SeqCst);
                        let (s, tx) = (shared.clone(), tx.clone());
                        thread::spawn(move || {
                            // a socket from a non-blocking listener can be non-blocking too
                            if conn.set_nonblocking(false).is_ok() {
                                handle(conn, &s, &tx);
                            }
                            s.busy.fetch_sub(1, Ordering::SeqCst);
                        });
                    }
                    Err(_) => thread::sleep(Duration::from_millis(20)),
                }
            }
        });
        Ok(Listener { ip: bind, port, path, sids, notices, stop, thread: Some(thread) })
    }

    /// Where the speaker is to send notices.
    pub fn callback(&self) -> String {
        format!("{}{}{}", base_url(self.ip), self.port, self.path)
    }

    /// Notices that carry this subscription id are ours.
    pub fn allow(&self, sid: &str) {
        if let Ok(mut s) = self.sids.lock() {
            s.insert(sid.to_string());
        }
    }

    pub fn forget(&self, sid: &str) {
        if let Ok(mut s) = self.sids.lock() {
            s.remove(sid);
        }
    }

    /// One `()` per notice that was let in.
    pub fn notices(&self) -> &Receiver<()> {
        &self.notices
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop();
    }
}

fn reply(mut sock: TcpStream, code: &str) {
    let _ = sock.set_write_timeout(Some(READ_FOR));
    let _ = sock.write_all(format!("HTTP/1.1 {code}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes());
    let _ = sock.shutdown(std::net::Shutdown::Write);
}

/// Read more into `buf`, but never past `until`.
fn read_more(sock: &mut TcpStream, buf: &mut Vec<u8>, until: Instant) -> Option<()> {
    let left = until.checked_duration_since(Instant::now()).filter(|d| !d.is_zero())?;
    sock.set_read_timeout(Some(left)).ok()?;
    let mut chunk = [0u8; 2048];
    match sock.read(&mut chunk) {
        Ok(0) | Err(_) => None,
        Ok(n) => {
            buf.extend_from_slice(&chunk[..n]);
            Some(())
        }
    }
}

fn handle(mut sock: TcpStream, s: &Shared, notify: &Sender<()>) {
    let until = Instant::now() + READ_FOR;
    let mut buf = Vec::new();
    let end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        if buf.len() > MAX_HEAD {
            return reply(sock, "431 Request Header Fields Too Large");
        }
        // too slow, gone, or never finished: nothing to answer
        if read_more(&mut sock, &mut buf, until).is_none() {
            return;
        }
    };
    if end > MAX_HEAD {
        return reply(sock, "431 Request Header Fields Too Large");
    }
    let head = String::from_utf8_lossy(&buf[..end]).to_string();
    let mut line = head.lines().next().unwrap_or("").split_whitespace();
    let (method, path) = (line.next().unwrap_or(""), line.next().unwrap_or(""));
    if method != "NOTIFY" {
        return reply(sock, "405 Method Not Allowed");
    }
    if path.split('?').next() != Some(s.path.as_str()) {
        return reply(sock, "404 Not Found");
    }
    let Ok(len) = header(&head, "content-length").map_or(Ok(0), |v| v.parse::<usize>()) else {
        return reply(sock, "400 Bad Request");
    };
    if len > MAX_BODY {
        return reply(sock, "413 Content Too Large");
    }
    let known = header(&head, "sid").is_some_and(|sid| s.sids.lock().is_ok_and(|set| set.contains(&sid)));
    if !known {
        return reply(sock, "412 Precondition Failed");
    }
    // the body is never looked at, but a speaker expects it to be taken
    while buf.len() < end + 4 + len {
        if read_more(&mut sock, &mut buf, until).is_none() {
            return;
        }
    }
    let _ = notify.send(());
    reply(sock, "200 OK");
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCAL: &str = "127.0.0.1";

    fn ip() -> IpAddr {
        LOCAL.parse().unwrap()
    }

    /// A listener that holds the SID `uuid:one`, and where it listens.
    fn up() -> (Listener, SocketAddr) {
        let l = Listener::start(ip(), ip()).unwrap();
        l.allow("uuid:one");
        let at = SocketAddr::new(ip(), l.port);
        (l, at)
    }

    /// Send `raw` and read the status line of the answer ("" if it just closed).
    fn send(at: SocketAddr, raw: &[u8]) -> String {
        let mut c = TcpStream::connect(at).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let _ = c.write_all(raw);
        let mut out = Vec::new();
        let _ = c.read_to_end(&mut out);
        String::from_utf8_lossy(&out).lines().next().unwrap_or("").to_string()
    }

    fn notify(l: &Listener, sid: &str, body: &str) -> Vec<u8> {
        format!("NOTIFY {} HTTP/1.1\r\nHOST: x\r\nNT: upnp:event\r\nNTS: upnp:propchange\r\nSID: {sid}\r\nSEQ: 0\r\nContent-Length: {}\r\n\r\n{body}", l.path, body.len()).into_bytes()
    }

    fn heard(l: &Listener) -> bool {
        l.notices().recv_timeout(Duration::from_millis(300)).is_ok()
    }

    #[test]
    fn a_good_notice_is_answered_200_and_heard() {
        let (l, at) = up();
        assert_eq!(send(at, &notify(&l, "uuid:one", "<e:propertyset/>")), "HTTP/1.1 200 OK");
        assert!(heard(&l));
        assert!(!heard(&l), "once");
    }

    #[test]
    fn it_listens_on_the_one_address_it_was_given() {
        let (l, _) = up();
        assert!(l.callback().starts_with("http://127.0.0.1:"), "{}", l.callback());
        assert!(l.callback().contains("/notify/"));
        assert!(!l.callback().contains("0.0.0.0"));
    }

    #[test]
    fn a_sid_we_dont_hold_is_turned_away_with_412() {
        let (l, at) = up();
        assert_eq!(send(at, &notify(&l, "uuid:other", "x")), "HTTP/1.1 412 Precondition Failed");
        let no_sid = format!("NOTIFY {} HTTP/1.1\r\nContent-Length: 0\r\n\r\n", l.path);
        assert_eq!(send(at, no_sid.as_bytes()), "HTTP/1.1 412 Precondition Failed");
        assert!(!heard(&l));
        // a subscription that ended is not held any more
        l.forget("uuid:one");
        assert_eq!(send(at, &notify(&l, "uuid:one", "x")), "HTTP/1.1 412 Precondition Failed");
        assert!(!heard(&l));
    }

    #[test]
    fn another_method_or_path_is_turned_away() {
        let (l, at) = up();
        let get = format!("GET {} HTTP/1.1\r\nSID: uuid:one\r\n\r\n", l.path);
        assert_eq!(send(at, get.as_bytes()), "HTTP/1.1 405 Method Not Allowed");
        let lower = format!("notify {} HTTP/1.1\r\nSID: uuid:one\r\n\r\n", l.path);
        assert_eq!(send(at, lower.as_bytes()), "HTTP/1.1 405 Method Not Allowed");
        assert_eq!(send(at, b"NOTIFY /notify/guess HTTP/1.1\r\nSID: uuid:one\r\n\r\n"), "HTTP/1.1 404 Not Found");
        assert_eq!(send(at, b"NOTIFY / HTTP/1.1\r\nSID: uuid:one\r\n\r\n"), "HTTP/1.1 404 Not Found");
        assert!(!heard(&l));
    }

    #[test]
    fn a_body_over_the_cap_is_refused_before_it_is_read() {
        let (l, at) = up();
        let big = format!("NOTIFY {} HTTP/1.1\r\nSID: uuid:one\r\nContent-Length: {}\r\n\r\n", l.path, MAX_BODY + 1);
        assert_eq!(send(at, big.as_bytes()), "HTTP/1.1 413 Content Too Large");
        let junk = format!("NOTIFY {} HTTP/1.1\r\nSID: uuid:one\r\nContent-Length: lots\r\n\r\n", l.path);
        assert_eq!(send(at, junk.as_bytes()), "HTTP/1.1 400 Bad Request");
        // right at the cap is fine
        let body = "a".repeat(MAX_BODY);
        assert_eq!(send(at, &notify(&l, "uuid:one", &body)), "HTTP/1.1 200 OK");
        assert!(heard(&l));
    }

    #[test]
    fn headers_over_the_cap_are_refused() {
        let (l, at) = up();
        let fat = format!("NOTIFY {} HTTP/1.1\r\nSID: uuid:one\r\nX-Fat: {}\r\n\r\n", l.path, "a".repeat(MAX_HEAD));
        assert_eq!(send(at, fat.as_bytes()), "HTTP/1.1 431 Request Header Fields Too Large");
        assert!(!heard(&l));
    }

    #[test]
    fn a_body_that_never_finishes_is_not_let_in() {
        let (l, at) = up();
        let promised = format!("NOTIFY {} HTTP/1.1\r\nSID: uuid:one\r\nContent-Length: 50\r\n\r\nshort", l.path);
        let started = Instant::now();
        assert_eq!(send(at, promised.as_bytes()), "", "closed with no answer");
        assert!(started.elapsed() >= Duration::from_millis(1500) && started.elapsed() < Duration::from_secs(4));
        assert!(!heard(&l));
    }

    #[test]
    fn a_slow_client_is_cut_off_and_does_not_block_the_next() {
        let (l, at) = up();
        // trickles one byte every half second: never finishes in 2 s
        let mut slow = TcpStream::connect(at).unwrap();
        let started = Instant::now();
        let trickle = thread::spawn(move || {
            for b in b"NOTIFY /notify/x HTTP/1.1\r\n".iter() {
                if slow.write_all(&[*b]).is_err() {
                    break;
                }
                thread::sleep(Duration::from_millis(500));
            }
            slow
        });
        assert_eq!(send(at, &notify(&l, "uuid:one", "x")), "HTTP/1.1 200 OK", "a second client is served meanwhile");
        let slow = trickle.join().unwrap();
        let mut rest = Vec::new();
        let _ = slow.set_read_timeout(Some(Duration::from_secs(2)));
        let _ = (&slow).read_to_end(&mut rest);
        assert!(rest.is_empty(), "no answer for the slow one");
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_connection_from_any_other_address_is_dropped_unanswered() {
        // we only take 192.0.2.1 (a documentation address); the client is 127.0.0.1
        let l = Listener::start(ip(), "192.0.2.1".parse().unwrap()).unwrap();
        l.allow("uuid:one");
        let at = SocketAddr::new(ip(), l.port);
        assert_eq!(send(at, &notify(&l, "uuid:one", "x")), "");
        assert!(!heard(&l));
    }

    #[test]
    fn only_a_few_connections_are_served_at_once() {
        let (l, at) = up();
        // fill every slot with a client that says nothing
        let idle: Vec<TcpStream> = (0..MAX_CONNECTIONS).map(|_| TcpStream::connect(at).unwrap()).collect();
        thread::sleep(Duration::from_millis(200));
        assert_eq!(send(at, &notify(&l, "uuid:one", "x")), "", "the fifth is dropped");
        drop(idle);
        thread::sleep(Duration::from_millis(2500));
        assert_eq!(send(at, &notify(&l, "uuid:one", "x")), "HTTP/1.1 200 OK", "room again once they are gone");
    }

    #[test]
    fn stopping_closes_the_port() {
        let (mut l, at) = up();
        l.stop();
        assert!(TcpStream::connect_timeout(&at, Duration::from_millis(500)).is_err());
    }

    #[test]
    fn headers_are_found_by_any_spelling() {
        let head = "HTTP/1.1 200 OK\r\nsid: uuid:abc\r\nTimeout: Second-1800";
        assert_eq!(header(head, "sid").as_deref(), Some("uuid:abc"));
        assert_eq!(header(head, "TIMEOUT").as_deref(), Some("Second-1800"));
        assert_eq!(header(head, "callback"), None);
    }
}
