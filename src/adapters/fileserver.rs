//! Serving a local file (or a sound made in memory) to a Sonos speaker.
//!
//! A small blocking HTTP/1.1 server, one thread per connection, built for the
//! things Sonos is picky about: always a `Content-Length`, byte ranges
//! answered with `206 Partial Content`, never chunked transfer encoding (the
//! speaker buffers that harder) and the file as it is, no transcoding. It
//! also times the gap between starting and the speaker's first request, so
//! the startup delay is measured, not guessed.
//!
//! It answers only on the one path it hands out; anything else is a 404.

use std::fs::File;
use std::io::{BufRead, BufReader, Cursor, Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use super::upnp::http::endpoint;
use crate::app::ports::{MediaHost, Served};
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
    let (host, port) = endpoint(speaker);
    let host = host.trim_start_matches('[').trim_end_matches(']');
    Ok(match host.parse() {
        Ok(ip) => ip,
        Err(_) => std::net::ToSocketAddrs::to_socket_addrs(&(host, port))?
            .next()
            .ok_or_else(|| format!("can't find {host}"))?
            .ip(),
    })
}

/// Our address on the network that reaches `speaker` (no packets are sent).
pub fn lan_ip_toward(speaker: &str) -> R<IpAddr> {
    let (host, port) = endpoint(speaker);
    lan_ip_toward_ip(speaker_ip(speaker)?, port).map_err(|e| format!("this computer has no network route to {host}: {e}").into())
}

/// Like `lan_ip_toward`, for a speaker address that is already resolved.
pub fn lan_ip_toward_ip(target: IpAddr, port: u16) -> R<IpAddr> {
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
            return Err(std::io::Error::other("too many headers"));
        }
        out.push(line.trim_end().to_string());
    }
    Ok(out)
}

struct Shared {
    body: Body,
    path: String,
    mime: &'static str,
    start: Instant,
    first: Arc<AtomicU64>,
    hits: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    busy: AtomicU64,
}

/// More than this many open connections at once and we turn new ones away:
/// a speaker uses one or two.
const MAX_CONNECTIONS: u64 = 8;

/// A path nobody else on the network can guess, so the file is only reachable
/// through the link we hand to the speaker.
pub(crate) fn secret() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut h = RandomState::new().build_hasher();
    h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    h.write_u32(std::process::id());
    format!("{:016x}", h.finish())
}

fn handle(mut sock: TcpStream, s: &Shared) -> R<()> {
    sock.set_read_timeout(Some(Duration::from_secs(10)))?;
    sock.set_write_timeout(Some(Duration::from_secs(10)))?;
    let mut reader = BufReader::new(sock.try_clone()?.take(64 * 1024));
    let mut req_line = String::new();
    reader.read_line(&mut req_line)?;
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_uppercase();
    let path = parts.next().unwrap_or("");
    let headers = read_headers(&mut reader)?;

    // compare decoded, so a client that spells the escapes differently still matches
    let path = url_decode(path.split('?').next().unwrap_or(""));
    if path != s.path || !(method == "GET" || method == "HEAD") {
        let code = if path != s.path { "404 Not Found" } else { "405 Method Not Allowed" };
        sock.write_all(format!("HTTP/1.1 {code}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes())?;
        return Ok(());
    }

    let total = s.body.len()?;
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
        s.mime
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

    let mut f = s.body.open()?;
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

fn start(body: Body, name: &str, speaker: &str) -> R<FileServer> {
    let ip = lan_ip_toward(speaker)?;
    // only on the network that leads to the speaker, not on every interface
    let listener = TcpListener::bind(SocketAddr::new(ip, 0))
        .map_err(|e| format!("couldn't open a port to serve the file: {e}"))?;
    let port = listener.local_addr()?.port();
    let token = secret();
    let url = format!("{}{port}/{token}/{}", base_url(ip), url_encode(name));
    let path = format!("/{token}/{name}");
    let first = Arc::new(AtomicU64::new(0));
    let hits = Arc::new(AtomicU64::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let shared = Arc::new(Shared {
        body,
        path,
        mime: mime_for(name),
        start: Instant::now(),
        first: first.clone(),
        hits: hits.clone(),
        stop: stop.clone(),
        busy: AtomicU64::new(0),
    });
    let quit = stop.clone();
    thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            if quit.load(Ordering::SeqCst) {
                break;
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
    Ok(FileServer { ip, port, url, first_fetch_ms: first, hits, stop })
}

/// Serve `file` to the speaker at `speaker`.
pub fn start_file_server(file: &Path, speaker: &str) -> R<FileServer> {
    if !file.is_file() {
        return Err(format!("can't find the file {}", file.display()).into());
    }
    let name = file.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "audio".into());
    start(Body::File(file.to_path_buf()), &name, speaker)
}

/// Serve bytes made in memory (the test noise) under `name`.
pub fn start_memory_server(name: &str, bytes: Vec<u8>, speaker: &str) -> R<FileServer> {
    start(Body::Memory(Arc::new(bytes)), name, speaker)
}

/// The `MediaHost` the app uses.
pub struct LocalServer;

impl MediaHost for LocalServer {
    fn serve_file(&self, file: &Path, speaker: &str) -> R<Box<dyn Served>> {
        Ok(Box::new(start_file_server(file, speaker)?))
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

    #[test]
    fn ipv6_urls_get_brackets() {
        assert_eq!(base_url("fe80::1".parse().unwrap()), "http://[fe80::1]:");
        assert_eq!(base_url("192.0.2.9".parse().unwrap()), "http://192.0.2.9:");
    }
}
