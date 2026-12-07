//! The low-latency file server, tested over real sockets: the rules Sonos is
//! picky about (206 on ranges, Content-Length always, never chunked) and that
//! dropping a server really frees its port.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use sonostune::adapters::fileserver::{start_file_server, FileServer};
use sonostune::app::ports::Served;

fn fixture() -> (std::path::PathBuf, Vec<u8>) {
    let data: Vec<u8> = (0..10_000u32).map(|i| (i % 251) as u8).collect();
    let p = std::env::temp_dir().join(format!("sonostune-stream-{}-{:?}.flac", std::process::id(), std::thread::current().id()));
    std::fs::write(&p, &data).unwrap();
    (p, data)
}

/// One raw HTTP exchange → (status, headers lowercased, body).
fn req(srv: &FileServer, method: &str, range: Option<&str>) -> (u16, String, Vec<u8>) {
    let path = format!("/{}", srv.url.splitn(4, '/').nth(3).unwrap());
    raw(srv.port, method, &path, range)
}

fn raw(port: u16, method: &str, path: &str, range: Option<&str>) -> (u16, String, Vec<u8>) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let r = range.map(|r| format!("Range: {r}\r\n")).unwrap_or_default();
    write!(s, "{method} {path} HTTP/1.1\r\nHost: x\r\n{r}\r\n").unwrap();
    let mut all = Vec::new();
    s.read_to_end(&mut all).unwrap();
    let split = all.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8_lossy(&all[..split]).to_lowercase();
    let code = head.split_whitespace().nth(1).unwrap().parse().unwrap();
    (code, head, all[split + 4..].to_vec())
}

fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().find_map(|l| l.strip_prefix(&format!("{name}:")).map(str::trim))
}

#[test]
fn whole_file_is_200_with_length_and_never_chunked() {
    let (path, data) = fixture();
    let srv = start_file_server(&path, "127.0.0.1").unwrap();
    let (code, head, body) = req(&srv, "GET", None);
    assert_eq!(code, 200);
    assert_eq!(header(&head, "content-length"), Some("10000"));
    assert_eq!(header(&head, "content-type"), Some("audio/flac"));
    assert_eq!(header(&head, "accept-ranges"), Some("bytes"));
    assert!(header(&head, "transfer-encoding").is_none(), "must never be chunked");
    assert_eq!(body, data);
    assert!(srv.first_fetch_ms() > 0 && srv.hits() == 1);
    assert_eq!(raw(srv.port, "GET", "/other.flac", None).0, 404, "only the one path is served");
    let _ = std::fs::remove_file(path);
}

#[test]
fn ranges_are_206_with_exact_bytes() {
    let (path, data) = fixture();
    let srv = start_file_server(&path, "127.0.0.1").unwrap();
    for (range, a, b) in [("bytes=100-199", 100, 199), ("bytes=9990-", 9990, 9999), ("bytes=-50", 9950, 9999), ("bytes=9000-20000", 9000, 9999)] {
        let (code, head, body) = req(&srv, "GET", Some(range));
        assert_eq!(code, 206, "{range}");
        assert_eq!(header(&head, "content-range"), Some(format!("bytes {a}-{b}/10000").as_str()), "{range}");
        assert_eq!(header(&head, "content-length"), Some((b - a + 1).to_string().as_str()), "{range}");
        assert_eq!(body, data[a..=b], "{range}");
    }
    let _ = std::fs::remove_file(path);
}

#[test]
fn out_of_range_is_416_and_head_has_no_body() {
    let (path, _) = fixture();
    let srv = start_file_server(&path, "127.0.0.1").unwrap();
    let (code, head, body) = req(&srv, "GET", Some("bytes=10000-"));
    assert_eq!(code, 416);
    assert_eq!(header(&head, "content-range"), Some("bytes */10000"));
    assert!(body.is_empty());
    let (code, head, body) = req(&srv, "HEAD", None);
    assert_eq!(code, 200);
    assert_eq!(header(&head, "content-length"), Some("10000"));
    assert!(body.is_empty());
    let _ = std::fs::remove_file(path);
}

#[test]
fn dropping_the_server_frees_the_port() {
    let (path, _) = fixture();
    let srv = start_file_server(&path, "127.0.0.1").unwrap();
    let port = srv.port;
    assert_eq!(req(&srv, "HEAD", None).0, 200);
    drop(srv);
    std::thread::sleep(Duration::from_millis(200));
    assert!(TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(500)).is_err(), "port {port} still open after drop");
    let _ = std::fs::remove_file(path);
}
