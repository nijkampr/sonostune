//! "Check my system": ask what we can see of the speakers, read-only and quiet, and say it in a report that is safe to
//! paste into a question for help.
//!
//! The one thing that is not a plain read is the reach test: we ask the speaker to send us a notice (the same thing
//! the live view does), wait a moment for it to arrive, and let go of the subscription. Nothing plays and no
//! setting changes. We never read what the notice says.
//!
//! Playing a file from this computer needs the speaker to fetch it, and that makes a sound, so it is not tried here.
//! The report says so.

use std::sync::atomic::AtomicBool;
use std::time::Duration;

use super::ports::{EventService, Events, Mapped, Survey};
use super::upnp_off::is_off;
use super::ports::Store;
use crate::domain::backup::Backup;
use crate::domain::channels::{self, Channels, Compared, Layout, NotCompared, Unit, Why};
use crate::domain::check::{Control, Pairing, Reach, Report, SpeakerLine, Tried};
use crate::domain::dropoff::Link;
use crate::domain::setup::{self, Setup, SetupReport, SetupState};

/// How long to wait for the speaker's first notice.
pub const REACH_WAIT: Duration = Duration::from_secs(3);

/// Where the notices of the speaker at an address come from.
pub type EventsFor<'a> = &'a (dyn Fn(&str) -> Box<dyn Events> + Sync);

/// One speaker found, before the units that are not rooms are left out.
struct Seen {
    unit: String,
    satellite: bool,
    /// The unit id of the other half, for the main unit of a stereo pair.
    partner: Option<String>,
    /// Who does which job in the room, by unit id. Used to fill the line's layout and then dropped: a unit id is never kept.
    channels: Channels,
    /// The units the room's layout lists with an address: unit id and address.
    listed: Vec<(String, String)>,
    line: SpeakerLine,
}

/// The second half of a stereo pair that was found: its unit id and how it is connected. It is not listed as a room.
struct Half {
    unit: String,
    link: Link,
}

/// A backup to compare each room's layout with, and the offset of local time from UTC to say when it was made.
pub struct Against<'a> {
    pub backup: &'a Backup,
    /// The backup file's name, when it came from a file, so the report can say which one it used.
    pub file: Option<&'a str>,
    pub offset: i64,
}

/// Look at every speaker that answers a search, at the same time, and report.
pub fn check(survey: &dyn Survey, events: EventsFor, reach_wait: Duration) -> Report {
    check_against(survey, events, reach_wait, None)
}

/// The same check, and for each room that is in the backup, how its layout compares with the one in the backup. Reads only.
pub fn check_against(survey: &dyn Survey, events: EventsFor, reach_wait: Duration, against: Option<&Against>) -> Report {
    let searched = survey.search();
    let seen: Vec<Seen> = std::thread::scope(|scope| {
        let workers: Vec<_> = searched.addresses.iter().map(|address| scope.spawn(move || look(survey, events, address, reach_wait))).collect();
        workers.into_iter().zip(&searched.addresses).map(|(w, address)| w.join().unwrap_or_else(|_| silent(address))).collect()
    });
    let mut speakers: Vec<SpeakerLine> = Vec::new();
    let mut partners: Vec<Option<String>> = Vec::new();
    let mut units: Vec<String> = Vec::new();
    let mut halves: Vec<Half> = Vec::new();
    let mut maps: Vec<(Channels, Vec<(String, String)>)> = Vec::new();
    for s in seen {
        if s.line.pairing.pair_half {
            halves.push(Half { unit: s.unit.clone(), link: s.line.link });
        }
        // a sub or a surround is part of a room, not a room; the same unit found twice is listed once
        if s.satellite || (!s.unit.is_empty() && units.contains(&s.unit)) {
            continue;
        }
        units.push(s.unit);
        partners.push(s.partner);
        maps.push((s.channels, s.listed));
        speakers.push(s.line);
    }
    // every unit a map names is asked for its description at the address the room's layout gives it, all at the same time:
    // a sub or a rear does not come up in the search, so whether the search saw it does not matter
    let asked: Vec<Vec<(String, Unit)>> = std::thread::scope(|scope| {
        let workers: Vec<Vec<_>> = maps
            .iter()
            .zip(&units)
            .zip(&speakers)
            .map(|((map, main), s)| {
                let seats = if s.control == Control::Answers { map.0.seats() } else { &[] };
                seats.iter().filter(|seat| &seat.unit != main).map(|seat| {
                    let address = map.1.iter().find(|(u, _)| *u == seat.unit).map(|(_, a)| a.as_str());
                    (seat.unit.clone(), address.map(|a| scope.spawn(move || answers(survey, a))))
                }).collect()
            })
            .collect();
        workers.into_iter().map(|room| room.into_iter().map(|(unit, w)| (unit, match w { None => Unit::NotListed, Some(w) => w.join().unwrap_or(Unit::Silent) })).collect()).collect()
    });
    let (mut in_a_backup, mut has_layout) = (false, false);
    for (((s, (map, _)), main), asked) in speakers.iter_mut().zip(&maps).zip(&units).zip(&asked) {
        s.layout = Layout::of(map, &|unit| {
            if unit == main {
                return Unit::Answers { model: s.model.clone() };
            }
            match asked.iter().find(|(u, _)| u == unit) {
                Some((_, state)) => state.clone(),
                None => Unit::NotListed,
            }
        });
        let kept = against.filter(|_| s.control == Control::Answers && !s.unit_key.0.is_empty());
        let in_backup = kept.and_then(|a| a.backup.rooms.iter().find(|r| setup::unit_key(&r.id) == s.unit_key.0).map(|r| (a, &r.layout)));
        in_a_backup |= in_backup.is_some();
        let then = in_backup.filter(|(_, then)| !then.is_empty());
        has_layout |= then.is_some();
        // a layout that could not be read is not compared: it says so already. No map is the main unit alone, because it
        // is always in its own room.
        if let (Some((a, then)), Some(now)) = (then, map.seats_for(main)) {
            s.compared = Some(Compared::new(a.backup.created, a.offset, a.file, channels::compare_in_room(main, &now, then)));
        }
    }
    // a backup was given and nothing was compared with it: say why, in one line
    let not_compared = against.filter(|_| speakers.iter().all(|s| s.compared.is_none())).and_then(|a| {
        let why = if speakers.is_empty() { Why::NoAnswer } else if !speakers.iter().any(|s| s.control == Control::Answers) { Why::NoCommands } else if !in_a_backup { Why::NoRooms } else if !has_layout { Why::NoLayout } else { return None };
        Some(NotCompared::new(why, a.backup.created, a.offset, a.file))
    });
    // other rooms were compared: a speaker that takes no commands was left out, and its own lines say so
    if let (Some(a), None) = (against, &not_compared) {
        for s in speakers.iter_mut().filter(|s| s.control != Control::Answers) {
            let in_backup = s.unit_key.0.is_empty() || a.backup.rooms.iter().any(|r| setup::unit_key(&r.id) == s.unit_key.0);
            if in_backup {
                s.not_compared = Some(NotCompared::new(Why::NoCommands, a.backup.created, a.offset, a.file));
            }
        }
        // a speaker that answers, but was not compared: its room has no layout in the backup, or is not in the backup at all
        for s in speakers.iter_mut().filter(|s| s.control == Control::Answers && s.compared.is_none() && !s.unit_key.0.is_empty()) {
            match a.backup.rooms.iter().find(|r| setup::unit_key(&r.id) == s.unit_key.0) {
                Some(r) if r.layout.is_empty() => s.not_compared = Some(NotCompared::new(Why::NoLayout, a.backup.created, a.offset, a.file)),
                Some(_) => {}
                None => s.not_compared = Some(NotCompared::new(Why::NotInBackup, a.backup.created, a.offset, a.file)),
            }
        }
    }
    // a pair works best when both halves are connected the same way: say so when they are not
    for (s, partner) in speakers.iter_mut().zip(&partners).filter(|(s, _)| s.pairing.stereo_pair && s.link != Link::Unknown) {
        // the other half is the one the layout names, by its unit id: two rooms with one name are never mixed up
        s.pair_link = halves.iter().find(|h| Some(&h.unit) == partner.as_ref() && h.link != Link::Unknown && h.link != s.link).map(|h| h.link);
    }
    let tried = speakers.is_empty().then(|| Tried::new(&searched.sources, searched.sources_known, searched.vpn_may_be_on, searched.failed, searched.addresses.len()));
    Report { version: env!("CARGO_PKG_VERSION").to_string(), system: std::env::consts::OS.to_string(), device: crate::domain::check::Device::here(), speakers, tried, setup: None, not_compared }
}

/// The same check, and then a look at whether the setup is still what it was at the last check (#209). The setup is
/// the rooms, the stereo pairs, the surrounds and the subs: only their room names, masked addresses and a fingerprint of each unit id are kept (never the id), in `store`. Nothing is
/// compared (and nothing kept) when a speaker did not answer, because its part of the setup is not known.
/// `now` is seconds since 1970 and `offset` the offset of local time from UTC.
pub fn check_setup(survey: &dyn Survey, events: EventsFor, reach_wait: Duration, store: &dyn Store, now: u64, offset: i64) -> Report {
    check_setup_against(survey, events, reach_wait, store, now, offset, None)
}

/// The same, and also how each room's layout compares with a backup.
pub fn check_setup_against(survey: &dyn Survey, events: EventsFor, reach_wait: Duration, store: &dyn Store, now: u64, offset: i64, against: Option<&Against>) -> Report {
    let mut report = check_against(survey, events, reach_wait, against);
    report.setup = track_setup(&report.speakers, store, now, offset);
    report
}

fn track_setup(speakers: &[SpeakerLine], store: &dyn Store, now: u64, offset: i64) -> Option<SetupReport> {
    if speakers.is_empty() {
        return None;
    }
    if speakers.iter().any(|s| s.control != Control::Answers) {
        let upnp_off: Vec<String> = speakers.iter().filter(|s| s.control == Control::UpnpOff && !s.room.is_empty()).map(|s| s.room.clone()).collect();
        let silent = speakers.iter().any(|s| s.control == Control::NoAnswer);
        return Some(SetupReport { state: SetupState::NotCompared { upnp_off, silent }, not_kept: None });
    }
    let (state, keep) = setup::track(store.load_setup().as_ref(), &Setup::of(speakers), now, offset);
    let not_kept = store.save_setup(&keep).err().map(|e| e.to_string());
    Some(SetupReport { state, not_kept })
}

fn silent(address: &str) -> Seen {
    Seen { unit: String::new(), satellite: false, partner: None, channels: Channels::None, listed: Vec::new(), line: SpeakerLine::new("", "", "", address, Control::NoAnswer, Reach::NotChecked, &Pairing::default()) }
}

fn look(survey: &dyn Survey, events: EventsFor, address: &str, reach_wait: Duration) -> Seen {
    let Ok(about) = survey.describe(address) else { return silent(address) };
    let (control, pairing) = match survey.pairing(address, &about.unit) {
        Ok(p) => (Control::Answers, p),
        // decided by the kind of error, never by what it says
        Err(e) if is_off(&*e) => (Control::UpnpOff, Pairing::default()),
        Err(_) => (Control::NoAnswer, Pairing::default()),
    };
    let reach = if control == Control::Answers { reach_us(&*events(address), reach_wait) } else { Reach::NotChecked };
    let mut line = SpeakerLine::new(&about.room, &about.model, &about.software, address, control, reach, &pairing);
    line.unit_key = setup::UnitKey(setup::unit_key(&about.unit));
    // how it is connected comes from the room layout, so it is only asked of a speaker that takes commands
    if control == Control::Answers {
        line.link = survey.link(address);
        line.signal = if line.link == Link::Wifi { survey.signal(address) } else { None };
        line.battery = survey.battery(address, &about.model);
    }
    let mapped = if control == Control::Answers { survey.mapped(address, &about.unit) } else { Mapped::default() };
    Seen { unit: about.unit, satellite: pairing.satellite, partner: pairing.pair_partner, channels: mapped.channels, listed: mapped.listed, line }
}

/// Does the unit at `address`, which the room's layout lists, answer? It is asked once more before it is said to be silent: one
/// slow answer is not a speaker that is gone.
fn answers(survey: &dyn Survey, address: &str) -> Unit {
    match survey.describe(address).or_else(|_| survey.describe(address)) {
        Ok(about) => Unit::Answers { model: about.model },
        Err(_) => Unit::Silent,
    }
}

/// Ask for a notice and see whether one comes. The subscription is let go of on every way out.
fn reach_us(events: &dyn Events, wait: Duration) -> Reach {
    let cancel = AtomicBool::new(false);
    match events.subscribe(&[EventService::Transport], &cancel) {
        Ok(mut sub) => {
            let came = sub.changes().recv_timeout(wait).is_ok();
            sub.shutdown();
            if came { Reach::Yes } else { Reach::No }
        }
        Err(_) => Reach::Failed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeEvents, FakePairing, FakeSurvey, FakeUnit, MemStore};
    use crate::domain::check::Signal;
    use crate::app::ports::{Described, Searched};

    const TOKEN: &str = "SECRET-TOKEN-0123456789";
    const UNIT: &str = "RINCON_5CAAFD1A2B3C01400";

    fn unit(address: &str, room: &str, model: &str, pairing: FakePairing) -> FakeUnit {
        let described = Described { unit: format!("{UNIT}-{room}"), room: room.into(), model: model.into(), software: "98.1-83231 (16.2)".into() };
        FakeUnit { address: address.into(), described: Some(described), pairing }
    }

    fn answers() -> FakePairing {
        FakePairing::Answers(Pairing::default())
    }

    /// Notices that carry what must never be kept: an account token, a unit id with a hardware address, a serial number
    /// and a full address.
    fn leaky_events() -> FakeEvents {
        let ev = FakeEvents::new(Duration::from_secs(60));
        ev.first_notice(&format!(
            "<e:propertyset><e:property><AccountToken>{TOKEN}</AccountToken><Unit>{UNIT}</Unit><SerialNumber>48-A6-B8-12-34-56:5</SerialNumber><Url>http://192.168.1.49:1400/x</Url></e:property></e:propertyset>"
        ));
        ev
    }

    fn run(survey: &FakeSurvey, ev: &FakeEvents, wait: Duration) -> Report {
        let ev = ev.clone();
        check(survey, &move |_| Box::new(ev.clone()), wait)
    }

    #[test]
    fn the_report_names_what_we_see_and_leaves_out_every_secret() {
        let pair = Pairing { stereo_pair: false, sub: true, surrounds: true, group: vec!["Kitchen".into(), "Den".into()], ..Pairing::default() };
        let survey = FakeSurvey::with(vec![
            unit("192.168.1.49:1400", "Living Room", "Sonos Arc Ultra", FakePairing::Answers(pair)),
            unit("192.168.1.60", "Kitchen", "Sonos Era 100", answers()),
        ]);
        let ev = leaky_events();
        let r = run(&survey, &ev, Duration::from_secs(5));
        let text = r.text();
        let json = crate::ui::json::check(&r);
        for secret in [TOKEN, UNIT, "5CAAFD", "48-A6-B8", "192.168.1.49", "192.168.1.60", "AccountToken", "propertyset", "Url", "1400"] {
            assert!(!text.contains(secret), "{secret} in the text:\n{text}");
            assert!(!json.contains(secret), "{secret} in the JSON: {json}");
            assert!(!format!("{r:?}").contains(secret), "{secret} in the debug print");
        }
        let want = format!(
            "This report was made by sonostune {} on {}. It leaves out account details, serial numbers, hardware ids and the last part of every network address.

We see 2 rooms.

  Room 1: Living Room
    Model: Sonos Arc Ultra
    Software version: 98.1-83231 (16.2)
    Address: 192.168.1.x
    Takes commands: yes.
    Can send to this computer: yes. Live updates and notices can get through.
    Has a sub.
    Has surround speakers.
    Plays together with Kitchen and Den.

  Room 2: Kitchen
    Model: Sonos Era 100
    Software version: 98.1-83231 (16.2)
    Address: 192.168.1.x
    Takes commands: yes.
    Can send to this computer: yes. Live updates and notices can get through.

Playing a file from this computer was not tried, because that makes a sound on the speaker. To try it on the command line, run sonostune play song.mp3 when you are ready for the noise.",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS
        );
        assert_eq!(text, want);
        assert_eq!(ev.subscribes().len(), 2, "one reach test per speaker");
    }

    #[test]
    fn what_the_speaker_says_never_gets_in_as_text() {
        // names that carry an address or a hardware id are cleaned where a value is made
        let survey = FakeSurvey::with(vec![unit("192.168.1.49", "Den 192.168.1.77 RINCON_ABCDEF01400 5C:AA:FD:1A:2B:3C", "Sonos Beam", answers())]);
        let r = run(&survey, &leaky_events(), Duration::from_secs(5));
        let text = r.text();
        assert!(text.contains("Den 192.168.1.x (hidden) (hidden)"), "{text}");
        assert!(!text.contains("192.168.1.77") && !text.contains("RINCON") && !text.contains("5C:AA"), "{text}");
    }

    /// Everything a speaker can fill in, with a secret in each, stuck to other text the way real names are.
    #[test]
    fn a_secret_in_any_field_a_speaker_fills_never_gets_out() {
        let secrets = ["192.168.1.77", "192.168.1.78", "192.168.1.79", "192.168.1.5", "192.168.1.6", "RINCON_ABC", "5C:AA:FD:1A:2B:3C", "fe80::1", TOKEN, "10.9.8.7"];
        let group = vec!["Loft-192.168.1.5,192.168.1.6".to_string(), "Attic x_RINCON_ABC01400".to_string()];
        let mut full = unit("192.168.1.49", "Den-192.168.1.77", "Sonos ip=192.168.1.78", FakePairing::Answers(Pairing { group, ..Pairing::default() }));
        full.described.as_mut().unwrap().software = "98.1 mac=5C:AA:FD:1A:2B:3C ipv6=fe80::1".into();
        // the two that fail say something with secrets in it, as a raw error from a speaker could
        let described_fails = FakeUnit { address: "192.168.1.70:1400".into(), described: None, pairing: FakePairing::Silent };
        let layout_fails = unit("192.168.1.71", "Attic", "Sonos One", FakePairing::Silent);
        let mut survey = FakeSurvey::with(vec![full, described_fails, layout_fails]);
        survey.error_text = format!("HTTP 500 from http://10.9.8.7:1400/x?token={TOKEN} unit RINCON_ABC01400");
        let r = run(&survey, &leaky_events(), Duration::from_secs(5));
        let (text, json, debug) = (r.text(), crate::ui::json::check(&r), format!("{r:?}"));
        for secret in secrets.iter().copied().chain([UNIT, "AccountToken", "HTTP 500", "192.168.1.49", "192.168.1.70", "192.168.1.71"]) {
            for (what, shown) in [("text", &text), ("JSON", &json), ("debug print", &debug)] {
                assert!(!shown.contains(secret), "{secret} in the {what}:\n{shown}");
            }
        }
        assert!(text.contains("Room 1: Den-192.168.1.x") && text.contains("Speaker 2, which we could not read") && text.contains("Room 3: Attic"), "{text}");
        assert!(text.contains("Plays together with Loft-192.168.1.x,192.168.1.x and Attic x_(hidden)"), "{text}");
    }

    #[test]
    fn two_rooms_with_one_name_and_speakers_we_could_not_read_are_told_apart_by_number() {
        let silent = |a: &str| FakeUnit { address: a.into(), described: None, pairing: FakePairing::Silent };
        let mut twin = unit("192.168.1.61", "Kitchen", "Sonos One", answers());
        twin.described.as_mut().unwrap().unit = "OTHER".into();
        let survey = FakeSurvey::with(vec![unit("192.168.1.60", "Kitchen", "Sonos One", answers()), twin, silent("192.168.1.70"), silent("192.168.1.71")]);
        let text = run(&survey, &leaky_events(), Duration::from_secs(5)).text();
        for want in ["We see 2 rooms.", "We could not read 2 speakers.", "Room 1: Kitchen", "Room 2: Kitchen", "Speaker 3, which we could not read", "Speaker 4, which we could not read"] {
            assert!(text.contains(want), "{want}:\n{text}");
        }
    }

    #[test]
    fn a_sub_and_the_second_half_of_a_pair_are_not_rooms_and_a_unit_is_listed_once() {
        let sat = Pairing { satellite: true, ..Pairing::default() };
        let mut twin = unit("192.168.1.62", "Kitchen", "Sonos Era 100", answers());
        twin.described.as_mut().unwrap().unit = format!("{UNIT}-Kitchen");
        let survey = FakeSurvey::with(vec![
            unit("192.168.1.60", "Kitchen", "Sonos Era 100", answers()),
            unit("192.168.1.61", "Kitchen", "Sonos Sub", FakePairing::Answers(sat)),
            twin,
        ]);
        let r = run(&survey, &leaky_events(), Duration::from_secs(5));
        assert_eq!(r.speakers.len(), 1);
        assert_eq!(r.speakers[0].model, "Sonos Era 100");
        assert!(r.tried.is_none());
    }

    #[test]
    fn a_speaker_with_upnp_off_is_found_and_says_so_and_is_not_asked_to_reach_us() {
        let survey = FakeSurvey::with(vec![unit("192.168.1.49", "Den", "Sonos Beam", FakePairing::UpnpOff)]);
        let ev = leaky_events();
        let r = run(&survey, &ev, Duration::from_secs(5));
        assert_eq!((r.speakers[0].control, r.speakers[0].reach), (Control::UpnpOff, Reach::NotChecked));
        assert!(ev.subscribes().is_empty(), "a 403 would read as a firewall problem");
        let text = r.text();
        assert!(text.contains("Takes commands: no. Its UPnP setting is off") && text.contains("not checked, because it does not take commands"), "{text}");
        assert!(r.tried.is_none(), "found, so nothing to say about what we tried");
    }

    #[test]
    fn a_speaker_that_does_not_answer_is_listed_and_says_what_to_do() {
        let silent = FakeUnit { address: "192.168.1.70".into(), described: None, pairing: FakePairing::Silent };
        let quiet = unit("192.168.1.71", "Attic", "Sonos One", FakePairing::Silent);
        let survey = FakeSurvey::with(vec![silent, quiet]);
        let r = run(&survey, &leaky_events(), Duration::from_secs(5));
        assert_eq!(r.speakers.len(), 2);
        assert!(r.speakers.iter().all(|s| s.control == Control::NoAnswer && s.reach == Reach::NotChecked));
        let text = r.text();
        assert!(text.contains("Takes commands: no. It did not answer.") && text.contains("then run the check again"), "{text}");
        assert!(!text.contains("no answer from"), "the fake's raw error stays out: {text}");
    }

    #[test]
    fn the_reach_test_lets_go_of_its_subscription_on_every_way_out() {
        let survey = FakeSurvey::with(vec![unit("192.168.1.49", "Den", "Sonos Beam", answers())]);
        // a notice comes
        let ev = leaky_events();
        assert_eq!(run(&survey, &ev, Duration::from_secs(5)).speakers[0].reach, Reach::Yes);
        assert_eq!((ev.subscribes().len(), ev.shutdowns()), (1, 1));
        // nothing comes: a firewall, most likely
        let ev = FakeEvents::new(Duration::from_secs(60));
        assert_eq!(run(&survey, &ev, Duration::from_millis(50)).speakers[0].reach, Reach::No);
        assert_eq!((ev.subscribes().len(), ev.shutdowns()), (1, 1));
        // the request itself was turned away
        let ev = FakeEvents::new(Duration::from_secs(60));
        ev.refuse_subscribes(1);
        let r = run(&survey, &ev, Duration::from_millis(50));
        assert_eq!(r.speakers[0].reach, Reach::Failed);
        assert!(r.text().contains("we could not check"));
        // the request is turned away with a 403: nothing was taken, so there is nothing to let go of
        let ev = FakeEvents::new(Duration::from_secs(60));
        ev.upnp_off();
        assert_eq!(run(&survey, &ev, Duration::from_millis(50)).speakers[0].reach, Reach::Failed);
        assert_eq!(ev.shutdowns(), 0);
    }

    #[test]
    fn a_speaker_that_hangs_up_after_taking_the_subscription_still_gets_the_goodbye() {
        let survey = FakeSurvey::with(vec![unit("192.168.1.49", "Den", "Sonos Beam", answers())]);
        let ev = FakeEvents::new(Duration::from_secs(60));
        let report = std::thread::scope(|s| {
            s.spawn(|| {
                while ev.subscribes().is_empty() {
                    std::thread::sleep(Duration::from_millis(5));
                }
                ev.hang_up();
            });
            run(&survey, &ev, Duration::from_secs(30))
        });
        assert_eq!(report.speakers[0].reach, Reach::No, "no notice will ever come");
        assert_eq!((ev.subscribes().len(), ev.shutdowns()), (1, 1), "and the subscription is let go of");
    }

    fn pair_unit(address: &str, room: &str, uuid: &str, pairing: Pairing) -> FakeUnit {
        let mut u = unit(address, room, "Sonos Era 100", FakePairing::Answers(pairing));
        u.described.as_mut().unwrap().unit = uuid.into();
        u
    }

    fn with_links(mut survey: FakeSurvey, links: &[(&str, Link)]) -> FakeSurvey {
        survey.links = links.iter().map(|(a, l)| (a.to_string(), *l)).collect();
        survey
    }

    #[test]
    fn a_low_battery_that_is_not_charging_is_said_and_nothing_else_about_batteries() {
        use crate::domain::battery::{Battery, Power, Reading};
        let on = |percent, power| Reading::Level(Battery { percent, power });
        let mut survey = FakeSurvey::with(vec![
            unit("192.168.1.60", "Patio", "Sonos Move", answers()),
            unit("192.168.1.61", "Porch", "Sonos Roam", answers()),
            unit("192.168.1.62", "Shed", "Sonos Move 2", answers()),
            unit("192.168.1.63", "Den", "Sonos Beam", answers()),
            unit("192.168.1.64", "Loft", "Sonos Roam 2", answers()),
            unit("192.168.1.65", "Deck", "Sonos Move", answers()),
        ]);
        survey.batteries.insert("192.168.1.60".into(), on(12, Power::OnBattery));
        survey.batteries.insert("192.168.1.61".into(), on(12, Power::Charging));
        survey.batteries.insert("192.168.1.62".into(), on(80, Power::OnBattery));
        survey.batteries.insert("192.168.1.64".into(), Reading::Unreadable);
        survey.batteries.insert("192.168.1.65".into(), on(3, Power::Unknown));
        let r = run(&survey, &leaky_events(), Duration::from_secs(5));
        let text = r.text();
        assert_eq!(text.matches("Battery:").count(), 1, "only the Move at 12 percent that is not charging:\n{text}");
        assert!(text.contains("Battery: 12 percent and not charging. Charge it soon."), "{text}");
        let v: serde_json::Value = serde_json::from_str(&crate::ui::json::check(&r)).unwrap();
        let s = &v["speakers"];
        assert_eq!(s[0]["battery_low_percent"], 12);
        for i in 1..6 {
            assert!(s[i].get("battery_low_percent").is_none(), "speaker {i} has no low battery");
        }
    }

    #[test]
    fn a_speaker_that_takes_no_commands_is_not_asked_for_its_battery() {
        use crate::domain::battery::{Battery, Power, Reading};
        let mut survey = FakeSurvey::with(vec![unit("192.168.1.60", "Patio", "Sonos Move", FakePairing::UpnpOff)]);
        survey.batteries.insert("192.168.1.60".into(), Reading::Level(Battery { percent: 4, power: Power::OnBattery }));
        let text = run(&survey, &leaky_events(), Duration::from_secs(5)).text();
        assert!(!text.contains("Battery:"), "{text}");
    }

    #[test]
    fn each_speaker_says_wifi_or_cable_and_a_speaker_that_does_not_say_shows_nothing() {
        let survey = with_links(
            FakeSurvey::with(vec![unit("192.168.1.60", "Kitchen", "Sonos One", answers()), unit("192.168.1.61", "Den", "Sonos Beam", answers()), unit("192.168.1.62", "Attic", "Sonos Five", answers())]),
            &[("192.168.1.60", Link::Wifi), ("192.168.1.61", Link::Cable)],
        );
        let mut survey = survey;
        survey.signals.insert("192.168.1.60".into(), Signal::Weak);
        // a cable has no signal, even when the speaker reports one
        survey.signals.insert("192.168.1.61".into(), Signal::Good);
        let r = run(&survey, &leaky_events(), Duration::from_secs(5));
        let text = r.text();
        assert!(text.contains("Connection: Wi-Fi. The signal is weak."), "{text}");
        assert!(text.contains("Connection: network cable.") && !text.contains("signal is good"), "{text}");
        assert_eq!(text.matches("Connection:").count(), 2, "the speaker that does not say shows no line:\n{text}");
        let json = crate::ui::json::check(&r);
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        let s = &v["speakers"];
        assert_eq!((s[0]["connection"].as_str(), s[0]["signal"].as_str()), (Some("wifi"), Some("weak")));
        assert_eq!((s[1]["connection"].as_str(), s[1]["signal"].as_str()), (Some("cable"), None));
        assert!(s[2]["connection"].is_null() && s[2]["signal"].is_null() && s[2]["pair_other_connection"].is_null());
    }

    #[test]
    fn a_speaker_that_does_not_take_commands_is_not_asked_how_it_is_connected() {
        let survey = with_links(FakeSurvey::with(vec![unit("192.168.1.60", "Kitchen", "Sonos One", FakePairing::UpnpOff)]), &[("192.168.1.60", Link::Wifi)]);
        let r = run(&survey, &leaky_events(), Duration::from_secs(5));
        assert_eq!(r.speakers[0].link, Link::Unknown);
        assert!(!r.text().contains("Connection:"));
    }

    #[test]
    fn the_halves_of_a_pair_on_different_connections_get_a_line_of_their_own() {
        let left = Pairing { stereo_pair: true, pair_partner: Some("R".into()), ..Pairing::default() };
        let right = Pairing { satellite: true, pair_half: true, ..Pairing::default() };
        let make = |l: Link, r: Link| {
            with_links(
                FakeSurvey::with(vec![pair_unit("192.168.1.60", "Kitchen", "L", left.clone()), pair_unit("192.168.1.61", "Kitchen", "R", right.clone()), unit("192.168.1.62", "Den", "Sonos One", answers())]),
                &[("192.168.1.60", l), ("192.168.1.61", r), ("192.168.1.62", Link::Cable)],
            )
        };
        let r = run(&make(Link::Cable, Link::Wifi), &leaky_events(), Duration::from_secs(5));
        assert_eq!(r.speakers.len(), 2, "the second half is not a room");
        let text = r.text();
        assert!(text.contains("The other speaker of this pair is on Wi-Fi and this one is on a network cable."), "{text}");
        assert_eq!(r.speakers[0].pair_link, Some(Link::Wifi));
        let v: serde_json::Value = serde_json::from_str(&crate::ui::json::check(&r)).unwrap();
        assert_eq!(v["speakers"][0]["pair_other_connection"], "wifi");
        assert!(v["speakers"][1]["pair_other_connection"].is_null());
        // the other way round
        let text = run(&make(Link::Wifi, Link::Cable), &leaky_events(), Duration::from_secs(5)).text();
        assert!(text.contains("The other speaker of this pair is on a network cable and this one is on Wi-Fi."), "{text}");
        // the same kind on both, or a half that does not say: no line
        for (l, rt) in [(Link::Wifi, Link::Wifi), (Link::Cable, Link::Cable), (Link::Wifi, Link::Unknown), (Link::Unknown, Link::Cable)] {
            let r = run(&make(l, rt), &leaky_events(), Duration::from_secs(5));
            assert_eq!(r.speakers[0].pair_link, None, "{l:?} {rt:?}");
            assert!(!r.text().contains("The other speaker of this pair"));
        }
        // a sub on another connection is not the other half of a pair, also when it is in the same room
        let sub = Pairing { satellite: true, ..Pairing::default() };
        let survey = with_links(FakeSurvey::with(vec![pair_unit("192.168.1.60", "Kitchen", "L", left.clone()), pair_unit("192.168.1.61", "Kitchen", "S", sub.clone()), pair_unit("192.168.1.62", "Kitchen", "R", right.clone())]), &[("192.168.1.60", Link::Cable), ("192.168.1.61", Link::Wifi), ("192.168.1.62", Link::Cable)]);
        assert_eq!(run(&survey, &leaky_events(), Duration::from_secs(5)).speakers[0].pair_link, None, "the sub is on Wi-Fi, the half is on the same cable");
        // two pairs with one room name: each is matched to its own half, by unit id
        let other = Pairing { stereo_pair: true, pair_partner: Some("R2".into()), ..Pairing::default() };
        let survey = with_links(
            FakeSurvey::with(vec![pair_unit("192.168.1.60", "Kitchen", "L", left), pair_unit("192.168.1.61", "Kitchen", "R", right.clone()), pair_unit("192.168.1.70", "Kitchen", "L2", other), pair_unit("192.168.1.71", "Kitchen", "R2", right)]),
            &[("192.168.1.60", Link::Cable), ("192.168.1.61", Link::Cable), ("192.168.1.70", Link::Cable), ("192.168.1.71", Link::Wifi)],
        );
        let r = run(&survey, &leaky_events(), Duration::from_secs(5));
        assert_eq!((r.speakers[0].pair_link, r.speakers[1].pair_link), (None, Some(Link::Wifi)));
        // and the partner's unit id is never kept in the report
        assert!(r.speakers.iter().all(|s| s.pairing.pair_partner.is_none()) && !format!("{r:?}").contains("R2"));
    }

    fn two_rooms(kitchen: Pairing, with_sub: bool) -> FakeSurvey {
        let den = Pairing { sub: with_sub, ..Pairing::default() };
        FakeSurvey::with(vec![unit("192.168.1.60", "Kitchen", "Sonos One", FakePairing::Answers(kitchen)), unit("192.168.1.61", "Den", "Sonos Beam", FakePairing::Answers(den))])
    }

    fn setup_run(survey: &FakeSurvey, store: &MemStore, now: u64) -> Report {
        let ev = leaky_events();
        check_setup(survey, &move |_| Box::new(ev.clone()), Duration::from_secs(5), store, now, 0)
    }

    #[test]
    fn a_pair_that_comes_apart_between_two_checks_is_named_with_the_time_it_was_last_whole() {
        let store = MemStore::default();
        let pair = Pairing { stereo_pair: true, ..Pairing::default() };
        // the first check starts the note and says so
        let first = setup_run(&two_rooms(pair.clone(), true), &store, 86_400);
        assert!(matches!(first.setup, Some(SetupReport { state: SetupState::First, not_kept: None })));
        assert!(first.text().contains("We have kept a note of your rooms, pairs, subs and surround speakers."), "{}", first.text());
        // nothing changed: nothing said, and the time moves on
        let same = setup_run(&two_rooms(pair, true), &store, 2 * 86_400 + 3_600);
        assert_eq!(same.setup.as_ref().unwrap().state, SetupState::Same);
        assert!(!same.text().contains("setup") && !same.text().contains("changed"), "{}", same.text());
        // the pair comes apart and the sub is gone
        let r = setup_run(&two_rooms(Pairing::default(), false), &store, 3 * 86_400);
        let text = r.text();
        assert!(text.contains("Your setup has changed. It was last as before on 1970-01-03 01:00:00."), "{text}");
        assert!(text.contains("  * The stereo pair in Kitchen has come apart."), "{text}");
        assert!(text.contains("  * The sub of Den is gone."), "{text}");
        let v: serde_json::Value = serde_json::from_str(&crate::ui::json::check(&r)).unwrap();
        assert_eq!(v["setup"]["state"], "changed");
        assert_eq!(v["setup"]["last_whole"], "1970-01-03 01:00:00");
        assert_eq!(v["setup"]["changes"][0], serde_json::json!({"part": "pair", "room": "Kitchen", "change": "gone"}));
        assert_eq!(v["setup"]["changes"][1], serde_json::json!({"part": "sub", "room": "Den", "change": "gone"}));
        assert_eq!(v["setup"]["not_kept"], false);
        // said once: the next check sees the new setup as the one to keep
        assert_eq!(setup_run(&two_rooms(Pairing::default(), false), &store, 4 * 86_400).setup.unwrap().state, SetupState::Same);
        // and a sub that comes back is new
        let text = setup_run(&two_rooms(Pairing::default(), true), &store, 5 * 86_400).text();
        assert!(text.contains("Den has a sub now."), "{text}");
    }

    #[test]
    fn a_room_missed_by_one_search_is_no_change_and_a_room_missing_twice_in_a_row_is_said_once() {
        let store = MemStore::default();
        setup_run(&two_rooms(Pairing::default(), true), &store, 1_000);
        let only_kitchen = || FakeSurvey::with(vec![unit("192.168.1.60", "Kitchen", "Sonos One", answers())]);
        // one search misses Den (a lost answer, or it is switched off): nothing is said and the note keeps Den, with its sub
        let r = setup_run(&only_kitchen(), &store, 2_000);
        assert_eq!(r.setup.as_ref().unwrap().state, SetupState::Same);
        assert!(!r.text().contains("Den"), "{}", r.text());
        let kept = store.load_setup().unwrap();
        let den = setup::unit_key(&format!("{UNIT}-Den"));
        let den = den.as_str();
        assert!(kept.setup.rooms.contains_key(den) && kept.setup.subs.contains(den) && kept.seen == 1_000, "{kept:?}");
        // Den is back: nothing is said, the count starts over
        let r = setup_run(&two_rooms(Pairing::default(), true), &store, 3_000);
        assert_eq!(r.setup.as_ref().unwrap().state, SetupState::Same);
        assert!(store.load_setup().unwrap().missing.is_empty());
        // missing twice in a row: said once, with the last time it was whole
        setup_run(&only_kitchen(), &store, 4_000);
        let text = setup_run(&only_kitchen(), &store, 5_000).text();
        assert!(text.contains("Den is not there any more.") && !text.contains("sub") && text.contains("1970-01-01 00:50:00"), "{text}");
        assert!(!setup_run(&only_kitchen(), &store, 6_000).text().contains("Den"), "said once");
        // a room that is new is said at once
        assert!(setup_run(&two_rooms(Pairing::default(), true), &store, 7_000).text().contains("Den is new."));
    }

    #[test]
    fn a_speaker_with_upnp_off_is_named_and_told_to_switch_it_on_and_not_to_run_the_check_again() {
        let store = MemStore::default();
        let off = |a: &str, room: &str| unit(a, room, "Sonos Beam", FakePairing::UpnpOff);
        let survey = FakeSurvey::with(vec![unit("192.168.1.60", "Kitchen", "Sonos One", answers()), off("192.168.1.61", "Den"), off("192.168.1.62", "Attic")]);
        let r = setup_run(&survey, &store, 1_000);
        assert_eq!(r.setup.as_ref().unwrap().state, SetupState::NotCompared { upnp_off: vec!["Den".into(), "Attic".into()], silent: false });
        let text = r.text();
        assert!(text.contains("We did not compare your setup, because the UPnP setting of Den and Attic is off. Switch it on in the Sonos app and run the check again. The troubleshooting page says where: https://github.com/nijkampr/sonostune/blob/main/docs/troubleshooting.md#if-the-speaker-is-found-but-sonostune-says-upnp-is-off"), "{text}");
        assert!(!text.contains("did not answer"), "that advice is for a speaker that is off or out of reach:\n{text}");
        assert!(store.load_setup().is_none(), "nothing was kept");
        let v: serde_json::Value = serde_json::from_str(&crate::ui::json::check(&r)).unwrap();
        assert_eq!((v["setup"]["state"].as_str(), v["setup"]["upnp_off_rooms"].clone()), (Some("not_compared"), serde_json::json!(["Den", "Attic"])));
        // one that is off and one that did not answer: both are said
        let survey = FakeSurvey::with(vec![off("192.168.1.61", "Den"), FakeUnit { address: "192.168.1.70".into(), described: None, pairing: FakePairing::Silent }]);
        let text = setup_run(&survey, &store, 2_000).text();
        assert!(text.contains("UPnP setting of Den is off") && text.contains("because a speaker did not answer"), "{text}");
    }

    #[test]
    fn a_speaker_that_did_not_answer_is_not_a_change_and_no_speaker_keeps_the_note() {
        let store = MemStore::default();
        setup_run(&two_rooms(Pairing::default(), true), &store, 1_000);
        // one speaker did not answer: the note is neither compared nor changed
        let quiet = FakeSurvey::with(vec![unit("192.168.1.60", "Kitchen", "Sonos One", answers()), unit("192.168.1.61", "Den", "Sonos Beam", FakePairing::Silent)]);
        let r = setup_run(&quiet, &store, 2_000);
        assert_eq!(r.setup.as_ref().unwrap().state, SetupState::NotCompared { upnp_off: vec![], silent: true });
        assert!(r.text().contains("We did not compare your setup with the last check, because a speaker did not answer. Run the check again"), "{}", r.text());
        assert_eq!(store.load_setup().unwrap().seen, 1_000, "nothing was kept");
        // no speaker at all says nothing about the setup and keeps the note
        let r = setup_run(&FakeSurvey::with(vec![]), &store, 4_000);
        assert!(r.setup.is_none());
        assert_eq!(store.load_setup().unwrap().seen, 1_000);
    }

    #[test]
    fn a_note_that_cannot_be_kept_is_said_and_the_check_still_reports() {
        let store = MemStore::default();
        store.fail_setup_saves.store(true, std::sync::atomic::Ordering::SeqCst);
        let r = setup_run(&two_rooms(Pairing::default(), false), &store, 1_000);
        assert_eq!(r.speakers.len(), 2);
        assert!(r.text().contains("We could not keep a note of your setup for the next check."), "{}", r.text());
        let v: serde_json::Value = serde_json::from_str(&crate::ui::json::check(&r)).unwrap();
        assert_eq!(v["setup"]["not_kept"], true);
        // the plain check never touches the note
        assert!(check(&two_rooms(Pairing::default(), false), &|_| Box::new(FakeEvents::new(Duration::from_secs(1))), Duration::from_millis(20)).setup.is_none());
    }

    #[test]
    fn the_note_holds_room_names_only() {
        let store = MemStore::default();
        let mut survey = FakeSurvey::with(vec![unit("192.168.1.49", "Den 192.168.1.77", "Sonos Beam", answers())]);
        survey.links.insert("192.168.1.49".into(), Link::Wifi);
        setup_run(&survey, &store, 1_000);
        let kept = store.load_setup().unwrap().to_text();
        for secret in [UNIT, "5CAAFD", "5caafd", "192.168.1.49", "192.168.1.77", "wifi", "Wifi", "98.1", "Sonos Beam", "1400"] {
            assert!(!kept.contains(secret), "{secret} in the note:\n{kept}");
        }
        assert!(kept.contains("room\tDen 192.168.1.x"), "{kept}");
        assert!(kept.contains(&setup::unit_key(&format!("{UNIT}-Den 192.168.1.77"))), "the fingerprint of the unit id is how the room is told apart: {kept}");
    }

    #[test]
    fn two_rooms_with_one_name_are_told_apart_and_losing_one_is_said() {
        let store = MemStore::default();
        let second = || {
            let mut u = unit("192.168.1.61", "Kitchen", "Sonos One", answers());
            u.described.as_mut().unwrap().unit = "RINCON_OTHER01400".into();
            u
        };
        let both = || FakeSurvey::with(vec![unit("192.168.1.60", "Kitchen", "Sonos One", answers()), second()]);
        setup_run(&both(), &store, 1_000);
        assert_eq!(store.load_setup().unwrap().setup.rooms.len(), 2, "two rooms, not one");
        let one = || FakeSurvey::with(vec![unit("192.168.1.60", "Kitchen", "Sonos One", answers())]);
        assert_eq!(setup_run(&one(), &store, 2_000).setup.unwrap().state, SetupState::Same, "missed once");
        let text = setup_run(&one(), &store, 3_000).text();
        assert!(text.contains("Kitchen (last known address 192.168.1.61) is not there any more."), "both are on one network, so the address it had names the one that is gone: {text}");
    }

    #[test]
    fn nothing_found_says_what_we_tried() {
        let mut survey = FakeSurvey::with(vec![]);
        survey.searched.sources = vec!["192.168.1.20".into(), "10.8.0.2".into()];
        survey.searched.vpn_may_be_on = true;
        let r = run(&survey, &FakeEvents::new(Duration::from_secs(1)), Duration::from_millis(50));
        let text = r.text();
        assert!(text.contains("We see no speakers."), "{text}");
        for want in [
            "What we tried:",
            "listened for 3 seconds",
            "We asked from 2 network connections on this computer: 192.168.1.x, 10.8.0.x.",
            "No Sonos speaker answered.",
            "A VPN may be on.",
            "What to check:",
            "  * Is the speaker plugged in and on?",
            "Local Network",
            "Allow an app through firewall",
            "About My System",
        ] {
            assert!(text.contains(want), "{want}:\n{text}");
        }
        assert!(!text.contains("10.8.0.2") && !text.contains("20, 10."), "{text}");
        // other ways it can look
        survey.searched = Searched { failed: true, ..Searched::default() };
        let text = run(&survey, &FakeEvents::new(Duration::from_secs(1)), Duration::from_millis(50)).text();
        assert!(text.contains("could not start") && !text.contains("answered") && !text.contains("network connection"), "{text}");
        survey.searched = Searched { sources_known: false, ..Searched::default() };
        let text = run(&survey, &FakeEvents::new(Duration::from_secs(1)), Duration::from_millis(50)).text();
        assert!(text.contains("could not read the list of network connections") && text.contains("No Sonos speaker answered."), "{text}");
        // only a sub answered: it is part of a room, not a room we can use
        let sub = FakePairing::Answers(Pairing { satellite: true, ..Pairing::default() });
        let survey = FakeSurvey::with(vec![unit("192.168.1.99", "Den", "Sonos Sub", sub)]);
        let text = run(&survey, &FakeEvents::new(Duration::from_secs(1)), Duration::from_millis(50)).text();
        assert!(text.contains("We asked from 1 network connection on") && text.contains("One Sonos speaker answered, but we could not use it."), "{text}");
        // a speaker that answered the search but not a question
        let survey = FakeSurvey::with(vec![FakeUnit { address: "192.168.1.99".into(), described: None, pairing: FakePairing::Silent }]);
        let text = run(&survey, &FakeEvents::new(Duration::from_secs(1)), Duration::from_millis(50)).text();
        assert!(!text.contains("We see") && text.contains("We could not read one speaker.") && text.contains("Speaker 1, which we could not read") && text.contains("Takes commands: no."), "it is listed, with no name: {text}");
        assert!(!text.contains("What we tried"), "a speaker that answered the search is something we see: {text}");
    }

    #[test]
    fn the_report_follows_the_writing_rules() {
        let survey = FakeSurvey::with(vec![unit("192.168.1.49", "Den", "Sonos Beam", FakePairing::UpnpOff)]);
        let mut texts = vec![run(&survey, &leaky_events(), Duration::from_millis(50)).text(), run(&FakeSurvey::with(vec![]), &leaky_events(), Duration::from_millis(50)).text()];
        texts.push(run(&FakeSurvey::with(vec![unit("192.168.1.49", "Den", "Sonos Beam", answers())]), &FakeEvents::new(Duration::from_secs(1)), Duration::from_millis(30)).text());
        for t in texts {
            assert!(!t.contains(['\u{2014}', '\u{2013}']), "no em or en dashes");
        }
    }
}
