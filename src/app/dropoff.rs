//! Watch for speakers that drop off (#140): ask each speaker for its description every little while (a plain read, the
//! same one the check makes), and write down when one stops answering and when it is back.
//!
//! It changes nothing and makes no sound. We never keep what a speaker says beyond its name and model, and the
//! summary never holds an address.

use std::time::Duration;

use super::live::Clock;
use super::ports::Survey;
use crate::domain::check::scrub;
use crate::domain::dropoff::{Change, Summary, Tracker};
use crate::i18n::msg;
use crate::R;

/// A gap between two rounds this many times longer than asked for means the computer was asleep or paused.
const ASLEEP_AFTER: u32 = 3;

/// What the watch tells while it runs.
pub enum Told {
    /// Looking has begun at this many speakers.
    Started(usize),
    Change(Change),
}

/// One speaker being watched. The address is only for asking and is never shown.
struct Watched {
    address: String,
    unit: String,
}

/// Find the speakers, then ask each one every `every` until `wait` says stop. `wait` sleeps for the length it is given
/// and answers false when the person has had enough. `say` hears each change as it happens. Ends with the summary.
pub fn watch(survey: &dyn Survey, clock: &dyn Clock, every: Duration, wait: &mut dyn FnMut(Duration) -> bool, say: &mut dyn FnMut(&Told)) -> R<Summary> {
    let (watched, rooms) = find(survey);
    if watched.is_empty() {
        return Err(msg!("dropoff-none", command = "sonostune check").into());
    }
    let mut tracker = Tracker::new(&rooms, clock.now().as_secs());
    for (i, w) in watched.iter().enumerate() {
        tracker.set_link(i, survey.link(&w.address));
    }
    say(&Told::Started(watched.len()));
    let mut last = clock.now();
    loop {
        let now = clock.now();
        if now.saturating_sub(last) > every * ASLEEP_AFTER {
            tracker.paused(last.as_secs(), now.as_secs());
        }
        last = now;
        let answers: Vec<bool> = std::thread::scope(|scope| {
            let asks: Vec<_> = watched.iter().map(|w| scope.spawn(move || answers(survey, w))).collect();
            asks.into_iter().map(|a| a.join().unwrap_or(false)).collect()
        });
        for (i, answered) in answers.into_iter().enumerate() {
            if answered && tracker.is_gone(i) {
                tracker.set_link(i, survey.link(&watched[i].address));
            }
            if let Some(change) = tracker.record(i, answered, now.as_secs()) {
                say(&Told::Change(change));
            }
        }
        if !wait(every) {
            break;
        }
    }
    Ok(tracker.finish(clock.now().as_secs(), every.as_secs()))
}

/// A speaker answers when its description comes and it is still the same unit: another device at that address
/// (the router handed it out again) is not our speaker answering.
fn answers(survey: &dyn Survey, w: &Watched) -> bool {
    survey.describe(&w.address).is_ok_and(|d| d.unit == w.unit)
}

/// Every speaker that answers a search and tells us who it is, once each. A sub or a surround is a speaker too here:
/// a sub that drops off is the usual trouble. It goes by its room and its model so it is not mixed up with the room.
fn find(survey: &dyn Survey) -> (Vec<Watched>, Vec<String>) {
    let searched = survey.search();
    let described: Vec<_> = std::thread::scope(|scope| {
        let asks: Vec<_> = searched.addresses.iter().map(|address| scope.spawn(move || survey.describe(address).ok())).collect();
        asks.into_iter().map(|a| a.join().ok().flatten()).collect()
    });
    let mut watched = Vec::new();
    let mut rooms = Vec::new();
    for (address, d) in searched.addresses.iter().zip(described) {
        let Some(d) = d.filter(|d| !d.unit.is_empty()) else { continue };
        if watched.iter().any(|w: &Watched| w.unit == d.unit) {
            continue;
        }
        let satellite = survey.pairing(address, &d.unit).is_ok_and(|p| p.satellite);
        rooms.push(if satellite && !d.model.is_empty() { format!("{} ({})", scrub(&d.room), scrub(&d.model)) } else { d.room.clone() });
        watched.push(Watched { address: address.clone(), unit: d.unit });
    }
    (watched, rooms)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeClock, FakePairing, FakeSurvey, FakeUnit, FlakySurvey};
    use crate::app::ports::Described;
    use crate::domain::check::Pairing;
    use crate::domain::dropoff::{DOWN_AFTER, Link};

    const UNIT: &str = "RINCON_5CAAFD1A2B3C01400";
    const EVERY: Duration = Duration::from_secs(30);

    fn unit(address: &str, room: &str, model: &str, pairing: FakePairing) -> FakeUnit {
        FakeUnit { address: address.into(), described: Some(Described { unit: format!("{UNIT}-{room}"), room: room.into(), model: model.into(), software: "98.1".into() }), pairing }
    }

    fn two_rooms() -> FlakySurvey {
        FlakySurvey::new(FakeSurvey::with(vec![
            unit("192.168.1.60:1400", "Kitchen", "Sonos Era 100", FakePairing::Answers(Pairing::default())),
            unit("192.168.1.61:1400", "Den", "Sonos Beam", FakePairing::Answers(Pairing::default())),
        ]))
    }

    fn changed(t: &Told) -> Option<Change> {
        match t {
            Told::Change(c) => Some(c.clone()),
            Told::Started(_) => None,
        }
    }

    /// Run `rounds` rounds, 30 seconds apart. `script` runs before each round (round 0 is the first) and can change the speakers.
    fn run(survey: &FlakySurvey, rounds: usize, mut script: impl FnMut(usize, &FlakySurvey)) -> (R<Summary>, Vec<Change>) {
        let clock = FakeClock::default();
        clock.advance(Duration::from_secs(1_000_000));
        let (mut round, mut told) = (0, Vec::new());
        script(0, survey);
        let summary = watch(
            survey,
            &clock,
            EVERY,
            &mut |by| {
                clock.advance(by);
                round += 1;
                script(round, survey);
                round < rounds
            },
            &mut |t| told.extend(changed(t)),
        );
        (summary, told)
    }

    #[test]
    fn a_speaker_that_stops_answering_for_a_while_gives_one_gone_and_one_back_with_both_times() {
        let survey = two_rooms();
        survey.set_link("192.168.1.60:1400", Link::Wifi);
        // down from round 2 to round 5, back at round 6
        let (summary, told) = run(&survey, 10, |round, s| s.set_down("192.168.1.60:1400", (2..6).contains(&round)));
        let t0 = 1_000_000;
        assert_eq!(
            told,
            vec![
                Change::Gone { room: "Kitchen".into(), link: Link::Wifi, at: t0 + 60 },
                Change::Back { room: "Kitchen".into(), link: Link::Wifi, from: t0 + 60, to: t0 + 180 },
            ]
        );
        let s = summary.unwrap();
        assert_eq!(s.gaps.len(), 1, "the Den never dropped");
        assert_eq!(s.speakers, vec!["Kitchen", "Den"]);
        assert!(s.text(0).contains("Kitchen: gone from 1970-01-12 13:47:40 to 1970-01-12 13:49:40 (2 minutes), on Wi-Fi."), "{}", s.text(0));
    }

    #[test]
    fn one_lost_answer_is_not_a_drop_but_two_in_a_row_are() {
        let survey = two_rooms();
        let (summary, told) = run(&survey, 6, |round, s| s.set_down("192.168.1.61:1400", round == 2));
        assert!(told.is_empty(), "{told:?}");
        assert!(summary.unwrap().gaps.is_empty());
        assert_eq!(DOWN_AFTER, 2);
        let (_, told) = run(&survey, 6, |round, s| s.set_down("192.168.1.61:1400", round == 2 || round == 3));
        assert!(matches!(told.as_slice(), [Change::Gone { .. }, Change::Back { .. }]), "{told:?}");
    }

    #[test]
    fn a_speaker_still_gone_when_the_watch_ends_says_so() {
        let survey = two_rooms();
        let (summary, told) = run(&survey, 6, |round, s| s.set_down("192.168.1.60:1400", round >= 3));
        assert_eq!(told.len(), 1);
        let s = summary.unwrap();
        assert_eq!(s.gaps[0].to, None);
        assert!(s.text(0).contains("still not answering"), "{}", s.text(0));
    }

    #[test]
    fn another_device_at_the_address_is_not_the_speaker_answering() {
        let survey = two_rooms();
        let (_, told) = run(&survey, 8, |round, s| s.set_taken_over("192.168.1.60:1400", (2..5).contains(&round)));
        assert!(matches!(told.as_slice(), [Change::Gone { .. }, Change::Back { .. }]), "{told:?}");
    }

    #[test]
    fn a_sub_is_watched_too_by_its_model_and_one_unit_found_twice_is_watched_once() {
        let sat = Pairing { satellite: true, ..Pairing::default() };
        let mut twin = unit("192.168.1.62", "Kitchen", "Sonos Era 100", FakePairing::Answers(Pairing::default()));
        twin.described.as_mut().unwrap().unit = format!("{UNIT}-Kitchen");
        let mut sub = unit("192.168.1.61", "Kitchen", "Sonos Sub", FakePairing::Answers(sat));
        sub.described.as_mut().unwrap().unit = "THE_SUB".into();
        let survey = FlakySurvey::new(FakeSurvey::with(vec![
            unit("192.168.1.60", "Kitchen", "Sonos Era 100", FakePairing::Answers(Pairing::default())),
            sub,
            twin,
        ]));
        let (summary, told) = run(&survey, 5, |round, s| s.set_down("192.168.1.61", round >= 1));
        assert_eq!(summary.unwrap().speakers, vec!["Kitchen", "Kitchen (Sonos Sub)"]);
        assert!(matches!(told.as_slice(), [Change::Gone { room, .. }] if room == "Kitchen (Sonos Sub)"), "{told:?}");
    }

    #[test]
    fn nothing_found_says_what_to_do_and_watches_nothing() {
        let survey = FlakySurvey::new(FakeSurvey::with(vec![FakeUnit { address: "192.168.1.70".into(), described: None, pairing: FakePairing::Silent }]));
        let (summary, told) = run(&survey, 3, |_, _| {});
        let said = summary.unwrap_err().to_string();
        assert!(said.contains("sonostune check") && told.is_empty(), "{said}");
        assert_eq!(survey.describes(), 1, "asked the one that answered the search, and then stopped");
    }

    #[test]
    fn a_computer_that_slept_does_not_blame_the_speakers() {
        let survey = two_rooms();
        let clock = FakeClock::default();
        clock.advance(Duration::from_secs(1_000_000));
        let mut round = 0;
        let mut told = Vec::new();
        let summary = watch(
            &survey,
            &clock,
            EVERY,
            &mut |by| {
                round += 1;
                // the lid closes after round 2 and opens two hours later, with the network still coming back for one round
                clock.advance(if round == 2 { Duration::from_secs(7200) } else { by });
                survey.set_down("192.168.1.60:1400", round == 3);
                round < 6
            },
            &mut |t| told.extend(changed(t)),
        )
        .unwrap();
        assert!(told.is_empty(), "{told:?}");
        assert_eq!(summary.pauses.len(), 1);
        assert!(summary.text(0).contains("asleep or switched off"));
    }

    #[test]
    fn the_summary_holds_no_address_no_unit_id_and_no_notice_text_however_a_speaker_names_itself() {
        let nasty = "Den 192.168.1.77 RINCON_ABCDEF01400 5C:AA:FD:1A:2B:3C";
        let survey = FlakySurvey::new(FakeSurvey::with(vec![unit("192.168.1.60:1400", nasty, "Sonos Beam", FakePairing::Answers(Pairing::default()))]));
        let (summary, told) = run(&survey, 6, |round, s| s.set_down("192.168.1.60:1400", (1..4).contains(&round)));
        let s = summary.unwrap();
        let shown = format!("{}\n{s:?}\n{told:?}\n{}", s.text(0), told.iter().map(|c| crate::domain::dropoff::change_text(c, 0)).collect::<Vec<_>>().join("\n"));
        for secret in ["192.168.1.77", "192.168.1.60", "1400", "RINCON", "5C:AA", UNIT, "5CAAFD"] {
            assert!(!shown.contains(secret), "{secret} in:\n{shown}");
        }
        assert!(shown.contains("Den 192.168.1.x (hidden) (hidden)"), "{shown}");
    }

    #[test]
    fn it_only_reads() {
        // the survey has no way to write; what is left to check is that every round only asks for a description
        let survey = two_rooms();
        run(&survey, 4, |_, _| {}).0.unwrap();
        assert_eq!(survey.describes(), 2 + 2 * 4, "one look at the start and one per speaker per round");
    }
}
