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

use super::ports::{EventService, Events, Survey};
use super::upnp_off::is_off;
use crate::domain::check::{Control, Pairing, Reach, Report, SpeakerLine, Tried};

/// How long to wait for the speaker's first notice.
pub const REACH_WAIT: Duration = Duration::from_secs(3);

/// Where the notices of the speaker at an address come from.
pub type EventsFor<'a> = &'a (dyn Fn(&str) -> Box<dyn Events> + Sync);

/// One speaker found, before the units that are not rooms are left out.
struct Seen {
    unit: String,
    satellite: bool,
    line: SpeakerLine,
}

/// Look at every speaker that answers a search, at the same time, and report.
pub fn check(survey: &dyn Survey, events: EventsFor, reach_wait: Duration) -> Report {
    let searched = survey.search();
    let seen: Vec<Seen> = std::thread::scope(|scope| {
        let workers: Vec<_> = searched.addresses.iter().map(|address| scope.spawn(move || look(survey, events, address, reach_wait))).collect();
        workers.into_iter().zip(&searched.addresses).map(|(w, address)| w.join().unwrap_or_else(|_| silent(address))).collect()
    });
    let mut speakers: Vec<SpeakerLine> = Vec::new();
    let mut units: Vec<String> = Vec::new();
    for s in seen {
        // a sub or a surround is part of a room, not a room; the same unit found twice is listed once
        if s.satellite || (!s.unit.is_empty() && units.contains(&s.unit)) {
            continue;
        }
        units.push(s.unit);
        speakers.push(s.line);
    }
    let tried = speakers.is_empty().then(|| Tried::new(&searched.sources, searched.sources_known, searched.vpn_may_be_on, searched.failed, searched.addresses.len()));
    Report { version: env!("CARGO_PKG_VERSION").to_string(), system: std::env::consts::OS.to_string(), speakers, tried }
}

fn silent(address: &str) -> Seen {
    Seen { unit: String::new(), satellite: false, line: SpeakerLine::new("", "", "", address, Control::NoAnswer, Reach::NotChecked, &Pairing::default()) }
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
    let line = SpeakerLine::new(&about.room, &about.model, &about.software, address, control, reach, &pairing);
    Seen { unit: about.unit, satellite: pairing.satellite, line }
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
    use crate::app::fakes::{FakeEvents, FakePairing, FakeSurvey, FakeUnit};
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

We see 2 speakers.

  Speaker 1 of 2: Living Room
    Model: Sonos Arc Ultra
    Software version: 98.1-83231 (16.2)
    Address: 192.168.1.x
    Takes commands: yes.
    Can send to this computer: yes. Live updates and notices can get through.
    Has a sub.
    Has surround speakers.
    Plays together with Kitchen and Den.

  Speaker 2 of 2: Kitchen
    Model: Sonos Era 100
    Software version: 98.1-83231 (16.2)
    Address: 192.168.1.x
    Takes commands: yes.
    Can send to this computer: yes. Live updates and notices can get through.

Playing a file from this computer was not tried, because that makes a sound on the speaker. To try it, play a file with sonostune when you are ready for the noise.",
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
        assert!(text.contains("Speaker 1 of 3: Den-192.168.1.x") && text.contains("Speaker 2 of 3, which we could not read") && text.contains("Speaker 3 of 3: Attic"), "{text}");
        assert!(text.contains("Plays together with Loft-192.168.1.x,192.168.1.x and Attic x_(hidden)"), "{text}");
    }

    #[test]
    fn two_rooms_with_one_name_and_speakers_we_could_not_read_are_told_apart_by_number() {
        let silent = |a: &str| FakeUnit { address: a.into(), described: None, pairing: FakePairing::Silent };
        let mut twin = unit("192.168.1.61", "Kitchen", "Sonos One", answers());
        twin.described.as_mut().unwrap().unit = "OTHER".into();
        let survey = FakeSurvey::with(vec![unit("192.168.1.60", "Kitchen", "Sonos One", answers()), twin, silent("192.168.1.70"), silent("192.168.1.71")]);
        let text = run(&survey, &leaky_events(), Duration::from_secs(5)).text();
        for want in ["Speaker 1 of 4: Kitchen", "Speaker 2 of 4: Kitchen", "Speaker 3 of 4, which we could not read", "Speaker 4 of 4, which we could not read"] {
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
        assert!(text.contains("We see one speaker.") && text.contains("Speaker 1 of 1, which we could not read") && text.contains("Takes commands: no."), "it is listed, with no name: {text}");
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
