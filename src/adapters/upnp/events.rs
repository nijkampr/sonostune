//! The speaker's own notices (UPnP events), over plain `std`.
//!
//! We open a small web server on our address on the network that reaches the
//! speaker, ask the speaker to send its notices there, and turn each one into
//! a `()`. Live updates never read the notice's content: it only says
//! "something changed", and the caller reads the speaker the way it always
//! did. The text of the last few notices is kept for the one use that does
//! read it (saving the room tuning).
//!
//! The server is as small as it can be. It listens on one address (never on
//! all of them), takes connections from the speaker's address only, and
//! answers a NOTIFY to our secret path with a subscription id (SID) we hold.
//! Everything else is turned away, and what is read is capped in size and time.

use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, sync_channel, Receiver, Sender, SyncSender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use super::http::{endpoint, status_code};
use crate::adapters::fileserver::{base_url, lan_ip_toward_ip, no_route, secret, speaker_ip};
use crate::app::ports::{EventService, Events, Refused, Subscription, MAX_NOTICE, MAX_WATCH_NOTICE};
use crate::app::upnp_off::UpnpOff;
use crate::i18n::msg;
use crate::R;

/// What we ask the speaker for. It may give less.
const ASK: u64 = 600;
const MAX_HEAD: usize = 8 * 1024;
const MAX_BODY: usize = MAX_NOTICE;
/// Notice texts kept for a reader that wants them; older ones are dropped.
const KEPT_BODIES: usize = 4;
/// The text a burst-keeping reader may have waiting, in bytes.
const BURST_BYTES: usize = 32 * 1024 * 1024;
/// The reasons for turned-away notices that are remembered until asked for.
const KEPT_REASONS: usize = 32;
/// A speaker uses one or two at a time.
const MAX_CONNECTIONS: usize = 4;
/// A reader that keeps bursts takes many at once (a speaker sends its notices in parallel); each is a thread that
/// lives for a moment, and the bytes are limited as a whole by `BURST_BYTES`.
const BURST_CONNECTIONS: usize = 64;
/// The whole of one request has to arrive within this.
const READ_FOR: Duration = Duration::from_secs(2);
/// A notice with a SID we don't know yet waits this long (at most) for the
/// SUBSCRIBE answer that carries it: the speaker can send its first notice
/// before we have read that answer.
const HOLD: Duration = Duration::from_millis(1500);
/// One call to the speaker (subscribing, renewing, saying goodbye), all in all.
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
    /// Keep the text of notices in a queue that holds a burst (the limit in bytes), not the few the window needs.
    burst: Option<usize>,
    /// Our address on the network that reaches the speaker. A parameter so a
    /// test can move the computer to another network.
    route: Route,
}

type Route = fn(IpAddr, u16) -> R<IpAddr>;

impl UpnpEvents {
    pub fn new(address: &str) -> Self {
        UpnpEvents { speaker: address.to_string(), burst: None, route: lan_ip_toward_ip }
    }

    /// For a reader that must not lose a notice in a burst (a tuning watch): the text of notices is queued by
    /// size, up to `BURST_BYTES`, not in four slots. A notice that does not fit is turned away and counted as missed.
    pub fn keeping_bursts(mut self) -> Self {
        self.burst = Some(BURST_BYTES);
        self
    }

    /// The same with another limit, so a test does not need megabytes.
    pub fn keeping_bursts_up_to(mut self, bytes: usize) -> Self {
        self.burst = Some(bytes);
        self
    }

    /// Find our address with `route` instead of asking the system.
    pub fn with_route(mut self, route: Route) -> Self {
        self.route = route;
        self
    }
}

impl Events for UpnpEvents {
    fn subscribe(&self, services: &[EventService], cancel: &AtomicBool) -> R<Box<dyn Subscription>> {
        // the name is resolved once: every later step uses this address
        let (host, port) = endpoint(&self.speaker);
        let from = speaker_ip(&self.speaker)?;
        let ip = (self.route)(from, port).map_err(|e| no_route(host, e))?;
        let listener = Listener::start_with(ip, from, self.burst)?;
        let mut sub = UpnpSubscription {
            at: SocketAddr::new(from, port),
            host: super::http::host_port(host, port),
            route: self.route,
            listener,
            held: Vec::new(),
            timeout: Duration::from_secs(ASK),
            ended: false,
        };
        for &service in services {
            // closed in the middle: dropping `sub` lets go of what was got so far
            if cancel.load(Ordering::SeqCst) {
                return Err(msg!("events-closed").into());
            }
            sub.subscribe(service)?;
        }
        Ok(Box::new(sub))
    }
}

struct UpnpSubscription {
    at: SocketAddr,
    /// For the HOST header.
    host: String,
    route: Route,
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
        // while this runs, a notice with a SID we don't know yet is held, not turned away
        let _subscribing = self.listener.subscribing();
        let head = call(self.at, &self.host, "SUBSCRIBE", path_of(service), &[("CALLBACK", &callback), ("NT", "upnp:event"), ("TIMEOUT", &ask)])?;
        let sid = header(&head, "sid").filter(|s| !s.is_empty()).ok_or_else(|| msg!("events-no-id"))?;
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

    fn bodies(&self) -> &Receiver<String> {
        &self.listener.bodies
    }

    fn refused(&self) -> Option<Refused> {
        *self.listener.refused.lock().ok()?
    }

    fn next_body(&self, wait: Duration) -> Result<String, std::sync::mpsc::RecvTimeoutError> {
        let text = self.listener.bodies.recv_timeout(wait)?;
        self.listener.taken(&text);
        Ok(text)
    }

    fn try_body(&self) -> Option<String> {
        let text = self.listener.bodies.try_recv().ok()?;
        self.listener.taken(&text);
        Some(text)
    }

    fn take_refused(&self) -> Vec<Refused> {
        self.listener.reasons.lock().map(|mut r| std::mem::take(&mut *r)).unwrap_or_default()
    }

    fn timeout(&self) -> Duration {
        self.timeout
    }

    fn renew(&mut self) -> R<()> {
        // The speaker keeps sending to the address we gave it. If ours has
        // changed (another Wi-Fi), that is no use: say so, and the caller starts over.
        if (self.route)(self.at.ip(), self.at.port())? != self.listener.ip {
            return Err(msg!("upnp-address-changed").into());
        }
        let ask = format!("Second-{ASK}");
        let mut least: Option<Duration> = None;
        for (service, sid) in &self.held {
            let head = call(self.at, &self.host, "SUBSCRIBE", path_of(*service), &[("SID", sid), ("TIMEOUT", &ask)])?;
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
            let _ = call(self.at, &self.host, "UNSUBSCRIBE", path_of(service), &[("SID", &sid)]);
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

/// One request to the speaker, with `CALL_FOR` for the whole of it (a speaker
/// that trickles bytes doesn't get more); the head of the answer if it said yes.
fn call(at: SocketAddr, host: &str, method: &str, path: &str, headers: &[(&str, &str)]) -> R<String> {
    crate::adapters::demo::refuse()?;
    crate::adapters::demo::refuse_off_computer(&at.ip().to_string())?;
    let until = Instant::now() + CALL_FOR;
    let left = || until.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()).ok_or_else(|| msg!("events-slow"));
    let stopped = |e: std::io::Error| super::http::stopped(host, &e, || msg!("events-slow"));
    let mut s = TcpStream::connect_timeout(&at, left()?).map_err(|e| crate::app::ports::Unreachable { host: host.to_string(), why: crate::i18n::io_reason(&e) })?;
    s.set_write_timeout(Some(left()?)).map_err(stopped)?;
    let mut req = format!("{method} {path} HTTP/1.1\r\nHOST: {host}\r\n");
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("Content-Length: 0\r\nConnection: close\r\n\r\n");
    s.write_all(req.as_bytes()).map_err(stopped)?;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 2048];
    // the head is all we need: no waiting for the speaker to close
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") && buf.len() < MAX_HEAD {
        // a connection that was already reset can refuse a new time limit (macOS): same as a failed read
        s.set_read_timeout(Some(left()?)).map_err(stopped)?;
        match s.read(&mut chunk).map_err(stopped)? {
            0 => break,
            n => buf.extend_from_slice(&chunk[..n]),
        }
    }
    let code = status_code(&buf);
    // a speaker with its UPnP switch off turns every subscription away with a 403
    if code == 403 {
        return Err(Box::new(UpnpOff));
    }
    // a bonded speaker turns a request to listen away like this: not an outage, it only does not let us listen
    if code == 503 && method == "SUBSCRIBE" {
        return Err(Box::new(crate::app::ports::WontListen));
    }
    if code != 200 {
        return Err(msg!("http-answered", method = method, path = path, code = code.to_string()).into());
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

/// The same address, whether it came as IPv4 or as IPv4 inside IPv6.
fn same_ip(a: IpAddr, b: IpAddr) -> bool {
    a.to_canonical() == b.to_canonical()
}

/// The subscription ids we hold, and how many SUBSCRIBE calls are out.
#[derive(Default)]
struct Sids {
    held: HashSet<String>,
    subscribing: usize,
}

type SharedSids = Arc<(Mutex<Sids>, Condvar)>;

/// Alive while a SUBSCRIBE is out; notices with an unknown SID wait for it.
pub struct Subscribing(SharedSids);

impl Drop for Subscribing {
    fn drop(&mut self) {
        if let Ok(mut s) = self.0 .0.lock() {
            s.subscribing = s.subscribing.saturating_sub(1);
        }
        self.0 .1.notify_all();
    }
}

/// The little web server the speaker sends its notices to.
pub struct Listener {
    ip: IpAddr,
    port: u16,
    path: String,
    sids: SharedSids,
    notices: Receiver<()>,
    bodies: Receiver<String>,
    /// The last notice from us that was let in but whose text wasn't kept.
    refused: Arc<Mutex<Option<Refused>>>,
    /// The reason for each notice turned away, until asked for.
    reasons: Arc<Mutex<Vec<Refused>>>,
    /// The bytes of text waiting in a burst queue (None: the few-slot queue).
    queued: Option<Arc<AtomicUsize>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

/// Where a notice that was let in goes.
#[derive(Clone)]
struct Sinks {
    notice: Sender<()>,
    body: BodySink,
}

/// Where the text of a notice goes. Neither ever blocks the speaker's call.
#[derive(Clone)]
enum BodySink {
    /// Bounded: a full channel drops the text.
    Few(SyncSender<String>),
    /// Bounded by bytes: a notice that would take it over the limit is dropped.
    Burst { tx: Sender<String>, queued: Arc<AtomicUsize>, limit: usize },
}

impl BodySink {
    fn put(&self, text: String) {
        match self {
            BodySink::Few(tx) => {
                let _ = tx.try_send(text);
            }
            BodySink::Burst { tx, queued, limit } => {
                if queued.load(Ordering::SeqCst) + text.len() > *limit {
                    return;
                }
                queued.fetch_add(text.len(), Ordering::SeqCst);
                let _ = tx.send(text);
            }
        }
    }
}

/// What the accept loop shares with each connection.
struct Shared {
    path: String,
    sids: SharedSids,
    busy: AtomicUsize,
    /// The biggest notice that is read.
    max_body: usize,
    refused: Arc<Mutex<Option<Refused>>>,
    reasons: Arc<Mutex<Vec<Refused>>>,
}

impl Shared {
    fn refuse(&self, why: Refused) {
        if let Ok(mut all) = self.reasons.lock() {
            if all.len() >= KEPT_REASONS {
                all.remove(0);
            }
            all.push(why);
        }
        if let Ok(mut r) = self.refused.lock() {
            // the biggest one seen is the one worth reporting
            *r = match (*r, why) {
                (Some(Refused::TooBig(old)), Refused::TooBig(new)) => Some(Refused::TooBig(old.max(new))),
                (_, why) => Some(why),
            };
        }
    }
}

impl Shared {
    /// Is this SID ours? An unknown one waits (until `limit`, and at most
    /// `HOLD`) while a SUBSCRIBE is out, because its answer may still be on
    /// its way to us.
    fn knows(&self, sid: Option<&str>, limit: Instant) -> bool {
        let Some(sid) = sid else { return false };
        let (lock, wake) = &*self.sids;
        let Ok(mut s) = lock.lock() else { return false };
        let until = limit.min(Instant::now() + HOLD);
        loop {
            if s.held.contains(sid) {
                return true;
            }
            let Some(left) = until.checked_duration_since(Instant::now()).filter(|_| s.subscribing > 0) else { return false };
            s = match wake.wait_timeout(s, left) {
                Ok((s, _)) => s,
                Err(_) => return false,
            };
        }
    }
}

/// How often an idle listener looks for a connection.
const LOOK_EVERY: Duration = Duration::from_millis(250);
/// A reader that keeps bursts looks this often: the system keeps only 128 waiting connections.
const BURST_LOOK_EVERY: Duration = Duration::from_millis(10);

impl Listener {
    /// Listen on `bind` (one address, a port the system picks) and take
    /// connections from `from` only.
    pub fn start(bind: IpAddr, from: IpAddr) -> R<Listener> {
        Listener::start_with(bind, from, None)
    }

    /// The same, keeping the text of notices in a queue of up to `burst` bytes instead of a few slots.
    pub fn start_with(bind: IpAddr, from: IpAddr, burst: Option<usize>) -> R<Listener> {
        Listener::start_limited(bind, from, burst, if burst.is_some() { BURST_CONNECTIONS } else { MAX_CONNECTIONS })
    }

    fn start_limited(bind: IpAddr, from: IpAddr, burst: Option<usize>, max_connections: usize) -> R<Listener> {
        crate::adapters::demo::refuse()?;
        let socket = TcpListener::bind(SocketAddr::new(bind, 0)).map_err(|e| msg!("events-cant-open-port", why = crate::i18n::io_reason(&e)))?;
        socket.set_nonblocking(true)?;
        let port = socket.local_addr()?.port();
        let path = format!("/notify/{}", secret()?);
        let sids: SharedSids = Arc::default();
        let refused: Arc<Mutex<Option<Refused>>> = Arc::default();
        let reasons: Arc<Mutex<Vec<Refused>>> = Arc::default();
        let shared = Arc::new(Shared { path: path.clone(), sids: sids.clone(), busy: AtomicUsize::new(0), max_body: if burst.is_some() { MAX_WATCH_NOTICE } else { MAX_BODY }, refused: refused.clone(), reasons: reasons.clone() });
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, notices) = channel();
        let queued = burst.map(|_| Arc::new(AtomicUsize::new(0)));
        let (body, bodies) = match (burst, &queued) {
            (Some(limit), Some(queued)) => {
                let (body_tx, bodies) = channel();
                (BodySink::Burst { tx: body_tx, queued: queued.clone(), limit }, bodies)
            }
            _ => {
                let (body_tx, bodies) = sync_channel(KEPT_BODIES);
                (BodySink::Few(body_tx), bodies)
            }
        };
        let sinks = Sinks { notice: tx, body };
        let counts_dropped = burst.is_some();
        let look_every = if counts_dropped { BURST_LOOK_EVERY } else { LOOK_EVERY };
        let quit = stop.clone();
        let thread = thread::spawn(move || {
            // Idle, it looks four times a second; `stop` wakes it at once (unpark), and a stop that can't wake it
            // still ends within one look, so a join here can never hang.
            while !quit.load(Ordering::SeqCst) {
                match socket.accept() {
                    Ok((conn, peer)) => {
                        if !same_ip(peer.ip(), from) {
                            continue;
                        }
                        if shared.busy.load(Ordering::SeqCst) >= max_connections {
                            // dropped: closed without a word. A reader that keeps bursts is told it lost one.
                            if counts_dropped {
                                let _ = sinks.notice.send(());
                            }
                            continue;
                        }
                        shared.busy.fetch_add(1, Ordering::SeqCst);
                        let (s, sinks) = (shared.clone(), sinks.clone());
                        thread::spawn(move || {
                            // a socket from a non-blocking listener can be non-blocking too
                            if conn.set_nonblocking(false).is_ok() {
                                handle(conn, &s, &sinks);
                            }
                            s.busy.fetch_sub(1, Ordering::SeqCst);
                        });
                    }
                    Err(_) => thread::park_timeout(look_every),
                }
            }
        });
        Ok(Listener { ip: bind, port, path, sids, notices, bodies, refused, reasons, queued, stop, thread: Some(thread) })
    }

    /// The text of a notice was taken from the queue: its bytes are free again.
    fn taken(&self, text: &str) {
        if let Some(q) = &self.queued {
            // one reader takes the text, so the count is never less than what is taken
            q.fetch_sub(text.len().min(q.load(Ordering::SeqCst)), Ordering::SeqCst);
        }
    }

    /// Where the speaker is to send notices.
    pub fn callback(&self) -> String {
        format!("{}{}{}", base_url(self.ip), self.port, self.path)
    }

    /// A SUBSCRIBE is going out: until the returned guard is dropped, a notice
    /// with a SID we don't hold yet is held back a moment, not refused.
    pub fn subscribing(&self) -> Subscribing {
        if let Ok(mut s) = self.sids.0.lock() {
            s.subscribing += 1;
        }
        Subscribing(self.sids.clone())
    }

    /// Notices that carry this subscription id are ours.
    pub fn allow(&self, sid: &str) {
        if let Ok(mut s) = self.sids.0.lock() {
            s.held.insert(sid.to_string());
        }
        self.sids.1.notify_all();
    }

    pub fn forget(&self, sid: &str) {
        if let Ok(mut s) = self.sids.0.lock() {
            s.held.remove(sid);
        }
    }

    /// One `()` per notice that was let in.
    pub fn notices(&self) -> &Receiver<()> {
        &self.notices
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            t.thread().unpark();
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

fn handle(mut sock: TcpStream, s: &Shared, sinks: &Sinks) {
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
    // chunked and no length: the body ends with its last chunk, so it is read to there and not answered before
    let chunked = header(&head, "content-length").is_none() && header(&head, "transfer-encoding").is_some_and(|v| v.to_lowercase().contains("chunked"));
    let Ok(len) = header(&head, "content-length").map_or(Ok(0), |v| v.parse::<usize>()) else {
        return reply(sock, "400 Bad Request");
    };
    if len > s.max_body {
        // only a notice that is ours is worth a word to the person: remember how big it was
        if s.knows(header(&head, "sid").as_deref(), until) {
            s.refuse(Refused::TooBig(len));
        }
        return reply(sock, "413 Content Too Large");
    }
    // the body is taken before any answer, so the speaker doesn't see a reset
    let body = if chunked {
        // a little more than the cap is read, so a body just over it is told apart from one that is only framed
        while !super::http::complete(&buf) {
            if buf.len() > end + 4 + s.max_body + MAX_HEAD {
                if s.knows(header(&head, "sid").as_deref(), until) {
                    s.refuse(Refused::TooBig(buf.len() - end - 4));
                }
                return reply(sock, "413 Content Too Large");
            }
            if read_more(&mut sock, &mut buf, until).is_none() {
                return;
            }
        }
        let body = super::http::body_bytes(&buf);
        if body.len() > s.max_body {
            if s.knows(header(&head, "sid").as_deref(), until) {
                s.refuse(Refused::TooBig(body.len()));
            }
            return reply(sock, "413 Content Too Large");
        }
        body
    } else {
        while buf.len() < end + 4 + len {
            if read_more(&mut sock, &mut buf, until).is_none() {
                return;
            }
        }
        buf[end + 4..end + 4 + len].to_vec()
    };
    if !s.knows(header(&head, "sid").as_deref(), until) {
        return reply(sock, "412 Precondition Failed");
    }
    // the text goes first, so whoever wakes on the `()` can find it; as it came, or not at all
    match String::from_utf8(body) {
        Ok(text) => {
            sinks.body.put(text);
        }
        Err(_) => s.refuse(Refused::NotText),
    }
    let _ = sinks.notice.send(());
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
    fn a_notice_sent_in_chunks_without_a_length_is_read_whole_before_the_answer() {
        let (l, at) = up();
        let body = "<e:propertyset>RoomCalibrationID</e:propertyset>";
        let head = format!("NOTIFY {} HTTP/1.1\r\nHOST: x\r\nNT: upnp:event\r\nNTS: upnp:propchange\r\nSID: uuid:one\r\nSEQ: 0\r\nTransfer-Encoding: chunked\r\n\r\n", l.path);
        let raw = format!("{head}{:x}\r\n{body}\r\n0\r\n\r\n", body.len());
        assert_eq!(send(at, raw.as_bytes()), "HTTP/1.1 200 OK");
        assert_eq!(l.bodies.try_recv().unwrap(), body);
        assert!(heard(&l));
    }

    #[test]
    fn the_text_of_a_notice_comes_before_its_wake_up_and_only_for_notices_let_in() {
        let (l, at) = up();
        assert_eq!(send(at, &notify(&l, "uuid:stranger", "not ours")), "HTTP/1.1 412 Precondition Failed");
        assert!(l.bodies.try_recv().is_err(), "a refused notice leaves no text");
        assert_eq!(send(at, &notify(&l, "uuid:one", "<e:propertyset>ours</e:propertyset>")), "HTTP/1.1 200 OK");
        assert_eq!(l.bodies.try_recv().unwrap(), "<e:propertyset>ours</e:propertyset>");
        assert!(heard(&l));
    }

    #[test]
    fn a_burst_queue_keeps_more_than_four_notices_in_order_and_frees_room_as_they_are_taken() {
        let l = Listener::start_with(ip(), ip(), Some(1_000_000)).unwrap();
        l.allow("uuid:one");
        let at = SocketAddr::new(ip(), l.port);
        for n in 0..30 {
            assert_eq!(send(at, &notify(&l, "uuid:one", &format!("n{n}"))), "HTTP/1.1 200 OK");
        }
        let kept: Vec<String> = l.bodies.try_iter().collect();
        assert_eq!(kept.len(), 30, "the few-slot queue would have kept four");
        assert!(kept.iter().enumerate().all(|(i, t)| *t == format!("n{i}")));
        assert!(l.queued.as_ref().unwrap().load(Ordering::SeqCst) > 0);
        for t in &kept {
            l.taken(t);
        }
        assert_eq!(l.queued.as_ref().unwrap().load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_burst_queue_is_limited_by_bytes_and_never_holds_up_the_speaker() {
        let l = Listener::start_with(ip(), ip(), Some(10)).unwrap();
        l.allow("uuid:one");
        let at = SocketAddr::new(ip(), l.port);
        for body in ["aaaa", "bbbb", "cccc", "dd"] {
            assert_eq!(send(at, &notify(&l, "uuid:one", body)), "HTTP/1.1 200 OK", "answered even when not kept");
        }
        let kept: Vec<String> = l.bodies.try_iter().collect();
        assert_eq!(kept, ["aaaa", "bbbb", "dd"], "cccc did not fit in 10 bytes; dd did");
        // every notice woke the reader, so it can count what it did not get
        assert_eq!(l.notices().try_iter().count(), 4);
    }

    fn burst_subscription(l: Listener, at: SocketAddr) -> UpnpSubscription {
        UpnpSubscription { at, host: "x".into(), route: lan_ip_toward_ip, listener: l, held: Vec::new(), timeout: Duration::from_secs(1), ended: true }
    }

    #[test]
    fn the_bytes_of_a_burst_queue_are_free_again_when_a_reader_takes_the_text() {
        let l = Listener::start_with(ip(), ip(), Some(1_000_000)).unwrap();
        l.allow("uuid:one");
        let at = SocketAddr::new(ip(), l.port);
        for n in 0..3 {
            assert_eq!(send(at, &notify(&l, "uuid:one", &format!("notice {n}"))), "HTTP/1.1 200 OK");
        }
        let queued = l.queued.clone().unwrap();
        assert_eq!(queued.load(Ordering::SeqCst), 3 * "notice 0".len());
        let sub = burst_subscription(l, at);
        assert_eq!(sub.next_body(Duration::from_secs(1)).unwrap(), "notice 0");
        assert_eq!(sub.try_body().as_deref(), Some("notice 1"));
        assert_eq!(sub.try_body().as_deref(), Some("notice 2"));
        assert_eq!(queued.load(Ordering::SeqCst), 0, "a counter that leaks would turn everything away after 32 MiB");
    }

    #[test]
    fn fifty_notices_at_once_are_all_answered_kept_and_counted() {
        let l = Listener::start_with(ip(), ip(), Some(10_000_000)).unwrap();
        l.allow("uuid:one");
        let at = SocketAddr::new(ip(), l.port);
        let start = Arc::new(std::sync::Barrier::new(50));
        let senders: Vec<_> = (0..50)
            .map(|n| {
                let (start, raw) = (start.clone(), notify(&l, "uuid:one", &format!("n{n}")));
                thread::spawn(move || {
                    start.wait();
                    send(at, &raw)
                })
            })
            .collect();
        for s in senders {
            assert_eq!(s.join().unwrap(), "HTTP/1.1 200 OK");
        }
        assert_eq!(l.notices().try_iter().count(), 50, "every notice woke the reader");
        let mut kept: Vec<String> = l.bodies.try_iter().collect();
        kept.sort();
        let mut all: Vec<String> = (0..50).map(|n| format!("n{n}")).collect();
        all.sort();
        assert_eq!(kept, all, "and none of the texts was lost");
    }

    #[test]
    fn a_connection_that_is_turned_away_for_being_busy_still_counts_as_a_notice_that_was_missed() {
        let l = Listener::start_limited(ip(), ip(), Some(1_000_000), 2).unwrap();
        l.allow("uuid:one");
        let at = SocketAddr::new(ip(), l.port);
        let idle: Vec<TcpStream> = (0..2).map(|_| TcpStream::connect(at).unwrap()).collect();
        thread::sleep(Duration::from_millis(600));
        assert_eq!(send(at, &notify(&l, "uuid:one", "late")), "", "closed without an answer");
        assert_eq!(l.notices().recv_timeout(Duration::from_secs(1)), Ok(()), "but the reader is told one came");
        assert!(l.bodies.try_recv().is_err(), "with no text, so it counts as missed");
        drop(idle);
        // the window's listener keeps its own limit and does not count
        let w = Listener::start_limited(ip(), ip(), None, 2).unwrap();
        w.allow("uuid:one");
        let wat = SocketAddr::new(ip(), w.port);
        let idle: Vec<TcpStream> = (0..2).map(|_| TcpStream::connect(wat).unwrap()).collect();
        thread::sleep(Duration::from_millis(600));
        assert_eq!(send(wat, &notify(&w, "uuid:one", "late")), "");
        assert!(w.notices().recv_timeout(Duration::from_millis(300)).is_err());
        drop(idle);
    }

    #[test]
    fn a_burst_listener_takes_a_bigger_notice_than_the_window_does_but_not_without_limit() {
        let l = Listener::start_with(ip(), ip(), Some(BURST_BYTES)).unwrap();
        l.allow("uuid:one");
        let at = SocketAddr::new(ip(), l.port);
        let body = "a".repeat(3 * 1024 * 1024);
        assert_eq!(send(at, &notify(&l, "uuid:one", &body)), "HTTP/1.1 200 OK");
        assert_eq!(l.bodies.try_recv().unwrap().len(), body.len());
        let big = format!("NOTIFY {} HTTP/1.1\r\nHOST: x\r\nSID: uuid:one\r\nContent-Length: {}\r\n\r\n", l.path, MAX_WATCH_NOTICE + 1);
        assert_eq!(send(at, big.as_bytes()), "HTTP/1.1 413 Content Too Large");
        assert_eq!(*l.refused.lock().unwrap(), Some(Refused::TooBig(MAX_WATCH_NOTICE + 1)));
        // the window's listener still takes no more than 1 MiB
        let (w, wat) = up();
        assert_eq!(send(wat, &notify(&w, "uuid:one", &body)), "HTTP/1.1 413 Content Too Large");
    }

    #[test]
    fn each_turned_away_notice_has_its_own_reason_until_it_is_asked_for() {
        let (l, at) = up();
        let big = format!("NOTIFY {} HTTP/1.1\r\nHOST: x\r\nSID: uuid:one\r\nContent-Length: {}\r\n\r\n", l.path, MAX_BODY + 7);
        assert_eq!(send(at, big.as_bytes()), "HTTP/1.1 413 Content Too Large");
        let raw = format!("NOTIFY {} HTTP/1.1\r\nHOST: x\r\nSID: uuid:one\r\nContent-Length: 2\r\n\r\n", l.path);
        let mut bytes = raw.into_bytes();
        bytes.extend_from_slice(&[0xff, 0xfe]);
        assert_eq!(send(at, &bytes), "HTTP/1.1 200 OK");
        let sub = UpnpSubscription { at, host: "x".into(), route: lan_ip_toward_ip, listener: l, held: Vec::new(), timeout: Duration::from_secs(1), ended: true };
        assert_eq!(sub.take_refused(), [Refused::TooBig(MAX_BODY + 7), Refused::NotText]);
        assert!(sub.take_refused().is_empty(), "asked once, told once");
    }

    #[test]
    fn a_reader_that_never_looks_costs_nothing_and_keeps_the_oldest_few() {
        let (l, at) = up();
        for n in 0..KEPT_BODIES + 3 {
            assert_eq!(send(at, &notify(&l, "uuid:one", &format!("n{n}"))), "HTTP/1.1 200 OK", "the speaker is never held up");
        }
        let kept: Vec<String> = l.bodies.try_iter().collect();
        assert_eq!(kept, ["n0", "n1", "n2", "n3"]);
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
        let stranger = format!("NOTIFY {} HTTP/1.1\r\nSID: uuid:stranger\r\nContent-Length: {}\r\n\r\n", l.path, MAX_BODY + 7);
        assert_eq!(send(at, stranger.as_bytes()), "HTTP/1.1 413 Content Too Large");
        assert_eq!(*l.refused.lock().unwrap(), None, "a notice that is not ours is not worth a word");
        let big = format!("NOTIFY {} HTTP/1.1\r\nSID: uuid:one\r\nContent-Length: {}\r\n\r\n", l.path, MAX_BODY + 1);
        assert_eq!(send(at, big.as_bytes()), "HTTP/1.1 413 Content Too Large");
        assert_eq!(*l.refused.lock().unwrap(), Some(Refused::TooBig(MAX_BODY + 1)), "the size is remembered");
        let junk = format!("NOTIFY {} HTTP/1.1\r\nSID: uuid:one\r\nContent-Length: lots\r\n\r\n", l.path);
        assert_eq!(send(at, junk.as_bytes()), "HTTP/1.1 400 Bad Request");
        // right at the cap is fine
        let body = "a".repeat(MAX_BODY);
        assert_eq!(send(at, &notify(&l, "uuid:one", &body)), "HTTP/1.1 200 OK");
        assert!(heard(&l));
    }

    #[test]
    fn a_notice_that_is_not_text_is_let_in_for_its_wake_up_but_its_text_is_not_kept() {
        let (l, at) = up();
        let mut raw = format!("NOTIFY {} HTTP/1.1\r\nSID: uuid:one\r\nContent-Length: 4\r\n\r\n", l.path).into_bytes();
        raw.extend_from_slice(&[0x61, 0xFF, 0xFE, 0x62]);
        assert_eq!(send(at, &raw), "HTTP/1.1 200 OK");
        assert!(heard(&l), "live updates still hear it");
        assert!(l.bodies.try_recv().is_err());
        assert_eq!(*l.refused.lock().unwrap(), Some(Refused::NotText));
    }

    #[test]
    fn a_big_notice_under_the_cap_is_kept_whole() {
        let (l, at) = up();
        let body = "é".repeat(MAX_BODY / 2 - 10);
        assert_eq!(send(at, &notify(&l, "uuid:one", &body)), "HTTP/1.1 200 OK");
        assert_eq!(l.bodies.try_recv().unwrap(), body);
        assert_eq!(*l.refused.lock().unwrap(), None);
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
    fn a_missing_route_and_a_port_that_cannot_be_opened_say_why_in_the_language_of_the_run() {
        let nl = |f: &dyn Fn() -> String| crate::i18n::tests::in_language("nl", f);
        let route: Route = |_, _| Err(std::io::Error::from(std::io::ErrorKind::NetworkDown).into());
        let said = nl(&|| UpnpEvents::new("127.0.0.1").with_route(route).subscribe(&[], &AtomicBool::new(false)).err().unwrap().to_string());
        assert_eq!(said, "deze computer kan 127.0.0.1 niet bereiken: deze computer zit niet op dat netwerk");
        // an address from the range for examples: this computer never has it
        let said = nl(&|| Listener::start("192.0.2.1".parse().unwrap(), ip()).err().unwrap().to_string());
        assert_eq!(said, nl(&|| msg!("events-cant-open-port", why = msg!("io-reason-no-network"))));
    }

    #[test]
    fn a_request_to_listen_that_breaks_off_is_told_without_the_computers_own_words() {
        let said = |at: SocketAddr, path: &str| call(at, "127.0.0.1", "SUBSCRIBE", path, &[]).unwrap_err();
        let l = TcpListener::bind((LOCAL, 0)).unwrap();
        let at = l.local_addr().unwrap();
        // the system takes the connection and nobody reads or answers: no answer comes, or the request does not fit
        assert_eq!(said(at, "/x").to_string(), msg!("events-slow"));
        assert_eq!(said(at, &"x".repeat(64 * 1024 * 1024)).to_string(), msg!("events-slow"));
        // reset before the answer, and half way through its head
        for first in [&b""[..], b"HTTP/1.1 200 OK\r\nSID: uu"] {
            let at = SocketAddr::new(LOCAL.parse().unwrap(), crate::adapters::upnp::http::tests::serve_then_reset(first));
            assert_eq!(said(at, "/x").to_string(), msg!("http-cut-off", host = "127.0.0.1"), "{first:?}");
        }
        drop(l);
        let e = said(at, "/x");
        assert!(e.downcast_ref::<crate::app::ports::Unreachable>().is_some() && !e.to_string().contains("os error"), "{e}");
    }

    #[test]
    fn stopping_closes_the_port() {
        let (mut l, at) = up();
        l.stop();
        assert!(TcpStream::connect_timeout(&at, Duration::from_millis(500)).is_err());
    }

    #[test]
    fn stopping_is_quick_while_idle() {
        let (mut l, _) = up();
        thread::sleep(Duration::from_millis(100)); // the accept is waiting by now
        let t = Instant::now();
        l.stop();
        // woken at once; even a missed wake-up ends within one look
        assert!(t.elapsed() < Duration::from_secs(1), "stop took {:?}", t.elapsed());
    }

    #[test]
    fn headers_are_found_by_any_spelling() {
        let head = "HTTP/1.1 200 OK\r\nsid: uuid:abc\r\nTimeout: Second-1800";
        assert_eq!(header(head, "sid").as_deref(), Some("uuid:abc"));
        assert_eq!(header(head, "TIMEOUT").as_deref(), Some("Second-1800"));
        assert_eq!(header(head, "callback"), None);
    }

    /// Send a request from another thread; its answer comes back through the handle.
    fn send_later(at: SocketAddr, raw: Vec<u8>) -> JoinHandle<String> {
        thread::spawn(move || send(at, &raw))
    }

    #[test]
    fn a_notice_that_beats_the_subscribe_answer_is_held_and_then_accepted() {
        let l = Listener::start(ip(), ip()).unwrap();
        let at = SocketAddr::new(ip(), l.port);
        let out = l.subscribing(); // the SUBSCRIBE is on its way
        let client = send_later(at, notify(&l, "uuid:late", "x"));
        thread::sleep(Duration::from_millis(300));
        assert!(!heard(&l), "not let in before we know the SID");
        l.allow("uuid:late"); // the answer arrived
        drop(out);
        assert_eq!(client.join().unwrap(), "HTTP/1.1 200 OK");
        assert!(heard(&l));
    }

    #[test]
    fn a_held_notice_with_the_wrong_sid_still_gets_412() {
        let l = Listener::start(ip(), ip()).unwrap();
        let at = SocketAddr::new(ip(), l.port);
        let out = l.subscribing();
        let client = send_later(at, notify(&l, "uuid:stranger", "x"));
        thread::sleep(Duration::from_millis(200));
        l.allow("uuid:ours");
        drop(out);
        assert_eq!(client.join().unwrap(), "HTTP/1.1 412 Precondition Failed", "once the SUBSCRIBE is over it is not ours");
        assert!(!heard(&l));
    }

    #[test]
    fn a_notice_is_held_for_a_while_only() {
        let l = Listener::start(ip(), ip()).unwrap();
        let at = SocketAddr::new(ip(), l.port);
        let _stuck = l.subscribing(); // the SUBSCRIBE never comes back
        let started = Instant::now();
        assert_eq!(send(at, &notify(&l, "uuid:never", "x")), "HTTP/1.1 412 Precondition Failed");
        let took = started.elapsed();
        assert!(took >= Duration::from_millis(1400) && took < READ_FOR + Duration::from_millis(500), "{took:?}");
    }

    #[test]
    fn nothing_is_held_when_no_subscribe_is_out() {
        let (l, at) = up();
        let started = Instant::now();
        assert_eq!(send(at, &notify(&l, "uuid:other", "x")), "HTTP/1.1 412 Precondition Failed");
        assert!(started.elapsed() < Duration::from_millis(500));
    }

    #[test]
    fn the_speaker_counts_as_the_same_address_in_either_spelling() {
        let v4: IpAddr = "192.0.2.7".parse().unwrap();
        assert!(same_ip(v4, "::ffff:192.0.2.7".parse().unwrap()));
        assert!(same_ip("::ffff:192.0.2.7".parse().unwrap(), v4));
        assert!(!same_ip(v4, "::ffff:192.0.2.8".parse().unwrap()));
        assert!(!same_ip(v4, "2001:db8::7".parse().unwrap()));
        // and a client that connects as 127.0.0.1 is let in when we were told ::ffff:127.0.0.1
        let l = Listener::start(ip(), "::ffff:127.0.0.1".parse().unwrap()).unwrap();
        l.allow("uuid:one");
        let at = SocketAddr::new(ip(), l.port);
        assert_eq!(send(at, &notify(&l, "uuid:one", "x")), "HTTP/1.1 200 OK");
    }

    /// A speaker that takes the connection and then does what `behave` says.
    fn odd_speaker(behave: fn(TcpStream)) -> SocketAddr {
        let socket = TcpListener::bind((LOCAL, 0)).unwrap();
        let at = socket.local_addr().unwrap();
        thread::spawn(move || {
            for c in socket.incoming().flatten() {
                thread::spawn(move || behave(c));
            }
        });
        at
    }

    #[test]
    fn a_call_gets_two_seconds_in_all_whatever_the_speaker_does() {
        let silent = odd_speaker(|c| {
            thread::sleep(Duration::from_secs(8));
            drop(c);
        });
        let trickle = odd_speaker(|mut c| {
            for _ in 0..16 {
                if c.write_all(b"x").is_err() {
                    break;
                }
                thread::sleep(Duration::from_millis(500));
            }
        });
        for at in [silent, trickle] {
            let started = Instant::now();
            assert!(call(at, "127.0.0.1", "SUBSCRIBE", "/x", &[]).is_err());
            assert!(started.elapsed() < Duration::from_millis(3200), "{:?}", started.elapsed());
        }
    }

    #[test]
    fn an_answer_with_no_sid_is_not_a_subscription() {
        let ok_without_sid = odd_speaker(|mut c| {
            let _ = c.write_all(b"HTTP/1.1 200 OK\r\nTIMEOUT: Second-600\r\nContent-Length: 0\r\n\r\n");
            thread::sleep(Duration::from_millis(300));
        });
        let events = UpnpEvents::new(&ok_without_sid.to_string());
        assert!(events.subscribe(&[EventService::Transport], &AtomicBool::new(false)).is_err());
    }
}
