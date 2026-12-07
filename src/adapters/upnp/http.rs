//! Just enough HTTP for UPnP: one request per connection, plain or chunked
//! replies, and SOAP calls that keep the speaker's own error code.

use std::fmt;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use super::xml::tag;
use crate::R;

/// Sonos speakers listen here.
pub const PORT: u16 = 1400;

/// (control path, service name)
pub type Service = (&'static str, &'static str);
pub const RENDER: Service = ("/MediaRenderer/RenderingControl/Control", "RenderingControl");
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
}

impl fmt::Display for SoapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} failed (HTTP {}", self.action, self.http)?;
        if let Some(c) = self.upnp {
            write!(f, ", UPnP {c}")?;
        }
        write!(f, ")")
    }
}

impl std::error::Error for SoapError {}

/// The SOAP error inside a boxed error, if that's what it is.
pub fn soap_error<'a>(e: &'a (dyn std::error::Error + Send + Sync + 'static)) -> Option<&'a SoapError> {
    e.downcast_ref::<SoapError>()
}

/// `192.168.1.20` means port 1400; `host:port` is used as given (the tests
/// point the client at a fake speaker that way). A bare IPv6 address is not
/// host:port.
pub fn endpoint(address: &str) -> (&str, u16) {
    match address.rsplit_once(':') {
        Some((h, p)) if !h.contains(':') => p.parse().map(|p| (h, p)).unwrap_or((address, PORT)),
        _ => (address, PORT),
    }
}

/// The largest reply we read from a speaker.
const MAX_REPLY: u64 = 8 * 1024 * 1024;

fn exchange(host: &str, port: u16, raw: &[u8], connect: Duration) -> R<Vec<u8>> {
    let sa = (host, port).to_socket_addrs()?.next().ok_or_else(|| format!("can't find {host}"))?;
    let mut s = TcpStream::connect_timeout(&sa, connect).map_err(|e| format!("can't reach {host}: {e}"))?;
    s.set_read_timeout(Some(Duration::from_secs(6)))?;
    s.set_write_timeout(Some(Duration::from_secs(6)))?;
    s.write_all(raw)?;
    let mut buf = Vec::new();
    // Sonos replies are a few hundred KB at most; refuse to buffer more.
    s.take(MAX_REPLY).read_to_end(&mut buf)?;
    Ok(buf)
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
    soap_to(address, path, &format!("urn:schemas-upnp-org:service:{name}:1"), action, args)
}

/// Like `soap`, for a service whose control path and full type came from the device's own description
/// (a music server): `service` is like `urn:schemas-upnp-org:service:ContentDirectory:1`.
pub fn soap_to(address: &str, path: &str, service: &str, action: &str, args: &str) -> R<String> {
    let (host, port) = endpoint(address);
    let body = format!(
        "<?xml version=\"1.0\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" \
s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body>\
<u:{action} xmlns:u=\"{service}\">{args}</u:{action}>\
</s:Body></s:Envelope>"
    );
    let req = format!(
        "POST {path} HTTP/1.1\r\nHOST: {host}:{port}\r\n\
CONTENT-TYPE: text/xml; charset=\"utf-8\"\r\n\
SOAPACTION: \"{service}#{action}\"\r\n\
CONTENT-LENGTH: {len}\r\nConnection: close\r\n\r\n{body}",
        len = body.len()
    );
    let resp = exchange(host, port, req.as_bytes(), CONNECT)?;
    let code = status_code(&resp);
    let b = split_body(&resp);
    if code != 200 {
        let upnp = tag(&b, "errorCode").and_then(|c| c.trim().parse().ok());
        return Err(Box::new(SoapError { action: action.into(), http: code, upnp }));
    }
    Ok(b)
}

pub fn get(address: &str, path: &str, connect: Duration) -> R<String> {
    let (host, port) = endpoint(address);
    let req = format!("GET {path} HTTP/1.1\r\nHOST: {host}:{port}\r\nConnection: close\r\n\r\n");
    let resp = exchange(host, port, req.as_bytes(), connect)?;
    match status_code(&resp) {
        200 => Ok(split_body(&resp)),
        code => Err(format!("GET {path} answered HTTP {code}").into()),
    }
}

#[cfg(test)]
mod tests {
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

    #[test]
    fn endpoint_defaults_to_1400_and_accepts_host_port() {
        assert_eq!(endpoint("192.0.2.49"), ("192.0.2.49", 1400));
        assert_eq!(endpoint("127.0.0.1:5555"), ("127.0.0.1", 5555));
        assert_eq!(endpoint("fe80::1"), ("fe80::1", 1400)); // bare IPv6 is not host:port
    }

    #[test]
    fn soap_errors_keep_the_speakers_code() {
        let e = SoapError { action: "SetEQ".into(), http: 500, upnp: Some(402) };
        assert!(e.is_absent());
        assert_eq!(e.to_string(), "SetEQ failed (HTTP 500, UPnP 402)");
        let boxed: Box<dyn std::error::Error + Send + Sync> = Box::new(e);
        assert_eq!(soap_error(boxed.as_ref()).and_then(|e| e.upnp), Some(402));
        let other: Box<dyn std::error::Error + Send + Sync> = "timed out".into();
        assert!(soap_error(other.as_ref()).is_none());
    }
}
