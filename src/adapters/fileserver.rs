//! Serving a local file (or a sound made in memory) to a Sonos speaker.
//!
//! A small blocking HTTP/1.1 server, one thread per connection, built for the
//! things Sonos is picky about: always a `Content-Length`, byte ranges
//! answered with `206 Partial Content`, never chunked transfer encoding (the
//! speaker buffers that harder) and the file as it is, no transcoding. It
//! also times the gap between starting and the speaker's first request, so
//! the startup delay is measured, not guessed.
//!
//! It answers only on the paths it hands out; anything else is a 404. A list
//! of files is served under a secret and the file's place in the list
//! (`/<secret>/3.flac`), never by a path the request names.

use std::fs::File;
use std::io::{BufRead, BufReader, Cursor, Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use super::upnp::http::endpoint;
use crate::app::ports::{MediaHost, Served, ServedList};
use crate::i18n::msg;
use crate::R;

#[derive(Clone)]
enum Body {
    File(PathBuf),
    Memory(Arc<Vec<u8>>),
}

impl Body {
    fn len(&self) -> std::io::Result<u64> {
        match self {
            Body::File(p) => Ok(std::fs::metadata(p)?.len()),
            Body::Memory(b) => Ok(b.len() as u64),
        }
    }

    fn open(&self) -> std::io::Result<Box<dyn ReadSeek>> {
        Ok(match self {
            Body::File(p) => Box::new(File::open(p)?),
            Body::Memory(b) => Box::new(Cursor::new(Bytes(b.clone()))),
        })
    }
}

struct Bytes(Arc<Vec<u8>>);

impl AsRef<[u8]> for Bytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

trait ReadSeek: Read + Seek + Send {}
impl<T: Read + Seek + Send> ReadSeek for T {}

/// A running server. Dropping it stops it and frees the port.
pub struct FileServer {
    pub ip: IpAddr,
    pub port: u16,
    pub url: String,
    /// Every address handed out, in order (just `url` for a single file).
    pub urls: Vec<String>,
    first_fetch_ms: Arc<AtomicU64>,
    hits: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
}

impl FileServer {
    /// How many times the speaker has asked for the media.
    pub fn hits(&self) -> u64 {
        self.hits.load(Ordering::Relaxed)
    }
}

impl Served for FileServer {
    fn url(&self) -> &str {
        &self.url
    }

    fn first_fetch_ms(&self) -> u64 {
        self.first_fetch_ms.load(Ordering::Relaxed)
    }
}

/// The accept loop is told to quit and woken with a throwaway connection, so a
/// long-running window doesn't keep a port and a thread for every file played.
impl Drop for FileServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // the listener is bound to `ip` only, so that's where we knock
        let _ = TcpStream::connect_timeout(&SocketAddr::new(self.ip, self.port), Duration::from_millis(300));
    }
}

/// The speaker's own IP address, from an address or a host name.
pub fn speaker_ip(speaker: &str) -> R<IpAddr> {
    // a host name is looked up here: no lookups in the demo
    crate::adapters::demo::refuse()?;
    let (host, port) = endpoint(speaker);
    let host = host.trim_start_matches('[').trim_end_matches(']');
    Ok(match host.parse() {
        Ok(ip) => ip,
        Err(_) => {
            // (in a test a name is looked up for no one but this computer)
            crate::adapters::demo::refuse_off_computer(host)?;
            crate::adapters::upnp::http::first_address(host, std::net::ToSocketAddrs::to_socket_addrs(&(host, port)).map(Iterator::collect))?.ip()
        }
    })
}

/// This computer has no way to `host`, with the reason in the language of the run.
pub(crate) fn no_route(host: &str, e: Box<dyn std::error::Error + Send + Sync>) -> Box<dyn std::error::Error + Send + Sync> {
    msg!("net-no-route", host = host, why = crate::i18n::reason(&*e)).into()
}

/// Our address on the network that reaches `speaker` (no packets are sent).
pub fn lan_ip_toward(speaker: &str) -> R<IpAddr> {
    let (host, port) = endpoint(speaker);
    lan_ip_toward_ip(speaker_ip(speaker)?, port).map_err(|e| no_route(host, e))
}

/// Like `lan_ip_toward`, for a speaker address that is already resolved.
pub fn lan_ip_toward_ip(target: IpAddr, port: u16) -> R<IpAddr> {
    crate::adapters::demo::refuse()?;
    let s = UdpSocket::bind(if target.is_ipv6() { "[::]:0" } else { "0.0.0.0:0" })?;
    s.connect((target, port))?;
    Ok(s.local_addr()?.ip())
}

pub(crate) fn base_url(ip: IpAddr) -> String {
    match ip {
        IpAddr::V6(v6) => format!("http://[{v6}]:"),
        IpAddr::V4(v4) => format!("http://{v4}:"),
    }
}

pub fn mime_for(name: &str) -> &'static str {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "flac" => "audio/flac",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "m4a" | "mp4" | "aac" => "audio/mp4",
        "ogg" | "oga" => "audio/ogg",
        "aiff" | "aif" | "aifc" => "audio/aiff",
        _ => "application/octet-stream",
    }
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        match (b[i], b.get(i + 1).copied().and_then(hex), b.get(i + 2).copied().and_then(hex)) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (c, _, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[derive(Debug, PartialEq)]
pub enum Range {
    /// No usable Range header: the whole thing with 200.
    Whole,
    /// Inclusive byte span, answered with 206.
    Span(u64, u64),
    /// Well formed but past the end: 416.
    Unsatisfiable,
}

/// RFC 9110 single ranges: `a-b`, `a-` and the suffix form `-n`. Anything
/// malformed is ignored (whole file), as the spec asks.
pub fn parse_range(v: &str, total: u64) -> Range {
    let Some(r) = v.trim().strip_prefix("bytes=") else { return Range::Whole };
    if r.contains(',') {
        return Range::Whole; // several ranges: not worth multipart, send it all
    }
    let Some((a, b)) = r.split_once('-') else { return Range::Whole };
    let (a, b) = (a.trim(), b.trim());
    if a.is_empty() {
        let Ok(n) = b.parse::<u64>() else { return Range::Whole };
        if n == 0 || total == 0 {
            return Range::Unsatisfiable;
        }
        return Range::Span(total.saturating_sub(n), total - 1);
    }
    let Ok(start) = a.parse::<u64>() else { return Range::Whole };
    let end = if b.is_empty() {
        total.saturating_sub(1)
    } else {
        match b.parse::<u64>() {
            Ok(e) if e >= start => e.min(total.saturating_sub(1)),
            _ => return Range::Whole,
        }
    };
    if start >= total {
        return Range::Unsatisfiable;
    }
    Range::Span(start, end)
}

fn read_headers(r: &mut impl BufRead) -> std::io::Result<Vec<String>> {
    let mut out = Vec::new();
    loop {
        let mut line = String::new();
        if r.read_line(&mut line)? == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if out.len() > 100 {
            return Err(std::io::Error::other(msg!("file-too-many-headers")));
        }
        out.push(line.trim_end().to_string());
    }
    Ok(out)
}

/// One file the server hands out, and the only path it answers for it.
struct Route {
    body: Body,
    path: String,
    mime: &'static str,
}

struct Shared {
    routes: Vec<Route>,
    /// Paths are compared as sent, not decoded: a list's paths are plain
    /// ASCII we made, so `%30` is not the same as `0`.
    exact: bool,
    start: Instant,
    first: Arc<AtomicU64>,
    hits: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    busy: AtomicU64,
    /// The most time the speaker gets to send its request (the first line and the headers), in all.
    head_wait: Duration,
}

/// How long a connection may take to say what it wants. A speaker takes a moment, not seconds.
const HEAD_WAIT: Duration = Duration::from_secs(5);

/// A reader over the connection that gives every read what is left of one deadline, so a device that sends a
/// byte now and then can't keep the request open for ever.
struct Until {
    sock: TcpStream,
    end: Instant,
}

impl Read for Until {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let left = self.end.checked_duration_since(Instant::now()).filter(|d| !d.is_zero());
        let Some(left) = left else { return Err(std::io::ErrorKind::TimedOut.into()) };
        self.sock.set_read_timeout(Some(left))?;
        self.sock.read(buf)
    }
}

/// More than this many open connections at once and we turn new ones away:
/// a speaker uses one or two.
const MAX_CONNECTIONS: u64 = 8;

/// A path nobody else on the network can guess, so the file is only reachable
/// through the link we hand to the speaker: 16 bytes (128 bits) from the system.
pub(crate) fn secret() -> R<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| msg!("file-cant-random", why = e.to_string()))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn handle(mut sock: TcpStream, s: &Shared) -> R<()> {
    sock.set_write_timeout(Some(Duration::from_secs(10)))?;
    let mut reader = BufReader::new(Until { sock: sock.try_clone()?, end: Instant::now() + s.head_wait }.take(64 * 1024));
    let mut req_line = String::new();
    reader.read_line(&mut req_line)?;
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_uppercase();
    let path = parts.next().unwrap_or("");
    let headers = read_headers(&mut reader)?;

    // compare decoded, so a client that spells the escapes differently still matches
    let path = path.split('?').next().unwrap_or("");
    let path = if s.exact { path.to_string() } else { url_decode(path) };
    let route = s.routes.iter().find(|r| r.path == path);
    let Some(route) = route.filter(|_| method == "GET" || method == "HEAD") else {
        let code = if route.is_none() { "404 Not Found" } else { "405 Method Not Allowed" };
        sock.write_all(format!("HTTP/1.1 {code}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes())?;
        return Ok(());
    };

    let total = route.body.len()?;
    let range = headers
        .iter()
        .filter_map(|h| h.split_once(':'))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case("range"))
        .map(|(_, v)| parse_range(v, total))
        .unwrap_or(Range::Whole);

    if range == Range::Unsatisfiable {
        let head = format!(
            "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        sock.write_all(head.as_bytes())?;
        return Ok(());
    }
    let (from, to) = match range {
        Range::Span(a, b) => (a, b),
        _ => (0, total.saturating_sub(1)),
    };
    let len = if total == 0 { 0 } else { to - from + 1 };
    let partial = matches!(range, Range::Span(..));
    let mut head = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nAccept-Ranges: bytes\r\nContent-Length: {len}\r\nConnection: close\r\n",
        if partial { "206 Partial Content" } else { "200 OK" },
        route.mime
    );
    if partial {
        head.push_str(&format!("Content-Range: bytes {from}-{to}/{total}\r\n"));
    }
    head.push_str("\r\n");
    sock.write_all(head.as_bytes())?;

    if method == "GET" {
        s.hits.fetch_add(1, Ordering::Relaxed);
        let ms = (s.start.elapsed().as_millis() as u64).max(1);
        let _ = s.first.compare_exchange(0, ms, Ordering::Relaxed, Ordering::Relaxed);
    }
    if method == "HEAD" || len == 0 {
        return Ok(());
    }

    let mut f = route.body.open()?;
    f.seek(SeekFrom::Start(from))?;
    let mut remaining = len;
    let mut buf = vec![0u8; 64 * 1024];
    while remaining > 0 && !s.stop.load(Ordering::SeqCst) {
        let want = remaining.min(buf.len() as u64) as usize;
        let n = f.read(&mut buf[..want])?;
        if n == 0 {
            break;
        }
        // the speaker hung up or seeked: stop quietly, it comes back with a range
        if sock.write_all(&buf[..n]).is_err() {
            break;
        }
        remaining -= n as u64;
    }
    Ok(())
}

/// Start a server for `items` (each a body and the name it is handed out
/// under). `exact` is for a list: see `Shared`.
/// `only_from` turns away every connection that doesn't come from that address.
fn start(items: Vec<(Body, String)>, exact: bool, only_from: Option<IpAddr>, speaker: &str) -> R<FileServer> {
    start_waiting(items, exact, only_from, speaker, HEAD_WAIT)
}

fn listen(ip: IpAddr) -> R<TcpListener> {
    TcpListener::bind(SocketAddr::new(ip, 0)).map_err(|e| msg!("file-cant-open-port", why = crate::i18n::io_reason(&e)).into())
}

fn start_waiting(items: Vec<(Body, String)>, exact: bool, only_from: Option<IpAddr>, speaker: &str, head_wait: Duration) -> R<FileServer> {
    crate::adapters::demo::refuse()?;
    let ip = lan_ip_toward(speaker)?;
    // only on the network that leads to the speaker, not on every interface
    let listener = listen(ip)?;
    let port = listener.local_addr()?.port();
    let token = secret()?;
    let urls: Vec<String> = items.iter().map(|(_, name)| format!("{}{port}/{token}/{}", base_url(ip), url_encode(name))).collect();
    let routes = items.into_iter().map(|(body, name)| Route { body, mime: mime_for(&name), path: format!("/{token}/{name}") }).collect();
    let first = Arc::new(AtomicU64::new(0));
    let hits = Arc::new(AtomicU64::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let shared = Arc::new(Shared {
        routes,
        exact,
        start: Instant::now(),
        first: first.clone(),
        hits: hits.clone(),
        stop: stop.clone(),
        busy: AtomicU64::new(0),
        head_wait,
    });
    let quit = stop.clone();
    // polled, not blocked in accept: the thread ends when told to, whether or not the knock in Drop gets through
    listener.set_nonblocking(true)?;
    thread::spawn(move || {
        loop {
            if quit.load(Ordering::SeqCst) {
                break;
            }
            let conn = match listener.accept() {
                Ok((conn, _)) => conn,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(20));
                    continue;
                }
                // a failing accept (out of descriptors, say) must not turn this into a busy loop
                Err(_) => {
                    thread::sleep(Duration::from_millis(100));
                    continue;
                }
            };
            // the connection is read blocking, with its own timeouts
            if conn.set_nonblocking(false).is_err() {
                continue;
            }
            if only_from.is_some_and(|from| !conn.peer_addr().is_ok_and(|p| p.ip().to_canonical() == from.to_canonical())) {
                continue;
            }
            if shared.busy.load(Ordering::SeqCst) >= MAX_CONNECTIONS {
                continue;
            }
            let s = shared.clone();
            s.busy.fetch_add(1, Ordering::SeqCst);
            thread::spawn(move || {
                let _ = handle(conn, &s);
                s.busy.fetch_sub(1, Ordering::SeqCst);
            });
        }
    });
    Ok(FileServer { ip, port, url: urls.first().cloned().unwrap_or_default(), urls, first_fetch_ms: first, hits, stop })
}

/// Serve `file` to the speaker at `speaker`, and to anyone else who has the address (for `serve`).
pub fn start_file_server(file: &Path, speaker: &str) -> R<FileServer> {
    start_file_to(file, speaker, None)
}

/// Serve every file in `files` to the speaker at `speaker`, one address
/// each: `/<secret>/<place in the list>.<type>`. File names and folders stay
/// out of the address, and nothing but these paths is answered.
pub fn start_list_server(files: &[PathBuf], speaker: &str) -> R<FileServer> {
    if files.is_empty() {
        return Err(msg!("file-none").into());
    }
    if let Some(missing) = files.iter().find(|f| !f.is_file()) {
        return Err(msg!("file-missing", file = missing.display().to_string()).into());
    }
    let items = files.iter().enumerate().map(|(i, f)| (Body::File(f.clone()), format!("{i}.{}", list_extension(f)))).collect();
    // only the speaker fetches these: the same rule as the listener for its notices
    start(items, true, Some(speaker_ip(speaker)?), speaker)
}

/// The file's type as plain letters and digits (`flac`), or `bin`.
fn list_extension(file: &Path) -> String {
    let e = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !e.is_empty() && e.len() <= 8 && e.bytes().all(|b| b.is_ascii_alphanumeric()) {
        e
    } else {
        "bin".into()
    }
}

/// Serve `file` to the speaker at `speaker` only: a request from any other address is dropped.
pub fn start_file_server_for_speaker(file: &Path, speaker: &str) -> R<FileServer> {
    let only = speaker_ip(speaker)?;
    start_file_to(file, speaker, Some(only))
}

fn start_file_to(file: &Path, speaker: &str, only_from: Option<IpAddr>) -> R<FileServer> {
    if !file.is_file() {
        return Err(msg!("file-missing", file = file.display().to_string()).into());
    }
    let name = file.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "audio".into());
    start(vec![(Body::File(file.to_path_buf()), name)], false, only_from, speaker)
}

/// Serve bytes made in memory (the test noise) under `name`, to the speaker only.
pub fn start_memory_server(name: &str, bytes: Vec<u8>, speaker: &str) -> R<FileServer> {
    start(vec![(Body::Memory(Arc::new(bytes)), name.to_string())], false, Some(speaker_ip(speaker)?), speaker)
}

/// The `MediaHost` the app uses.
pub struct LocalServer;

impl ServedList for FileServer {
    fn urls(&self) -> &[String] {
        &self.urls
    }
}

impl MediaHost for LocalServer {
    fn serve_list(&self, files: &[PathBuf], speaker: &str) -> R<Box<dyn ServedList>> {
        Ok(Box::new(start_list_server(files, speaker)?))
    }

    fn serve_file(&self, file: &Path, speaker: &str) -> R<Box<dyn Served>> {
        Ok(Box::new(start_file_server_for_speaker(file, speaker)?))
    }

    fn serve_bytes(&self, name: &str, bytes: Vec<u8>, speaker: &str) -> R<Box<dyn Served>> {
        Ok(Box::new(start_memory_server(name, bytes, speaker)?))
    }

    fn url_prefix(&self, speaker: &str) -> Option<String> {
        lan_ip_toward(speaker).ok().map(base_url)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_that_cannot_be_opened_says_why_in_the_language_of_the_run() {
        // an address from the range for examples: this computer never has it
        crate::i18n::tests::in_language("nl", || {
            assert_eq!(listen("192.0.2.1".parse().unwrap()).unwrap_err().to_string(), msg!("file-cant-open-port", why = "deze computer zit niet op dat netwerk"));
        });
    }

    #[test]
    fn a_server_that_is_told_to_stop_frees_its_port_even_if_nobody_knocks() {
        let files = Files::new("stop-no-knock", &[("a.flac", b"aaa")]);
        let srv = start_file_server_for_speaker(&files.0[0], "127.0.0.1").unwrap();
        // the stop flag alone, as when the knock in Drop can't get through (the address went away, say)
        srv.stop.store(true, Ordering::SeqCst);
        let at = SocketAddr::new(srv.ip, srv.port);
        let t = Instant::now();
        while TcpListener::bind(at).is_err() {
            assert!(t.elapsed() < Duration::from_secs(3), "the port is still held");
            thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn ranges() {
        use Range::*;
        let t = 1000;
        assert_eq!(parse_range("bytes=0-99", t), Span(0, 99));
        assert_eq!(parse_range("bytes=900-", t), Span(900, 999));
        assert_eq!(parse_range("bytes=990-5000", t), Span(990, 999));
        assert_eq!(parse_range("bytes=-100", t), Span(900, 999));
        assert_eq!(parse_range("bytes=-5000", t), Span(0, 999));
        assert_eq!(parse_range("bytes=1000-", t), Unsatisfiable);
        assert_eq!(parse_range("bytes=-0", t), Unsatisfiable);
        assert_eq!(parse_range("bytes=50-10", t), Whole);
        assert_eq!(parse_range("bytes=a-b", t), Whole);
        assert_eq!(parse_range("items=0-1", t), Whole);
        assert_eq!(parse_range("bytes=0-1,5-6", t), Whole);
        assert_eq!(parse_range(" bytes=5-5", t), Span(5, 5));
    }

    #[test]
    fn mime_types() {
        assert_eq!(mime_for("a.FLAC"), "audio/flac");
        assert_eq!(mime_for("a.mp3"), "audio/mpeg");
        assert_eq!(mime_for("a.m4a"), "audio/mp4");
        assert_eq!(mime_for("noext"), "application/octet-stream");
    }

    #[test]
    fn url_encoding() {
        assert_eq!(url_encode("My Song (live).flac"), "My%20Song%20%28live%29.flac");
        assert_eq!(url_encode("Ré"), "R%C3%A9");
        assert_eq!(url_decode("My%20Song%20%28live%29.flac"), "My Song (live).flac");
        assert_eq!(url_decode("R%c3%a9%2"), "Ré%2");
    }

    /// Send a raw request to the server and read the whole answer.
    fn ask(srv: &FileServer, request: &str) -> (u16, Vec<u8>) {
        let mut s = TcpStream::connect((srv.ip, srv.port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        s.write_all(request.as_bytes()).unwrap();
        let mut out = Vec::new();
        let _ = s.read_to_end(&mut out);
        let code = String::from_utf8_lossy(&out).split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
        let at = out.windows(4).position(|w| w == b"\r\n\r\n").map(|i| i + 4).unwrap_or(out.len());
        (code, out[at..].to_vec())
    }

    fn get(srv: &FileServer, path: &str) -> (u16, Vec<u8>) {
        ask(srv, &format!("GET {path} HTTP/1.1\r\nHost: x\r\n\r\n"))
    }

    fn path_of(url: &str) -> String {
        format!("/{}", url.splitn(4, '/').nth(3).unwrap())
    }

    struct Files(Vec<PathBuf>);
    impl Files {
        fn new(name: &str, contents: &[(&str, &[u8])]) -> Files {
            let dir = std::env::temp_dir().join(format!("sonostune-fs-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Files(contents.iter().map(|(n, b)| {
                let p = dir.join(n);
                std::fs::write(&p, b).unwrap();
                p
            }).collect())
        }
    }
    impl Drop for Files {
        fn drop(&mut self) {
            if let Some(d) = self.0.first().and_then(|p| p.parent()) {
                let _ = std::fs::remove_dir_all(d);
            }
        }
    }

    /// The server looks for connections without blocking. On a Mac a new connection takes that over, and a file that
    /// doesn't fit in the network buffers would then break off.
    #[test]
    fn a_big_file_arrives_whole_at_a_speaker_that_reads_slowly() {
        let big: Vec<u8> = (0..24 * 1024 * 1024u32).map(|i| (i % 251) as u8).collect();
        let files = Files::new("slow-reader", &[("big.flac", &big)]);
        let srv = start_list_server(&files.0, "127.0.0.1").unwrap();
        let mut s = TcpStream::connect((srv.ip, srv.port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        // the request comes a moment after the connection, and the reading a moment after that
        thread::sleep(Duration::from_millis(100));
        s.write_all(format!("GET {} HTTP/1.1\r\nHost: x\r\n\r\n", path_of(&srv.url)).as_bytes()).unwrap();
        thread::sleep(Duration::from_millis(300));
        let mut out = Vec::new();
        let _ = s.read_to_end(&mut out);
        let at = out.windows(4).position(|w| w == b"\r\n\r\n").map(|i| i + 4).expect("an answer");
        assert_eq!(out.len() - at, big.len(), "the whole file");
        assert!(out[at..] == big[..], "the same bytes");
    }

    #[test]
    fn a_list_serves_each_file_at_its_own_secret_address() {
        let files = Files::new("each", &[("One Song.FLAC", b"first file"), ("two.mp3", b"second")]);
        let srv = start_list_server(&files.0, "127.0.0.1").unwrap();
        assert_eq!(srv.urls.len(), 2);
        assert_eq!(srv.url, srv.urls[0]);
        let (p0, p1) = (path_of(&srv.urls[0]), path_of(&srv.urls[1]));
        assert!(p0.ends_with("/0.flac") && p1.ends_with("/1.mp3"), "{p0} {p1}");
        assert!(!p0.contains("One"), "file names stay out of the address: {p0}");
        let token = p0.split('/').nth(1).unwrap();
        assert_eq!(token.len(), 32, "128 bits of secret");
        assert_eq!(get(&srv, &p0), (200, b"first file".to_vec()));
        assert_eq!(get(&srv, &p1), (200, b"second".to_vec()));
        let (code, body) = ask(&srv, &format!("GET {p1} HTTP/1.1\r\nRange: bytes=1-3\r\n\r\n"));
        assert_eq!((code, body.as_slice()), (206, &b"eco"[..]));
        assert_eq!(ask(&srv, &format!("HEAD {p0} HTTP/1.1\r\n\r\n")).0, 200);
        assert_eq!(srv.hits(), 3);
    }

    #[test]
    fn a_list_refuses_every_path_it_did_not_hand_out() {
        let files = Files::new("refuse", &[("a.flac", b"aaa"), ("b.flac", b"bbb")]);
        let srv = start_list_server(&files.0, "127.0.0.1").unwrap();
        let ok = path_of(&srv.urls[0]);
        let token = ok.split('/').nth(1).unwrap().to_string();
        let wrong_token = format!("/{}/0.flac", "0".repeat(32));
        let tries = [
            wrong_token,
            "/0.flac".to_string(),
            "/".to_string(),
            format!("/{token}"),
            format!("/{token}/"),
            format!("/{token}/2.flac"),
            format!("/{token}/+1.flac"),
            format!("/{token}/01.flac"),
            format!("/{token}/00.flac"),
            format!("/{token}/%30.flac"),
            format!("/{token}/0%2Eflac"),
            format!("/{token}/0.FLAC"),
            format!("/{token}/0.mp3"),
            format!("/{token}/0"),
            format!("/{token}/a.flac"),
            format!("/{token}/../{token}/0.flac"),
            format!("/{token}/%2E%2E/{token}/0.flac"),
            format!("/{token}%2F0.flac"),
            format!("/{token}//0.flac"),
            format!("/{}", files.0[0].display()),
            format!("/{token}/{}", files.0[0].display()),
            "/etc/passwd".to_string(),
        ];
        for t in &tries {
            assert_eq!(get(&srv, t).0, 404, "{t} must not be served");
        }
        // a question mark and what follows it is the one thing ignored
        assert_eq!(get(&srv, &format!("{ok}?x=1")).0, 200);
        assert_eq!(ask(&srv, &format!("POST {ok} HTTP/1.1\r\n\r\n")).0, 405);
        assert_eq!(ask(&srv, &format!("DELETE {ok} HTTP/1.1\r\n\r\n")).0, 405);
        assert_eq!(srv.hits(), 1, "only the one real fetch counts");
    }

    #[test]
    fn a_list_answers_only_the_speakers_address() {
        let files = Files::new("only", &[("a.flac", b"aaa")]);
        // the speaker is this computer: its own connection is answered
        let srv = start_list_server(&files.0, "127.0.0.1").unwrap();
        assert_eq!(get(&srv, &path_of(&srv.url)).0, 200);
        // a different speaker address: a connection from here is dropped without an answer
        let other = start(vec![(Body::File(files.0[0].clone()), "0.flac".into())], true, Some("192.0.2.77".parse().unwrap()), "127.0.0.1").unwrap();
        assert_eq!(get(&other, &path_of(&other.url)), (0, Vec::new()));
        assert_eq!(other.hits(), 0);
    }

    fn speaking(srv: &FileServer, bytes: &[u8], pause: Duration) -> (Instant, bool) {
        let mut s = TcpStream::connect((srv.ip, srv.port)).unwrap();
        let t = Instant::now();
        for b in bytes {
            if s.write_all(&[*b]).is_err() {
                return (t, true);
            }
            thread::sleep(pause);
        }
        // does the server hang up on us?
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut sink = [0u8; 16];
        (t, matches!(s.read(&mut sink), Ok(0) | Err(_)))
    }

    #[test]
    fn a_request_that_trickles_in_is_cut_off_at_one_deadline() {
        let files = Files::new("trickle", &[("a.flac", b"aaa")]);
        let srv = start_waiting(vec![(Body::File(files.0[0].clone()), "0.flac".into())], true, None, "127.0.0.1", Duration::from_millis(400)).unwrap();
        // a byte every 100 ms never finishes a request line: each read alone would be in time
        let (t, hung_up) = speaking(&srv, &b"GET /aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"[..], Duration::from_millis(100));
        assert!(hung_up, "the server gave up on the slow request");
        assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
        assert_eq!(srv.hits(), 0);
        // a normal request still works
        assert_eq!(get(&srv, &path_of(&srv.url)).0, 200);
    }

    #[test]
    fn a_quick_request_is_not_held_to_the_deadline() {
        let files = Files::new("quick", &[("a.flac", b"aaa")]);
        let srv = start_list_server(&files.0, "127.0.0.1").unwrap();
        let t = Instant::now();
        assert_eq!(get(&srv, &path_of(&srv.url)).0, 200);
        assert!(t.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn a_single_file_and_a_sound_are_for_the_speaker_only() {
        let files = Files::new("single-only", &[("a.flac", b"aaa")]);
        // the speaker is this computer: answered
        let srv = start_file_server_for_speaker(&files.0[0], "127.0.0.1").unwrap();
        assert_eq!(get(&srv, &path_of(&srv.url)).0, 200);
        let mem = start_memory_server("noise.wav", b"RIFF".to_vec(), "127.0.0.1").unwrap();
        assert_eq!(get(&mem, &path_of(&mem.url)), (200, b"RIFF".to_vec()));
        // another speaker's address: a connection from here is dropped without an answer, and doesn't count
        let other = start_file_to(&files.0[0], "127.0.0.1", Some("192.0.2.77".parse().unwrap())).unwrap();
        assert_eq!(get(&other, &path_of(&other.url)), (0, Vec::new()));
        assert_eq!(other.hits(), 0);
        // `serve` is for sharing with anyone
        let open = start_file_server(&files.0[0], "127.0.0.1").unwrap();
        assert_eq!(get(&open, &path_of(&open.url)).0, 200);
    }

    #[test]
    fn two_runs_never_share_a_secret() {
        let files = Files::new("secret", &[("a.flac", b"a")]);
        let (a, b) = (start_list_server(&files.0, "127.0.0.1").unwrap(), start_list_server(&files.0, "127.0.0.1").unwrap());
        assert_ne!(path_of(&a.url), path_of(&b.url));
        // one run's address means nothing to the other
        assert_eq!(get(&b, &path_of(&a.url)).0, 404);
    }

    #[test]
    fn a_list_needs_files_that_exist_and_an_odd_type_is_served_as_bin() {
        let files = Files::new("odd", &[("weird.fl ac!", b"x")]);
        assert!(start_list_server(&[], "127.0.0.1").is_err());
        let e = start_list_server(&[files.0[0].clone(), PathBuf::from("/nope/x.flac")], "127.0.0.1").err().unwrap().to_string();
        assert!(e.contains("/nope/x.flac"), "{e}");
        let srv = start_list_server(&files.0, "127.0.0.1").unwrap();
        assert!(srv.url.ends_with("/0.bin"), "{}", srv.url);
    }

    #[test]
    fn a_list_stops_when_it_is_dropped() {
        let files = Files::new("drop", &[("a.flac", b"a")]);
        let srv = start_list_server(&files.0, "127.0.0.1").unwrap();
        let (ip, port) = (srv.ip, srv.port);
        drop(srv);
        let gone = (0..50).any(|_| {
            std::thread::sleep(Duration::from_millis(50));
            TcpStream::connect_timeout(&SocketAddr::new(ip, port), Duration::from_millis(200)).is_err()
        });
        assert!(gone, "the port should be closed once the list is dropped");
    }

    #[test]
    fn a_single_file_still_answers_to_a_differently_escaped_address() {
        let files = Files::new("single", &[("My Song.flac", b"data")]);
        let srv = start_file_server(&files.0[0], "127.0.0.1").unwrap();
        let p = path_of(&srv.url);
        assert!(p.ends_with("/My%20Song.flac"), "{p}");
        assert_eq!(get(&srv, &p).0, 200);
        assert_eq!(get(&srv, &p.replace("%20", "%2520")).0, 404);
        assert_eq!(get(&srv, &p.replace("My", "%4Dy")).0, 200);
    }

    #[test]
    fn ipv6_urls_get_brackets() {
        assert_eq!(base_url("fe80::1".parse().unwrap()), "http://[fe80::1]:");
        assert_eq!(base_url("192.0.2.9".parse().unwrap()), "http://192.0.2.9:");
    }
}
