//! Just enough HTTP for UPnP: one request per connection, plain or chunked
//! replies, and SOAP calls that keep the speaker's own error code.

use std::fmt;
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

use super::xml::tag;
use crate::app::upnp_off::UpnpOff;
use crate::i18n::msg;
use crate::R;

/// Sonos speakers listen here.
pub const PORT: u16 = 1400;

/// (control path, service name)
pub type Service = (&'static str, &'static str);
pub const RENDER: Service = ("/MediaRenderer/RenderingControl/Control", "RenderingControl");
pub const GROUP_RENDER: Service = ("/MediaRenderer/GroupRenderingControl/Control", "GroupRenderingControl");
pub const DEVICE: Service = ("/DeviceProperties/Control", "DeviceProperties");
pub const AVT: Service = ("/MediaRenderer/AVTransport/Control", "AVTransport");
pub const AUDIO_IN: Service = ("/AudioIn/Control", "AudioIn");
pub const DIRECTORY: Service = ("/MediaServer/ContentDirectory/Control", "ContentDirectory");
pub const ALARM: Service = ("/AlarmClock/Control", "AlarmClock");
pub const TOPOLOGY: Service = ("/ZoneGroupTopology/Control", "ZoneGroupTopology");

pub const CONNECT: Duration = Duration::from_secs(3);

/// A SOAP action the speaker turned down.
#[derive(Debug)]
pub struct SoapError {
    pub action: String,
    pub http: u16,
    pub upnp: Option<u16>,
}

impl SoapError {
    /// The speaker's way of saying "I don't have that setting".
    pub fn is_absent(&self) -> bool {
        matches!(self.upnp, Some(401 | 402))
    }

    /// A speaker with its UPnP switch off answers 403 and nothing else, so no UPnP error code comes with it.
    pub fn is_off(&self) -> bool {
        self.http == 403 && self.upnp.is_none()
    }
}

impl fmt::Display for SoapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (action, http) = (self.action.as_str(), self.http.to_string());
        f.write_str(&match self.upnp {
            Some(code) => msg!("http-action-failed-code", action = action, http = http, code = code.to_string()),
            None => msg!("http-action-failed", action = action, http = http),
        })
    }
}

impl std::error::Error for SoapError {}

/// The SOAP error inside a boxed error, if that's what it is.
pub fn soap_error<'a>(e: &'a (dyn std::error::Error + Send + Sync + 'static)) -> Option<&'a SoapError> {
    e.downcast_ref::<SoapError>()
}

/// A speaker's answer to a control call: a 403 means its UPnP switch is off, which is its own error (the
/// same 403 from a music server is that server's business, so `soap_to` doesn't do this).
fn from_speaker(r: R<String>) -> R<String> {
    r.map_err(|e| if soap_error(&*e).is_some_and(SoapError::is_off) { Box::new(UpnpOff) as Box<dyn std::error::Error + Send + Sync> } else { e })
}

/// `192.168.1.20` means port 1400; `host:port` is used as given (the tests
/// point the client at a fake speaker that way). A bare IPv6 address is not
/// host:port.
pub fn endpoint(address: &str) -> (&str, u16) {
    // [fe80::1]:1400 is the host without its brackets and the port after them
    if let Some((host, after)) = address.strip_prefix('[').and_then(|r| r.split_once(']')) {
        return (host, after.strip_prefix(':').and_then(|p| p.parse().ok()).unwrap_or(PORT));
    }
    match address.rsplit_once(':') {
        Some((h, p)) if !h.contains(':') => p.parse().map(|p| (h, p)).unwrap_or((address, PORT)),
        _ => (address, PORT),
    }
}

/// Run a name lookup on a helper thread and wait for it no longer than `within`: the system's lookup has no
/// time limit of its own. Too slow is an error of kind `TimedOut`; the thread is left to finish by itself.
pub fn resolve_by(within: Duration, lookup: impl FnOnce() -> std::io::Result<Vec<SocketAddr>> + Send + 'static) -> std::io::Result<Vec<SocketAddr>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(lookup());
    });
    rx.recv_timeout(within).unwrap_or_else(|_| Err(std::io::ErrorKind::TimedOut.into()))
}

/// The addresses a host name (or number) turns into, in no more than `within`.
pub fn resolve_within(host: &str, port: u16, within: Duration) -> std::io::Result<Vec<SocketAddr>> {
    // a number needs no lookup
    if let Ok(ip) = host.trim_start_matches('[').trim_end_matches(']').parse::<IpAddr>() {
        return Ok(vec![SocketAddr::new(ip, port)]);
    }
    let host = host.to_string();
    resolve_by(within, move || Ok((host.as_str(), port).to_socket_addrs()?.collect()))
}

/// The first address a lookup of `host` gave, or that it was too slow or found nothing.
pub fn first_address(host: &str, found: std::io::Result<Vec<SocketAddr>>) -> R<SocketAddr> {
    match found {
        Ok(found) => found.into_iter().next().ok_or_else(|| msg!("net-cant-find", host = host).into()),
        Err(e) if e.kind() == std::io::ErrorKind::TimedOut => Err(msg!("http-slow", host = host).into()),
        Err(_) => Err(msg!("net-cant-find", host = host).into()),
    }
}

/// `host:port` for a Host header: an IPv6 number is put in brackets.
pub fn host_port(host: &str, port: u16) -> String {
    if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

/// Is this an address on a home or office network (private, loopback, link-local, this-network 0.x.x.x or the
/// shared 100.64.0.0/10 range that carrier-grade NAT and Tailscale use), not the internet? This is the set a speaker
/// may have; see `is_not_public_ip` for the wider set a web link must not reach.
pub fn is_local_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let o = v.octets();
            v.is_private() || v.is_loopback() || v.is_link_local() || o[0] == 0 || (o[0] == 100 && (o[1] & 0xc0) == 64)
        }
        IpAddr::V6(v) => match v.to_ipv4_mapped() {
            Some(m) => is_local_ip(IpAddr::V4(m)),
            None => v.is_loopback() || (v.segments()[0] & 0xfe00) == 0xfc00 || (v.segments()[0] & 0xffc0) == 0xfe80,
        },
    }
}

/// Is this an address that is not on the public internet: everything `is_local_ip` says, and also what is set aside for
/// other uses (multicast, 192.0.0.0/24, the benchmark range 198.18.0.0/15, the reserved 240.0.0.0/4 with the broadcast
/// address, the old site-local fec0::/10, the local NAT64 range 64:ff9b:1::/48, and a 6to4 address 2002::/16 with a
/// non-public IPv4 address inside)? A web link to any of these is not one to follow. These are not valid speaker
/// addresses, so `is_local_address` does not use this.
pub fn is_not_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let o = v.octets();
            is_local_ip(ip) || v.is_multicast() || v.is_broadcast() || o[0] >= 240 || (o[0] == 192 && o[1] == 0 && o[2] == 0) || (o[0] == 198 && (o[1] & 0xfe) == 18)
        }
        IpAddr::V6(v) => match v.to_ipv4_mapped() {
            Some(m) => is_not_public_ip(IpAddr::V4(m)),
            None => {
                let s = v.segments();
                let inside = std::net::Ipv4Addr::new((s[1] >> 8) as u8, s[1] as u8, (s[2] >> 8) as u8, s[2] as u8);
                is_local_ip(ip)
                    || v.is_multicast()
                    || (s[0] & 0xffc0) == 0xfec0
                    || s[..3] == [0x64, 0xff9b, 1]
                    || (s[0] == 0x2002 && is_not_public_ip(IpAddr::V4(inside)))
            }
        },
    }
}

/// An IPv4 address the way the system's name lookup reads it (inet_aton): one to four parts, each decimal, octal
/// (`0177`) or hex (`0x7f`), the last part filling the rest. `127.1`, `2130706433` and `0x7f.1` are all 127.0.0.1.
/// Rust's own parser refuses these, so a host that looks like a name may still be a local address.
pub fn legacy_ipv4(host: &str) -> Option<std::net::Ipv4Addr> {
    let host = host.trim_end_matches('.');
    let parts: Vec<&str> = host.split('.').collect();
    if parts.is_empty() || parts.len() > 4 {
        return None;
    }
    let mut nums = Vec::new();
    for p in &parts {
        let (digits, radix) = match p.strip_prefix("0x").or_else(|| p.strip_prefix("0X")) {
            Some(h) => (h, 16),
            None if p.len() > 1 && p.starts_with('0') => (&p[1..], 8),
            None => (*p, 10),
        };
        // "0x" alone is zero for inet_aton; anything else that is no number is a name
        let n = if digits.is_empty() && radix == 16 { 0 } else { u64::from_str_radix(digits, radix).ok().filter(|_| !digits.starts_with(['+', '-']))? };
        nums.push(n);
    }
    let (last, init) = nums.split_last()?;
    if init.iter().any(|n| *n > 255) || *last >= 1u64 << (8 * (5 - nums.len())) {
        return None;
    }
    let mut v: u64 = *last;
    for (i, n) in init.iter().enumerate() {
        v |= n << (8 * (3 - i));
    }
    Some(std::net::Ipv4Addr::from(v as u32))
}

/// A device address (`192.168.1.20`, or `host:port`) that is an IP number on this network. A name, a public
/// address or anything odd is false: what a device tells us about other devices is checked with this.
pub fn is_local_address(address: &str) -> bool {
    ip_of(address).is_some_and(is_local_ip)
}

/// The IP number in an address (`192.168.1.20`, `host:port`, `[::1]:1400`), when it is one and not a name.
pub fn ip_of(address: &str) -> Option<IpAddr> {
    if let Ok(sa) = address.parse::<std::net::SocketAddr>() {
        return Some(sa.ip());
    }
    let (host, _) = endpoint(address);
    host.trim_start_matches('[').trim_end_matches(']').parse().ok()
}

/// The largest reply we read from a speaker.
const MAX_REPLY: u64 = 8 * 1024 * 1024;

/// The most time one request may take from the first connect to the last byte, however the other side
/// behaves: a device that sends a byte every few seconds can't hold us up for ever.
const TOTAL: Duration = Duration::from_secs(10);

/// Send \`raw\` and read the whole answer, in no more than \`total\` altogether. The answer is complete when its
/// Content-Length (or its last chunk) has arrived: a device that keeps the connection open after a complete
/// answer is not waited on. Without either, the end of the answer is the device closing the connection.
fn exchange_within(host: &str, port: u16, raw: &[u8], connect: Duration, total: Duration) -> R<Vec<u8>> {
    exchange_capped(host, port, raw, connect, total, MAX_REPLY)
}

/// The same, reading no more than `max` bytes: an answer that is longer is an error.
fn exchange_capped(host: &str, port: u16, raw: &[u8], connect: Duration, total: Duration, max: u64) -> R<Vec<u8>> {
    crate::adapters::demo::refuse()?;
    crate::adapters::demo::refuse_off_computer(host)?;
    let started = Instant::now();
    let slow = || msg!("http-slow", host = host);
    let stopped = |e: std::io::Error| stopped(host, &e, slow);
    // the system's lookup has no time limit of its own: it gets what is left of the total
    let sa = first_address(host, resolve_within(host, port, total))?;
    let mut s = TcpStream::connect_timeout(&sa, connect.min(total)).map_err(|e| crate::app::ports::Unreachable { host: host.to_string(), why: crate::i18n::io_reason(&e) })?;
    s.set_write_timeout(Some(Duration::from_secs(6).min(total))).map_err(stopped)?;
    s.write_all(raw).map_err(stopped)?;
    let mut buf = Vec::new();
    let mut piece = [0u8; 16 * 1024];
    loop {
        // every read gets what is left of the total, not a fresh timeout
        let left = total.checked_sub(started.elapsed()).filter(|d| !d.is_zero()).ok_or_else(slow)?;
        // a connection the other side has already reset can refuse a new time limit (macOS says "Invalid argument"): same as a failed read
        s.set_read_timeout(Some(left)).map_err(stopped)?;
        // never past `max`: else an answer a little over it would pass when its end came in the same piece
        let room = usize::try_from(max).unwrap_or(usize::MAX).saturating_sub(buf.len()).min(piece.len());
        match s.read(&mut piece[..room]) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&piece[..n]);
                // Sonos replies are a few hundred KB at most; refuse to buffer more.
                if buf.len() as u64 >= max || complete(&buf) {
                    break;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(stopped(e).into()),
        }
    }
    if buf.len() as u64 >= max && !complete(&buf) {
        return Err(msg!("http-too-much", host = host).into());
    }
    if cut_off(&buf) {
        return Err(msg!("http-cut-off", host = host).into());
    }
    Ok(buf)
}

/// A connection that broke off after it was made: too slow is said with `slow`, anything else is an answer that was cut off.
pub(super) fn stopped(host: &str, e: &std::io::Error, slow: impl FnOnce() -> String) -> String {
    match e.kind() {
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut => slow(),
        _ => msg!("http-cut-off", host = host),
    }
}

/// The answer's headers promise more body than arrived: the other side hung up part way.
fn cut_off(resp: &[u8]) -> bool {
    let Some(i) = resp.windows(4).position(|w| w == b"\r\n\r\n") else { return !resp.is_empty() };
    let head = String::from_utf8_lossy(&resp[..i]).to_lowercase();
    let promised = head.lines().any(|l| l.strip_prefix("transfer-encoding:").is_some_and(|v| v.contains("chunked")))
        || head.lines().any(|l| l.strip_prefix("content-length:").is_some_and(|v| v.trim().parse::<usize>().is_ok()));
    let chunked = head.lines().any(|l| l.strip_prefix("transfer-encoding:").is_some_and(|v| v.contains("chunked")));
    (promised && !complete(resp)) || (chunked && chunk_sizes_bad(&resp[i + 4..]))
}

/// A chunk size line that isn't a number: the body can't be read as it was meant.
fn chunk_sizes_bad(body: &[u8]) -> bool {
    let mut i = 0usize;
    loop {
        let Some(e) = find_crlf(&body[i.min(body.len())..]) else { return false };
        let line = String::from_utf8_lossy(&body[i..i + e]).to_string();
        let Ok(size) = usize::from_str_radix(line.split(';').next().unwrap_or("").trim(), 16) else { return true };
        if size == 0 {
            return false;
        }
        i = i.saturating_add(e + 2).saturating_add(size).saturating_add(2);
        if i > body.len() {
            return false;
        }
    }
}

/// Whether a response has all of its body, going by its own headers.
pub(crate) fn complete(resp: &[u8]) -> bool {
    let Some(i) = resp.windows(4).position(|w| w == b"\r\n\r\n") else { return false };
    let head = String::from_utf8_lossy(&resp[..i]).to_lowercase();
    let body = &resp[i + 4..];
    let header = |name: &str| head.lines().find_map(|l| l.strip_prefix(name).map(|v| v.trim().to_string()));
    if header("transfer-encoding:").is_some_and(|v| v.contains("chunked")) {
        return chunks_done(body);
    }
    match header("content-length:").and_then(|v| v.parse::<usize>().ok()) {
        Some(len) => body.len() >= len,
        None => false,
    }
}

/// Whether the last (empty) chunk of a chunked body has arrived.
fn chunks_done(body: &[u8]) -> bool {
    let mut i = 0usize;
    loop {
        let Some(e) = find_crlf(&body[i.min(body.len())..]) else { return false };
        let line = String::from_utf8_lossy(&body[i..i + e]).to_string();
        // a size we can't read is the reader's problem (split_body copes): don't wait for more
        let Ok(size) = usize::from_str_radix(line.split(';').next().unwrap_or("").trim(), 16) else { return true };
        if size == 0 {
            return true;
        }
        i = i.saturating_add(e + 2).saturating_add(size).saturating_add(2);
        if i > body.len() {
            return false;
        }
    }
}

fn find_crlf(b: &[u8]) -> Option<usize> {
    b.windows(2).position(|w| w == b"\r\n")
}

/// The body of an HTTP response, de-chunked if the speaker used
/// `Transfer-Encoding: chunked` (it does for the larger XML documents).
pub fn split_body(resp: &[u8]) -> String {
    String::from_utf8_lossy(&body_bytes(resp)).to_string()
}

/// Like `split_body`, for a body that isn't text (a picture).
pub fn body_bytes(resp: &[u8]) -> Vec<u8> {
    let pos = resp.windows(4).position(|w| w == b"\r\n\r\n");
    let (head, body): (&[u8], &[u8]) = match pos {
        Some(i) => (&resp[..i], &resp[i + 4..]),
        None => (&[], resp),
    };
    let chunked = String::from_utf8_lossy(head)
        .to_lowercase()
        .lines()
        .any(|l| l.starts_with("transfer-encoding:") && l.contains("chunked"));
    if !chunked {
        return body.to_vec();
    }
    let mut out: Vec<u8> = Vec::with_capacity(body.len());
    let mut i = 0usize;
    while i < body.len() {
        let Some(e) = find_crlf(&body[i..]) else { break };
        let line_end = i + e;
        let size_str = String::from_utf8_lossy(&body[i..line_end]);
        let size = usize::from_str_radix(size_str.split(';').next().unwrap_or("").trim(), 16).unwrap_or(0);
        i = line_end + 2;
        if size == 0 {
            break;
        }
        let end = i.saturating_add(size).min(body.len());
        out.extend_from_slice(&body[i..end]);
        i = end;
        if body[i..].starts_with(b"\r\n") {
            i += 2;
        }
    }
    out
}

pub fn status_code(resp: &[u8]) -> u16 {
    let s = String::from_utf8_lossy(resp);
    s.lines().next().and_then(|l| l.split_whitespace().nth(1)).and_then(|c| c.parse().ok()).unwrap_or(0)
}

/// Send one SOAP action and return the reply body, or a `SoapError`.
pub fn soap(address: &str, svc: Service, action: &str, args: &str) -> R<String> {
    let (path, name) = svc;
    from_speaker(soap_to(address, path, &format!("urn:schemas-upnp-org:service:{name}:1"), action, args))
}

/// Like `soap`, for a service whose control path and full type came from the device's own description
/// (a music server): `service` is like `urn:schemas-upnp-org:service:ContentDirectory:1`.
pub fn soap_to(address: &str, path: &str, service: &str, action: &str, args: &str) -> R<String> {
    soap_to_within(address, path, service, action, args, TOTAL)
}

/// Like `soap`, in no more than `total` altogether.
pub fn soap_within(address: &str, svc: Service, action: &str, args: &str, total: Duration) -> R<String> {
    let (path, name) = svc;
    from_speaker(soap_to_within(address, path, &format!("urn:schemas-upnp-org:service:{name}:1"), action, args, total))
}

fn soap_to_within(address: &str, path: &str, service: &str, action: &str, args: &str, total: Duration) -> R<String> {
    // these come from a device's own description: nothing in them may end a header line or an XML name
    if service.contains(['<', '>', '&', '"', '\'']) || service.chars().any(char::is_control) || path.chars().any(|c| c.is_control() || c == ' ') {
        return Err(msg!("http-bad-description").into());
    }
    let (host, port) = endpoint(address);
    let hostport = host_port(host, port);
    let body = format!(
        "<?xml version=\"1.0\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" \
s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body>\
<u:{action} xmlns:u=\"{service}\">{args}</u:{action}>\
</s:Body></s:Envelope>"
    );
    let req = format!(
        "POST {path} HTTP/1.1\r\nHOST: {hostport}\r\n\
CONTENT-TYPE: text/xml; charset=\"utf-8\"\r\n\
SOAPACTION: \"{service}#{action}\"\r\n\
CONTENT-LENGTH: {len}\r\nConnection: close\r\n\r\n{body}",
        len = body.len()
    );
    let resp = exchange_within(host, port, req.as_bytes(), CONNECT, total)?;
    let code = status_code(&resp);
    let b = split_body(&resp);
    if code != 200 {
        let upnp = tag(&b, "errorCode").and_then(|c| c.trim().parse().ok());
        return Err(Box::new(SoapError { action: action.into(), http: code, upnp }));
    }
    Ok(b)
}

pub fn get(address: &str, path: &str, connect: Duration) -> R<String> {
    get_within(address, path, connect, TOTAL)
}

/// Like `get`, in no more than `total` altogether.
pub fn get_within(address: &str, path: &str, connect: Duration, total: Duration) -> R<String> {
    let (host, port) = endpoint(address);
    let hostport = host_port(host, port);
    let req = format!("GET {path} HTTP/1.1\r\nHOST: {hostport}\r\nConnection: close\r\n\r\n");
    let resp = exchange_within(host, port, req.as_bytes(), connect, total)?;
    match status_code(&resp) {
        200 => Ok(split_body(&resp)),
        code => Err(msg!("http-answered", method = "GET", path = path, code = code.to_string()).into()),
    }
}

/// Like `get_within`, for a small status page: an answer longer than `max` bytes is an error, not something to buffer.
pub fn get_small(address: &str, path: &str, connect: Duration, total: Duration, max: u64) -> R<String> {
    let (host, port) = endpoint(address);
    let hostport = host_port(host, port);
    let req = format!("GET {path} HTTP/1.1\r\nHOST: {hostport}\r\nConnection: close\r\n\r\n");
    let resp = exchange_capped(host, port, req.as_bytes(), connect, total, max)?;
    match status_code(&resp) {
        200 => Ok(split_body(&resp)),
        code => Err(msg!("http-answered", method = "GET", path = path, code = code.to_string()).into()),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn a_huge_chunk_size_does_not_panic() {
        let r = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nffffffffffffffff\r\nabc\r\n0\r\n\r\n";
        assert_eq!(split_body(r), "abc\r\n0\r\n\r\n");
    }

    #[test]
    fn split_body_handles_plain_and_multi_chunk() {
        let plain = b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello";
        assert_eq!(split_body(plain), "hello");
        let chunked = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nb\r\n<roomName>L\r\n1e\r\niving Room</roomName><x>12</x>\r\n0\r\n\r\n";
        let body = split_body(chunked);
        assert_eq!(body, "<roomName>Living Room</roomName><x>12</x>");
        assert_eq!(tag(&body, "roomName").as_deref(), Some("Living Room"));
    }

    use std::net::TcpListener;

    /// A server that answers \`first\`, then keeps the connection open for \`hold\` (or drips one byte every 100 ms).
    fn serve_once(first: &'static [u8], hold: Duration, drip: bool) -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let Ok((mut c, _)) = l.accept() else { return };
            let mut req = [0u8; 4096];
            let _ = c.read(&mut req);
            if drip {
                let end = Instant::now() + hold;
                while Instant::now() < end {
                    if c.write_all(b"x").is_err() {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            } else {
                let _ = c.write_all(first);
                std::thread::sleep(hold);
            }
        });
        port
    }

    /// A server that takes the connection and never reads from it.
    fn serve_silent() -> u16 {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let _held = l.accept();
            std::thread::sleep(Duration::from_secs(10));
        });
        port
    }

    /// A server that waits for the request to arrive, sends `first` and then closes the connection without ever reading
    /// the request. A socket closed with received data nobody read is reset, not closed gently (this holds on Linux,
    /// macOS and Windows alike), so the other side's next read is a real error and not the end of the file.
    pub(crate) fn serve_then_reset(first: &'static [u8]) -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let Ok((mut c, _)) = l.accept() else { return };
            let mut one = [0u8; 1];
            // peek leaves the request unread; the request is tiny and the client sends it at once
            while c.peek(&mut one).is_ok_and(|n| n == 0) {
                std::thread::sleep(Duration::from_millis(10));
            }
            let _ = c.write_all(first);
            drop(c);
        });
        port
    }

    const ASK: &[u8] = b"GET / HTTP/1.1\r\n\r\n";

    #[test]
    fn a_connection_that_breaks_off_is_told_without_the_computers_own_words() {
        use std::io::{Error, ErrorKind};
        for late in [ErrorKind::WouldBlock, ErrorKind::TimedOut] {
            assert_eq!(stopped("192.0.2.5", &Error::from(late), || "slow".into()), "slow");
        }
        for broken in [ErrorKind::ConnectionReset, ErrorKind::BrokenPipe] {
            assert_eq!(stopped("192.0.2.5", &Error::from(broken), || "slow".into()), msg!("http-cut-off", host = "192.0.2.5"));
        }
    }

    #[test]
    fn a_name_that_cannot_be_looked_up_is_not_found_and_a_slow_lookup_is_slow() {
        use std::io::{Error, ErrorKind};
        let said = |found| first_address("speaker.home", found).unwrap_err().to_string();
        assert_eq!(said(Err(Error::other("failed to lookup address information"))), msg!("net-cant-find", host = "speaker.home"));
        assert_eq!(said(Ok(vec![])), msg!("net-cant-find", host = "speaker.home"));
        assert_eq!(said(Err(Error::from(ErrorKind::TimedOut))), msg!("http-slow", host = "speaker.home"));
        let (a, b): (SocketAddr, SocketAddr) = ("127.0.0.1:1".parse().unwrap(), "127.0.0.1:2".parse().unwrap());
        assert_eq!(first_address("speaker.home", Ok(vec![a, b])).unwrap(), a);
    }

    #[test]
    fn a_request_the_other_side_does_not_take_in_says_it_was_too_slow() {
        // more than the system keeps for a server that reads nothing, so the write itself runs out of time
        let port = serve_silent();
        let e = exchange_within("127.0.0.1", port, &vec![b'x'; 64 * 1024 * 1024], Duration::from_secs(1), Duration::from_millis(500)).unwrap_err().to_string();
        assert_eq!(e, msg!("http-slow", host = "127.0.0.1"));
    }

    #[test]
    fn a_server_that_takes_the_request_and_goes_quiet_is_too_slow() {
        let port = serve_silent();
        let t = Instant::now();
        let e = exchange_within("127.0.0.1", port, ASK, Duration::from_secs(1), Duration::from_millis(500)).unwrap_err().to_string();
        assert_eq!(e, msg!("http-slow", host = "127.0.0.1"));
        assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
    }

    #[test]
    fn a_connection_that_is_reset_is_said_to_have_stopped_answering_with_none_or_part_of_an_answer() {
        for (first, what) in [(&b""[..], "no answer"), (&b"HTTP/1.1 200 OK\r\nContent-Length: 50\r\n\r\nhello"[..], "part of an answer")] {
            let port = serve_then_reset(first);
            let e = exchange_within("127.0.0.1", port, ASK, Duration::from_secs(1), Duration::from_secs(3)).unwrap_err().to_string();
            assert_eq!(e, msg!("http-cut-off", host = "127.0.0.1"), "{what}");
        }
    }

    #[test]
    fn a_closed_port_is_unreachable_and_says_so_without_the_computers_own_words() {
        // bound and let go: nothing listens there
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let e = exchange_within("127.0.0.1", port, ASK, Duration::from_secs(5), Duration::from_secs(8)).unwrap_err();
        assert!(e.downcast_ref::<crate::app::ports::Unreachable>().is_some());
        assert!(!e.to_string().contains("os error"), "{e}");
    }

    #[test]
    fn a_server_that_drips_a_byte_at_a_time_is_cut_off_at_the_total() {
        let port = serve_once(b"", Duration::from_secs(20), true);
        let t = Instant::now();
        let e = exchange_within("127.0.0.1", port, ASK, Duration::from_secs(1), Duration::from_millis(700)).unwrap_err().to_string();
        assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
        assert!(e.contains("took too long") && e.contains("try again"), "{e}");
    }

    #[test]
    fn an_answer_that_is_complete_is_not_waited_on_while_the_server_keeps_the_connection_open() {
        let port = serve_once(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello", Duration::from_secs(5), false);
        let t = Instant::now();
        let r = exchange_within("127.0.0.1", port, ASK, Duration::from_secs(1), Duration::from_secs(3)).unwrap();
        assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
        assert_eq!(split_body(&r), "hello");
        let port = serve_once(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n\r\n", Duration::from_secs(5), false);
        let t = Instant::now();
        let r = exchange_within("127.0.0.1", port, ASK, Duration::from_secs(1), Duration::from_secs(3)).unwrap();
        assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
        assert_eq!(split_body(&r), "hello");
    }

    #[test]
    fn an_answer_that_stops_half_way_is_an_error_not_a_short_body() {
        let port = serve_once(b"HTTP/1.1 200 OK\r\nContent-Length: 50\r\n\r\nhello", Duration::from_secs(5), false);
        let e = exchange_within("127.0.0.1", port, ASK, Duration::from_secs(1), Duration::from_millis(500)).unwrap_err().to_string();
        assert!(e.contains("took too long"), "{e}");
    }

    #[test]
    fn an_answer_that_ends_early_is_an_error_not_a_short_body() {
        for (cut, what) in [
            (&b"HTTP/1.1 200 OK\r\nContent-Length: 50\r\n\r\nhello"[..], "a plain body"),
            (&b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n"[..], "a chunked body"),
            (&b"HTTP/1.1 200 OK\r\nContent-Le"[..], "headers"),
            (&b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\nabc\r\n0\r\n\r\n"[..], "a chunk size that is no number"),
        ] {
            let port = serve_once(cut, Duration::ZERO, false);
            let e = exchange_within("127.0.0.1", port, ASK, Duration::from_secs(1), Duration::from_secs(3)).unwrap_err().to_string();
            assert!(e.contains("stopped answering") && e.contains("try again"), "{what}: {e}");
        }
        // an answer with no length that ends when the server hangs up is whole
        let port = serve_once(b"HTTP/1.1 200 OK\r\n\r\nhello", Duration::ZERO, false);
        assert_eq!(split_body(&exchange_within("127.0.0.1", port, ASK, Duration::from_secs(1), Duration::from_secs(3)).unwrap()), "hello");
        let port = serve_once(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello", Duration::ZERO, false);
        assert_eq!(split_body(&exchange_within("127.0.0.1", port, ASK, Duration::from_secs(1), Duration::from_secs(3)).unwrap()), "hello");
    }

    #[test]
    fn an_answer_over_the_cap_is_refused_also_when_its_end_arrives_in_one_piece_with_the_rest() {
        const ANSWER: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello";
        let ask = |max: usize| exchange_capped("127.0.0.1", serve_once(ANSWER, Duration::from_secs(1), false), ASK, Duration::from_secs(1), Duration::from_secs(3), max as u64);
        assert_eq!(split_body(&ask(ANSWER.len()).unwrap()), "hello", "exactly the most is read");
        for less in 1..=5 {
            let e = ask(ANSWER.len() - less).unwrap_err().to_string();
            assert_eq!(e, msg!("http-too-much", host = "127.0.0.1"), "{less} over");
        }
    }

    #[test]
    fn only_addresses_on_this_network_are_local() {
        for a in ["192.168.1.20", "10.0.0.5", "172.16.3.4", "127.0.0.1:5555", "169.254.1.1", "fe80::1", "[::1]:1400", "fd00::2"] {
            assert!(is_local_address(a), "{a}");
        }
        for a in ["8.8.8.8", "1.1.1.1:1400", "evil.example.com", "localhost", "", "192.168.1.20.example.com", "2001:db8::1", "224.0.0.1", "100.128.0.1", "1.0.0.1", "127.1", "2130706433", "0x7f.1"] {
            assert!(!is_local_address(a), "{a}");
        }
        for a in ["100.64.0.1", "100.127.255.255", "0.0.0.0", "0.1.2.3"] {
            assert!(is_local_address(a), "{a}");
        }
    }

    #[test]
    fn addresses_set_aside_for_other_uses_are_not_public_but_are_not_speakers() {
        let ip = |a: &str| -> IpAddr { a.parse().unwrap() };
        for a in [
            "224.0.0.1", "239.255.255.250", "192.0.0.1", "192.0.0.255", "198.18.0.1", "198.19.255.255", "240.0.0.1", "255.255.255.255", "255.255.255.254",
            "ff02::1", "ff00::", "ff0e::1", "fec0::1", "feff::1", "64:ff9b:1::1", "64:ff9b:1:ffff::1",
            "2002:c0a8:0114::1", "2002:0a00:0001::", "2002:7f00:0001::1", "2002:a9fe:0101::", "::ffff:224.0.0.1", "::ffff:255.255.255.255",
        ] {
            assert!(is_not_public_ip(ip(a)), "{a}");
            assert!(!is_local_address(a), "{a} is no address for a speaker");
        }
        // what a speaker may have is not public either
        for a in ["192.168.1.20", "10.0.0.5", "127.0.0.1", "169.254.1.1", "100.64.0.1", "0.0.0.0", "fe80::1", "fd00::2", "::1", "::ffff:192.168.1.20"] {
            assert!(is_not_public_ip(ip(a)), "{a}");
            assert!(is_local_address(a), "{a}");
        }
        for a in ["8.8.8.8", "1.1.1.1", "192.0.1.1", "198.20.0.1", "223.255.255.255", "2002:0808:0808::1", "64:ff9b:2::1", "2606:4700::1111", "2001:db8::1"] {
            assert!(!is_not_public_ip(ip(a)), "{a}");
        }
    }

    #[test]
    fn the_odd_ways_to_write_an_address_are_read_like_the_system_reads_them() {
        let a = |s: &str| legacy_ipv4(s);
        let lo = Some(std::net::Ipv4Addr::LOCALHOST);
        assert_eq!(a("127.1"), lo);
        assert_eq!(a("2130706433"), lo);
        assert_eq!(a("0x7f.1"), lo);
        assert_eq!(a("0x7f000001"), lo);
        assert_eq!(a("0177.0.0.1"), lo);
        assert_eq!(a("127.0.0.1."), lo);
        assert_eq!(a("192.168.1.1"), Some(std::net::Ipv4Addr::new(192, 168, 1, 1)));
        assert_eq!(a("10.1"), Some(std::net::Ipv4Addr::new(10, 0, 0, 1)));
        for name in ["radio.example", "localhost", "a.b.c.d.e", "1.2.3.4.5", "256.1", "4294967296", "", "1..2", "-1", "+1", "0xg"] {
            assert_eq!(a(name), None, "{name}");
        }
    }

    #[test]
    fn completeness_follows_the_headers() {
        assert!(!complete(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhel"));
        assert!(complete(b"HTTP/1.1 200 OK\r\ncontent-length: 5\r\n\r\nhello"));
        assert!(!complete(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n"));
        assert!(complete(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n\r\n"));
        assert!(complete(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n"), "a size we can't read doesn't hang");
        assert!(!complete(b"HTTP/1.1 200 OK\r\n\r\nno length: the end is the close"));
        assert!(!complete(b"HTTP/1.1 200 OK\r\nContent-Le"));
    }

    /// The made-up speaker's address (from the range set aside for examples) and any other device: a test that gets this far is refused at once,
    /// whether or not `SONOSTUNE_NO_NETWORK` is set (the window's tests start sessions that look for rooms).
    #[test]
    fn a_test_is_refused_a_connection_to_any_device_but_this_computer() {
        for address in ["192.0.2.10", "192.168.1.20:1400", "10.0.0.5"] {
            let started = Instant::now();
            let e = soap_within(address, ("/ZoneGroupTopology/Control", "ZoneGroupTopology"), "GetZoneGroupState", "", Duration::from_secs(30)).unwrap_err().to_string();
            assert!(started.elapsed() < Duration::from_secs(1), "{address} was tried: {e}");
            assert!(e.contains("never connects") || crate::adapters::demo::network_off(), "{address}: {e}");
        }
    }

    #[test]
    fn a_description_cannot_put_markup_or_line_breaks_into_a_request() {
        for service in ["urn:x\"><evil/>", "urn:a&b", "urn:a<b", "urn:a\r\nX: y"] {
            let e = soap_to("127.0.0.1:1", "/ctl", service, "Browse", "").unwrap_err().to_string();
            assert!(e.contains("address we can't use"), "{service}: {e}");
        }
        assert!(soap_to("127.0.0.1:1", "/a b", "urn:x", "Browse", "").unwrap_err().to_string().contains("can't use"));
    }

    #[test]
    fn endpoint_defaults_to_1400_and_accepts_host_port() {
        assert_eq!(endpoint("192.0.2.49"), ("192.0.2.49", 1400));
        assert_eq!(endpoint("127.0.0.1:5555"), ("127.0.0.1", 5555));
        assert_eq!(endpoint("fe80::1"), ("fe80::1", 1400)); // bare IPv6 is not host:port
    }

    #[test]
    fn endpoint_reads_a_bracketed_ipv6_address_with_or_without_a_port() {
        assert_eq!(endpoint("[fe80::1]:1400"), ("fe80::1", 1400));
        assert_eq!(endpoint("[::1]:5555"), ("::1", 5555));
        assert_eq!(endpoint("[fe80::1]"), ("fe80::1", 1400));
        assert_eq!(endpoint("[fe80::1]:nope"), ("fe80::1", 1400));
        assert_eq!(ip_of("[::1]:1400"), Some("::1".parse().unwrap()));
    }

    #[test]
    fn a_name_lookup_that_takes_too_long_is_given_up_on() {
        let t = Instant::now();
        let e = resolve_by(Duration::from_millis(100), || {
            std::thread::sleep(Duration::from_secs(3));
            Ok(Vec::new())
        })
        .unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::TimedOut);
        assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
        let ok: SocketAddr = "127.0.0.1:1400".parse().unwrap();
        assert_eq!(resolve_by(Duration::from_secs(2), move || Ok(vec![ok])).unwrap(), [ok]);
        assert_eq!(resolve_by(Duration::from_secs(2), || Err(std::io::Error::other("no"))).unwrap_err().kind(), std::io::ErrorKind::Other);
    }

    #[test]
    fn soap_errors_keep_the_speakers_code() {
        let e = SoapError { action: "SetEQ".into(), http: 500, upnp: Some(402) };
        assert!(e.is_absent());
        assert_eq!(e.to_string(), "SetEQ failed (HTTP 500, UPnP 402)");
        assert_eq!(crate::i18n::tests::in_language("nl", || e.to_string()), "SetEQ is mislukt (HTTP 500, UPnP 402)");
        let bare = SoapError { action: "Play".into(), http: 500, upnp: None };
        assert_eq!(bare.to_string(), "Play failed (HTTP 500)");
        assert_eq!(crate::i18n::tests::in_language("nl", || bare.to_string()), "Play is mislukt (HTTP 500)");
        let boxed: Box<dyn std::error::Error + Send + Sync> = Box::new(e);
        assert_eq!(soap_error(boxed.as_ref()).and_then(|e| e.upnp), Some(402));
        let other: Box<dyn std::error::Error + Send + Sync> = "timed out".into();
        assert!(soap_error(other.as_ref()).is_none());
    }

    /// A server that answers every request with `reply`.
    fn answers_with(reply: &'static str) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = l.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            for c in l.incoming().flatten() {
                let mut c = c;
                let mut req = [0u8; 4096];
                let _ = c.read(&mut req);
                let _ = c.write_all(reply.as_bytes());
            }
        });
        at
    }

    const FORBIDDEN: &str = "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";

    #[test]
    fn a_403_from_a_speaker_is_the_upnp_switch_being_off() {
        let at = answers_with(FORBIDDEN);
        let e = soap(&at, RENDER, "GetVolume", "").unwrap_err();
        assert!(e.downcast_ref::<UpnpOff>().is_some(), "{e}");
        let e = soap_within(&at, TOPOLOGY, "GetZoneGroupState", "", Duration::from_secs(3)).unwrap_err();
        assert!(e.downcast_ref::<UpnpOff>().is_some(), "{e}");
    }

    #[test]
    fn a_403_from_a_music_server_is_not_blamed_on_the_speaker() {
        let at = answers_with(FORBIDDEN);
        let e = soap_to(&at, "/ctl", "urn:schemas-upnp-org:service:ContentDirectory:1", "Browse", "").unwrap_err();
        assert!(e.downcast_ref::<UpnpOff>().is_none(), "{e}");
        assert_eq!(soap_error(&*e).map(|s| s.http), Some(403));
    }

    #[test]
    fn other_refusals_stay_as_they_were() {
        for (reply, http) in [("HTTP/1.1 500 Oops\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", 500), ("HTTP/1.1 401 No\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", 401)] {
            let e = soap(&answers_with(reply), RENDER, "GetVolume", "").unwrap_err();
            assert_eq!(soap_error(&*e).map(|s| s.http), Some(http), "{e}");
        }
        // a 403 that carries a UPnP error code is the speaker answering about this one action
        let with_code: &'static str = "HTTP/1.1 403 Forbidden\r\nContent-Length: 40\r\nConnection: close\r\n\r\n<errorCode>402</errorCode>0123456789012345";
        let e = soap(&answers_with(with_code), RENDER, "GetVolume", "").unwrap_err();
        assert!(soap_error(&*e).is_some_and(|s| s.upnp == Some(402)), "{e}");
    }
}
