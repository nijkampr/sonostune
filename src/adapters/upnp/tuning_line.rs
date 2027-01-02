//! Sending our own room tuning over the speakers' newer local connection (port 1443, over TLS), when a person asks for it
//! (`sonostune tuning send`, `tuning remove`). Three calls and nothing else: `GetDeviceConfig` (a read), `ApplySpectralTuning`
//! and `ClearAllTunings`, all to one fixed path. The bytes are made and read in `domain::tuning_wire`.
//!
//! The limits, all here:
//! - `demo::refuse` is asked before anything connects, and a test only ever reaches this computer.
//! - Only an address on the home network is called, never a name. The speaker's own certificate is taken, as for the status
//!   read (see `trueplay_status.rs`): nothing secret goes along (the key is a public one), and what comes back is checked by
//!   the answer's own status.
//! - An answer is read up to `MOST_ANSWER` bytes and never shown, logged or kept. Anything else is turned into a sentence of
//!   ours: a speaker's address or unit id never appears in an error.
//! - Every call has a time limit. The status read is `trueplay_status::read_via`.

use std::time::Duration;

use super::discovery::{address_of_unit, bonded_in, pairing_in, topology};
use super::speaker::UpnpSpeaker;
use super::trueplay_status::{agent, home_host, read_via, API_KEY, PORT};
use crate::app::ports::{Layout, Rears, Speaker, TuningLine, Unfit, Unit};
use crate::domain::nerds::Tuned;
use crate::domain::setting::Distance;
use crate::domain::tuning::Role;
use crate::domain::tuning_wire::{base64_decode, base64_encode, config_payload, read_answer, read_config, read_status, DeviceConfig, Method};
use crate::domain::{Setting, Value};
use crate::i18n::msg;
use crate::R;

/// The one path every call goes to.
const PATH: &str = "/api/v1/players/local/trueplay/config/audiocore";
/// The most we read of an answer, in bytes of text.
const MOST_ANSWER: u64 = 128 * 1024;
/// The most bytes an answer holds once decoded.
const MOST_DECODED: usize = 64 * 1024;
/// One call, connecting included.
const WITHIN: Duration = Duration::from_secs(6);

pub struct UpnpTuningLine {
    main: UpnpSpeaker,
    port: u16,
    within: Duration,
    /// Asked before each call: `demo::refuse`. A test that talks to a fake speaker on this computer says yes to everything.
    refuse: fn() -> R<()>,
}

impl UpnpTuningLine {
    pub fn new(main: UpnpSpeaker) -> UpnpTuningLine {
        UpnpTuningLine { main, port: PORT, within: WITHIN, refuse: crate::adapters::demo::refuse }
    }

    #[cfg(test)]
    fn on_this_computer(main: UpnpSpeaker, port: u16, within: Duration) -> UpnpTuningLine {
        UpnpTuningLine { main, port, within, refuse: || Ok(()) }
    }

    /// One call: the payload in, the answer's payload out. An error is a sentence without the speaker's words.
    fn call(&self, unit: &Unit, method: Method, payload: &[u8]) -> R<Vec<u8>> {
        (self.refuse)()?;
        let host = home_host(&unit.address).ok_or_else(|| msg!("own-line-not-home"))?;
        crate::adapters::demo::refuse_off_computer(host)?;
        let url = format!("https://{}{PATH}", super::http::host_port(host, self.port));
        let body = serde_json::json!({ "trueplayConfig": { "id": "audiocore", "encoded": base64_encode(&crate::domain::tuning_wire::request(method, payload)) } }).to_string();
        let mut answer = agent(self.within)
            .post(&url)
            .header("X-Sonos-Api-Key", API_KEY)
            .header("Content-Type", "application/json")
            .send(body)
            .map_err(|_| msg!("own-line-no-answer"))?;
        let status = answer.status().as_u16();
        if status != 200 {
            return Err(msg!("own-line-http", status = i64::from(status)).into());
        }
        // over the limit is an error
        let text = answer.body_mut().with_config().limit(MOST_ANSWER).read_to_string().map_err(|_| msg!("own-line-too-big"))?;
        let json: serde_json::Value = serde_json::from_str(&text).map_err(|_| msg!("own-wire-garbled"))?;
        let encoded = json.get("encoded").or_else(|| json.get("trueplayConfig").and_then(|c| c.get("encoded"))).and_then(|e| e.as_str()).ok_or_else(|| msg!("own-wire-garbled"))?;
        let parsed = read_answer(&base64_decode(encoded, MOST_DECODED)?)?;
        // a filled error field is a failure, whatever the HTTP status said
        if parsed.failed {
            return Err(msg!("own-line-said-error").into());
        }
        Ok(parsed.payload)
    }
}

impl TuningLine for UpnpTuningLine {
    fn room(&self) -> &crate::domain::Player {
        Speaker::player(&self.main)
    }

    fn layout(&self) -> R<Layout> {
        (self.refuse)()?;
        let me = Speaker::player(&self.main);
        let layout = topology(&me.address)?;
        let Some(address) = address_of_unit(&layout, &me.uuid) else {
            return Ok(Layout { units: Vec::new(), unfit: Some(Unfit::Unknown) });
        };
        let pairing = pairing_in(&layout, &me.uuid);
        let unfit = if pairing.stereo_pair || pairing.pair_half {
            Some(Unfit::StereoPair)
        } else if pairing.satellite {
            Some(Unfit::Part)
        } else {
            None
        };
        let mut units = vec![Unit { role: Role::Main, address, uuid: me.uuid.clone() }];
        units.extend(bonded_in(&layout, &me.uuid).into_iter().map(|b| Unit { role: b.role, address: b.address, uuid: b.uuid }));
        Ok(Layout { units, unfit })
    }

    fn device_config(&self, unit: &Unit) -> R<DeviceConfig> {
        read_config(&self.call(unit, Method::GetDeviceConfig, &config_payload(&unit.uuid))?)
    }

    fn apply(&self, unit: &Unit, message: &[u8]) -> R<()> {
        match read_status(&self.call(unit, Method::Apply, message)?)? {
            1 => Ok(()),
            other => Err(msg!("own-line-status", status = (other as i64)).into()),
        }
    }

    fn clear(&self, unit: &Unit) -> R<()> {
        self.call(unit, Method::Clear, &[]).map(|_| ())
    }

    fn status(&self, unit: &Unit) -> Option<Tuned> {
        read_via(&unit.address, (self.refuse)().is_err(), self.port, self.within)
    }

    fn switch(&self, on: bool) -> R<()> {
        self.main.write(Setting::Trueplay, Value::On(on))
    }

    fn rears(&self) -> R<Rears> {
        let state = self.main.read()?;
        Ok(Rears { left: state.left_rear, right: state.right_rear })
    }

    fn set_rear(&self, which: Setting, to: Distance) -> R<()> {
        if !matches!(which, Setting::LeftRearDistance | Setting::RightRearDistance) {
            return Err(msg!("own-bug").into());
        }
        self.main.write(which, Value::Distance(to))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::own_tuning::{biquads, Filter, Kind};
    use crate::domain::tuning_wire::{apply_message, read_apply_message};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    // The same made-for-tests certificate as the status read's tests (valid 100 years, for nothing else).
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
        /// HTTP status and the JSON body.
        Answer(u16, String),
        /// Takes the request and never answers.
        Silent,
    }

    /// A request as the fake got it: the head as text and the body.
    #[derive(Clone)]
    struct Got {
        head: String,
        body: String,
    }

    struct Fake {
        port: u16,
        got: Arc<Mutex<Vec<Got>>>,
    }

    fn speaker(reply: impl Fn(&Got) -> Reply + Send + Sync + 'static) -> Fake {
        use rustls::pki_types::pem::PemObject;
        use rustls::pki_types::{CertificateDer, PrivateKeyDer};
        let certs = vec![CertificateDer::from_pem_slice(CERT.as_bytes()).unwrap()];
        let key = PrivateKeyDer::from_pem_slice(KEY.as_bytes()).unwrap();
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = Arc::new(rustls::ServerConfig::builder_with_provider(provider).with_safe_default_protocol_versions().unwrap().with_no_client_auth().with_single_cert(certs, key).unwrap());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let got = Arc::new(Mutex::new(Vec::new()));
        let (seen, reply) = (got.clone(), Arc::new(reply));
        std::thread::spawn(move || {
            for tcp in listener.incoming() {
                let Ok(mut tcp) = tcp else { return };
                let (config, seen, reply) = (config.clone(), seen.clone(), reply.clone());
                std::thread::spawn(move || {
                    let Ok(mut conn) = rustls::ServerConnection::new(config) else { return };
                    let mut tls = rustls::Stream::new(&mut conn, &mut tcp);
                    let mut raw = Vec::new();
                    let mut buf = [0u8; 4096];
                    let split = loop {
                        if let Some(at) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                            break at + 4;
                        }
                        match tls.read(&mut buf) {
                            Ok(0) | Err(_) => return,
                            Ok(n) => raw.extend_from_slice(&buf[..n]),
                        }
                    };
                    let head = String::from_utf8_lossy(&raw[..split]).into_owned();
                    let length: usize = head.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").and_then(|v| v.trim().parse().ok())).unwrap_or(0);
                    while raw.len() < split + length {
                        match tls.read(&mut buf) {
                            Ok(0) | Err(_) => return,
                            Ok(n) => raw.extend_from_slice(&buf[..n]),
                        }
                    }
                    let request = Got { head, body: String::from_utf8_lossy(&raw[split..split + length]).into_owned() };
                    seen.lock().unwrap().push(request.clone());
                    match reply(&request) {
                        Reply::Silent => std::thread::sleep(Duration::from_secs(5)),
                        Reply::Answer(status, body) => {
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
        Fake { port, got }
    }

    fn line(f: &Fake) -> UpnpTuningLine {
        UpnpTuningLine::on_this_computer(UpnpSpeaker::new(crate::domain::Player::new("127.0.0.1", "RINCON_MAIN01400", "Den")), f.port, Duration::from_secs(3))
    }

    fn unit() -> Unit {
        Unit { role: Role::Main, address: "127.0.0.1".into(), uuid: "RINCON_TEST0000000001400".into() }
    }

    /// The JSON a speaker answers with for an envelope made of these fields.
    fn envelope(payload: &[u8], error: &str) -> String {
        let mut bytes = Vec::new();
        let text = |f: u8, b: &[u8]| [vec![f << 3 | 2, b.len() as u8], b.to_vec()].concat();
        bytes.extend(text(1, b"v1alpha2"));
        if !payload.is_empty() {
            bytes.extend(text(2, payload));
        }
        if !error.is_empty() {
            bytes.extend(text(3, error.as_bytes()));
        }
        format!(r#"{{"trueplayConfig":{{"id":"audiocore","encoded":"{}"}}}}"#, base64_encode(&bytes))
    }

    fn decoded(body: &str) -> Vec<u8> {
        let json: serde_json::Value = serde_json::from_str(body).unwrap();
        base64_decode(json["trueplayConfig"]["encoded"].as_str().unwrap(), 100_000).unwrap()
    }

    fn message() -> Vec<u8> {
        apply_message("trueplay_TEST_6.2.7.0_2027-01-01_00-00-00", &[(1, biquads(&[Filter { kind: Kind::Peak, hz: 400.0, db: -8.0, q: 1.4 }])), (2, biquads(&[]))]).unwrap()
    }

    #[test]
    fn a_tuning_goes_out_as_one_post_of_the_envelope_to_the_fixed_path_with_the_public_key() {
        let f = speaker(|_| Reply::Answer(200, envelope(&[0x08, 0x01], "")));
        let l = line(&f);
        l.apply(&unit(), &message()).unwrap();
        let seen = f.got.lock().unwrap().clone();
        assert_eq!(seen.len(), 1);
        let mut lines = seen[0].head.lines();
        assert_eq!(lines.next(), Some("POST /api/v1/players/local/trueplay/config/audiocore HTTP/1.1"));
        let head = seen[0].head.to_ascii_lowercase();
        assert!(head.contains("x-sonos-api-key: 123e4567-e89b-12d3-a456-426655440000") && head.contains("content-type: application/json"), "{head}");
        // what went out is the envelope with the method and our message
        let bytes = decoded(&seen[0].body);
        let needle = b"ApplySpectralTuning";
        assert!(bytes.windows(needle.len()).any(|w| w == needle));
        let at = bytes.windows(message().len()).position(|w| w == message()).expect("the message is in the envelope");
        assert_eq!(read_apply_message(&bytes[at..at + message().len()]).unwrap().1.len(), 2);
    }

    #[test]
    fn the_clear_call_has_no_payload_and_the_config_call_names_the_unit() {
        let f = speaker(|g| {
            let sent = decoded(&g.body);
            if sent.windows(15).any(|w| w == b"ClearAllTunings") {
                Reply::Answer(200, envelope(&[], ""))
            } else {
                // a speaker with a left and right channel at 44100 Hz
                let channel = |n: u8| vec![0x0a, 8, 0x08, n, 0x10, 0x02, 0x18, 0xc4, 0xd8, 0x02];
                let mut payload = [channel(1), channel(2)].concat();
                payload.extend([0x20, 0x10]);
                Reply::Answer(200, envelope(&payload, ""))
            }
        });
        let l = line(&f);
        l.clear(&unit()).unwrap();
        let config = l.device_config(&unit()).unwrap();
        assert_eq!(config.channels.iter().map(|c| c.channel).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(config.biquads, 16);
        let seen = f.got.lock().unwrap().clone();
        assert_eq!(decoded(&seen[0].body), crate::domain::tuning_wire::request(Method::Clear, &[]), "no payload");
        assert_eq!(decoded(&seen[1].body), crate::domain::tuning_wire::request(Method::GetDeviceConfig, &config_payload("RINCON_TEST0000000001400")), "the unit is named in the question");
    }

    #[test]
    fn a_status_other_than_one_and_a_filled_error_are_failures_even_with_http_200() {
        let f = speaker(|_| Reply::Answer(200, envelope(&[0x08, 0x02], "")));
        assert!(line(&f).apply(&unit(), &message()).unwrap_err().to_string().contains('2'));
        let f = speaker(|_| Reply::Answer(200, envelope(&[0x08, 0x01], "bad thing at RINCON_TEST0000000001400 on 127.0.0.1")));
        let e = line(&f).apply(&unit(), &message()).unwrap_err().to_string();
        assert!(!e.contains("RINCON") && !e.contains("127.0.0.1") && !e.contains("bad thing"), "the speaker's words are never shown: {e}");
        let f = speaker(|_| Reply::Answer(200, envelope(&[], "no")));
        assert!(line(&f).clear(&unit()).is_err());
        // no status at all
        let f = speaker(|_| Reply::Answer(200, envelope(&[], "")));
        assert!(line(&f).apply(&unit(), &message()).is_err());
    }

    #[test]
    fn a_refusal_a_garbled_a_silent_and_a_huge_answer_are_errors_without_the_speakers_words() {
        for reply in [
            Reply::Answer(500, "secret 127.0.0.1".into()),
            Reply::Answer(200, "not json at all RINCON_X".into()),
            Reply::Answer(200, r#"{"encoded":"!!!"}"#.into()),
            Reply::Answer(200, r#"{"other":1}"#.into()),
            Reply::Answer(200, format!(r#"{{"encoded":"{}"}}"#, "A".repeat(200_000))),
            Reply::Answer(200, envelope(&[0x08, 0x01], "")[..30].to_string()),
        ] {
            let f = speaker(move |_| reply.clone());
            let e = line(&f).clear(&unit()).unwrap_err().to_string();
            assert!(!e.contains("secret") && !e.contains("RINCON") && !e.contains("127.0.0.1"), "{e}");
        }
        let f = speaker(|_| Reply::Silent);
        let l = UpnpTuningLine::on_this_computer(UpnpSpeaker::new(crate::domain::Player::new("127.0.0.1", "RINCON_MAIN01400", "Den")), f.port, Duration::from_millis(300));
        let started = std::time::Instant::now();
        assert!(l.clear(&unit()).is_err());
        assert!(started.elapsed() < Duration::from_secs(3), "a silent speaker is given up on");
    }

    #[test]
    fn a_name_an_address_off_the_home_network_and_a_refusal_never_connect() {
        let f = speaker(|_| Reply::Answer(200, envelope(&[], "")));
        let l = line(&f);
        for address in ["speaker.example", "8.8.8.8", "not an address"] {
            let far = Unit { address: address.into(), ..unit() };
            assert!(l.clear(&far).is_err(), "{address}");
        }
        assert!(f.got.lock().unwrap().is_empty(), "nothing reached the fake");
    }

    #[test]
    fn a_run_that_may_not_connect_connects_to_nothing_with_any_call() {
        let f = speaker(|_| Reply::Answer(200, envelope(&[0x08, 0x01], "")));
        let mut l = line(&f);
        l.refuse = || Err(msg!("demo-no-network").into());
        assert!(l.clear(&unit()).is_err() && l.apply(&unit(), &message()).is_err() && l.device_config(&unit()).is_err() && l.layout().is_err());
        assert!(l.status(&unit()).is_none());
        assert!(f.got.lock().unwrap().is_empty(), "nothing reached the fake");
    }
}
