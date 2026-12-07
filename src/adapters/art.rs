//! Album art: one plain HTTP GET from the speaker (or whoever it names), with
//! a short deadline and a size limit. Only `http://` to an address on this
//! network, given as an IP number: no name lookups, no TLS, no redirects. Art
//! anywhere else is left out and the window shows a plain square.

use std::io::Read;
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use super::upnp::http::{body_bytes, status_code};
use crate::R;

/// How long the whole fetch may take.
pub const TIMEOUT: Duration = Duration::from_secs(5);
/// The largest picture we take.
pub const MAX_BYTES: u64 = 2 * 1024 * 1024;

/// Where to connect and the path, for an `http://` address whose host is an IP
/// literal on this network (private, loopback or link-local). A name, a public
/// address or anything else is None, so a bad address never causes a lookup or
/// a connection. The speaker's own art (`/getaa`) is always on this network.
fn target(url: &str) -> Option<(SocketAddr, String, String)> {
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
    local(sa.ip()).then(|| (sa, auth.to_string(), path.to_string()))
}

fn local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => v.is_private() || v.is_loopback() || v.is_link_local(),
        IpAddr::V6(v) => match v.to_ipv4_mapped() {
            Some(m) => local(IpAddr::V4(m)),
            None => v.is_loopback() || (v.segments()[0] & 0xfe00) == 0xfc00 || (v.segments()[0] & 0xffc0) == 0xfe80,
        },
    }
}

/// The picture's bytes. Errors are for the log only; the window shows a plain
/// square whatever went wrong.
pub fn fetch(url: &str, timeout: Duration, max: u64) -> R<Vec<u8>> {
    let (sa, auth, path) = target(url).ok_or("not an http address on this network")?;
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
    fn only_http_to_an_ip_on_this_network_is_a_target() {
        let ok = |u: &str| target(u).map(|(sa, auth, path)| (sa.to_string(), auth, path));
        assert_eq!(ok("http://192.168.1.20:1400/getaa?s=1"), Some(("192.168.1.20:1400".into(), "192.168.1.20:1400".into(), "/getaa?s=1".into())));
        assert_eq!(ok("HTTP://10.0.0.5").map(|t| t.0), Some("10.0.0.5:80".into()));
        assert_eq!(ok("http://[fe80::1]:1400/x").map(|t| t.0), Some("[fe80::1]:1400".into()));
        assert_eq!(ok("http://[::1]/x").map(|t| t.0), Some("[::1]:80".into()));
        // every private range, at its edges
        for u in ["10.0.0.0", "10.255.255.255", "172.16.0.1", "172.31.255.255", "192.168.0.1", "127.0.0.1", "169.254.1.1"] {
            assert!(target(&format!("http://{u}/x")).is_some(), "{u}");
        }
        for u in ["172.15.255.255", "172.32.0.0", "11.0.0.1", "192.169.0.1", "8.8.8.8", "169.253.0.1", "128.0.0.1", "0.0.0.0"] {
            assert!(target(&format!("http://{u}/x")).is_none(), "{u}");
        }
        assert!(target("http://[fc00::1]/x").is_some() && target("http://[fd12::1]/x").is_some());
        assert!(target("http://[fe80::1]/x").is_some() && target("http://[febf::1]/x").is_some());
        assert!(target("http://[fe00::1]/x").is_none() && target("http://[fec0::1]/x").is_none());
        assert!(target("http://[2001:db8::1]/x").is_none());
        assert!(target("http://[::ffff:192.168.1.1]/x").is_some(), "a v4 address in v6 clothes counts as the v4 one");
        assert!(target("http://[::ffff:8.8.8.8]/x").is_none());
    }

    #[test]
    fn names_public_addresses_and_https_are_refused_before_any_network_call() {
        for u in [
            "http://example.com/x",
            "http://localhost:1400/x",
            "http://speaker.local/x",
            "http://8.8.8.8/x",
            "http://203.0.113.1:80/x",
            "https://192.168.1.20/x",
            "https://i.scdn.co/image/abc",
            "ftp://10.0.0.1/x",
            "http:///x",
            "http://user@10.0.0.1/x",
            "http://10.0.0.1/a b",
            "http://10.0.0.1:99999/x",
            "x",
        ] {
            assert!(target(u).is_none(), "{u}");
            let t = Instant::now();
            assert!(fetch(u, TIMEOUT, MAX_BYTES).is_err(), "{u}");
            assert!(t.elapsed() < Duration::from_millis(200), "{u} was refused without waiting on the network");
        }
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
    fn a_dead_address_is_an_error_not_a_hang() {
        assert!(fetch("http://127.0.0.1:1/x", Duration::from_millis(500), MAX_BYTES).is_err());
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
