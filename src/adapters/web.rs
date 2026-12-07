//! Looking at web links: ask a server for its headers (and for a small
//! playlist, its text) before the speaker is given the link. Each call
//! gets the time that is left of the whole check (redirects and reading
//! included), so a server that never finishes can't hold us up.

use std::sync::Arc;
use std::time::Duration;

use ureq::tls::{TlsConfig, TlsProvider};
use ureq::{Agent, Error};

use crate::app::ports::{Probe, Web, WebPage, SLOW};
use crate::domain::link::Link;
use crate::R;

const REDIRECTS: u32 = 4;
/// The most of a playlist we read.
const MAX_PLAYLIST: u64 = 256 * 1024;

pub struct WebLinks;

impl WebLinks {
    fn agent(&self, within: Duration) -> Agent {
        // ring (plain C, builds the same everywhere) instead of aws-lc-rs (needs cmake); rustls marks it deprecated
        // for lacking post-quantum key exchange, which a radio link doesn't need
        #[allow(deprecated)]
        let provider = rustls::crypto::ring::default_provider();
        let tls = TlsConfig::builder().provider(TlsProvider::Rustls).unversioned_rustls_crypto_provider(Arc::new(provider)).build();
        Agent::config_builder()
            .timeout_global(Some(within))
            .max_redirects(REDIRECTS)
            .http_status_as_error(false)
            .user_agent("sonostune")
            .tls_config(tls)
            .build()
            .into()
    }

    /// One GET. The body is not read here: a stream never ends, so it is dropped (and the connection closed) unharmed.
    fn get(&self, link: &Link, within: Duration) -> R<ureq::http::Response<ureq::Body>> {
        let answer = self.agent(within).get(&link.url).call().map_err(|e| said(link, e))?;
        match answer.status().as_u16() {
            200..=299 => Ok(answer),
            404 | 410 => Err("There is nothing at that link (404). Check it is copied whole, or look for the station's current stream link, then try again.".into()),
            401 | 403 => Err(format!("The site wouldn't let us in ({}). Look for a stream link that doesn't need a login, then try again.", answer.status().as_u16()).into()),
            code => Err(format!("The site answered with an error ({code}). Try again in a minute, or look for another stream link.").into()),
        }
    }
}

/// What went wrong in words that don't blame the wrong thing.
fn said(link: &Link, e: Error) -> String {
    match e {
        Error::Timeout(_) => SLOW.into(),
        // the link we parsed ourselves is fine, so a bad address here came from a redirect
        Error::TooManyRedirects | Error::RedirectFailed | Error::BadUri(_) | Error::RequireHttpsOnly(_) => "That link sends us somewhere we can't follow. Try the station's direct stream link.".into(),
        Error::HostNotFound => format!("Couldn't find {} on the internet. Check the link is copied right and that this computer is online, then try again.", link.host),
        Error::Tls(_) | Error::Rustls(_) | Error::Pem(_) => format!("Couldn't make a safe connection to {}. Its security certificate may be wrong or out of date. Try the station's other stream link, or one that starts with http://.", link.host),
        // Shoutcast version 1 answers "ICY 200 OK", which is not HTTP
        Error::Protocol(_) | Error::Http(_) | Error::LargeResponseHeader(..) => "That station uses an old kind of radio server this check can't read yet. Look for another stream link for the station.".into(),
        e => format!("Couldn't open {}: {e}. Check the link is right and that this computer is online, then try again.", link.host),
    }
}

fn header(answer: &ureq::http::Response<ureq::Body>, name: &str) -> Option<String> {
    answer.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_string)
}

impl Web for WebLinks {
    fn probe(&self, link: &Link, within: Duration) -> R<Probe> {
        let answer = self.get(link, within)?;
        Ok(Probe { content_type: header(&answer, "content-type"), station: header(&answer, "icy-name") })
    }

    fn read_playlist(&self, link: &Link, within: Duration) -> R<WebPage> {
        let mut answer = self.get(link, within)?;
        let content_type = header(&answer, "content-type");
        let body = answer.body_mut().with_config().limit(MAX_PLAYLIST).read_to_vec().map_err(|e| match e {
            Error::BodyExceedsLimit(_) => "That playlist is far bigger than a list of stations. Look for the station's direct stream link instead.".to_string(),
            e => said(link, e),
        })?;
        Ok(WebPage { content_type, text: String::from_utf8_lossy(&body).to_string() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::link;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::Instant;

    /// A server on this computer that answers each connection with the next reply, then closes. Never leaves the machine.
    fn serve(replies: Vec<String>) -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for reply in replies {
                let Ok((mut c, _)) = l.accept() else { return };
                let mut req = [0u8; 2048];
                let _ = c.read(&mut req);
                let _ = c.write_all(reply.as_bytes());
            }
        });
        port
    }

    fn at(port: u16, path: &str) -> Link {
        link::parse(&format!("http://127.0.0.1:{port}{path}")).unwrap()
    }

    /// Longer than any test needs.
    const LONG: Duration = Duration::from_secs(8);

    #[test]
    fn the_headers_of_a_stream_say_its_type_and_name_and_the_stream_is_not_read() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            let mut req = [0u8; 2048];
            let _ = c.read(&mut req);
            let _ = c.write_all(b"HTTP/1.0 200 OK\r\nicy-name: Jazz FM\r\nContent-Type: audio/mpeg\r\n\r\n");
            // a stream that never ends: we must be gone long before it does
            while c.write_all(&[0u8; 1024]).is_ok() {
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        let t = Instant::now();
        let p = WebLinks.probe(&at(port, "/live"), LONG).unwrap();
        assert_eq!((p.content_type.as_deref(), p.station.as_deref()), (Some("audio/mpeg"), Some("Jazz FM")));
        assert!(t.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn a_web_page_shows_as_html() {
        let port = serve(vec!["HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: 6\r\n\r\n<html>".into()]);
        let p = WebLinks.probe(&at(port, "/"), LONG).unwrap();
        assert!(link::content_of(p.content_type.as_deref().unwrap()).is_err());
    }

    #[test]
    fn a_redirect_is_followed_and_a_playlist_is_read_with_its_type() {
        let port = serve(vec!["HTTP/1.1 302 Found\r\nLocation: /real.m3u\r\nContent-Length: 0\r\n\r\n".into(), "HTTP/1.0 200 OK\r\nContent-Type: audio/x-mpegurl\r\n\r\n#EXTM3U\nhttp://s.example/live\n".into()]);
        let page = WebLinks.read_playlist(&at(port, "/go"), LONG).unwrap();
        assert_eq!((page.content_type.as_deref(), page.text.as_str()), (Some("audio/x-mpegurl"), "#EXTM3U\nhttp://s.example/live\n"));
    }

    #[test]
    fn a_missing_page_and_a_locked_one_say_what_to_do() {
        let port = serve(vec!["HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".into(), "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n".into(), "HTTP/1.1 500 Oops\r\nContent-Length: 0\r\n\r\n".into()]);
        let e = WebLinks.probe(&at(port, "/a"), LONG).unwrap_err().to_string();
        assert!(e.contains("nothing at that link") && e.contains("try again"), "{e}");
        let e = WebLinks.probe(&at(port, "/a"), LONG).unwrap_err().to_string();
        assert!(e.contains("wouldn't let us in"), "{e}");
        let e = WebLinks.probe(&at(port, "/a"), LONG).unwrap_err().to_string();
        assert!(e.contains("error (500)"), "{e}");
    }

    #[test]
    fn something_that_is_not_a_web_server_does_not_blame_the_link_text() {
        let port = serve(vec!["hello there\r\n\r\n".into()]);
        let e = WebLinks.probe(&at(port, "/"), LONG).unwrap_err().to_string();
        assert_eq!(e, "That station uses an old kind of radio server this check can't read yet. Look for another stream link for the station.");
    }

    #[test]
    fn a_closed_port_says_it_could_not_open_the_link() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        drop(l);
        let e = WebLinks.probe(&at(port, "/"), LONG).unwrap_err().to_string();
        assert!(e.starts_with("Couldn't open 127.0.0.1") && e.contains("try again"), "{e}");
    }

    #[test]
    fn endless_redirects_end_with_a_sentence_that_does_not_blame_the_link() {
        let port = serve(vec!["HTTP/1.1 302 Found\r\nLocation: /a\r\nContent-Length: 0\r\n\r\n".into(); 8]);
        assert_eq!(WebLinks.probe(&at(port, "/a"), LONG).unwrap_err().to_string(), "That link sends us somewhere we can't follow. Try the station's direct stream link.");
    }

    #[test]
    fn a_redirect_to_something_unusable_does_not_blame_the_link_either() {
        let port = serve(vec!["HTTP/1.1 302 Found\r\nLocation: ftp://s.example/x\r\nContent-Length: 0\r\n\r\n".into()]);
        let e = WebLinks.probe(&at(port, "/a"), LONG).unwrap_err().to_string();
        assert_eq!(e, "That link sends us somewhere we can't follow. Try the station's direct stream link.");
    }

    #[test]
    fn a_server_that_drips_bytes_ends_in_a_plain_message_at_the_deadline() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            let mut req = [0u8; 2048];
            let _ = c.read(&mut req);
            // a header that never ends: one byte at a time, each well inside any per-read timeout
            let _ = c.write_all(b"HTTP/1.1 200 OK\r\n");
            while c.write_all(b"X-Slow: a\r\n").is_ok() {
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        let t = Instant::now();
        let e = WebLinks.probe(&at(port, "/"), Duration::from_millis(700)).unwrap_err().to_string();
        assert!(e.starts_with("That link didn't answer in time.") && e.contains("try again"), "{e}");
        assert!(t.elapsed() < Duration::from_secs(4), "{:?}", t.elapsed());
    }

    #[test]
    fn a_playlist_body_that_drips_or_is_huge_is_cut_off() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            let mut req = [0u8; 2048];
            let _ = c.read(&mut req);
            let _ = c.write_all(b"HTTP/1.0 200 OK\r\nContent-Type: audio/x-mpegurl\r\n\r\n");
            while c.write_all(b"#x\n").is_ok() {
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        let e = WebLinks.read_playlist(&at(port, "/a.m3u"), Duration::from_millis(700)).unwrap_err().to_string();
        assert!(e.starts_with("That link didn't answer in time."), "{e}");

        let big = format!("HTTP/1.0 200 OK\r\nContent-Type: audio/x-mpegurl\r\n\r\n{}", "#".repeat(300 * 1024));
        let port = serve(vec![big]);
        let e = WebLinks.read_playlist(&at(port, "/a.m3u"), LONG).unwrap_err().to_string();
        assert!(e.contains("far bigger than a list of stations") && e.contains("direct stream link"), "{e}");
    }

    #[test]
    fn a_secure_link_to_a_server_that_does_not_speak_tls_says_so() {
        let port = serve(vec!["HTTP/1.1 200 OK\r\n\r\n".into()]);
        let l = link::parse(&format!("https://127.0.0.1:{port}/live")).unwrap();
        let e = WebLinks.probe(&l, LONG).unwrap_err().to_string();
        assert!(!e.is_empty() && e.contains("127.0.0.1"), "{e}");
    }
}
