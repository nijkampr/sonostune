//! End-to-end tests against a fake Sonos player on localhost.
//!
//! The fake speaks just enough UPnP/SOAP to stand in for a soundbar: it keeps
//! state in a map, answers Get*/Set* actions, faults on unknown ones (like the
//! real thing, with a UPnP errorCode), and sends some replies chunked, which is
//! where an early version leaked hex chunk sizes into room names.
//! Nothing here touches a real speaker or your real config.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::thread;
use std::time::Duration;

// the phone's bridge calls (what is playing, pause, play, next, previous, the volume keys), run here against the fake speaker
#[path = "../android/src/bridge.rs"]
mod bridge;

use sonostune::adapters::store::FileStore;
use sonostune::adapters::upnp::{UpnpEvents, UpnpNetwork, UpnpSpeaker};
use sonostune::app::control;
use sonostune::app::favourites::{self, Started};
use sonostune::app::leader::Lead;
use sonostune::app::live::{no_live, Clock, Watcher, SAFETY};
use sonostune::app::playback::{self, Action};
use sonostune::adapters::fileserver::LocalServer;
use sonostune::adapters::tags::FileTags;
use sonostune::app::alarms;
use sonostune::app::queue::{self, Mode};
use sonostune::app::queue_edit;
use sonostune::domain::playqueue::parse_block;
use sonostune::app::sleep;
use sonostune::domain::tracklist::TrackInfo;
use sonostune::app::ports::{AlarmClock, EventService, Events, Network, Speaker, Subscription, Tags};
use sonostune::domain::setting::{MusicMode, Setting, Value};
use sonostune::domain::{Controls, Family, Play, Player, Source, Speech, Trueplay};

type Store = Arc<Mutex<HashMap<String, String>>>;

/// What the fake knows about event subscriptions.
#[derive(Default)]
struct Subs {
    /// Every SUBSCRIBE and UNSUBSCRIBE: (method, path, headers by lower-case name).
    seen: Vec<(String, String, HashMap<String, String>)>,
    /// Live subscriptions: SID -> (path, callback URL).
    live: HashMap<String, (String, String)>,
    made: usize,
    /// Paths (parts of) it answers 503 to.
    refuse: Vec<String>,
    /// It says yes to a SUBSCRIBE but forgets the SID.
    no_sid: bool,
    /// How long it thinks about a SUBSCRIBE.
    think: Duration,
    /// Notices (service name part, body) it sends right after it says yes to a SUBSCRIBE for that service, as a real
    /// speaker does, one after the other with counting SEQ numbers.
    first: Vec<(String, String)>,
    /// How many of the `first` notices it has sent so far.
    first_sent: usize,
    /// Every SOAP action it was asked, in order.
    actions: Vec<String>,
    /// Volume changes being answered right now, and the most that ever were at once.
    volume_running: usize,
    volume_most_running: usize,
}

/// A volume change the fake is answering. It takes as long as the test said ("slow:volume", in ms), and counts
/// as running until it is dropped, so a test can see whether two were ever on their way at once.
struct VolumeCall<'a>(&'a EventLog);

impl<'a> VolumeCall<'a> {
    fn enter(events: &'a EventLog, store: &Store) -> VolumeCall<'a> {
        {
            let mut e = events.lock().unwrap();
            e.volume_running += 1;
            e.volume_most_running = e.volume_most_running.max(e.volume_running);
        }
        let ms: u64 = store.lock().unwrap().get("slow:volume").and_then(|v| v.parse().ok()).unwrap_or(0);
        thread::sleep(Duration::from_millis(ms));
        VolumeCall(events)
    }
}

impl Drop for VolumeCall<'_> {
    fn drop(&mut self) {
        self.0.lock().unwrap().volume_running -= 1;
    }
}

type EventLog = Arc<Mutex<Subs>>;

/// Every fake's state by the address it listens on, so the fake that leads a group can reach its members like a
/// real coordinator does.
static HOUSE: LazyLock<Mutex<HashMap<String, Store>>> = LazyLock::new(Default::default);

/// Taken while a fake takes a port. A test that needs a port nobody listens on holds it from the moment it frees one until it has
/// used it, so no other test of this run takes that port in between (the system hands a freed port out again).
static BINDING: Mutex<()> = Mutex::new(());

fn bind_local() -> TcpListener {
    let _binding = BINDING.lock().unwrap_or_else(|e| e.into_inner());
    TcpListener::bind("127.0.0.1:0").unwrap()
}

struct Fake {
    addr: String,
    store: Store,
    events: EventLog,
}

impl Fake {
    fn start() -> Fake {
        Fake::start_at("127.0.0.1:0", None)
    }
    /// Listen on `bind`. `advertise` is the address the fake tells callers to use for itself, when that
    /// differs from the one it listens on (the Android emulator reaches the computer at 10.0.2.2).
    fn start_at(bind: &str, advertise: Option<&str>) -> Fake {
        let listener = if bind == "127.0.0.1:0" { bind_local() } else { TcpListener::bind(bind).unwrap() };
        let addr = advertise.map_or_else(|| listener.local_addr().unwrap().to_string(), str::to_string);
        let mut map = defaults();
        map.insert("Layout".into(), layout(&addr, true));
        map.insert("self".into(), addr.clone());
        let store: Store = Arc::new(Mutex::new(map));
        HOUSE.lock().unwrap().insert(addr.clone(), store.clone());
        let s2 = store.clone();
        let events = EventLog::default();
        let e2 = events.clone();
        thread::spawn(move || {
            for (n, conn) in listener.incoming().flatten().enumerate() {
                let (st, ev) = (s2.clone(), e2.clone());
                thread::spawn(move || serve(conn, &st, &ev, n % 2 == 1));
            }
        });
        Fake { addr, store, events }
    }
    /// The speaker sends a notice to every subscriber; the status line of each answer.
    fn notify(&self) -> Vec<String> {
        let sids: Vec<String> = self.events.lock().unwrap().live.keys().cloned().collect();
        sids.iter().map(|sid| self.notify_as(sid)).collect()
    }
    /// A notice carrying `sid` to where that subscription's callback points (or the last one).
    fn notify_as(&self, sid: &str) -> String {
        let callback = {
            let ev = self.events.lock().unwrap();
            ev.live.get(sid).map(|(_, c)| c.clone()).or_else(|| ev.live.values().next().map(|(_, c)| c.clone())).expect("a subscriber")
        };
        send_notice(&callback, sid, PLAIN_BODY)
    }
    fn subs(&self, method: &str) -> Vec<(String, HashMap<String, String>)> {
        let ev = self.events.lock().unwrap();
        ev.seen.iter().filter(|(m, _, _)| m == method).map(|(_, p, h)| (p.clone(), h.clone())).collect()
    }
    fn live_subs(&self) -> usize {
        self.events.lock().unwrap().live.len()
    }
    /// The speaker forgets everyone (a reboot): renewals now fail with 412.
    fn forget_subs(&self) {
        self.events.lock().unwrap().live.clear();
    }
    /// Every volume change takes this long to answer.
    fn slow_volume(&self, d: Duration) {
        self.set("slow:volume", &d.as_millis().to_string());
    }
    /// The most volume changes it was ever answering at the same time.
    fn most_volume_changes_at_once(&self) -> usize {
        self.events.lock().unwrap().volume_most_running
    }
    fn think_for(&self, d: Duration) {
        self.events.lock().unwrap().think = d;
    }
    fn first_rendering_notice(&self, body: &str) {
        let mut ev = self.events.lock().unwrap();
        ev.first.retain(|(service, _)| service != "RenderingControl");
        ev.first.push(("RenderingControl".into(), body.to_string()));
    }
    /// Notices sent right after the subscription to `service` ("AVTransport" or "RenderingControl") is accepted, in this
    /// order: the "everything at once when the subscription starts" a real speaker does.
    fn first_notices(&self, service: &str, bodies: &[String]) {
        let mut ev = self.events.lock().unwrap();
        ev.first.retain(|(s, _)| s != service);
        ev.first.extend(bodies.iter().map(|b| (service.to_string(), b.clone())));
    }
    /// One notice to the subscription of `service`, with this SEQ number (a speaker counts them from 0).
    fn notify_service(&self, service: &str, seq: u32, body: &str) -> String {
        let (sid, callback) = {
            let ev = self.events.lock().unwrap();
            let (sid, (_, cb)) = ev.live.iter().find(|(_, (path, _))| path.contains(service)).expect("a subscriber to that service");
            (sid.clone(), cb.clone())
        };
        send_notice_seq(&callback, &sid, seq, body)
    }
    fn answer_without_sid(&self) {
        self.events.lock().unwrap().no_sid = true;
    }
    fn refuse_events(&self, path_part: &str) {
        self.events.lock().unwrap().refuse.push(path_part.to_string());
    }
    fn player(&self) -> Player {
        UpnpNetwork.resolve(&self.addr).expect("find the fake")
    }
    /// How many times this fake was asked whether its volume is fixed.
    fn asked_fixed(&self) -> u32 {
        ASKED.lock().unwrap().get(&self.addr).copied().unwrap_or(0)
    }
    fn speaker(&self) -> UpnpSpeaker {
        UpnpSpeaker::new(self.player())
    }
    fn get(&self, k: &str) -> String {
        self.store.lock().unwrap().get(k).cloned().unwrap_or_default()
    }
    fn set(&self, k: &str, v: &str) {
        self.store.lock().unwrap().insert(k.into(), v.into());
    }
    /// A source that refuses to be loaded again: every address that starts with `prefix` is turned away with UPnP 701.
    /// Assumed, not seen on a speaker: which error a real speaker gives, and which sources it turns away, is on the real-speaker list.
    fn refuse_to_load(&self, prefix: &str) {
        let mut s = self.store.lock().unwrap();
        let all = format!("{}{prefix}\n", s.get("refuse:load").cloned().unwrap_or_default());
        s.insert("refuse:load".into(), all);
    }
    /// A source that is playing but refuses to move to another place in it: UPnP 701 to a seek.
    /// Assumed, not seen on a speaker: the code, and which sources do this.
    fn refuse_seek(&self) {
        self.set("refuse:Seek", "1");
    }
    fn unset(&self, k: &str) {
        self.store.lock().unwrap().remove(k);
    }
    /// A GetEQ for this setting that the speaker answers with this UPnP error code (the rear speakers answer 803 to the distance).
    fn refuse_eq(&self, k: &str, code: u16) {
        self.set(&format!("faultEQ:{k}"), &code.to_string());
    }
    /// The Sonos app's UPnP switch, off: 403 with nothing in it for every control call and every SUBSCRIBE; the description still answers.
    fn upnp_off(&self) {
        self.set("upnp:off", "1");
    }
}

/// The room layout the fake reports: itself as the main unit, with a sub and
/// two surrounds as hidden satellites nested in it, the way a speaker lists them (or none). The map is the real one of an
/// Arc Ultra with a Sub 4 and two Era 300 rears (made up ids): each Era 300 has an upward channel, LTR and RTR, as well.
fn layout(addr: &str, satellites: bool) -> String {
    let map = if satellites { r#" HTSatChanMapSet="RINCON_FAKE01400:LF,RF;RINCON_SUB:SW;RINCON_L:LR,LTR;RINCON_R:RR,RTR""# } else { "" };
    let sats = if satellites {
        r#"<Satellite UUID="RINCON_SUB" Location="http://192.0.2.50:1400/xml/device_description.xml" ZoneName="Fake Room" Invisible="1"/><Satellite UUID="RINCON_L" Location="http://192.0.2.51:1400/xml/device_description.xml" ZoneName="Fake Room" Invisible="1"/><Satellite UUID="RINCON_R" Location="http://192.0.2.52:1400/xml/device_description.xml" ZoneName="Fake Room" Invisible="1"/>"#
    } else {
        ""
    };
    format!(
        r#"<ZoneGroupState><ZoneGroups><ZoneGroup Coordinator="RINCON_FAKE01400" ID="RINCON_FAKE01400:1"><ZoneGroupMember UUID="RINCON_FAKE01400" Location="http://{addr}/xml/device_description.xml" ZoneName="Fake Room" WifiEnabled="0" EthLink="1"{map}>{sats}</ZoneGroupMember></ZoneGroup></ZoneGroups></ZoneGroupState>"#
    )
}

/// Two Era 300s as a stereo pair: the fake is the left one, the right one is a hidden member with its own address.
fn pair_layout(addr: &str) -> String {
    format!(
        r#"<ZoneGroupState><ZoneGroups><ZoneGroup Coordinator="RINCON_FAKE01400" ID="RINCON_FAKE01400:1"><ZoneGroupMember UUID="RINCON_FAKE01400" Location="http://{addr}/xml/device_description.xml" ZoneName="Fake Room" ChannelMapSet="RINCON_FAKE01400:LF,LF;RINCON_ERA_R:RF,RF" EthLink="1"/><ZoneGroupMember UUID="RINCON_ERA_R" Location="http://192.0.2.53:1400/xml/device_description.xml" ZoneName="Fake Room" Invisible="1"/></ZoneGroup></ZoneGroups></ZoneGroupState>"#
    )
}

/// How many times each fake (by address) was asked whether its volume is fixed.
static ASKED: LazyLock<Mutex<HashMap<String, u32>>> = LazyLock::new(Default::default);

fn defaults() -> HashMap<String, String> {
    [
        ("Volume", "12"),
        ("Mute", "0"),
        ("Bass", "1"),
        ("Treble", "0"),
        ("Loudness", "1"),
        ("SubGain", "4"),
        ("SurroundLevel", "0"),
        ("SurroundEnable", "1"),
        ("SurroundMode", "0"),
        ("MusicSurroundLevel", "0"),
        ("AudioDelay", "0"),
        ("HeightChannelLevel", "2"),
        ("NightMode", "0"),
        ("SpeechEnhanceEnabled", "0"),
        ("DialogLevel", "2"),
        ("RoomCalibrationEnabled", "1"),
        ("RoomCalibrationAvailable", "1"),
        ("HTAudioIn", "59"),
        ("LEDState", "Off"),
        ("ButtonLockState", "Off"),
        ("TransportState", "PLAYING"),
        ("TrackURI", "x-sonos-htastream:RINCON_FAKE01400:spdif"),
        ("MediaURI", "x-sonos-htastream:RINCON_FAKE01400:spdif"),
        ("TrackMeta", ""),
        ("RelTime", "NOT_IMPLEMENTED"),
        ("TrackDuration", "NOT_IMPLEMENTED"),
        ("SleepTimer", ""),
        ("Alarms", "<Alarms></Alarms>"),
        ("NextAlarm", "40"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect()
}

fn inner(xml: &str, name: &str) -> Option<String> {
    let a = xml.find(&format!("<{name}>"))? + name.len() + 2;
    let b = xml[a..].find(&format!("</{name}>"))? + a;
    Some(xml[a..b].to_string())
}

/// A one-pixel transparent PNG, the picture the fake hands out for `/getaa`.
const ONE_PIXEL: [u8; 67] = [
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A,
    0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

const PLAIN_BODY: &str = "<e:propertyset xmlns:e=\"urn:schemas-upnp-org:event-1-0\"><e:property><LastChange>x</LastChange></e:property></e:propertyset>";

/// A NOTIFY like the speaker's, to a `<http://host:port/path>` callback; the status line it got.
fn send_notice(callback: &str, sid: &str, body: &str) -> String {
    send_notice_seq(callback, sid, 0, body)
}

/// The same with the notice's own number: a speaker counts them from 0, and a repeat carries the number it had.
fn send_notice_seq(callback: &str, sid: &str, seq: u32, body: &str) -> String {
    let url = callback.trim_matches(|c| c == '<' || c == '>').trim_start_matches("http://");
    let (host, path) = url.split_once('/').unwrap();
    let mut c = TcpStream::connect(host).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    // the listener may close on a notice it turns away, so a failed write is not a failure here
    let _ = write!(c, "NOTIFY /{path} HTTP/1.1\r\nHOST: {host}\r\nCONTENT-TYPE: text/xml; charset=\"utf-8\"\r\nNT: upnp:event\r\nNTS: upnp:propchange\r\nSID: {sid}\r\nSEQ: {seq}\r\nCONTENT-LENGTH: {}\r\n\r\n{body}", body.len());
    let mut out = String::new();
    let _ = c.read_to_string(&mut out);
    out.lines().next().unwrap_or("").to_string()
}

/// SUBSCRIBE, renew and UNSUBSCRIBE, the way a Sonos answers them.
fn subscribe(method: &str, path: &str, h: &HashMap<String, String>, ev: &EventLog) -> String {
    let log = ev;
    let mut ev = log.lock().unwrap();
    ev.seen.push((method.to_string(), path.to_string(), h.clone()));
    let think = ev.think;
    if method == "SUBSCRIBE" && !think.is_zero() {
        drop(ev);
        thread::sleep(think);
        ev = log.lock().unwrap();
    }
    let no = |code: &str| format!("HTTP/1.1 {code}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    if ev.refuse.iter().any(|p| path.contains(p.as_str())) {
        return no("503 Service Unavailable");
    }
    let sid = h.get("sid").cloned();
    match (method, sid) {
        ("UNSUBSCRIBE", Some(sid)) => match ev.live.remove(&sid) {
            Some(_) => no("200 OK"),
            None => no("412 Precondition Failed"),
        },
        ("SUBSCRIBE", Some(sid)) => match ev.live.contains_key(&sid) {
            true => format!("HTTP/1.1 200 OK\r\nSID: {sid}\r\nTIMEOUT: Second-600\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
            false => no("412 Precondition Failed"),
        },
        ("SUBSCRIBE", None) => {
            let (Some(cb), Some("upnp:event")) = (h.get("callback"), h.get("nt").map(String::as_str)) else {
                return no("412 Precondition Failed");
            };
            if ev.no_sid {
                return "HTTP/1.1 200 OK\r\nTIMEOUT: Second-600\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string();
            }
            ev.made += 1;
            let sid = format!("uuid:RINCON_FAKE01400_sub{}", ev.made);
            ev.live.insert(sid.clone(), (path.to_string(), cb.clone()));
            let bodies: Vec<String> = ev.first.iter().filter(|(service, _)| path.contains(service.as_str())).map(|(_, b)| b.clone()).collect();
            if !bodies.is_empty() {
                let (cb, sid, sent) = (cb.clone(), sid.clone(), log.clone());
                thread::spawn(move || {
                    thread::sleep(Duration::from_millis(100));
                    for (seq, body) in bodies.iter().enumerate() {
                        send_notice_seq(&cb, &sid, seq as u32, body);
                        sent.lock().unwrap().first_sent += 1;
                    }
                });
            }
            format!("HTTP/1.1 200 OK\r\nSID: {sid}\r\nTIMEOUT: Second-600\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
        }
        _ => no("400 Bad Request"),
    }
}

fn serve(conn: TcpStream, store: &Store, events: &EventLog, chunked: bool) {
    let mut r = BufReader::new(conn.try_clone().unwrap());
    let mut line = String::new();
    if r.read_line(&mut line).is_err() {
        return;
    }
    let (mut len, mut action, mut soap_header) = (0usize, String::new(), String::new());
    let mut heads: HashMap<String, String> = HashMap::new();
    loop {
        let mut h = String::new();
        if r.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            heads.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
        let low = h.to_ascii_lowercase();
        if let Some(v) = low.strip_prefix("content-length:") {
            len = v.trim().parse().unwrap_or(0);
        }
        if low.starts_with("soapaction:") {
            action = h.rsplit('#').next().unwrap_or("").trim().trim_matches('"').to_string();
            soap_header = h.trim().to_string();
        }
    }
    let mut body = vec![0u8; len];
    let _ = r.read_exact(&mut body);
    let body = String::from_utf8_lossy(&body).to_string();

    // the request line and SOAP header of each alarm call, so a test can see the control path and service used
    if matches!(action.as_str(), "ListAlarms" | "CreateAlarm" | "UpdateAlarm" | "DestroyAlarm" | "Browse" | "AddURIToQueue" | "RemoveAllTracksFromQueue" | "RemoveTrackFromQueue" | "RemoveTrackRangeFromQueue" | "ReorderTracksInQueue" | "SaveQueue" | "DestroyObject") {
        store.lock().unwrap().insert(format!("req:{action}"), format!("{} | {}", line.trim(), soap_header));
    }
    if !action.is_empty() {
        events.lock().unwrap().actions.push(action.clone());
    }
    let _volume_call = (action.starts_with("Set") && action.contains("Volume")).then(|| VolumeCall::enter(events, store));
    let mut parts = line.split_whitespace();
    let (verb, path) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    // "UPnP off": a speaker with the switch off still describes itself, and turns away everything else
    // with a 403 and nothing in it: every control call, every subscription, and the pictures
    if store.lock().unwrap().contains_key("upnp:off") && !line.starts_with("GET /xml/device_description.xml") {
        if verb == "SUBSCRIBE" || verb == "UNSUBSCRIBE" {
            events.lock().unwrap().seen.push((verb.to_string(), path.to_string(), heads.clone()));
        }
        let mut w = conn;
        let _ = w.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    }
    if verb == "SUBSCRIBE" || verb == "UNSUBSCRIBE" {
        let mut w = conn;
        let _ = w.write_all(subscribe(verb, path, &heads, events).as_bytes());
        return;
    }
    // the speaker's own copy of the picture of what plays: a made-up one-pixel PNG, unless a test took it away
    if verb == "GET" && path.starts_with("/getaa") {
        let mut s = store.lock().unwrap();
        s.insert("art:asked".into(), path.to_string());
        let mut w = conn;
        let reply = if s.contains_key("art:missing") {
            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec()
        } else {
            let mut r = format!("HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", ONE_PIXEL.len()).into_bytes();
            r.extend_from_slice(&ONE_PIXEL);
            r
        };
        let _ = w.write_all(&reply);
        return;
    }

    let (code, xml) = if line.starts_with("GET /xml/device_description.xml") {
        // which unit answers can be changed: a test can ask the sub (or any other unit of the room) instead of the main one
        let (udn, model) = {
            let mut s = store.lock().unwrap();
            // a test that sets "DescGets" to 0 gets the number of times the description was asked for
            if let Some(n) = s.get("DescGets").and_then(|n| n.parse::<u32>().ok()) {
                s.insert("DescGets".into(), (n + 1).to_string());
            }
            (s.get("UDN").cloned().unwrap_or_else(|| "RINCON_FAKE01400".into()), s.get("Model").cloned().unwrap_or_else(|| "Made Up Bar".into()))
        };
        let broken = store.lock().unwrap().contains_key("DescFail");
        (if broken { 500 } else { 200 }, format!("<root><device><roomName>Fake Room</roomName><modelName>{model}</modelName><softwareVersion>99.9-12345</softwareVersion><UDN>uuid:{udn}</UDN></device></root>"))
    } else if line.starts_with("GET /status/batterystatus") {
        // a speaker's own status page: what a test put in "Battery" (the whole body), counted in "BatteryGets" when a test set
        // that to 0, and an empty ZPSupportInfo (what a speaker without a battery answers) otherwise
        let mut s = store.lock().unwrap();
        if let Some(n) = s.get("BatteryGets").and_then(|n| n.parse::<u32>().ok()) {
            s.insert("BatteryGets".into(), (n + 1).to_string());
        }
        if let Some(code) = s.get("BatteryCode").and_then(|c| c.parse::<u16>().ok()) {
            (code, String::new())
        } else {
            (200, s.get("Battery").cloned().unwrap_or_else(|| "<?xml version=\"1.0\" ?>\n<ZPSupportInfo></ZPSupportInfo>".into()))
        }
    } else if line.starts_with("GET /status/ifconfig") || line.starts_with("GET /status/proc/ath_rincon/status") {
        // the network pages: what a test put in "Ifconfig" and "Radio", and the short empty page a speaker without them answers with 200
        let key = if line.starts_with("GET /status/ifconfig") { "Ifconfig" } else { "Radio" };
        (200, store.lock().unwrap().get(key).cloned().unwrap_or_else(|| "<?xml version=\"1.0\" ?>\n<ZPSupportInfo></ZPSupportInfo>".into()))
    } else if line.starts_with("GET /xml/RenderingControl1.xml") {
        // the service description: the names of its actions (a test can change them), arguments and all
        let names = store.lock().unwrap().get("Actions").cloned().unwrap_or_else(|| "GetVolume,GetRoomCalibrationStatus,SetRoomCalibrationStatus".into());
        let list: String = names.split(',').map(|n| format!("<action><name>{n}</name><argumentList><argument><name>InstanceID</name></argument></argumentList></action>")).collect();
        (200, format!("<scpd><actionList>{list}</actionList></scpd>"))
    } else if store.lock().unwrap().contains_key(&format!("fail:{action}")) {
        // a flaky moment: HTTP 500 with no UPnP errorCode (not "I don't have that knob")
        (500, "<s:Envelope><s:Body>busy</s:Body></s:Envelope>".to_string())
    } else {
        match answer(&action, &body, &mut store.lock().unwrap()) {
            Ok(inner) => (
                200,
                format!(
                    r#"<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"><s:Body><u:{action}Response xmlns:u="urn:x">{inner}</u:{action}Response></s:Body></s:Envelope>"#
                ),
            ),
            Err(ec) => (
                500,
                format!(
                    r#"<s:Envelope><s:Body><s:Fault><faultcode>s:Client</faultcode><faultstring>UPnPError</faultstring><detail><UPnPError><errorCode>{ec}</errorCode></UPnPError></detail></s:Fault></s:Body></s:Envelope>"#
                ),
            ),
        }
    };
    let mut w = conn;
    let status = if code == 200 { "200 OK" } else { "500 Internal Server Error" };
    // (the status pages are always sent whole, so a test can put a page at the exact size of the cap)
    if chunked && !line.starts_with("GET /status/") {
        // split into small uneven chunks to exercise the de-chunker
        let mut out = format!("HTTP/1.1 {status}\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n").into_bytes();
        for piece in xml.as_bytes().chunks(23) {
            out.extend(format!("{:x}\r\n", piece.len()).into_bytes());
            out.extend_from_slice(piece);
            out.extend_from_slice(b"\r\n");
        }
        out.extend_from_slice(b"0\r\n\r\n");
        let _ = w.write_all(&out);
    } else {
        let _ = w.write_all(format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{xml}", xml.len()).as_bytes());
    }
}

/// GroupRenderingControl, for a fake that leads a group (its "group" is the addresses of every room in it). Any other
/// fake refuses, like a speaker that is not the coordinator. A set moves every room by the same factor, from the
/// volumes at the last snapshot, as Sonos does.
fn group_volume(action: &str, body: &str, s: &mut HashMap<String, String>) -> Result<String, u16> {
    let members: Vec<String> = s.get("group").ok_or(701u16)?.split(',').map(str::to_string).collect();
    let me = s.get("self").cloned().unwrap_or_default();
    let read = |s: &HashMap<String, String>, addr: &str| -> i64 {
        let from = |m: &HashMap<String, String>| m.get("Volume").and_then(|v| v.parse().ok()).unwrap_or(0);
        if addr == me { from(s) } else { from(&HOUSE.lock().unwrap()[addr].lock().unwrap()) }
    };
    Ok(match action {
        "GetGroupVolume" => {
            let all: Vec<i64> = members.iter().map(|a| read(s, a)).collect();
            format!("<CurrentVolume>{}</CurrentVolume>", all.iter().sum::<i64>() / all.len() as i64)
        }
        "SnapshotGroupVolume" => {
            let snap: Vec<String> = members.iter().map(|a| format!("{a}={}", read(s, a))).collect();
            s.insert("snapshot".into(), snap.join(","));
            String::new()
        }
        _ => {
            let relative = action == "SetRelativeGroupVolume";
            let asked: f64 = inner(body, if relative { "Adjustment" } else { "DesiredVolume" }).and_then(|v| v.parse().ok()).ok_or(402u16)?;
            // Sonos takes the snapshot as the starting point: a set without one is refused here, so a missing snapshot shows
            let snap: Vec<(String, f64)> = s
                .get("snapshot")
                .ok_or(800u16)?
                .split(',')
                .filter_map(|p| p.split_once('=').map(|(a, v)| (a.to_string(), v.parse().unwrap_or(0.0))))
                .collect();
            let was = snap.iter().map(|(_, v)| v).sum::<f64>() / snap.len() as f64;
            // a relative change moves the group's own level (the average at the snapshot), and never past either end
            let want = if relative { (was.round() + asked).clamp(0.0, 100.0) } else { asked };
            for (addr, old) in snap {
                let now = if was == 0.0 { want } else { (old * want / was).round() }.clamp(0.0, 100.0) as i64;
                if addr == me {
                    s.insert("Volume".into(), now.to_string());
                } else {
                    HOUSE.lock().unwrap()[&addr].lock().unwrap().insert("Volume".into(), now.to_string());
                }
            }
            if relative { format!("<NewVolume>{}</NewVolume>", want as i64) } else { String::new() }
        }
    })
}

/// The fake's brain: (action, request body) -> response inner XML, or a UPnP error code.
fn answer(action: &str, body: &str, s: &mut HashMap<String, String>) -> Result<String, u16> {
    let get = |s: &HashMap<String, String>, k: &str| s.get(k).cloned().ok_or(402u16);
    let arg = |k: &str| inner(body, k).ok_or(402u16);
    Ok(match action {
        // only a Port, an Amp or a Connect can have its volume fixed; the others say no
        "GetOutputFixed" => {
            // counted, so a test can see it is not asked more than it should be; a speaker without it says so like the others
            *ASKED.lock().unwrap().entry(s.get("self").cloned().unwrap_or_default()).or_default() += 1;
            if s.contains_key("NoOutputFixed") {
                return Err(401);
            }
            format!("<CurrentFixed>{}</CurrentFixed>", s.get("OutputFixed").map_or("0", String::as_str))
        }
        "GetVolume" => format!("<CurrentVolume>{}</CurrentVolume>", get(s, "Volume")?),
        "GetMute" => format!("<CurrentMute>{}</CurrentMute>", get(s, "Mute")?),
        "GetBass" => format!("<CurrentBass>{}</CurrentBass>", get(s, "Bass")?),
        "GetTreble" => format!("<CurrentTreble>{}</CurrentTreble>", get(s, "Treble")?),
        "GetLoudness" => format!("<CurrentLoudness>{}</CurrentLoudness>", get(s, "Loudness")?),
        "GetEQ" if arg("EQType").ok().and_then(|t| s.get(&format!("faultEQ:{t}")).and_then(|c| c.parse::<u16>().ok())).is_some() => {
            return Err(arg("EQType").ok().and_then(|t| s.get(&format!("faultEQ:{t}")).and_then(|c| c.parse().ok())).unwrap_or(402))
        }
        "GetEQ" => format!("<CurrentValue>{}</CurrentValue>", get(s, &arg("EQType")?)?),
        "GetRoomCalibrationStatus" => format!(
            "<RoomCalibrationEnabled>{}</RoomCalibrationEnabled><RoomCalibrationAvailable>{}</RoomCalibrationAvailable>",
            get(s, "RoomCalibrationEnabled")?,
            get(s, "RoomCalibrationAvailable")?
        ),
        // only a speaker with a line-in has this service
        "GetAudioInputAttributes" if s.contains_key("LineIn") => "<CurrentName>Line-in</CurrentName>".to_string(),
        "GetZoneInfo" => format!("<HTAudioIn>{}</HTAudioIn>", get(s, "HTAudioIn")?),
        "GetLEDState" => format!("<CurrentLEDState>{}</CurrentLEDState>", get(s, "LEDState")?),
        "GetButtonLockState" => format!("<CurrentButtonLockState>{}</CurrentButtonLockState>", get(s, "ButtonLockState")?),
        "GetTransportInfo" => format!("<CurrentTransportState>{}</CurrentTransportState>", get(s, "TransportState")?),
        // like the real speaker: the track's DIDL is escaped once inside the reply, and its own text is escaped again inside that
        "GetPositionInfo" => format!(
            "<Track>{}</Track><TrackDuration>{}</TrackDuration><TrackMetaData>{}</TrackMetaData><TrackURI>{}</TrackURI><RelTime>{}</RelTime>",
            s.get("Track").cloned().unwrap_or_else(|| "1".into()),
            get(s, "TrackDuration")?,
            escape(&get(s, "TrackMeta")?),
            escape(&get(s, "TrackURI")?),
            get(s, "RelTime")?
        ),
        "GetZoneGroupState" => format!("<ZoneGroupState>{}</ZoneGroupState>", escape(&get(s, "Layout")?)),
        // what was loaded, and the description it came with (the station's name, for a radio station); "MediaMeta" holds it as text
        "GetMediaInfo" => format!(
            "<CurrentURI>{}</CurrentURI><CurrentURIMetaData>{}</CurrentURIMetaData>",
            escape(&get(s, "MediaURI")?),
            escape(s.get("MediaMeta").map_or("", String::as_str))
        ),
        // joining a group: the layout changes to whatever the test said it becomes
        "SetAVTransportURI" if arg("CurrentURI").is_ok_and(|u| u.starts_with("x-rincon:")) => {
            s.insert("body:SetAVTransportURI".into(), body.to_string());
            if let Some(after) = s.remove("after:join") {
                s.insert("Layout".into(), after);
            }
            String::new()
        }
        "DelegateGroupCoordinationTo" => {
            s.insert("body:DelegateGroupCoordinationTo".into(), body.to_string());
            String::new()
        }
        "BecomeCoordinatorOfStandaloneGroup" => {
            s.insert("body:BecomeCoordinatorOfStandaloneGroup".into(), body.to_string());
            if let Some(after) = s.remove("after:leave") {
                s.insert("Layout".into(), after);
            }
            String::new()
        }
        "SetAVTransportURI" => {
            s.insert("last:SetAVTransportURI".into(), body.to_string());
            let uri = unescape(&arg("CurrentURI")?);
            // a source that refuses to be loaded again: any address that starts as one of these (see `Fake::refuse_to_load`);
            // 701 is assumed, not seen on a speaker
            if s.get("refuse:load").is_some_and(|w| w.lines().any(|p| uri.starts_with(p))) {
                return Err(701);
            }
            s.insert("MediaMeta".into(), unescape(&arg("CurrentURIMetaData").unwrap_or_default()));
            s.insert("TrackURI".into(), uri.clone());
            s.insert("TransportState".into(), "STOPPED".into());
            put(s, "MediaURI", uri)
        }
        // the speaker's own lists, one entry per line under "lib:<id>"; "Q:0" is the queue, of which only the size is kept
        "Browse" if s.contains_key("refuse:Browse") => return Err(701),
        "Browse" => {
            let id = unescape(&arg("ObjectID")?);
            s.insert("body:Browse".into(), body.to_string());
            let log = s.entry("bodies:Browse".into()).or_default();
            log.push_str(body);
            log.push('\n');
            // one object by itself, as "meta:<id>"; one that isn't there is "no such object" (701)
            if body.contains("<BrowseFlag>BrowseMetadata</BrowseFlag>") {
                let Some(one) = s.get(&format!("meta:{id}")).cloned() else { return Err(701) };
                let didl = format!(
                    r#"<DIDL-Lite xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:upnp="urn:schemas-upnp-org:metadata-1-0/upnp/" xmlns:r="urn:schemas-rinconnetworks-com:metadata-1-0/" xmlns="urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/">{one}</DIDL-Lite>"#
                );
                return Ok(format!("<Result>{}</Result><NumberReturned>1</NumberReturned><TotalMatches>1</TotalMatches><UpdateID>1</UpdateID>", escape(&didl)));
            }
            if id == "Q:0" && !s.contains_key("lib:Q:0") {
                return Ok(format!(
                    "<Result></Result><NumberReturned>1</NumberReturned><TotalMatches>{}</TotalMatches><UpdateID>1</UpdateID>",
                    s.get("QueueSize").cloned().unwrap_or_else(|| "0".into())
                ));
            }
            let (start, count): (usize, usize) = (arg("StartingIndex")?.parse().map_err(|_| 402u16)?, arg("RequestedCount")?.parse().map_err(|_| 402u16)?);
            let all: Vec<String> = s.get(&format!("lib:{id}")).map(|v| v.lines().map(str::to_string).collect()).unwrap_or_default();
            let page: Vec<&String> = all.iter().skip(start).take(count.min(s.get("pagemax").and_then(|v| v.parse().ok()).unwrap_or(usize::MAX))).collect();
            let items: String = page.iter().map(|i| i.as_str()).collect();
            let didl = format!(
                r#"<DIDL-Lite xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:upnp="urn:schemas-upnp-org:metadata-1-0/upnp/" xmlns:r="urn:schemas-rinconnetworks-com:metadata-1-0/" xmlns="urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/">{items}</DIDL-Lite>"#
            );
            format!("<Result>{}</Result><NumberReturned>{}</NumberReturned><TotalMatches>{}</TotalMatches><UpdateID>{}</UpdateID>", escape(&didl), page.len(), all.len(), s.get("QueueUpdateID").cloned().unwrap_or_else(|| "1".into()))
        }
        // whether the speaker is still reading its music library ("indexing" set), as the real action answers
        "GetShareIndexInProgress" => format!("<IsIndexing>{}</IsIndexing>", if s.contains_key("indexing") { "1" } else { "0" }),
        // changes to the queue go through only on the update id of the last Browse (the fake answers 701 to the rest; the real code isn't known)
        "RemoveTrackFromQueue" | "RemoveTrackRangeFromQueue" | "ReorderTracksInQueue" => {
            let sent = arg("UpdateID")?;
            if s.get("QueueUpdateID").cloned().unwrap_or_else(|| "1".into()) != sent {
                return Err(701);
            }
            let bodies = s.get("QueueEdits").cloned().unwrap_or_default();
            s.insert("QueueEdits".into(), format!("{bodies}{action} {body}\n"));
            let next: u64 = sent.parse().unwrap_or(0) + 1;
            put(s, "QueueUpdateID", next.to_string())
        }
        // deleting a playlist: the object goes from the list it was in ("lib:SQ:") unless "keep:DestroyObject" is set; 701 is "no such object"
        "DestroyObject" if s.contains_key("refuse:DestroyObject") => return Err(701),
        "DestroyObject" => {
            let id = unescape(&arg("ObjectID")?);
            let log = s.entry("bodies:DestroyObject".into()).or_default();
            log.push_str(body);
            log.push('\n');
            if !s.contains_key("keep:DestroyObject") {
                if let Some(list) = s.get("lib:SQ:").cloned() {
                    let kept: Vec<&str> = list.lines().filter(|l| !l.contains(&format!("id=\"{id}\""))).collect();
                    s.insert("lib:SQ:".into(), kept.join("\n"));
                }
            }
            String::new()
        }
        "SaveQueue" => {
            s.insert("body:SaveQueue".into(), body.to_string());
            "<AssignedObjectID>SQ:9</AssignedObjectID>".to_string()
        }
        "RemoveAllTracksFromQueue" if s.contains_key("refuse:RemoveAllTracksFromQueue") => return Err(701),
        "RemoveAllTracksFromQueue" => {
            log_queue(s, action, body, 0);
            s.insert("cleared".into(), "1".into());
            put(s, "QueueSize", "0".into())
        }
        "AddURIToQueue" if s.contains_key("refuse:AddURIToQueue") => return Err(800),
        "AddURIToQueue" | "AddMultipleURIsToQueue" => {
            let n: usize = if action == "AddURIToQueue" { 1 } else { arg("NumberOfURIs")?.parse().map_err(|_| 402u16)? };
            if action == "AddURIToQueue" {
                s.insert("last:AddURIToQueue".into(), body.to_string());
            }
            log_queue(s, action, body, n);
            let size: usize = s.get("QueueSize").and_then(|v| v.parse().ok()).unwrap_or(0);
            put(s, "QueueSize", (size + n).to_string())
        }
        "Play" if s.contains_key("refuse:Play") => return Err(701),
        "Play" => put(s, "TransportState", "PLAYING".into()),
        // the real speaker refuses these when the source has no such button (UPnP 701)
        "Pause" | "Next" | "Previous" | "Seek" if s.get("TrackURI").is_some_and(|u| u.starts_with("x-sonos-htastream:")) => return Err(701),
        // a source that has a place in it but refuses to be moved in it; 701 is assumed, not seen on a speaker
        "Seek" if s.contains_key("refuse:Seek") && arg("Unit").is_ok_and(|u| u == "REL_TIME") => return Err(701),
        "Pause" => put(s, "TransportState", "PAUSED_PLAYBACK".into()),
        "Next" | "Previous" => put(s, "Pressed", action.to_lowercase()),
        "Seek" if arg("Unit")? == "TRACK_NR" => {
            let target = arg("Target")?;
            s.insert("QueueCalls".into(), format!("{},SeekTrack:{target}", s.get("QueueCalls").cloned().unwrap_or_default()));
            String::new()
        }
        "Seek" => {
            if arg("Unit")? != "REL_TIME" {
                return Err(710);
            }
            let target = arg("Target")?;
            s.insert("Pressed".into(), format!("seek {target}"));
            put(s, "RelTime", target)
        }
        // a speaker without a queue says 712 to all four
        "GetTransportSettings" | "SetPlayMode" | "GetCrossfadeMode" | "SetCrossfadeMode" if s.contains_key("refuse:PlayMode") => return Err(712),
        "GetTransportSettings" => format!("<PlayMode>{}</PlayMode><RecQualityMode>NOT_IMPLEMENTED</RecQualityMode>", s.get("PlayMode").map_or("NORMAL", String::as_str)),
        "GetCrossfadeMode" => format!("<CrossfadeMode>{}</CrossfadeMode>", s.get("CrossfadeMode").map_or("0", String::as_str)),
        "SetPlayMode" => {
            let word = arg("NewPlayMode")?;
            s.insert("PlayModeSent".into(), word.clone());
            put(s, "PlayMode", word)
        }
        "SetCrossfadeMode" => put(s, "CrossfadeMode", arg("CrossfadeMode")?),
        "ConfigureSleepTimer" if s.contains_key("refuse:ConfigureSleepTimer") => return Err(701),
        "ConfigureSleepTimer" => {
            let wanted = arg("NewSleepTimerDuration")?;
            s.insert("SleepSent".into(), wanted.clone());
            put(s, "SleepTimer", wanted)
        }
        "GetRemainingSleepTimerDuration" => format!("<RemainingSleepTimerDuration>{}</RemainingSleepTimerDuration>", get(s, "SleepTimer")?),
        "ListAlarms" if s.contains_key("refuse:ListAlarms") => return Err(701),
        "ListAlarms" => format!(
            "<CurrentAlarmList>{}</CurrentAlarmList><CurrentAlarmListVersion>RINCON_FAKE01400:7</CurrentAlarmListVersion>",
            escape(&get(s, "Alarms")?)
        ),
        "CreateAlarm" | "UpdateAlarm" if s.contains_key(&format!("refuse:{action}")) => return Err(701),
        // every field must be there, as on the speaker; text is unescaped once from the request and escaped once into the attribute
        "CreateAlarm" | "UpdateAlarm" => {
            s.insert(format!("body:{action}"), body.to_string());
            let id = if action == "CreateAlarm" { s.get("NextAlarm").cloned().ok_or(402u16)? } else { arg("ID")? };
            let field = |name: &str| -> Result<String, u16> { Ok(escape(&unescape(&arg(name)?))) };
            let element = format!(
                r#"<Alarm ID="{id}" StartTime="{}" Duration="{}" Recurrence="{}" Enabled="{}" RoomUUID="{}" ProgramURI="{}" ProgramMetaData="{}" PlayMode="{}" Volume="{}" IncludeLinkedZones="{}"/>"#,
                field("StartLocalTime")?,
                field("Duration")?,
                field("Recurrence")?,
                field("Enabled")?,
                field("RoomUUID")?,
                field("ProgramURI")?,
                field("ProgramMetaData")?,
                field("PlayMode")?,
                field("Volume")?,
                field("IncludeLinkedZones")?
            );
            let mut list = get(s, "Alarms")?;
            if action == "CreateAlarm" {
                list = list.replace("</Alarms>", &format!("{element}</Alarms>"));
                s.insert("NextAlarm".into(), (id.parse::<u64>().unwrap_or(0) + 1).to_string());
                s.insert("Alarms".into(), list);
                format!("<AssignedID>{id}</AssignedID>")
            } else {
                let (a, b) = alarm_span(&list, &id).ok_or(804u16)?;
                list.replace_range(a..b, &element);
                put(s, "Alarms", list)
            }
        }
        "DestroyAlarm" => {
            s.insert("body:DestroyAlarm".into(), body.to_string());
            let mut list = get(s, "Alarms")?;
            let (a, b) = alarm_span(&list, &arg("ID")?).ok_or(804u16)?;
            list.replace_range(a..b, "");
            put(s, "Alarms", list)
        }
        // the alarm that rings now, when a test said one does; a speaker with nothing ringing answers with a fault
        "GetRunningAlarmProperties" => match s.get("Ringing") {
            Some(id) => format!("<AlarmID>{id}</AlarmID><GroupID>RINCON_FAKE01400:1</GroupID><LoggedStartTime>2026-12-24T07:00:00</LoggedStartTime>"),
            None => return Err(701),
        },
        "SnoozeAlarm" if s.contains_key("refuse:SnoozeAlarm") => return Err(701),
        "SnoozeAlarm" => {
            s.insert("body:SnoozeAlarm".into(), body.to_string());
            String::new()
        }
        "GetGroupVolume" | "SnapshotGroupVolume" | "SetGroupVolume" | "SetRelativeGroupVolume" => group_volume(action, body, s)?,
        "SetMute" => put(s, "Mute", arg("DesiredMute")?),
        // like the speaker: only the room that leads has a group mute, and it sets every room of the group
        "SetGroupMute" => {
            let members: Vec<String> = s.get("group").ok_or(701u16)?.split(',').map(str::to_string).collect();
            let me = s.get("self").cloned().unwrap_or_default();
            let on = arg("DesiredMute")?;
            for addr in members {
                if addr == me {
                    s.insert("Mute".into(), on.clone());
                } else {
                    HOUSE.lock().unwrap()[&addr].lock().unwrap().insert("Mute".into(), on.clone());
                }
            }
            String::new()
        }
        "Stop" => put(s, "TransportState", "STOPPED".into()),
        // a fixed volume takes the command, says yes and stays where it is
        "SetVolume" | "SetRelativeVolume" if s.get("OutputFixed").is_some_and(|v| v == "1") => String::new(),
        "SetVolume" => put(s, "Volume", arg("DesiredVolume")?),
        // like the speaker: up or down from where it is now, never past either end, and it says where it got to
        "SetRelativeVolume" => {
            let now = (get(s, "Volume")?.parse::<i64>().map_err(|_| 402u16)? + arg("Adjustment")?.parse::<i64>().map_err(|_| 402u16)?).clamp(0, 100);
            s.insert("Volume".into(), now.to_string());
            format!("<NewVolume>{now}</NewVolume>")
        }
        "SetBass" => put(s, "Bass", arg("DesiredBass")?),
        "SetTreble" => put(s, "Treble", arg("DesiredTreble")?),
        "SetLoudness" => put(s, "Loudness", arg("DesiredLoudness")?),
        "SetEQ" => {
            let t = arg("EQType")?;
            if !s.contains_key(&t) {
                return Err(402);
            }
            // the order of the speech switch's writes, so a test can see it was never switched on
            if t == "SpeechEnhanceEnabled" || t == "DialogLevel" {
                let v = arg("DesiredValue")?;
                s.entry("history:speech".into()).or_default().push_str(&format!("{t}={v};"));
            }
            put(s, &t, arg("DesiredValue")?)
        }
        "SetRoomCalibrationStatus" => {
            if s.get("RoomCalibrationAvailable").map(String::as_str) != Some("1") {
                return Err(800);
            }
            put(s, "RoomCalibrationEnabled", arg("RoomCalibrationEnabled")?)
        }
        "SetRoomCalibrationX" => {
            s.insert("body:SetRoomCalibrationX".into(), body.to_string());
            for (name, key) in [("CalibrationID", "CalibrationID"), ("Coefficients", "CalibrationCoefficients"), ("CalibrationMode", "CalibrationMode")] {
                s.insert(key.into(), unescape(&arg(name)?));
            }
            String::new()
        }
        "SetLEDState" => put(s, "LEDState", arg("DesiredLEDState")?),
        "SetButtonLockState" => put(s, "ButtonLockState", arg("DesiredButtonLockState")?),
        _ => return Err(401),
    })
}

/// Remember a queue action: "Action:count" in order, and every body sent.
fn log_queue(s: &mut HashMap<String, String>, action: &str, body: &str, n: usize) {
    let calls = s.get("QueueCalls").cloned().unwrap_or_default();
    s.insert("QueueCalls".into(), format!("{calls},{action}:{n}"));
    let bodies = s.get("QueueBodies").cloned().unwrap_or_default();
    s.insert("QueueBodies".into(), format!("{bodies}\n{body}"));
}

/// Where the alarm with this number sits in the fake's list.
fn alarm_span(list: &str, id: &str) -> Option<(usize, usize)> {
    let a = list.find(&format!("<Alarm ID=\"{id}\" "))?;
    Some((a, a + list[a..].find("/>")? + 2))
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

fn put(s: &mut HashMap<String, String>, k: &str, v: String) -> String {
    s.insert(k.to_string(), v);
    String::new()
}

/// A settings folder of its own per test, so nothing touches your real one.
/// A settings folder of its own for one test, removed again when the test ends.
struct TestStore(FileStore, PathBuf);

impl std::ops::Deref for TestStore {
    type Target = FileStore;
    fn deref(&self) -> &FileStore {
        &self.0
    }
}

impl Drop for TestStore {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.1);
    }
}

fn store(tag: &str) -> TestStore {
    let d: PathBuf = std::env::temp_dir().join(format!("sonostune-it-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    TestStore(FileStore::at(d.clone()), d)
}

fn set(sp: &UpnpSpeaker, st: &FileStore, key: &str, raw: &str) {
    control::change_text(sp, st, key, raw, false).unwrap_or_else(|e| panic!("{key} {raw}: {e}"));
}

#[test]
fn the_fake_is_found_through_either_encoding() {
    let f = Fake::start();
    // every second connection is answered chunked; make sure we hit both
    for _ in 0..2 {
        let p = f.player();
        assert_eq!(p.room, "Fake Room");
        assert_eq!(p.uuid, "RINCON_FAKE01400");
        assert_eq!(p.address, f.addr);
    }
}

#[test]
fn a_change_to_another_room_goes_only_to_an_address_that_answers_as_that_room() {
    // the first fake is the speaker we talk to, the second is "the office" at the address a note remembers
    let (me, office) = (Fake::start(), Fake::start());
    office.set("UDN", "RINCON_OFFICE");
    let sp = me.speaker();
    let at_the_office = Player { address: office.addr.clone(), uuid: "RINCON_OFFICE".into(), room: "Office".into() };
    sp.set_room_volume(&at_the_office, 33).unwrap();
    assert_eq!(office.get("Volume"), "33", "the address answers as the office");
    // the office and another speaker swapped addresses: that address answers as the office no more
    office.set("UDN", "RINCON_KITCHEN");
    office.set("Volume", "12");
    // a speaker that asks afresh (this one keeps an answer for a few seconds)
    let fresh = me.speaker();
    let refused = fresh.set_room_volume(&at_the_office, 80).unwrap_err().to_string();
    assert!(refused.contains("could not check which speaker Office is"), "{refused}");
    assert_eq!(office.get("Volume"), "12", "nothing was sent to the other speaker");
    let results = [
        ("leave_room", fresh.leave_room(&at_the_office)),
        ("join_room", fresh.join_room(&at_the_office, "RINCON_FAKE01400")),
        ("hand_over", fresh.hand_over(&at_the_office, "RINCON_FAKE01400")),
        ("snapshot_group_volume", fresh.snapshot_group_volume(&at_the_office)),
        ("set_group_volume", fresh.set_group_volume(&at_the_office, 10)),
        ("step_room_volume", fresh.step_room_volume(&at_the_office, 5).map(|_| ())),
        ("step_group_volume", fresh.step_group_volume(&at_the_office, 5).map(|_| ())),
    ];
    for (name, r) in results {
        assert!(r.is_err(), "{name}");
    }
    // and the other speaker really did not change: no call of any of them reached it
    for key in ["body:SetAVTransportURI", "body:BecomeCoordinatorOfStandaloneGroup", "body:DelegateGroupCoordinationTo", "snapshot"] {
        assert_eq!(office.get(key), "", "{key} reached the other speaker");
    }
    assert_eq!(office.get("Volume"), "12");
}

#[test]
fn a_read_gets_every_setting() {
    let f = Fake::start();
    let st = f.speaker().read().unwrap();
    assert_eq!(st.volume, 12);
    assert_eq!(st.bass, 1);
    assert_eq!(st.sub, 4);
    assert_eq!(st.height, 2);
    assert!(st.loudness);
    assert!(!st.night);
    assert_eq!(st.speech, Speech::Off);
    assert_eq!(st.trueplay, Trueplay::On);
    assert_eq!(st.format.family(), Family::Atmos);
    assert_eq!(st.light, Some(false));
    assert_eq!(st.transport, "PLAYING");
    assert_eq!(st.now, "TV");
    assert!(st.caps.sub && st.caps.surrounds && st.caps.height && st.caps.tv);
}

#[test]
fn a_line_in_shows_only_on_a_speaker_that_has_one() {
    let f = Fake::start();
    let sp = f.speaker();
    assert!(!sp.read().unwrap().caps.line_in, "the speaker refuses the line-in service, so there is none");
    f.set("LineIn", "1");
    assert!(!sp.read().unwrap().caps.line_in, "the answer is kept, it doesn't change while we run");
    let with = f.speaker();
    assert!(with.read().unwrap().caps.line_in);
}

#[test]
fn switching_to_the_line_in_only_where_there_is_one() {
    let f = Fake::start();
    let sp = f.speaker();
    let before = f.get("MediaURI");
    let e = sonostune::app::line_in::select_line_in(&sp, &[], &|_| unreachable!(), None).unwrap_err().to_string();
    assert!(e.contains("has no line-in") && e.contains("Sonos app"), "{e}");
    assert_eq!(f.get("MediaURI"), before, "a speaker without a line-in is left as it was");

    f.set("LineIn", "1");
    let with = f.speaker();
    sonostune::app::line_in::select_line_in(&with, &[], &|_| unreachable!(), None).unwrap();
    assert_eq!(f.get("MediaURI"), "x-rincon-stream:RINCON_FAKE01400");
    assert_eq!(f.get("TransportState"), "PLAYING");
    assert_eq!(with.media().unwrap().uri, "x-rincon-stream:RINCON_FAKE01400");
}

#[test]
fn a_line_in_that_will_not_start_is_rolled_back_and_says_what_was_put_back() {
    let f = Fake::start();
    f.set("LineIn", "1");
    let sp = f.speaker();
    f.set("MediaURI", "x-sonos-http:song.mp3");
    f.set("TransportState", "PLAYING");
    f.set("refuse:Play", "1");
    let e = sonostune::app::line_in::select_line_in(&sp, &[], &|_| unreachable!(), None).unwrap_err().to_string();
    assert!(e.contains("could not start it") && e.contains("put back on what it played before, but it is stopped"), "{e}");
    assert_eq!(f.get("MediaURI"), "x-sonos-http:song.mp3", "back on what it played, not left on the line-in");
    assert!(f.get("last:SetAVTransportURI").contains("x-sonos-http:song.mp3"), "the last switch was the one back");
}

#[test]
fn hardware_that_is_not_there_is_hidden_and_refused() {
    let f = Fake::start();
    f.set("Layout", &layout(&f.addr, false)); // no sub, no surrounds in the room
    f.unset("HeightChannelLevel"); // and no up-firing drivers
    let sp = f.speaker();
    let st = sp.read().unwrap();
    assert!(!st.caps.sub && !st.caps.surrounds && !st.caps.height);
    let e = control::change_text(&sp, &*store("hidden"), "sub", "5", true).unwrap_err().to_string();
    assert!(e.contains("no sub"), "{e}");
    assert_eq!(f.get("SubGain"), "4", "nothing written");
}

#[test]
fn the_home_theatre_settings_are_read_and_written_by_the_names_sonos_uses() {
    let f = Fake::start();
    let (sp, st) = (f.speaker(), store("home-theatre"));
    let s = sp.read().unwrap();
    assert_eq!((s.surrounds_on, s.music_mode, s.music_surround, s.audio_delay, s.crossover), (Some(true), Some(MusicMode::Ambient), Some(0), Some(0), None));
    control::change_text(&sp, &*st, "surrounds", "off", true).unwrap();
    set(&sp, &st, "musicmode", "full");
    set(&sp, &st, "musicsurround", "-6");
    set(&sp, &st, "delay", "4");
    assert_eq!((f.get("SurroundEnable"), f.get("SurroundMode"), f.get("MusicSurroundLevel"), f.get("AudioDelay")), ("0".into(), "1".into(), "-6".into(), "4".into()));
    let s = sp.read().unwrap();
    assert_eq!((s.surrounds_on, s.music_mode, s.music_surround, s.audio_delay), (Some(false), Some(MusicMode::Full), Some(-6), Some(4)));
    // and undo puts every one back
    control::undo(&sp, &*st).unwrap();
    assert_eq!((f.get("SurroundEnable"), f.get("SurroundMode"), f.get("MusicSurroundLevel"), f.get("AudioDelay")), ("1".into(), "0".into(), "0".into(), "0".into()));
}

#[test]
fn a_room_without_surrounds_hides_and_refuses_the_surround_extras() {
    let f = Fake::start();
    f.set("Layout", &layout(&f.addr, false)); // no sub, no surrounds in the room, though the speaker still answers
    let sp = f.speaker();
    let s = sp.read().unwrap();
    assert_eq!((s.surrounds_on, s.music_mode, s.music_surround), (None, None, None));
    assert_eq!(s.audio_delay, Some(0), "a soundbar still has the delay");
    for (key, raw) in [("surrounds", "off"), ("musicmode", "full"), ("musicsurround", "5")] {
        let e = control::change_text(&sp, &*store("no-surrounds"), key, raw, true).unwrap_err().to_string();
        assert!(e.contains("no surround speakers"), "{key}: {e}");
    }
    assert_eq!((f.get("SurroundEnable"), f.get("SurroundMode"), f.get("MusicSurroundLevel")), ("1".into(), "0".into(), "0".into()), "nothing written");
}

/// A bar whose rear speakers are at these steps (the names Sonos uses for the two sides).
fn with_rears(f: &Fake, left: &str, right: &str) {
    f.set("AudioDelayLeftRear", left);
    f.set("AudioDelayRightRear", right);
}

#[test]
fn each_rear_distance_is_read_and_written_by_its_own_name_and_never_to_the_other_side() {
    use sonostune::domain::setting::Distance;
    let f = Fake::start();
    with_rears(&f, "0", "1");
    let (sp, st) = (f.speaker(), store("rear-distance"));
    let s = sp.read().unwrap();
    assert_eq!((s.left_rear, s.right_rear), (Some(Distance::Far), Some(Distance::Middle)));
    assert!(s.supports(Setting::LeftRearDistance) && s.supports(Setting::RightRearDistance));
    for (word, number) in [("far", "0"), ("middle", "1"), ("near", "2")] {
        set(&sp, &st, "leftrear", word);
        assert_eq!((f.get("AudioDelayLeftRear"), f.get("AudioDelayRightRear")), (number.to_string(), "1".to_string()), "left {word} leaves the right side alone");
    }
    control::change_text(&sp, &*st, "rightrear", "far", true).unwrap();
    assert_eq!((f.get("AudioDelayLeftRear"), f.get("AudioDelayRightRear")), ("2".to_string(), "0".to_string()), "right far leaves the left side alone");
    let s = sp.read().unwrap();
    assert_eq!((s.left_rear, s.right_rear), (Some(Distance::Near), Some(Distance::Far)));
    // undo puts the last change back, and only that side
    control::undo(&sp, &*st).unwrap();
    assert_eq!((f.get("AudioDelayLeftRear"), f.get("AudioDelayRightRear")), ("2".to_string(), "1".to_string()));
}

#[test]
fn a_rear_distance_that_is_not_0_1_or_2_is_not_shown_and_never_written() {
    for bad in ["3", "-1", "7", "far", ""] {
        let f = Fake::start();
        with_rears(&f, bad, "2");
        let (sp, st) = (f.speaker(), store("rear-bad"));
        let s = sp.read().unwrap();
        assert_eq!((s.left_rear, s.right_rear), (None, Some(sonostune::domain::setting::Distance::Near)), "{bad:?}");
        assert!(!s.supports(Setting::LeftRearDistance));
        let e = control::change_text(&sp, &*st, "leftrear", "near", true).unwrap_err().to_string();
        assert!(e.contains("did not give a usable value"), "{bad:?}: {e}");
        assert_eq!(f.get("AudioDelayLeftRear"), bad, "nothing written to a side that gave no usable step");
    }
}

#[test]
fn a_person_can_only_ask_for_far_middle_or_near() {
    let f = Fake::start();
    with_rears(&f, "0", "0");
    let (sp, st) = (f.speaker(), store("rear-typed"));
    for bad in ["3", "-1", "close", "1.5", ""] {
        let e = control::change_text(&sp, &*st, "leftrear", bad, true).unwrap_err().to_string();
        assert!(e.contains("far") && e.contains("middle") && e.contains("near"), "{bad:?}: {e}");
    }
    assert_eq!(f.get("AudioDelayLeftRear"), "0", "nothing written");
}

#[test]
fn a_bar_that_refuses_the_rear_distance_still_reads_and_hides_it() {
    let f = Fake::start();
    f.refuse_eq("AudioDelayLeftRear", 803);
    f.refuse_eq("AudioDelayRightRear", 803);
    let (sp, st) = (f.speaker(), store("rear-refused"));
    let s = sp.read().unwrap();
    assert_eq!((s.left_rear, s.right_rear), (None, None));
    assert_eq!((s.surrounds_on, s.audio_delay), (Some(true), Some(0)), "the other extras still show");
    assert!(s.unread.is_empty(), "a refusal is not a read that failed");
    let e = control::change_text(&sp, &*st, "rightrear", "near", true).unwrap_err().to_string();
    assert!(e.contains("did not give a usable value"), "{e}");
}

#[test]
fn a_room_without_rear_surrounds_hides_and_refuses_the_rear_distance() {
    let f = Fake::start();
    with_rears(&f, "1", "1");
    f.set("Layout", &layout(&f.addr, false));
    let sp = f.speaker();
    let s = sp.read().unwrap();
    assert_eq!((s.left_rear, s.right_rear), (None, None), "not even asked");
    let e = control::change_text(&sp, &*store("rear-none"), "leftrear", "far", true).unwrap_err().to_string();
    assert!(e.contains("no surround speakers"), "{e}");
    assert_eq!(f.get("AudioDelayLeftRear"), "1", "nothing written");
}

#[test]
fn a_speaker_that_answers_with_a_number_out_of_range_does_not_get_the_control() {
    let f = Fake::start();
    f.set("AudioDelay", "9");
    f.set("MusicSurroundLevel", "40");
    f.set("SurroundMode", "7");
    let s = f.speaker().read().unwrap();
    assert_eq!((s.audio_delay, s.music_surround, s.music_mode), (None, None, None));
    assert_eq!(s.surrounds_on, Some(true), "the others still show");
    assert!(!s.supports(sonostune::domain::Setting::AudioDelay));
    let e = control::change_text(&f.speaker(), &*store("out-of-range"), "delay", "2", true).unwrap_err().to_string();
    assert!(e.contains("TV delay") && e.contains("Try again"), "{e}");
    assert_eq!(f.get("AudioDelay"), "9", "nothing written");
}

#[test]
fn the_crossover_is_only_for_a_sonos_amp_that_says_a_value_in_range() {
    // a bar that happens to answer SubCrossover is still not an Amp
    let f = Fake::start();
    f.set("SubCrossover", "80");
    assert_eq!(f.speaker().read().unwrap().crossover, None);
    // an Amp
    let amp = Fake::start();
    amp.set("Model", "Sonos Amp");
    amp.set("SubCrossover", "80");
    let (sp, st) = (amp.speaker(), store("amp"));
    assert_eq!(sp.read().unwrap().crossover, Some(80));
    set(&sp, &st, "crossover", "95");
    assert_eq!(amp.get("SubCrossover"), "95");
    assert_eq!(sp.read().unwrap().crossover, Some(95));
    // an Amp that says something SoCo says is not possible
    amp.set("SubCrossover", "300");
    assert_eq!(amp.speaker().read().unwrap().crossover, None);
    // an Amp without the setting
    let bare = Fake::start();
    bare.set("Model", "Sonos Amp");
    assert_eq!(bare.speaker().read().unwrap().crossover, None);
}

fn battery_page(level: &str, power: &str) -> String {
    format!("<?xml version=\"1.0\" ?>\n<ZPSupportInfo><LocalBatteryStatus>\n<Data name=\"Health\">GREEN</Data>\n<Data name=\"Level\">{level}</Data>\n<Data name=\"Temperature\">NORMAL</Data>\n<Data name=\"PowerSource\">{power}</Data>\n</LocalBatteryStatus></ZPSupportInfo>")
}

#[test]
fn a_move_shows_its_battery_and_whether_it_charges() {
    use sonostune::domain::battery::{Battery, Power, Reading};
    let f = Fake::start();
    f.set("Model", "Sonos Move");
    f.set("Battery", &battery_page("64", "BATTERY"));
    let sp = f.speaker();
    assert_eq!(sp.read().unwrap().battery, Reading::Level(Battery { percent: 64, power: Power::OnBattery }));
    assert_eq!(sp.battery(), Reading::Level(Battery { percent: 64, power: Power::OnBattery }));
    // on its charging base (a new speaker object: the answer is kept for half a minute)
    f.set("Battery", &battery_page("65", "SONOS_CHARGING_RING"));
    assert_eq!(f.speaker().read().unwrap().battery, Reading::Level(Battery { percent: 65, power: Power::Charging }));
}

#[test]
fn a_speaker_without_a_battery_shows_nothing_and_is_never_asked() {
    use sonostune::domain::battery::Reading;
    // an Arc Ultra: the model says so, and the status page is not even asked
    let f = Fake::start();
    f.set("Model", "Sonos Arc Ultra");
    f.set("BatteryGets", "0");
    let sp = f.speaker();
    for _ in 0..3 {
        assert_eq!(sp.read().unwrap().battery, Reading::Absent);
    }
    assert_eq!(sp.battery(), Reading::Absent);
    assert_eq!(f.get("BatteryGets"), "0", "a model that has no battery costs no extra call");
    // a Roam that answers with the empty page of a speaker without a battery is not a fault either
    let roam = Fake::start();
    roam.set("Model", "Sonos Roam");
    assert_eq!(roam.speaker().read().unwrap().battery, Reading::Absent);
}

#[test]
fn an_answer_that_cannot_be_read_is_unreadable_not_a_failed_read_and_not_a_wrong_number() {
    use sonostune::domain::battery::Reading;
    for bad in [battery_page("101", "BATTERY"), battery_page("-5", "BATTERY"), battery_page("full", "BATTERY"), "<html>oops</html>".to_string(), String::new()] {
        let f = Fake::start();
        f.set("Model", "Sonos Roam 2");
        f.set("Battery", &bad);
        let st = f.speaker().read().expect("an odd battery answer never fails the read");
        assert_eq!(st.battery, Reading::Unreadable, "{bad:?}");
        assert_eq!(st.volume, f.speaker().read().unwrap().volume, "the rest is still read");
    }
    // a speaker that turns the page away (an old software version, a Move that is waking up)
    let f = Fake::start();
    f.set("Model", "Sonos Move");
    f.set("BatteryCode", "404");
    assert_eq!(f.speaker().read().unwrap().battery, Reading::Unreadable);
}

#[test]
fn a_battery_answer_is_kept_for_a_while_so_a_window_that_polls_does_not_ask_every_time() {
    let f = Fake::start();
    f.set("Model", "Sonos Move 2");
    f.set("Battery", &battery_page("50", "BATTERY"));
    f.set("BatteryGets", "0");
    let sp = f.speaker();
    for _ in 0..4 {
        sp.read().unwrap();
    }
    assert_eq!(f.get("BatteryGets"), "1");
}

#[test]
fn a_kept_battery_answer_expires_and_the_next_read_asks_again() {
    let f = Fake::start();
    f.set("Model", "Sonos Move 2");
    f.set("Battery", &battery_page("50", "BATTERY"));
    f.set("BatteryGets", "0");
    let sp = UpnpSpeaker::new(f.player()).with_battery_age(Duration::from_millis(1500));
    assert_eq!(sp.read().unwrap().battery.battery().map(|b| b.percent), Some(50));
    f.set("Battery", &battery_page("45", "BATTERY"));
    assert_eq!(sp.read().unwrap().battery.battery().map(|b| b.percent), Some(50), "still the kept answer");
    std::thread::sleep(Duration::from_millis(1700));
    assert_eq!(sp.read().unwrap().battery.battery().map(|b| b.percent), Some(45), "a new answer after the time is up");
    assert_eq!(f.get("BatteryGets"), "2");
}

#[test]
fn a_description_that_fails_is_not_asked_for_again_on_every_read() {
    let f = Fake::start();
    f.set("Model", "Sonos Amp");
    f.set("SubCrossover", "80");
    let sp = f.speaker();
    f.set("DescGets", "0");
    f.set("DescFail", "1");
    for _ in 0..3 {
        let s = sp.read().expect("a description that fails does not fail the read");
        assert_eq!(s.crossover, None, "not known to be an Amp, so no crossover");
    }
    assert_eq!(f.get("DescGets"), "1", "one try, then left alone for the window");
    // a speaker that answers is asked once and the answer is kept for good
    let ok = Fake::start();
    ok.set("Model", "Sonos Amp");
    ok.set("SubCrossover", "80");
    let sp = ok.speaker();
    ok.set("DescGets", "0");
    for _ in 0..3 {
        assert_eq!(sp.read().unwrap().crossover, Some(80));
    }
    assert_eq!(ok.get("DescGets"), "1");
}

#[test]
fn trueplay_reads_off_and_not_tuned() {
    let f = Fake::start();
    f.set("RoomCalibrationEnabled", "0");
    assert_eq!(f.speaker().read().unwrap().trueplay, Trueplay::Off);
    f.set("RoomCalibrationAvailable", "0");
    assert_eq!(f.speaker().read().unwrap().trueplay, Trueplay::NotTuned);
}

#[test]
fn a_failed_read_of_trueplay_the_light_or_the_lock_is_told_apart_from_a_speaker_that_does_not_have_it() {
    let f = Fake::start();
    f.set("RoomCalibrationAvailable", "0");
    let st = f.speaker().read().unwrap();
    assert_eq!((st.trueplay, st.unread.clone()), (Trueplay::NotTuned, vec![]), "it answered: never tuned");
    for (call, setting) in [("GetRoomCalibrationStatus", Setting::Trueplay), ("GetLEDState", Setting::Light), ("GetButtonLockState", Setting::Lock)] {
        let f = Fake::start();
        f.set(&format!("fail:{call}"), "1");
        let st = f.speaker().read().unwrap();
        assert_eq!(st.unread, vec![setting], "{call}");
        assert_eq!(st.value(setting), None, "{call}");
    }
}

#[test]
fn changes_land_and_out_of_range_numbers_are_pulled_in() {
    let f = Fake::start();
    let (sp, st) = (f.speaker(), store("set"));
    set(&sp, &st, "sub", "7");
    assert_eq!(f.get("SubGain"), "7");
    set(&sp, &st, "sub", "99");
    assert_eq!(f.get("SubGain"), "15", "sub stops at +15");
    set(&sp, &st, "volume", "150");
    assert_eq!(f.get("Volume"), "100", "volume stops at 100");
    set(&sp, &st, "bass", "-4");
    assert_eq!(f.get("Bass"), "-4");
    set(&sp, &st, "height", "-3");
    assert_eq!(f.get("HeightChannelLevel"), "-3");
    set(&sp, &st, "loudness", "off");
    assert_eq!(f.get("Loudness"), "0");
    set(&sp, &st, "night", "on");
    assert_eq!(f.get("NightMode"), "1");
    set(&sp, &st, "speech", "high");
    assert_eq!((f.get("SpeechEnhanceEnabled").as_str(), f.get("DialogLevel").as_str()), ("1", "3"));
    set(&sp, &st, "speech", "off");
    assert_eq!(f.get("SpeechEnhanceEnabled"), "0");
    set(&sp, &st, "trueplay", "off");
    assert_eq!(f.get("RoomCalibrationEnabled"), "0");
    set(&sp, &st, "light", "on");
    assert_eq!(f.get("LEDState"), "On");
    set(&sp, &st, "lock", "on");
    assert_eq!(f.get("ButtonLockState"), "On");
}

#[test]
fn refusals_explain_themselves() {
    let f = Fake::start();
    let (sp, st) = (f.speaker(), store("refuse"));
    f.set("RoomCalibrationAvailable", "0");
    let e = control::change_text(&sp, &*st, "trueplay", "on", false).unwrap_err().to_string();
    assert!(e.contains("Trueplay") && e.contains("800"), "{e}");
    let e = control::change_text(&sp, &*st, "speech", "loud", false).unwrap_err().to_string();
    assert!(e.contains("off | low"), "{e}");
}

#[test]
fn undo_puts_the_whole_previous_sound_back() {
    let f = Fake::start();
    let (sp, st) = (f.speaker(), store("undo"));
    control::change_text(&sp, &*st, "sub", "9", true).unwrap();
    assert_eq!(f.get("SubGain"), "9");
    control::undo(&sp, &*st).unwrap();
    assert_eq!(f.get("SubGain"), "4");
    assert_eq!(f.get("Bass"), "1");
    assert_eq!(f.get("HeightChannelLevel"), "2");
    assert_eq!(f.get("RoomCalibrationEnabled"), "1");
    assert_eq!(f.get("Volume"), "12");
}

#[test]
fn undo_puts_the_speech_level_back_when_speech_is_off_and_never_switches_speech_on() {
    let f = Fake::start();
    let (sp, st) = (f.speaker(), store("undo-speech-level"));
    f.set("DialogLevel", "4");
    assert_eq!(sp.read().unwrap().speech.kept_level(), Some(4));
    control::apply_profile(&sp, &*st, "late").unwrap();
    assert_eq!((f.get("SpeechEnhanceEnabled").as_str(), f.get("DialogLevel").as_str()), ("1", "3"));
    f.set("history:speech", "");
    control::undo(&sp, &*st).unwrap();
    assert_eq!((f.get("SpeechEnhanceEnabled").as_str(), f.get("DialogLevel").as_str()), ("0", "4"), "off, at the level from before");
    assert_eq!(f.get("history:speech"), "SpeechEnhanceEnabled=0;DialogLevel=4;", "off first, then the level, never on");
    // and a profile that says off leaves the level where it is
    control::apply_profile(&sp, &*st, "film").unwrap();
    assert_eq!((f.get("SpeechEnhanceEnabled").as_str(), f.get("DialogLevel").as_str()), ("0", "4"));
}

#[test]
fn a_speaker_without_a_dialog_level_keeps_working_as_before() {
    let f = Fake::start();
    let (sp, st) = (f.speaker(), store("undo-no-dialog"));
    f.store.lock().unwrap().remove("DialogLevel");
    let speech = sp.read().unwrap().speech;
    assert_eq!((speech, speech.kept_level()), (Speech::Off, None));
    control::change_text(&sp, &*st, "speech", "high", true).unwrap_err();
    control::apply_profile(&sp, &*st, "film").unwrap();
    assert_eq!(f.get("SpeechEnhanceEnabled"), "0", "switching off writes only the switch");
    assert!(sp.read().unwrap().speech.kept_level().is_none());
}

#[test]
fn profiles_built_in_and_saved() {
    let f = Fake::start();
    let (sp, st) = (f.speaker(), store("profiles"));
    control::apply_profile(&sp, &*st, "party").unwrap();
    assert_eq!(f.get("SubGain"), "9");
    assert_eq!(f.get("Bass"), "3");
    control::undo(&sp, &*st).unwrap();
    assert_eq!(f.get("SubGain"), "4", "a profile is undoable too");

    f.set("SubGain", "-2");
    f.set("Treble", "3");
    control::save_profile(&sp, &*st, "test saved").unwrap();
    f.set("SubGain", "0");
    f.set("Treble", "0");
    control::apply_profile(&sp, &*st, "test saved").unwrap();
    assert_eq!(f.get("SubGain"), "-2");
    assert_eq!(f.get("Treble"), "3");
    assert!(control::profiles(&*st).contains(&("test saved".to_string(), true)));
    assert!(control::apply_profile(&sp, &*st, "does-not-exist").is_err());
}

#[test]
fn switching_to_the_tv_and_reading_the_source_back() {
    let f = Fake::start();
    let sp = f.speaker();
    f.set("MediaURI", "x-rincon-queue:RINCON_FAKE01400#0");
    control::select_tv(&sp).unwrap();
    assert_eq!(f.get("MediaURI"), "x-sonos-htastream:RINCON_FAKE01400:spdif");
    assert_eq!(f.get("TransportState"), "PLAYING");
    assert_eq!(sp.media().unwrap().uri, sp.player().tv_uri());
}

#[test]
fn a_dead_address_fails_fast_instead_of_hanging() {
    // no other test takes the freed port while this one uses it: a fake that listens there would answer (or never answer)
    let _no_other_binds = BINDING.lock().unwrap_or_else(|e| e.into_inner());
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap().to_string();
    drop(l);
    let t = std::time::Instant::now();
    let e = UpnpNetwork.resolve(&addr).unwrap_err();
    // the connection was refused (or gave up at the connect limit): not a slow answer that ran into the total limit
    assert!(e.downcast_ref::<sonostune::app::ports::Unreachable>().is_some(), "{e}");
    assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
}

#[test]
fn a_setting_that_cannot_be_read_fails_the_read_instead_of_reading_zero() {
    let f = Fake::start();
    f.set("fail:GetBass", "1");
    let e = f.speaker().read().unwrap_err().to_string();
    assert!(e.contains("GetBass"), "the failing read names itself: {e}");
}

#[test]
fn a_setting_the_speaker_does_not_have_reads_as_absent() {
    let f = Fake::start();
    f.unset("HeightChannelLevel"); // GetEQ now faults 402, like a speaker without up-firing drivers
    let st = f.speaker().read().expect("a missing setting is not a failed read");
    assert_eq!(st.height, 0);
    assert!(!st.caps.height);
    assert_eq!(st.sub, 4);
}

#[test]
fn a_flaky_read_never_turns_into_an_undo_full_of_zeros() {
    let f = Fake::start();
    let (sp, st) = (f.speaker(), store("flaky"));
    control::change_text(&sp, &*st, "sub", "9", true).unwrap(); // good undo step: sub 4, bass 1
    f.set("fail:GetBass", "1");
    control::change_text(&sp, &*st, "sub", "7", true).unwrap(); // can't read bass: no undo step is better than a wrong one
    f.unset("fail:GetBass");
    let e = control::undo(&sp, &*st).unwrap_err().to_string();
    assert!(e.contains("nothing to undo"), "{e}");
    assert_eq!(f.get("SubGain"), "7", "nothing was written");
    assert_eq!(f.get("Bass"), "1", "undo must not write a bass of 0 it never read");
}

#[test]
fn garbage_numbers_are_refused_not_read_as_zero() {
    let f = Fake::start();
    let (sp, st) = (f.speaker(), store("garbage"));
    let e = control::change_text(&sp, &*st, "volume", "loud", false).unwrap_err().to_string();
    assert!(e.contains("number"), "{e}");
    assert_eq!(f.get("Volume"), "12", "a typo must not mute the room");
    assert!(control::change_text(&sp, &*st, "sub", "lots", false).is_err());
    assert_eq!(f.get("SubGain"), "4");
}

/// Put the fake on a Spotify track in its queue, 1:23 into 4:56.
fn spotify_playing(fake: &Fake) {
    fake.set("MediaURI", "x-rincon-queue:RINCON_FAKE01400#0");
    fake.set("TrackURI", "x-sonos-spotify:spotify%3atrack%3a1?sid=9");
    fake.set("TrackMeta", "<DIDL-Lite><item><dc:title>Tom &amp; Jerry</dc:title><dc:creator>The Band</dc:creator><upnp:album>Cartoons</upnp:album><upnp:albumArtURI>/getaa?s=1&u=x-sonos-spotify%3aspotify%3atrack%3a1</upnp:albumArtURI></item></DIDL-Lite>");
    fake.set("RelTime", "0:01:23");
    fake.set("TrackDuration", "0:04:56");
}

#[test]
fn now_playing_reads_the_track_its_source_and_its_art() {
    let fake = Fake::start();
    let sp = fake.speaker();
    let tv = playback::now(&sp, None).unwrap();
    assert_eq!(tv.source, Source::Tv);
    assert_eq!((tv.title.as_str(), tv.position, tv.duration, tv.art), ("", None, None, None));
    assert_eq!(tv.controls, Controls::default());

    spotify_playing(&fake);
    let n = playback::now(&sp, None).unwrap();
    assert_eq!(n.source, Source::Spotify);
    assert_eq!((n.title.as_str(), n.artist.as_str(), n.album.as_str()), ("Tom & Jerry", "The Band", "Cartoons"));
    assert_eq!(n.state, Play::Playing);
    assert_eq!((n.position, n.duration), (Some(Duration::from_secs(83)), Some(Duration::from_secs(296))));
    // the art is a path on the speaker: it is resolved against the speaker's own address, port included
    assert_eq!(n.art, Some(format!("http://{}/getaa?s=1&u=x-sonos-spotify%3aspotify%3atrack%3a1", fake.addr)));
    assert!(n.controls.pause && n.controls.next && n.controls.previous && n.controls.seek);
}

#[test]
fn playing_from_the_spotify_app_is_spotify_and_its_art_comes_from_the_speaker() {
    let fake = Fake::start();
    let sp = fake.speaker();
    // the shape the Spotify app gives: a vli address, and art named on the internet
    fake.set("MediaURI", "x-sonos-vli:RINCON_FAKE01400:2,spotify:6f3a9c");
    fake.set("TrackURI", "x-sonos-vli:RINCON_FAKE01400:2,spotify:6f3a9c");
    fake.set("TrackMeta", "<DIDL-Lite><item><dc:title>Song</dc:title><dc:creator>The Band</dc:creator><upnp:albumArtURI>https://i.scdn.co/image/ab67616d</upnp:albumArtURI></item></DIDL-Lite>");
    let n = playback::now(&sp, None).unwrap();
    assert_eq!(n.source, Source::Spotify);
    assert_eq!(n.source.word(), "Spotify");
    assert_eq!(n.art, Some(format!("http://{}/getaa?s=1&u=x-sonos-vli%3ARINCON_FAKE01400%3A2%2Cspotify%3A6f3a9c", fake.addr)));
}

#[test]
fn the_art_request_keeps_the_account_serial_but_nothing_shown_does() {
    use sonostune::ui::json;
    let fake = Fake::start();
    let sp = fake.speaker();
    fake.set("MediaURI", "x-rincon-queue:RINCON_FAKE01400#0");
    fake.set("TrackURI", "x-sonos-spotify:spotify%3atrack%3a1?sid=9&flags=8232&sn=SECRET1");
    fake.set("TrackMeta", "<DIDL-Lite><item><dc:title>Song</dc:title></item></DIDL-Lite>");
    let n = playback::now(&sp, None).unwrap();
    assert!(n.art.as_deref().unwrap().contains("sn%3DSECRET1"), "the speaker is asked with the full address");
    let out = json::now(sp.player(), &n);
    assert!(!out.contains("SECRET1"), "{out}");
}

/// Put the fake on a radio station that says what it plays now.
fn radio_playing(fake: &Fake, now: &str) {
    fake.set("MediaURI", "x-sonosapi-stream:s6534?sid=254&flags=8224&sn=SECRET-ACCOUNT");
    fake.set("TrackURI", "x-sonosapi-stream:s6534?sid=254&flags=8224&sn=SECRET-ACCOUNT");
    fake.set("TrackMeta", &format!("<DIDL-Lite><item><dc:title>Radio 2</dc:title><r:streamContent>{now}</r:streamContent></item></DIDL-Lite>"));
}

#[test]
fn the_history_keeps_songs_from_a_queue_and_from_a_radio_station_and_stops_when_turned_off() {
    use sonostune::app::history::{self, Recorder};
    use sonostune::app::ports::Store;
    use sonostune::domain::history::Heard;
    let fake = Fake::start();
    let (sp, st) = (fake.speaker(), store("history"));
    let mut recorder = Recorder::new();
    let mut hear = |at: u64| {
        let n = playback::now(&sp, None).unwrap();
        recorder.observe(&st.0 as &dyn Store, "Fake Room", &Heard::of(&n), at).unwrap()
    };
    assert!(!hear(1), "off until it is turned on");
    st.set_history_enabled(true).unwrap();
    assert!(!hear(2), "the TV is not a song");
    spotify_playing(&fake);
    assert!(hear(10));
    assert!(!hear(11), "the same song again is not a new line");
    radio_playing(&fake, "Miles - So What");
    assert!(hear(20));
    radio_playing(&fake, "Coltrane - Naima");
    assert!(hear(30));
    st.set_history_enabled(false).unwrap();
    radio_playing(&fake, "Monk - Round Midnight");
    assert!(!hear(40), "switched off: nothing is written");
    st.set_history_enabled(true).unwrap();
    radio_playing(&fake, "Monk - Round Midnight");
    assert!(hear(50), "and on again");
    let found = history::find(&st.0, "", 0).unwrap();
    let rows: Vec<(u64, &str, &str, &str, &str)> = found.entries.iter().rev().map(|e| (e.at, e.source.as_str(), e.title.as_str(), e.artist.as_str(), e.album.as_str())).collect();
    assert_eq!(
        rows,
        [
            (10, "spotify", "Tom & Jerry", "The Band", "Cartoons"),
            (20, "radio", "So What", "Miles", "Radio 2"),
            (30, "radio", "Naima", "Coltrane", "Radio 2"),
            (50, "radio", "Round Midnight", "Monk", "Radio 2")
        ]
    );
    assert_eq!(found.entries.iter().map(|e| e.room.as_str()).collect::<Vec<_>>(), ["Fake Room"; 4]);
    assert_eq!(history::find(&st.0, "naima", 0).unwrap().entries.len(), 1);
    let file = std::fs::read_to_string(st.1.join("history.txt")).unwrap();
    assert!(!file.contains("SECRET") && !file.contains("x-sonos") && !file.contains("sid="), "no address in the file: {file}");
    assert!(history::clear(&st.0).unwrap().contains('4'));
    assert!(history::find(&st.0, "", 0).unwrap().entries.is_empty());
}

#[test]
fn a_file_from_sonostune_reads_as_a_file() {
    let fake = Fake::start();
    fake.set("MediaURI", "http://192.0.2.9:5000/song.flac");
    fake.set("TrackURI", "http://192.0.2.9:5000/song.flac");
    let sp = fake.speaker();
    assert_eq!(playback::now(&sp, None).unwrap().source, Source::Stream);
    assert_eq!(playback::now(&sp, Some("http://192.0.2.9:5000/")).unwrap().source, Source::File);
}

#[test]
fn every_button_reaches_the_speaker() {
    let fake = Fake::start();
    spotify_playing(&fake);
    let sp = fake.speaker();
    playback::act(&sp, None, Action::Pause).unwrap();
    assert_eq!(fake.get("TransportState"), "PAUSED_PLAYBACK");
    assert_eq!(playback::now(&sp, None).unwrap().state, Play::Paused);
    playback::act(&sp, None, Action::Resume).unwrap();
    assert_eq!(fake.get("TransportState"), "PLAYING");
    playback::act(&sp, None, Action::Next).unwrap();
    assert_eq!(fake.get("Pressed"), "next");
    playback::act(&sp, None, Action::Previous).unwrap();
    assert_eq!(fake.get("Pressed"), "previous");
    playback::act(&sp, None, Action::Seek(Duration::from_secs(95))).unwrap();
    assert_eq!(fake.get("Pressed"), "seek 0:01:35", "the speaker is asked in H:MM:SS");
    assert_eq!(playback::now(&sp, None).unwrap().position, Some(Duration::from_secs(95)));
}

#[test]
fn a_button_the_source_lacks_is_refused_before_the_speaker_hears_of_it() {
    let fake = Fake::start();
    let sp = fake.speaker();
    let e = playback::act(&sp, None, Action::Next).unwrap_err().to_string();
    assert_eq!(e, "The TV input has no next track.");
    assert_eq!(fake.get("Pressed"), "");
    assert_eq!(fake.get("TransportState"), "PLAYING");
    let e = playback::act(&sp, None, Action::Pause).unwrap_err().to_string();
    assert!(e.starts_with("The TV input"), "{e}");
    assert_eq!(fake.get("TransportState"), "PLAYING", "the TV was not paused");
}

#[test]
fn a_refusal_from_the_speaker_itself_says_what_to_do() {
    // the sonostune side thinks it can, the speaker disagrees (UPnP 701)
    let fake = Fake::start();
    let sp = fake.speaker();
    let e = sp.next().unwrap_err().to_string();
    assert!(e.contains("Sonos app"), "{e}");
    assert!(!e.contains("701"), "{e}");
}

#[test]
fn a_speaker_that_says_no_for_another_reason_is_never_quoted_raw() {
    let fake = Fake::start();
    spotify_playing(&fake);
    fake.set("fail:Pause", "1");
    let e = playback::act(&fake.speaker(), None, Action::Pause).unwrap_err().to_string();
    assert_eq!(e, "The speaker said no to that button right now. Check the Sonos app, then try again.");
    assert_eq!(fake.get("TransportState"), "PLAYING");
}

#[test]
fn resume_is_put_in_plain_words_but_play_is_left_alone() {
    let fake = Fake::start();
    spotify_playing(&fake);
    let sp = fake.speaker();
    playback::act(&sp, None, Action::Pause).unwrap();
    // the speaker refuses with a UPnP 701 (the fake's own errorCode path)
    fake.set("refuse:Play", "1");
    let e = playback::act(&sp, None, Action::Resume).unwrap_err().to_string();
    assert_eq!(e, "The speaker can't do that with what's playing right now. Check the Sonos app, then try again.");
    // an HTTP 500 with no UPnP code
    fake.unset("refuse:Play");
    fake.set("fail:Play", "1");
    let e = playback::act(&sp, None, Action::Resume).unwrap_err().to_string();
    assert_eq!(e, "The speaker said no to that button right now. Check the Sonos app, then try again.");
    // play() itself, used by play_url and the measurement, keeps its raw error
    let raw = sp.play().unwrap_err().to_string();
    assert!(raw.contains("Play failed"), "{raw}");
    assert_eq!(fake.get("TransportState"), "PAUSED_PLAYBACK");
    fake.unset("fail:Play");
    playback::act(&sp, None, Action::Resume).unwrap();
    assert_eq!(fake.get("TransportState"), "PLAYING");
}

#[test]
fn a_failed_read_reaches_the_person_in_plain_words() {
    let fake = Fake::start();
    let sp = fake.speaker();
    fake.set("fail:GetPositionInfo", "1");
    let said = "The speaker couldn't say what it's playing right now. Check the Sonos app, then try again.";
    assert_eq!(playback::now(&sp, None).unwrap_err().to_string(), said);
    assert_eq!(playback::act(&sp, None, Action::Pause).unwrap_err().to_string(), said);
    assert_eq!(fake.get("TransportState"), "PLAYING");
    // nobody home: not an answer, so the Wi-Fi advice
    let gone = UpnpSpeaker::new(Player { address: "127.0.0.1:1".into(), uuid: "X".into(), room: "Gone".into() });
    let e = playback::now(&gone, None).unwrap_err().to_string();
    assert_eq!(e, "Couldn't reach the speaker. Check that it is on and on the same Wi-Fi, then try again.");
}

#[test]
fn a_seek_past_the_end_is_refused_and_a_failed_read_presses_nothing() {
    let fake = Fake::start();
    spotify_playing(&fake);
    let sp = fake.speaker();
    let e = playback::act(&sp, None, Action::Seek(Duration::from_secs(400))).unwrap_err().to_string();
    assert!(e.contains("4:56"), "{e}");
    assert_eq!(fake.get("RelTime"), "0:01:23");
    fake.set("fail:GetMediaInfo", "1");
    assert!(playback::act(&sp, None, Action::Next).is_err());
    assert_eq!(fake.get("Pressed"), "");
}

#[test]
fn status_still_shows_what_is_playing() {
    let fake = Fake::start();
    spotify_playing(&fake);
    assert_eq!(fake.speaker().read().unwrap().now, "The Band · Tom & Jerry");
}

#[test]
fn a_sleep_timer_is_sent_as_hh_mm_ss_read_back_and_cancelled() {
    let fake = Fake::start();
    let sp = fake.speaker();
    assert_eq!(sleep::remaining(&sp).unwrap(), None, "an empty answer means no timer");
    assert_eq!(sleep::status(&sp).unwrap(), "No sleep timer is set.");
    let said = sleep::set(&sp, Some(Duration::from_secs(90 * 60))).unwrap();
    assert_eq!(said, "sleep timer set: Fake Room stops in 1 h 30 min");
    assert_eq!(fake.get("SleepSent"), "01:30:00");
    assert_eq!(sleep::remaining(&sp).unwrap(), Some(Duration::from_secs(5400)));
    // the speaker counts down; what it says is left is what we show
    fake.set("SleepTimer", "00:04:10");
    assert_eq!(sleep::status(&sp).unwrap(), "5 min left on the sleep timer on Fake Room.");
    sleep::set(&sp, None).unwrap();
    assert_eq!(fake.get("SleepSent"), "", "cancelling sends an empty duration");
    assert_eq!(sleep::remaining(&sp).unwrap(), None);
}

#[test]
fn shuffle_repeat_and_crossfade_are_read_and_written_with_the_four_calls() {
    use sonostune::domain::playmode::{Mode, Repeat};
    let fake = Fake::start();
    let sp = fake.speaker();
    let now = sp.play_modes().unwrap();
    assert_eq!((now.mode.clone(), now.crossfade), (Mode::Known { shuffle: false, repeat: Repeat::Off }, false));
    sp.set_play_mode(&Mode::Known { shuffle: true, repeat: Repeat::All }).unwrap();
    assert_eq!(fake.get("PlayModeSent"), "SHUFFLE");
    sp.set_crossfade(true).unwrap();
    assert_eq!(fake.get("CrossfadeMode"), "1");
    let now = sp.play_modes().unwrap();
    assert_eq!((now.mode, now.crossfade), (Mode::Known { shuffle: true, repeat: Repeat::All }, true));
    // a word we do not know is read as it came, and goes back as it came
    fake.set("PlayMode", "TOMORROW");
    let odd = sp.play_modes().unwrap();
    assert_eq!(odd.mode, Mode::Other("TOMORROW".into()));
    sp.set_play_mode(&odd.mode).unwrap();
    assert_eq!(fake.get("PlayModeSent"), "TOMORROW");
}

#[test]
fn a_speaker_without_a_queue_says_712_and_that_is_the_same_clear_message() {
    use sonostune::domain::playmode::{Mode, Repeat};
    let fake = Fake::start();
    let sp = fake.speaker();
    fake.set("refuse:PlayMode", "1");
    let want = "The speaker said no. Shuffle, repeat and crossfade only work while the speaker's own queue plays. Start a playlist or an album from the queue, then try again.";
    assert_eq!(sp.play_modes().unwrap_err().to_string(), want);
    assert_eq!(sp.set_play_mode(&Mode::Known { shuffle: false, repeat: Repeat::One }).unwrap_err().to_string(), want);
    assert_eq!(sp.set_crossfade(true).unwrap_err().to_string(), want);
    // a speaker that can't be reached stays that error, never "no queue"
    let gone = UpnpSpeaker::new(Player { address: "127.0.0.1:1".into(), uuid: "RINCON_X".into(), room: "Gone".into() });
    let said = gone.play_modes().unwrap_err().to_string(); assert!(said.contains("reach"), "{said}");
}

#[test]
fn the_longest_sleep_timer_goes_out_as_23_59_00() {
    let fake = Fake::start();
    sleep::set(&fake.speaker(), Some(sonostune::domain::sleep::MAX)).unwrap();
    assert_eq!(fake.get("SleepSent"), "23:59:00");
}

#[test]
fn a_refused_sleep_timer_says_what_to_do_and_a_failed_read_is_never_a_no_timer() {
    let fake = Fake::start();
    let sp = fake.speaker();
    sleep::set(&sp, Some(Duration::from_secs(600))).unwrap();
    fake.set("refuse:ConfigureSleepTimer", "1");
    let e = sleep::set(&sp, Some(Duration::from_secs(60))).unwrap_err().to_string();
    assert_eq!(e, sleep::refused());
    assert!(sleep::set(&sp, Some(Duration::from_secs(60))).unwrap_err().downcast_ref::<sleep::SleepRefused>().is_some());
    assert_eq!(fake.get("SleepSent"), "00:10:00", "the refused call changed nothing");
    // an HTTP 500 with no UPnP code is a no as well
    fake.unset("refuse:ConfigureSleepTimer");
    fake.set("fail:ConfigureSleepTimer", "1");
    assert_eq!(sleep::set(&sp, None).unwrap_err().to_string(), sleep::refused());
    fake.set("fail:GetRemainingSleepTimerDuration", "1");
    assert_eq!(sleep::remaining(&sp).unwrap_err().to_string(), sleep::cant_say());
    assert_eq!(sleep::status(&sp).unwrap_err().to_string(), sleep::cant_say());
}

#[test]
fn a_dead_speaker_is_not_a_no_for_the_sleep_timer() {
    let sp = UpnpSpeaker::new(Player { address: "127.0.0.1:1".into(), uuid: "RINCON_X".into(), room: "Gone".into() });
    let wifi = "Couldn't reach the speaker. Check that it is on and on the same Wi-Fi, then try again.";
    assert_eq!(sleep::set(&sp, Some(Duration::from_secs(60))).unwrap_err().to_string(), wifi);
    assert_eq!(sleep::remaining(&sp).unwrap_err().to_string(), wifi);
}

/// The fake's room layout with a second room in the same group.
fn grouped_layout(addr: &str) -> String {
    layout(addr, true).replace(
        "</ZoneGroupMember></ZoneGroup>",
        r#"</ZoneGroupMember><ZoneGroupMember UUID="RINCON_KITCHEN" Location="http://192.168.1.60:1400/xml/device_description.xml" ZoneName="Kitchen"/></ZoneGroup>"#,
    )
}

#[test]
fn a_room_grouped_with_another_says_so() {
    let f = Fake::start();
    let sp = f.speaker();
    assert!(sp.read().unwrap().grouped_with.is_empty());
    assert!(sp.grouped_with().unwrap().is_empty());
    f.set("Layout", &grouped_layout(&f.addr));
    // the fresh question sees it at once, even though read() may trust a recent layout
    assert_eq!(sp.grouped_with().unwrap(), ["Kitchen"]);
    assert_eq!(f.speaker().read().unwrap().grouped_with, ["Kitchen"]);
    f.set("Layout", &layout(&f.addr, false));
    assert!(sp.grouped_with().unwrap().is_empty(), "ungrouped again");
}

#[test]
fn a_layout_that_could_not_be_read_is_not_a_room_on_its_own() {
    let f = Fake::start();
    let alone = f.speaker();
    let st = alone.read().unwrap();
    assert!(st.grouped_with.is_empty() && !st.layout_unread, "alone is an answer");
    f.set("Layout", &grouped_layout(&f.addr));
    let st = f.speaker().read().unwrap();
    assert!(st.grouped_with == ["Kitchen"] && !st.layout_unread);
    // the layout fails now: empty, and marked as not read
    f.set("fail:GetZoneGroupState", "1");
    let st = f.speaker().read().unwrap();
    assert!(st.grouped_with.is_empty() && st.layout_unread, "not read is not alone");
    f.set("fail:GetZoneGroupState", "");
    f.set("Layout", "<ZoneGroupState><ZoneGroups></ZoneGroups></ZoneGroupState>");
    assert!(f.speaker().read().unwrap().layout_unread, "a layout that does not list the speaker says nothing either");
}

#[test]
fn a_layout_that_does_not_list_the_speaker_is_not_an_answer() {
    let f = Fake::start();
    let sp = f.speaker();
    f.set("Layout", "<ZoneGroupState><ZoneGroups></ZoneGroups></ZoneGroupState>");
    assert!(sp.grouped_with().is_err());
    f.set("Layout", &layout(&f.addr, true));
    f.set("fail:GetZoneGroupState", "1");
    assert!(sp.grouped_with().is_err());
}

#[test]
fn a_layout_that_failed_to_read_is_asked_again_at_once_and_not_trusted_for_30_seconds() {
    let f = Fake::start();
    f.set("Layout", &layout(&f.addr, false));
    let sp = f.speaker();
    f.set("fail:GetZoneGroupState", "1");
    // no layout: a setting that answers still counts, so a put-back never skips one
    let blind = sp.read().unwrap();
    assert!(blind.caps.sub && blind.caps.surrounds, "the fallback stays");
    f.unset("fail:GetZoneGroupState");
    let seen = sp.read().unwrap();
    assert!(!seen.caps.sub && !seen.caps.surrounds, "the failed read was not kept as an answer");
}

#[test]
fn the_sub_and_surround_levels_go_back_when_the_layout_cannot_be_read_at_put_back() {
    let f = Fake::start();
    let sp = f.speaker();
    let before = sp.read().unwrap();
    let (sub, surround) = (before.sub, before.surround);
    f.set("SubGain", "-3");
    f.set("SurroundLevel", "5");
    f.set("fail:GetZoneGroupState", "1");
    let now = sp.read().unwrap();
    for (setting, value) in [(Setting::Sub, sub), (Setting::Surround, surround)] {
        assert!(now.supports(setting), "{setting:?} is still offered when the layout is unreadable");
        sp.write(setting, Value::Level(value)).unwrap();
    }
    assert_eq!((f.get("SubGain"), f.get("SurroundLevel")), (sub.to_string(), surround.to_string()));
}

/// Fake Room alone, and Kitchen leading a group with Den.
fn two_groups(addr: &str) -> String {
    layout(addr, true).replace(
        "</ZoneGroups>",
        r#"<ZoneGroup Coordinator="RINCON_KITCHEN" ID="RINCON_KITCHEN:1"><ZoneGroupMember UUID="RINCON_KITCHEN" Location="http://192.168.1.60:1400/xml/device_description.xml" ZoneName="Kitchen"/><ZoneGroupMember UUID="RINCON_DEN" Location="http://192.168.1.61:1400/xml/device_description.xml" ZoneName="Den"/></ZoneGroup></ZoneGroups>"#,
    )
}

/// Everyone in one group, led by Kitchen.
fn all_together(addr: &str) -> String {
    format!(
        r#"<ZoneGroupState><ZoneGroups><ZoneGroup Coordinator="RINCON_KITCHEN" ID="RINCON_KITCHEN:1"><ZoneGroupMember UUID="RINCON_KITCHEN" Location="http://192.168.1.60:1400/xml/device_description.xml" ZoneName="Kitchen"/><ZoneGroupMember UUID="RINCON_DEN" Location="http://192.168.1.61:1400/xml/device_description.xml" ZoneName="Den"/><ZoneGroupMember UUID="RINCON_FAKE01400" Location="http://{addr}/xml/device_description.xml" ZoneName="Fake Room"/></ZoneGroup></ZoneGroups></ZoneGroupState>"#
    )
}

fn rooms_of(f: &Fake) -> Vec<Player> {
    sonostune::adapters::upnp::discovery::rooms(&f.addr).unwrap()
}

#[test]
fn joining_a_member_sends_the_coordinators_uuid_to_the_room_that_joins() {
    let f = Fake::start();
    f.set("Layout", &two_groups(&f.addr));
    f.set("after:join", &all_together(&f.addr));
    let sp = f.speaker();
    assert_eq!(sonostune::app::grouping::group(&sp, &rooms_of(&f), "den").unwrap(), format!("Fake Room now plays together with Kitchen and Den. {}", sonostune::app::grouping::tv_gone("Fake Room"))); // the fake idles on the TV
    let body = f.get("body:SetAVTransportURI");
    assert!(body.contains("<CurrentURI>x-rincon:RINCON_KITCHEN</CurrentURI>"), "Den is led by Kitchen: {body}");
    assert!(body.contains("<CurrentURIMetaData></CurrentURIMetaData>") && body.contains("<InstanceID>0</InstanceID>"), "{body}");
    // the group is read fresh, not from the layout cached by an earlier read
    assert_eq!(sp.read().unwrap().grouped_with, ["Kitchen", "Den"]);
}

#[test]
fn leaving_sends_become_coordinator_and_reads_the_new_layout() {
    let f = Fake::start();
    f.set("Layout", &all_together(&f.addr));
    f.set("after:leave", &two_groups(&f.addr));
    let sp = f.speaker();
    assert_eq!(sp.read().unwrap().grouped_with, ["Kitchen", "Den"], "fills the layout cache");
    assert_eq!(sonostune::app::grouping::ungroup(&sp).unwrap(), "Fake Room now plays on its own.");
    assert!(f.get("body:BecomeCoordinatorOfStandaloneGroup").contains("<InstanceID>0</InstanceID>"));
    assert!(sp.read().unwrap().grouped_with.is_empty(), "the cached layout was dropped");
}

#[test]
fn handing_over_the_lead_asks_the_leader_and_leaves_it_out_of_the_group() {
    use sonostune::app::ports::Speaker;
    let f = Fake::start();
    let sp = f.speaker();
    let me = sp.player().clone();
    sp.hand_over(&me, "RINCON_A&B<c>").unwrap();
    let body = f.get("body:DelegateGroupCoordinationTo");
    assert!(body.contains("<NewCoordinator>RINCON_A&amp;B&lt;c&gt;</NewCoordinator>"), "{body}");
    assert!(body.contains("<RejoinGroup>0</RejoinGroup>"), "the old leader leaves: {body}");
    f.set("fail:DelegateGroupCoordinationTo", "1");
    assert!(sp.hand_over(&me, "RINCON_K").is_err());
}

#[test]
fn a_room_that_is_alone_sends_nothing() {
    let f = Fake::start();
    let sp = f.speaker();
    assert!(sonostune::app::grouping::ungroup(&sp).unwrap().contains("Nothing changed"));
    assert_eq!(f.get("body:BecomeCoordinatorOfStandaloneGroup"), "");
    f.set("Layout", &two_groups(&f.addr));
    assert!(sonostune::app::grouping::group(&sp, &rooms_of(&f), "Garage").unwrap_err().to_string().contains("Rooms: Kitchen, Den"));
    assert_eq!(f.get("body:SetAVTransportURI"), "");
}

#[test]
fn what_we_send_in_a_join_is_escaped() {
    let f = Fake::start();
    f.speaker().join("RINCON_A&B<c>").unwrap();
    let body = f.get("body:SetAVTransportURI");
    assert!(body.contains("x-rincon:RINCON_A&amp;B&lt;c&gt;"), "{body}");
}

#[test]
fn a_refused_join_or_leave_is_an_error() {
    let f = Fake::start();
    let sp = f.speaker();
    f.set("fail:SetAVTransportURI", "1");
    f.set("fail:BecomeCoordinatorOfStandaloneGroup", "1");
    assert!(sp.join("RINCON_KITCHEN").is_err());
    assert!(sp.leave().is_err());
}

#[cfg(feature = "measure")]
mod measuring {
    use super::*;
    use std::path::Path;
    use std::sync::atomic::AtomicBool;

    use sonostune::app::measure::measure;
    use sonostune::app::ports::{MediaHost, Microphone, Served};
    use sonostune::domain::measurement::Opts;

    /// Nothing may be served, recorded or saved when a measurement is refused.
    struct Never;
    impl MediaHost for Never {
        fn serve_file(&self, _: &Path, _: &str) -> sonostune::R<Box<dyn Served>> {
            panic!("nothing should be served")
        }
        fn serve_bytes(&self, _: &str, _: Vec<u8>, _: &str) -> sonostune::R<Box<dyn Served>> {
            panic!("nothing should be served")
        }
        fn serve_list(&self, _: &[PathBuf], _: &str) -> sonostune::R<Box<dyn sonostune::app::ports::ServedList>> {
            panic!("nothing should be served")
        }
        fn url_prefix(&self, _: &str) -> Option<String> {
            None
        }
    }

    fn try_measure(sp: &UpnpSpeaker, force: bool) -> String {
        let mut no_mic = || -> sonostune::R<Box<dyn Microphone>> { panic!("the microphone should stay closed") };
        let o = Opts { secs: 3.0, pairs: 2, force, ..Opts::default() };
        static RUN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let st = store(&format!("refused-{}", RUN.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
        let said = measure(sp, &Never, &*st, &mut no_mic, &o, &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string();
        let dir = st.dir().unwrap();
        assert!(!dir.join("notes").exists() && !dir.join("curves").exists(), "a refused measurement keeps no note and saves nothing");
        said
    }

    #[test]
    fn a_grouped_room_is_refused_and_the_speaker_is_left_alone() {
        let f = Fake::start();
        f.set("Layout", &grouped_layout(&f.addr));
        let before = f.store.lock().unwrap().clone();
        for force in [false, true] {
            let e = try_measure(&f.speaker(), force);
            assert_eq!(e, "Fake Room is grouped with Kitchen. Add --ungroup to take it out of the group for the measurement and put it back after, or run sonostune ungroup first. Then try again.");
        }
        assert_eq!(*f.store.lock().unwrap(), before, "no volume, Trueplay, source or play state was touched");
    }

    #[test]
    fn a_group_formed_after_the_last_read_is_still_caught() {
        let f = Fake::start();
        let sp = f.speaker();
        assert!(sp.read().unwrap().grouped_with.is_empty(), "this fills the layout cache with 'alone'");
        f.set("Layout", &grouped_layout(&f.addr));
        let before = f.store.lock().unwrap().clone();
        let e = try_measure(&sp, true); // --force gets past "the TV is sending sound", not past this
        assert!(e.contains("grouped with Kitchen"), "{e}");
        assert_eq!(*f.store.lock().unwrap(), before);
    }

    #[test]
    fn a_failed_group_check_is_refused_with_advice() {
        let f = Fake::start();
        let sp = f.speaker();
        sp.read().unwrap();
        f.set("fail:GetZoneGroupState", "1");
        let before = f.store.lock().unwrap().clone();
        let e = try_measure(&sp, true);
        assert_eq!(e, "Couldn't check whether Fake Room is grouped with other rooms. Check the network, then try again.");
        assert_eq!(*f.store.lock().unwrap(), before);
    }
}

// the speaker's own queue, over real SOAP, with the real file server on this computer

struct Songs(PathBuf);

impl Songs {
    fn new(name: &str, n: usize) -> Songs {
        let dir = std::env::temp_dir().join(format!("sonostune-queue-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for i in 0..n {
            std::fs::write(dir.join(format!("{:02} Song {i}.mp3", i + 1)), format!("not really music {i}")).unwrap();
        }
        Songs(dir)
    }
    fn files(&self) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(&self.0).unwrap().map(|e| e.unwrap().path()).collect();
        v.sort();
        v
    }
}

impl Drop for Songs {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn calls(fake: &Fake) -> Vec<String> {
    fake.get("QueueCalls").split(',').filter(|c| !c.is_empty()).map(String::from).collect()
}

/// The addresses in the first AddMultipleURIsToQueue (or the one AddURIToQueue) the speaker was sent.
fn sent_uris(fake: &Fake) -> Vec<String> {
    let bodies = fake.get("QueueBodies");
    let body = bodies.split('\n').find(|b| b.contains("EnqueuedURI")).unwrap();
    let raw = inner(body, "EnqueuedURIs").or_else(|| inner(body, "EnqueuedURI")).unwrap();
    unescape(&raw).split(' ').map(String::from).collect()
}

/// A plain GET to our own file server, the way the speaker fetches a song.
fn fetch(url: &str) -> (u16, Vec<u8>) {
    let rest = url.strip_prefix("http://").unwrap();
    let (host, path) = rest.split_once('/').unwrap();
    let mut s = TcpStream::connect(host).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    s.write_all(format!("GET /{path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n").as_bytes()).unwrap();
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    let code = String::from_utf8_lossy(&out).split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    let at = out.windows(4).position(|w| w == b"\r\n\r\n").map(|i| i + 4).unwrap_or(out.len());
    (code, out[at..].to_vec())
}

#[test]
fn replacing_the_queue_sends_remove_all_then_the_songs_then_the_queue_source_then_play() {
    let fake = Fake::start();
    let (songs, sp) = (Songs::new("replace", 3), fake.speaker());
    fake.set("QueueSize", "7");
    let ask = queue::prepare(&sp, Mode::Replace, false).unwrap().expect("a question for a queue with 7 tracks");
    let browse = fake.get("body:Browse");
    assert!(browse.contains("<ObjectID>Q:0</ObjectID>") && browse.contains("<Filter>*</Filter>"), "the same Browse SoCo sends for the queue: {browse}");
    assert_eq!(ask.question(), "This replaces the queue in Fake Room (7 tracks). Go on? [y/N]");
    assert!(fake.get("QueueCalls").is_empty(), "asking changes nothing");

    let player = queue::load(&sp, &LocalServer, &FileTags, &songs.files(), Mode::Replace).unwrap();
    assert_eq!(calls(&fake), ["RemoveAllTracksFromQueue:0", "AddMultipleURIsToQueue:3", "SeekTrack:1"]);
    assert_eq!(fake.get("QueueSize"), "3");
    assert_eq!(fake.get("MediaURI"), "x-rincon-queue:RINCON_FAKE01400#0");
    assert_eq!(fake.get("TransportState"), "PLAYING");
    assert_eq!(player.started(), "Put 3 tracks in the queue in Fake Room and started it.");

    let body = fake.get("QueueBodies");
    assert!(body.contains("<NumberOfURIs>3</NumberOfURIs>") && body.contains("<EnqueueAsNext>0</EnqueueAsNext>"), "{body}");
    assert!(body.contains("<DesiredFirstTrackNumberEnqueued>0</DesiredFirstTrackNumberEnqueued>"), "{body}");
    // the names the Sonos app shows come from the files (these have no tags: the file name)
    let metas = unescape(&inner(body.split('\n').find(|b| b.contains("AddMultiple") || b.contains("EnqueuedURIs")).unwrap(), "EnqueuedURIsMetaData").unwrap());
    assert!(metas.contains("<dc:title>01 Song 0</dc:title>") && metas.contains("<dc:title>03 Song 2</dc:title>"), "{metas}");

    // the speaker can fetch each song from this computer, and only by the address it was given
    let uris = sent_uris(&fake);
    assert_eq!(uris.len(), 3);
    assert_eq!(fetch(&uris[0]), (200, b"not really music 0".to_vec()));
    assert_eq!(fetch(&uris[2]), (200, b"not really music 2".to_vec()));
    assert_eq!(fetch(&uris[0].replace("/0.mp3", "/1.mp3")).1, b"not really music 1");
    assert_eq!(fetch(&uris[0].replace("/0.mp3", "/9.mp3")).0, 404);
    let token = uris[0].rsplit('/').nth(1).unwrap();
    assert_eq!(fetch(&uris[0].replace(token, &"0".repeat(32))).0, 404);

    // and stops when we do
    drop(player);
    let host = uris[0].strip_prefix("http://").unwrap().split('/').next().unwrap().to_string();
    let gone = (0..50).any(|_| {
        thread::sleep(Duration::from_millis(50));
        TcpStream::connect(&host).is_err()
    });
    assert!(gone, "the file server must stop with the player");
}

#[test]
fn songs_go_in_batches_of_sixteen() {
    let fake = Fake::start();
    let (songs, sp) = (Songs::new("batches", 40), fake.speaker());
    let _player = queue::load(&sp, &LocalServer, &FileTags, &songs.files(), Mode::Add).unwrap();
    assert_eq!(calls(&fake), ["AddMultipleURIsToQueue:16", "AddMultipleURIsToQueue:16", "AddMultipleURIsToQueue:8"]);
    assert_eq!(fake.get("QueueSize"), "40");

    let fake = Fake::start();
    let (songs, sp) = (Songs::new("batches17", 17), fake.speaker());
    let _player = queue::load(&sp, &LocalServer, &FileTags, &songs.files(), Mode::Add).unwrap();
    assert_eq!(calls(&fake), ["AddMultipleURIsToQueue:16", "AddURIToQueue:1"]);

    let fake = Fake::start();
    let (songs, sp) = (Songs::new("one", 1), fake.speaker());
    let _player = queue::load(&sp, &LocalServer, &FileTags, &songs.files(), Mode::Add).unwrap();
    assert_eq!(calls(&fake), ["AddURIToQueue:1"]);
    assert!(fake.get("QueueBodies").contains("<EnqueuedURI>http://127.0.0.1:"), "{}", fake.get("QueueBodies"));
}

#[test]
fn adding_changes_nothing_but_the_end_of_the_queue() {
    let fake = Fake::start();
    let (songs, sp) = (Songs::new("add", 2), fake.speaker());
    fake.set("QueueSize", "4");
    fake.set("MediaURI", "x-sonos-htastream:RINCON_FAKE01400:spdif");
    fake.set("TransportState", "PLAYING");
    assert_eq!(queue::prepare(&sp, Mode::Add, false).unwrap(), None);
    let player = queue::load(&sp, &LocalServer, &FileTags, &songs.files(), Mode::Add).unwrap();
    assert_eq!(calls(&fake), ["AddMultipleURIsToQueue:2"], "no remove, no source change, no play");
    assert_eq!(fake.get("QueueSize"), "6");
    assert_eq!(fake.get("MediaURI"), "x-sonos-htastream:RINCON_FAKE01400:spdif");
    assert_eq!(fake.get("TransportState"), "PLAYING");
    assert_eq!(player.started(), "Added 2 tracks to the end of the queue in Fake Room. What was playing carries on.");
}

#[test]
fn an_empty_queue_is_replaced_without_a_question() {
    let fake = Fake::start();
    assert_eq!(queue::prepare(&fake.speaker(), Mode::Replace, false).unwrap(), None);
}

/// Tags that try to break out of the metadata.
struct Mischief;

impl Tags for Mischief {
    fn read(&self, _file: &std::path::Path) -> TrackInfo {
        TrackInfo { title: "a</dc:title><evil/> & \"b\"".into(), artist: "R&B <x>".into(), album: "it's".into(), duration: Some(Duration::from_secs(61)) }
    }
}

#[test]
fn markup_in_a_title_is_escaped_in_the_metadata_and_again_in_the_envelope() {
    let fake = Fake::start();
    let (songs, sp) = (Songs::new("escape", 1), fake.speaker());
    let _player = queue::load(&sp, &LocalServer, &Mischief, &songs.files(), Mode::Add).unwrap();
    let body = fake.get("QueueBodies");
    assert!(!body.contains("<evil/>") && !body.contains("<DIDL-Lite") && !body.contains("<x>"), "raw markup reached the envelope: {body}");
    let once = unescape(&inner(&body, "EnqueuedURIMetaData").unwrap());
    assert!(once.starts_with("<DIDL-Lite ") && !once.contains("<evil/>") && !once.contains("<x>"), "raw markup reached the DIDL: {once}");
    assert!(once.contains("duration=\"0:01:01\"") && once.contains("protocolInfo=\"http-get:*:audio/mpeg:*\""), "{once}");
    // every text is back as it was written
    let title = once.split("<dc:title>").nth(1).unwrap().split("</dc:title>").next().unwrap();
    assert_eq!(unescape(title), "a</dc:title><evil/> & \"b\"");
    assert!(once.contains("<dc:creator>R&amp;B &lt;x&gt;</dc:creator>"), "{once}");
}

#[test]
fn a_speaker_that_says_no_to_the_queue_is_put_in_plain_words() {
    let fake = Fake::start();
    let (songs, sp) = (Songs::new("no", 2), fake.speaker());
    fake.set("fail:AddMultipleURIsToQueue", "1");
    let e = queue::load(&sp, &LocalServer, &FileTags, &songs.files(), Mode::Replace).err().unwrap().to_string();
    assert!(e.contains("emptied") && e.contains("said no to adding songs") && e.contains("Sonos app"), "{e}");
    assert_ne!(fake.get("MediaURI"), "x-rincon-queue:RINCON_FAKE01400#0", "the speaker was not switched to a queue with nothing in it");

    fake.unset("fail:AddMultipleURIsToQueue");
    fake.set("fail:Browse", "1");
    let e = queue::prepare(&sp, Mode::Replace, false).unwrap_err().to_string();
    assert!(e.contains("Couldn't see what is in the queue") && e.contains("try again"), "{e}");
    assert!(queue::prepare(&sp, Mode::Replace, true).unwrap().is_none(), "--yes doesn't need the size");
}

#[test]
fn the_takeover_check_reads_the_source_over_soap() {
    let fake = Fake::start();
    let (songs, sp) = (Songs::new("watch", 2), fake.speaker());
    let mut player = queue::load(&sp, &LocalServer, &FileTags, &songs.files(), Mode::Replace).unwrap();
    assert_eq!(player.poll(&sp).unwrap(), queue::QStep::Same);
    fake.set("MediaURI", "x-sonos-spotify:abc");
    assert_eq!(player.poll(&sp).unwrap(), queue::QStep::Same);
    assert!(player.poll(&sp).unwrap().is_over());
    assert_eq!(fake.get("TransportState"), "PLAYING", "their music is left alone");
}

// ---- alarms ----

/// A chime alarm, and a playlist the Sonos app made (its metadata is XML with an & in the title).
fn app_alarms() -> (String, String) {
    let meta = r#"<DIDL-Lite xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns="urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/"><item id="1006206cplaylist%3a3" parentID="" restricted="true"><dc:title>Rise &amp; Shine</dc:title></item></DIDL-Lite>"#;
    let list = format!(
        r#"<Alarms><Alarm ID="14" StartTime="07:00:00" Duration="02:00:00" Recurrence="DAILY" Enabled="1" RoomUUID="RINCON_FAKE01400" ProgramURI="x-rincon-buzzer:0" ProgramMetaData="" PlayMode="SHUFFLE_NOREPEAT" Volume="25" IncludeLinkedZones="0"/><Alarm ID="3" StartTime="06:45:00" Duration="00:30:00" Recurrence="ON_12345" Enabled="1" RoomUUID="RINCON_KITCHEN" ProgramURI="x-rincon-cpcontainer:1006206cplaylist%3a3" ProgramMetaData="{}" PlayMode="NORMAL" Volume="12" IncludeLinkedZones="1"/></Alarms>"#,
        escape(meta)
    );
    (list, meta.to_string())
}

#[test]
fn alarms_are_listed_from_the_speakers_own_escaped_list_with_room_names() {
    let f = Fake::start();
    f.set("Layout", &grouped_layout(&f.addr));
    f.set("Alarms", &app_alarms().0);
    let sp = f.speaker();
    // the fake answers every second connection chunked: both encodings must read the same
    for _ in 0..2 {
        let l = alarms::list(&sp, sp.player()).unwrap();
        assert_eq!(l.unreadable, 0);
        let shown: Vec<(&str, Option<&str>, String)> = l.rows.iter().map(|r| (r.alarm.id.as_str(), r.room.as_deref(), r.summary())).collect();
        assert_eq!(
            shown,
            [
                ("14", None, "07:00, Every day, the Sonos chime at volume 25".to_string()),
                ("3", Some("Kitchen"), "06:45, Mon to Fri, Rise & Shine at volume 12, in Kitchen".to_string()),
            ]
        );
    }
    let req = f.get("req:ListAlarms");
    assert!(req.starts_with("POST /AlarmClock/Control HTTP/1.1"), "{req}");
    assert!(req.contains(r#""urn:schemas-upnp-org:service:AlarmClock:1#ListAlarms""#), "{req}");
}

#[test]
fn an_odd_list_never_stops_the_good_alarms_showing() {
    let f = Fake::start();
    f.set("Alarms", r#"<Alarms><Alarm StartTime="07:00:00"/><Alarm ID="9" StartTime="soon" Recurrence="ON_9" Volume="loud" RoomUUID="RINCON_FAKE01400"/></Alarms>"#);
    let l = alarms::list(&f.speaker(), &f.player()).unwrap();
    assert_eq!(l.unreadable, 1);
    assert_eq!(l.rows.len(), 1);
    assert_eq!(l.rows[0].summary(), "soon, On its own schedule (ON_9), nothing we can name");
    f.set("Alarms", "");
    assert_eq!(alarms::list(&f.speaker(), &f.player()).unwrap().rows.len(), 0);
}

#[test]
fn an_alarm_is_created_with_every_field_and_shows_up_in_the_list() {
    let f = Fake::start();
    let sp = f.speaker();
    let days = sonostune::domain::alarm::Recurrence::parse_typed("mon,wed,fri").unwrap();
    let time = sonostune::domain::alarm::TimeOfDay::parse_typed("7:30").unwrap();
    let said = alarms::add(&sp, sp.player(), time, &days, 20, None).unwrap();
    assert_eq!(said, "added alarm 40: 07:30, Mon, Wed and Fri, the Sonos chime at volume 20, in Fake Room. It is on. It rings for up to an hour. To stop it, pause the speaker or run sonostune pause.");
    let body = f.get("body:CreateAlarm");
    for (tag, want) in [
        ("StartLocalTime", "07:30:00"),
        ("Duration", "01:00:00"),
        ("Recurrence", "ON_135"),
        ("Enabled", "1"),
        ("RoomUUID", "RINCON_FAKE01400"),
        ("ProgramURI", "x-rincon-buzzer:0"),
        ("ProgramMetaData", ""),
        ("PlayMode", "NORMAL"),
        ("Volume", "20"),
        ("IncludeLinkedZones", "0"),
    ] {
        assert_eq!(inner(&body, tag).as_deref(), Some(want), "{tag} in {body}");
    }
    assert!(!body.contains("<ID>"), "a new alarm has no number yet");
    let req = f.get("req:CreateAlarm");
    assert!(req.starts_with("POST /AlarmClock/Control HTTP/1.1") && req.contains("AlarmClock:1#CreateAlarm"), "{req}");
    let l = alarms::list(&sp, sp.player()).unwrap();
    assert_eq!(l.rows.len(), 1);
    assert_eq!(l.rows[0].alarm.id, "40");
    assert_eq!(l.rows[0].summary(), "07:30, Mon, Wed and Fri, the Sonos chime at volume 20");
    // the next one gets the next number
    alarms::add(&sp, sp.player(), time, &sonostune::domain::alarm::Recurrence::Once, 5, None).unwrap();
    assert_eq!(alarms::list(&sp, sp.player()).unwrap().rows.len(), 2);
    assert!(f.get("Alarms").contains(r#"ID="41""#));
}

#[test]
fn an_alarm_on_a_favourite_sends_the_speakers_own_address_and_description_and_shows_the_name() {
    let f = stocked();
    let sp = f.speaker();
    let fav = favourites::favourites(&sp).unwrap().remove(1);
    assert!(fav.meta.contains("SA_RINCON65031_"), "the favourite carries a service descriptor");
    let time = sonostune::domain::alarm::TimeOfDay::parse_typed("6:45").unwrap();
    let days = sonostune::domain::alarm::Recurrence::Weekdays;
    let program = alarms::resolve(&sp, "top hits").unwrap();
    let said = alarms::add(&sp, sp.player(), time, &days, 15, Some(&program)).unwrap();
    assert_eq!(said, "added alarm 40: 06:45, Mon to Fri, Today's Top Hits & more at volume 15, in Fake Room. It is on. It rings for up to an hour. To stop it, pause the speaker or run sonostune pause.");
    let body = f.get("body:CreateAlarm");
    assert_eq!(inner(&body, "ProgramURI").unwrap(), escape(SPOTIFY));
    assert_eq!(inner(&body, "ProgramMetaData").unwrap().replace("&apos;", "'"), escape(&fav.meta), "as the speaker gave it, escaped once");
    for (tag, want) in [("StartLocalTime", "06:45:00"), ("Duration", "01:00:00"), ("Recurrence", "WEEKDAYS"), ("Enabled", "1"), ("PlayMode", "NORMAL"), ("Volume", "15"), ("IncludeLinkedZones", "0")] {
        assert_eq!(inner(&body, tag).as_deref(), Some(want), "{tag}");
    }
    // read back, it is the same alarm the Sonos app would show
    let l = alarms::list(&sp, sp.player()).unwrap();
    assert_eq!((l.rows[0].alarm.program_uri.as_str(), l.rows[0].alarm.program_meta.as_str()), (SPOTIFY, fav.meta.as_str()));
    assert_eq!(l.rows[0].summary(), "06:45, Mon to Fri, Today's Top Hits & more at volume 15");
    for text in [said, l.rows[0].summary(), format!("{:?}", l.rows[0].alarm)] {
        assert!(!text.contains("SA_RINCON65031_") && !text.contains("cdudn"), "{text}");
    }
    // a favourite that was removed says so, and nothing is made
    f.set("lib:FV:2", "");
    let e = alarms::resolve(&sp, "top hits").unwrap_err().to_string();
    assert_eq!(e, "There are no Sonos favourites yet. Add one in the Sonos app, then try again.");
    assert_eq!(alarms::list(&sp, sp.player()).unwrap().rows.len(), 1);
}

#[test]
fn turning_an_alarm_off_sends_everything_else_back_as_it_was() {
    let f = Fake::start();
    f.set("Layout", &grouped_layout(&f.addr));
    let (list, meta) = app_alarms();
    f.set("Alarms", &list);
    let sp = f.speaker();
    assert_eq!(alarms::set_enabled(&sp, "3", false).unwrap(), "alarm 3 (06:45, Mon to Fri) is now off.");
    let body = f.get("body:UpdateAlarm");
    assert_eq!(inner(&body, "ID").as_deref(), Some("3"));
    assert_eq!(inner(&body, "Enabled").as_deref(), Some("0"));
    assert_eq!(unescape(&inner(&body, "ProgramMetaData").unwrap()), meta, "the metadata comes back byte for byte");
    assert_eq!(inner(&body, "ProgramURI").as_deref(), Some("x-rincon-cpcontainer:1006206cplaylist%3a3"));
    assert_eq!(inner(&body, "IncludeLinkedZones").as_deref(), Some("1"));
    assert_eq!(inner(&body, "Recurrence").as_deref(), Some("ON_12345"));
    assert_eq!(inner(&body, "RoomUUID").as_deref(), Some("RINCON_KITCHEN"));
    assert_eq!(inner(&body, "StartLocalTime").as_deref(), Some("06:45:00"));
    assert_eq!(f.get("Alarms"), list.replacen(r#"ID="3" StartTime="06:45:00" Duration="00:30:00" Recurrence="ON_12345" Enabled="1""#, r#"ID="3" StartTime="06:45:00" Duration="00:30:00" Recurrence="ON_12345" Enabled="0""#, 1));
    assert!(f.get("req:UpdateAlarm").starts_with("POST /AlarmClock/Control HTTP/1.1"));
    assert_eq!(alarms::set_enabled(&sp, "3", true).unwrap(), "alarm 3 (06:45, Mon to Fri) is now on.");
    assert_eq!(f.get("Alarms"), list, "on again is exactly what it was");
}

#[test]
fn a_new_time_goes_to_the_speaker_with_everything_else_as_it_was_and_the_rest_of_the_list_untouched() {
    let f = Fake::start();
    f.set("Layout", &grouped_layout(&f.addr));
    let (list, meta) = app_alarms();
    f.set("Alarms", &list);
    let sp = f.speaker();
    let store = store("edit-time");
    let change = alarms::Change { time: Some(sonostune::domain::alarm::TimeOfDay { hour: 7, minute: 5 }), ..Default::default() };
    let said = alarms::edit_under(&sp, &*store, sp.player(), "3", None, &change, sonostune::app::soft::Where::Command).unwrap();
    assert!(said.starts_with("Changed alarm 3") && said.contains("07:05"), "{said}");
    let body = f.get("body:UpdateAlarm");
    assert_eq!(inner(&body, "StartLocalTime").as_deref(), Some("07:05:00"));
    assert_eq!(unescape(&inner(&body, "ProgramMetaData").unwrap()), meta, "the metadata comes back byte for byte");
    assert_eq!(inner(&body, "ProgramURI").as_deref(), Some("x-rincon-cpcontainer:1006206cplaylist%3a3"));
    assert_eq!(inner(&body, "Recurrence").as_deref(), Some("ON_12345"));
    assert_eq!(inner(&body, "Duration").as_deref(), Some("00:30:00"));
    assert_eq!(inner(&body, "IncludeLinkedZones").as_deref(), Some("1"));
    assert_eq!(inner(&body, "Enabled").as_deref(), Some("1"));
    assert_eq!(f.get("Alarms"), list.replacen(r#"ID="3" StartTime="06:45:00""#, r#"ID="3" StartTime="07:05:00""#, 1), "only the time of alarm 3 differs");
}

#[test]
fn a_snooze_goes_to_the_speaker_as_a_duration_and_nothing_ringing_is_a_plain_answer() {
    let f = Fake::start();
    f.set("Alarms", &app_alarms().0);
    let sp = f.speaker();
    let store = store("snooze");
    let said = alarms::snooze(&sp, &*store, sp.player(), 10).unwrap();
    assert!(said.contains("No alarm is ringing"), "{said}");
    assert_eq!(f.get("body:SnoozeAlarm"), "", "nothing was asked of the speaker");
    f.set("Ringing", "14");
    let said = alarms::snooze(&sp, &*store, sp.player(), 10).unwrap();
    assert!(said.contains("Snoozed alarm 14"), "{said}");
    let body = f.get("body:SnoozeAlarm");
    assert_eq!(inner(&body, "Duration").as_deref(), Some("00:10:00"));
    assert_eq!(inner(&body, "InstanceID").as_deref(), Some("0"));
    f.set("refuse:SnoozeAlarm", "1");
    assert!(alarms::snooze(&sp, &*store, sp.player(), 10).unwrap_err().to_string().contains("said no to the snooze"));
}

#[test]
fn an_alarm_is_removed_and_only_that_one() {
    let f = Fake::start();
    f.set("Alarms", &app_alarms().0);
    let sp = f.speaker();
    assert_eq!(alarms::remove(&sp, "14").unwrap(), "removed alarm 14 (07:00, Every day)");
    assert_eq!(inner(&f.get("body:DestroyAlarm"), "ID").as_deref(), Some("14"));
    assert!(f.get("req:DestroyAlarm").contains("AlarmClock:1#DestroyAlarm"));
    let ids: Vec<String> = alarms::list(&sp, sp.player()).unwrap().rows.iter().map(|r| r.alarm.id.clone()).collect();
    assert_eq!(ids, ["3"]);
}

#[test]
fn an_unknown_alarm_number_is_refused_before_anything_is_sent() {
    let f = Fake::start();
    f.set("Alarms", &app_alarms().0);
    let sp = f.speaker();
    let e = alarms::remove(&sp, "99").unwrap_err().to_string();
    assert_eq!(e, "There is no alarm 99. Run sonostune alarm list to see the alarms.");
    assert!(alarms::set_enabled(&sp, "99", true).is_err());
    assert_eq!(f.get("body:DestroyAlarm"), "");
    assert_eq!(f.get("body:UpdateAlarm"), "");
}

#[test]
fn a_speaker_that_says_no_to_alarms_changes_nothing_and_says_what_to_do() {
    let f = Fake::start();
    let (list, _) = app_alarms();
    f.set("Alarms", &list);
    let sp = f.speaker();
    let time = sonostune::domain::alarm::TimeOfDay { hour: 7, minute: 0 };
    f.set("refuse:CreateAlarm", "1");
    f.set("refuse:UpdateAlarm", "1");
    for e in [
        alarms::add(&sp, sp.player(), time, &sonostune::domain::alarm::Recurrence::Daily, 20, None).unwrap_err(),
        alarms::set_enabled(&sp, "14", false).unwrap_err(),
    ] {
        assert_eq!(e.to_string(), alarms::cant_change());
    }
    // a flaky moment (HTTP 500 with no UPnP code) is also a no, not a silent success
    f.unset("refuse:CreateAlarm");
    f.set("fail:DestroyAlarm", "1");
    assert_eq!(alarms::remove(&sp, "14").unwrap_err().to_string(), alarms::cant_change());
    assert_eq!(f.get("Alarms"), list, "no alarm was made, changed or removed");
    f.set("refuse:ListAlarms", "1");
    assert_eq!(alarms::list(&sp, sp.player()).unwrap_err().to_string(), alarms::cant_list());
    assert!(sp.alarms().is_err());
}

#[test]
fn a_speaker_that_cannot_be_reached_says_to_check_the_wifi_for_alarms() {
    let dead = UpnpSpeaker::new(Player { address: "127.0.0.1:1".into(), uuid: "RINCON_X".into(), room: "Den".into() });
    let wifi = "Couldn't reach the speaker. Check that it is on and on the same Wi-Fi, then try again.";
    assert_eq!(alarms::list(&dead, dead.player()).unwrap_err().to_string(), wifi);
    assert_eq!(alarms::remove(&dead, "1").unwrap_err().to_string(), wifi);
    let time = sonostune::domain::alarm::TimeOfDay { hour: 7, minute: 0 };
    assert_eq!(alarms::add(&dead, dead.player(), time, &sonostune::domain::alarm::Recurrence::Once, 20, None).unwrap_err().to_string(), wifi);
}

#[test]
fn an_alarm_belongs_to_the_rooms_main_unit_even_when_the_sub_answered() {
    let f = Fake::start();
    // the address we were given is the sub's: it describes itself as RINCON_SUB, a hidden part of the room
    f.set("UDN", "RINCON_SUB");
    let sp = f.speaker();
    assert_eq!((sp.player().uuid.as_str(), sp.player().room.as_str()), ("RINCON_FAKE01400", "Fake Room"), "connect picks the visible main unit");
    let time = sonostune::domain::alarm::TimeOfDay { hour: 7, minute: 0 };
    alarms::add(&sp, sp.player(), time, &sonostune::domain::alarm::Recurrence::Daily, 20, None).unwrap();
    assert_eq!(inner(&f.get("body:CreateAlarm"), "RoomUUID").as_deref(), Some("RINCON_FAKE01400"), "not RINCON_SUB");
    let l = alarms::list(&sp, sp.player()).unwrap();
    assert_eq!(l.rows[0].room, None, "it is this room's alarm");
}

#[test]
fn a_room_playing_in_a_group_gets_its_own_alarm_not_the_group_leaders() {
    let f = Fake::start();
    let addr = &f.addr;
    f.set(
        "Layout",
        &format!(
            r#"<ZoneGroupState><ZoneGroups><ZoneGroup Coordinator="RINCON_KITCHEN" ID="RINCON_KITCHEN:1"><ZoneGroupMember UUID="RINCON_KITCHEN" Location="http://192.168.1.60:1400/xml/device_description.xml" ZoneName="Kitchen"/><ZoneGroupMember UUID="RINCON_FAKE01400" Location="http://{addr}/xml/device_description.xml" ZoneName="Fake Room"><Satellite UUID="RINCON_SUB" Location="http://192.0.2.50:1400/xml/device_description.xml" ZoneName="Fake Room" Invisible="1"/></ZoneGroupMember></ZoneGroup></ZoneGroups></ZoneGroupState>"#
        ),
    );
    let sp = f.speaker();
    assert_eq!(sp.player().uuid, "RINCON_FAKE01400");
    let time = sonostune::domain::alarm::TimeOfDay { hour: 7, minute: 0 };
    alarms::add(&sp, sp.player(), time, &sonostune::domain::alarm::Recurrence::Weekdays, 20, None).unwrap();
    assert_eq!(inner(&f.get("body:CreateAlarm"), "RoomUUID").as_deref(), Some("RINCON_FAKE01400"), "the alarm is for this room, the group leader is Kitchen");
    assert_eq!(inner(&f.get("body:CreateAlarm"), "IncludeLinkedZones").as_deref(), Some("0"));
}

mod live_updates {
    use super::*;

    // live updates: the real client and listener against the fake speaker

    const BOTH: [EventService; 2] = [EventService::Transport, EventService::Rendering];

    fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    fn subscribed(f: &Fake) -> Box<dyn Subscription> {
        UpnpEvents::new(&f.addr).subscribe(&BOTH, &AtomicBool::new(false)).expect("the fake takes subscriptions")
    }

    #[derive(Clone, Default)]
    struct Manual(Arc<Mutex<Duration>>);

    impl Manual {
        fn advance(&self, by: Duration) {
            *self.0.lock().unwrap() += by;
        }
    }

    impl Clock for Manual {
        fn now(&self) -> Duration {
            *self.0.lock().unwrap()
        }
    }

    #[test]
    fn subscribing_asks_for_both_services_with_our_callback() {
        let f = Fake::start();
        let sub = subscribed(&f);
        let seen = f.subs("SUBSCRIBE");
        let paths: Vec<&str> = seen.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(paths, ["/MediaRenderer/AVTransport/Event", "/MediaRenderer/RenderingControl/Event"]);
        for (_, h) in &seen {
            let cb = &h["callback"];
            assert!(cb.starts_with("<http://127.0.0.1:") && cb.ends_with('>') && cb.contains("/notify/"), "{cb}");
            assert!(!cb.contains("0.0.0.0"));
            assert_eq!(h["nt"], "upnp:event");
            assert_eq!(h["timeout"], "Second-600");
            assert!(h.contains_key("host") && !h.contains_key("sid"));
        }
        assert_eq!(f.live_subs(), 2);
        assert_eq!(sub.timeout(), secs(600));
    }

    #[test]
    fn a_notice_from_the_speaker_reaches_the_receiver() {
        let f = Fake::start();
        let sub = subscribed(&f);
        assert!(sub.changes().recv_timeout(Duration::from_millis(200)).is_err(), "nothing until it sends one");
        assert_eq!(f.notify(), ["HTTP/1.1 200 OK", "HTTP/1.1 200 OK"]);
        assert!(sub.changes().recv_timeout(secs(2)).is_ok());
        assert!(sub.changes().recv_timeout(secs(2)).is_ok(), "one per notice, one for each service");
    }

    #[test]
    fn a_notice_with_the_wrong_sid_is_turned_away() {
        let f = Fake::start();
        let sub = subscribed(&f);
        assert_eq!(f.notify_as("uuid:not-ours"), "HTTP/1.1 412 Precondition Failed");
        assert!(sub.changes().recv_timeout(Duration::from_millis(300)).is_err());
    }

    #[test]
    fn renewing_sends_the_sid_and_neither_callback_nor_nt() {
        let f = Fake::start();
        let mut sub = subscribed(&f);
        sub.renew().unwrap();
        let seen = f.subs("SUBSCRIBE");
        assert_eq!(seen.len(), 4);
        for (_, h) in &seen[2..] {
            assert!(h["sid"].starts_with("uuid:RINCON_FAKE01400_sub"));
            assert_eq!(h["timeout"], "Second-600");
            assert!(!h.contains_key("callback") && !h.contains_key("nt"));
        }
        assert_eq!(f.live_subs(), 2, "renewed, not doubled");
        assert_eq!(sub.timeout(), secs(600));
    }

    #[test]
    fn renewing_fails_once_the_speaker_has_forgotten_us() {
        let f = Fake::start();
        let mut sub = subscribed(&f);
        f.forget_subs();
        assert!(sub.renew().is_err());
    }

    #[test]
    fn shutting_down_unsubscribes_each_service_once() {
        let f = Fake::start();
        let mut sub = subscribed(&f);
        sub.shutdown();
        sub.shutdown();
        let gone = f.subs("UNSUBSCRIBE");
        assert_eq!(gone.len(), 2);
        assert!(gone.iter().all(|(_, h)| h["sid"].starts_with("uuid:RINCON_FAKE01400_sub") && !h.contains_key("callback")));
        assert_eq!(f.live_subs(), 0);
        assert!(sub.changes().try_recv().is_err());
    }

    #[test]
    fn dropping_a_subscription_unsubscribes_too() {
        let f = Fake::start();
        drop(subscribed(&f));
        assert_eq!(f.subs("UNSUBSCRIBE").len(), 2);
        assert_eq!(f.live_subs(), 0);
    }

    #[test]
    fn a_service_the_speaker_refuses_leaves_nothing_behind() {
        let f = Fake::start();
        f.refuse_events("RenderingControl");
        assert!(UpnpEvents::new(&f.addr).subscribe(&BOTH, &AtomicBool::new(false)).is_err());
        assert_eq!(f.live_subs(), 0, "the first one is let go again");
        assert_eq!(f.subs("UNSUBSCRIBE").len(), 1);
    }

    #[test]
    fn closing_in_the_middle_of_subscribing_lets_go_of_what_was_granted() {
        let f = Fake::start();
        f.think_for(Duration::from_millis(400));
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let addr = f.addr.clone();
        let t = thread::spawn(move || UpnpEvents::new(&addr).subscribe(&BOTH, &flag).is_err());
        while f.subs("SUBSCRIBE").is_empty() {
            thread::sleep(Duration::from_millis(5));
        }
        cancel.store(true, Ordering::SeqCst); // the window closes while the first answer is on its way
        assert!(t.join().unwrap(), "no subscription comes out of it");
        assert_eq!(f.subs("SUBSCRIBE").len(), 1, "the second service is never asked for");
        assert_eq!(f.subs("UNSUBSCRIBE").len(), 1, "the first is given back");
        assert_eq!(f.live_subs(), 0);
    }

    #[test]
    fn a_subscribe_that_starts_after_closing_asks_for_nothing() {
        let f = Fake::start();
        assert!(UpnpEvents::new(&f.addr).subscribe(&BOTH, &AtomicBool::new(true)).is_err());
        assert!(f.subs("SUBSCRIBE").is_empty());
    }

    static MOVED: AtomicBool = AtomicBool::new(false);

    fn route(speaker: std::net::IpAddr, port: u16) -> sonostune::R<std::net::IpAddr> {
        if MOVED.load(Ordering::SeqCst) {
            return Ok("192.0.2.77".parse().unwrap()); // another network
        }
        sonostune::adapters::fileserver::lan_ip_toward_ip(speaker, port)
    }

    #[test]
    fn a_renewal_notices_that_our_address_changed_and_asks_to_start_over() {
        let f = Fake::start();
        let mut sub = UpnpEvents::new(&f.addr).with_route(route).subscribe(&BOTH, &AtomicBool::new(false)).unwrap();
        sub.renew().expect("same network: a plain renewal");
        MOVED.store(true, Ordering::SeqCst);
        let before = f.subs("SUBSCRIBE").len();
        assert!(sub.renew().is_err(), "the speaker would keep sending to the old address");
        assert_eq!(f.subs("SUBSCRIBE").len(), before, "and nothing was sent to the speaker");
        MOVED.store(false, Ordering::SeqCst);
    }

    #[test]
    fn a_yes_without_a_subscription_id_is_a_failure() {
        let f = Fake::start();
        f.answer_without_sid();
        assert!(UpnpEvents::new(&f.addr).subscribe(&BOTH, &AtomicBool::new(false)).is_err());
        let mut w = Watcher::start(Arc::new(UpnpEvents::new(&f.addr)), Manual::default());
        assert_eq!(w.take_note(), Some(no_live()));
        assert_eq!(w.interval(secs(2)), secs(2));
    }

    #[test]
    fn a_speaker_that_cannot_be_reached_is_an_error_not_a_hang() {
        assert!(UpnpEvents::new("127.0.0.1:1").subscribe(&BOTH, &AtomicBool::new(false)).is_err());
    }

    #[test]
    fn the_watcher_runs_the_whole_life_against_the_fake() {
        let f = Fake::start();
        let clock = Manual::default();
        let mut w = Watcher::start(Arc::new(UpnpEvents::new(&f.addr)), clock.clone());
        let fast = secs(2);
        assert_eq!(w.interval(fast), fast);
        f.notify();
        assert!(w.wait(secs(2)));
        assert_eq!(w.interval(fast), SAFETY);

        // half of 600 s: a renewal, not a new subscription
        clock.advance(secs(300));
        w.wait(Duration::ZERO);
        assert_eq!(f.subs("SUBSCRIBE").len(), 4);
        assert!(f.subs("SUBSCRIBE")[2..].iter().all(|(_, h)| h.contains_key("sid")));

        // the speaker rebooted: the renewal fails, a fresh subscribe works
        f.forget_subs();
        clock.advance(secs(300));
        w.wait(Duration::ZERO);
        assert_eq!(f.live_subs(), 2);
        assert_eq!(f.subs("SUBSCRIBE").len(), 7, "one more renewal try (it said 412), then two fresh ones");
        assert_eq!(w.interval(fast), fast, "waiting for the new subscription's first notice");
        f.notify();
        assert!(w.wait(secs(2)));
        assert_eq!(w.interval(fast), SAFETY);
        assert_eq!(w.take_note(), None);

        w.finish();
        assert_eq!(f.live_subs(), 0);
    }

    #[test]
    fn the_watcher_falls_back_quietly_when_the_speaker_refuses() {
        let f = Fake::start();
        f.refuse_events("Event");
        let mut w = Watcher::start(Arc::new(UpnpEvents::new(&f.addr)), Manual::default());
        assert_eq!(w.take_note(), Some(no_live()));
        assert_eq!(w.interval(secs(2)), secs(2));
        assert!(!w.wait(Duration::ZERO));
    }

    #[test]
    fn the_watcher_falls_back_when_the_speaker_never_says_anything() {
        let f = Fake::start();
        let clock = Manual::default();
        let mut w = Watcher::start(Arc::new(UpnpEvents::new(&f.addr)), clock.clone());
        clock.advance(secs(5));
        assert!(!w.wait(Duration::ZERO));
        assert_eq!(w.take_note(), Some(no_live()));
        assert_eq!(f.live_subs(), 0, "and it says goodbye");
    }
}

// ---- Sonos favourites and playlists (ContentDirectory) ----

/// A favourite the way the speaker lists it: its own item, with what it points at escaped inside r:resMD.
fn fav_item(n: usize, title: &str, res: &str, class: &str) -> String {
    let md = format!(
        r#"<DIDL-Lite xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:upnp="urn:schemas-upnp-org:metadata-1-0/upnp/" xmlns:r="urn:schemas-rinconnetworks-com:metadata-1-0/" xmlns="urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/"><item id="R:{n}" parentID="-1" restricted="true"><dc:title>{}</dc:title><upnp:class>{class}</upnp:class><desc id="cdudn" nameSpace="urn:schemas-rinconnetworks-com:metadata-1-0/">SA_RINCON65031_</desc></item></DIDL-Lite>"#,
        escape(title)
    );
    format!(
        r#"<item id="FV:2/{n}" parentID="FV:2" restricted="false"><dc:title>{}</dc:title><upnp:class>object.itemobject.item.sonos-favorite</upnp:class><res protocolInfo="x:*:*:*">{}</res><r:type>shortcut</r:type><r:description>TuneIn</r:description><r:resMD>{}</r:resMD></item>"#,
        escape(title),
        escape(res),
        escape(&md)
    )
}

const RADIO: &str = "x-sonosapi-stream:s6534?sid=254&flags=8224&sn=0";
const SPOTIFY: &str = "x-rincon-cpcontainer:1006206cspotify%3aplaylist%3a37i9?sid=9&flags=8300&sn=3";

fn stocked() -> Fake {
    let fake = Fake::start();
    let items = [
        fav_item(1, "Radio 2", RADIO, "object.item.audioItem.audioBroadcast"),
        fav_item(2, "Today's Top Hits & more", SPOTIFY, "object.container.playlistContainer"),
    ];
    fake.set("lib:FV:2", &items.join("\n"));
    fake.set(
        "lib:SQ:",
        "<container id=\"SQ:5\" parentID=\"SQ:\" restricted=\"true\"><dc:title>Friday</dc:title><upnp:class>object.container.playlistContainer</upnp:class><res protocolInfo=\"file:*:audio/mpegurl:*\">file:///jffs/settings/savedqueues.rsq#5</res></container>",
    );
    fake
}

#[test]
fn the_favourites_are_asked_for_the_way_the_speaker_wants_and_read_back_whole() {
    let fake = stocked();
    let sp = fake.speaker();
    let list = favourites::favourites(&sp).unwrap();
    assert_eq!(list.iter().map(|e| e.title.as_str()).collect::<Vec<_>>(), ["Radio 2", "Today's Top Hits & more"]);
    assert_eq!(list[0].uri, RADIO);
    assert_eq!(list[0].kind.label(), "radio");
    assert_eq!(list[1].kind.label(), "playlist");
    assert!(list[0].meta.contains("<dc:title>Radio 2</dc:title>") && list[0].meta.contains("SA_RINCON65031_"));

    let req = fake.get("req:Browse");
    assert!(req.starts_with("POST /MediaServer/ContentDirectory/Control HTTP/1.1"), "{req}");
    assert!(req.contains("urn:schemas-upnp-org:service:ContentDirectory:1#Browse"), "{req}");
    let body = fake.get("bodies:Browse");
    for want in [
        "<ObjectID>FV:2</ObjectID>",
        "<BrowseFlag>BrowseDirectChildren</BrowseFlag>",
        "<Filter>dc:title,res,dc:creator,upnp:artist,upnp:album,upnp:albumArtURI</Filter>",
        "<StartingIndex>0</StartingIndex>",
        "<RequestedCount>100</RequestedCount>",
        "<SortCriteria></SortCriteria>",
    ] {
        assert!(body.contains(want), "{want} missing in {body}");
    }
    assert_eq!(favourites::playlists(&sp).unwrap()[0].title, "Friday");
    assert!(fake.get("bodies:Browse").contains("<ObjectID>SQ:</ObjectID>"));
}

/// A song in a Sonos playlist the way the speaker lists it.
fn playlist_song(playlist: usize, n: usize, title: &str, artist: &str) -> String {
    format!(
        r#"<item id="SQ:{playlist}/{n}" parentID="SQ:{playlist}" restricted="true"><dc:title>{}</dc:title><dc:creator>{}</dc:creator><upnp:album>Record</upnp:album><upnp:class>object.item.audioItem.musicTrack</upnp:class><res protocolInfo="x-file-cifs:*:audio/mpeg:*">x-file-cifs://nas/music/{n}.mp3</res></item>"#,
        escape(title),
        escape(artist)
    )
}

#[test]
fn the_songs_in_a_sonos_playlist_are_read_from_the_speaker_with_nothing_changed() {
    use sonostune::app::inside;
    let fake = stocked();
    fake.set("lib:SQ:5", &[playlist_song(5, 0, "Blue Monday", "New Order"), playlist_song(5, 1, "Heroes & more", "David Bowie")].join("\n"));
    let sp = fake.speaker();
    let list = favourites::playlists(&sp).unwrap();
    let got = inside::look(&sp, &list[0], inside::WITHIN, &|| false).unwrap();
    assert_eq!(got.id, "SQ:5");
    assert_eq!(got.songs.iter().map(|s| (s.number, s.title.as_str(), s.artist.as_str(), s.album.as_str())).collect::<Vec<_>>(), [(1, "Blue Monday", "New Order", "Record"), (2, "Heroes & more", "David Bowie", "Record")]);
    assert!(fake.get("bodies:Browse").contains("<ObjectID>SQ:5</ObjectID>"));
    // a read: nothing was asked of the queue or the transport
    for write in ["req:AddURIToQueue", "req:RemoveAllTracksFromQueue", "req:Play", "req:SetAVTransportURI", "req:SaveQueue", "req:DestroyObject"] {
        assert_eq!(fake.get(write), "", "{write}");
    }
    // the favourite from a music service is not a playlist the speaker keeps
    let favs = favourites::favourites(&sp).unwrap();
    assert!(inside::look(&sp, &favs[1], inside::WITHIN, &|| false).unwrap_err().to_string().contains("music service"));
    // a playlist that was on the list and is not any more
    fake.set("lib:SQ:", "");
    fake.set("lib:SQ:5", "");
    let e = inside::look(&sp, &list[0], inside::WITHIN, &|| false).unwrap_err().to_string();
    assert!(e.contains("not on the speaker any more"), "{e}");
}

/// A playlist as the speaker lists it.
fn sq_container(n: usize, title: &str) -> String {
    format!(
        "<container id=\"SQ:{n}\" parentID=\"SQ:\" restricted=\"true\"><dc:title>{}</dc:title><upnp:class>object.container.playlistContainer</upnp:class><res protocolInfo=\"file:*:audio/mpegurl:*\">file:///jffs/settings/savedqueues.rsq#{n}</res></container>",
        escape(title)
    )
}

#[test]
fn a_playlist_is_deleted_with_destroy_object_and_only_the_list_read_back_says_it_is_done() {
    use sonostune::app::playlist_edit;
    let fake = stocked();
    fake.set("lib:SQ:", &[sq_container(5, "Friday"), sq_container(7, "Rock & <roll>, \"live\" \\ 80's")].join("\n"));
    let sp = fake.speaker();
    let doomed = playlist_edit::find(&sp, "Rock & <roll>, \"live\" \\ 80's").unwrap();
    assert_eq!((doomed.id.as_str(), doomed.number), ("SQ:7", 2));
    assert_eq!(fake.get("bodies:DestroyObject"), "", "finding changes nothing");
    let said = playlist_edit::delete(&sp, &doomed).unwrap();
    assert_eq!(said, "Deleted the Sonos playlist \"Rock & <roll>, \"live\" \\ 80's\".");
    // one DestroyObject with the id and nothing else, to the ContentDirectory
    let req = fake.get("req:DestroyObject");
    assert!(req.starts_with("POST /MediaServer/ContentDirectory/Control HTTP/1.1") && req.contains("urn:schemas-upnp-org:service:ContentDirectory:1#DestroyObject"), "{req}");
    assert_eq!(args_of("DestroyObject", fake.get("bodies:DestroyObject").trim()), "<ObjectID>SQ:7</ObjectID>");
    assert_eq!(favourites::playlists(&sp).unwrap().iter().map(|e| e.title.as_str()).collect::<Vec<_>>(), ["Friday"]);
    // no queue, transport or favourite was touched
    for other in ["req:AddURIToQueue", "req:RemoveAllTracksFromQueue", "req:Play", "req:SetAVTransportURI", "req:SaveQueue"] {
        assert_eq!(fake.get(other), "", "{other}");
    }
}

#[test]
fn a_speaker_that_keeps_the_playlist_after_saying_yes_is_not_told_as_done() {
    use sonostune::app::playlist_edit;
    let fake = stocked();
    fake.set("keep:DestroyObject", "1");
    let sp = fake.speaker();
    let doomed = playlist_edit::find(&sp, "Friday").unwrap();
    let e = playlist_edit::delete(&sp, &doomed).unwrap_err().to_string();
    assert!(e.contains("still in its list") && !e.contains("Deleted"), "{e}");
}

#[test]
fn a_speaker_that_says_no_to_a_delete_says_what_to_do_and_the_playlist_stays() {
    use sonostune::app::playlist_edit;
    let fake = stocked();
    fake.set("refuse:DestroyObject", "1");
    let sp = fake.speaker();
    let doomed = playlist_edit::find(&sp, "Friday").unwrap();
    let e = playlist_edit::delete(&sp, &doomed).unwrap_err();
    assert!(e.downcast_ref::<sonostune::app::ports::SaidNo>().is_some(), "{e}");
    assert!(e.to_string().contains("said no to deleting that playlist") && e.to_string().contains("sonostune playlists"), "{e}");
    assert_eq!(favourites::playlists(&sp).unwrap().len(), 1);
}

#[test]
fn a_favourite_or_a_made_up_id_never_reaches_the_speaker() {
    use sonostune::app::playlist_edit::{self, Doomed};
    let fake = stocked();
    let sp = fake.speaker();
    for id in ["FV:2/1", "FV:2", "SQ:", "SQ:5/1", "A:PLAYLISTS/x", "../x"] {
        let e = playlist_edit::delete(&sp, &Doomed { id: id.into(), title: "Radio 2".into(), number: 1 }).unwrap_err().to_string();
        assert!(e.contains("is not a Sonos playlist"), "{id}: {e}");
    }
    assert_eq!(fake.get("req:DestroyObject"), "");
    assert_eq!(fake.get("bodies:Browse"), "", "not even the list was read");
}

#[test]
fn a_long_list_is_read_page_by_page_from_where_the_speaker_stopped() {
    let fake = Fake::start();
    let items: Vec<String> = (0..230).map(|n| fav_item(n, &format!("Station {n}"), &format!("x-sonosapi-stream:s{n}?sid=1&flags=2"), "object.item.audioItem.audioBroadcast")).collect();
    fake.set("lib:FV:2", &items.join("\n"));
    fake.set("pagemax", "40");
    let list = favourites::favourites(&fake.speaker()).unwrap();
    assert_eq!(list.len(), 230);
    assert_eq!(list[229].title, "Station 229");
    let starts: Vec<String> = fake.get("bodies:Browse").lines().map(|l| inner(l, "StartingIndex").unwrap()).collect();
    assert_eq!(starts, ["0", "40", "80", "120", "160", "200"]);
}

#[test]
fn a_radio_favourite_is_started_with_its_own_address_and_description() {
    let fake = stocked();
    let sp = fake.speaker();
    fake.set("QueueSize", "1");
    let list = favourites::favourites(&sp).unwrap();
    assert_eq!(favourites::start(&sp, &list[0], false).unwrap(), Started::Playing, "a station loses nothing, so it isn't asked about the queue");
    let sent = fake.get("last:SetAVTransportURI");
    assert_eq!(inner(&sent, "CurrentURI").map(|u| unescape(&u)).as_deref(), Some(RADIO));
    assert_eq!(inner(&sent, "CurrentURIMetaData").map(|m| unescape(&m)).as_deref(), Some(list[0].meta.as_str()), "the description goes back exactly as listed");
    assert_eq!(fake.get("TransportState"), "PLAYING");
    assert_eq!(fake.get("cleared"), "", "the queue was not touched");
    assert_eq!(fake.get("last:AddURIToQueue"), "");
    assert_eq!(fake.get("QueueSize"), "1");
}

#[test]
fn a_spotify_playlist_asks_before_replacing_the_queue_then_goes_in_and_plays() {
    let fake = stocked();
    let sp = fake.speaker();
    fake.set("QueueSize", "2");
    let list = favourites::favourites(&sp).unwrap();
    let Started::Replaces(r) = favourites::start(&sp, &list[1], false).unwrap() else { panic!("two songs would go, so it must ask") };
    assert_eq!((r.room.as_str(), r.tracks), ("Fake Room", 2));
    assert!(fake.get("bodies:Browse").contains("<ObjectID>Q:0</ObjectID>"));
    assert_eq!(fake.get("cleared"), "", "nothing changed while it waited");
    assert_eq!(fake.get("last:AddURIToQueue"), "");

    assert_eq!(favourites::start(&sp, &list[1], true).unwrap(), Started::Playing);
    assert_eq!(fake.get("cleared"), "1");
    let added = fake.get("last:AddURIToQueue");
    assert!(added.contains("<InstanceID>0</InstanceID>"), "{added}");
    assert_eq!(inner(&added, "EnqueuedURI").map(|u| unescape(&u)).as_deref(), Some(SPOTIFY));
    assert_eq!(inner(&added, "EnqueuedURIMetaData").map(|m| unescape(&m)).as_deref(), Some(list[1].meta.as_str()));
    assert!(added.contains("<DesiredFirstTrackNumberEnqueued>0</DesiredFirstTrackNumberEnqueued>") && added.contains("<EnqueueAsNext>0</EnqueueAsNext>"), "{added}");
    assert!(fake.get("req:AddURIToQueue").contains("/MediaRenderer/AVTransport/Control"));
    let sent = fake.get("last:SetAVTransportURI");
    assert_eq!(inner(&sent, "CurrentURI").as_deref(), Some("x-rincon-queue:RINCON_FAKE01400#0"));
    assert_eq!(fake.get("TransportState"), "PLAYING");
    assert_eq!(fake.get("QueueSize"), "1", "only the playlist is left");
}

#[test]
fn a_sonos_playlist_is_queued_with_its_own_entry_as_the_description() {
    let fake = stocked();
    let sp = fake.speaker();
    let list = favourites::playlists(&sp).unwrap();
    assert_eq!(favourites::start(&sp, &list[0], false).unwrap(), Started::Playing, "an empty queue loses nothing");
    let added = fake.get("last:AddURIToQueue");
    assert_eq!(inner(&added, "EnqueuedURI").as_deref(), Some("file:///jffs/settings/savedqueues.rsq#5"));
    let meta = unescape(&inner(&added, "EnqueuedURIMetaData").unwrap());
    assert!(meta.starts_with("<DIDL-Lite ") && meta.contains("<container id=\"SQ:5\"") && meta.ends_with("</DIDL-Lite>"), "{meta}");
}

#[test]
fn a_playlist_in_a_room_that_follows_another_is_refused_and_the_queue_is_left() {
    let fake = stocked();
    let sp = fake.speaker();
    fake.set("QueueSize", "3");
    fake.set("Layout", &layout(&fake.addr, true).replace(r#"Coordinator="RINCON_FAKE01400""#, r#"Coordinator="RINCON_OTHER""#));
    let list = favourites::playlists(&sp).unwrap();
    let e = favourites::start(&sp, &list[0], true).unwrap_err().to_string();
    assert!(e.contains("plays together with another room"), "{e}");
    assert_eq!(fake.get("cleared"), "");
    assert_eq!(fake.get("QueueSize"), "3");
}

#[test]
fn a_playlist_added_next_is_sent_with_the_number_after_the_playing_track_and_nothing_else_changes() {
    use sonostune::app::favourites::{add, Place};
    let fake = stocked();
    let sp = fake.speaker();
    fake.set("QueueSize", "5");
    fake.set("MediaURI", "x-rincon-queue:RINCON_FAKE01400#0");
    fake.set("Track", "2");
    fake.set("TransportState", "PLAYING");
    fake.set("PlayMode", "SHUFFLE_NOREPEAT");
    let list = favourites::favourites(&sp).unwrap();
    let a = add(&sp, &list[1], Place::Next).unwrap();
    let sent = fake.get("last:AddURIToQueue");
    assert_eq!(inner(&sent, "EnqueuedURI").map(|u| unescape(&u)).as_deref(), Some(SPOTIFY));
    assert_eq!(inner(&sent, "EnqueuedURIMetaData").map(|m| unescape(&m)).as_deref(), Some(list[1].meta.as_str()));
    assert!(sent.contains("<DesiredFirstTrackNumberEnqueued>3</DesiredFirstTrackNumberEnqueued>") && sent.contains("<EnqueueAsNext>0</EnqueueAsNext>"), "{sent}");
    assert_eq!((a.numbers, a.count), (None, Some(1)), "shuffle is on: no place is claimed");
    assert!(a.shuffled);
    assert_eq!(fake.get("cleared"), "", "the queue is never emptied");
    assert_eq!(fake.get("TransportState"), "PLAYING");
    assert_eq!(fake.get("MediaURI"), "x-rincon-queue:RINCON_FAKE01400#0", "the speaker was not switched to anything");
    assert_eq!(fake.get("PlayMode"), "SHUFFLE_NOREPEAT", "the play mode is as it was");
    assert_eq!(fake.get("last:SetAVTransportURI"), "");
    assert_eq!(fake.get("QueueSize"), "6");
}

#[test]
fn a_playlist_added_at_the_end_is_sent_as_the_end_and_a_radio_station_is_never_sent() {
    use sonostune::app::favourites::{add, Place};
    let fake = stocked();
    let sp = fake.speaker();
    fake.set("QueueSize", "4");
    let list = favourites::favourites(&sp).unwrap();
    let e = add(&sp, &list[0], Place::End).unwrap_err().to_string();
    assert!(e.contains("Radio 2") && e.contains("can't wait in the queue"), "{e}");
    assert_eq!(fake.get("last:AddURIToQueue"), "", "nothing was sent for a station");
    let a = add(&sp, &list[1], Place::End).unwrap();
    assert!(fake.get("last:AddURIToQueue").contains("<DesiredFirstTrackNumberEnqueued>0</DesiredFirstTrackNumberEnqueued>"));
    assert_eq!(a.numbers, Some((5, 5)));
    // a refusal leaves the queue as it was, and says so
    fake.set("refuse:AddURIToQueue", "1");
    let e = add(&sp, &list[1], Place::End).unwrap_err().to_string();
    assert!(e.contains("The queue is as it was") && e.contains(&sonostune::adapters::upnp::library::cant_play()), "{e}");
    assert_eq!(fake.get("QueueSize"), "5");
}

#[test]
fn a_refusal_says_what_to_do_and_a_dead_speaker_is_not_a_refusal() {
    let fake = stocked();
    let sp = fake.speaker();
    fake.set("refuse:Browse", "1");
    assert_eq!(favourites::favourites(&sp).unwrap_err().to_string(), sonostune::adapters::upnp::library::cant_list());
    fake.unset("refuse:Browse");
    let list = favourites::favourites(&sp).unwrap();
    fake.set("refuse:AddURIToQueue", "1");
    let e = favourites::start(&sp, &list[1], false).unwrap_err().to_string();
    assert!(e.starts_with("The queue in Fake Room was emptied, but \"Today's Top Hits & more\" didn't go in: "), "{e}");
    assert!(e.contains(&sonostune::adapters::upnp::library::cant_play()) && e.ends_with("Play it again to fill the queue."), "the sign-in hint is there: {e}");
    fake.unset("refuse:AddURIToQueue");
    fake.set("refuse:Play", "1");
    assert_eq!(favourites::start(&sp, &list[0], false).unwrap_err().to_string(), sonostune::adapters::upnp::library::cant_play());
    let gone = UpnpSpeaker::new(Player { address: "127.0.0.1:1".into(), uuid: "RINCON_X".into(), room: "Gone".into() });
    let e = favourites::favourites(&gone).unwrap_err().to_string();
    assert!(e.contains("can't reach"), "{e}");
}

mod tuning_watch {
    use super::*;
    use sonostune::app::tuning_watch::{self, Ended, Happened, Plan, Unit};
    use sonostune::domain::tuning::Role;
    use std::sync::atomic::AtomicBool;

    const TOKEN: &str = "MADE-UP-TOKEN-5d2e71";
    const WATCH_SAFETY_LIMIT: Duration = Duration::from_secs(60);

    fn esc(s: &str) -> String {
        s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
    }

    /// MADE UP: a RenderingControl notice like the speaker's, with invented tuning values and an invented account token
    /// in parts that are none of our business.
    fn notice(fields: &[(&str, &str)]) -> String {
        let mut doc = format!("<Event xmlns=\"urn:schemas-upnp-org:metadata-1-0/RCS/\"><InstanceID val=\"0\"><Volume channel=\"Master\" val=\"33\"/><AccountToken val=\"{TOKEN}\"/><Owner>{TOKEN}</Owner>");
        for (k, v) in fields {
            doc += &format!("<{k} val=\"{}\"/>", esc(v));
        }
        doc += "</InstanceID></Event>";
        format!("<e:propertyset xmlns:e=\"urn:schemas-upnp-org:event-1-0\"><e:property><LastChange>{}</LastChange></e:property></e:propertyset>", esc(&doc))
    }

    fn temp(tag: &str) -> FileStore {
        let d = std::env::temp_dir().join(format!("sonostune-it-watch-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        FileStore::at(d)
    }

    fn state_of(f: &Fake) -> HashMap<String, String> {
        f.store.lock().unwrap().clone()
    }

    fn plan(limit: Duration) -> Plan {
        Plan { tick: Duration::from_millis(20), subscribe_wait: Duration::from_secs(5), first_notice: Duration::from_secs(3), status_every: Duration::from_millis(150), retry_every: Duration::from_millis(100), refused_every: Duration::from_millis(500), status_fast: Duration::from_millis(100), limit: Some(limit), clock: tuning_watch::system_unix }
    }

    /// Watches until `done` says what the test needs has happened, then stops it through the stop flag. `done` is looked
    /// at every few milliseconds by a helper thread, not only when something is told, because a condition can come true
    /// without any later event (a fake that has now seen its second request tells nobody). The limit is only a safety
    /// net (a slow machine takes longer, not fails): if it is reached, the test fails and says what was told.
    fn watch_until(units: &[Unit], store: &FileStore, done: impl Fn(&[Happened]) -> bool + Sync) -> (tuning_watch::Watched, Vec<Happened>) {
        use std::sync::atomic::Ordering::SeqCst;
        /// Ends the helper thread on every way out of the watch, a failure and a panic too.
        struct Finished<'a>(&'a AtomicBool);
        impl Drop for Finished<'_> {
            fn drop(&mut self) {
                self.0.store(true, SeqCst);
            }
        }
        let stop = AtomicBool::new(false);
        let (finished, told) = (AtomicBool::new(false), Mutex::new(Vec::<Happened>::new()));
        // what `done` panicked with: the watch is stopped at once and the test fails with that, not at the limit
        let failure = Mutex::new(None::<String>);
        let watched = std::thread::scope(|scope| {
            scope.spawn(|| {
                while !finished.load(SeqCst) {
                    let told = told.lock().unwrap_or_else(|e| e.into_inner());
                    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| done(&told))) {
                        Ok(true) => {
                            stop.store(true, SeqCst);
                            break;
                        }
                        Ok(false) => {}
                        Err(why) => {
                            let said = why.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| why.downcast_ref::<String>().cloned());
                            *failure.lock().unwrap() = Some(said.unwrap_or_else(|| "the condition panicked".to_string()));
                            stop.store(true, SeqCst);
                            break;
                        }
                    }
                    drop(told);
                    thread::sleep(Duration::from_millis(5));
                }
            });
            let _end = Finished(&finished);
            tuning_watch::watch(units, store, 1_000_000_000, "Living Room", plan(WATCH_SAFETY_LIMIT), &stop, &mut |_, h| told.lock().unwrap().push(h)).unwrap()
        });
        let told = told.into_inner().unwrap();
        if let Some(why) = failure.into_inner().unwrap() {
            panic!("{why}");
        }
        assert_eq!(watched.ended, Ended::Stopped, "what the test waits for did not happen in time: {told:?}");
        (watched, told)
    }

    fn statuses_from(told: &[Happened], who: &str) -> usize {
        told.iter().filter(|h| matches!(h, Happened::Status { speaker, .. } if speaker == who)).count()
    }

    /// Nothing but listening: the room's speakers are subscribed to, asked for the tuning status, and said goodbye
    /// to. The list of what the fakes were asked is checked against what is allowed, not against what is forbidden.
    #[test]
    fn a_watch_of_a_bar_and_a_sub_only_subscribes_says_goodbye_and_reads() {
        let (bar, sub) = (Fake::start(), Fake::start());
        bar.first_rendering_notice(&notice(&[("RoomCalibrationID", "BAR-ID"), ("RoomCalibrationCoefficients", "0.1,0.2")]));
        sub.first_rendering_notice(&notice(&[("RoomCalibrationID", "SUB-ID")]));
        let store = temp("readonly");
        let (bar_speaker, sub_speaker) = (bar.speaker(), sub.speaker());
        let (bar_events, sub_events) = (UpnpEvents::new(&bar.addr), UpnpEvents::new(&sub.addr));
        let units = [Unit { role: Role::Main, events: &bar_events, speaker: &bar_speaker }, Unit { role: Role::Sub, events: &sub_events, speaker: &sub_speaker }];
        for f in [&bar, &sub] {
            f.events.lock().unwrap().actions.clear();
        }
        let before = (state_of(&bar), state_of(&sub));
        // until both speakers were asked for their status and the person was told they can start
        let (watched, told) = watch_until(&units, &store, |told| told.iter().any(|h| matches!(h, Happened::Ready { .. })) && statuses_from(told, "Main speaker") >= 1 && statuses_from(told, "Sub") >= 1);

        assert!(told.iter().any(|h| matches!(h, Happened::Ready { .. })), "{told:?}");
        for f in [&bar, &sub] {
            let actions = f.events.lock().unwrap().actions.clone();
            assert!(!actions.is_empty() && actions.iter().all(|a| a == "GetRoomCalibrationStatus"), "only the status question: {actions:?}");
            let seen: Vec<(String, String)> = f.events.lock().unwrap().seen.iter().map(|(m, p, _)| (m.clone(), p.clone())).collect();
            assert!(!seen.is_empty() && seen.iter().all(|(m, p)| matches!(m.as_str(), "SUBSCRIBE" | "UNSUBSCRIBE") && p == "/MediaRenderer/RenderingControl/Event"), "only sound notices: {seen:?}");
            assert_eq!(seen.iter().filter(|(m, _)| m == "UNSUBSCRIBE").count(), 1, "and one goodbye each: {seen:?}");
            assert_eq!(f.live_subs(), 0, "nobody is left subscribed");
        }
        assert_eq!((state_of(&bar), state_of(&sub)), before, "no setting moved on either speaker");

        let text = std::fs::read_to_string(&watched.path).unwrap();
        assert!(text.contains("speaker=main\nkind=event\nname=RoomCalibrationID\nvalue=BAR-ID\n") && text.contains("speaker=sub\nkind=event\nname=RoomCalibrationID\nvalue=SUB-ID\n"), "{text}");
        assert!(text.contains("speaker=main\nkind=event\nname=RoomCalibrationCoefficients\nvalue=0.1,0.2\n"), "{text}");
        assert!(text.contains("kind=status\nname=RoomCalibrationEnabled\nvalue=1\n"), "the status answer is in it: {text}");
        let shown: String = told.iter().map(Happened::text).collect();
        for place in [&text, &shown, &format!("{watched:?}", watched = watched.units)] {
            assert!(!place.contains(TOKEN), "{place}");
        }
        assert!(text.contains("AccountToken") && !text.contains(&bar.addr) && !text.contains(&sub.addr), "names yes, addresses no: {text}");
        let _ = std::fs::remove_dir_all(store.dir().unwrap());
    }

    /// A condition that panics ends the watch at once and the test fails with the condition's own message, not after the
    /// 60 second limit with a message about a thread.
    #[test]
    #[should_panic(expected = "the condition's own words")]
    fn a_condition_that_panics_fails_the_test_at_once_with_its_own_message() {
        let bar = Fake::start();
        bar.first_rendering_notice(&notice(&[("RoomCalibrationID", "BAR-ID")]));
        let store = temp("panics");
        let (speaker, events) = (bar.speaker(), UpnpEvents::new(&bar.addr));
        let units = [Unit { role: Role::Main, events: &events, speaker: &speaker }];
        watch_until(&units, &store, |_| panic!("the condition's own words"));
    }

    /// The limit ends the watch by itself. Nothing else is claimed here, so a slow machine cannot fail it.
    #[test]
    fn a_watch_with_a_time_limit_ends_when_the_time_is_up() {
        let bar = Fake::start();
        bar.first_rendering_notice(&notice(&[("RoomCalibrationID", "BAR-ID")]));
        let store = temp("timeup");
        let (speaker, events) = (bar.speaker(), UpnpEvents::new(&bar.addr));
        let units = [Unit { role: Role::Main, events: &events, speaker: &speaker }];
        let stop = AtomicBool::new(false);
        let watched = tuning_watch::watch(&units, &store, 1_000_000_000, "Living Room", plan(Duration::from_millis(400)), &stop, &mut |_, _| {}).unwrap();
        assert_eq!(watched.ended, Ended::TimeUp);
        assert!(watched.elapsed >= Duration::from_millis(400), "{:?}", watched.elapsed);
        assert_eq!(bar.live_subs(), 0, "nobody is left subscribed");
        let _ = std::fs::remove_dir_all(store.dir().unwrap());
    }

    /// A unit that moved: after three failures in a row the layout is read from a speaker that still answers, and the unit
    /// is found at its new address.
    #[test]
    fn a_unit_that_changed_address_is_found_again_by_the_room_layout() {
        use sonostune::adapters::upnp::Roaming;
        let (main, moved) = (Fake::start(), Fake::start());
        moved.first_rendering_notice(&notice(&[("RoomCalibrationID", "SUB-ID")]));
        main.set("Layout", &format!(
            r#"<ZoneGroupState><ZoneGroups><ZoneGroup Coordinator="RINCON_FAKE01400" ID="RINCON_FAKE01400:1"><ZoneGroupMember UUID="RINCON_FAKE01400" Location="http://{}/xml/device_description.xml" ZoneName="Fake Room"><Satellite UUID="RINCON_SUB" Location="http://{}/xml/device_description.xml" ZoneName="Fake Room" Invisible="1"/></ZoneGroupMember></ZoneGroup></ZoneGroups></ZoneGroupState>"#,
            main.addr, moved.addr
        ));
        // where it used to be: nobody listens there
        let roaming = Roaming::new(Player::new("127.0.0.1:1", "RINCON_SUB", "Fake Room"), vec![main.addr.clone()]);
        let cancel = AtomicBool::new(false);
        for n in 1..=3 {
            assert!(roaming.subscribe(&[EventService::Rendering], &cancel).is_err(), "try {n}");
        }
        assert_eq!(roaming.address(), moved.addr, "found by its unit id");
        let sub = roaming.subscribe(&[EventService::Rendering], &cancel).expect("subscribed at the new address");
        drop(sub);
        let seen = main.events.lock().unwrap().actions.clone();
        assert!(seen.iter().all(|a| a == "GetZoneGroupState"), "only the layout was asked: {seen:?}");
    }

    /// What a dry run of an Arc Ultra with a Sub and two Era 300s showed: the bar lets us listen, the three bonded speakers
    /// answer a request to listen with 503, but every one of them answers the status question.
    #[test]
    fn bonded_speakers_that_turn_listening_away_are_asked_for_their_status_and_each_change_is_kept() {
        let bar = Fake::start();
        let bonded = [Fake::start(), Fake::start(), Fake::start()];
        bar.first_rendering_notice(&notice(&[("RoomCalibrationID", "BAR-ID"), ("SonarEnabled", "0"), ("SonarCalibrationAvailable", "1"), ("SonarNewThing", "SECRET-VALUE-1")]));
        for f in &bonded {
            f.refuse_events("RenderingControl");
            f.set("RoomCalibrationEnabled", "0");
            f.set("RoomCalibrationAvailable", "0");
        }
        let store = temp("bonded503");
        let speakers: Vec<UpnpSpeaker> = std::iter::once(&bar).chain(bonded.iter()).map(Fake::speaker).collect();
        let events: Vec<UpnpEvents> = std::iter::once(&bar).chain(bonded.iter()).map(|f| UpnpEvents::new(&f.addr)).collect();
        let roles = [Role::Main, Role::Sub, Role::LeftRear, Role::RightRear];
        let units: Vec<Unit> = (0..4).map(|i| Unit { role: roles[i], events: &events[i], speaker: &speakers[i] }).collect();
        for f in bonded.iter().chain([&bar]) {
            f.events.lock().unwrap().actions.clear();
        }
        let before: Vec<HashMap<String, String>> = bonded.iter().map(state_of).collect();
        let labels = ["Sub", "Left rear speaker", "Right rear speaker"];
        // Trueplay "runs" once every bonded speaker's starting status was reported: they change their status. The watch
        // ends when each reported the change as well and each was tried again for listening (seen >= 2).
        let flipped = AtomicBool::new(false);
        let (watched, told) = watch_until(&units, &store, |told| {
            if !flipped.load(std::sync::atomic::Ordering::SeqCst) && labels.iter().all(|l| statuses_from(told, l) >= 1) {
                flipped.store(true, std::sync::atomic::Ordering::SeqCst);
                for f in &bonded {
                    f.store.lock().unwrap().insert("RoomCalibrationEnabled".into(), "1".into());
                }
                return false;
            }
            flipped.load(std::sync::atomic::Ordering::SeqCst) && labels.iter().all(|l| statuses_from(told, l) >= 2) && bonded.iter().all(|f| f.events.lock().unwrap().seen.len() >= 2)
        });

        let text = std::fs::read_to_string(&watched.path).unwrap();
        for who in ["sub", "left-rear", "right-rear"] {
            assert!(text.contains(&format!("speaker={who}\nkind=status\nname=RoomCalibrationEnabled\nvalue=0\n")), "{who} at the start: {text}");
            assert!(text.contains(&format!("speaker={who}\nkind=status\nname=RoomCalibrationEnabled\nvalue=1\n")), "{who} after the change: {text}");
        }
        assert!(text.contains("speaker=main\nkind=event\nname=SonarEnabled\nvalue=0\n") && text.contains("name=SonarCalibrationAvailable\nvalue=1\n"), "{text}");
        assert!(text.contains("kind=other\nfrom=event\nname=SonarNewThing\nlength=14\n") && !text.contains("SECRET-VALUE"), "{text}");
        assert!(text.contains("speaker=main\nkind=actions\nat=start\nnames=GetRoomCalibrationStatus, SetRoomCalibrationStatus\n") && text.contains("at=end\n"), "the service actions, names only: {text}");
        let said: Vec<String> = told.iter().map(Happened::text).collect();
        for label in ["Sub", "Left rear speaker", "Right rear speaker"] {
            assert_eq!(said.iter().filter(|t| t.starts_with(&format!("{label}: does not let us listen, so we ask it for its status instead."))).count(), 1, "{label} said once: {said:?}");
        }
        assert!(!said.iter().any(|t| t.contains("503") || t.contains("HTTP") || t.contains("can't listen")), "{said:?}");
        assert_eq!(watched.units.iter().map(|u| u.refused).collect::<Vec<_>>(), [false, true, true, true]);
        assert!(watched.units[1..].iter().all(|u| !u.heard && u.values > 0), "{:?}", watched.units);
        assert!(watched.units[0].others == ["SonarNewThing"], "{:?}", watched.units[0]);
        // the bonded speakers were tried again (slowly), and only ever read
        for f in &bonded {
            let seen = f.events.lock().unwrap().seen.len();
            assert!(seen >= 2, "tried again: {seen}");
            let actions = f.events.lock().unwrap().actions.clone();
            assert!(!actions.is_empty() && actions.iter().all(|a| a == "GetRoomCalibrationStatus"), "{actions:?}");
        }
        let after: Vec<HashMap<String, String>> = bonded.iter().map(state_of).collect();
        for (b, a) in before.iter().zip(&after) {
            let mut b = b.clone();
            b.insert("RoomCalibrationEnabled".into(), "1".into());
            assert_eq!(&b, a, "nothing on them was changed by us");
        }
        let _ = std::fs::remove_dir_all(store.dir().unwrap());
    }

    #[test]
    fn a_speaker_that_does_not_answer_is_named_and_the_other_is_still_watched() {
        let (bar, gone) = (Fake::start(), Fake::start());
        bar.first_rendering_notice(&notice(&[("RoomCalibrationID", "BAR-ID")]));
        gone.refuse_events("RenderingControl");
        let store = temp("refuses");
        let (bar_speaker, gone_speaker) = (bar.speaker(), gone.speaker());
        let (bar_events, gone_events) = (UpnpEvents::new(&bar.addr), UpnpEvents::new(&gone.addr));
        let units = [Unit { role: Role::Main, events: &bar_events, speaker: &bar_speaker }, Unit { role: Role::LeftRear, events: &gone_events, speaker: &gone_speaker }];
        // until the bar was heard and the other speaker was named
        let (watched, told) = watch_until(&units, &store, |told| {
            told.iter().any(|h| matches!(h, Happened::Value { speaker, .. } if speaker == "Main speaker")) && told.iter().any(|h| matches!(h, Happened::WontListen { speaker } if speaker == "Left rear speaker"))
        });
        let said: Vec<String> = told.iter().map(Happened::text).collect();
        assert_eq!(said.iter().filter(|t| t.starts_with("Left rear speaker: does not let us listen")).count(), 1, "named once: {said:?}");
        assert!(watched.tuning_came_in() && watched.units[0].heard && !watched.units[1].heard);
        assert_eq!(bar.live_subs() + gone.live_subs(), 0);
        let _ = std::fs::remove_dir_all(store.dir().unwrap());
    }
}

mod tuning_save {
    use super::*;
    use sonostune::app::ports::TuningStore;
    use sonostune::app::tuning;
    use sonostune::domain::tuning::Tuning;

    fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    fn esc(s: &str) -> String {
        s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
    }

    /// MADE UP: a RenderingControl notice like the speaker's, with invented tuning values.
    fn notice(fields: &[(&str, &str)]) -> String {
        let mut doc = String::from("<Event xmlns=\"urn:schemas-upnp-org:metadata-1-0/RCS/\"><InstanceID val=\"0\"><Volume channel=\"Master\" val=\"33\"/>");
        for (k, v) in fields {
            doc += &format!("<{k} val=\"{}\"/>", esc(v));
        }
        doc += "</InstanceID></Event>";
        format!("<e:propertyset xmlns:e=\"urn:schemas-upnp-org:event-1-0\"><e:property><LastChange>{}</LastChange></e:property></e:propertyset>", esc(&doc))
    }

    const COEFFICIENTS: &str = "MADE_UP 0.1,-0.2;a&b <c> \"d\" 'e' &lt;";

    fn made_up() -> Vec<(&'static str, &'static str)> {
        vec![("RoomCalibrationID", "MADE-UP-ID-1"), ("RoomCalibrationCoefficients", COEFFICIENTS), ("RoomCalibrationCalibrationMode", "MADE_UP_MODE"), ("RoomCalibrationEnabled", "1")]
    }

    fn files_in(store: &FileStore) -> Vec<PathBuf> {
        std::fs::read_dir(store.tuning_dir().unwrap()).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default()
    }

    fn state_of(f: &Fake) -> HashMap<String, String> {
        f.store.lock().unwrap().clone()
    }

    fn actions(f: &Fake) -> Vec<String> {
        f.events.lock().unwrap().actions.clone()
    }

    fn temp(tag: &str) -> FileStore {
        let d = std::env::temp_dir().join(format!("sonostune-it-tuning-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        FileStore::at(d)
    }

    #[test]
    fn a_save_writes_one_dated_file_and_changes_nothing_on_the_speaker() {
        let f = Fake::start();
        f.first_rendering_notice(&notice(&made_up()));
        let (store, speaker) = (temp("save"), f.speaker());
        f.events.lock().unwrap().actions.clear();
        let before = state_of(&f);
        let saved = tuning::save(&speaker, &UpnpEvents::new(&f.addr), &store, 1_000_000_000, secs(5)).unwrap();

        assert!(saved.warnings.is_empty(), "{:?}", saved.warnings);
        assert_eq!(files_in(&store), std::slice::from_ref(&saved.path));
        assert!(saved.path.ends_with("tuning-20010909-014640.txt"));
        let t = store.load_tuning(&saved.path).unwrap();
        assert_eq!((t.id(), t.coefficients(), t.mode()), (Some("MADE-UP-ID-1"), Some(COEFFICIENTS), Some("MADE_UP_MODE")));
        assert!(t.event.iter().any(|f| f.name == "RoomCalibrationEnabled" && f.value == "1"));
        assert_eq!((t.room.as_str(), t.model.as_str(), t.software.as_str()), ("Fake Room", "Made Up Bar", "99.9-12345"));
        let status: Vec<(&str, &str)> = t.status.iter().map(|f| (f.name.as_str(), f.value.as_str())).collect();
        assert_eq!(status, [("RoomCalibrationEnabled", "1"), ("RoomCalibrationAvailable", "1")]);
        assert_eq!(saved.tuning.summary(), format!("Calibration ID: yes. Coefficients: {} characters. Mode: MADE_UP_MODE.", COEFFICIENTS.chars().count()));

        // nothing else was sent: one question about the tuning status, and only RenderingControl notices were asked for
        assert_eq!(actions(&f), ["GetRoomCalibrationStatus"]);
        assert_eq!(state_of(&f), before, "no setting moved");
        let methods: Vec<String> = f.events.lock().unwrap().seen.iter().map(|(m, p, _)| format!("{m} {p}")).collect();
        assert_eq!(methods, ["SUBSCRIBE /MediaRenderer/RenderingControl/Event", "UNSUBSCRIBE /MediaRenderer/RenderingControl/Event"]);
        assert_eq!(f.live_subs(), 0, "and it said goodbye");
        let _ = std::fs::remove_dir_all(store.dir().unwrap());
    }

    #[test]
    fn with_no_notice_nothing_is_saved_and_the_advice_is_given() {
        let f = Fake::start();
        let store = temp("silent");
        let started = std::time::Instant::now();
        let err = tuning::save(&f.speaker(), &UpnpEvents::new(&f.addr), &store, 1, Duration::from_millis(400)).err().unwrap().to_string();
        assert!(err.contains("no notice") && err.contains("Allow incoming connections"), "{err}");
        assert!(started.elapsed() < secs(4));
        assert!(files_in(&store).is_empty());
        assert_eq!(f.live_subs(), 0);
    }

    #[test]
    fn a_saved_file_goes_back_exactly_as_saved() {
        let f = Fake::start();
        f.first_rendering_notice(&notice(&made_up()));
        let store = temp("restore");
        let saved = tuning::save(&f.speaker(), &UpnpEvents::new(&f.addr), &store, 1_000_000_000, secs(5)).unwrap();
        // through the file, not from memory
        let loaded = store.load_tuning(&saved.path).unwrap();
        assert!(f.store.lock().unwrap().get("CalibrationID").is_none());

        f.speaker().restore_room_calibration(&loaded).unwrap();
        assert_eq!(f.get("CalibrationID"), "MADE-UP-ID-1");
        assert_eq!(f.get("CalibrationCoefficients"), COEFFICIENTS);
        assert_eq!(f.get("CalibrationMode"), "MADE_UP_MODE");
        let sent = f.get("body:SetRoomCalibrationX");
        assert!(sent.contains("<InstanceID>0</InstanceID>") && sent.contains("<CalibrationID>MADE-UP-ID-1</CalibrationID>"), "{sent}");
        let _ = std::fs::remove_dir_all(store.dir().unwrap());
    }

    /// MADE UP: like `notice`, but each value is the text exactly as written in the attribute.
    fn notice_raw(fields: &[(&str, &str)]) -> String {
        let mut doc = String::from("<Event xmlns=\"urn:schemas-upnp-org:metadata-1-0/RCS/\"><InstanceID val=\"0\">");
        for (k, v) in fields {
            doc += &format!("<{k} val=\"{v}\"/>");
        }
        doc += "</InstanceID></Event>";
        format!("<e:propertyset xmlns:e=\"urn:schemas-upnp-org:event-1-0\"><e:property><LastChange>{}</LastChange></e:property></e:propertyset>", esc(&doc))
    }

    #[test]
    fn numeric_references_survive_the_file_and_the_restore_byte_for_byte() {
        let f = Fake::start();
        let raw = "MADE_UP&#10;line two&#x41;&#65; &amp;lt; &quot;q&quot; end";
        f.first_rendering_notice(&notice_raw(&[("RoomCalibrationID", "MADE-UP-ID-2"), ("RoomCalibrationCoefficients", raw), ("RoomCalibrationCalibrationMode", "M&#x26;M")]));
        let store = temp("numeric");
        let saved = tuning::save(&f.speaker(), &UpnpEvents::new(&f.addr), &store, 1_000_000_000, secs(5)).unwrap();
        assert!(saved.warnings.is_empty(), "{:?}", saved.warnings);
        let loaded = store.load_tuning(&saved.path).unwrap();
        assert_eq!(loaded.coefficients(), Some("MADE_UP\nline twoAA &lt; \"q\" end"), "read for people");
        assert_eq!(loaded, saved.tuning);

        f.speaker().restore_room_calibration(&loaded).unwrap();
        let sent = f.get("body:SetRoomCalibrationX");
        assert!(sent.contains(&format!("<Coefficients>{raw}</Coefficients>")), "{sent}");
        assert!(sent.contains("<CalibrationMode>M&#x26;M</CalibrationMode>"), "{sent}");
        let _ = std::fs::remove_dir_all(store.dir().unwrap());
    }

    #[test]
    fn a_notice_over_the_cap_is_reported_with_its_size_and_nothing_is_saved() {
        let f = Fake::start();
        let body = format!("<e:propertyset>{}</e:propertyset>", "a".repeat(1024 * 1024 + 5000));
        let size = body.len();
        f.first_rendering_notice(&body);
        let store = temp("big");
        let err = tuning::save(&f.speaker(), &UpnpEvents::new(&f.addr), &store, 1, Duration::from_millis(1500)).err().unwrap().to_string();
        assert!(err.contains(&format!("a notice of {} KB, more than the 1024 KB we accept", size.div_ceil(1024))) && err.contains("issues/51"), "{err}");
        assert!(!err.contains("firewall"));
        assert!(files_in(&store).is_empty());
        assert_eq!(f.live_subs(), 0);
    }

    #[test]
    fn a_tuning_with_a_missing_value_sends_nothing() {
        let f = Fake::start();
        let field = |name: &str, v: &str| sonostune::domain::tuning::Field { name: name.into(), value: v.into(), raw: v.into() };
        let t = Tuning { event: vec![field("RoomCalibrationID", "MADE-UP"), field("RoomCalibrationCalibrationMode", "M")], ..Tuning::default() };
        assert!(f.speaker().restore_room_calibration(&t).is_err());
        assert!(!actions(&f).iter().any(|a| a.starts_with("Set")));
        assert_eq!(f.get("body:SetRoomCalibrationX"), "");
    }

    #[test]
    fn show_reads_a_saved_file_back_in_plain_words() {
        let f = Fake::start();
        f.first_rendering_notice(&notice(&made_up()));
        let store = temp("show");
        let saved = tuning::save(&f.speaker(), &UpnpEvents::new(&f.addr), &store, 1_000_000_000, secs(5)).unwrap();
        let text = tuning::show(&store, &saved.path).unwrap();
        assert!(text.contains("Fake Room") && text.contains("MADE-UP-ID-1") && text.contains("2001-09-09T01:46:40Z") && text.contains("Made Up Bar"), "{text}");
        let _ = std::fs::remove_dir_all(store.dir().unwrap());
    }
}

// ---- editing the speaker's queue ----

/// One track as the speaker lists it in Q:0.
fn queue_item(n: usize, title: &str, secs: &str) -> String {
    format!(
        "<item id=\"Q:0/{n}\" parentID=\"Q:0\" restricted=\"true\"><res protocolInfo=\"x-file-cifs:*:audio/mpeg:*\" duration=\"{secs}\">x-file-cifs://nas/{n}.mp3</res><dc:title>{}</dc:title><upnp:class>object.item.audioItem.musicTrack</upnp:class><dc:creator>Artist {n}</dc:creator><upnp:album>Album</upnp:album></item>",
        escape(title)
    )
}

fn queue_of(fake: &Fake, n: usize, update: &str) {
    let items: Vec<String> = (1..=n).map(|i| queue_item(i, &format!("Song {i} & co"), "0:03:05")).collect();
    fake.set("lib:Q:0", &items.join("\n"));
    fake.set("QueueSize", &n.to_string());
    fake.set("QueueUpdateID", update);
}

/// The arguments inside one action's envelope, as sent.
fn args_of(action: &str, envelope: &str) -> String {
    let open = envelope.find(&format!("<u:{action} ")).unwrap();
    let from = open + envelope[open..].find('>').unwrap() + 1;
    envelope[from..envelope.find(&format!("</u:{action}>")).unwrap()].to_string()
}

/// The queue changes the speaker accepted, each as "Action arguments".
fn edits(fake: &Fake) -> Vec<String> {
    fake.get("QueueEdits").lines().map(|l| {
        let (action, envelope) = l.split_once(' ').unwrap();
        format!("{action} {}", args_of(action, envelope))
    }).collect()
}

#[test]
fn the_queue_is_read_page_by_page_with_everything_asked_for_and_the_update_id() {
    let fake = Fake::start();
    let sp = fake.speaker();
    queue_of(&fake, 5, "7");
    fake.set("pagemax", "2");
    let s = queue_edit::read(&sp).unwrap();
    assert_eq!((s.tracks.len(), s.update_id, s.current), (5, 7, None));
    assert_eq!((s.tracks[0].title.as_str(), s.tracks[0].artist.as_str()), ("Song 1 & co", "Artist 1"));
    assert_eq!(s.tracks[4].duration, Some(Duration::from_secs(185)));
    let asked = fake.get("bodies:Browse");
    let starts: Vec<&str> = asked.lines().filter_map(|b| b.split("<StartingIndex>").nth(1)).map(|r| r.split('<').next().unwrap()).collect();
    assert_eq!(starts, ["0", "2", "4"], "asked again from where the last page ended");
    assert!(asked.lines().all(|b| b.contains("<ObjectID>Q:0</ObjectID>") && b.contains("<Filter>*</Filter>")), "{asked}");
}

#[test]
fn the_track_that_plays_is_marked_only_while_the_speaker_plays_from_its_queue() {
    let fake = Fake::start();
    let sp = fake.speaker();
    queue_of(&fake, 4, "1");
    fake.set("Track", "3");
    assert_eq!(queue_edit::read(&sp).unwrap().current, None, "the fake starts on something else");
    fake.set("MediaURI", "x-rincon-queue:RINCON_FAKE01400#0");
    assert_eq!(queue_edit::read(&sp).unwrap().current, Some(3));
    fake.set("Track", "0");
    assert_eq!(queue_edit::read(&sp).unwrap().current, None);
}

#[test]
fn each_change_goes_out_in_the_speakers_words_with_the_update_id_of_the_last_read() {
    let fake = Fake::start();
    let sp = fake.speaker();
    queue_of(&fake, 8, "7");
    let read = || queue_edit::read(&sp).unwrap();

    queue_edit::remove(&sp, &read(), parse_block("3").unwrap()).unwrap();
    queue_edit::remove(&sp, &read(), parse_block("2-4").unwrap()).unwrap();
    queue_edit::move_track(&sp, &read(), 5, 2).unwrap();
    queue_edit::move_track(&sp, &read(), 1, 8).unwrap();
    let sent = edits(&fake);
    assert_eq!(sent.len(), 4, "{sent:?}");
    assert_eq!(sent[0], "RemoveTrackFromQueue <InstanceID>0</InstanceID><ObjectID>Q:0/3</ObjectID><UpdateID>7</UpdateID>");
    assert_eq!(sent[1], "RemoveTrackRangeFromQueue <InstanceID>0</InstanceID><UpdateID>8</UpdateID><StartingIndex>2</StartingIndex><NumberOfTracks>3</NumberOfTracks>");
    assert_eq!(sent[2], "ReorderTracksInQueue <InstanceID>0</InstanceID><StartingIndex>5</StartingIndex><NumberOfTracks>1</NumberOfTracks><InsertBefore>2</InsertBefore><UpdateID>9</UpdateID>");
    assert!(sent[3].contains("<StartingIndex>1</StartingIndex>") && sent[3].contains("<InsertBefore>9</InsertBefore>") && sent[3].contains("<UpdateID>10</UpdateID>"), "{}", sent[3]);
    assert!(sent.iter().all(|b| !b.contains("<UpdateID>0<")), "never 0: that would switch the check off");
}

#[test]
fn a_queue_changed_in_the_sonos_app_is_refused_by_the_speaker_and_we_say_so() {
    let fake = Fake::start();
    let sp = fake.speaker();
    queue_of(&fake, 5, "7");
    let seen = queue_edit::read(&sp).unwrap();
    fake.set("QueueUpdateID", "8"); // someone used the Sonos app
    for e in [queue_edit::remove(&sp, &seen, parse_block("2").unwrap()).unwrap_err(), queue_edit::move_track(&sp, &seen, 4, 1).unwrap_err()] {
        assert_eq!(e.to_string(), "The queue changed in the Sonos app. Run sonostune queue to look again, then retry.");
    }
    assert!(fake.get("QueueEdits").is_empty(), "the speaker changed nothing");
    // the speaker was sent the old number; looking again and retrying works
    queue_edit::remove(&sp, &queue_edit::read(&sp).unwrap(), parse_block("2").unwrap()).unwrap();
    assert!(fake.get("QueueEdits").contains("<UpdateID>8</UpdateID>"));
}

#[test]
fn a_speaker_that_fails_for_another_reason_is_not_said_to_have_changed() {
    let fake = Fake::start();
    let sp = fake.speaker();
    queue_of(&fake, 3, "7");
    let seen = queue_edit::read(&sp).unwrap();
    fake.set("fail:RemoveTrackFromQueue", "1");
    let e = queue_edit::remove(&sp, &seen, parse_block("1").unwrap()).unwrap_err().to_string();
    assert!(e.contains("said no") && !e.contains("changed in the Sonos app") && !e.contains("HTTP"), "{e}");
}

#[test]
fn playing_a_track_switches_to_the_queue_seeks_to_its_number_and_plays() {
    let fake = Fake::start();
    let sp = fake.speaker();
    queue_of(&fake, 6, "1");
    let said = queue_edit::play(&sp, &queue_edit::read(&sp).unwrap(), 4).unwrap();
    assert_eq!(said, "Playing track 4 (\"Artist 4 - Song 4 & co\") from the queue in Fake Room.");
    assert_eq!(calls(&fake), ["SeekTrack:4"]);
    assert_eq!(fake.get("MediaURI"), "x-rincon-queue:RINCON_FAKE01400#0");
    assert_eq!(fake.get("TransportState"), "PLAYING");
    assert!(fake.get("last:SetAVTransportURI").contains("x-rincon-queue:RINCON_FAKE01400#0"));
}

#[test]
fn saving_sends_the_name_escaped_with_an_empty_object_id_and_clearing_empties() {
    let fake = Fake::start();
    let sp = fake.speaker();
    queue_of(&fake, 3, "1");
    let said = queue_edit::save(&sp, "Rock & <roll>").unwrap();
    assert!(said.contains("(3 tracks)"), "{said}");
    assert_eq!(args_of("SaveQueue", &fake.get("body:SaveQueue")), "<InstanceID>0</InstanceID><Title>Rock &amp; &lt;roll&gt;</Title><ObjectID></ObjectID>");
    assert_eq!(queue_edit::emptying(&sp).unwrap().tracks, 3);
    assert!(fake.get("QueueCalls").is_empty(), "asking changes nothing");
    queue_edit::clear(&sp, "Fake Room").unwrap();
    assert_eq!(calls(&fake), ["RemoveAllTracksFromQueue:0"]);
    fake.set("lib:Q:0", ""); // the fake keeps the listed tracks apart from its count
    assert!(queue_edit::save(&sp, "Mix").unwrap_err().to_string().contains("nothing to save"), "the queue is empty now");
}

// playing to a room that follows another: everything direct goes to the room that leads the group

mod group_leader {
    use super::*;
    use sonostune::adapters::upnp::leading;
    use sonostune::app::playlist::{ListPlayer, Step};
    use sonostune::app::ports::{Probe, Web, WebPage};
    use std::time::Instant;

    /// Fake Room follows Kitchen, which leads. `kitchen` is where Kitchen's own Location says it is (None: it says nothing).
    fn kitchen_leads(member_addr: &str, kitchen: Option<&str>) -> String {
        let at = kitchen.map(|a| format!(r#" Location="http://{a}/xml/device_description.xml""#)).unwrap_or_default();
        format!(
            r#"<ZoneGroupState><ZoneGroups><ZoneGroup Coordinator="RINCON_KITCHEN" ID="RINCON_KITCHEN:1"><ZoneGroupMember UUID="RINCON_KITCHEN"{at} ZoneName="Kitchen"/><ZoneGroupMember UUID="RINCON_FAKE01400" Location="http://{member_addr}/xml/device_description.xml" ZoneName="Fake Room"><Satellite UUID="RINCON_SUB" Location="http://192.0.2.50:1400/xml/device_description.xml" ZoneName="Fake Room" Invisible="1"/></ZoneGroupMember></ZoneGroup></ZoneGroups></ZoneGroupState>"#
        )
    }

    struct Rooms(Vec<Player>);
    impl Network for Rooms {
        fn find(&self) -> sonostune::R<Vec<Player>> {
            Ok(self.0.clone())
        }
        fn resolve(&self, _: &str) -> sonostune::R<Player> {
            Err("not used".into())
        }
    }

    /// A network that must not be searched: the layout of the room itself names the leader.
    struct NoSearch;
    impl Network for NoSearch {
        fn find(&self) -> sonostune::R<Vec<Player>> {
            panic!("the layout of the room itself was enough")
        }
        fn resolve(&self, _: &str) -> sonostune::R<Player> {
            panic!("not used")
        }
    }

    /// The member's own fake, the fake that stands in for Kitchen (the leader) and the network, which is never searched
    /// because both layouts say where Kitchen is.
    fn grouped(leader: Fake) -> (Fake, Fake, NoSearch) {
        let member = Fake::start();
        for f in [&member, &leader] {
            f.set("Layout", &kitchen_leads(&member.addr, Some(&leader.addr)));
        }
        (member, leader, NoSearch)
    }

    /// Like `grouped`, but the layout doesn't say where Kitchen is, so the network is searched.
    fn grouped_unlocated(leader: Fake) -> (Fake, Fake, Rooms) {
        let member = Fake::start();
        let kitchen = Player { address: leader.addr.clone(), uuid: "RINCON_KITCHEN".into(), room: "Kitchen".into() };
        for f in [&member, &leader] {
            f.set("Layout", &kitchen_leads(&member.addr, None));
        }
        let rooms = Rooms(vec![member.player(), kitchen]);
        (member, leader, rooms)
    }

    /// What was asked of the member's fake: only questions, never a change.
    fn only_asked(f: &Fake) {
        let acts = f.events.lock().unwrap().actions.clone();
        assert!(acts.iter().all(|a| a.starts_with("Get")), "the member was asked to change something: {acts:?}");
        assert_eq!(f.get("last:SetAVTransportURI"), "");
    }

    fn the_leader(rooms: &dyn Network, member: &Fake) -> (UpnpSpeaker, Lead) {
        let (sp, lead) = leading(rooms, member.speaker()).unwrap();
        assert_eq!(sp.player().room, "Kitchen");
        (sp, lead)
    }

    #[test]
    fn the_line_names_what_plays_and_the_leader_first_then_the_room_we_picked() {
        let (member, _, rooms) = grouped(Fake::start());
        let lead = the_leader(&rooms, &member).1;
        assert_eq!(lead.playing("song.flac").as_deref(), Some("Playing song.flac in Kitchen and Fake Room."));
        assert_eq!(lead.queue().as_deref(), Some("Using Kitchen's queue, because Fake Room plays together with Kitchen."));
        only_asked(&member);
    }

    #[test]
    fn the_leader_is_found_in_the_layout_and_the_network_is_searched_only_when_that_does_not_say() {
        // grouped() panics if the network is searched
        let (member, _, rooms) = grouped(Fake::start());
        the_leader(&rooms, &member);
        let (member, _, rooms) = grouped_unlocated(Fake::start());
        the_leader(&rooms, &member);
        only_asked(&member);
    }

    #[test]
    fn a_room_that_leads_or_is_alone_keeps_its_own_speaker() {
        let f = Fake::start();
        let rooms = Rooms(vec![f.player()]);
        let (sp, lead) = leading(&rooms, f.speaker()).unwrap();
        assert_eq!((sp.player().room.as_str(), lead.playing("x")), ("Fake Room", None), "alone: nothing to say");
        f.set("Layout", &grouped_layout(&f.addr));
        let (sp, lead) = leading(&rooms, f.speaker()).unwrap();
        assert_eq!((sp.player().room.as_str(), lead.playing("x").as_deref()), ("Fake Room", Some("Playing x in Fake Room and Kitchen.")), "leading a group: the whole group plays");
        assert_eq!(lead.queue(), None);
    }

    #[test]
    fn a_favourite_added_from_a_room_that_follows_another_goes_to_the_leaders_queue_and_the_member_is_only_asked() {
        use sonostune::app::favourites::Place;
        let (member, kitchen, rooms) = grouped(stocked());
        kitchen.set("QueueSize", "4");
        member.set("QueueSize", "7");
        let mut told = Vec::new();
        let said = sonostune::ui::cli::add_to_queue(&rooms, member.speaker(), true, "2", Place::End, &mut |l| told.push(l.to_string())).unwrap();
        assert_eq!(told, ["Using Kitchen's queue, because Fake Room plays together with Kitchen."], "said before the result, not inside it");
        assert!(said.starts_with("Added "), "{said}");
        let sent = kitchen.get("last:AddURIToQueue");
        assert_eq!(inner(&sent, "EnqueuedURI").map(|u| unescape(&u)).as_deref(), Some(SPOTIFY), "{sent}");
        assert_eq!(member.get("last:AddURIToQueue"), "", "nothing was added to the member's own queue");
        only_asked(&member);
        // a favourite that is not there is refused before anything is added, and the person was still told whose queue it is
        let mut told = Vec::new();
        assert!(sonostune::ui::cli::add_to_queue(&rooms, member.speaker(), true, "nothing like it", Place::End, &mut |l| told.push(l.to_string())).is_err());
        assert_eq!(told, ["Using Kitchen's queue, because Fake Room plays together with Kitchen."], "an error names the leader's room, so the note comes first");
    }

    #[test]
    fn next_without_a_track_number_names_the_flag_of_the_command_line_and_adds_nothing() {
        use sonostune::app::favourites::Place;
        let (member, kitchen, rooms) = grouped(stocked());
        kitchen.set("QueueSize", "4");
        kitchen.set("MediaURI", &the_leader(&rooms, &member).0.player().queue_uri());
        kitchen.set("Track", "0");
        let mut told = Vec::new();
        let e = sonostune::ui::cli::add_to_queue(&rooms, member.speaker(), true, "2", Place::Next, &mut |l| told.push(l.to_string())).unwrap_err().to_string();
        assert!(e.contains("Couldn't tell which track plays in Kitchen") && e.contains("Use --add to put it at the end"), "{e}");
        assert!(!e.contains("add to the queue"), "the words of the window: {e}");
        assert_eq!(told, ["Using Kitchen's queue, because Fake Room plays together with Kitchen."]);
        assert_eq!(kitchen.get("last:AddURIToQueue"), "", "nothing was added");
        assert_eq!(member.get("last:AddURIToQueue"), "");
    }

    #[test]
    fn a_file_is_played_by_the_leader_and_the_member_stays_in_the_group() {
        let (member, kitchen, rooms) = grouped(Fake::start());
        let (sp, _) = the_leader(&rooms, &member);
        let songs = Songs::new("lead-file", 1);
        let served = sonostune::app::play::play_file(&sp, &LocalServer, &songs.files()[0]).unwrap();
        let sent = kitchen.get("last:SetAVTransportURI");
        assert_eq!(inner(&sent, "CurrentURI").map(|u| unescape(&u)).as_deref(), Some(served.url()));
        assert_eq!(kitchen.get("TransportState"), "PLAYING");
        only_asked(&member);
        assert!(member.get("body:SetAVTransportURI").is_empty(), "no x-rincon join or leave either");
    }

    /// A web with a few links in it, so no test touches the network.
    struct Pages(Vec<(&'static str, Probe)>, Vec<(&'static str, &'static str)>);
    impl Web for Pages {
        fn probe(&self, link: &sonostune::domain::link::Link, _: std::time::Duration) -> sonostune::R<Probe> {
            self.0.iter().find(|(u, _)| *u == link.url).map(|(_, p)| p.clone()).ok_or_else(|| "nothing there".into())
        }
        fn read_playlist(&self, link: &sonostune::domain::link::Link, _: std::time::Duration) -> sonostune::R<WebPage> {
            self.1.iter().find(|(u, _)| *u == link.url).map(|(_, t)| WebPage { content_type: Some("audio/x-scpls".into()), text: t.to_string() }).ok_or_else(|| "nothing there".into())
        }
    }

    fn radio() -> Probe {
        Probe { content_type: Some("audio/mpeg".into()), station: Some("Jazz & Soul FM".into()) }
    }

    #[test]
    fn a_web_stream_is_sent_to_the_leader_as_radio_with_a_title_and_the_member_stays_in_the_group() {
        let (member, kitchen, rooms) = grouped(Fake::start());
        let (sp, lead) = the_leader(&rooms, &member);
        let web = Pages(vec![("http://s.example:8000/jazz", radio())], vec![]);
        let title = sonostune::app::web::play_link(&sp, &web, "http://s.example:8000/jazz").unwrap();
        assert_eq!(title, "Jazz & Soul FM");
        let sent = kitchen.get("last:SetAVTransportURI");
        assert_eq!(inner(&sent, "CurrentURI").map(|u| unescape(&u)).as_deref(), Some("x-rincon-mp3radio://s.example:8000/jazz"));
        let meta = inner(&sent, "CurrentURIMetaData").map(|m| unescape(&m)).unwrap();
        assert!(meta.contains("<dc:title>Jazz &amp; Soul FM</dc:title>") && meta.contains("object.item.audioItem.audioBroadcast"), "{meta}");
        assert_eq!(kitchen.get("TransportState"), "PLAYING");
        assert_eq!(lead.playing(&title).as_deref(), Some("Playing Jazz & Soul FM in Kitchen and Fake Room."));
        only_asked(&member);
        assert!(member.get("body:SetAVTransportURI").is_empty(), "no x-rincon join or leave either");
    }

    #[test]
    fn a_song_link_is_sent_as_it_is_with_a_track_description_and_a_playlist_gives_its_first_stream() {
        let f = Fake::start();
        let web = Pages(
            vec![("https://s.example/dir/so_what.mp3", Probe::default()), ("http://s.example:9000/jazz", radio())],
            vec![("http://s.example/list.pls", "[playlist]\nFile1=http://s.example:9000/jazz\n")],
        );
        sonostune::app::web::play_link(&f.speaker(), &web, "https://s.example/dir/so_what.mp3").unwrap();
        let sent = f.get("last:SetAVTransportURI");
        assert_eq!(inner(&sent, "CurrentURI").map(|u| unescape(&u)).as_deref(), Some("https://s.example/dir/so_what.mp3"));
        let meta = inner(&sent, "CurrentURIMetaData").map(|m| unescape(&m)).unwrap();
        assert!(meta.contains("<dc:title>so what</dc:title>") && meta.contains("musicTrack"), "{meta}");

        sonostune::app::web::play_link(&f.speaker(), &web, "http://s.example/list.pls").unwrap();
        assert_eq!(inner(&f.get("last:SetAVTransportURI"), "CurrentURI").map(|u| unescape(&u)).as_deref(), Some("x-rincon-mp3radio://s.example:9000/jazz"));
    }

    #[test]
    fn an_https_stream_keeps_its_scheme_and_is_still_described_as_a_station() {
        let f = Fake::start();
        let web = Pages(vec![("https://s.example/jazz", radio())], vec![]);
        sonostune::app::web::play_link(&f.speaker(), &web, "https://s.example/jazz").unwrap();
        let sent = f.get("last:SetAVTransportURI");
        assert_eq!(inner(&sent, "CurrentURI").map(|u| unescape(&u)).as_deref(), Some("https://s.example/jazz"));
        let meta = inner(&sent, "CurrentURIMetaData").map(|m| unescape(&m)).unwrap();
        assert!(meta.contains("audioBroadcast"), "{meta}");
    }

    #[test]
    fn a_web_page_is_refused_before_the_speaker_hears_anything() {
        let f = Fake::start();
        let web = Pages(vec![("http://s.example/", Probe { content_type: Some("text/html".into()), station: None })], vec![]);
        for link in ["http://s.example/", "ftp://s.example/a.mp3", "http://gone.example/live"] {
            assert!(sonostune::app::web::play_link(&f.speaker(), &web, link).is_err(), "{link}");
        }
        only_asked(&f);
    }

    #[test]
    fn a_list_plays_on_the_leader_and_a_takeover_is_seen_there() {
        let (member, kitchen, rooms) = grouped(Fake::start());
        let (sp, _) = the_leader(&rooms, &member);
        let songs = Songs::new("lead-list", 2);
        let (mut list, first) = ListPlayer::start(&sp, &LocalServer, songs.files(), Instant::now()).unwrap();
        assert!(matches!(first, Step::Started { number: 1, .. }), "{first:?}");
        assert!(kitchen.get("MediaURI").starts_with("http://"));
        // someone picks other music on the leader; the member's own source is never looked at
        kitchen.set("MediaURI", "x-sonos-spotify:abc");
        kitchen.set("TransportState", "PLAYING");
        let mut step = Step::Same;
        for n in 0..8 {
            step = list.poll(&sp, &LocalServer, Instant::now() + Duration::from_secs(n)).unwrap();
            if step.is_over() {
                break;
            }
        }
        assert!(step.is_over(), "{step:?}");
        assert_eq!(kitchen.get("MediaURI"), "x-sonos-spotify:abc", "their music is left alone");
        only_asked(&member);
    }

    #[test]
    fn stopping_a_list_stops_the_leader() {
        let (member, kitchen, rooms) = grouped(Fake::start());
        let (sp, _) = the_leader(&rooms, &member);
        let songs = Songs::new("lead-stop", 2);
        let (mut list, _) = ListPlayer::start(&sp, &LocalServer, songs.files(), Instant::now()).unwrap();
        assert!(list.quit(&sp).unwrap().is_over());
        assert_eq!(kitchen.get("TransportState"), "STOPPED");
        only_asked(&member);
    }

    #[test]
    fn a_radio_favourite_is_pointed_at_the_leader() {
        let (member, kitchen, rooms) = grouped(stocked());
        let (sp, _) = the_leader(&rooms, &member);
        let list = favourites::favourites(&sp).unwrap();
        assert_eq!(favourites::start(&sp, &list[0], false).unwrap(), Started::Playing);
        let sent = kitchen.get("last:SetAVTransportURI");
        assert_eq!(inner(&sent, "CurrentURI").map(|u| unescape(&u)).as_deref(), Some(RADIO));
        only_asked(&member);
    }

    #[test]
    fn a_playlist_goes_in_the_leaders_queue_and_the_question_names_the_leader() {
        let (member, kitchen, rooms) = grouped(stocked());
        let (sp, _) = the_leader(&rooms, &member);
        kitchen.set("QueueSize", "5");
        let list = favourites::favourites(&sp).unwrap();
        let Started::Replaces(r) = favourites::start(&sp, &list[1], false).unwrap() else { panic!("five songs would go, so it must ask") };
        assert_eq!(r.question(), "This replaces the queue in Kitchen (5 tracks). Go on? [y/N]");
        assert_eq!(kitchen.get("cleared"), "");
        assert_eq!(favourites::start(&sp, &list[1], true).unwrap(), Started::Playing);
        assert_eq!(kitchen.get("cleared"), "1");
        assert_eq!(inner(&kitchen.get("last:SetAVTransportURI"), "CurrentURI").as_deref(), Some("x-rincon-queue:RINCON_KITCHEN#0"));
        only_asked(&member);
    }

    #[test]
    fn a_queue_goes_to_the_leader_instead_of_being_refused() {
        let (member, kitchen, rooms) = grouped(Fake::start());
        // asked of the member, as before: refused, nothing sent
        let songs = Songs::new("lead-queue", 3);
        let e = queue::load(&member.speaker(), &LocalServer, &FileTags, &songs.files(), Mode::Replace).map(|_| ()).unwrap_err().to_string();
        assert!(e.contains("plays together with another room"), "{e}");
        only_asked(&member);
        // asked of the leader: its queue, its question
        let (sp, _) = the_leader(&rooms, &member);
        kitchen.set("QueueSize", "7");
        let ask = queue::prepare(&sp, Mode::Replace, false).unwrap().unwrap();
        assert_eq!(ask.question(), "This replaces the queue in Kitchen (7 tracks). Go on? [y/N]");
        let mut player = queue::load(&sp, &LocalServer, &FileTags, &songs.files(), Mode::Replace).unwrap();
        assert_eq!(calls(&kitchen), ["RemoveAllTracksFromQueue:0", "AddMultipleURIsToQueue:3", "SeekTrack:1"]);
        assert_eq!(kitchen.get("MediaURI"), "x-rincon-queue:RINCON_KITCHEN#0");
        assert_eq!(player.poll(&sp).unwrap(), queue::QStep::Same);
        // a takeover on the leader ends the sharing; stopping would stop the leader
        kitchen.set("MediaURI", "x-sonos-spotify:abc");
        let mut step = queue::QStep::Same;
        for _ in 0..4 {
            step = player.poll(&sp).unwrap();
        }
        assert!(step.is_over());
        only_asked(&member);
    }

    #[test]
    fn adding_to_the_leaders_queue_leaves_what_plays_alone() {
        let (member, kitchen, rooms) = grouped(Fake::start());
        let (sp, _) = the_leader(&rooms, &member);
        let songs = Songs::new("lead-add", 2);
        let before = kitchen.get("MediaURI");
        let _player = queue::load(&sp, &LocalServer, &FileTags, &songs.files(), Mode::Add).unwrap();
        assert_eq!(calls(&kitchen), ["AddMultipleURIsToQueue:2"]);
        assert_eq!(kitchen.get("MediaURI"), before);
        only_asked(&member);
    }

    #[test]
    fn a_leader_that_cannot_be_found_is_refused_and_nothing_is_sent() {
        let (member, kitchen, _) = grouped(Fake::start());
        // the layout has no address for Kitchen and the network doesn't know it either
        for f in [&member, &kitchen] {
            f.set("Layout", &kitchen_leads(&member.addr, None));
        }
        let nobody = Rooms(vec![member.player()]);
        let e = leading(&nobody, member.speaker()).map(|_| ()).unwrap_err().to_string();
        assert!(e.contains("Couldn't find the room that leads the group Fake Room is in") && e.contains("try again"), "{e}");
        member.set("fail:GetZoneGroupState", "1");
        let e = leading(&Rooms(vec![member.player()]), member.speaker()).map(|_| ()).unwrap_err().to_string();
        assert!(e.contains("Couldn't check whether Fake Room plays together with another room"), "{e}");
        only_asked(&member);
        assert_eq!(kitchen.get("last:SetAVTransportURI"), "");
    }

    #[test]
    fn a_member_shows_and_presses_what_the_leader_plays() {
        let (member, kitchen, _) = grouped(Fake::start());
        spotify_playing(&kitchen);
        member.set("MediaURI", "x-rincon:RINCON_KITCHEN");
        member.set("TrackURI", "x-rincon:RINCON_KITCHEN");
        let sp = member.speaker();
        let open = |p: Player| -> Box<dyn Speaker> { Box::new(UpnpSpeaker::new(p)) };
        let ours = |_: &dyn Speaker| None;
        let nobody = || -> Vec<Player> { panic!("the layout of the room itself was enough") };
        // alone, the member has nothing to press
        assert_eq!(playback::now(&sp, None).unwrap().source, Source::Following("RINCON_KITCHEN".into()));
        let n = playback::now_following(&sp, &ours, &nobody, &open).unwrap();
        assert_eq!((n.source, n.title.as_str()), (Source::Spotify, "Tom & Jerry"));
        assert!(n.controls.pause && n.controls.next && n.controls.seek, "the window shows the buttons");
        let said = playback::act_following(&sp, &ours, &nobody, &open, Action::Pause).unwrap();
        assert_eq!(said, "paused Kitchen. Fake Room plays together with it.");
        assert_eq!(kitchen.get("TransportState"), "PAUSED_PLAYBACK");
        playback::act_following(&sp, &ours, &nobody, &open, Action::Next).unwrap();
        assert_eq!(kitchen.get("Pressed"), "next");
        playback::act_following(&sp, &ours, &nobody, &open, Action::Seek(Duration::from_secs(95))).unwrap();
        assert_eq!(kitchen.get("Pressed"), "seek 0:01:35");
        only_asked(&member);
    }
}

// ---------------------------------------------------------------- a music server (a NAS) on localhost

mod nas {
    use super::*;
    use sonostune::adapters::upnp::http::{get, CONNECT};
    use sonostune::adapters::upnp::mediaserver::{describe, split_location, UpnpMediaServer};
    use sonostune::app::library as music;
    use sonostune::app::ports::{MediaServer, SaidNo};
    use sonostune::domain::musicserver::{Node, Server};

    /// The most things it puts in one answer, whatever is asked.
    const CAP: usize = 7;
    const ALBUM: usize = 40;

    pub struct Nas {
        pub addr: String,
        /// Every Browse it was asked: "id start count".
        pub asked: Arc<Mutex<Vec<String>>>,
    }

    fn song(n: usize) -> String {
        format!(
            "<item id=\"a1/{n}\" parentID=\"a1\" restricted=\"1\"><dc:title>Song {n:02} &amp; more</dc:title><dc:creator>The Band</dc:creator><upnp:album>Live</upnp:album>\
<upnp:originalTrackNumber>{n}</upnp:originalTrackNumber><upnp:class>object.item.audioItem.musicTrack</upnp:class>\
<res protocolInfo=\"http-get:*:audio/flac:DLNA.ORG_PN=FLAC\" duration=\"0:03:{n:02}.000\">http://NAS/music/track{n:02}.flac</res></item>"
        )
    }

    /// The children of an id, as DIDL items and containers.
    fn children(id: &str, addr: &str) -> Option<Vec<String>> {
        Some(match id {
            "0" => vec!["<container id=\"albums\" parentID=\"0\" childCount=\"1\"><dc:title>Albums</dc:title><upnp:class>object.container</upnp:class></container>".into()],
            "albums" => vec!["<container id=\"a1\" parentID=\"albums\" childCount=\"40\"><dc:title>Live at the Fake</dc:title><upnp:class>object.container.album.musicAlbum</upnp:class></container>".into()],
            "a1" => {
                let mut v: Vec<String> = (1..=ALBUM).map(|n| song(n).replace("http://NAS", &format!("http://{addr}"))).collect();
                // a picture in the middle of the album is left out, and doesn't shift the order
                v.insert(5, "<item id=\"a1/pic\" parentID=\"a1\"><dc:title>Cover</dc:title><upnp:class>object.item.imageItem.photo</upnp:class><res protocolInfo=\"http-get:*:image/jpeg:*\">http://x/c.jpg</res></item>".into());
                v
            }
            _ => return None,
        })
    }

    impl Nas {
        pub fn start() -> Nas {
            let listener = super::bind_local();
            let addr = listener.local_addr().unwrap().to_string();
            let asked: Arc<Mutex<Vec<String>>> = Arc::default();
            let (a2, k2) = (addr.clone(), asked.clone());
            thread::spawn(move || {
                for (n, conn) in listener.incoming().flatten().enumerate() {
                    let (a, k) = (a2.clone(), k2.clone());
                    thread::spawn(move || serve(conn, &a, &k, n % 2 == 1));
                }
            });
            Nas { addr, asked }
        }

        /// What the network search would do after an answer: read the description and open the server.
        pub fn open(&self) -> (Server, UpnpMediaServer) {
            let (address, path) = split_location(&format!("http://{}/desc.xml", self.addr)).unwrap();
            let xml = get(&address, &path, CONNECT).unwrap();
            let server = describe(&address, &path, &xml).expect("a music server");
            (server.clone(), UpnpMediaServer::new(server))
        }
    }

    fn serve(conn: TcpStream, addr: &str, asked: &Arc<Mutex<Vec<String>>>, chunked: bool) {
        let mut r = BufReader::new(conn.try_clone().unwrap());
        let mut line = String::new();
        if r.read_line(&mut line).is_err() {
            return;
        }
        let mut len = 0usize;
        loop {
            let mut h = String::new();
            if r.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" {
                break;
            }
            if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                len = v.trim().parse().unwrap_or(0);
            }
        }
        let mut body = vec![0u8; len];
        let _ = r.read_exact(&mut body);
        let body = String::from_utf8_lossy(&body).to_string();
        let (code, xml) = if line.starts_with("GET /desc.xml") {
            (200, String::from(
                "<root xmlns=\"urn:schemas-upnp-org:device-1-0\"><device><deviceType>urn:schemas-upnp-org:device:MediaServer:1</deviceType><friendlyName>Fake NAS</friendlyName>\
<manufacturer>Made Up</manufacturer><UDN>uuid:nas-1</UDN><serviceList><service><serviceType>urn:schemas-upnp-org:service:ConnectionManager:1</serviceType><controlURL>ctl/CM</controlURL></service>\
<service><serviceType>urn:schemas-upnp-org:service:ContentDirectory:1</serviceType><controlURL>ctl/ContentDir</controlURL></service></serviceList></device></root>"
            ))
        } else if line.starts_with("POST /ctl/ContentDir") {
            let id = unescape(&inner(&body, "ObjectID").unwrap_or_default());
            let start: usize = inner(&body, "StartingIndex").and_then(|v| v.parse().ok()).unwrap_or(0);
            let want: usize = inner(&body, "RequestedCount").and_then(|v| v.parse().ok()).unwrap_or(0);
            asked.lock().unwrap().push(format!("{id} {start} {want}"));
            match children(&id, addr) {
                None => (500, "<s:Envelope><s:Body><s:Fault><detail><UPnPError><errorCode>701</errorCode></UPnPError></detail></s:Fault></s:Body></s:Envelope>".to_string()),
                Some(all) => {
                    let page: Vec<&String> = all.iter().skip(start).take(want.min(CAP)).collect();
                    let didl = format!(
                        "<DIDL-Lite xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\" xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\">{}</DIDL-Lite>",
                        page.iter().map(|s| s.as_str()).collect::<String>()
                    );
                    (200, format!(
                        "<s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\"><s:Body><u:BrowseResponse xmlns:u=\"urn:x\"><Result>{}</Result><NumberReturned>{}</NumberReturned><TotalMatches>{}</TotalMatches><UpdateID>1</UpdateID></u:BrowseResponse></s:Body></s:Envelope>",
                        escape(&didl),
                        page.len(),
                        all.len()
                    ))
                }
            }
        } else {
            (404, String::new())
        };
        let mut w = conn;
        let status = match code { 200 => "200 OK", 404 => "404 Not Found", _ => "500 Internal Server Error" };
        if chunked {
            let mut out = format!("HTTP/1.1 {status}\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n").into_bytes();
            for piece in xml.as_bytes().chunks(37) {
                out.extend(format!("{:x}\r\n", piece.len()).into_bytes());
                out.extend_from_slice(piece);
                out.extend_from_slice(b"\r\n");
            }
            out.extend_from_slice(b"0\r\n\r\n");
            let _ = w.write_all(&out);
        } else {
            let _ = w.write_all(format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{xml}", xml.len()).as_bytes());
        }
    }

    #[test]
    fn the_description_gives_the_name_and_where_to_ask_even_with_a_relative_address() {
        let nas = Nas::start();
        let (server, _) = nas.open();
        assert_eq!((server.name.as_str(), server.id.as_str(), server.control.as_str()), ("Fake NAS", "uuid:nas-1", "/ctl/ContentDir"));
        assert_eq!(server.address, nas.addr);
    }

    #[test]
    fn an_album_is_read_page_by_page_in_order_with_the_picture_left_out() {
        let nas = Nas::start();
        let (_, ms) = nas.open();
        let target = music::resolve(&ms, "Albums/Live at the Fake").unwrap();
        let what = music::prepare(&ms, target).unwrap();
        assert_eq!(what.tracks.len(), ALBUM);
        assert_eq!(what.left_out, 1, "the picture");
        assert_eq!(what.tracks.iter().map(|t| t.number.unwrap()).collect::<Vec<_>>(), (1..=40).map(|n| n as u32).collect::<Vec<_>>());
        assert_eq!(what.tracks[0].title, "Song 01 & more");
        let asked = nas.asked.lock().unwrap().clone();
        let album: Vec<&String> = asked.iter().filter(|a| a.starts_with("a1 ")).collect();
        assert_eq!(album.len(), 6, "41 things in answers of 7: {album:?}");
        assert!(album[0].starts_with("a1 0 ") && album[1].starts_with("a1 7 ") && album[5].starts_with("a1 35 "), "each page starts where the last stopped: {album:?}");
    }

    #[test]
    fn a_whole_album_reaches_the_speakers_queue_in_batches_and_in_order() {
        let nas = Nas::start();
        let (_, ms) = nas.open();
        let what = music::prepare(&ms, music::resolve(&ms, "Albums/1").unwrap()).unwrap();
        let fake = Fake::start();
        let sp = fake.speaker();
        fake.set("QueueSize", "5");
        let music::Started::Replaces(r) = music::start(&sp, &what, Mode::Replace, false).unwrap() else { panic!("a queue with songs asks first") };
        assert_eq!(r.tracks, 5);
        assert!(fake.get("QueueCalls").is_empty(), "asking changes nothing");
        let music::Started::Done(d) = music::start(&sp, &what, Mode::Replace, true).unwrap() else { panic!() };
        assert_eq!(calls(&fake), ["RemoveAllTracksFromQueue:0", "AddMultipleURIsToQueue:16", "AddMultipleURIsToQueue:16", "AddMultipleURIsToQueue:8", "SeekTrack:1"]);
        assert_eq!(fake.get("QueueSize"), "40");
        assert_eq!(fake.get("MediaURI"), "x-rincon-queue:RINCON_FAKE01400#0");
        assert_eq!(fake.get("TransportState"), "PLAYING");
        assert!(d.words().contains("Put 40 songs from \"Live at the Fake\" in the queue"), "{}", d.words());
        // the addresses the speaker is given, over all the calls, are the songs in album order
        let mut sent = Vec::new();
        let mut metas = Vec::new();
        for body in fake.get("QueueBodies").split('\n').filter(|b| b.contains("EnqueuedURIs")) {
            sent.extend(unescape(&inner(body, "EnqueuedURIs").unwrap()).split(' ').map(String::from));
            metas.push(unescape(&inner(body, "EnqueuedURIsMetaData").unwrap()));
        }
        let want: Vec<String> = (1..=40).map(|n| format!("http://{}/music/track{n:02}.flac", nas.addr)).collect();
        assert_eq!(sent, want);
        // each song goes with its own names and the kind of file the server said it is
        assert!(metas[0].contains("<dc:title>Song 01 &amp; more</dc:title>") && metas[0].contains("protocolInfo=\"http-get:*:audio/flac:DLNA.ORG_PN=FLAC\""), "{}", metas[0]);
        assert!(metas[2].contains("<dc:title>Song 40 &amp; more</dc:title>"), "{}", metas[2]);
    }

    #[test]
    fn one_song_is_pointed_at_directly_and_the_queue_is_left_alone() {
        let nas = Nas::start();
        let (_, ms) = nas.open();
        let what = music::prepare(&ms, music::resolve(&ms, "Albums/1/3").unwrap()).unwrap();
        assert!(what.one);
        let fake = Fake::start();
        fake.set("QueueSize", "5");
        let music::Started::Done(d) = music::start(&fake.speaker(), &what, Mode::Replace, false).unwrap() else { panic!("one song never asks") };
        assert!(d.direct);
        assert!(fake.get("QueueCalls").is_empty());
        assert_eq!(fake.get("QueueSize"), "5");
        assert_eq!(fake.get("MediaURI"), format!("http://{}/music/track03.flac", nas.addr));
    }

    #[test]
    fn a_server_that_is_gone_is_told_in_plain_words() {
        let nas = Nas::start();
        let (server, _) = nas.open();
        // the same server, but nothing listens on its port any more
        let closed = TcpListener::bind("127.0.0.1:0").unwrap();
        let ms = UpnpMediaServer::new(Server { address: closed.local_addr().unwrap().to_string(), ..server });
        drop(closed);
        let e = music::children(&ms, "0").unwrap_err();
        assert!(e.downcast_ref::<SaidNo>().is_none());
        let e = e.to_string();
        assert!(e.contains("Couldn't reach Fake NAS") && e.contains("same network") && e.contains("try again"), "{e}");
    }

    #[test]
    fn a_folder_the_server_no_longer_has_is_a_no_with_a_next_step() {
        let nas = Nas::start();
        let (_, ms) = nas.open();
        let e = ms.browse("gone", 0, 10).unwrap_err();
        let said = e.downcast_ref::<SaidNo>().expect("the server answered");
        assert!(said.0.contains("Fake NAS no longer has that folder") && said.0.contains("look again"), "{}", said.0);
        let nodes = ms.browse("0", 0, 10).unwrap().nodes;
        assert!(matches!(&nodes[0], Node::Folder(f) if f.title == "Albums"));
    }
}

/// A device's own id goes into a request escaped: it can't add markup of its own.
#[test]
fn an_id_from_the_network_is_escaped_in_the_request() {
    use sonostune::domain::setting::{Setting, Value};
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap().to_string();
    let seen = Arc::new(Mutex::new(String::new()));
    let s2 = seen.clone();
    thread::spawn(move || {
        for mut c in l.incoming().flatten() {
            let mut buf = [0u8; 4096];
            let n = c.read(&mut buf).unwrap_or(0);
            s2.lock().unwrap().push_str(&String::from_utf8_lossy(&buf[..n]));
            let _ = c.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        }
    });
    let sp = UpnpSpeaker::new(Player { address: addr, uuid: "A</Source><evil/>&".into(), room: "Den".into() });
    let _ = sp.write(Setting::TvVolume, Value::TvVolume(Some(10)));
    let sent = seen.lock().unwrap().clone();
    assert!(sent.contains("<Source>A&lt;/Source&gt;&lt;evil/&gt;&amp;</Source>"), "{sent}");
    assert!(!sent.contains("<evil/>"), "{sent}");
}

/// The speaker's UPnP switch in the Sonos app is off: found, but every control call says 403.
mod upnp_switch_off {
    use super::*;
    use sonostune::app::coded::{code_of, Code};
    use sonostune::app::connect::connect;
    use sonostune::app::live::RETRY;
    use sonostune::app::ports::Store;
    use sonostune::app::upnp_off::{is_off, text as upnp_off_text};
    use sonostune::ui::json;

    /// The fake with the switch off, and the player it described before it was switched off.
    fn off() -> (Fake, Player) {
        let f = Fake::start();
        let p = f.player();
        f.upnp_off();
        (f, p)
    }

    #[test]
    fn it_is_still_found_and_describes_itself() {
        let (f, p) = off();
        assert_eq!(p.room, "Fake Room");
        for (path, want) in [("/xml/device_description.xml", "HTTP/1.1 200"), ("/MediaRenderer/RenderingControl/Event", "HTTP/1.1 403")] {
            let mut c = TcpStream::connect(&f.addr).unwrap();
            write!(c, "GET {path} HTTP/1.1\r\nHOST: x\r\nConnection: close\r\n\r\n").unwrap();
            let mut answer = String::new();
            c.read_to_string(&mut answer).unwrap();
            assert!(answer.starts_with(want), "{path}: {answer}");
        }
    }

    #[test]
    fn every_control_call_is_the_upnp_message_never_an_http_number() {
        let (f, p) = off();
        let sp = UpnpSpeaker::new(p);
        for e in [sp.read().unwrap_err(), sp.pause().unwrap_err(), sp.now_playing().unwrap_err(), sp.write(sonostune::domain::Setting::Volume, sonostune::domain::Value::Level(20)).unwrap_err()] {
            assert!(is_off(&*e), "{e}");
            assert_eq!(e.to_string(), upnp_off_text());
            assert!(!e.to_string().contains("403") && !e.to_string().contains("HTTP"));
        }
        assert!(f.get("Volume") == "12", "nothing was changed");
    }

    #[test]
    fn finding_it_by_address_gives_the_message_and_never_no_speaker_found() {
        let (f, _) = off();
        let e = UpnpNetwork.resolve(&f.addr).unwrap_err();
        assert!(is_off(&*e), "{e}");
        let dir = std::env::temp_dir().join(format!("sonostune-off-{}", std::process::id()));
        let store = FileStore::at(dir.clone());
        let e = connect(&UpnpNetwork, &store, Some(&f.addr)).unwrap_err();
        assert_eq!(code_of(&*e), Code::UpnpOff);
        assert!(!e.to_string().contains("no Sonos speaker answered") && !e.to_string().contains("could not find"), "{e}");
        assert!(store.remembered().is_none(), "a speaker we can't use is not remembered");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_command_line_json_and_window_say_the_same_thing() {
        let (_f, p) = off();
        let e = UpnpSpeaker::new(p).read().unwrap_err();
        // JSON: its own code, the first sentence as the message, the way to fix it as what to do
        let v: serde_json::Value = serde_json::from_str(&json::error_from(code_of(&*e), &e.to_string())).unwrap();
        assert_eq!(v["error"]["code"], "upnp_off");
        assert!(v["error"]["message"].as_str().unwrap().contains("UPnP"));
        assert!(v["error"]["what_to_do"].as_str().unwrap().contains("Sonos app"));
        // the command line prints the message as it is
        assert_eq!(format!("sonostune: {e}"), format!("sonostune: {}", upnp_off_text()));
        // the window shows the text of the same error (checked in the window's own tests)
    }

    #[test]
    fn a_refused_subscribe_is_asked_once_says_why_and_does_not_spin() {
        let (f, _) = off();
        let events: Arc<dyn Events> = Arc::new(UpnpEvents::new(&f.addr));
        let mut w = Watcher::start(events, sonostune::app::live::SystemClock::new());
        assert_eq!(w.take_note(), Some(upnp_off_text()), "the cause, not the firewall line");
        assert_eq!(w.take_note(), None);
        assert_eq!(w.interval(Duration::from_secs(2)), Duration::from_secs(2), "reading every couple of seconds instead");
        let asked = f.subs("SUBSCRIBE").len();
        assert_eq!(asked, 1, "the first service was turned away and the second was not tried");
        for _ in 0..3 {
            assert!(!w.wait(Duration::from_millis(10)));
        }
        assert_eq!(f.subs("SUBSCRIBE").len(), asked, "no asking again within the minute ({RETRY:?})");
    }

    #[test]
    fn switching_it_back_on_works_again_without_starting_over() {
        let (f, p) = off();
        let sp = UpnpSpeaker::new(p);
        assert!(sp.read().is_err());
        f.unset("upnp:off");
        assert_eq!(sp.read().unwrap().volume, 12);
    }

    #[test]
    fn an_ordinary_failure_is_not_the_switch() {
        // one action failing on a speaker that is switched on is not the switch
        let f = Fake::start();
        f.set("fail:GetVolume", "1");
        let e = f.speaker().read().unwrap_err();
        assert!(!is_off(&*e), "{e}");
    }
}

// ------------------------------------------------------------------ the Android bridge (android/src/bridge.rs)

fn json_of(line: &str) -> serde_json::Value {
    assert_eq!(line.lines().count(), 1, "one line: {line:?}");
    let v: serde_json::Value = serde_json::from_str(line).unwrap();
    assert_eq!(v["version"], 1);
    v
}

/// The unit id of the fake speaker: the window names it for the address before the buttons act.
const FAKE_UNIT: &str = "RINCON_FAKE01400";

#[test]
fn the_bridge_says_what_is_playing_in_the_json_of_the_command_line() {
    let fake = Fake::start();
    bridge::expect(&fake.addr, FAKE_UNIT);
    spotify_playing(&fake);
    let v = json_of(&bridge::now(&fake.addr));
    assert_eq!((v["state"].as_str(), v["title"].as_str(), v["artist"].as_str()), (Some("playing"), Some("Tom & Jerry"), Some("The Band")));
    assert_eq!(v["controls"]["pause"], true);
    // the same line the command line prints
    let sp = fake.speaker();
    assert_eq!(bridge::now(&fake.addr), sonostune::ui::json::now(sp.player(), &playback::now(&sp, None).unwrap()));
    assert_eq!(fake.get("TransportState"), "PLAYING", "asking what is playing changes nothing");
}

#[test]
fn the_bridge_stops_a_running_measurement_when_the_window_leaves_the_screen() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    // nothing measures: nothing is stopped, and it does not wait
    let t0 = std::time::Instant::now();
    assert_eq!(json_of(&bridge::window_stopped())["stopped"], 0);
    assert!(t0.elapsed() < std::time::Duration::from_secs(1));
    // a measurement that is running: it registers its stop flag, as the window does, and puts the speaker back once told
    let cancel = Arc::new(AtomicBool::new(false));
    let running = sonostune::app::leave::global().register(&cancel);
    let seen = cancel.clone();
    let measuring = std::thread::spawn(move || {
        while !seen.load(Ordering::SeqCst) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        // putting the speaker back takes a moment
        std::thread::sleep(std::time::Duration::from_millis(200));
        drop(running);
    });
    let v = json_of(&bridge::window_stopped());
    assert_eq!((v["stopped"].as_u64(), v["back"].as_bool()), (Some(1), Some(true)), "{v}");
    assert!(cancel.load(Ordering::SeqCst));
    measuring.join().unwrap();
}

#[test]
fn the_bridge_pauses_the_speaker_and_says_so() {
    let fake = Fake::start();
    bridge::expect(&fake.addr, FAKE_UNIT);
    spotify_playing(&fake);
    let v = json_of(&bridge::pause(&fake.addr));
    assert_eq!(v["ok"], true);
    assert!(!v["message"].as_str().unwrap().is_empty());
    assert_eq!(fake.get("TransportState"), "PAUSED_PLAYBACK");
    assert_eq!(json_of(&bridge::now(&fake.addr))["state"], "paused");
}

#[test]
fn the_bridge_gives_a_json_error_with_what_to_do_when_the_speaker_says_no() {
    // the TV input has no pause button: nothing is sent, and the answer is the error object
    let fake = Fake::start();
    bridge::expect(&fake.addr, FAKE_UNIT);
    let v = json_of(&bridge::pause(&fake.addr));
    assert_eq!(fake.get("TransportState"), "PLAYING", "the TV was not paused");
    assert!(v.get("ok").is_none());
    assert!(v["error"]["message"].as_str().unwrap().starts_with("The TV input"), "{v}");
    assert!(!v["error"]["what_to_do"].as_str().unwrap().is_empty());
    assert!(!v["error"]["code"].as_str().unwrap().is_empty());
}

/// A settings folder where the window kept this fake as the room last used, as it does when a room is picked.
fn kept_folder(tag: &str, fake: &Fake) -> String {
    use sonostune::app::ports::Store;
    let dir = std::env::temp_dir().join(format!("sonostune-fav-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let store = FileStore::at(&dir);
    store.remember(&fake.player());
    dir.to_str().unwrap().to_string()
}

#[test]
fn a_shortcut_or_a_tag_for_a_damaged_own_sound_says_the_button_and_no_command_or_path() {
    let fake = Fake::start();
    let dir = kept_folder("damaged", &fake);
    let own = std::path::Path::new(&dir).join("own-profiles");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join("late.kv"), "this is not a sound\n").unwrap();
    bridge::expect(&fake.addr, FAKE_UNIT);
    for line in [bridge::profile(&dir, "late"), bridge::tag(&dir, &sonostune::app::tag::link("Fake Room", "late"))] {
        let v = json_of(&line);
        let said = v["error"]["message"].as_str().unwrap_or_default();
        assert!(said.contains("late") && !said.contains("sonostune") && !said.contains("own-profiles"), "{line}");
    }
    assert!(!fake.speaker().read().unwrap().night, "nothing was changed");
}

#[test]
fn the_favourite_room_says_what_plays_and_its_switches_in_the_json_of_the_command_line() {
    let fake = Fake::start();
    spotify_playing(&fake);
    let dir = kept_folder("now", &fake);
    bridge::expect(&fake.addr, FAKE_UNIT);
    let v = json_of(&bridge::favourite(&dir, "now"));
    assert_eq!((v["room"].as_str(), v["state"].as_str(), v["title"].as_str(), v["source"].as_str()), (Some("Fake Room"), Some("playing"), Some("Tom & Jerry"), Some("spotify")));
    assert_eq!(bridge::favourite(&dir, "now"), bridge::now(&fake.addr), "the same line as asking by address");
    let s = json_of(&bridge::favourite(&dir, "status"));
    assert_eq!((s["volume"].as_i64(), s["night_sound"].as_bool(), s["speech_enhancement"].as_str()), (Some(12), Some(false), Some("off")));
    assert_eq!(fake.get("TransportState"), "PLAYING", "reading changes nothing");
}

#[test]
fn the_favourite_room_plays_and_pauses_as_the_button_said_and_does_nothing_when_it_was_stale() {
    let fake = Fake::start();
    spotify_playing(&fake);
    let dir = kept_folder("toggle", &fake);
    // the widget said Play but it plays: nothing is sent
    let v = json_of(&bridge::favourite(&dir, "play"));
    assert!(v["message"].as_str().unwrap().contains("already playing"), "{v}");
    assert_eq!(fake.get("TransportState"), "PLAYING");
    assert_eq!(json_of(&bridge::favourite(&dir, "pause"))["ok"], true);
    assert_eq!(fake.get("TransportState"), "PAUSED_PLAYBACK");
    // the widget said Pause but someone paused it first: nothing is sent, and the answer says so
    let presses = |f: &Fake| f.events.lock().unwrap().actions.iter().filter(|a| matches!(a.as_str(), "Play" | "Pause")).count();
    let before = presses(&fake);
    let v = json_of(&bridge::favourite(&dir, "pause"));
    assert!(v["message"].as_str().unwrap().contains("not playing"), "{v}");
    assert_eq!(presses(&fake), before, "no Play or Pause went to the speaker");
    assert_eq!(json_of(&bridge::favourite(&dir, "play"))["ok"], true);
    assert_eq!(fake.get("TransportState"), "PLAYING");
    // there is no blind toggle any more
    assert_eq!(json_of(&bridge::favourite(&dir, "toggle"))["error"]["code"], "bug");
}

#[test]
fn a_shortcut_from_the_app_icon_applies_the_profile_to_the_favourite_room_and_refuses_what_is_not_a_profile() {
    let fake = Fake::start();
    let dir = kept_folder("shortcut", &fake);
    assert_eq!(fake.get("SubGain"), "4");
    let v = json_of(&bridge::profile(&dir, "film"));
    assert_eq!(v["ok"], true, "{v}");
    assert_eq!(fake.get("SubGain"), "5", "the film profile puts the sub at 5");
    // a name that is not a profile changes nothing and says what to do
    fake.set("SubGain", "4");
    let v = json_of(&bridge::profile(&dir, "nope"));
    assert!(v["error"]["message"].as_str().unwrap().contains("nope"), "{v}");
    assert!(!v["error"]["what_to_do"].as_str().unwrap().is_empty(), "{v}");
    assert_eq!(fake.get("SubGain"), "4");
    // no room kept: the message says to open sonostune
    let v = json_of(&bridge::profile("", "film"));
    assert_eq!(v["error"]["code"], "no_speaker", "{v}");
    // the names a shortcut is made for: the four built-in ones, then the saved ones
    let names = bridge::profile_names(&dir);
    assert_eq!(names.lines().collect::<Vec<_>>(), ["film", "music", "late", "party"]);
}

#[test]
fn a_tag_applies_its_profile_to_the_room_it_names_and_a_bad_or_unreachable_one_changes_nothing() {
    use sonostune::app::tag;
    let fake = Fake::start();
    let dir = kept_folder("tag", &fake);
    let room = fake.player().room;
    let v = json_of(&bridge::tag(&dir, &tag::link(&room, "film")));
    assert_eq!(v["ok"], true, "{v}");
    assert_eq!(fake.get("SubGain"), "5");
    fake.set("SubGain", "4");
    // not our link, a room the app doesn't know, a profile that isn't there: nothing is written
    for link in ["https://example.com/", &tag::link("Garage", "film"), &tag::link(&room, "nope"), "sonostune://profile?room=x"] {
        let v = json_of(&bridge::tag(&dir, link));
        assert!(v["error"]["message"].is_string() && !v["error"]["what_to_do"].as_str().unwrap().is_empty(), "{link}: {v}");
        assert_eq!(fake.get("SubGain"), "4", "{link}");
    }
    // the room is known but nothing answers at its address any more
    let gone = std::env::temp_dir().join(format!("sonostune-fav-gone-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&gone);
    sonostune::app::ports::Store::remember(&FileStore::at(&gone), &Player { address: "127.0.0.1:1".into(), ..fake.player() });
    let v = json_of(&bridge::tag(gone.to_str().unwrap(), &tag::link(&room, "film")));
    assert_eq!(v["error"]["code"], "no_speaker", "{v}");
    assert!(v["error"]["message"].as_str().unwrap().contains(&room), "{v}");
    assert_eq!(fake.get("SubGain"), "4");
}

#[test]
fn the_favourite_room_steps_the_volume_and_stops_at_the_ends() {
    let fake = Fake::start();
    let dir = kept_folder("volume", &fake);
    assert_eq!(json_of(&bridge::favourite(&dir, "louder"))["ok"], true);
    assert_eq!(fake.get("Volume"), "13", "one step, like the window's plus button");
    assert_eq!(json_of(&bridge::favourite(&dir, "quieter"))["ok"], true);
    assert_eq!(json_of(&bridge::favourite(&dir, "quieter"))["ok"], true);
    assert_eq!(fake.get("Volume"), "11");
    // the key limit (#37) is read from the settings folder and holds the press up
    sonostune::app::ports::Store::save_key_limit(&FileStore::at(&dir), Some(11)).unwrap();
    let v = json_of(&bridge::favourite(&dir, "louder"));
    let said = v["message"].as_str().unwrap();
    assert!(said.contains("limit") && said.contains("11") && !said.contains("slider"), "{v}");
    assert_eq!(fake.get("Volume"), "11", "nothing was sent at the limit");
    assert_eq!(json_of(&bridge::favourite(&dir, "quieter"))["ok"], true, "down is never held back");
    assert_eq!(fake.get("Volume"), "10");
}

#[test]
fn the_favourite_room_sets_night_sound_and_speech_enhancement_as_the_button_said() {
    let fake = Fake::start();
    let dir = kept_folder("tv", &fake);
    assert_eq!(json_of(&bridge::favourite(&dir, "night_on"))["ok"], true);
    assert_eq!(json_of(&bridge::favourite(&dir, "speech_on"))["ok"], true);
    let s = json_of(&bridge::favourite(&dir, "status"));
    assert_eq!((s["night_sound"].as_bool(), s["speech_enhancement"].as_str()), (Some(true), Some("high")));
    // a stale button: the widget said On, it is on already, so nothing is sent
    let writes = |f: &Fake| f.events.lock().unwrap().actions.iter().filter(|a| a.starts_with("Set")).count();
    let before = writes(&fake);
    let v = json_of(&bridge::favourite(&dir, "night_on"));
    assert!(v["message"].as_str().unwrap().contains("already on"), "{v}");
    assert_eq!(writes(&fake), before, "no write went to the speaker");
    json_of(&bridge::favourite(&dir, "night_off"));
    json_of(&bridge::favourite(&dir, "speech_off"));
    let s = json_of(&bridge::favourite(&dir, "status"));
    assert_eq!((s["night_sound"].as_bool(), s["speech_enhancement"].as_str()), (Some(false), Some("off")));
    let v = json_of(&bridge::favourite(&dir, "speech_off"));
    assert!(v["message"].as_str().unwrap().contains("already off"), "{v}");
}

#[test]
fn the_favourite_room_gives_a_json_error_that_says_what_to_do() {
    let fake = Fake::start();
    // nothing kept yet, and no folder at all: open the app
    let empty = std::env::temp_dir().join(format!("sonostune-fav-empty-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&empty);
    for dir in [empty.to_str().unwrap(), "", "  "] {
        let v = json_of(&bridge::favourite(dir, "play"));
        assert!(v["error"]["message"].as_str().is_some_and(|m| m.contains("No room picked yet")), "{v}");
        assert!(v["error"]["what_to_do"].as_str().unwrap().contains("Open sonostune"), "{v}");
        assert_eq!(v["error"]["code"], "no_speaker");
    }
    // a word the phone should never send
    let dir = kept_folder("bad", &fake);
    let v = json_of(&bridge::favourite(&dir, "dance"));
    assert_eq!(v["error"]["code"], "bug", "{v}");
    assert!(!v["error"]["what_to_do"].as_str().unwrap().is_empty());
    // the TV input has no play button: the speaker is not asked, and the answer says why
    let v = json_of(&bridge::favourite(&dir, "pause"));
    assert!(v["error"]["message"].as_str().unwrap().starts_with("The TV input"), "{v}");
    assert_eq!(fake.get("TransportState"), "PLAYING");
    // another speaker answers at the kept address: refused, and nothing is sent to it
    let swapped = std::env::temp_dir().join(format!("sonostune-fav-swapped-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&swapped);
    sonostune::app::ports::Store::remember(&FileStore::at(&swapped), &Player::new(&fake.addr, "RINCON_SOMEONE_ELSE", "Bedroom"));
    let writes = |f: &Fake| f.events.lock().unwrap().actions.iter().filter(|a| a.starts_with("Set") || matches!(a.as_str(), "Play" | "Pause")).count();
    let before = writes(&fake);
    for word in ["play", "pause", "louder", "night_on"] {
        let v = json_of(&bridge::favourite(swapped.to_str().unwrap(), word));
        assert_eq!(v["error"]["code"], "no_speaker", "{v}");
        assert!(v["error"]["what_to_do"].as_str().unwrap().contains("Open sonostune"), "{v}");
    }
    assert_eq!(writes(&fake), before, "nothing was sent to the other speaker");
    // a kept room that is gone
    let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
    let gone = std::env::temp_dir().join(format!("sonostune-fav-gone-second-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&gone);
    sonostune::app::ports::Store::remember(&FileStore::at(&gone), &Player::new(&closed, "RINCON_GONE", "Gone"));
    let v = json_of(&bridge::favourite(gone.to_str().unwrap(), "now"));
    assert!(v["error"]["message"].as_str().is_some_and(|m| !m.is_empty()), "{v}");
    // the phone tells "open the app" (no room, another room: no_speaker) from "try again" (the speaker doesn't answer) by this code
    assert_ne!(v["error"]["code"], "no_speaker", "{v}");
    // and reading the kept room writes nothing in the folder
    let before: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).collect();
    bridge::favourite(&dir, "now");
    bridge::favourite(&dir, "louder");
    assert_eq!(std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).collect::<Vec<_>>(), before, "only the window writes the settings folder");
}

#[test]
fn the_bridge_gives_a_json_error_for_an_address_nobody_answers() {
    // a port nothing listens on, on this computer: no network is touched
    let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
    for line in [bridge::now(&closed), bridge::pause(&closed), bridge::now(""), bridge::pause("  ")] {
        let v = json_of(&line);
        assert!(v["error"]["message"].as_str().is_some_and(|m| !m.is_empty()), "{v}");
        assert!(v["error"]["code"].as_str().is_some(), "{v}");
    }
}

#[test]
fn the_bridge_presses_play_next_and_previous_like_the_command_line() {
    let fake = Fake::start();
    bridge::expect(&fake.addr, FAKE_UNIT);
    spotify_playing(&fake);
    json_of(&bridge::pause(&fake.addr));
    assert_eq!(fake.get("TransportState"), "PAUSED_PLAYBACK");
    for (call, said) in [(bridge::resume(&fake.addr), "playing"), (bridge::next(&fake.addr), "next track"), (bridge::previous(&fake.addr), "previous track")] {
        let v = json_of(&call);
        assert_eq!(v["ok"], true, "{v}");
        assert!(v["message"].as_str().unwrap().starts_with(said), "{v}");
    }
    assert_eq!(fake.get("TransportState"), "PLAYING", "Play started it again");
    let asked = fake.events.lock().unwrap().actions.clone();
    for a in ["Play", "Next", "Previous"] {
        assert!(asked.iter().any(|x| x == a), "the speaker was asked {a}: {asked:?}");
    }
}

#[test]
fn the_bridge_next_and_previous_are_refused_where_the_speaker_has_no_such_button() {
    // the TV input has no next, no previous and no play: nothing is sent, and the error says what to do
    let fake = Fake::start();
    bridge::expect(&fake.addr, FAKE_UNIT);
    for line in [bridge::resume(&fake.addr), bridge::next(&fake.addr), bridge::previous(&fake.addr)] {
        let v = json_of(&line);
        assert!(v.get("ok").is_none(), "{v}");
        assert!(!v["error"]["what_to_do"].as_str().unwrap().is_empty(), "{v}");
    }
    let asked = fake.events.lock().unwrap().actions.clone();
    assert!(!asked.iter().any(|a| matches!(a.as_str(), "Play" | "Next" | "Previous")), "nothing was pressed on the TV: {asked:?}");
}

#[test]
fn the_bridge_volume_keys_move_the_speaker_a_few_steps_and_stop_at_the_limit() {
    let fake = Fake::start();
    bridge::expect(&fake.addr, FAKE_UNIT);
    let dir = std::env::temp_dir().join(format!("sonostune-it-bridge-keys-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let level = || fake.get("Volume").parse::<i64>().unwrap();
    let start = level();
    // a pile of presses is three steps, in one request
    let v = json_of(&bridge::volume_keys(&fake.addr, 50, dir.to_str().unwrap(), false));
    assert_eq!(v["ok"], true, "{v}");
    assert_eq!(level(), start + 3);
    assert_eq!(fake.events.lock().unwrap().actions.iter().filter(|a| a.contains("Relative")).count(), 1, "one request");
    // nothing net: nothing sent
    let sets = || fake.events.lock().unwrap().actions.iter().filter(|a| a.starts_with("Set") || a.starts_with("Snapshot")).count();
    let before = sets();
    assert_eq!(json_of(&bridge::volume_keys(&fake.addr, 0, dir.to_str().unwrap(), false))["ok"], true);
    assert_eq!(sets(), before, "no net presses, nothing changed");
    // the limit the window saved is read each time: up stops there and never lowers, down always works
    sonostune::app::ports::Store::save_key_limit(&FileStore::at(&dir), Some(start + 4)).unwrap();
    json_of(&bridge::volume_keys(&fake.addr, 3, dir.to_str().unwrap(), false));
    assert_eq!(level(), start + 4, "up to the limit, not past it");
    let v = json_of(&bridge::volume_keys(&fake.addr, 1, dir.to_str().unwrap(), false));
    assert!(v["error"]["message"].as_str().unwrap().contains(&(start + 4).to_string()), "{v}");
    assert_eq!(level(), start + 4);
    sonostune::app::ports::Store::save_key_limit(&FileStore::at(&dir), Some(start)).unwrap();
    json_of(&bridge::volume_keys(&fake.addr, 1, dir.to_str().unwrap(), false));
    assert_eq!(level(), start + 4, "above the limit a press up leaves it where it is");
    json_of(&bridge::volume_keys(&fake.addr, -2, dir.to_str().unwrap(), false));
    assert_eq!(level(), start + 2);
    // a speaker nobody answers for gives the error object
    let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
    assert!(json_of(&bridge::volume_keys(&closed, 1, dir.to_str().unwrap(), false))["error"]["message"].as_str().is_some());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_bridge_refuses_a_key_limit_it_cannot_read_instead_of_taking_it_for_no_limit() {
    let fake = Fake::start();
    bridge::expect(&fake.addr, FAKE_UNIT);
    let dir = std::env::temp_dir().join(format!("sonostune-it-bridge-badlimit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let level = || fake.get("Volume").parse::<i64>().unwrap();
    let start = level();
    for junk in ["loud", "0", "101", ""] {
        std::fs::write(dir.join("key_limit.txt"), junk).unwrap();
        let v = json_of(&bridge::volume_keys(&fake.addr, 2, dir.to_str().unwrap(), false));
        assert!(v.get("ok").is_none(), "{junk:?}: {v}");
        assert!(v["error"]["message"].as_str().unwrap().contains("limit"), "{v}");
        assert!(!v["error"]["what_to_do"].as_str().unwrap().is_empty(), "{v}");
        assert_eq!(level(), start, "{junk:?}: no volume change at all");
    }
    // a folder where the file should be, which cannot be read
    std::fs::remove_file(dir.join("key_limit.txt")).unwrap();
    std::fs::create_dir(dir.join("key_limit.txt")).unwrap();
    assert!(json_of(&bridge::volume_keys(&fake.addr, -1, dir.to_str().unwrap(), false)).get("error").is_some());
    assert_eq!(level(), start, "not even a step down");
    std::fs::remove_dir_all(&dir).unwrap();
    // no file at all is no limit
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(json_of(&bridge::volume_keys(&fake.addr, 1, dir.to_str().unwrap(), false))["ok"], true);
    assert_eq!(level(), start + 1);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_bridge_acts_only_on_the_speaker_the_window_named_for_the_address() {
    let fake = Fake::start();
    bridge::expect(&fake.addr, FAKE_UNIT);
    spotify_playing(&fake);
    let dir = std::env::temp_dir().join(format!("sonostune-it-bridge-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // the window said another speaker lives at this address: nothing is sent, and every press says to open sonostune
    bridge::expect(&fake.addr, "RINCON_SOMEONE_ELSE");
    let before = fake.events.lock().unwrap().actions.len();
    for line in [bridge::now(&fake.addr), bridge::pause(&fake.addr), bridge::resume(&fake.addr), bridge::next(&fake.addr), bridge::previous(&fake.addr), bridge::volume_keys(&fake.addr, 2, dir.to_str().unwrap(), false)] {
        let v = json_of(&line);
        assert!(v.get("ok").is_none(), "{v}");
        assert!(v["error"]["what_to_do"].as_str().unwrap().contains("Open sonostune"), "{v}");
    }
    let sent = fake.events.lock().unwrap().actions[before..].iter().filter(|a| a.starts_with("Set") || matches!(a.as_str(), "Pause" | "Play" | "Next" | "Previous" | "SnapshotGroupVolume")).count();
    assert_eq!(sent, 0, "nothing was pressed on the other speaker");
    assert_eq!(fake.get("TransportState"), "PLAYING");
    // the right unit: it works again
    bridge::expect(&fake.addr, "RINCON_FAKE01400");
    assert_eq!(json_of(&bridge::pause(&fake.addr))["ok"], true);
    assert_eq!(fake.get("TransportState"), "PAUSED_PLAYBACK");
    // an address nobody named (a phone that was updated, or a process that never heard from the window): nothing acts on it
    let other = Fake::start();
    spotify_playing(&other);
    let before = other.events.lock().unwrap().actions.len();
    for line in [bridge::now(&other.addr), bridge::pause(&other.addr), bridge::next(&other.addr), bridge::volume_keys(&other.addr, 1, dir.to_str().unwrap(), false)] {
        let v = json_of(&line);
        assert!(v.get("ok").is_none(), "{v}");
        assert!(v["error"]["what_to_do"].as_str().unwrap().contains("Open sonostune"), "{v}");
    }
    assert_eq!(other.get("TransportState"), "PLAYING", "nothing was sent to a speaker nobody named");
    assert!(other.events.lock().unwrap().actions[before..].iter().all(|a| a.starts_with("Get")), "only questions");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_bridge_volume_keys_check_the_speaker_still_plays_when_the_phone_read_is_old() {
    let fake = Fake::start();
    bridge::expect(&fake.addr, FAKE_UNIT);
    spotify_playing(&fake);
    let dir = std::env::temp_dir().join(format!("sonostune-it-bridge-recheck-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let level = || fake.get("Volume").parse::<i64>().unwrap();
    let start = level();
    // someone paused it from another app: the keys are refused, and nothing moves
    json_of(&bridge::pause(&fake.addr));
    let v = json_of(&bridge::volume_keys(&fake.addr, 2, dir.to_str().unwrap(), true));
    assert!(v["error"]["message"].as_str().unwrap().contains("not playing"), "{v}");
    assert_eq!(level(), start, "the volume of a speaker that was stopped elsewhere is left alone");
    // without the re-check (the phone's read is fresh) the burst goes through as before
    assert_eq!(json_of(&bridge::volume_keys(&fake.addr, 1, dir.to_str().unwrap(), false))["ok"], true);
    // playing again: the re-check passes
    json_of(&bridge::resume(&fake.addr));
    let v = json_of(&bridge::volume_keys(&fake.addr, 1, dir.to_str().unwrap(), true));
    assert_eq!(v["ok"], true, "{v}");
    assert_eq!(level(), start + 2);
    std::fs::remove_dir_all(&dir).ok();
}

/// Clock rules with the app closed (#88): the alarm's job calls these, one minute at a time.
mod clock_rules {
    use super::*;
    use sonostune::app::ports::Store;
    use sonostune::domain::auto::{AutoFile, Rule};

    fn rules(st: &FileStore, lines: &[&str]) {
        st.save_auto(&AutoFile { on: false, rules: lines.iter().map(|l| Rule::parse_line(l).unwrap()).collect(), unread: Vec::new() }).unwrap();
    }

    fn dir(st: &TestStore) -> String {
        st.1.to_string_lossy().into_owned()
    }

    fn sets(fake: &Fake) -> usize {
        fake.events.lock().unwrap().actions.iter().filter(|a| a.starts_with("Set")).count()
    }

    #[test]
    fn the_start_switches_the_remembered_speaker_and_the_end_puts_it_back() {
        let fake = Fake::start();
        let st = store("clock-bridge");
        rules(&st, &["any 21:00-23:00 late"]);
        st.remember(fake.speaker().player());
        let v = json_of(&bridge::clock_apply(&dir(&st), 21 * 60));
        assert_eq!(v["result"], "switched", "{v}");
        assert!(v["message"].as_str().unwrap().starts_with("Switched to 'late'"), "{v}");
        assert_eq!(fake.get("NightMode"), "1", "the profile is on the speaker");
        assert!(st.load_note("RINCON_FAKE01400").unwrap().is_some(), "the note that lets a killed phone put it back");
        // the same rule again writes nothing more
        let writes = sets(&fake);
        assert_eq!(json_of(&bridge::clock_apply(&dir(&st), 22 * 60))["result"], "nothing");
        assert_eq!(sets(&fake), writes);
        let v = json_of(&bridge::clock_apply(&dir(&st), 23 * 60));
        assert_eq!(v["result"], "put_back", "{v}");
        assert_eq!((fake.get("NightMode"), fake.get("Bass")), ("0".to_string(), "1".to_string()));
        assert!(st.load_note("RINCON_FAKE01400").unwrap().is_none());
    }

    #[test]
    fn a_speaker_that_does_not_answer_is_a_miss_and_nothing_else() {
        let st = store("clock-away");
        rules(&st, &["any 21:00-23:00 late"]);
        let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
        st.remember(&Player { address: closed, uuid: "RINCON_FAKE01400".into(), room: "Fake Room".into() });
        let v = json_of(&bridge::clock_apply(&dir(&st), 21 * 60));
        assert_eq!(v["result"], "away", "{v}");
        assert!(v["message"].as_str().unwrap().contains("Open sonostune"), "{v}");
        let missed = st.load_clock().unwrap().missed;
        assert_eq!(missed.len(), 1, "{missed:?}");
        assert_eq!(missed[0].minute, 21 * 60);
        // no speaker remembered at all is the same
        let none = store("clock-none");
        rules(&none, &["any 21:00-23:00 late"]);
        assert_eq!(json_of(&bridge::clock_apply(&dir(&none), 21 * 60))["result"], "away");
        assert_eq!(none.load_clock().unwrap().missed.len(), 1);
    }

    #[test]
    fn another_speaker_at_the_remembered_address_is_never_written_to() {
        let fake = Fake::start();
        let st = store("clock-other");
        rules(&st, &["any 21:00-23:00 late"]);
        // the address now belongs to a different speaker than the one we remember
        st.remember(&Player { address: fake.addr.clone(), uuid: "RINCON_SOMEONE_ELSE".into(), room: "Kitchen".into() });
        let v = json_of(&bridge::clock_apply(&dir(&st), 21 * 60));
        assert_eq!(v["result"], "away", "{v}");
        assert_eq!(fake.get("NightMode"), "0");
        assert_eq!(sets(&fake), 0, "nothing was changed");
    }

    #[test]
    fn the_edges_are_the_minutes_a_rule_starts_or_ends() {
        let st = store("clock-edges");
        assert_eq!(json_of(&bridge::clock_edges(&dir(&st), 600))["edges"], serde_json::json!([]));
        rules(&st, &["any 22:00-07:00 late", "tv 10:00-11:00 film", "any 07:00-08:30 music"]);
        assert_eq!(json_of(&bridge::clock_edges(&dir(&st), 600))["edges"], serde_json::json!([420, 510, 1320]));
    }

    #[test]
    fn the_phone_is_told_to_try_again_while_a_profile_is_held_past_its_end_and_the_speaker_is_away() {
        let fake = Fake::start();
        let st = store("clock-retry");
        rules(&st, &["any 21:00-23:00 late"]);
        st.remember(fake.speaker().player());
        json_of(&bridge::clock_apply(&dir(&st), 21 * 60));
        assert_eq!(json_of(&bridge::clock_edges(&dir(&st), 22 * 60))["retry"], false, "its time is on");
        // the speaker goes away at the end
        let away = Player { address: TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string(), uuid: "RINCON_FAKE01400".into(), room: "Fake Room".into() };
        st.remember(&away);
        assert_eq!(json_of(&bridge::clock_apply(&dir(&st), 23 * 60))["result"], "away");
        assert_eq!(json_of(&bridge::clock_edges(&dir(&st), 23 * 60 + 15))["retry"], true);
        // it comes back: the next try puts the sound back, and the retries stop
        st.remember(fake.speaker().player());
        assert_eq!(json_of(&bridge::clock_apply(&dir(&st), 23 * 60 + 15))["result"], "put_back");
        assert_eq!(fake.get("NightMode"), "0");
        assert_eq!(json_of(&bridge::clock_edges(&dir(&st), 23 * 60 + 16))["retry"], false);
    }

    #[test]
    fn a_minute_that_is_not_a_time_of_day_changes_nothing() {
        let st = store("clock-minute");
        rules(&st, &["any 00:00-23:59 late"]);
        assert_eq!(json_of(&bridge::clock_apply(&dir(&st), -5))["result"], "problem");
        assert_eq!(json_of(&bridge::clock_apply(&dir(&st), 1440))["result"], "problem", "a day has minutes 0 to 1439");
        assert_eq!(json_of(&bridge::clock_apply(&dir(&st), 1439))["result"], "away", "the last minute is fine (and no speaker is remembered)");
    }

    #[test]
    fn the_clock_file_is_kept_in_the_folder_and_a_damaged_one_reads_as_far_as_it_can() {
        let st = store("clock-file");
        assert_eq!(st.load_clock().unwrap(), Default::default());
        std::fs::create_dir_all(&st.1).unwrap();
        std::fs::write(st.1.join("clock.txt"), "missed 5 1260 away start any 21:00-23:00 late\nholding\n\u{0}\u{0}junk\n").unwrap();
        let f = st.load_clock().unwrap();
        assert_eq!((f.missed.len(), f.holding.is_none()), (1, true));
        // too big to be ours: said, not read
        std::fs::write(st.1.join("clock.txt"), vec![b'a'; 70 * 1024]).unwrap();
        assert!(st.load_clock().is_err());
    }
}

/// Finding speakers on a phone (#35): the speakers' own announcements as a second way, and the multicast lock.
mod on_a_phone {
    use super::*;
    use sonostune::adapters::upnp::discovery::house;
    use sonostune::app::find::{search, Link, Phone, Platform};
    use sonostune::app::upnp_off::is_off;
    use std::sync::atomic::AtomicUsize;

    /// A phone that announces some addresses and counts the lock.
    struct TestPhone {
        announced: Vec<String>,
        held: AtomicUsize,
        released: AtomicUsize,
    }

    impl TestPhone {
        fn announcing(addresses: &[&str]) -> Arc<TestPhone> {
            Arc::new(TestPhone { announced: addresses.iter().map(|a| a.to_string()).collect(), held: AtomicUsize::new(0), released: AtomicUsize::new(0) })
        }
        fn lock(&self) -> (usize, usize) {
            (self.held.load(Ordering::SeqCst), self.released.load(Ordering::SeqCst))
        }
    }

    impl Phone for TestPhone {
        fn hold_multicast(&self) {
            self.held.fetch_add(1, Ordering::SeqCst);
        }
        fn release_multicast(&self) {
            self.released.fetch_add(1, Ordering::SeqCst);
        }
        fn service_addresses(&self, _: Duration) -> sonostune::R<Vec<String>> {
            Ok(self.announced.clone())
        }
        fn link(&self) -> Link {
            Link::Wifi
        }
    }

    #[test]
    fn a_speaker_that_announces_itself_gives_its_room_and_never_its_sub() {
        // the fake is one room with a sub and two surrounds as hidden satellites; the search heard nothing
        let f = Fake::start();
        let phone = TestPhone::announcing(&[&f.addr]);
        let platform = Platform::new(phone.clone());
        let rooms = search(Some(&platform), || Ok(vec![]), house).unwrap();
        assert_eq!(rooms.iter().map(|p| (p.room.as_str(), p.address.as_str())).collect::<Vec<_>>(), [("Fake Room", f.addr.as_str())]);
        assert_eq!(phone.lock(), (1, 1), "the lock was taken for the search and let go after it");
        assert_eq!(f.get("Volume"), "12", "looking changes nothing on the speaker");
    }

    #[test]
    fn one_announcement_gives_every_room_of_the_house() {
        let f = Fake::start();
        f.set("Layout", &two_groups(&f.addr));
        let rooms = search(Some(&Platform::new(TestPhone::announcing(&[&f.addr]))), || Ok(vec![]), house).unwrap();
        let mut names: Vec<&str> = rooms.iter().map(|p| p.room.as_str()).collect();
        names.sort();
        assert_eq!(names, ["Den", "Fake Room", "Kitchen"]);
    }

    #[test]
    fn an_announcement_from_outside_this_network_is_never_asked() {
        // nothing is sent to these: they are refused before any connection is made
        let phone = TestPhone::announcing(&["8.8.8.8", "evil.example.com", "172.32.0.1"]);
        let rooms = search(Some(&Platform::new(phone.clone())), || Ok(vec![]), house).unwrap();
        assert!(rooms.is_empty());
        assert_eq!(phone.lock(), (1, 1));
    }

    #[test]
    fn an_announcing_speaker_with_upnp_off_says_so() {
        let f = Fake::start();
        f.upnp_off();
        let phone = TestPhone::announcing(&[&f.addr]);
        let e = search(Some(&Platform::new(phone.clone())), || Ok(vec![]), house).unwrap_err();
        assert!(is_off(&*e), "{e}");
        assert_eq!(phone.lock(), (1, 1));
    }
}

/// Adding a speaker by its address, and keeping every room (#36).
mod by_address {
    use super::*;
    use sonostune::app::connect::{connect, Connected};
    use sonostune::app::ports::Store as _;

    fn folder(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sonostune-addr-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn one_typed_address_keeps_every_room_and_a_new_start_asks_them_first() {
        let f = Fake::start();
        f.set("Layout", &two_groups(&f.addr));
        let dir = folder("house");
        let store = FileStore::at(dir.clone());
        let Connected::Ready(p) = connect(&UpnpNetwork, &store, Some(&f.addr)).unwrap() else { panic!("one address is one room") };
        assert_eq!(p.room, "Fake Room");
        let mut kept: Vec<String> = store.remembered_house().into_iter().map(|p| p.room).collect();
        kept.sort();
        assert_eq!(kept, ["Den", "Fake Room", "Kitchen"], "the whole house from one address, not only the chosen room");
        // a new process: the remembered rooms, read from the folder, are asked before any search. Kitchen and Den are
        // not on this computer, so the room that answers is the fake one; nothing is searched for.
        let again = FileStore::at(dir.clone());
        assert_eq!(again.remembered_house().len(), 3);
        let house = UpnpNetwork.house(&f.addr).unwrap();
        assert_eq!(house.len(), 3);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_wrong_address_says_what_to_try_and_keeps_nothing() {
        // a port nothing listens on, on this computer: no network is touched
        let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
        let dir = folder("wrong");
        let store = FileStore::at(dir.clone());
        let e = connect(&UpnpNetwork, &store, Some(&closed)).unwrap_err().to_string();
        assert!(e.contains(&format!("no Sonos speaker answered at {closed}")), "{e}");
        assert!(e.contains("About My System") && e.contains("try again"), "it says what to try: {e}");
        assert!(!e.contains("connection refused"), "no raw socket error: {e}");
        assert!(store.remembered().is_none() && store.remembered_house().is_empty(), "nothing is kept for an address that did not answer");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_layout_that_cannot_be_read_does_not_shrink_the_kept_house() {
        let f = Fake::start();
        f.set("Layout", &two_groups(&f.addr));
        let dir = folder("short");
        let store = FileStore::at(dir.clone());
        connect(&UpnpNetwork, &store, Some(&f.addr)).unwrap();
        assert_eq!(store.remembered_house().len(), 3);
        // the speaker still answers for itself, but not with the room layout
        f.set("fail:GetZoneGroupState", "1");
        assert!(UpnpNetwork.house(&f.addr).is_err(), "no layout is an error, not a house of one room");
        connect(&UpnpNetwork, &store, Some(&f.addr)).unwrap();
        assert_eq!(store.remembered_house().len(), 3, "one room did not replace the house");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_address_that_is_not_a_speaker_is_not_kept() {
        // something answers on this port, but it is not a speaker
        let web = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = web.local_addr().unwrap().to_string();
        thread::spawn(move || {
            for mut c in web.incoming().flatten() {
                let mut buf = [0u8; 512];
                let _ = c.read(&mut buf);
                let _ = c.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            }
        });
        let store = FileStore::at(folder("notsonos"));
        let e = connect(&UpnpNetwork, &store, Some(&addr)).unwrap_err().to_string();
        assert!(e.contains("no Sonos speaker answered") || e.contains("isn't a Sonos speaker"), "{e}");
        assert!(store.remembered_house().is_empty());
    }
}

/// Not a test: the fake speaker as a program, for the Android emulator test in CI (.github/workflows/android-e2e.yml).
/// It plays a Spotify track, serves until it is killed (or SONOSTUNE_FAKE_SECONDS pass), and prints one line per
/// request and per state change, so the log shows what the app did. A file at the path in SONOSTUNE_FAKE_RESET puts the
/// fake back as it started (see `stock_for_the_emulator`). Run: `cargo test --test fake_device
/// serve_for_the_emulator -- --ignored --nocapture`. It listens on the computer's own loopback only.
#[test]
#[ignore = "serves until killed: it is the fake speaker for the Android emulator test, not a test"]
fn serve_for_the_emulator() {
    let bind = std::env::var("SONOSTUNE_FAKE_BIND").unwrap_or_else(|_| "127.0.0.1:1400".into());
    let advertise = std::env::var("SONOSTUNE_FAKE_ADVERTISE").unwrap_or_else(|_| "10.0.2.2:1400".into());
    let seconds: u64 = std::env::var("SONOSTUNE_FAKE_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(1500);
    // the phone screens' steps (favourites, sleep timer, alarms, queue) change the fake: a file here puts it back
    let reset = std::env::var("SONOSTUNE_FAKE_RESET").ok();
    let fake = Fake::start_at(&bind, Some(&advertise));
    stock_for_the_emulator(&fake);
    println!("fake speaker: listening on {bind}, telling callers {advertise}");
    let (mut seen, mut state) = (0, String::new());
    // what the four phone screens change, printed when it changes, so the test script can check what the fake received
    let mut changed: Vec<(&str, String)> = ["SleepTimer", "QueueUpdateID", "TrackURI", "MediaURI", "AlarmsOn"].into_iter().map(|k| (k, String::from("?"))).collect();
    for _ in 0..seconds * 10 {
        let actions = fake.events.lock().unwrap().actions.clone();
        for a in &actions[seen..] {
            println!("fake speaker: asked {a}");
        }
        seen = actions.len();
        if reset.as_deref().is_some_and(|p| std::fs::remove_file(p).is_ok()) {
            stock_for_the_emulator(&fake);
            println!("fake speaker: put back as it started");
        }
        let now = fake.get("TransportState");
        if now != state {
            println!("fake speaker: TransportState={now}");
            state = now;
        }
        for (key, was) in changed.iter_mut() {
            let value = if *key == "AlarmsOn" { fake.get("Alarms").matches("Enabled=\"1\"").count().to_string() } else { fake.get(key) };
            if value != *was {
                println!("fake speaker: {key}={value}");
                *was = value;
            }
        }
        thread::sleep(Duration::from_millis(100));
    }
    println!("fake speaker: time is up, stopping");
}

/// What the fake has for the emulator: a Spotify track playing, two favourites (a radio station, which plays at once,
/// and a playlist), three queued songs, one alarm that is on and no sleep timer. Only made-up names and addresses.
fn stock_for_the_emulator(fake: &Fake) {
    spotify_playing(fake);
    fake.set("TransportState", "PLAYING");
    fake.set("SleepTimer", "");
    fake.set(
        "lib:FV:2",
        &[fav_item(1, "Radio 2", RADIO, "object.item.audioItem.audioBroadcast"), fav_item(2, "Today's Top Hits & more", SPOTIFY, "object.container.playlistContainer")].join("\n"),
    );
    queue_of(fake, 3, "1");
    fake.set(
        "Alarms",
        r#"<Alarms><Alarm ID="14" StartTime="07:00:00" Duration="02:00:00" Recurrence="DAILY" Enabled="1" RoomUUID="RINCON_FAKE01400" ProgramURI="x-rincon-buzzer:0" ProgramMetaData="" PlayMode="SHUFFLE_NOREPEAT" Volume="25" IncludeLinkedZones="0"/></Alarms>"#,
    );
}

#[test]
fn the_fake_for_the_emulator_has_what_the_four_phone_screens_read_and_goes_back_to_it() {
    let fake = Fake::start();
    stock_for_the_emulator(&fake);
    let sp = fake.speaker();
    let read = || {
        let favs: Vec<String> = favourites::favourites(&sp).unwrap().into_iter().map(|e| e.title).collect();
        let alarms: Vec<(String, bool)> = alarms::list(&sp, sp.player()).unwrap().rows.iter().map(|r| (r.alarm.id.clone(), r.alarm.enabled)).collect();
        (favs, alarms, queue_edit::read(&sp).unwrap().tracks.len(), sleep::remaining(&sp).unwrap(), fake.get("TransportState"))
    };
    let stocked = (vec!["Radio 2".to_string(), "Today's Top Hits & more".to_string()], vec![("14".to_string(), true)], 3, None, "PLAYING".to_string());
    assert_eq!(read(), stocked);
    // a favourite and a sleep timer change it, and stocking again puts it all back
    let radio = favourites::favourites(&sp).unwrap().remove(0);
    assert_eq!(favourites::start(&sp, &radio, false).unwrap(), Started::Playing);
    sleep::set(&sp, Some(Duration::from_secs(30 * 60))).unwrap();
    assert_ne!(read(), stocked);
    stock_for_the_emulator(&fake);
    assert_eq!(read(), stocked);
}

/// "Check my system" against the fake speaker, with the real adapter. The search itself is never run here: it would send
/// out a broadcast on whatever network this computer is on, so the survey is the real one except for where it looks.
mod system_check {
    use super::*;
    use sonostune::adapters::upnp::UpnpSurvey;
    use sonostune::app::check::check;
    use sonostune::app::coded::{code_of, Code};
    use sonostune::app::ports::{Described, Searched, Survey};
    use sonostune::app::upnp_off::is_off;
    use sonostune::domain::check::{Control, Pairing, Reach};

    /// The real survey, told where to look instead of searching.
    struct At(String);

    impl Survey for At {
        fn search(&self) -> Searched {
            Searched { addresses: vec![self.0.clone()], sources: vec!["127.0.0.1".into()], sources_known: true, ..Searched::default() }
        }
        fn describe(&self, address: &str) -> sonostune::R<Described> {
            UpnpSurvey.describe(address)
        }
        fn pairing(&self, address: &str, unit: &str) -> sonostune::R<Pairing> {
            UpnpSurvey.pairing(address, unit)
        }
        fn mapped(&self, address: &str, unit: &str) -> sonostune::app::ports::Mapped {
            UpnpSurvey.mapped(address, unit)
        }
    }

    fn events(address: &str) -> Box<dyn Events> {
        Box::new(UpnpEvents::new(address))
    }

    #[test]
    fn it_reads_the_description_and_how_the_room_is_set_up() {
        let f = Fake::start();
        let d = UpnpSurvey.describe(&f.addr).unwrap();
        assert_eq!((d.room.as_str(), d.model.as_str(), d.software.as_str(), d.unit.as_str()), ("Fake Room", "Made Up Bar", "99.9-12345", "RINCON_FAKE01400"));
        // the fake's room has a sub and two surrounds
        let p = UpnpSurvey.pairing(&f.addr, &d.unit).unwrap();
        assert_eq!(p, Pairing { satellite: false, stereo_pair: false, sub: true, surrounds: true, group: vec![], pair_half: false, pair_partner: None });
        assert!(UpnpSurvey.pairing(&f.addr, "RINCON_SUB").unwrap().satellite, "the sub is part of the room");
        assert_eq!(f.get("Volume"), "12", "nothing was changed");
    }

    #[test]
    fn rears_nested_in_the_main_unit_are_one_room_with_a_sub_and_surrounds() {
        let f = Fake::start();
        let sp = f.speaker();
        // the rooms to offer as a target (join, move, regroup, say, play): the main unit only, never the sub or a rear
        let rooms = sp.layout_rooms().unwrap();
        assert_eq!(rooms.iter().map(|p| p.room.as_str()).collect::<Vec<_>>(), ["Fake Room"], "{rooms:?}");
        let st = sp.read().unwrap();
        assert!(st.caps.sub && st.caps.surrounds);
        for rear in ["RINCON_SUB", "RINCON_L", "RINCON_R"] {
            let p = UpnpSurvey.pairing(&f.addr, rear).unwrap();
            assert!(p.satellite && !p.sub && !p.surrounds && !p.stereo_pair, "{rear}: {p:?}");
        }
        let report = check(&At(f.addr.clone()), &events, Duration::from_millis(200));
        assert_eq!(report.speakers.len(), 1, "the sub and the rears are not speakers of their own");
        let text = report.text();
        assert!(text.contains("Has a sub.") && text.contains("Has surround speakers."), "{text}");
        assert_eq!(f.get("Volume"), "12", "nothing was changed");
    }

    /// The real room: the main unit's layout lists a Sub and two Era 300 as satellites with addresses, and none of them comes up
    /// in the search (`At` only knows the main unit). Each one is a fake speaker of its own on this computer.
    fn real_room(f: &Fake) -> (Fake, Fake, Fake) {
        let unit = |id: &str, model: &str| {
            let u = Fake::start();
            u.set("UDN", id);
            u.set("Model", model);
            u
        };
        let (sub, left, right) = (unit("RINCON_SUB", "Sonos Sub"), unit("RINCON_L", "Sonos Era 300"), unit("RINCON_R", "Sonos Era 300"));
        let at = |u: &Fake| format!("http://{}/xml/device_description.xml", u.addr);
        f.set("Layout", &format!(
            r#"<ZoneGroupState><ZoneGroups><ZoneGroup Coordinator="RINCON_FAKE01400" ID="RINCON_FAKE01400:1"><ZoneGroupMember UUID="RINCON_FAKE01400" Location="http://{}/xml/device_description.xml" ZoneName="Fake Room" WifiEnabled="0" EthLink="1" HTSatChanMapSet="RINCON_FAKE01400:LF,RF;RINCON_SUB:SW;RINCON_L:LR,LTR;RINCON_R:RR,RTR"><Satellite UUID="RINCON_SUB" Location="{}" ZoneName="Fake Room" Invisible="1"/><Satellite UUID="RINCON_L" Location="{}" ZoneName="Fake Room" Invisible="1"/><Satellite UUID="RINCON_R" Location="{}" ZoneName="Fake Room" Invisible="1"/></ZoneGroupMember></ZoneGroup></ZoneGroups></ZoneGroupState>"#,
            f.addr, at(&sub), at(&left), at(&right)
        ));
        (sub, left, right)
    }

    #[test]
    fn the_check_says_which_unit_plays_which_channel_on_the_real_map_and_changes_nothing() {
        let f = Fake::start();
        let _room = real_room(&f);
        let report = check(&At(f.addr.clone()), &events, Duration::from_millis(200));
        let text = report.text();
        // the rears have an upward channel each: they are still a left and a right rear, and the surround line stays
        assert!(text.contains("Has a sub.") && text.contains("Has surround speakers."), "{text}");
        assert!(text.contains("What each speaker does in this room:"), "{text}");
        for job in ["Front speaker, left and right: Made Up Bar", "Left rear speaker: Sonos Era 300", "Right rear speaker: Sonos Era 300", "Sub: Sonos Sub"] {
            assert!(text.contains(job), "{job} in {text}");
        }
        // they answer, though the search never saw them: nothing says "not found" or "does not answer"
        assert!(!text.contains("not found now") && !text.contains("does not answer") && !text.contains("A job sonostune doesn't know"), "{text}");
        // no unit id and no address in what people share
        assert!(!text.contains("RINCON") && !text.contains("127.0.0.1"), "{text}");
        let v: serde_json::Value = serde_json::from_str(&sonostune::ui::json::check(&report)).unwrap();
        let l = &v["speakers"][0]["layout"];
        let jobs: Vec<(&str, &str)> = l["speakers"].as_array().unwrap().iter().map(|s| (s["job"].as_str().unwrap(), s["status"].as_str().unwrap())).collect();
        assert_eq!(l["state"], "read");
        assert_eq!(jobs, [("front", "answers"), ("left-rear", "answers"), ("right-rear", "answers"), ("sub", "answers")]);
        assert_eq!(f.get("Volume"), "12", "nothing was changed");
    }

    #[test]
    fn a_unit_the_room_lists_that_does_not_answer_is_said_so_and_one_it_does_not_list_is_not_found() {
        let f = Fake::start();
        let (_sub, left, _right) = real_room(&f);
        // the left rear is listed but answers nothing (a broken description)
        left.set("DescFail", "1");
        let text = check(&At(f.addr.clone()), &events, Duration::from_millis(200)).text();
        assert!(text.contains("Left rear speaker: it does not answer."), "{text}");
        assert!(text.contains("Right rear speaker: Sonos Era 300") && text.contains("Sub: Sonos Sub"), "{text}");
        // a unit the map names and the layout does not list
        let layout = f.get("Layout").replace(r#"<Satellite UUID="RINCON_SUB""#, r#"<Satellite UUID="RINCON_ELSEWHERE""#);
        f.set("Layout", &layout);
        let report = check(&At(f.addr.clone()), &events, Duration::from_millis(200));
        let text = report.text();
        assert!(text.contains("Sub: not found now."), "{text}");
        let v: serde_json::Value = serde_json::from_str(&sonostune::ui::json::check(&report)).unwrap();
        let status = |job: &str| v["speakers"][0]["layout"]["speakers"].as_array().unwrap().iter().find(|s| s["job"] == job).unwrap()["status"].as_str().unwrap().to_string();
        assert_eq!((status("sub"), status("left-rear"), status("right-rear")), ("not_listed".to_string(), "silent".to_string(), "answers".to_string()));
    }

    #[test]
    fn a_layout_that_cannot_be_read_says_nothing_about_the_speakers() {
        let f = Fake::start();
        let _room = real_room(&f);
        // the layout call fails for the whole check: the speaker still describes itself
        f.set("fail:GetZoneGroupState", "1");
        let report = check(&At(f.addr.clone()), &events, Duration::from_millis(200));
        let text = report.text();
        assert!(!text.contains("not found now") && !text.contains("does not answer") && !text.contains("Sub:"), "{text}");
        let v: serde_json::Value = serde_json::from_str(&sonostune::ui::json::check(&report)).unwrap();
        assert!(v["speakers"][0]["layout"].is_null() || v["speakers"][0]["layout"]["state"] == "layout_not_read", "{v}");
    }

    #[test]
    fn the_other_half_of_a_pair_that_the_search_did_not_find_is_asked_at_its_address() {
        let f = Fake::start();
        let right = Fake::start();
        right.set("UDN", "RINCON_ERA_R");
        right.set("Model", "Sonos Era 300");
        f.set("Layout", &format!(r#"<ZoneGroupState><ZoneGroups><ZoneGroup Coordinator="RINCON_FAKE01400" ID="RINCON_FAKE01400:1"><ZoneGroupMember UUID="RINCON_FAKE01400" Location="http://{}/xml/device_description.xml" ZoneName="Fake Room" ChannelMapSet="RINCON_FAKE01400:LF,LF;RINCON_ERA_R:RF,RF" EthLink="1"/><ZoneGroupMember UUID="RINCON_ERA_R" Location="http://{}/xml/device_description.xml" ZoneName="Fake Room" Invisible="1"/></ZoneGroup></ZoneGroups></ZoneGroupState>"#, f.addr, right.addr));
        let text = check(&At(f.addr.clone()), &events, Duration::from_millis(200)).text();
        assert!(text.contains("Left speaker of the pair: Made Up Bar") && text.contains("Right speaker of the pair: Sonos Era 300"), "{text}");
        assert!(!text.contains("not found now"), "{text}");
    }

    #[test]
    fn two_era_300_as_a_stereo_pair_are_one_room() {
        let f = Fake::start();
        f.set("Layout", &pair_layout(&f.addr));
        let sp = f.speaker();
        let rooms = sp.layout_rooms().unwrap();
        assert_eq!(rooms.iter().map(|p| p.room.as_str()).collect::<Vec<_>>(), ["Fake Room"], "{rooms:?}");
        let left = UpnpSurvey.pairing(&f.addr, "RINCON_FAKE01400").unwrap();
        assert!(left.stereo_pair && !left.satellite && !left.sub && !left.surrounds, "{left:?}");
        assert_eq!(left.pair_partner.as_deref(), Some("RINCON_ERA_R"));
        let right = UpnpSurvey.pairing(&f.addr, "RINCON_ERA_R").unwrap();
        assert!(right.satellite && right.pair_half && !right.stereo_pair, "{right:?}");
        let st = sp.read().unwrap();
        assert!(!st.caps.sub && !st.caps.surrounds, "a pair is not a sub or surrounds");
        let report = check(&At(f.addr.clone()), &events, Duration::from_millis(200));
        assert_eq!(report.speakers.len(), 1);
        assert!(report.text().contains("stereo pair"), "{}", report.text());
    }

    #[test]
    fn the_connection_is_read_from_the_room_layout_and_nothing_changes() {
        use sonostune::domain::dropoff::Link;
        let f = Fake::start();
        // the fake's layout says its network cable has a link
        assert_eq!(UpnpSurvey.link(&f.addr), Link::Cable);
        assert_eq!(UpnpSurvey.signal(&f.addr), None, "no signal is read until we know where a speaker says it");
        // a speaker with UPnP off turns the layout away: the connection is then unknown, not a guess
        f.upnp_off();
        assert_eq!(UpnpSurvey.link(&f.addr), Link::Unknown);
        assert_eq!(f.get("Volume"), "12");
    }

    #[test]
    fn a_notice_that_arrives_means_the_speaker_can_reach_us_and_the_subscription_is_let_go() {
        let f = Fake::start();
        let report = thread::scope(|s| {
            s.spawn(|| {
                while f.live_subs() == 0 {
                    thread::sleep(Duration::from_millis(20));
                }
                f.notify();
            });
            check(&At(f.addr.clone()), &events, Duration::from_secs(10))
        });
        assert_eq!(report.speakers.len(), 1);
        let s = &report.speakers[0];
        assert_eq!((s.control, s.reach), (Control::Answers, Reach::Yes));
        assert!(s.pairing.sub && s.pairing.surrounds);
        assert_eq!(f.subs("SUBSCRIBE").len(), 1, "one subscription, for the track and the source");
        assert_eq!(f.subs("UNSUBSCRIBE").len(), 1, "and it is let go of");
        assert_eq!(f.live_subs(), 0);
        let text = report.text();
        assert!(text.contains("127.0.0.x") && text.contains("Made Up Bar") && text.contains("Has a sub."), "{text}");
        let port = f.addr.rsplit(':').next().unwrap();
        assert!(!text.contains(&f.addr) && !text.contains(&format!(":{port}")) && !text.contains("RINCON"), "{text}");
        assert_eq!(f.get("Volume"), "12", "nothing was changed");
    }

    #[test]
    fn no_notice_is_said_to_be_a_firewall_and_the_subscription_is_still_let_go() {
        let f = Fake::start();
        let report = check(&At(f.addr.clone()), &events, Duration::from_millis(400));
        assert_eq!(report.speakers[0].reach, Reach::No);
        assert!(report.text().contains("A firewall on this computer may be blocking it"));
        assert_eq!(f.subs("UNSUBSCRIBE").len(), 1);
    }

    #[test]
    fn a_speaker_that_forgets_us_mid_wait_still_gets_the_goodbye() {
        let f = Fake::start();
        let report = thread::scope(|s| {
            s.spawn(|| {
                while f.live_subs() == 0 {
                    thread::sleep(Duration::from_millis(10));
                }
                f.forget_subs();
            });
            check(&At(f.addr.clone()), &events, Duration::from_millis(600))
        });
        assert_eq!(report.speakers[0].reach, Reach::No);
        assert_eq!(f.subs("SUBSCRIBE").len(), 1);
        assert_eq!(f.subs("UNSUBSCRIBE").len(), 1, "the goodbye is sent even when the speaker no longer knows us");
    }

    #[test]
    fn a_speaker_with_upnp_off_describes_itself_says_so_and_is_never_asked_to_subscribe() {
        let f = Fake::start();
        f.upnp_off();
        let d = UpnpSurvey.describe(&f.addr).unwrap();
        assert_eq!(d.room, "Fake Room", "the description still answers");
        let e = UpnpSurvey.pairing(&f.addr, &d.unit).unwrap_err();
        assert!(is_off(&*e) && code_of(&*e) == Code::UpnpOff, "{e}");
        let report = check(&At(f.addr.clone()), &events, Duration::from_secs(1));
        let s = &report.speakers[0];
        assert_eq!((s.control, s.reach), (Control::UpnpOff, Reach::NotChecked));
        assert!(f.subs("SUBSCRIBE").is_empty(), "a 403 would read as a firewall problem");
        assert!(report.text().contains("Takes commands: no. Its UPnP setting is off"));
    }

    #[test]
    fn an_address_nobody_answers_at_is_listed_with_what_to_do() {
        // a port that was free a moment ago and has nothing on it now
        let unused = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let nowhere = unused.local_addr().unwrap().to_string();
        drop(unused);
        let report = check(&At(nowhere), &events, Duration::from_secs(1));
        assert_eq!(report.speakers[0].control, Control::NoAnswer);
        assert!(report.text().contains("Takes commands: no. It did not answer."));
    }
}

// ---------------------------------------------------------------- the volume of a group of rooms

/// Kitchen (the room we talk to), Den (the lead) and Living, three fakes playing as one group, at these volumes.
fn trio(volumes: [i64; 3]) -> [Fake; 3] {
    let fakes = [Fake::start(), Fake::start(), Fake::start()];
    let names = ["Kitchen", "Den", "Living"];
    let ids = ["RINCON_KITCHEN", "RINCON_DEN", "RINCON_LIVING"];
    let members: String = (0..3)
        .map(|i| format!(r#"<ZoneGroupMember UUID="{}" Location="http://{}/xml/device_description.xml" ZoneName="{}"/>"#, ids[i], fakes[i].addr, names[i]))
        .collect();
    let layout = format!(r#"<ZoneGroupState><ZoneGroups><ZoneGroup Coordinator="RINCON_DEN" ID="RINCON_DEN:1">{members}</ZoneGroup></ZoneGroups></ZoneGroupState>"#);
    for (i, f) in fakes.iter().enumerate() {
        f.set("UDN", ids[i]);
        f.set("Volume", &volumes[i].to_string());
        f.set("Layout", &layout);
    }
    // only the lead has a group volume
    fakes[1].set("group", &fakes.iter().map(|f| f.addr.clone()).collect::<Vec<_>>().join(","));
    fakes
}

fn room_of(f: &Fake, uuid: &str, name: &str) -> UpnpSpeaker {
    UpnpSpeaker::new(Player::new(&f.addr, uuid, name))
}

fn volumes(fakes: &[Fake; 3]) -> Vec<String> {
    fakes.iter().map(|f| f.get("Volume")).collect()
}

fn actions_of(f: &Fake) -> Vec<String> {
    f.events.lock().unwrap().actions.clone()
}

fn group_calls(f: &Fake) -> Vec<String> {
    actions_of(f).into_iter().filter(|a| a.ends_with("GroupVolume")).collect()
}

#[test]
fn a_group_volume_goes_to_the_lead_only_and_keeps_the_balance() {
    use sonostune::app::volume::{self, Way};
    let rooms = trio([10, 20, 30]);
    let (sp, st) = (room_of(&rooms[0], "RINCON_KITCHEN", "Kitchen"), store("group-volume"));
    // asked of Kitchen, which is not the lead
    let said = volume::set(&sp, &*st, 40, Way::Group, true).unwrap();
    assert!(said.contains("40") && said.contains("Kitchen, Den and Living"), "{said}");
    assert_eq!(group_calls(&rooms[1]), ["SnapshotGroupVolume", "SetGroupVolume"], "the snapshot comes first, on the lead");
    assert!(group_calls(&rooms[0]).is_empty() && group_calls(&rooms[2]).is_empty(), "no one but the lead hears of the group");
    assert_eq!(volumes(&rooms), ["20", "40", "60"], "10, 20 and 30 doubled");
}

#[test]
fn a_mute_goes_to_the_room_and_a_group_mute_to_the_lead_only() {
    use sonostune::app::mute;
    use sonostune::app::volume::Way;
    let rooms = trio([10, 20, 30]);
    for f in &rooms {
        f.set("Mute", "1");
    }
    let sp = room_of(&rooms[0], "RINCON_KITCHEN", "Kitchen");
    // asked of Kitchen, which is not the lead: the lead gets the one call and every room follows
    let store = store("mute");
    let store = &store.0;
    mute::set(&sp, store, false, Way::Group).unwrap();
    assert_eq!(actions_of(&rooms[1]).iter().filter(|a| *a == "SetGroupMute").count(), 1);
    assert!(rooms.iter().all(|f| f.get("Mute") == "0"), "every room is back on");
    assert!(rooms.iter().all(|f| !actions_of(f).iter().any(|a| a == "SetMute")));
    assert_eq!(volumes(&rooms), ["10", "20", "30"], "the levels stay");
    // one room only: a plain SetMute on that room
    rooms[2].set("Mute", "1");
    mute::set_room(&sp, store, &Player::new(&rooms[2].addr, "RINCON_LIVING", "Living"), false).unwrap();
    assert_eq!(rooms[2].get("Mute"), "0");
    assert_eq!(actions_of(&rooms[2]).iter().filter(|a| *a == "SetMute").count(), 1);
    // and muting is the same call the other way
    mute::set(&sp, store, true, Way::RoomOnly).unwrap();
    assert_eq!((rooms[0].get("Mute"), rooms[1].get("Mute")), ("1".to_string(), "0".to_string()));
}

#[test]
fn a_room_that_does_not_lead_refuses_the_group_volume() {
    let rooms = trio([10, 20, 30]);
    let sp = room_of(&rooms[0], "RINCON_KITCHEN", "Kitchen");
    let me = Player::new(&rooms[0].addr, "RINCON_KITCHEN", "Kitchen");
    assert!(sp.group_volume(&me).is_err(), "the fake refuses it, so asking the wrong room can't pass by accident");
    assert!(sp.group_volume(&Player::new(&rooms[1].addr, "RINCON_DEN", "Den")).is_ok());
}

#[test]
fn room_only_sets_the_volume_of_that_room_and_nothing_else() {
    use sonostune::app::volume::{self, Way};
    let rooms = trio([10, 20, 30]);
    let (sp, st) = (room_of(&rooms[0], "RINCON_KITCHEN", "Kitchen"), store("room-only"));
    volume::set(&sp, &*st, 15, Way::RoomOnly, true).unwrap();
    assert_eq!(volumes(&rooms), ["15", "20", "30"]);
    assert!(rooms.iter().all(|f| group_calls(f).is_empty()));
    assert_eq!(actions_of(&rooms[0]).iter().filter(|a| *a == "SetVolume").count(), 1);
}

#[test]
fn the_same_level_for_every_room_sets_each_room_on_its_own() {
    use sonostune::app::volume::{self, Way};
    let rooms = trio([10, 20, 30]);
    let (sp, st) = (room_of(&rooms[0], "RINCON_KITCHEN", "Kitchen"), store("level-all"));
    volume::set(&sp, &*st, 25, Way::LevelAll, true).unwrap();
    assert_eq!(volumes(&rooms), ["25", "25", "25"]);
    assert!(rooms.iter().all(|f| group_calls(f).is_empty()));
    assert!(rooms.iter().all(|f| actions_of(f).iter().filter(|a| *a == "SetVolume").count() == 1), "one SetVolume to each room");
}

#[test]
fn a_step_is_one_relative_call_that_says_where_it_got_to_and_stops_at_the_ends() {
    let f = Fake::start();
    f.set("Volume", "30");
    let sp = f.speaker();
    let me = Player::new(&f.addr, "RINCON_FAKE01400", "Fake Room");
    assert_eq!(sp.step_room_volume(&me, 4).unwrap(), 34);
    assert_eq!(f.get("Volume"), "34");
    assert_eq!(sp.step_room_volume(&me, -50).unwrap(), 0, "never below 0");
    assert_eq!(sp.step_room_volume(&me, 500).unwrap(), 100, "never above 100, and a huge step is held to what a speaker takes");
    assert_eq!(actions_of(&f).iter().filter(|a| *a == "SetRelativeVolume").count(), 3);
    assert!(!actions_of(&f).iter().any(|a| a == "SetVolume"), "the speaker adds, we never write a level");
}

#[test]
fn a_group_step_goes_to_the_lead_after_a_snapshot_and_keeps_the_balance() {
    use sonostune::app::volume::{self, Way};
    let rooms = trio([10, 20, 30]);
    let (sp, st) = (room_of(&rooms[0], "RINCON_KITCHEN", "Kitchen"), store("group-step"));
    // asked of Kitchen, which is not the lead
    let said = volume::step(&sp, &*st, 6, Way::Group, true).unwrap();
    assert!(said.contains("26") && said.contains("Kitchen, Den and Living"), "{said}");
    assert_eq!(group_calls(&rooms[1]), ["SnapshotGroupVolume", "SetRelativeGroupVolume"], "the snapshot comes first, on the lead");
    assert!(group_calls(&rooms[0]).is_empty() && group_calls(&rooms[2]).is_empty());
    assert_eq!(volumes(&rooms), ["13", "26", "39"], "the group went from 20 to 26, every room by the same factor");
}

#[test]
fn a_fast_drag_on_a_slow_speaker_is_one_request_at_a_time_and_the_last_level_wins() {
    use sonostune::app::fast_volume::{Aim, Reading, VolumeActor};
    use std::sync::mpsc::channel;
    let f = Fake::start();
    f.set("Volume", "30");
    f.slow_volume(Duration::from_millis(40));
    let dir = std::env::temp_dir().join(format!("sonostune-it-fast-volume-{}", std::process::id()));
    let (tx, rx) = channel();
    let actor = VolumeActor::start(Arc::new(f.speaker()), Arc::new(FileStore::at(dir.clone())), move |d| {
        let _ = tx.send(d);
    });
    for level in 31..=60 {
        actor.set(Aim::Own, level, level == 31);
    }
    let done = rx.recv_timeout(Duration::from_secs(10)).expect("told when the run is over");
    assert!(done.said.is_ok(), "{done:?}");
    assert!(matches!(done.now, Some(Reading::Own(60))), "{done:?}");
    assert_eq!(f.get("Volume"), "60", "the last level won");
    assert_eq!(f.most_volume_changes_at_once(), 1, "the speaker was never asked two things at once");
    let sent = actions_of(&f).iter().filter(|a| *a == "SetVolume").count();
    assert!((1..30).contains(&sent), "thirty moves became {sent} requests");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_room_alone_is_asked_nothing_about_groups() {
    use sonostune::app::volume::{self, Way};
    let f = Fake::start();
    let (sp, st) = (f.speaker(), store("alone-volume"));
    let said = volume::set(&sp, &*st, 30, Way::Group, true).unwrap();
    assert_eq!(said, control::change(&f.speaker(), &*store("alone-plain"), sonostune::domain::Setting::Volume, sonostune::domain::Value::Level(30), true).unwrap());
    assert_eq!(f.get("Volume"), "30");
    assert!(group_calls(&f).is_empty());
    volume::set(&sp, &*st, 31, Way::LevelAll, true).unwrap();
    assert_eq!(f.get("Volume"), "31");
    assert!(group_calls(&f).is_empty());
    assert!(volume::levels(&sp).is_none());
    control::undo(&sp, &*st).unwrap();
    assert_eq!(f.get("Volume"), "30", "undo is the plain one");
}

#[test]
fn undo_puts_every_room_of_the_group_back_through_the_settings_folder() {
    use sonostune::app::volume::{self, Way};
    let rooms = trio([10, 20, 30]);
    let (sp, st) = (room_of(&rooms[0], "RINCON_KITCHEN", "Kitchen"), store("group-undo"));
    volume::set(&sp, &*st, 40, Way::Group, true).unwrap();
    assert_eq!(volumes(&rooms), ["20", "40", "60"]);
    // a later run (a new process) reads the step from the folder
    control::undo(&sp, &*st).unwrap();
    assert_eq!(volumes(&rooms), ["10", "20", "30"]);
    volume::set(&sp, &*st, 25, Way::LevelAll, true).unwrap();
    control::undo(&sp, &*st).unwrap();
    assert_eq!(volumes(&rooms), ["10", "20", "30"]);
    // each room was put back with its own SetVolume, not with a group call
    assert_eq!(group_calls(&rooms[1]).len(), 2, "only the one group change made calls to the group");
}

#[test]
fn one_room_that_fails_is_named_and_the_rest_are_still_set() {
    use sonostune::app::volume::{self, Way};
    let rooms = trio([10, 20, 30]);
    let (sp, st) = (room_of(&rooms[0], "RINCON_KITCHEN", "Kitchen"), store("level-all-partly"));
    rooms[2].set("fail:SetVolume", "1");
    let e = volume::set(&sp, &*st, 25, Way::LevelAll, true).unwrap_err();
    let text = e.to_string();
    assert!(text.contains("Living") && text.contains("undo"), "{text}");
    assert_eq!(sonostune::app::coded::code_of(&*e), sonostune::app::coded::Code::PartlyDone);
    assert_eq!(volumes(&rooms), ["25", "25", "30"]);
}

#[test]
fn levels_read_the_group_and_each_room_from_the_speakers() {
    use sonostune::app::volume;
    let rooms = trio([10, 20, 30]);
    let sp = room_of(&rooms[2], "RINCON_LIVING", "Living");
    let l = volume::levels(&sp).unwrap();
    assert_eq!(l.group, 20);
    assert_eq!(l.rooms.iter().map(|(p, v)| (p.room.as_str(), *v)).collect::<Vec<_>>(), [("Kitchen", 10), ("Den", 20), ("Living", 30)]);
}

/// `blind --json` through the real program, with scripted answers on stdin, against the fake speaker.
/// With three rounds the second value is A in exactly one of them, so answering "a" every time gives the first value
/// two votes to one, whatever the random order was.
#[test]
fn blind_runs_from_the_command_line_and_puts_the_setting_back_or_keeps_the_winner() {
    use std::process::{Command, Stdio};
    let fake = Fake::start();
    let home = std::env::temp_dir().join(format!("sonostune-blind-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    let run = |extra: &[&str]| {
        let mut args = vec!["--room", fake.addr.as_str(), "--json", "blind", "loudness", "--rounds", "5"];
        args.extend_from_slice(extra);
        let mut child = Command::new(env!("CARGO_BIN_EXE_sonostune")).env("SONOSTUNE_LANGUAGE", "en")
            .args(&args)
            .env("SONOSTUNE_CONFIG", &home)
            .env_remove("NO_COLOR")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // Enter after A, Enter after B, then the answer, five times
        child.stdin.take().unwrap().write_all(b"\n\na\n\n\na\n\n\na\n\n\na\n\n\na\n").unwrap();
        child.wait_with_output().unwrap()
    };
    assert_eq!(fake.get("Loudness"), "1");

    // no --keep: a script has no one to ask, so the setting is back to what it was
    let out = run(&[]);
    let stdout = String::from_utf8(out.stdout.clone()).unwrap();
    assert!(out.status.success(), "{stdout} {}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(stdout.lines().count(), 1, "only the result on stdout: {stdout:?}");
    let v: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!((v["setting"].as_str(), v["kept"].as_bool(), v["stopped"].as_bool()), (Some("loudness"), Some(false), Some(false)));
    assert_eq!(v["rounds"].as_array().unwrap().len(), 5);
    assert_eq!(v["tally"]["first"], 3);
    assert_eq!(v["tally"]["second"], 2);
    // 3 of 5 can easily be luck: no preference is named, the lead is still given
    assert_eq!((v["winner"].clone(), v["leading"].clone(), v["could_be_luck"].clone()), (serde_json::Value::Null, serde_json::json!(false), serde_json::json!(true)));
    assert_eq!(v["was"], true);
    let questions = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(questions.contains("Round 1 of 5") && questions.contains("Which sounded better?"), "{questions}");
    assert_eq!(fake.get("Loudness"), "1", "back to on");

    // --keep: a lead that could be luck is not kept either (keeping a real winner is tested against the fake speaker in app/blind.rs)
    let out = run(&["--keep"]);
    let v: serde_json::Value = serde_json::from_str(&String::from_utf8(out.stdout.clone()).unwrap()).unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!((v["kept"].as_bool(), v["could_be_luck"].as_bool()), (Some(false), Some(true)));
    assert!(v["winner"].is_null());
    assert_eq!(fake.get("Loudness"), "1", "nothing was kept");
    let _ = std::fs::remove_dir_all(&home);
}

// ---- The states a speaker can be in (#200) ----
//
// Every state is written by hand from the names of the fields (SoCo and the community's Sonos API notes), never copied from a
// real notice, and holds nothing of an account: where an address has an account number it says `sn=0`. A test that needs the
// speaker in one of these states calls its function in `states`; `#198` and later work put theirs there too.
// What each one sets is in its doc comment. None of these shapes has been checked on a speaker yet (the real-speaker list does).

mod states {
    use super::*;

    /// Spotify started through Sonos (a track of the speaker's own queue): the queue is loaded, the track's address starts
    /// `x-sonos-spotify:`, the art is a path on the speaker. 1:23 into 4:56. (The same as `spotify_playing`.)
    pub fn spotify_through_sonos(f: &Fake) {
        spotify_playing(f);
    }

    /// Spotify started from the Spotify app: no queue, a `x-sonos-vli:` address that names the service after a comma, and art
    /// that lives on the internet (https), which the window never fetches. 0:42 into 3:10.
    pub fn spotify_from_the_app(f: &Fake) {
        let uri = "x-sonos-vli:RINCON_FAKE01400:2,spotify:6f3a9c";
        f.set("MediaURI", uri);
        f.set("TrackURI", uri);
        f.set("MediaMeta", "");
        f.set("TrackMeta", "<DIDL-Lite><item><dc:title>Song From The App</dc:title><dc:creator>The Band</dc:creator><upnp:album>Cartoons</upnp:album><upnp:albumArtURI>https://i.scdn.co/image/ab67616d</upnp:albumArtURI></item></DIDL-Lite>");
        f.set("TransportState", "PLAYING");
        f.set("RelTime", "0:00:42");
        f.set("TrackDuration", "0:03:10");
    }

    /// AirPlay: a `x-sonos-vli:` address that names `airplay` after the comma, the track's words and its art from the speaker,
    /// and no length or place (the sending phone keeps those).
    pub fn airplay(f: &Fake) {
        let uri = "x-sonos-vli:RINCON_FAKE01400:2,airplay:5d1e8c";
        f.set("MediaURI", uri);
        f.set("TrackURI", uri);
        f.set("MediaMeta", "");
        f.set("TrackMeta", "<DIDL-Lite><item><dc:title>Song From A Phone</dc:title><dc:creator>The Other Band</dc:creator><upnp:album>Cartoons Two</upnp:album><upnp:albumArtURI>/getaa?s=1&amp;u=x-sonos-vli%3aRINCON_FAKE01400%3a2%2cairplay%3a5d1e8c</upnp:albumArtURI></item></DIDL-Lite>");
        f.set("TransportState", "PLAYING");
        f.set("RelTime", "0:00:00");
        f.set("TrackDuration", "0:00:00");
    }

    /// A radio station. The station's name is kept with what was loaded (`MediaMeta`), the track's own words with the track.
    /// With a track title the stream says what plays ("Artist - Title", `r:streamContent`); without one it says nothing, as
    /// between songs or on a talk station. The logo is on the internet.
    pub fn radio(f: &Fake, track_title: Option<&str>) {
        let uri = "x-sonosapi-stream:s6534?sid=254&flags=8224&sn=0";
        let station = "<DIDL-Lite><item><dc:title>Radio Two</dc:title></item></DIDL-Lite>";
        f.set("MediaURI", uri);
        f.set("TrackURI", uri);
        f.set("MediaMeta", station);
        let now = track_title.map(|t| format!("<r:streamContent>{t}</r:streamContent>")).unwrap_or_default();
        f.set("TrackMeta", &format!("<DIDL-Lite><item><dc:title>Radio Two</dc:title>{now}<upnp:albumArtURI>https://cdn.example/logos/radio-two.png</upnp:albumArtURI></item></DIDL-Lite>"));
        f.set("TransportState", "PLAYING");
        f.set("RelTime", "NOT_IMPLEMENTED");
        f.set("TrackDuration", "NOT_IMPLEMENTED");
    }

    /// A soundbar that plays music (a track in its queue) while its TV input has nothing coming in (`HTAudioIn` 22, "no audio").
    pub fn music_while_the_tv_is_idle(f: &Fake) {
        spotify_playing(f);
        f.set("HTAudioIn", "22");
    }

    /// A volume that is set to fixed (a Port, an Amp or a Connect can be): the speaker says so and ignores every volume command.
    pub fn fixed_volume(f: &Fake) {
        f.set("OutputFixed", "1");
    }

    /// The TV is the source and sends Dolby Digital 5.1 (`HTAudioIn` 18): the TV input's address, no track.
    pub fn tv_on(f: &Fake) {
        f.set("MediaURI", "x-sonos-htastream:RINCON_FAKE01400:spdif");
        f.set("TrackURI", "x-sonos-htastream:RINCON_FAKE01400:spdif");
        f.set("MediaMeta", "");
        f.set("TrackMeta", "");
        f.set("TransportState", "PLAYING");
        f.set("RelTime", "NOT_IMPLEMENTED");
        f.set("TrackDuration", "NOT_IMPLEMENTED");
        f.set("HTAudioIn", "18");
    }
}

/// An announcement that was played in the room: our own address is what is loaded while it plays, and the music is not.
const ANNOUNCEMENT: &str = "http://127.0.0.1:5000/say-1.wav";

/// A file server that serves nothing: the fake speaker never fetches, so the file is "fetched" at once. Only the address matters.
struct StubHost;
struct StubServed;

impl sonostune::app::ports::Served for StubServed {
    fn url(&self) -> &str {
        ANNOUNCEMENT
    }
    fn first_fetch_ms(&self) -> u64 {
        5
    }
}

impl sonostune::app::ports::MediaHost for StubHost {
    fn serve_list(&self, _: &[PathBuf], _: &str) -> sonostune::R<Box<dyn sonostune::app::ports::ServedList>> {
        Err("not used".into())
    }
    fn serve_file(&self, _: &std::path::Path, _: &str) -> sonostune::R<Box<dyn sonostune::app::ports::Served>> {
        Ok(Box::new(StubServed))
    }
    fn serve_bytes(&self, _: &str, _: Vec<u8>, _: &str) -> sonostune::R<Box<dyn sonostune::app::ports::Served>> {
        Err("not used".into())
    }
    fn url_prefix(&self, _: &str) -> Option<String> {
        Some("http://127.0.0.1:5000/".into())
    }
}

/// Run `announce::announce` itself against the fake, as `say` and `announce` do: the file is "served" by a stub host, and
/// the announcement ends the way a real one does, with the speaker going to STOPPED a moment after it started playing.
/// What the stub does not do: serve a real file, or have the speaker fetch it (so `first_fetch_ms` is made up).
///
/// This is the walk after a person said go on: a session from another app (the Spotify app, AirPlay) is refused without that
/// (see `announce_without_a_yes`), so these walks test the put-back that follows the yes.
fn announce_and_put_back(f: &Fake) -> sonostune::app::announce::Report {
    announce_run(f, true)
}

/// The same run when nobody said go on.
fn announce_without_a_yes(f: &Fake) -> sonostune::app::announce::Report {
    announce_run(f, false)
}

fn announce_run(f: &Fake, anyway: bool) -> sonostune::app::announce::Report {
    use sonostune::app::announce::{announce, Options};
    use sonostune::app::ports::{QueueSpeaker, Store};
    // one folder per run: the tests run side by side
    static RUNS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let (sp, st) = (f.speaker(), store(&format!("announce-{}", RUNS.fetch_add(1, Ordering::SeqCst))));
    std::fs::create_dir_all(&st.1).unwrap();
    let file = st.1.join("say-1.wav");
    std::fs::write(&file, b"RIFF").unwrap();
    let stop = AtomicBool::new(false);
    let mut o = Options::new(None, &stop);
    o.poll = Duration::from_millis(20);
    o.anyway = anyway;
    let state = f.store.clone();
    let ender = thread::spawn(move || {
        for _ in 0..500 {
            thread::sleep(Duration::from_millis(10));
            let mut s = state.lock().unwrap();
            if s.get("MediaURI").is_some_and(|u| u == ANNOUNCEMENT) && s.get("TransportState").is_some_and(|t| t == "PLAYING") {
                s.insert("TransportState".into(), "STOPPED".into());
                return;
            }
        }
    });
    let report = announce(&[&sp as &dyn QueueSpeaker], &StubHost, &st.0 as &dyn Store, &file, &o);
    ender.join().unwrap();
    report
}

/// The announcement played in Fake Room and everything is back: nothing failed, nothing is left to do by hand.
fn assert_clean(r: &sonostune::app::announce::Report) {
    assert!(!r.any_failed(), "{r:?}");
    assert_eq!(r.heard, ["Fake Room"], "{r:?}");
}

/// What the window shows for what the speaker says: the strip's lines and buttons, the TV card, and the box at the top.
#[cfg(feature = "gui")]
#[derive(Debug)]
struct Screen {
    strip: bool,
    headline: String,
    byline: String,
    source_word: String,
    buttons: sonostune::domain::strip::Buttons,
    tv_card: Option<String>,
    box_drawn: bool,
    box_word: String,
    box_line: String,
    atmos_why: bool,
}

/// Read the fake the way the window does and decide what it draws, with the window's own functions.
#[cfg(feature = "gui")]
fn screen(f: &Fake) -> Screen {
    use sonostune::domain::strip;
    use sonostune::ui::gui::decisions;
    let sp = f.speaker();
    let now = playback::now(&sp, None).unwrap();
    let st = sp.read().unwrap();
    let shows = strip::visible(&now);
    let card = decisions::build_card(&st, shows && now.source == Source::Tv);
    let (box_word, _, box_line) = decisions::hud_words(&st);
    Screen {
        strip: shows,
        headline: strip::headline(&now),
        byline: strip::byline(&now),
        source_word: now.source.word(),
        buttons: strip::buttons(&now),
        tv_card: card.tv.as_ref().map(|t| t.word.clone()),
        box_drawn: decisions::hud_wanted(shows),
        box_word,
        box_line,
        atmos_why: sonostune::app::atmos::why(&st).is_some(),
    }
}

/// The picture the window would show: asked for from the speaker's own address, as the strip does. None when the address is not
/// the speaker's (a picture on the internet is never fetched), or the speaker has none.
fn picture_of(f: &Fake, now: &sonostune::domain::NowPlaying) -> Option<Vec<u8>> {
    use sonostune::adapters::art;
    let url = now.art.as_deref()?;
    art::fetch(url, art::literal_addr(&f.addr)?, art::TIMEOUT, art::MAX_BYTES).ok()
}

#[test]
fn a_fixed_volume_is_read_hides_the_slider_and_refuses_fade_and_ceiling() {
    use sonostune::app::ceiling::{self, Via};
    use sonostune::app::fade::{self, Opts, Pace};
    use sonostune::domain::fade::Way;
    struct NoWait;
    impl Pace for NoWait {
        fn wait(&self, _: Duration) -> bool {
            true
        }
    }
    let f = Fake::start();
    let sp = f.speaker();
    // a speaker that does not say anything about it is not fixed, and keeps its slider
    assert!(!sp.read().unwrap().caps.fixed_volume);
    assert_eq!(sp.has_fixed_volume(), Some(false));
    states::fixed_volume(&f);
    assert!(sp.read().unwrap().caps.fixed_volume, "read with the other things the speaker can and can't do");
    assert_eq!(sp.has_fixed_volume(), Some(true));
    let st = store("fixed-volume");
    let asked = Opts { way: Way::Out, length: Duration::from_secs(300), to: None, only_if_playing: false };
    let e = fade::fade(&sp, &st.0, &asked, &NoWait, &mut |_| {}).unwrap_err().to_string();
    assert!(e.contains("is fixed") && e.contains("Sonos app"), "{e}");
    let e = ceiling::set(&sp, &st.0, Some(30), Via::Terminal).unwrap_err().to_string();
    assert!(e.contains("is fixed") && e.contains("Sonos app"), "{e}");
    assert_eq!(ceiling::standing(&st.0, &sp.player().uuid).unwrap(), None);
    assert_eq!(f.get("Volume"), "12", "nothing was changed");
    // one failed read keeps the last answer, so the window's slider doesn't come and go
    f.set("fail:GetOutputFixed", "1");
    assert_eq!(sp.has_fixed_volume(), Some(true));
    assert!(sp.read().unwrap().caps.fixed_volume);
    f.unset("fail:GetOutputFixed");
    // and a command that goes through anyway changes nothing on a fixed volume
    sp.write(sonostune::domain::Setting::Volume, sonostune::domain::Value::Level(40)).unwrap();
    assert_eq!(f.get("Volume"), "12");
}

#[test]
fn a_room_that_went_from_fixed_to_variable_is_noticed_and_its_ceiling_is_kept_again() {
    use sonostune::app::ceiling::{pull, VolumeFixed};
    let f = Fake::start();
    states::fixed_volume(&f);
    let sp = UpnpSpeaker::new(f.player()).with_fixed_age(Duration::from_millis(40));
    let me = sp.player().clone();
    // fixed: the ceiling is not enforced, and it says so as it is
    let e = pull(&sp, &me, 5).unwrap_err();
    assert!(e.downcast_ref::<VolumeFixed>().is_some(), "{e}");
    assert_eq!(f.get("Volume"), "12");
    // the room is set to variable in the Sonos app; within the age the kept answer still stands
    f.set("OutputFixed", "0");
    assert!(pull(&sp, &me, 5).is_err());
    // after the age it is asked again, and the ceiling holds
    thread::sleep(Duration::from_millis(80));
    assert!(pull(&sp, &me, 5).unwrap().is_some());
    assert_eq!(f.get("Volume"), "5");
    assert_eq!(sp.last_known_fixed(), Some(false));
}

#[test]
fn a_speaker_without_the_question_is_not_fixed_and_is_not_asked_again() {
    let f = Fake::start();
    f.set("NoOutputFixed", "1");
    let sp = f.speaker();
    assert_eq!(sp.has_fixed_volume(), Some(false));
    assert_eq!(f.asked_fixed(), 1);
    // it would say yes now, but "no such question" was the answer and it does not change
    f.unset("NoOutputFixed");
    states::fixed_volume(&f);
    assert_eq!(sp.has_fixed_volume(), Some(false));
    assert!(!sp.read().unwrap().caps.fixed_volume);
    assert_eq!(sp.last_known_fixed(), Some(false));
    assert_eq!(f.asked_fixed(), 1, "never asked again");
}

#[test]
fn the_last_answer_serves_the_often_asked_and_every_room_keeps_its_own() {
    let (f, other) = (Fake::start(), Fake::start());
    let sp = f.speaker();
    // never asked: the first ask goes to the speaker, then the answer is kept
    assert_eq!(sp.last_known_fixed(), Some(false));
    states::fixed_volume(&f);
    assert_eq!(sp.last_known_fixed(), Some(false), "kept: the speaker is not asked again");
    assert_eq!(f.asked_fixed(), 1);
    assert_eq!(sp.has_fixed_volume(), Some(true), "a fresh ask learns it");
    assert_eq!(sp.last_known_fixed(), Some(true));
    // another room: kept by its unit id on this speaker
    let room = Player { uuid: "RINCON_OTHER".into(), ..other.player() };
    states::fixed_volume(&other);
    assert_eq!(sp.room_last_known_fixed(&room), Some(true));
    assert_eq!(sp.room_last_known_fixed(&room), Some(true));
    assert_eq!(other.asked_fixed(), 1, "asked once");
    other.set("fail:GetOutputFixed", "1");
    assert_eq!(sp.room_has_fixed_volume(&room), Some(true), "a fresh ask that fails keeps the answer");
    assert_eq!(sp.room_last_known_fixed(&room), Some(true));
    // this room is answered from the same kept answer
    assert_eq!(sp.room_last_known_fixed(&sp.player().clone()), Some(true));
}

#[test]
fn spotify_through_sonos_goes_from_the_answer_to_the_screen_and_back_after_an_announcement() {
    let f = Fake::start();
    states::spotify_through_sonos(&f);
    let sp = f.speaker();
    let n = playback::now(&sp, None).unwrap();
    assert_eq!((n.source.clone(), n.state), (Source::Spotify, Play::Playing));
    assert_eq!((n.title.as_str(), n.artist.as_str(), n.album.as_str()), ("Tom & Jerry", "The Band", "Cartoons"));
    // the art is the speaker's own path, and the speaker hands the picture out
    assert!(picture_of(&f, &n).is_some_and(|p| p.starts_with(b"\x89PNG")));
    assert!(f.get("art:asked").starts_with("/getaa?s=1&u=x-sonos-spotify"), "{}", f.get("art:asked"));
    #[cfg(feature = "gui")]
    {
        let s = screen(&f);
        assert!(s.strip && !s.box_drawn, "the strip shows, so the box stays away: {s:?}");
        assert_eq!((s.headline.as_str(), s.byline.as_str(), s.source_word.as_str()), ("Tom & Jerry", "The Band - Cartoons", "Spotify"));
        assert!(s.buttons.previous && s.buttons.next && s.buttons.seek && s.buttons.play_pause && s.buttons.playing);
        assert_eq!(s.tv_card, None);
    }
    // the queue is loaded again, the place in the track found again, and it plays
    assert_clean(&announce_and_put_back(&f));
    assert_eq!(f.get("MediaURI"), "x-rincon-queue:RINCON_FAKE01400#0");
    assert_eq!((f.get("TransportState"), f.get("Pressed")), ("PLAYING".to_string(), "seek 0:01:23".to_string()));
}

#[test]
fn spotify_from_the_app_goes_from_the_answer_to_the_screen_with_its_picture_from_the_speaker() {
    let f = Fake::start();
    states::spotify_from_the_app(&f);
    let sp = f.speaker();
    let n = playback::now(&sp, None).unwrap();
    assert_eq!((n.source.clone(), n.state), (Source::Spotify, Play::Playing));
    assert_eq!(n.source.word(), "Spotify");
    assert_eq!((n.title.as_str(), n.artist.as_str(), n.album.as_str()), ("Song From The App", "The Band", "Cartoons"));
    assert_eq!((n.position, n.duration), (Some(Duration::from_secs(42)), Some(Duration::from_secs(190))));
    // the picture lives on the internet; the window asks the speaker for its own copy
    let art = n.art.clone().expect("art");
    assert!(art.starts_with(&format!("http://{}/getaa?s=1&u=x-sonos-vli", f.addr)), "{art}");
    assert!(!art.contains("scdn"), "the internet address is not used: {art}");
    assert!(picture_of(&f, &n).is_some_and(|p| p.starts_with(b"\x89PNG")));
    assert!(f.get("art:asked").starts_with("/getaa?s=1&u=x-sonos-vli"), "{}", f.get("art:asked"));
    // what is shown or written down never has the query: it holds the address of what plays
    assert!(!sonostune::domain::now::art_for_show(&art).contains('?'));
    #[cfg(feature = "gui")]
    {
        let s = screen(&f);
        assert!(s.strip && !s.box_drawn, "{s:?}");
        assert_eq!((s.headline.as_str(), s.source_word.as_str()), ("Song From The App", "Spotify"));
        assert!(s.buttons.seek && s.buttons.play_pause);
    }
    // a speaker with no picture of it leaves the window with a plain square, not an error
    f.set("art:missing", "1");
    assert!(picture_of(&f, &n).is_none());
}

#[test]
fn spotify_from_the_app_is_put_back_by_its_address_and_where_it_was() {
    let f = Fake::start();
    states::spotify_from_the_app(&f);
    assert_clean(&announce_and_put_back(&f));
    assert_eq!(f.get("MediaURI"), "x-sonos-vli:RINCON_FAKE01400:2,spotify:6f3a9c");
    assert_eq!((f.get("TransportState"), f.get("Pressed")), ("PLAYING".to_string(), "seek 0:00:42".to_string()));
}

/// A session from another app is not interrupted when nobody said go on: the room is left exactly as it is.
fn assert_left_alone(f: &Fake, r: &sonostune::app::announce::Report, uri: &str) {
    assert!(r.any_failed() && r.heard.is_empty() && !r.stopped, "{r:?}");
    let said = r.text();
    assert!(said.contains("can't put it back") && said.contains("--anyway"), "{said}");
    assert!(!said.contains("RINCON") && !said.contains("vli"), "the address is never shown: {said}");
    assert_eq!(f.get("MediaURI"), uri, "nothing was loaded");
    assert_eq!(f.get("TransportState"), "PLAYING", "nothing was stopped");
    assert_eq!(f.get("Pressed"), "", "no button was pressed");
}

#[test]
fn announcing_over_spotify_from_the_app_without_a_yes_refuses_and_changes_nothing() {
    let f = Fake::start();
    states::spotify_from_the_app(&f);
    let r = announce_without_a_yes(&f);
    assert_left_alone(&f, &r, "x-sonos-vli:RINCON_FAKE01400:2,spotify:6f3a9c");
    assert!(r.text().contains("Spotify"), "{}", r.text());
}

#[test]
fn announcing_over_airplay_without_a_yes_refuses_and_changes_nothing() {
    let f = Fake::start();
    states::airplay(&f);
    let r = announce_without_a_yes(&f);
    assert_left_alone(&f, &r, "x-sonos-vli:RINCON_FAKE01400:2,airplay:5d1e8c");
    assert!(r.text().contains("AirPlay"), "{}", r.text());
}

#[test]
fn airplay_goes_from_the_answer_to_the_screen() {
    let f = Fake::start();
    states::airplay(&f);
    let sp = f.speaker();
    let n = playback::now(&sp, None).unwrap();
    assert_eq!(n.state, Play::Playing);
    assert_ne!(n.source, Source::Spotify, "not Spotify because it looks like the Spotify app's address");
    assert_ne!(n.source, Source::Tv);
    assert_eq!((n.title.as_str(), n.artist.as_str(), n.album.as_str()), ("Song From A Phone", "The Other Band", "Cartoons Two"));
    // no length: no bar to move
    assert_eq!((n.position, n.duration), (Some(Duration::ZERO), None));
    assert!(n.art.as_deref().is_some_and(|a| a.starts_with(&format!("http://{}/getaa", f.addr))));
    assert!(picture_of(&f, &n).is_some());
    #[cfg(feature = "gui")]
    {
        let s = screen(&f);
        assert!(s.strip && !s.box_drawn, "{s:?}");
        assert_eq!((s.headline.as_str(), s.byline.as_str()), ("Song From A Phone", "The Other Band - Cartoons Two"));
        assert!(!s.buttons.seek, "no length, no seeking");
        assert_eq!(s.tv_card, None);
    }
    // loaded again by the same address; what plays on is up to the phone
    assert_clean(&announce_and_put_back(&f));
    assert_eq!(f.get("MediaURI"), "x-sonos-vli:RINCON_FAKE01400:2,airplay:5d1e8c");
    assert_eq!(f.get("TransportState"), "PLAYING");
}

#[test]
fn a_radio_station_with_a_track_title_shows_the_track_and_the_station() {
    let f = Fake::start();
    states::radio(&f, Some("Miles - So What"));
    let sp = f.speaker();
    let n = playback::now(&sp, None).unwrap();
    assert_eq!((n.source.clone(), n.state), (Source::Radio, Play::Playing));
    assert_eq!((n.title.as_str(), n.artist.as_str()), ("Radio Two", "Miles - So What"));
    // the logo is on the internet: the window does not go and fetch it
    assert_eq!(n.art.as_deref(), Some("https://cdn.example/logos/radio-two.png"));
    assert!(picture_of(&f, &n).is_none());
    assert_eq!(f.get("art:asked"), "", "nothing was asked of the speaker for it either");
    #[cfg(feature = "gui")]
    {
        let s = screen(&f);
        assert!(s.strip && !s.box_drawn, "{s:?}");
        assert_eq!((s.headline.as_str(), s.byline.as_str(), s.source_word.as_str()), ("Radio Two", "Miles - So What", "radio"));
        assert!(s.buttons.play_pause && !s.buttons.next && !s.buttons.previous && !s.buttons.seek);
    }
    // the station is loaded again with its name
    assert_clean(&announce_and_put_back(&f));
    assert_eq!(f.get("MediaURI"), "x-sonosapi-stream:s6534?sid=254&flags=8224&sn=0");
    assert_eq!(f.get("MediaMeta"), "<DIDL-Lite><item><dc:title>Radio Two</dc:title></item></DIDL-Lite>");
    assert_eq!(f.get("TransportState"), "PLAYING");
}

#[test]
fn a_radio_station_without_a_track_title_shows_the_station_alone() {
    let f = Fake::start();
    states::radio(&f, None);
    let n = playback::now(&f.speaker(), None).unwrap();
    assert_eq!((n.source.clone(), n.title.as_str(), n.artist.as_str()), (Source::Radio, "Radio Two", ""));
    #[cfg(feature = "gui")]
    {
        let s = screen(&f);
        assert!(s.strip && !s.box_drawn, "{s:?}");
        assert_eq!((s.headline.as_str(), s.byline.as_str()), ("Radio Two", ""));
    }
    // a station that sends no name at all still has a line: what the source is
    f.set("TrackMeta", "");
    f.set("MediaMeta", "");
    let n = playback::now(&f.speaker(), None).unwrap();
    assert_eq!(n.title, "");
    assert_eq!(sonostune::domain::strip::headline(&n), "Radio");
}

#[test]
fn a_soundbar_playing_music_while_the_tv_is_idle_shows_the_music_and_not_the_tv() {
    let f = Fake::start();
    states::music_while_the_tv_is_idle(&f);
    let n = playback::now(&f.speaker(), None).unwrap();
    assert_eq!((n.source.clone(), n.title.as_str()), (Source::Spotify, "Tom & Jerry"));
    #[cfg(feature = "gui")]
    {
        use sonostune::domain::Family;
        let st = f.speaker().read().unwrap();
        assert!(st.caps.tv && st.format.family() == Family::Silent, "a soundbar with a TV input that has nothing coming in");
        assert!(!sonostune::ui::gui::decisions::on_tv_input(&st), "having a TV input is not being on it");
        let s = screen(&f);
        assert!(s.strip && !s.box_drawn && s.tv_card.is_none(), "the card is for the music: {s:?}");
        assert_eq!(s.headline, "Tom & Jerry");
        assert!(!s.atmos_why);
        // while nothing plays, the box is what is drawn, and it says playing or stopped, not the TV's idle word
        f.set("TransportState", "STOPPED");
        let s = screen(&f);
        assert!(!s.strip && s.box_drawn, "{s:?}");
        assert_eq!((s.box_word.as_str(), s.box_line.as_str()), ("stopped", ""), "{s:?}");
    }
}

#[test]
fn a_soundbar_with_the_tv_on_shows_the_tv_card_and_why_when_it_is_not_atmos() {
    let f = Fake::start();
    states::tv_on(&f);
    let n = playback::now(&f.speaker(), None).unwrap();
    assert_eq!((n.source.clone(), n.title.as_str(), n.art.clone()), (Source::Tv, "", None));
    assert_eq!(n.controls, Controls::default());
    #[cfg(feature = "gui")]
    {
        let s = screen(&f);
        assert!(s.strip && !s.box_drawn, "the one card shows the TV: {s:?}");
        assert!(s.tv_card.is_some(), "{s:?}");
        assert!(!s.buttons.next && !s.buttons.seek && !s.buttons.previous, "the TV has no track buttons: {s:?}");
        assert_eq!(s.source_word, "TV");
        assert!(s.atmos_why, "the fake plays Atmos and is sent Dolby 5.1: the card says why");
        f.set("HTAudioIn", "59");
        assert!(!screen(&f).atmos_why, "sent Atmos, there is nothing to explain");
        f.set("HTAudioIn", "18");
        // and when the soundbar itself stops, it is the box with the TV's format
        f.set("TransportState", "STOPPED");
        let s = screen(&f);
        assert!(!s.strip && s.box_drawn, "{s:?}");
        assert_eq!(s.box_line, "Dolby 5.1");
    }
    // the TV comes back after an announcement, and nothing is sought in it
    assert_clean(&announce_and_put_back(&f));
    assert_eq!(f.get("MediaURI"), "x-sonos-htastream:RINCON_FAKE01400:spdif");
    assert_eq!(f.get("Pressed"), "");
}

#[test]
fn a_source_that_refuses_to_be_loaded_again_is_not_put_back_and_the_announcement_is_not_refused() {
    let f = Fake::start();
    states::spotify_from_the_app(&f);
    f.refuse_to_load("x-sonos-vli:");
    let sp = f.speaker();
    // our own address is loaded without trouble
    sp.set_media(&sonostune::domain::Media { uri: ANNOUNCEMENT.into(), meta: String::new() }).unwrap();
    // the music is turned away, and the put-back says so (the caller names the source)
    let before = sonostune::domain::Media { uri: "x-sonos-vli:RINCON_FAKE01400:2,spotify:6f3a9c".into(), meta: String::new() };
    let e = sonostune::app::announce::put_source_back(&sp, &before, None, Some(Duration::from_secs(42)), true).unwrap_err().to_string();
    assert!(!e.is_empty());
    // and `announce` itself says that the room is not back, and does not claim it is
    f.set("MediaURI", "x-sonos-vli:RINCON_FAKE01400:2,spotify:6f3a9c");
    f.set("TransportState", "PLAYING");
    let r = announce_and_put_back(&f);
    assert!(r.any_failed() && !r.problems.is_empty(), "{r:?}");
    assert_eq!(f.get("MediaURI"), ANNOUNCEMENT, "nothing else was loaded");
    assert_ne!(f.get("TransportState"), "PLAYING", "and nothing was played in the room's name");
    // a queue and the TV are still taken
    f.refuse_to_load("x-sonosapi-");
    let queue = sonostune::domain::Media { uri: "x-rincon-queue:RINCON_FAKE01400#0".into(), meta: String::new() };
    sonostune::app::announce::put_source_back(&sp, &queue, None, None, false).unwrap();
    assert_eq!(f.get("MediaURI"), "x-rincon-queue:RINCON_FAKE01400#0");
}

#[test]
fn a_source_that_refuses_to_seek_is_still_put_back_and_played() {
    let f = Fake::start();
    states::spotify_from_the_app(&f);
    f.refuse_seek();
    // the place in it is not worth failing the rest for
    assert_clean(&announce_and_put_back(&f));
    assert_eq!(f.get("MediaURI"), "x-sonos-vli:RINCON_FAKE01400:2,spotify:6f3a9c");
    assert_eq!(f.get("TransportState"), "PLAYING");
    assert_eq!(f.get("Pressed"), "", "the seek was turned away");
    // a press of the bar in the window is told no, with the speaker's reason
    let e = playback::act(&f.speaker(), None, Action::Seek(Duration::from_secs(60))).unwrap_err().to_string();
    assert!(!e.is_empty());
}

/// A clock that only moves when told.
#[derive(Clone, Default)]
struct StillClock(Arc<Mutex<Duration>>);

impl Clock for StillClock {
    fn now(&self) -> Duration {
        *self.0.lock().unwrap()
    }
}

/// What the speaker's AVTransport notice looks like, from the names of its fields: a LastChange with the transport state and
/// the address of the track, escaped inside the property.
fn avt_notice(state: &str, track: &str) -> String {
    let change = format!(r#"<Event xmlns="urn:schemas-upnp-org:metadata-1-0/AVT/"><InstanceID val="0"><TransportState val="{state}"/><CurrentTrackURI val="{track}"/></InstanceID></Event>"#);
    format!(r#"<e:propertyset xmlns:e="urn:schemas-upnp-org:event-1-0"><e:property><LastChange>{}</LastChange></e:property></e:propertyset>"#, escape(&change))
}

#[test]
fn notices_that_come_before_the_window_looks_are_one_wake_up_and_a_new_number_wakes_it_again() {
    let f = Fake::start();
    states::spotify_from_the_app(&f);
    let mut w = Watcher::start(Arc::new(UpnpEvents::new(&f.addr)), StillClock::default());
    let secs = Duration::from_secs;
    // the speaker repeats itself: the same notice, with the same number, twice before the window looks
    let body = avt_notice("PLAYING", "x-sonos-vli:RINCON_FAKE01400:2,spotify:6f3a9c");
    assert_eq!(f.notify_service("AVTransport", 3, &body), "HTTP/1.1 200 OK");
    assert_eq!(f.notify_service("AVTransport", 3, &body), "HTTP/1.1 200 OK");
    assert!(w.wait(secs(2)));
    assert!(!w.wait(Duration::ZERO), "two notices that came before the window looked are one wake-up");
    assert_eq!(w.take_note(), None);
    assert!(w.slow(), "notices are coming in, so the reads slow down");
    // the speaker moves on and says so with the next number: the window wakes again and shows it
    states::radio(&f, Some("Miles - So What"));
    f.notify_service("AVTransport", 4, &avt_notice("PLAYING", "x-sonosapi-stream:s6534?sid=254&flags=8224&sn=0"));
    assert!(w.wait(secs(2)), "a new number is a new notice");
    assert_eq!(playback::now(&f.speaker(), None).unwrap().title, "Radio Two");
    #[cfg(feature = "gui")]
    assert_eq!(screen(&f).headline, "Radio Two");
    // The product does not read the number: a repeat that comes after the window looked wakes it once more, which costs one
    // read of the speaker and shows the same thing.
    f.notify_service("AVTransport", 4, &avt_notice("PLAYING", "x-sonosapi-stream:s6534?sid=254&flags=8224&sn=0"));
    assert!(w.wait(secs(2)));
    assert_eq!(playback::now(&f.speaker(), None).unwrap().title, "Radio Two");
    w.finish();
}

#[test]
fn a_notice_that_arrives_late_does_not_make_the_window_show_old_news() {
    let f = Fake::start();
    states::spotify_from_the_app(&f);
    let mut w = Watcher::start(Arc::new(UpnpEvents::new(&f.addr)), StillClock::default());
    // the speaker moved on to a radio station; the notice about the Spotify track comes after
    states::radio(&f, Some("Miles - So What"));
    f.notify_service("AVTransport", 0, &avt_notice("PLAYING", "x-sonos-vli:RINCON_FAKE01400:2,spotify:6f3a9c"));
    assert!(w.wait(Duration::from_secs(2)));
    assert_eq!(w.take_note(), None);
    let n = playback::now(&f.speaker(), None).unwrap();
    assert_eq!((n.source, n.title.as_str()), (Source::Radio, "Radio Two"), "what is shown is what the speaker says now, not what the notice says");
    #[cfg(feature = "gui")]
    {
        let s = screen(&f);
        assert!(s.strip && !s.box_drawn, "{s:?}");
        assert_eq!((s.headline.as_str(), s.byline.as_str(), s.source_word.as_str()), ("Radio Two", "Miles - So What", "radio"));
    }
    w.finish();
}

#[test]
fn notices_that_all_arrive_when_the_subscription_starts_are_one_wake_up_and_the_window_reads_the_speaker() {
    let f = Fake::start();
    states::airplay(&f);
    let note = |state, n: u32| avt_notice(state, &format!("x-sonos-vli:RINCON_FAKE01400:2,airplay:5d1e8c{n}"));
    f.first_notices("AVTransport", &[note("TRANSITIONING", 1), note("PLAYING", 2), note("PLAYING", 3)]);
    f.first_notices("RenderingControl", &[PLAIN_BODY.to_string()]);
    let mut w = Watcher::start(Arc::new(UpnpEvents::new(&f.addr)), StillClock::default());
    // they come right after the yes, one after the other; wait (at most 10 s) until all four have landed, so they are one burst
    let t0 = std::time::Instant::now();
    while f.events.lock().unwrap().first_sent < 4 {
        assert!(t0.elapsed() < Duration::from_secs(10), "the four notices never all came");
        thread::sleep(Duration::from_millis(10));
    }
    assert!(w.wait(Duration::from_secs(2)));
    assert!(!w.wait(Duration::ZERO), "one wake-up for the burst");
    assert!(w.slow(), "and notices are coming in, so the reads slow down");
    assert_eq!(playback::now(&f.speaker(), None).unwrap().title, "Song From A Phone");
    #[cfg(feature = "gui")]
    {
        let s = screen(&f);
        assert!(s.strip && !s.box_drawn, "{s:?}");
        assert_eq!(s.headline, "Song From A Phone");
    }
    // the next notice has the next number, and wakes the window again
    f.notify_service("AVTransport", 3, &avt_notice("PAUSED_PLAYBACK", "x-sonos-vli:RINCON_FAKE01400:2,airplay:5d1e8c"));
    f.set("TransportState", "PAUSED_PLAYBACK");
    assert!(w.wait(Duration::from_secs(2)));
    assert_eq!(playback::now(&f.speaker(), None).unwrap().state, Play::Paused);
    assert_eq!(w.take_note(), None);
    w.finish();
}

// ---------------------------------------------------------------- the music library of a speaker, over SOAP

mod speaker_library {
    use super::*;
    use sonostune::adapters::upnp::speakerlib::UpnpSpeakerLibrary;
    use sonostune::app::library as music;
    use sonostune::app::ports::{MediaServer, SaidNo};
    use sonostune::domain::musicserver::Share;

    fn album(id: &str, title: &str, res: Option<&str>) -> String {
        let res = res.map(|r| format!("<res protocolInfo=\"x-rincon-playlist:*:*:*\">{r}</res>")).unwrap_or_default();
        format!("<container id=\"{id}\" parentID=\"A:ALBUM\" restricted=\"true\" childCount=\"9\"><dc:title>{title}</dc:title><upnp:class>object.container.album.musicAlbum</upnp:class>{res}</container>")
    }

    fn song(n: usize) -> String {
        format!("<item id=\"S://nas/m/{n}.mp3\" parentID=\"A:TRACKS\" restricted=\"true\"><res protocolInfo=\"x-file-cifs:*:audio/mpeg:*\">x-file-cifs://nas/m/{n}.mp3</res><dc:title>Song {n}</dc:title><upnp:class>object.item.audioItem.musicTrack</upnp:class></item>")
    }

    fn lib(fake: &Fake) -> UpnpSpeakerLibrary {
        UpnpSpeakerLibrary::new(fake.player())
    }

    #[test]
    fn a_speaker_with_no_library_is_missing_whether_it_lists_nothing_or_has_no_such_object() {
        let fake = Fake::start();
        assert_eq!(lib(&fake).share().unwrap(), Share::Missing, "0 matches");
        let body = fake.get("body:Browse");
        assert!(body.contains("<ObjectID>A:TRACKS</ObjectID>") && body.contains("<RequestedCount>1</RequestedCount>"), "{body}");
        fake.set("refuse:Browse", "1");
        assert_eq!(lib(&fake).share().unwrap(), Share::Missing, "no such object");
    }

    #[test]
    fn a_library_with_songs_is_ready_and_one_that_is_still_being_read_says_so() {
        let fake = Fake::start();
        fake.set("lib:A:TRACKS", &song(1));
        assert_eq!(lib(&fake).share().unwrap(), Share::Ready);
        fake.set("indexing", "1");
        assert_eq!(lib(&fake).share().unwrap(), Share::Updating, "reading, with something there already");
        fake.unset("lib:A:TRACKS");
        assert_eq!(lib(&fake).share().unwrap(), Share::Updating, "reading, with nothing there yet");
    }

    #[test]
    fn a_speaker_that_cannot_be_reached_is_an_error_not_a_missing_library() {
        let l = UpnpSpeakerLibrary::new(Player::new("127.0.0.1:1", "RINCON_NONE", "Gone"));
        assert!(l.share().is_err());
    }

    #[test]
    fn a_container_the_speaker_describes_is_queued_with_its_own_address_and_description() {
        let fake = Fake::start();
        let own = "x-rincon-playlist:RINCON_OTHER01400#A:ALBUM/Abbey%20Road";
        fake.set("meta:A:ALBUM/Abbey%20Road", &album("A:ALBUM/Abbey%20Road", "Abbey Road", Some(own)));
        let w = lib(&fake).whole("A:ALBUM/Abbey%20Road").unwrap().unwrap();
        assert_eq!((w.title.as_str(), w.media.uri.as_str()), ("Abbey Road", own));
        assert!(w.media.meta.starts_with("<DIDL-Lite ") && w.media.meta.contains("<dc:title>Abbey Road</dc:title>") && w.media.meta.ends_with("</container></DIDL-Lite>"), "{}", w.media.meta);
        let body = fake.get("body:Browse");
        for want in ["<ObjectID>A:ALBUM/Abbey%20Road</ObjectID>", "<BrowseFlag>BrowseMetadata</BrowseFlag>", "<RequestedCount>1</RequestedCount>"] {
            assert!(body.contains(want), "{want} missing in {body}");
        }
    }

    #[test]
    fn a_container_with_no_address_falls_back_to_the_queue_address_of_the_room_that_was_browsed() {
        let fake = Fake::start();
        fake.set("meta:A:ALBUM/Blue", &album("A:ALBUM/Blue", "Blue", None));
        let w = lib(&fake).whole("A:ALBUM/Blue").unwrap().unwrap();
        assert_eq!(w.media.uri, "x-rincon-playlist:RINCON_FAKE01400#A:ALBUM/Blue", "the unit of the room asked");
        assert!(w.media.meta.contains("object.container.album.musicAlbum") && w.media.meta.contains("<dc:title>Blue</dc:title>"), "{}", w.media.meta);
        // an address that is too long, or one with control characters, is not trusted either
        fake.set("meta:A:ALBUM/Long", &album("A:ALBUM/Long", "Long", Some(&format!("x-rincon-playlist:RINCON_X#{}", "a".repeat(2100)))));
        assert_eq!(lib(&fake).whole("A:ALBUM/Long").unwrap().unwrap().media.uri, "x-rincon-playlist:RINCON_FAKE01400#A:ALBUM/Long");
        fake.set("meta:A:ALBUM/Ctl", &album("A:ALBUM/Ctl", "Ctl", Some("x-rincon-playlist:RINCON_X#a\u{7}b")));
        assert_eq!(lib(&fake).whole("A:ALBUM/Ctl").unwrap().unwrap().media.uri, "x-rincon-playlist:RINCON_FAKE01400#A:ALBUM/Ctl");
        // a description of more than 32 KiB is not handed back
        let big = album("A:ALBUM/Big", &"t".repeat(33 * 1024), Some("x-rincon-playlist:RINCON_X#big"));
        fake.set("meta:A:ALBUM/Big", &big);
        assert_eq!(lib(&fake).whole("A:ALBUM/Big").unwrap().unwrap().media.uri, "x-rincon-playlist:RINCON_FAKE01400#A:ALBUM/Big");
    }

    #[test]
    fn something_that_is_not_a_container_and_has_no_good_address_is_not_queued_whole() {
        let fake = Fake::start();
        fake.set("meta:A:TRACKS/x", "<item id=\"A:TRACKS/x\"><dc:title>No address</dc:title><upnp:class>object.item.audioItem.musicTrack</upnp:class></item>");
        assert!(lib(&fake).whole("A:TRACKS/x").unwrap().is_none());
        fake.set("meta:A:TRACKS/y", "");
        assert!(lib(&fake).whole("A:TRACKS/y").unwrap().is_none(), "an answer with nothing in it");
    }

    #[test]
    fn a_song_by_its_id_is_the_speakers_own_answer_for_that_id_and_nothing_made_from_the_id() {
        let fake = Fake::start();
        fake.set("meta:S://nas/m/7.mp3", &song(7));
        let t = lib(&fake).song("S://nas/m/7.mp3").unwrap().unwrap();
        assert_eq!((t.id.as_str(), t.title.as_str(), t.uri.as_str()), ("S://nas/m/7.mp3", "Song 7", "x-file-cifs://nas/m/7.mp3"));
        assert!(t.meta.starts_with("<DIDL-Lite ") && t.meta.contains("<dc:title>Song 7</dc:title>") && t.meta.ends_with("</item></DIDL-Lite>"), "{}", t.meta);
        let body = fake.get("body:Browse");
        for want in ["<ObjectID>S://nas/m/7.mp3</ObjectID>", "<BrowseFlag>BrowseMetadata</BrowseFlag>", "<RequestedCount>1</RequestedCount>"] {
            assert!(body.contains(want), "{want} missing in {body}");
        }
        // the same song as a listing of the group hands out: what a path would play is what the id plays
        fake.set("lib:A:TRACKS", &song(7));
        let listed = music::children(&lib(&fake), "A:TRACKS").unwrap();
        assert_eq!(listed.nodes[0], sonostune::domain::musicserver::Node::Track(t));
    }

    #[test]
    fn an_id_the_speaker_answers_with_something_else_is_no_song() {
        let fake = Fake::start();
        // another song than the one asked for
        fake.set("meta:S://nas/m/1.mp3", &song(2));
        // a folder
        fake.set("meta:S://nas/m/2.mp3", &album("S://nas/m/2.mp3", "Not a song", None));
        // a song with no address
        fake.set("meta:S://nas/m/3.mp3", "<item id=\"S://nas/m/3.mp3\"><dc:title>None</dc:title><upnp:class>object.item.audioItem.musicTrack</upnp:class></item>");
        // video
        fake.set("meta:S://nas/m/4.mp3", "<item id=\"S://nas/m/4.mp3\"><res protocolInfo=\"x-file-cifs:*:video/mp4:*\">x-file-cifs://nas/m/4.mp4</res><dc:title>Film</dc:title><upnp:class>object.item.videoItem</upnp:class></item>");
        // nothing at all
        fake.set("meta:S://nas/m/5.mp3", "");
        for id in ["S://nas/m/1.mp3", "S://nas/m/2.mp3", "S://nas/m/3.mp3", "S://nas/m/4.mp3", "S://nas/m/5.mp3", "S://nas/m/6.mp3"] {
            let e = lib(&fake).song(id).unwrap_err();
            assert!(e.downcast_ref::<SaidNo>().is_some() && !e.to_string().contains(id), "{id}: {e}");
        }
    }

    #[test]
    fn something_that_is_not_a_song_id_is_refused_before_the_speaker_is_asked() {
        let fake = Fake::start();
        for id in ["R:0/0/1", "Q:0", "S:", "S:/a", "A:ALBUM/x", "0", "S://nas/a\u{7}b"] {
            assert!(lib(&fake).song(id).unwrap_err().downcast_ref::<SaidNo>().is_some(), "{id:?}");
        }
        assert_eq!(fake.get("bodies:Browse"), "", "the speaker was not asked");
    }

    #[test]
    fn an_object_the_speaker_does_not_have_is_a_no_the_person_can_read() {
        let fake = Fake::start();
        let e = lib(&fake).whole("A:ALBUM/Nope").unwrap_err();
        assert!(e.downcast_ref::<SaidNo>().is_some(), "{e}");
        assert!(e.to_string().contains("Sonos library on"), "{e}");
    }

    #[test]
    fn a_big_group_is_read_page_by_page_over_soap_and_a_page_the_speaker_cuts_short_is_followed() {
        let fake = Fake::start();
        let items: Vec<String> = (0..230).map(|n| album(&format!("A:ALBUM/Album%20{n}"), &format!("Album {n}"), None)).collect();
        fake.set("lib:A:ALBUM", &items.join("\n"));
        fake.set("pagemax", "40");
        let l = lib(&fake);
        let c = music::children(&l, "A:ALBUM").unwrap();
        assert_eq!((c.nodes.len(), c.total, c.truncated), (230, 230, false));
        assert_eq!(c.nodes[229].title(), "Album 229");
        let starts: Vec<String> = fake.get("bodies:Browse").lines().map(|l| inner(l, "StartingIndex").unwrap()).collect();
        assert_eq!(starts, ["0", "40", "80", "120", "160", "200"]);
        assert!(fake.get("bodies:Browse").lines().all(|l| l.contains("<BrowseFlag>BrowseDirectChildren</BrowseFlag>") && l.contains("<ObjectID>A:ALBUM</ObjectID>")));
    }

    #[test]
    fn a_search_is_asked_for_as_the_id_with_the_words_escaped() {
        let fake = Fake::start();
        fake.set("lib:A:ALBUM:abbey%20road", &album("A:ALBUM/Abbey%20Road", "Abbey Road", None));
        let l = lib(&fake);
        let found = music::look_for(&l, None, Some("A:ALBUM"), "abbey  road").unwrap();
        let music::View::Folder { children, .. } = found else { panic!() };
        assert_eq!(children.nodes.len(), 1);
        assert!(fake.get("bodies:Browse").contains("<ObjectID>A:ALBUM:abbey%20road</ObjectID>"));
    }
}

#[test]
fn the_network_numbers_are_read_from_the_pages_and_a_page_that_is_not_there_gives_nothing() {
    use sonostune::app::ports::Wire;
    use sonostune::adapters::upnp::UpnpWire;
    let f = Fake::start();
    let at = f.addr.to_string();
    // a speaker without the pages answers 200 with a short page: nothing is made up from it
    let look = UpnpWire.look(&at);
    assert!(look.counters.is_none() && look.radio.is_none(), "{look:?}");
    f.set("Ifconfig", "<ZPSupportInfo><Command>ath1  Link encap:Ethernet  HWaddr 00:00:5E:00:53:03\n          RX packets:5 errors:1 dropped:2 overruns:0 frame:0\n          TX packets:6 errors:0 dropped:0 overruns:0 carrier:0\n          RX bytes:500 (500.0 B)  TX bytes:600 (600.0 B)\n</Command></ZPSupportInfo>");
    f.set("Radio", "Mode: INFRA (station)\nIEEE channel: 36\nNoise Floor:  -98 dBm (chain 0 ctl)\nPHY errors since last reading/reset: 3\n");
    let look = UpnpWire.look(&at);
    let c = look.counters.expect("counters");
    assert_eq!((c.rx_bytes, c.tx_bytes, c.rx_packets, c.errors, c.dropped), (500, 600, 5, 1, 2));
    let r = look.radio.expect("radio");
    assert_eq!((r.channel, r.noise_dbm, r.phy_errors), (Some(36), Some(-98), Some(3)));
    // a page far too big is not read, and the speaker that sends it is not asked about its answer time more than once
    // (a page that would parse: the counters stand at the end, after the padding, so the page only fails when it is cut at the cap)
    // (the head is measured on a page of the same number of digits in its length)
    f.set("Ifconfig", &"y".repeat(200 * 1024));
    let head_len = {
        use std::io::{Read, Write};
        let mut s = std::net::TcpStream::connect(&at).unwrap();
        s.write_all(b"GET /status/ifconfig HTTP/1.1\r\nHOST: x\r\nConnection: close\r\n\r\n").unwrap();
        let mut got = Vec::new();
        s.read_to_end(&mut got).unwrap();
        got.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4
    };
    // the most of one page we read (`MOST` in `adapters/upnp/wire.rs`), the answer's head included
    const MOST: usize = 256 * 1024;
    let counters = "ath1  Link encap:Ethernet  HWaddr 00:00:5E:00:53:03\n          RX packets:5 errors:1 dropped:2 overruns:0 frame:0\n          TX packets:6 errors:0 dropped:0 overruns:0 carrier:0\n          RX bytes:500 (500.0 B)  TX bytes:600 (600.0 B)\n";
    let page_of = |answer_len: usize| {
        let (open, close) = ("<ZPSupportInfo><Command>", "</Command></ZPSupportInfo>");
        let pad = answer_len - head_len - open.len() - counters.len() - close.len() - 1;
        format!("{open}{}\n{counters}{close}", "x".repeat(pad))
    };
    f.set("Ifconfig", &page_of(MOST));
    assert_eq!(UpnpWire.look(&at).counters.expect("an answer of exactly the most we read is read").rx_bytes, 500);
    f.set("Ifconfig", &page_of(MOST + 1));
    assert!(UpnpWire.look(&at).counters.is_none(), "an answer one byte over the size limit gives nothing");
    f.set("Ifconfig", &page_of(400 * 1024));
    assert!(UpnpWire.look(&at).counters.is_none(), "a page far over the size limit gives nothing");
    assert!(UpnpWire.ask(&at).is_some());
    // nobody there: no answer, not an error that holds an address
    assert!(UpnpWire.ask("127.0.0.1:9").is_none());
}
