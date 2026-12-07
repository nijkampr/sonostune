//! Looking at web links with plain HTTP: ask a server for its headers (and for
//! a small playlist, its text). Links behind https can't be read without an
//! encryption library, so they are passed on unchecked.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use crate::app::ports::{Probe, Web};
use crate::domain::link::{self, Link};
use crate::R;

const TIMEOUT: Duration = Duration::from_secs(5);
const MAX_HEAD: u64 = 16 * 1024;
const MAX_TEXT: u64 = 256 * 1024;
const HOPS: usize = 4;

pub struct WebLinks;

/// What the server answered: the status, the headers (names in lower case) and the start of the body.
struct Answer {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Answer {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
}

fn unreachable(link: &Link, why: &str) -> String {
    format!("Couldn't open {}: {why}. Check the link is right and that this computer is online, then try again.", link.host)
}

/// One GET. A stream never ends, so only the head is read, unless the body is wanted (and then no more than \`MAX_TEXT\`).
fn get(link: &Link, body: bool) -> R<Answer> {
    let addr = (link.host.as_str(), link.port).to_socket_addrs().map_err(|e| unreachable(link, &e.to_string()))?.next().ok_or_else(|| unreachable(link, "no such address"))?;
    let mut s = TcpStream::connect_timeout(&addr, TIMEOUT).map_err(|e| unreachable(link, &e.to_string()))?;
    s.set_read_timeout(Some(TIMEOUT))?;
    s.set_write_timeout(Some(TIMEOUT))?;
    let host = if link.port == 80 { link.host.clone() } else { format!("{}:{}", link.host, link.port) };
    let req = format!("GET {} HTTP/1.0\r\nHost: {host}\r\nUser-Agent: sonostune\r\nAccept: */*\r\nConnection: close\r\n\r\n", link.path);
    s.write_all(req.as_bytes()).map_err(|e| unreachable(link, &e.to_string()))?;
    let mut buf = Vec::new();
    let limit = if body { MAX_TEXT } else { MAX_HEAD };
    let mut chunk = [0u8; 2048];
    let mut src = (&mut s).take(limit);
    loop {
        if !body && buf.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
        match src.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            // a stream that stalls after its head still gave us the head
            Err(e) if !buf.is_empty() && matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => break,
            Err(e) => return Err(unreachable(link, &e.to_string()).into()),
        }
    }
    parse_answer(&buf).ok_or_else(|| unreachable(link, "it didn't answer like a web server").into())
}

fn parse_answer(raw: &[u8]) -> Option<Answer> {
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n");
    let (head, body) = match split {
        Some(i) => (&raw[..i], &raw[i + 4..]),
        None => (raw, &[][..]),
    };
    let head = String::from_utf8_lossy(head);
    let mut lines = head.lines();
    let status_line = lines.next()?;
    let mut parts = status_line.split_whitespace();
    // "HTTP/1.1 200 OK", and "ICY 200 OK" from older radio servers
    let proto = parts.next()?;
    if !(proto.starts_with("HTTP/") || proto == "ICY") {
        return None;
    }
    let status = parts.next()?.parse().ok()?;
    let headers = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string())).collect();
    Some(Answer { status, headers, body: crate::adapters::upnp::http::body_bytes(&[&b"\r\n\r\n"[..], body].concat()) })
}

/// Follow redirects to other http addresses. None at the end when the way on is https (not readable here).
fn fetch(link: &Link, body: bool) -> R<Option<Answer>> {
    let mut here = link.clone();
    for _ in 0..HOPS {
        if here.https {
            return Ok(None);
        }
        let answer = get(&here, body)?;
        match answer.status {
            200..=299 => return Ok(Some(answer)),
            301 | 302 | 303 | 307 | 308 => {
                let to = answer.header("location").ok_or_else(|| unreachable(&here, "it sent us on without saying where"))?;
                here = if to.contains("://") { link::parse(to)? } else { link::parse(&format!("http://{}:{}{}", here.host, here.port, if to.starts_with('/') { to.to_string() } else { format!("/{to}") }))? };
            }
            404 | 410 => return Err(format!("There is nothing at that link ({}). Check it is copied whole, or look for the station's current stream link, then try again.", answer.status).into()),
            401 | 403 => return Err(format!("The site wouldn't let us in ({}). Look for a stream link that doesn't need a login, then try again.", answer.status).into()),
            code => return Err(format!("The site answered with an error ({code}). Try again in a minute, or look for another stream link.").into()),
        }
    }
    Err("That link sends us round in circles. Look for the station's direct stream link, then try again.".to_string().into())
}

impl Web for WebLinks {
    fn probe(&self, link: &Link) -> R<Probe> {
        Ok(match fetch(link, false)? {
            Some(a) => Probe { content_type: a.header("content-type").map(str::to_string), station: a.header("icy-name").map(str::to_string) },
            None => Probe::default(),
        })
    }

    fn read_text(&self, link: &Link) -> R<String> {
        match fetch(link, true)? {
            Some(a) => Ok(String::from_utf8_lossy(&a.body).to_string()),
            None => Err("Sonostune can't open playlists that start with https:// yet. Open the playlist in your browser, copy the first stream link inside it, and play that.".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// A server on this computer that answers every connection with \`reply\`, then closes. Never leaves the machine.
    fn serve(replies: Vec<String>) -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for reply in replies {
                let Ok((mut c, _)) = l.accept() else { return };
                let mut req = [0u8; 1024];
                let _ = c.read(&mut req);
                let _ = c.write_all(reply.as_bytes());
            }
        });
        port
    }

    fn at(port: u16, path: &str) -> Link {
        link::parse(&format!("http://127.0.0.1:{port}{path}")).unwrap()
    }

    #[test]
    fn the_headers_of_a_stream_say_its_type_and_name() {
        let port = serve(vec!["ICY 200 OK\r\nicy-name: Jazz FM\r\nContent-Type: audio/mpeg\r\n\r\n\u{1}\u{2}stream".into()]);
        let p = WebLinks.probe(&at(port, "/live")).unwrap();
        assert_eq!((p.content_type.as_deref(), p.station.as_deref()), (Some("audio/mpeg"), Some("Jazz FM")));
    }

    #[test]
    fn a_web_page_shows_as_html() {
        let port = serve(vec!["HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<html>".into()]);
        let p = WebLinks.probe(&at(port, "/")).unwrap();
        assert!(link::content_of(p.content_type.as_deref().unwrap()).is_err());
    }

    #[test]
    fn a_redirect_is_followed_and_a_playlist_is_read() {
        let port = serve(vec!["HTTP/1.1 302 Found\r\nLocation: /real.m3u\r\n\r\n".into(), "HTTP/1.0 200 OK\r\nContent-Type: audio/x-mpegurl\r\n\r\n#EXTM3U\nhttp://s.example/live\n".into()]);
        let text = WebLinks.read_text(&at(port, "/go")).unwrap();
        assert_eq!(text, "#EXTM3U\nhttp://s.example/live\n");
    }

    #[test]
    fn a_missing_page_and_a_locked_one_say_what_to_do() {
        let port = serve(vec!["HTTP/1.1 404 Not Found\r\n\r\n".into(), "HTTP/1.1 403 Forbidden\r\n\r\n".into(), "HTTP/1.1 500 Oops\r\n\r\n".into()]);
        let e = WebLinks.probe(&at(port, "/a")).unwrap_err().to_string();
        assert!(e.contains("nothing at that link") && e.contains("try again"), "{e}");
        let e = WebLinks.probe(&at(port, "/a")).unwrap_err().to_string();
        assert!(e.contains("wouldn't let us in"), "{e}");
        let e = WebLinks.probe(&at(port, "/a")).unwrap_err().to_string();
        assert!(e.contains("error (500)"), "{e}");
    }

    #[test]
    fn something_that_is_not_a_web_server_is_refused() {
        let port = serve(vec!["hello there\r\n\r\n".into()]);
        let e = WebLinks.probe(&at(port, "/")).unwrap_err().to_string();
        assert!(e.contains("didn't answer like a web server") && e.contains("try again"), "{e}");
    }

    #[test]
    fn a_closed_port_says_it_could_not_open_the_link() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        drop(l);
        let e = WebLinks.probe(&at(port, "/")).unwrap_err().to_string();
        assert!(e.starts_with("Couldn't open 127.0.0.1") && e.contains("try again"), "{e}");
    }

    #[test]
    fn endless_redirects_stop() {
        let port = serve(vec!["HTTP/1.1 302 Found\r\nLocation: /a\r\n\r\n".into(); 6]);
        assert!(WebLinks.probe(&at(port, "/a")).unwrap_err().to_string().contains("round in circles"));
    }

    #[test]
    fn https_is_passed_on_unchecked_and_its_playlists_are_not_read() {
        let l = link::parse("https://radio.example/live").unwrap();
        assert_eq!(WebLinks.probe(&l).unwrap(), Probe::default());
        assert!(WebLinks.read_text(&l).unwrap_err().to_string().contains("https://"));
    }
}
