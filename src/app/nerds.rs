//! "Stats for nerds": what each speaker of a room counts about its own network link, looked at twice a few seconds apart.
//!
//! Every physical speaker of the room is looked at, a sub and the rear speakers too: they have addresses of their own.
//! Reads only: nothing changes and nothing plays. What the speakers count is not proof that the sound never drops.

use std::time::Duration;

use super::ports::{Member, Wire};
use crate::domain::nerds::{losses_between, phy_between, traffic_between, Answers, Counted, Look, Report, Stats, ASKS, WINDOW};
use crate::i18n::msg;
use crate::R;

/// Time, and the wait between the two looks.
pub trait Pace: Sync {
    /// How long since the start. Never goes back.
    fn now(&self) -> Duration;
    /// Wait for `by`. False when the person has had enough: the run ends without a second look.
    fn wait(&self, by: Duration) -> bool;
}

/// Real time, with a flag the person (Ctrl-C, or leaving the page) sets to end the wait early.
pub struct StopFlag {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    started: std::time::Instant,
}

impl StopFlag {
    pub fn new(stop: std::sync::Arc<std::sync::atomic::AtomicBool>) -> StopFlag {
        StopFlag { stop, started: std::time::Instant::now() }
    }
}

impl Pace for StopFlag {
    fn now(&self) -> Duration {
        self.started.elapsed()
    }
    fn wait(&self, by: Duration) -> bool {
        use std::sync::atomic::Ordering::SeqCst;
        let until = std::time::Instant::now() + by;
        while !self.stop.load(SeqCst) && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(100).min(until.saturating_duration_since(std::time::Instant::now())));
        }
        !self.stop.load(SeqCst)
    }
}

/// Look at the speakers of the rooms whose main units are at `rooms` (addresses), twice, `WINDOW` apart. The speakers are
/// asked to answer `ASKS` times in between, to time their answers. A room that can't be read is left out and counted in the report (`unread_rooms`); when none can be read, an error.
pub fn nerds(wire: &dyn Wire, pace: &dyn Pace, rooms: &[String]) -> R<Report> {
    let mut members: Vec<Member> = Vec::new();
    let mut unread_rooms = 0;
    let mut asked_for: Vec<&String> = Vec::new();
    for room in rooms {
        if asked_for.contains(&room) {
            continue;
        }
        asked_for.push(room);
        // what went wrong is not passed on: an error from the network may hold an address
        let found = wire.members(room).unwrap_or_default();
        if found.is_empty() {
            unread_rooms += 1;
        }
        for m in found {
            if !members.iter().any(|k| k.address == m.address) {
                members.push(m);
            }
        }
    }
    if members.is_empty() {
        return Err(msg!("nerds-no-room", command = "sonostune check").into());
    }
    let first = looks(wire, pace, &members);
    let mut asked: Vec<Vec<Option<Duration>>> = vec![Vec::new(); members.len()];
    for _ in 0..ASKS {
        if !pace.wait(WINDOW / ASKS) {
            return Ok(Report { speakers: Vec::new(), seconds: 0, stopped: true, unread_rooms });
        }
        let times: Vec<Option<Duration>> = std::thread::scope(|s| {
            let hs: Vec<_> = members.iter().map(|m| s.spawn(move || wire.ask(&m.address))).collect();
            hs.into_iter().map(|h| h.join().unwrap_or(None)).collect()
        });
        for (list, t) in asked.iter_mut().zip(times) {
            list.push(t);
        }
    }
    let second = looks(wire, pace, &members);
    let mut seconds = 0;
    let speakers = members
        .iter()
        .zip(first.iter().zip(&second))
        .zip(&asked)
        .map(|((m, ((a, at), (b, bt))), asked)| {
            let gap = bt.saturating_sub(*at).as_secs_f64();
            seconds = seconds.max(gap.round() as u64);
            stats(m, a, b, gap, asked)
        })
        .collect();
    Ok(Report { speakers, seconds, stopped: false, unread_rooms })
}

/// One look at every speaker at the same time, each with the moment it was taken.
fn looks(wire: &dyn Wire, pace: &dyn Pace, members: &[Member]) -> Vec<(Look, Duration)> {
    std::thread::scope(|s| {
        let hs: Vec<_> = members.iter().map(|m| s.spawn(move || (wire.look(&m.address), pace.now()))).collect();
        hs.into_iter().map(|h| h.join().unwrap_or_default()).collect()
    })
}

fn stats(m: &Member, a: &Look, b: &Look, gap: f64, asked: &[Option<Duration>]) -> Stats {
    let (traffic, losses) = match (&a.counters, &b.counters) {
        (Some(a), Some(b)) => (traffic_between(a, b, gap), losses_between(a, b)),
        _ => (Counted::Unknown, Counted::Unknown),
    };
    let phy_errors = phy_between(a.radio.as_ref().and_then(|r| r.phy_errors), b.radio.as_ref().and_then(|r| r.phy_errors));
    // the radio as it is at the end; the first look when the second gave nothing
    let radio = b.radio.clone().or_else(|| a.radio.clone());
    Stats { room: m.room.clone(), role: m.role, model: m.model.clone(), radio, traffic, losses, totals: b.counters.or(a.counters), phy_errors, answers: Answers::of(ASKS, asked) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakePace, FakeWire};
    use crate::domain::nerds::{Counters, Mode, Radio, Verdict};
    use crate::domain::tuning::Role;

    const ARC: &str = "192.168.1.49";
    const SUB: &str = "192.168.1.50";
    const REAR: &str = "192.168.1.51";

    fn member(address: &str, role: Role, model: &str) -> Member {
        Member { room: "Living Room".into(), role, model: model.into(), address: address.into() }
    }

    fn home_theatre() -> Vec<Member> {
        vec![member(ARC, Role::Main, "Sonos Arc Ultra"), member(SUB, Role::Sub, "Sonos Sub 4"), member(REAR, Role::LeftRear, "Sonos Era 300")]
    }

    fn counters(rx: u64, tx: u64, packets: u64, errors: u64, dropped: u64) -> Counters {
        Counters { rx_bytes: rx, tx_bytes: tx, rx_packets: packets, tx_packets: packets, errors, dropped }
    }

    fn radio(phy: u64) -> Radio {
        Radio { mode: Some(Mode::Station), channel: Some(36), own_channel: Some(136), noise_dbm: Some(-98), phy_errors: Some(phy) }
    }

    fn look(c: Counters, phy: u64) -> Look {
        Look { counters: Some(c), radio: Some(radio(phy)) }
    }

    fn ms(n: u64) -> Option<Duration> {
        Some(Duration::from_millis(n))
    }

    /// A quiet home theatre: the same errors at both looks (none), and a film's worth of traffic.
    fn quiet() -> FakeWire {
        let mut w = FakeWire::new().room(ARC, home_theatre());
        for (a, out) in [(ARC, 9_875_000u64), (SUB, 1_062_500), (REAR, 1_950_000)] {
            w = w.looks_at(a, vec![look(counters(1000, 1000, 100, 0, 0), 4), look(counters(1000 + 125_000, 1000 + out, 100 + 10_600, 0, 0), 4)]).answers_at(a, vec![ms(12), ms(4), ms(6), ms(5), ms(8)]);
        }
        w
    }

    fn run(wire: &FakeWire, pace: &FakePace) -> Report {
        nerds(wire, pace, &[ARC.to_string()]).expect("a report")
    }

    #[test]
    fn every_physical_speaker_of_the_room_is_looked_at_twice_and_a_quiet_room_has_no_errors() {
        let wire = quiet();
        let pace = FakePace::new();
        let r = run(&wire, &pace);
        assert_eq!(r.speakers.len(), 3, "the bar, the sub and the rear");
        assert_eq!(r.speakers.iter().map(|s| s.role).collect::<Vec<_>>(), [Role::Main, Role::Sub, Role::LeftRear]);
        assert_eq!(r.verdict(), Verdict::Clean);
        assert_eq!(r.seconds, 10);
        // two looks and five questions each
        let touched = wire.touched.lock().unwrap();
        for a in [ARC, SUB, REAR] {
            assert_eq!(touched.iter().filter(|t| *t == a).count(), 2 + 5, "{a}");
        }
        assert_eq!(pace.waits(), 5);
        let t = r.speakers[0].traffic.value().copied().expect("traffic");
        assert!((t.out_mbit - 7.9).abs() < 1e-9 && (t.in_mbit - 0.1).abs() < 1e-9 && (t.out_packets - 1060.0).abs() < 1e-9, "{t:?}");
        let a = &r.speakers[0].answers;
        assert_eq!((a.asked, a.missed, a.lowest_ms, a.middle_ms, a.highest_ms), (5, 0, Some(4), Some(6), Some(12)));
        let text = r.text();
        assert!(text.contains("No errors seen") && text.contains("\nLiving Room: Main speaker (Sonos Arc Ultra)\n") && text.contains("\nLiving Room: Sub (Sonos Sub 4)\n"), "{text}");
        assert!(text.contains("7.90 Mbit/s out") && text.contains("channel 36") && text.contains("channel 136") && text.contains("-98 dBm"), "{text}");
    }

    #[test]
    fn errors_on_the_sub_alone_are_said_for_the_sub_alone() {
        let wire = quiet().looks_at(SUB, vec![look(counters(0, 0, 0, 0, 0), 0), look(counters(5000, 5000, 100, 3, 2), 0)]);
        let r = run(&wire, &FakePace::new());
        let Verdict::Errors { losses, missed } = r.verdict() else { panic!("{:?}", r.verdict()) };
        assert_eq!((losses.len(), missed.len()), (1, 0));
        assert!(losses[0].contains("Sub"), "{losses:?}");
        let text = r.text();
        assert!(text.contains("Errors seen on Living Room: Sub (Sonos Sub 4)."), "{text}");
        assert!(text.contains("3 errors and 2 dropped"), "{text}");
    }

    #[test]
    fn answers_that_did_not_come_count_as_errors_and_garbled_signals_do_not() {
        let wire = quiet().looks_at(REAR, vec![look(counters(0, 0, 0, 0, 0), 1), look(counters(5000, 5000, 100, 0, 0), 9)]);
        let r = run(&wire, &FakePace::new());
        assert_eq!(r.verdict(), Verdict::Clean, "other Wi-Fi nearby is not a fault of the speaker");
        assert!(r.text().contains("Garbled signals: 8"), "{}", r.text());
        let wire = quiet().answers_at(ARC, vec![ms(5), None, ms(5), None, ms(7)]);
        let r = run(&wire, &FakePace::new());
        assert_eq!(r.speakers[0].answers.missed, 2);
        assert!(matches!(r.verdict(), Verdict::Errors { losses, missed } if losses.is_empty() && missed.len() == 1));
        assert!(r.text().contains("3 of 5"), "{}", r.text());
        // the first line is about the answers and says nothing of errors: the speaker's own part says there were none
        let text = r.text();
        let first = text.lines().nth(1).unwrap();
        assert_eq!(first, "Some answers did not come from Living Room: Main speaker (Sonos Arc Ultra).", "{text}");
        assert!(text.contains("Errors and drops: none"), "{text}");
        let wire = quiet().answers_at(ARC, vec![None]);
        let text = run(&wire, &FakePace::new()).text();
        assert!(text.contains("none of 5 came"), "{text}");
    }

    fn first_line(r: &Report) -> String {
        r.text().lines().nth(1).unwrap().to_string()
    }

    #[test]
    fn the_first_line_tells_errors_and_answers_that_did_not_come_apart() {
        let bar = "Living Room: Main speaker (Sonos Arc Ultra)";
        let sub = "Living Room: Sub (Sonos Sub 4)";
        let rear = "Living Room: Left rear speaker (Sonos Era 300)";
        let hurt = |w: FakeWire, a: &str| w.looks_at(a, vec![look(counters(0, 0, 0, 0, 0), 0), look(counters(5000, 5000, 100, 3, 2), 0)]);
        let silent = |w: FakeWire, a: &str| w.answers_at(a, vec![None]);
        // errors alone
        assert_eq!(first_line(&run(&hurt(quiet(), SUB), &FakePace::new())), format!("Errors seen on {sub}."));
        // answers alone: never "Errors seen"
        let r = run(&silent(quiet(), ARC), &FakePace::new());
        assert_eq!(first_line(&r), format!("Some answers did not come from {bar}."));
        assert!(!r.text().contains("Errors seen"), "{}", r.text());
        // both, on different speakers
        let r = run(&silent(hurt(quiet(), SUB), ARC), &FakePace::new());
        assert_eq!(first_line(&r), format!("Errors seen on {sub}. Answers also did not come from {bar}."));
        // both, on one speaker
        let r = run(&silent(hurt(quiet(), SUB), SUB), &FakePace::new());
        assert_eq!(first_line(&r), format!("Errors seen on {sub}. Answers also did not come from {sub}."));
        // two speakers with errors, and a list in the other
        let r = run(&silent(silent(hurt(hurt(quiet(), SUB), REAR), ARC), SUB), &FakePace::new());
        assert_eq!(first_line(&r), format!("Errors seen on {sub} and {rear}. Answers also did not come from {bar} and {sub}."));
        // a speaker that gave no numbers and did not answer, next to speakers that did
        let r = run(&silent(quiet().looks_at(SUB, vec![Look::default()]), SUB), &FakePace::new());
        assert_eq!(first_line(&r), format!("Some answers did not come from {sub}."));
        assert!(r.text().contains("does not give these numbers"), "{}", r.text());
        // a speaker that gave no numbers but answered is "could not check", not errors
        let r = run(&quiet().looks_at(SUB, vec![Look::default()]), &FakePace::new());
        assert!(first_line(&r).starts_with("We could not check"), "{}", r.text());
    }

    #[test]
    fn a_room_that_cannot_be_read_is_said_and_never_called_clean() {
        let wire = quiet();
        let gone = "192.168.1.99".to_string();
        let r = nerds(&wire, &FakePace::new(), &[gone.clone(), ARC.to_string(), "192.168.1.98".to_string()]).unwrap();
        assert_eq!((r.speakers.len(), r.unread_rooms), (3, 2));
        assert_eq!(r.verdict(), Verdict::Partly(Vec::new()));
        let text = r.text();
        assert_eq!(first_line(&r), "We saw no errors on the speakers we could read.");
        assert!(text.contains("2 rooms could not be read") && !text.contains("No errors seen") && !text.contains("192.168"), "{text}");
        let one = nerds(&wire, &FakePace::new(), &[gone.clone(), ARC.to_string()]).unwrap();
        assert!(one.text().contains("One room could not be read"), "{}", one.text());
        // the same room named twice is one room
        let twice = nerds(&wire, &FakePace::new(), &[gone.clone(), gone.clone(), ARC.to_string()]).unwrap();
        assert_eq!(twice.unread_rooms, 1);
        // every room read: nothing said and clean
        let all = nerds(&wire, &FakePace::new(), &[ARC.to_string()]).unwrap();
        assert_eq!((all.unread_rooms, all.verdict()), (0, Verdict::Clean));
        assert!(!all.text().contains("could not be read"), "{}", all.text());
        // errors elsewhere still come first, and the room is still said
        let hurt = quiet().looks_at(SUB, vec![look(counters(0, 0, 0, 0, 0), 0), look(counters(5000, 5000, 100, 3, 2), 0)]);
        let r = nerds(&hurt, &FakePace::new(), &[gone, ARC.to_string()]).unwrap();
        assert!(first_line(&r).starts_with("Errors seen on") && r.text().contains("One room could not be read"), "{}", r.text());
    }

    #[test]
    fn a_second_counter_below_the_first_is_a_restart_and_never_a_negative_rate_or_an_error() {
        let wire = quiet().looks_at(ARC, vec![look(counters(900_000, 900_000, 5000, 7, 7), 50), look(counters(10, 10, 1, 0, 0), 2)]);
        let r = run(&wire, &FakePace::new());
        let s = &r.speakers[0];
        assert_eq!((s.traffic, s.losses, s.phy_errors), (Counted::Restarted, Counted::Restarted, Counted::Restarted));
        assert_eq!(r.verdict(), Verdict::Partly(vec!["Living Room: Main speaker (Sonos Arc Ultra)".into()]), "a restart is not an error seen, and not proof of none");
        let text = r.text();
        assert!(!text.contains("No errors seen.\n") && text.contains("We could not check Living Room: Main speaker (Sonos Arc Ultra) for errors"), "{text}");
        assert!(text.contains("started counting again"), "{text}");
        let main: Vec<&str> = text.lines().skip_while(|l| !l.starts_with("Living Room: Main speaker")).take_while(|l| !l.is_empty()).collect();
        assert!(!main.iter().any(|l| l.contains("Mbit/s") || l.contains("errors and")), "no rate and no count for the speaker that restarted:\n{text}");
        let json: serde_json::Value = serde_json::from_str(&crate::ui::json::nerds(&r)).unwrap();
        let j = &json["speakers"][0];
        assert!(j["in_mbit_s"].is_null() && j["errors"].is_null() && j["phy_errors"].is_null() && j["counting_restarted"] == true, "{j}");
    }

    #[test]
    fn the_totals_are_those_of_the_last_look_that_gave_them_and_the_words_are_explained_once() {
        let gb = 1_000_000_000;
        let wire = quiet().looks_at(ARC, vec![look(counters(gb, 283 * gb, 100, 0, 700), 0), look(counters(2 * gb, 284 * gb, 200, 0, 700), 0)]);
        let r = run(&wire, &FakePace::new());
        let text = r.text();
        assert!(text.contains("Since it started counting: 2.0 GB in and 284.0 GB out, errors: 0, dropped: 700"), "{text}");
        assert_eq!(r.verdict(), Verdict::Clean, "old drops are not errors seen now");
        assert_eq!(text.matches("packets that arrived damaged").count(), 1, "{text}");
        let json: serde_json::Value = serde_json::from_str(&crate::ui::json::nerds(&r)).unwrap();
        let j = &json["speakers"][0];
        assert_eq!((j["total_in_bytes"].as_u64(), j["total_out_bytes"].as_u64(), j["total_errors"].as_u64(), j["total_dropped"].as_u64()), (Some(2 * gb), Some(284 * gb), Some(0), Some(700)));
        // the second look failed: the totals of the first are still true
        let wire = quiet().looks_at(ARC, vec![look(counters(gb, 283 * gb, 100, 0, 700), 0), Look::default()]);
        assert!(run(&wire, &FakePace::new()).text().contains("1.0 GB in and 283.0 GB out"));
        // nobody gave a number: nothing to explain
        let mut none = FakeWire::new().room(ARC, home_theatre());
        for a in [ARC, SUB, REAR] {
            none = none.looks_at(a, vec![Look::default()]).answers_at(a, vec![ms(5)]);
        }
        assert!(!run(&none, &FakePace::new()).text().contains("What the numbers mean"));
    }

    #[test]
    fn a_speaker_without_the_pages_is_said_so_and_the_others_still_count() {
        let wire = quiet().looks_at(SUB, vec![Look::default()]);
        let r = run(&wire, &FakePace::new());
        assert_eq!(r.verdict(), Verdict::Partly(vec!["Living Room: Sub (Sonos Sub 4)".into()]));
        let text = r.text();
        assert!(text.contains("does not give these numbers"), "{text}");
        assert!(text.contains("We saw no errors on the other speakers"), "{text}");
        let json: serde_json::Value = serde_json::from_str(&crate::ui::json::nerds(&r)).unwrap();
        assert_eq!((&json["verdict"], &json["not_checked"], &json["errors_on"]), (&"partly".into(), &serde_json::json!(["Living Room: Sub (Sonos Sub 4)"]), &serde_json::json!([])));
        // errors on one speaker come first, and the one that was not checked is still named for a script
        let both = quiet().looks_at(SUB, vec![Look::default()]).looks_at(REAR, vec![look(counters(0, 0, 0, 0, 0), 0), look(counters(5000, 5000, 100, 1, 0), 0)]);
        let r = run(&both, &FakePace::new());
        assert!(matches!(r.verdict(), Verdict::Errors { losses, .. } if losses.len() == 1 && losses[0].contains("Left rear")), "{:?}", r.verdict());
        assert_eq!(r.not_checked(), ["Living Room: Sub (Sonos Sub 4)"]);
        // the radio page came and the counters did not, for every speaker: no word about others that were fine
        let mut radio_only = quiet();
        for a in [ARC, SUB, REAR] {
            radio_only = radio_only.looks_at(a, vec![Look { counters: None, radio: Some(radio(1)) }]);
        }
        let text = run(&radio_only, &FakePace::new()).text();
        assert!(text.contains("We could not check any speaker for errors") && !text.contains("other speakers.") && !text.contains("no errors") && !text.contains("No errors"), "{text}");
        // when none of them gives numbers
        let mut none = FakeWire::new().room(ARC, home_theatre());
        for a in [ARC, SUB, REAR] {
            none = none.looks_at(a, vec![Look::default()]).answers_at(a, vec![ms(5)]);
        }
        let r = run(&none, &FakePace::new());
        assert_eq!(r.verdict(), Verdict::NoNumbers);
        assert!(r.text().contains("could not read"), "{}", r.text());
        // a half read page (the counters but no radio, or the other way round) still shows what it has
        let half = quiet().looks_at(ARC, vec![Look { counters: Some(counters(0, 0, 0, 0, 0)), radio: None }, Look { counters: Some(counters(125_000, 9_875_000, 10_600, 0, 0)), radio: None }]);
        let r = run(&half, &FakePace::new());
        assert!(r.speakers[0].traffic.value().is_some() && r.speakers[0].radio.is_none());
    }

    #[test]
    fn stopping_ends_it_at_once_with_no_second_look_and_no_verdict_from_numbers() {
        let wire = quiet();
        let mut pace = FakePace::new();
        pace.stop_at = Some(2);
        let r = run(&wire, &pace);
        assert!(r.stopped && r.speakers.is_empty());
        assert_eq!(r.verdict(), Verdict::Stopped);
        assert_eq!(pace.waits(), 2, "it asked no more after the stop");
        let touched = wire.touched.lock().unwrap();
        for a in [ARC, SUB, REAR] {
            // one look and one question (the first wait ended well), never the second look
            assert_eq!(touched.iter().filter(|t| *t == a).count(), 2, "{a}");
        }
        assert!(r.text().contains("Stopped"), "{}", r.text());
    }

    #[test]
    fn a_room_that_cannot_be_read_is_an_error_that_names_no_address() {
        let wire = FakeWire::new();
        let e = nerds(&wire, &FakePace::new(), &[ARC.to_string()]).unwrap_err().to_string();
        assert!(!e.contains("192.168") && e.contains("sonostune check"), "{e}");
        // one room of two that can't be read does not stop the other
        let wire = quiet();
        let r = nerds(&wire, &FakePace::new(), &["192.168.1.99".to_string(), ARC.to_string()]).unwrap();
        assert_eq!(r.speakers.len(), 3);
        // the same speaker named by two rooms is looked at once
        let r = nerds(&wire, &FakePace::new(), &[ARC.to_string(), ARC.to_string()]).unwrap();
        assert_eq!(r.speakers.len(), 3);
    }

    #[test]
    fn nothing_the_speakers_say_or_where_they_are_gets_into_the_report() {
        let mut wire = quiet();
        wire.rooms.insert(ARC.into(), vec![member(ARC, Role::Main, "Sonos Arc Ultra 192.168.1.77 00:00:5E:00:53:01"), member(SUB, Role::Sub, "")]);
        let r = run(&wire, &FakePace::new());
        let all = format!("{}\n{}", r.text(), crate::ui::json::nerds(&r));
        for hidden in ["192.168.1.49", "192.168.1.50", "192.168.1.77", "00:00:5E", "RINCON", ":1400"] {
            assert!(!all.contains(hidden), "{hidden} in:\n{all}");
        }
        assert!(r.text().contains("\nLiving Room: Sub\n"), "a speaker with no model is named without one:\n{}", r.text());
    }
}
