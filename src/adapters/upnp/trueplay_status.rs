//! Whether a speaker has a Trueplay tuning, and whether it is on, read from its newer local connection (port 1443, over
//! TLS). This file is the one read of it, for a status. Our own tuning is sent over the same port by `tuning_line.rs`, and only
//! when a person asks for it.
//!
//! The limits, all in this file:
//! - One GET, one path, both fixed below. There is no general client here and no way to pass another path or method.
//!   `trueplay/discovery` and `trueplay/presenceDiscovery` are never asked: they may make a sound.
//! - Only the word `sonarState` is read (`domain::nerds::parse_tuning`). The answer is not kept, shown or logged, and it is
//!   read up to a small size. Anything odd (no answer in time, refused, not 200, too big, an unknown word) gives None, which
//!   means "not known" and never "no tuning".
//! - The speaker's certificate is not one a computer trusts (Sonos signs it itself). Accepting it is limited to this one
//!   call, to an address on the home network, on an agent made here and used nowhere else. Web links, album art and the
//!   version check have agents of their own that still check certificates. That is acceptable here because nothing secret
//!   is sent (the key below is public, and nothing else goes along) and the answer only sets a status word on a screen: a
//!   fake speaker could make the word wrong, not do anything else.

use std::sync::Arc;
use std::time::Duration;

use ureq::tls::{TlsConfig, TlsProvider};
use ureq::Agent;

use super::http::{endpoint, host_port, is_local_ip};
use crate::domain::nerds::{parse_tuning, Tuned, MOST_STATUS};

/// The key the speaker's newer connection wants in a header. It is a publicly known one, from the community project
/// jjlawren/sonos-websocket (`const.py`), not a secret of anyone's.
pub(super) const API_KEY: &str = "123e4567-e89b-12d3-a456-426655440000";
/// The port of the newer local connection.
pub(super) const PORT: u16 = 1443;
/// The one path we ask.
const PATH: &str = "/api/v1/players/local/trueplay/status";
/// All of it, connecting included. The read runs beside the first look of the report, so this is also the most it can add to the run.
const WITHIN: Duration = Duration::from_secs(2);

/// The tuning of the speaker at `address`. None when the speaker does not say, and when this run may not connect (the demo,
/// `SONOSTUNE_NO_NETWORK`: `demo::refuse` is asked before any connection).
pub fn read(address: &str) -> Option<Tuned> {
    read_via(address, crate::adapters::demo::refuse().is_err(), PORT, WITHIN)
}

/// `read`, with the port and the time as parameters only so a test can talk to a fake speaker on this computer.
pub(super) fn read_via(address: &str, refused: bool, port: u16, within: Duration) -> Option<Tuned> {
    if refused {
        return None;
    }
    let host = home_host(address)?;
    // in a test, only this computer
    crate::adapters::demo::refuse_off_computer(host).ok()?;
    let url = format!("https://{}{PATH}", host_port(host, port));
    let mut answer = agent(within).get(&url).header("X-Sonos-Api-Key", API_KEY).call().ok()?;
    if answer.status().as_u16() != 200 {
        return None;
    }
    // over the limit is an error, and so not known
    let body = answer.body_mut().with_config().limit(MOST_STATUS as u64).read_to_string().ok()?;
    parse_tuning(&body)
}

/// The host of `address`, only when it is the IP address of something on the home network: never a name, never the internet.
pub(super) fn home_host(address: &str) -> Option<&str> {
    let (host, _) = endpoint(address);
    let ip: std::net::IpAddr = host.parse().ok()?;
    is_local_ip(ip).then_some(host)
}

/// The agent of this one call: https only, no redirect, no proxy, and it takes the speaker's own certificate (see above).
/// It is never stored or passed on: each call makes its own.
pub(super) fn agent(within: Duration) -> Agent {
    // ring, like the web link check (see adapters/web.rs)
    #[allow(deprecated)]
    let provider = rustls::crypto::ring::default_provider();
    let tls = TlsConfig::builder().provider(TlsProvider::Rustls).unversioned_rustls_crypto_provider(Arc::new(provider)).disable_verification(true).build();
    let config = Agent::config_builder().timeout_global(Some(within)).https_only(true).max_redirects(0).proxy(None).http_status_as_error(false).user_agent("sonostune").tls_config(tls).build();
    Agent::new_with_config(config)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Mutex;

    // A certificate and key made only for these tests (valid 100 years, for nothing else). A test server needs one, and it is
    // not one the client trusts: the same case as a speaker.
    const CERT: &str = "-----BEGIN CERTIFICATE-----
MIIBUjCB+qADAgECAhRFSR5SqozXc1qF2CP468MUgf0DlzAKBggqhkjOPQQDAjAP
MQ0wCwYDVQQDDAR0ZXN0MCAXDTI3MDEwMTE0NTQyOVoYDzIxMjYxMjA4MTQ1NDI5
WjAPMQ0wCwYDVQQDDAR0ZXN0MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAE16uN
whpAy/MDqw1krGGaL42dcyoNY4HUq74d2bSnZelCeqwbbcFRUlDzE4DUP+Oxiis3
tqfPlxoYu6y8+GdxKaMyMDAwHQYDVR0OBBYEFOuyH3uRNw7wZZ9xFe78esOmuVOW
MA8GA1UdEwEB/wQFMAMBAf8wCgYIKoZIzj0EAwIDRwAwRAIgHgQ2lWAiHv1nt8yM
8wNy+f1TYuMbp7omD8I4ceo7OLgCIBpfKddrwQPoUFJaEXRQaTkMCv1NOjbmOl1P
fgkepUso
-----END CERTIFICATE-----
";
    const KEY: &str = "-----BEGIN PRIVATE KEY-----
MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgFPnyGtGC4SpFspWq
CTQMqbms3offEGfvBWncjdzva1qhRANCAATXq43CGkDL8wOrDWSsYZovjZ1zKg1j
gdSrvh3ZtKdl6UJ6rBttwVFSUPMTgNQ/47GKKze2p8+XGhi7rLz4Z3Ep
-----END PRIVATE KEY-----
";

    /// What the fake speaker does with a request.
    #[derive(Clone)]
    enum Reply {
        Answer { status: u16, body: String },
        /// Sends the client on to another address.
        Redirect { to: String },
        /// Takes the request and never answers.
        Silent,
    }

    struct Fake {
        port: u16,
        /// Every request the fake got, as the text it arrived as.
        requests: Arc<Mutex<Vec<String>>>,
        connections: Arc<Mutex<u32>>,
    }

    /// A speaker on this computer, over TLS with a certificate nobody trusts, that answers every connection with `reply`.
    fn speaker(reply: Reply) -> Fake {
        use rustls::pki_types::pem::PemObject;
        use rustls::pki_types::{CertificateDer, PrivateKeyDer};
        let certs = vec![CertificateDer::from_pem_slice(CERT.as_bytes()).unwrap()];
        let key = PrivateKeyDer::from_pem_slice(KEY.as_bytes()).unwrap();
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = Arc::new(rustls::ServerConfig::builder_with_provider(provider).with_safe_default_protocol_versions().unwrap().with_no_client_auth().with_single_cert(certs, key).unwrap());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let connections = Arc::new(Mutex::new(0));
        let (seen, counted) = (requests.clone(), connections.clone());
        std::thread::spawn(move || {
            for tcp in listener.incoming() {
                let Ok(mut tcp) = tcp else { return };
                *counted.lock().unwrap() += 1;
                let (config, reply, seen) = (config.clone(), reply.clone(), seen.clone());
                std::thread::spawn(move || {
                    let Ok(mut conn) = rustls::ServerConnection::new(config) else { return };
                    let mut tls = rustls::Stream::new(&mut conn, &mut tcp);
                    let mut got = Vec::new();
                    let mut buf = [0u8; 1024];
                    while !got.windows(4).any(|w| w == b"\r\n\r\n") {
                        match tls.read(&mut buf) {
                            Ok(0) | Err(_) => return,
                            Ok(n) => got.extend_from_slice(&buf[..n]),
                        }
                    }
                    seen.lock().unwrap().push(String::from_utf8_lossy(&got).into_owned());
                    match reply {
                        Reply::Silent => std::thread::sleep(Duration::from_secs(5)),
                        Reply::Redirect { to } => {
                            let _ = tls.write_all(format!("HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes());
                            tls.conn.send_close_notify();
                            let _ = tls.flush();
                        }
                        Reply::Answer { status, body } => {
                            let head = format!("HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                            let _ = tls.write_all(head.as_bytes());
                            let _ = tls.write_all(body.as_bytes());
                            let _ = tls.flush();
                            tls.conn.send_close_notify();
                            let _ = tls.flush();
                        }
                    }
                });
            }
        });
        Fake { port, requests, connections }
    }

    fn answer(body: &str) -> Reply {
        Reply::Answer { status: 200, body: body.into() }
    }

    fn state(word: &str) -> String {
        format!(r#"{{"_objectType":"trueplayStatus","orientation":"HORIZONTAL","sonarState":"{word}"}}"#)
    }

    fn ask(f: &Fake) -> Option<Tuned> {
        read_via("127.0.0.1", false, f.port, Duration::from_secs(3))
    }

    #[test]
    fn the_three_states_seen_on_real_speakers() {
        for (word, want) in [("ENABLED_AVAILABLE", Tuned::On), ("DISABLED_AVAILABLE", Tuned::Off), ("DISABLED_UNAVAILABLE", Tuned::Unavailable)] {
            assert_eq!(ask(&speaker(answer(&state(word)))), Some(want), "{word}");
        }
    }

    #[test]
    fn the_request_is_exactly_one_get_of_the_status_path_with_the_public_key() {
        let f = speaker(answer(&state("ENABLED_AVAILABLE")));
        assert_eq!(ask(&f), Some(Tuned::On));
        let seen = f.requests.lock().unwrap().clone();
        assert_eq!(seen.len(), 1, "one request");
        let mut lines = seen[0].lines();
        assert_eq!(lines.next(), Some("GET /api/v1/players/local/trueplay/status HTTP/1.1"));
        let lower = seen[0].to_lowercase();
        assert!(lower.contains("x-sonos-api-key: 123e4567-e89b-12d3-a456-426655440000"), "{lower}");
        assert!(!lower.contains("discovery") && !lower.contains("presence"), "{lower}");
        // nothing goes along but the headers: no body
        assert!(seen[0].ends_with("\r\n\r\n"), "{:?}", seen[0]);
        assert_eq!(PATH, "/api/v1/players/local/trueplay/status");
    }

    #[test]
    fn a_word_we_do_not_know_is_not_known() {
        for body in [state("SOMETHING_NEW"), state(""), state("enabled_available"), r#"{"sonarState":3}"#.into(), r#"{"sonarState":null}"#.into(), r#"{"orientation":"HORIZONTAL"}"#.into()] {
            assert_eq!(ask(&speaker(answer(&body))), None, "{body}");
        }
    }

    #[test]
    fn an_answer_that_is_not_an_answer_is_not_known() {
        for body in ["", "<html>nope</html>", "not json", "[]", "\"ENABLED_AVAILABLE\"", "{\"sonarState\":\"ENABLED_AVAILABLE\""] {
            assert_eq!(ask(&speaker(answer(body))), None, "{body:?}");
        }
    }

    #[test]
    fn a_status_that_is_not_200_is_not_known() {
        for status in [404, 401, 403, 500, 204] {
            assert_eq!(ask(&speaker(Reply::Answer { status, body: state("ENABLED_AVAILABLE") })), None, "{status}");
        }
    }

    #[test]
    fn an_answer_over_the_limit_is_not_read() {
        // valid, and says "on" at the start, but far too long
        let body = format!(r#"{{"sonarState":"ENABLED_AVAILABLE","padding":"{}"}}"#, "x".repeat(MOST_STATUS * 4));
        assert_eq!(ask(&speaker(answer(&body))), None);
    }

    #[test]
    fn a_speaker_that_never_answers_gives_up_in_time() {
        let f = speaker(Reply::Silent);
        let started = std::time::Instant::now();
        assert_eq!(read_via("127.0.0.1", false, f.port, Duration::from_millis(400)), None);
        assert!(started.elapsed() < Duration::from_secs(3), "{:?}", started.elapsed());
    }

    #[test]
    fn a_port_that_refuses_is_not_known() {
        let free = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        assert_eq!(read_via("127.0.0.1", false, free, Duration::from_secs(1)), None);
    }

    #[test]
    fn nothing_is_sent_when_the_run_may_not_connect() {
        let f = speaker(answer(&state("ENABLED_AVAILABLE")));
        assert_eq!(read_via("127.0.0.1", true, f.port, Duration::from_secs(1)), None);
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!((*f.connections.lock().unwrap(), f.requests.lock().unwrap().len()), (0, 0));
    }

    #[test]
    fn only_an_address_and_never_a_name_or_the_internet() {
        // none of these may connect: the first two never leave this function, the third would be the internet
        for address in ["localhost", "speaker.example.com", "8.8.8.8", "[2001:db8::1]", "192.168.1.5; x"] {
            assert_eq!(read_via(address, false, 1, Duration::from_millis(200)), None, "{address}");
        }
    }

    #[test]
    fn the_address_check_itself_lets_only_the_home_network_through() {
        // `read_via` also has the guard for tests, which would hide a missing check: so this asks the check alone
        for address in ["192.168.1.5", "192.168.1.5:1400", "10.0.0.7:1400", "172.16.3.4", "169.254.1.1", "[fe80::1]:1400"] {
            assert!(home_host(address).is_some(), "{address}");
        }
        for address in ["8.8.8.8", "8.8.8.8:1400", "172.32.0.1", "[2001:db8::1]:1400", "[::ffff:8.8.8.8]:1400", "localhost", "speaker.example.com:1400", "192.168.1.5.example.com", ""] {
            assert_eq!(home_host(address), None, "{address}");
        }
    }

    #[test]
    fn a_redirect_is_not_followed() {
        let other = speaker(answer(&state("ENABLED_AVAILABLE")));
        let f = speaker(Reply::Redirect { to: format!("https://127.0.0.1:{}{PATH}", other.port) });
        assert_eq!(ask(&f), None);
        assert_eq!((f.requests.lock().unwrap().len(), *other.connections.lock().unwrap()), (1, 0));
    }

    #[test]
    fn the_agent_is_https_only_without_redirects_or_a_proxy_and_has_a_time_limit() {
        let agent = agent(WITHIN);
        let config = agent.config();
        assert!(config.https_only() && config.proxy().is_none());
        assert_eq!((config.max_redirects(), config.timeouts().global), (0, Some(WITHIN)));
    }

    #[test]
    fn the_other_agents_still_check_certificates() {
        // the speaker's agent is the only one that takes any certificate: the web link check, the album art and the version
        // check build their own and do not set `disable_verification`
        for file in ["src/adapters/web.rs", "src/adapters/art.rs", "src/adapters/releases.rs"] {
            let text = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(file)).unwrap();
            assert!(!text.contains("disable_verification"), "{file}");
        }
        let mine = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/adapters/upnp/trueplay_status.rs")).unwrap();
        let code = mine.split("#[cfg(test)]").next().unwrap();
        assert_eq!(code.matches(".disable_verification(true)").count(), 1);
    }
}
