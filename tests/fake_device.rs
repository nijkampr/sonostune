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
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use sonostune::adapters::store::FileStore;
use sonostune::adapters::upnp::{UpnpNetwork, UpnpSpeaker};
use sonostune::app::control;
use sonostune::app::playback::{self, Action};
use sonostune::adapters::fileserver::LocalServer;
use sonostune::adapters::tags::FileTags;
use sonostune::app::ports::Tags;
use sonostune::app::queue::{self, Mode};
use sonostune::app::sleep;
use sonostune::domain::tracklist::TrackInfo;
use sonostune::app::ports::{Network, Speaker};
use sonostune::domain::{Controls, Family, Play, Player, Source, Speech, Trueplay};

type Store = Arc<Mutex<HashMap<String, String>>>;

struct Fake {
    addr: String,
    store: Store,
}

impl Fake {
    fn start() -> Fake {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let mut map = defaults();
        map.insert("Layout".into(), layout(&addr, true));
        let store: Store = Arc::new(Mutex::new(map));
        let s2 = store.clone();
        thread::spawn(move || {
            for (n, conn) in listener.incoming().flatten().enumerate() {
                let st = s2.clone();
                thread::spawn(move || serve(conn, &st, n % 2 == 1));
            }
        });
        Fake { addr, store }
    }
    fn player(&self) -> Player {
        UpnpNetwork.resolve(&self.addr).expect("find the fake")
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
    fn unset(&self, k: &str) {
        self.store.lock().unwrap().remove(k);
    }
}

/// The room layout the fake reports: itself as the main unit, with a sub and
/// two surrounds as hidden satellites (or none).
fn layout(addr: &str, satellites: bool) -> String {
    let map = if satellites { r#" HTSatChanMapSet="RINCON_FAKE01400:LF,RF;RINCON_SUB:SW;RINCON_L:LR;RINCON_R:RR""# } else { "" };
    let sats = if satellites {
        r#"<Satellite UUID="RINCON_SUB" Location="http://192.0.2.50:1400/xml/device_description.xml" ZoneName="Fake Room" Invisible="1"/>"#
    } else {
        ""
    };
    format!(
        r#"<ZoneGroupState><ZoneGroups><ZoneGroup Coordinator="RINCON_FAKE01400" ID="RINCON_FAKE01400:1"><ZoneGroupMember UUID="RINCON_FAKE01400" Location="http://{addr}/xml/device_description.xml" ZoneName="Fake Room"{map}>{sats}</ZoneGroupMember></ZoneGroup></ZoneGroups></ZoneGroupState>"#
    )
}

fn defaults() -> HashMap<String, String> {
    [
        ("Volume", "12"),
        ("Mute", "0"),
        ("Bass", "1"),
        ("Treble", "0"),
        ("Loudness", "1"),
        ("SubGain", "4"),
        ("SurroundLevel", "0"),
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

fn serve(conn: TcpStream, store: &Store, chunked: bool) {
    let mut r = BufReader::new(conn.try_clone().unwrap());
    let mut line = String::new();
    if r.read_line(&mut line).is_err() {
        return;
    }
    let (mut len, mut action) = (0usize, String::new());
    loop {
        let mut h = String::new();
        if r.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" {
            break;
        }
        let low = h.to_ascii_lowercase();
        if let Some(v) = low.strip_prefix("content-length:") {
            len = v.trim().parse().unwrap_or(0);
        }
        if low.starts_with("soapaction:") {
            action = h.rsplit('#').next().unwrap_or("").trim().trim_matches('"').to_string();
        }
    }
    let mut body = vec![0u8; len];
    let _ = r.read_exact(&mut body);
    let body = String::from_utf8_lossy(&body).to_string();

    let (code, xml) = if line.starts_with("GET /xml/device_description.xml") {
        (200, "<root><device><roomName>Fake Room</roomName><UDN>uuid:RINCON_FAKE01400</UDN></device></root>".to_string())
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
    if chunked {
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

/// The fake's brain: (action, request body) -> response inner XML, or a UPnP error code.
fn answer(action: &str, body: &str, s: &mut HashMap<String, String>) -> Result<String, u16> {
    let get = |s: &HashMap<String, String>, k: &str| s.get(k).cloned().ok_or(402u16);
    let arg = |k: &str| inner(body, k).ok_or(402u16);
    Ok(match action {
        "GetVolume" => format!("<CurrentVolume>{}</CurrentVolume>", get(s, "Volume")?),
        "GetMute" => format!("<CurrentMute>{}</CurrentMute>", get(s, "Mute")?),
        "GetBass" => format!("<CurrentBass>{}</CurrentBass>", get(s, "Bass")?),
        "GetTreble" => format!("<CurrentTreble>{}</CurrentTreble>", get(s, "Treble")?),
        "GetLoudness" => format!("<CurrentLoudness>{}</CurrentLoudness>", get(s, "Loudness")?),
        "GetEQ" => format!("<CurrentValue>{}</CurrentValue>", get(s, &arg("EQType")?)?),
        "GetRoomCalibrationStatus" => format!(
            "<RoomCalibrationEnabled>{}</RoomCalibrationEnabled><RoomCalibrationAvailable>{}</RoomCalibrationAvailable>",
            get(s, "RoomCalibrationEnabled")?,
            get(s, "RoomCalibrationAvailable")?
        ),
        "GetZoneInfo" => format!("<HTAudioIn>{}</HTAudioIn>", get(s, "HTAudioIn")?),
        "GetLEDState" => format!("<CurrentLEDState>{}</CurrentLEDState>", get(s, "LEDState")?),
        "GetButtonLockState" => format!("<CurrentButtonLockState>{}</CurrentButtonLockState>", get(s, "ButtonLockState")?),
        "GetTransportInfo" => format!("<CurrentTransportState>{}</CurrentTransportState>", get(s, "TransportState")?),
        // like the real speaker: the track's DIDL is escaped once inside the reply, and its own text is escaped again inside that
        "GetPositionInfo" => format!(
            "<Track>1</Track><TrackDuration>{}</TrackDuration><TrackMetaData>{}</TrackMetaData><TrackURI>{}</TrackURI><RelTime>{}</RelTime>",
            get(s, "TrackDuration")?,
            escape(&get(s, "TrackMeta")?),
            escape(&get(s, "TrackURI")?),
            get(s, "RelTime")?
        ),
        "GetZoneGroupState" => format!("<ZoneGroupState>{}</ZoneGroupState>", escape(&get(s, "Layout")?)),
        "GetMediaInfo" => format!("<CurrentURI>{}</CurrentURI><CurrentURIMetaData></CurrentURIMetaData>", escape(&get(s, "MediaURI")?)),
        // joining a group: the layout changes to whatever the test said it becomes
        "SetAVTransportURI" if arg("CurrentURI").is_ok_and(|u| u.starts_with("x-rincon:")) => {
            s.insert("body:SetAVTransportURI".into(), body.to_string());
            if let Some(after) = s.remove("after:join") {
                s.insert("Layout".into(), after);
            }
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
            let uri = unescape(&arg("CurrentURI")?);
            s.insert("TrackURI".into(), uri.clone());
            s.insert("TransportState".into(), "STOPPED".into());
            put(s, "MediaURI", uri)
        }
        "Play" if s.contains_key("refuse:Play") => return Err(701),
        "Play" => put(s, "TransportState", "PLAYING".into()),
        // the real speaker refuses these when the source has no such button (UPnP 701)
        "Pause" | "Next" | "Previous" | "Seek" if s.get("TrackURI").is_some_and(|u| u.starts_with("x-sonos-htastream:")) => return Err(701),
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
        "ConfigureSleepTimer" if s.contains_key("refuse:ConfigureSleepTimer") => return Err(701),
        "ConfigureSleepTimer" => {
            let wanted = arg("NewSleepTimerDuration")?;
            s.insert("SleepSent".into(), wanted.clone());
            put(s, "SleepTimer", wanted)
        }
        "GetRemainingSleepTimerDuration" => format!("<RemainingSleepTimerDuration>{}</RemainingSleepTimerDuration>", get(s, "SleepTimer")?),
        // the speaker's queue: sizes and calls are kept for the tests to read
        "Browse" => format!(
            "<Result></Result><NumberReturned>1</NumberReturned><TotalMatches>{}</TotalMatches><UpdateID>1</UpdateID>",
            s.get("QueueSize").cloned().unwrap_or_else(|| "0".into())
        ),
        "RemoveAllTracksFromQueue" => {
            log_queue(s, action, body, 0);
            put(s, "QueueSize", "0".into())
        }
        "AddURIToQueue" | "AddMultipleURIsToQueue" => {
            let n: usize = if action == "AddURIToQueue" { 1 } else { arg("NumberOfURIs")?.parse().map_err(|_| 402u16)? };
            log_queue(s, action, body, n);
            let size: usize = s.get("QueueSize").and_then(|v| v.parse().ok()).unwrap_or(0);
            put(s, "QueueSize", (size + n).to_string())
        }
        "Stop" => put(s, "TransportState", "STOPPED".into()),
        "SetVolume" => put(s, "Volume", arg("DesiredVolume")?),
        "SetBass" => put(s, "Bass", arg("DesiredBass")?),
        "SetTreble" => put(s, "Treble", arg("DesiredTreble")?),
        "SetLoudness" => put(s, "Loudness", arg("DesiredLoudness")?),
        "SetEQ" => {
            let t = arg("EQType")?;
            if !s.contains_key(&t) {
                return Err(402);
            }
            put(s, &t, arg("DesiredValue")?)
        }
        "SetRoomCalibrationStatus" => {
            if s.get("RoomCalibrationAvailable").map(String::as_str) != Some("1") {
                return Err(800);
            }
            put(s, "RoomCalibrationEnabled", arg("RoomCalibrationEnabled")?)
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

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&")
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
fn trueplay_reads_off_and_not_tuned() {
    let f = Fake::start();
    f.set("RoomCalibrationEnabled", "0");
    assert_eq!(f.speaker().read().unwrap().trueplay, Trueplay::Off);
    f.set("RoomCalibrationAvailable", "0");
    assert_eq!(f.speaker().read().unwrap().trueplay, Trueplay::NotTuned);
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
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap().to_string();
    drop(l);
    let t = std::time::Instant::now();
    assert!(UpnpNetwork.resolve(&addr).is_err());
    assert!(t.elapsed() < Duration::from_secs(5));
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
    control::change_text(&sp, &*st, "sub", "7", true).unwrap(); // can't read bass: keeps the old step
    f.unset("fail:GetBass");
    control::undo(&sp, &*st).unwrap();
    assert_eq!(f.get("SubGain"), "4");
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
    assert_eq!(e, sleep::REFUSED);
    assert!(sleep::set(&sp, Some(Duration::from_secs(60))).unwrap_err().downcast_ref::<sleep::SleepRefused>().is_some());
    assert_eq!(fake.get("SleepSent"), "00:10:00", "the refused call changed nothing");
    // an HTTP 500 with no UPnP code is a no as well
    fake.unset("refuse:ConfigureSleepTimer");
    fake.set("fail:ConfigureSleepTimer", "1");
    assert_eq!(sleep::set(&sp, None).unwrap_err().to_string(), sleep::REFUSED);
    fake.set("fail:GetRemainingSleepTimerDuration", "1");
    assert_eq!(sleep::remaining(&sp).unwrap_err().to_string(), sleep::CANT_SAY);
    assert_eq!(sleep::status(&sp).unwrap_err().to_string(), sleep::CANT_SAY);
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
        r#"</ZoneGroupMember><ZoneGroupMember UUID="RINCON_KITCHEN" Location="http://192.0.2.60:1400/xml/device_description.xml" ZoneName="Kitchen"/></ZoneGroup>"#,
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
fn a_layout_that_does_not_list_the_speaker_is_not_an_answer() {
    let f = Fake::start();
    let sp = f.speaker();
    f.set("Layout", "<ZoneGroupState><ZoneGroups></ZoneGroups></ZoneGroupState>");
    assert!(sp.grouped_with().is_err());
    f.set("Layout", &layout(&f.addr, true));
    f.set("fail:GetZoneGroupState", "1");
    assert!(sp.grouped_with().is_err());
}

/// Fake Room alone, and Kitchen leading a group with Den.
fn two_groups(addr: &str) -> String {
    layout(addr, true).replace(
        "</ZoneGroups>",
        r#"<ZoneGroup Coordinator="RINCON_KITCHEN" ID="RINCON_KITCHEN:1"><ZoneGroupMember UUID="RINCON_KITCHEN" Location="http://192.0.2.60:1400/xml/device_description.xml" ZoneName="Kitchen"/><ZoneGroupMember UUID="RINCON_DEN" Location="http://192.0.2.61:1400/xml/device_description.xml" ZoneName="Den"/></ZoneGroup></ZoneGroups>"#,
    )
}

/// Everyone in one group, led by Kitchen.
fn all_together(addr: &str) -> String {
    format!(
        r#"<ZoneGroupState><ZoneGroups><ZoneGroup Coordinator="RINCON_KITCHEN" ID="RINCON_KITCHEN:1"><ZoneGroupMember UUID="RINCON_KITCHEN" Location="http://192.0.2.60:1400/xml/device_description.xml" ZoneName="Kitchen"/><ZoneGroupMember UUID="RINCON_DEN" Location="http://192.0.2.61:1400/xml/device_description.xml" ZoneName="Den"/><ZoneGroupMember UUID="RINCON_FAKE01400" Location="http://{addr}/xml/device_description.xml" ZoneName="Fake Room"/></ZoneGroup></ZoneGroups></ZoneGroupState>"#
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
    use sonostune::app::ports::{CurveStore, MediaHost, Microphone, Served};
    use sonostune::domain::measurement::{Curve, Opts};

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
    impl CurveStore for Never {
        fn save_curve(&self, _: &Curve) -> sonostune::R<PathBuf> {
            panic!("nothing should be saved")
        }
        fn curves(&self, _: usize) -> Vec<Curve> {
            Vec::new()
        }
        fn load_curve(&self, _: &std::path::Path) -> sonostune::R<Curve> {
            panic!("nothing should be loaded")
        }
    }

    fn try_measure(sp: &UpnpSpeaker, force: bool) -> String {
        let mut no_mic = || -> sonostune::R<Box<dyn Microphone>> { panic!("the microphone should stay closed") };
        let o = Opts { secs: 3.0, pairs: 2, force, ..Opts::default() };
        measure(sp, &Never, &Never, &mut no_mic, &o, &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string()
    }

    #[test]
    fn a_grouped_room_is_refused_and_the_speaker_is_left_alone() {
        let f = Fake::start();
        f.set("Layout", &grouped_layout(&f.addr));
        let before = f.store.lock().unwrap().clone();
        for force in [false, true] {
            let e = try_measure(&f.speaker(), force);
            assert_eq!(e, "Fake Room is grouped with Kitchen. Run sonostune ungroup (or press leave group in the window) first, then try again.");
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
