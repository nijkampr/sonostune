//! Album art: one plain HTTP GET from the speaker (or whoever it names), with
//! a short deadline and a size limit. Only `http://`; there is no TLS here, so
//! art that lives behind `https://` is left out and the window shows a plain square.

use std::io::Read;
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

use super::upnp::http::{body_bytes, endpoint, status_code};
use crate::R;

/// How long the whole fetch may take.
pub const TIMEOUT: Duration = Duration::from_secs(5);
/// The largest picture we take.
pub const MAX_BYTES: u64 = 2 * 1024 * 1024;

/// "host:port" and the path of an `http://` address. Anything else is None.
fn split(url: &str) -> Option<(String, String)> {
    let rest = url.get(..7).filter(|p| p.eq_ignore_ascii_case("http://")).map(|_| &url[7..])?;
    let (auth, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if auth.is_empty() || auth.contains('@') || auth.starts_with('[') || path.contains(char::is_whitespace) {
        return None;
    }
    let auth = if auth.contains(':') { auth.to_string() } else { format!("{auth}:80") };
    Some((auth, path.to_string()))
}

/// The picture's bytes. Errors are for the log only; the window shows a plain
/// square whatever went wrong.
pub fn fetch(url: &str, timeout: Duration, max: u64) -> R<Vec<u8>> {
    let (auth, path) = split(url).ok_or("not a plain http address")?;
    let (host, port) = endpoint(&auth);
    let deadline = Instant::now() + timeout;
    let left = || deadline.saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
    let sa = (host, port).to_socket_addrs()?.next().ok_or("can't find the host")?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;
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

    #[test]
    fn only_plain_http_addresses_are_split() {
        assert_eq!(split("http://192.0.2.1:1400/getaa?s=1"), Some(("192.0.2.1:1400".into(), "/getaa?s=1".into())));
        assert_eq!(split("HTTP://example.com"), Some(("example.com:80".into(), "/".into())));
        assert_eq!(split("https://i.scdn.co/image/abc"), None);
        assert_eq!(split("ftp://x/y"), None);
        assert_eq!(split("http:///x"), None);
        assert_eq!(split("http://user@host/x"), None);
        assert_eq!(split("http://host/a b"), None);
        assert_eq!(split("x"), None);
    }

    #[test]
    fn a_picture_comes_back_as_bytes_that_are_not_text() {
        let bytes: Vec<u8> = (0..=255u8).collect();
        let url = serve(ok(&bytes), NOW);
        assert_eq!(fetch(&url, TIMEOUT, MAX_BYTES).unwrap(), bytes);
    }

    #[test]
    fn a_chunked_picture_is_put_back_together() {
        let r = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\n\xff\xd8\x00\r\n2\r\n\x01\xfe\r\n0\r\n\r\n".to_vec();
        let url = serve(r, NOW);
        assert_eq!(fetch(&url, TIMEOUT, MAX_BYTES).unwrap(), vec![0xff, 0xd8, 0x00, 0x01, 0xfe]);
    }

    #[test]
    fn an_answer_that_is_not_200_is_no_picture() {
        let url = serve(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".to_vec(), NOW);
        assert!(fetch(&url, TIMEOUT, MAX_BYTES).is_err());
        let url = serve(b"HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/\r\n\r\n".to_vec(), NOW);
        assert!(fetch(&url, TIMEOUT, MAX_BYTES).is_err(), "redirects are not followed");
        let url = serve(ok(b""), NOW);
        assert!(fetch(&url, TIMEOUT, MAX_BYTES).is_err(), "an empty body is no picture");
    }

    #[test]
    fn a_picture_over_the_limit_is_refused() {
        let url = serve(ok(&vec![7u8; 10_000]), NOW);
        assert!(fetch(&url, TIMEOUT, 9_999).is_err());
        let url = serve(ok(&vec![7u8; 10_000]), NOW);
        assert_eq!(fetch(&url, TIMEOUT, 10_000).unwrap().len(), 10_000, "exactly the limit is fine");
        // a flood with no end stops at the limit instead of filling memory
        let url = serve(ok(&vec![7u8; 100_000]), NOW);
        assert!(fetch(&url, TIMEOUT, 1_000).is_err());
    }

    #[test]
    fn a_host_that_goes_quiet_is_given_up_on() {
        let url = serve(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nab".to_vec(), Duration::from_secs(3));
        let t = Instant::now();
        assert!(fetch(&url, Duration::from_millis(300), MAX_BYTES).is_err());
        assert!(t.elapsed() < Duration::from_secs(2), "the deadline holds");
    }

    #[test]
    fn a_dead_address_or_https_is_an_error_not_a_hang() {
        assert!(fetch("http://127.0.0.1:1/x", Duration::from_millis(500), MAX_BYTES).is_err());
        assert!(fetch("https://example.com/x", TIMEOUT, MAX_BYTES).is_err());
    }
}
