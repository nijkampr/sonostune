//! A clock rule that starts music (#207): the checks and the small steps. When it starts and ends lives in app/auto.rs.
//!
//! * A room that already plays is left alone. That is decided by what the speaker reports (its state and its source),
//!   never by words.
//! * Only a station or a single song starts: a playlist or an album would replace the queue, and nobody is there to say yes.
//! * What the speaker keeps with a favourite (its web address and description) goes back to the speaker as it came and is
//!   never shown or saved. The note keeps a digest of the address, enough to know it again (`note::music_digest`).
//! * When the rule ends it pauses only what is still the music it started.

use super::favourites;
use super::ports::Speaker;
use crate::domain::library::{Entry, How};
use crate::domain::note::music_digest;
use crate::domain::now::{clean_text, Play};
use crate::domain::{NowPlaying, Source};
use crate::R;

/// Does the room play something already (or take part in a group that does)? Paused and stopped rooms are free.
pub fn busy(np: &NowPlaying) -> bool {
    matches!(np.state, Play::Playing | Play::Busy) || matches!(np.source, Source::Following(_))
}

/// What the name of a favourite found.
#[derive(Debug, PartialEq, Eq)]
pub enum Found {
    /// A station or a single song: it can be started without touching the queue.
    Station(Entry),
    /// A playlist or an album: it would replace the queue.
    Queue,
    Missing,
}

/// The same name for the speaker and for the rule: no matter the capitals or the spaces.
fn same(a: &str, b: &str) -> bool {
    let words = |s: &str| clean_text(s).split_whitespace().map(str::to_lowercase).collect::<Vec<_>>();
    words(a) == words(b)
}

/// The favourite with this name. When several have it, a station wins over a playlist.
pub fn find(sp: &dyn Speaker, name: &str) -> R<Found> {
    let all = favourites::favourites(sp)?;
    let mut named = all.into_iter().filter(|e| same(&e.title, name));
    let first = named.next();
    let pick = match first {
        Some(e) if e.how() == How::Direct => Some(e),
        Some(e) => named.find(|o| o.how() == How::Direct).or(Some(e)),
        None => None,
    };
    Ok(match pick {
        None => Found::Missing,
        Some(e) if e.how() == How::Direct => Found::Station(e),
        Some(_) => Found::Queue,
    })
}

/// What the end of a rule did about its music.
#[derive(Debug, PartialEq, Eq)]
pub enum Paused {
    /// It was still ours and playing: paused.
    Done,
    /// Nothing of ours plays any more (someone paused it or stopped it): nothing was sent.
    Nothing,
    /// Something else plays now: left alone.
    Theirs,
}

/// Pause the music if it is still what the rule started: the same address, and playing. Never anything else.
pub fn pause_if_ours(sp: &dyn Speaker, digest: &str) -> R<Paused> {
    let (np, media) = (sp.now_playing()?, sp.media()?);
    if music_digest(&media.uri) != digest {
        return Ok(if busy(&np) { Paused::Theirs } else { Paused::Nothing });
    }
    if !matches!(np.state, Play::Playing | Play::Busy) {
        return Ok(Paused::Nothing);
    }
    sp.pause()?;
    Ok(Paused::Done)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::auto::{run, Auto, Env, GRACE};
    use crate::app::fakes::{FakeClock, FakeSpeaker, FakeWake, FixedWall, MemStore};
    use crate::app::favourites::FAVOURITES;
    use crate::app::ports::Store;
    use crate::app::recover::{self, Recovery};
    use crate::domain::auto::AutoFile;
    use crate::domain::library::Kind;
    use crate::domain::note::Job;
    use crate::domain::auto::Rule;
    use crate::domain::{Media, Setting};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    const SEVEN: u16 = 7 * 60;
    const RADIO: &str = "x-sonosapi-stream:s12345?sid=254&flags=8224&sn=3";
    const LINE: &str = "any 07:00-09:00 +play \"Morning radio\" +volume 15";

    fn station(title: &str, uri: &str) -> Entry {
        Entry { id: "FV:2/1".into(), title: title.into(), uri: uri.into(), meta: "<DIDL-Lite><item id=\"R:1\"/></DIDL-Lite>".into(), kind: Kind::Radio, ..Default::default() }
    }
    fn rig() -> (FakeSpeaker, MemStore) {
        let sp = FakeSpeaker::new();
        let playlist = Entry { id: "FV:2/2".into(), title: "Focus".into(), uri: "x-rincon-cpcontainer:1006206cspotify%3aplaylist%3a1?sid=9".into(), meta: "<DIDL-Lite><container id=\"p\"/></DIDL-Lite>".into(), kind: Kind::Playlist, ..Default::default() };
        sp.put_library(FAVOURITES, vec![station("Morning radio", RADIO), playlist]);
        sp.edit(|s| s.volume = 33);
        sp.set_now(NowPlaying::default());
        (sp, MemStore::default())
    }
    fn rules(lines: &[&str]) -> Vec<Rule> {
        lines.iter().map(|l| Rule::parse_line(l).unwrap()).collect()
    }
    fn at(secs: u64) -> Duration {
        Duration::from_secs(secs)
    }
    fn playing(sp: &FakeSpeaker, uri: &str) {
        sp.set_media(&Media { uri: uri.into(), meta: String::new() }).unwrap();
        sp.play().unwrap();
    }
    fn pauses(sp: &FakeSpeaker) -> usize {
        sp.actions().iter().filter(|a| *a == "pause").count()
    }
    fn digest_in_note(store: &MemStore, sp: &FakeSpeaker) -> Option<String> {
        match store.load_note(&sp.player().uuid).unwrap()?.job {
            Job::Auto { played, .. } => played,
            _ => None,
        }
    }
    /// The rule has begun and its music plays at 15; returns the loop's state.
    fn started(sp: &FakeSpeaker, store: &MemStore, rule: &str) -> Auto {
        let mut auto = Auto::default();
        let said = auto.tick(sp, store, &rules(&[rule]), SEVEN, at(0)).unwrap().unwrap();
        assert!(said.contains("Started Morning radio"), "{said}");
        auto
    }

    #[test]
    fn busy_is_decided_by_the_state_and_the_source() {
        let np = |state, source| NowPlaying { state, ..Default::default() }.with_source(source);
        assert!(busy(&np(Play::Playing, Source::Spotify)));
        assert!(busy(&np(Play::Busy, Source::Nothing)));
        assert!(busy(&np(Play::Stopped, Source::Following("RINCON_X".into()))), "a room that follows another plays with it");
        assert!(!busy(&np(Play::Paused, Source::Spotify)));
        assert!(!busy(&np(Play::Stopped, Source::Nothing)));
    }

    #[test]
    fn the_digest_keeps_neither_the_address_nor_the_account() {
        let d = music_digest(RADIO);
        assert_eq!(d.len(), 16);
        assert!(!d.contains("12345") && d.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(d, music_digest("  X-SONOSAPI-STREAM:s12345?sid=1&sn=99 "), "only the part before the question mark counts, in any case");
        assert_ne!(d, music_digest("x-sonosapi-stream:s999?sid=254&flags=8224&sn=3"));
    }

    #[test]
    fn a_clock_rule_starts_its_favourite_at_the_volume_when_it_begins_and_pauses_it_when_it_ends() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        let r = rules(&[LINE]);
        let said = auto.tick(&sp, &store, &r, SEVEN, at(0)).unwrap().unwrap();
        assert!(said.starts_with("Started Morning radio in ") && said.contains("at volume 15") && said.contains("between 07:00 and 09:00"), "{said}");
        assert_eq!(sp.media().unwrap().uri, RADIO);
        assert_eq!(sp.media().unwrap().meta, station("", "").meta, "the speaker's own description goes back as it came");
        assert_eq!((sp.state().volume, sp.now_playing().unwrap().state), (15, Play::Playing));
        // the note comes with it, and holds a digest of the address and nothing of the favourite
        let text = store.note_text(&sp.player().uuid).unwrap();
        assert_eq!(digest_in_note(&store, &sp), Some(music_digest(RADIO)));
        assert!(!text.contains("12345") && !text.contains("sonosapi") && !text.contains("DIDL") && !text.contains("sn=3"), "{text}");
        // it starts once: the rest of the time nothing happens
        for (s, m) in [(1, SEVEN), (60, SEVEN + 1), (4000, 8 * 60)] {
            assert_eq!(auto.tick(&sp, &store, &r, m, at(s)).unwrap(), None);
        }
        assert_eq!(sp.actions().iter().filter(|a| *a == "play").count(), 1);
        // the time ends: after the wait, the music is paused and the volume comes back
        assert_eq!(auto.tick(&sp, &store, &r, 9 * 60, at(5000)).unwrap(), None, "the usual wait first");
        let said = auto.tick(&sp, &store, &r, 9 * 60, at(5000) + GRACE).unwrap().unwrap();
        assert!(said.contains("music it started is paused"), "{said}");
        assert_eq!((pauses(&sp), sp.state().volume), (1, 33));
        assert!(!auto.switched());
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn music_whose_note_cannot_be_kept_does_not_start_and_changes_nothing() {
        let (sp, store) = rig();
        store.fail_note_saves.store(true, Ordering::SeqCst);
        let mut auto = Auto::default();
        let said = auto.tick(&sp, &store, &rules(&[LINE]), SEVEN, at(0)).unwrap().unwrap();
        assert!(said.contains("nothing was changed"), "{said}");
        assert!(sp.writes().is_empty() && sp.actions().iter().all(|a| a != "play"), "{:?} {:?}", sp.writes(), sp.actions());
        assert_eq!((sp.state().volume, store.note_count()), (33, 0));
    }

    #[test]
    fn starting_the_loop_inside_the_time_makes_no_noise() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        for m in [SEVEN + 1, 8 * 60, 9 * 60 - 1] {
            assert_eq!(auto.tick(&sp, &store, &rules(&[LINE]), m, at(0)).unwrap(), None, "minute {m}");
        }
        assert!(sp.actions().is_empty() && sp.media().unwrap().uri != RADIO && sp.state().volume == 33);
        assert_eq!(store.note_count(), 0);
    }

    fn plays(sp: &FakeSpeaker) -> usize {
        sp.actions().iter().filter(|a| *a == "play").count()
    }

    #[test]
    fn a_speaker_that_did_not_answer_in_the_start_minute_starts_the_music_when_it_is_back_within_five_minutes() {
        let (sp, store) = rig();
        let (mut auto, r) = (Auto::default(), rules(&[LINE]));
        auto.tick(&sp, &store, &r, SEVEN - 1, at(0)).unwrap();
        sp.fail_reads(true);
        assert!(auto.tick(&sp, &store, &r, SEVEN, at(30)).is_err());
        sp.fail_reads(false);
        let said = auto.tick(&sp, &store, &r, SEVEN + 1, at(90)).unwrap().unwrap();
        assert!(said.contains("Started Morning radio"), "{said}");
        assert_eq!((sp.media().unwrap().uri, plays(&sp)), (RADIO.to_string(), 1));
        // once: nothing starts it again
        for (s, m) in [(95, SEVEN + 1), (150, SEVEN + 2), (4000, 8 * 60)] {
            assert_eq!(auto.tick(&sp, &store, &r, m, at(s)).unwrap(), None);
        }
        assert_eq!(plays(&sp), 1);
    }

    #[test]
    fn a_rule_with_an_empty_profile_still_starts_its_music() {
        let (sp, store) = rig();
        store.save_profile("loud", &vec![(Setting::Volume, crate::domain::Value::Level(80))]).unwrap();
        let mut auto = Auto::default();
        let said = auto.tick(&sp, &store, &rules(&["any 07:00-09:00 loud +play \"Morning radio\" +volume 15"]), SEVEN, at(0)).unwrap().unwrap();
        assert!(said.contains("'loud' holds nothing that is used any more") && said.contains("Started Morning radio"), "{said}");
        assert_eq!(plays(&sp), 1);
    }

    #[test]
    fn a_speaker_that_is_back_too_late_gets_no_music_that_day() {
        let (sp, store) = rig();
        let (mut auto, r) = (Auto::default(), rules(&[LINE]));
        auto.tick(&sp, &store, &r, SEVEN - 1, at(0)).unwrap();
        sp.fail_reads(true);
        assert!(auto.tick(&sp, &store, &r, SEVEN, at(30)).is_err());
        sp.fail_reads(false);
        // six minutes after the start: the rule switches, but the radio is not started
        auto.tick(&sp, &store, &r, SEVEN + 6, at(6 * 60 + 30)).unwrap();
        assert_eq!((plays(&sp), sp.state().volume), (0, 33));
        // and a loop that was away for hours is not on time either
        let (sp, store) = rig();
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &r, 5 * 60, at(0)).unwrap();
        auto.tick(&sp, &store, &rules(&["any 07:00-12:00 +play \"Morning radio\""]), 10 * 60, at(5 * 3600)).unwrap();
        assert_eq!(plays(&sp), 0);
    }

    #[test]
    fn a_speaker_that_was_silent_for_hours_and_is_back_in_time_starts_the_music() {
        let (sp, store) = rig();
        let (mut auto, r) = (Auto::default(), rules(&[LINE]));
        auto.tick(&sp, &store, &r, 5 * 60, at(0)).unwrap();
        sp.fail_reads(true);
        for m in 1..=122u16 {
            assert!(auto.tick(&sp, &store, &r, 5 * 60 + m, at(u64::from(m) * 60)).is_err());
        }
        sp.fail_reads(false);
        assert!(auto.tick(&sp, &store, &r, SEVEN + 3, at(123 * 60)).unwrap().unwrap().contains("Started Morning radio"));
        assert_eq!(plays(&sp), 1);
    }

    #[test]
    fn a_computer_that_slept_through_the_start_makes_no_noise_when_it_wakes() {
        for (before, slept) in [(5 * 60, 123), (SEVEN - 1, 4)] {
            let (sp, store) = rig();
            let (mut auto, r) = (Auto::default(), rules(&[LINE]));
            auto.tick(&sp, &store, &r, before, at(0)).unwrap();
            for later in 0..3u16 {
                auto.tick(&sp, &store, &r, SEVEN + 3 + later, at(60 * (slept + u64::from(later)))).unwrap();
            }
            assert_eq!(plays(&sp), 0, "asleep for {slept} minutes");
        }
        // the first look after waking finds a speaker that does not answer yet
        let (sp, store) = rig();
        let (mut auto, r) = (Auto::default(), rules(&[LINE]));
        auto.tick(&sp, &store, &r, 5 * 60, at(0)).unwrap();
        sp.fail_reads(true);
        assert!(auto.tick(&sp, &store, &r, SEVEN + 2, at(122 * 60)).is_err());
        sp.fail_reads(false);
        auto.tick(&sp, &store, &r, SEVEN + 3, at(123 * 60)).unwrap();
        assert_eq!(plays(&sp), 0);
    }

    #[test]
    fn switching_the_rules_off_and_on_just_after_the_start_makes_no_noise() {
        let (sp, store) = rig();
        let (mut auto, r) = (Auto::default(), rules(&[LINE]));
        auto.tick(&sp, &store, &r, SEVEN - 1, at(0)).unwrap();
        auto.stand_down(&sp, &store, at(30));
        auto.tick(&sp, &store, &r, SEVEN + 1, at(90)).unwrap();
        assert_eq!(plays(&sp), 0);
    }

    #[test]
    fn a_start_that_waited_for_its_note_is_made_when_the_note_can_be_kept_again() {
        let (sp, store) = rig();
        let (mut auto, r) = (Auto::default(), rules(&[LINE]));
        auto.tick(&sp, &store, &r, SEVEN - 1, at(0)).unwrap();
        store.fail_note_saves.store(true, Ordering::SeqCst);
        assert!(auto.tick(&sp, &store, &r, SEVEN, at(60)).unwrap().unwrap().contains("nothing was changed"));
        // the same trouble at the next look is an error, so the loop says it once
        assert!(auto.tick(&sp, &store, &r, SEVEN, at(62)).is_err());
        assert_eq!(plays(&sp), 0);
        store.fail_note_saves.store(false, Ordering::SeqCst);
        assert!(auto.tick(&sp, &store, &r, SEVEN, at(64)).unwrap().unwrap().contains("Started Morning radio"));
        assert_eq!(plays(&sp), 1);
        assert_eq!(auto.tick(&sp, &store, &r, SEVEN, at(66)).unwrap(), None, "and only once");
        // a note that stays unkept for longer than five minutes gives no music that day
        let (sp, store) = rig();
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &r, SEVEN - 1, at(0)).unwrap();
        store.fail_note_saves.store(true, Ordering::SeqCst);
        assert!(auto.tick(&sp, &store, &r, SEVEN, at(60)).unwrap().is_some());
        store.fail_note_saves.store(false, Ordering::SeqCst);
        assert_eq!(auto.tick(&sp, &store, &r, SEVEN + 6, at(60 + 360)).unwrap(), None);
        assert_eq!(plays(&sp), 0);
    }

    /// Two looks of a loop, one before the start and one after it: does the music start?
    fn starts_between(first: &[&str], second: &[&str], (m1, s1): (u16, u64), (m2, s2): (u16, u64)) -> bool {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(first), m1, at(s1)).unwrap();
        auto.tick(&sp, &store, &rules(second), m2, at(s2)).unwrap();
        plays(&sp) == 1
    }

    #[test]
    fn a_look_that_took_two_minutes_still_starts_the_rule_and_a_changed_rule_does_not() {
        let late = ((SEVEN - 1, 0), (SEVEN + 1, 120));
        assert!(starts_between(&[LINE], &[LINE], late.0, late.1), "the same rule, seen before and after");
        // added, switched on or edited since the look before: its start has passed, and nothing starts
        assert!(!starts_between(&[], &[LINE], late.0, late.1), "added");
        assert!(!starts_between(&["any 07:00-09:00 +play \"Morning radio\" +volume 15 +off"], &[LINE], late.0, late.1), "switched on");
        assert!(!starts_between(&["any 07:00-09:00 +play \"Morning radio\" +volume 20"], &[LINE], late.0, late.1), "edited");
        assert!(!starts_between(&["any 06:00-09:00 +play \"Morning radio\" +volume 15"], &[LINE], late.0, late.1), "window edited");
        // a gap of three minutes between two looks is a computer that was awake
        assert!(starts_between(&[LINE], &[LINE], (SEVEN - 1, 0), (SEVEN + 2, 180)));
        // a rule added with the current minute as its start still starts
        assert!(starts_between(&[], &[LINE], (SEVEN - 1, 0), (SEVEN, 60)));
    }

    #[test]
    fn a_wall_clock_that_jumps_starts_nothing() {
        // two hours forward on the wall (time zone, set by hand) with a minute of real time gone
        assert!(!starts_between(&[LINE], &[LINE], (5 * 60, 0), (SEVEN + 3, 60)));
        // spring: 01:59 is followed by 03:00 and the start at 02:30 does not exist: nothing starts
        let spring = ["any 02:30-04:00 +play \"Morning radio\""];
        assert!(!starts_between(&spring, &spring, (119, 0), (180, 2)));
        // the clock set back is no start either
        assert!(!starts_between(&[LINE], &[LINE], (SEVEN + 30, 0), (SEVEN + 1, 60)));
    }

    #[test]
    fn a_clock_that_goes_back_does_not_start_the_music_again() {
        // autumn: 02:59 is followed by 02:00, and the rule began at 02:30 the first time round
        let (sp, store) = rig();
        let (mut auto, r) = (Auto::default(), rules(&["any 02:30-04:00 +play \"Morning radio\""]));
        auto.tick(&sp, &store, &r, 149, at(0)).unwrap();
        auto.tick(&sp, &store, &r, 150, at(60)).unwrap();
        assert_eq!(plays(&sp), 1);
        auto.tick(&sp, &store, &r, 179, at(1800)).unwrap();
        auto.tick(&sp, &store, &r, 120, at(1802)).unwrap();
        auto.tick(&sp, &store, &r, 150, at(1802 + 1800)).unwrap();
        assert_eq!(plays(&sp), 1);
    }

    #[test]
    fn music_only_whose_note_cannot_be_kept_does_not_play() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        let r = rules(&["any 07:00-09:00 +play \"Morning radio\""]);
        auto.tick(&sp, &store, &r, SEVEN - 1, at(0)).unwrap();
        store.fail_note_saves.store(true, Ordering::SeqCst);
        auto.tick(&sp, &store, &r, SEVEN, at(60)).unwrap();
        assert_eq!(plays(&sp), 0);
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_room_that_plays_is_left_alone_and_the_answer_says_so() {
        for np in [
            NowPlaying { state: Play::Playing, ..Default::default() }.with_source(Source::Spotify),
            NowPlaying { state: Play::Busy, ..Default::default() },
            NowPlaying { state: Play::Stopped, ..Default::default() }.with_source(Source::Following("RINCON_KITCHEN".into())),
        ] {
            let (sp, store) = rig();
            sp.set_now(np);
            let mut auto = Auto::default();
            let said = auto.tick(&sp, &store, &rules(&[LINE]), SEVEN, at(0)).unwrap().unwrap();
            assert!(said.contains("already playing") && said.contains("Morning radio") && !said.contains("Nothing was changed"), "{said}");
            assert!(sp.actions().is_empty() && sp.state().volume == 33 && sp.media().unwrap().uri != RADIO);
            assert_eq!(store.note_count(), 0);
            // and when the rule ends, it pauses nothing: the music was never ours
            assert_eq!(auto.tick(&sp, &store, &rules(&[LINE]), 9 * 60, at(100)).unwrap(), None);
            assert_eq!(auto.tick(&sp, &store, &rules(&[LINE]), 9 * 60, at(100) + GRACE).unwrap(), None);
            assert_eq!(pauses(&sp), 0);
        }
    }

    #[test]
    fn a_room_that_is_paused_is_free() {
        let (sp, store) = rig();
        sp.set_now(NowPlaying { state: Play::Paused, ..Default::default() }.with_source(Source::Spotify));
        started(&sp, &store, LINE);
        assert_eq!(sp.media().unwrap().uri, RADIO);
    }

    #[test]
    fn the_volume_never_goes_above_a_ceiling() {
        // the room's own ceiling
        let (sp, store) = rig();
        let me = sp.player().clone();
        store.save_ceilings(&crate::domain::ceiling::with(&[], &me.uuid, &me.room, Some(10))).unwrap();
        let said = Auto::default().tick(&sp, &store, &rules(&[LINE]), SEVEN, at(0)).unwrap().unwrap();
        assert_eq!(sp.state().volume, 10);
        assert!(said.contains("at volume 10"), "{said}");
        // the rule's own ceiling
        let (sp, store) = rig();
        Auto::default().tick(&sp, &store, &rules(&["any 07:00-09:00 +play \"Morning radio\" +volume 50 +ceiling 20"]), SEVEN, at(0)).unwrap();
        assert_eq!(sp.state().volume, 20);
        // a volume above the one the room has is raised only up to a ceiling, and a lower one is not raised
        let (sp, store) = rig();
        sp.edit(|s| s.volume = 5);
        Auto::default().tick(&sp, &store, &rules(&["any 07:00-09:00 +play \"Morning radio\" +volume 30 +ceiling 20"]), SEVEN, at(0)).unwrap();
        assert_eq!(sp.state().volume, 20);
    }

    #[test]
    fn without_a_volume_the_volume_is_left_alone() {
        let (sp, store) = rig();
        let said = Auto::default().tick(&sp, &store, &rules(&["any 07:00-09:00 +play morning radio"]), SEVEN, at(0)).unwrap().unwrap();
        assert!(said.starts_with("Started Morning radio") && !said.contains("at volume"), "{said}");
        assert!(!sp.writes().contains(&Setting::Volume));
        assert_eq!(sp.state().volume, 33);
    }

    #[test]
    fn a_favourite_that_is_missing_or_would_replace_the_queue_starts_nothing() {
        for (line, expect) in [
            ("any 07:00-09:00 +play \"Evening jazz\" +volume 15", "no favourite called Evening jazz"),
            ("any 07:00-09:00 +play Focus +volume 15", "playlist or an album"),
        ] {
            let (sp, store) = rig();
            let said = Auto::default().tick(&sp, &store, &rules(&[line]), SEVEN, at(0)).unwrap().unwrap();
            assert!(said.contains(expect), "{said}");
            assert!(sp.actions().is_empty() && sp.media().unwrap().uri != RADIO && sp.state().volume == 33, "{line}");
            assert_eq!(store.note_count(), 0);
        }
        let (sp, store) = rig();
        sp.refuse_library(true);
        let said = Auto::default().tick(&sp, &store, &rules(&[LINE]), SEVEN, at(0)).unwrap().unwrap();
        assert!(said.contains("Couldn't read the favourites"), "{said}");
        assert!(sp.actions().is_empty() && sp.state().volume == 33);
    }

    #[test]
    fn a_favourite_the_speaker_refuses_is_said_and_the_volume_still_goes_back() {
        let (sp, store) = rig();
        sp.refuse_queue(true);
        let mut auto = Auto::default();
        let r = rules(&[LINE]);
        let said = auto.tick(&sp, &store, &r, SEVEN, at(0)).unwrap().unwrap();
        assert!(said.contains("would not start"), "{said}");
        assert_eq!(digest_in_note(&store, &sp), None, "nothing of ours plays, so the note keeps no music");
        assert_eq!(sp.state().volume, 15);
        assert_eq!(auto.tick(&sp, &store, &r, 9 * 60, at(10)).unwrap(), None);
        auto.tick(&sp, &store, &r, 9 * 60, at(10) + GRACE).unwrap();
        assert_eq!((sp.state().volume, pauses(&sp)), (33, 0));
    }

    #[test]
    fn the_end_pauses_only_music_that_is_still_the_one_it_started() {
        // someone chose another station
        let (sp, store) = rig();
        let mut auto = started(&sp, &store, LINE);
        playing(&sp, "x-sonosapi-stream:s999?sid=254");
        let r = rules(&[LINE]);
        auto.tick(&sp, &store, &r, 9 * 60, at(10)).unwrap();
        let said = auto.tick(&sp, &store, &r, 9 * 60, at(10) + GRACE).unwrap().unwrap();
        assert!(said.contains("left alone") && said.contains("volume stays"), "{said}");
        assert_eq!((pauses(&sp), sp.state().volume), (0, 15), "never louder under music that is not ours");
        assert_eq!(store.note_count(), 0);
        // someone paused it
        let (sp, store) = rig();
        let mut auto = started(&sp, &store, LINE);
        sp.pause().unwrap();
        auto.tick(&sp, &store, &r, 9 * 60, at(10)).unwrap();
        auto.tick(&sp, &store, &r, 9 * 60, at(10) + GRACE).unwrap();
        assert_eq!(pauses(&sp), 1, "only their own press");
        assert_eq!(sp.state().volume, 33);
    }

    #[test]
    fn every_way_out_pauses_its_own_music_and_puts_the_volume_back() {
        type Out = Box<dyn Fn(&mut Auto, &FakeSpeaker, &MemStore)>;
        // the volume comes back with the end of the rules; another rule that takes over keeps the sound until it ends too
        let way: [(&str, i64, Out); 4] = [
            ("the rule is taken out", 33, Box::new(|a, sp, st| { a.tick(sp, st, &[], 8 * 60, at(100)).unwrap().unwrap(); })),
            ("the switch is turned off", 33, Box::new(|a, sp, st| { a.stand_down(sp, st, at(100)).unwrap(); })),
            ("the loop is stopped", 33, Box::new(|a, sp, st| { a.finish(sp, st).unwrap(); })),
            ("another rule takes over", 15, Box::new(|a, sp, st| { a.tick(sp, st, &rules(&["any 07:30-09:00 +ceiling 80", LINE]), SEVEN + 30, at(100)).unwrap(); })),
        ];
        for (name, volume, out) in way {
            let (sp, store) = rig();
            let mut auto = started(&sp, &store, LINE);
            out(&mut auto, &sp, &store);
            assert_eq!((pauses(&sp), sp.state().volume), (1, volume), "{name}");
        }
    }

    #[test]
    fn a_new_rule_that_takes_charge_pauses_the_old_ones_music_first() {
        let (sp, store) = rig();
        let mut auto = started(&sp, &store, LINE);
        let two = rules(&["any 08:00-09:00 +light on", LINE]);
        auto.tick(&sp, &store, &two, 8 * 60, at(100)).unwrap();
        assert_eq!(pauses(&sp), 1);
        assert_eq!(digest_in_note(&store, &sp), None);
    }

    #[test]
    fn ctrl_c_and_a_panic_pause_the_music_too() {
        for panic in [false, true] {
            let (sp, store) = rig();
            store.save_auto(&AutoFile { on: true, rules: rules(&[LINE]), unread: vec![] }).unwrap();
            let (wall, clock, stop) = (FixedWall::at(SEVEN), FakeClock::default(), AtomicBool::new(false));
            let env = Env { sp: &sp, store: &store, wall: &wall, clock: &clock, stop: &stop, tick: Duration::from_millis(1), gated: false, window: false, switched: None, lease: None };
            let res = run(&env, &mut FakeWake::default(), &mut |m| {
                if m.text().starts_with("Started Morning radio") {
                    assert_eq!(sp.now_playing().unwrap().state, Play::Playing);
                    if panic {
                        panic!("a bug in the code that says things");
                    }
                    stop.store(true, Ordering::SeqCst);
                }
            });
            assert_eq!(res.is_err(), panic);
            assert_eq!((pauses(&sp), sp.state().volume, store.note_count()), (1, 33, 0), "panic: {panic}");
        }
    }

    #[test]
    fn a_pause_that_fails_is_tried_again_and_then_left_to_recover_without_raising_the_volume() {
        let (sp, store) = rig();
        let mut auto = started(&sp, &store, LINE);
        let r = rules(&[LINE]);
        sp.cut_buttons(true);
        auto.tick(&sp, &store, &r, 9 * 60, at(10)).unwrap();
        let said = auto.tick(&sp, &store, &r, 9 * 60, at(10) + GRACE).unwrap().unwrap();
        assert!(said.contains("could not be paused"), "{said}");
        assert_eq!(sp.state().volume, 15, "the volume stays down while the music plays");
        assert!(auto.switched());
        // the final try can't either: the note keeps it
        let said = auto.finish(&sp, &store).unwrap();
        assert!(said.contains("still playing") && said.contains("sonostune recover") && said.contains("volume stays"), "{said}");
        assert_eq!(sp.state().volume, 15, "the volume is not raised under music that keeps playing");
        assert_eq!(digest_in_note(&store, &sp), Some(music_digest(RADIO)));
        // the next start: the speaker is back and the music is still ours
        sp.cut_buttons(false);
        let Recovery::Done(Some(said)) = recover::recover_locked(&sp, &store) else { panic!("there is a note") };
        assert!(said.contains("pausing the music"), "{said}");
        assert_eq!((pauses(&sp), sp.state().volume, store.note_count()), (1, 33, 0));
    }

    #[test]
    fn a_loop_that_was_killed_leaves_a_note_and_recover_pauses_only_what_is_still_ours() {
        let (sp, store) = rig();
        let auto = started(&sp, &store, LINE);
        drop(auto); // killed: nothing runs
        assert_eq!(pauses(&sp), 0);
        let Recovery::Done(Some(said)) = recover::recover_locked(&sp, &store) else { panic!("there is a note") };
        assert!(said.contains("pausing the music") && said.contains("volume"), "{said}");
        assert_eq!((pauses(&sp), sp.state().volume, store.note_count()), (1, 33, 0));
        // someone changed the station before the next start: left alone, and said
        let (sp, store) = rig();
        drop(started(&sp, &store, LINE));
        playing(&sp, "x-sonosapi-stream:s999?sid=254");
        let Recovery::Done(Some(said)) = recover::recover_locked(&sp, &store) else { panic!("there is a note") };
        assert!(said.contains("changed since") && said.contains("volume stays"), "{said}");
        assert_eq!((pauses(&sp), sp.state().volume), (0, 15), "the volume stays down under music that is not ours");
        // someone paused it: nothing is sent
        let (sp, store) = rig();
        drop(started(&sp, &store, LINE));
        sp.pause().unwrap();
        recover::recover_locked(&sp, &store);
        assert_eq!(pauses(&sp), 1, "only their own press");
    }

    #[test]
    fn a_rule_that_loses_the_race_for_a_group_starts_no_music() {
        let (sp, store) = rig();
        // the room named in the rule can't be found: the group fails, and so does the rule
        let r = rules(&["any 07:00-09:00 +lead Nowhere +play \"Morning radio\""]);
        let _ = Auto::default().tick(&sp, &store, &r, SEVEN, at(0));
        assert!(sp.media().unwrap().uri != RADIO && !sp.actions().contains(&"play".to_string()));
    }

    #[test]
    fn the_phone_leaves_these_rules_to_the_window() {
        assert!(!crate::domain::clock::is_clock(&rules(&["any 07:00-09:00 Late +play Radio"])[0]));
    }
    #[test]
    fn the_window_form_and_the_command_line_write_the_same_rule() {
        use crate::app::auto::{add, add_rule_from_form_with_music, Choice, Music, Switches};
        use crate::domain::auto::Trigger;
        let store = MemStore::default();
        add_rule_from_form_with_music(&store, Trigger::Any, "07:00", "09:00", Choice::Lead("Kitchen, Bathroom"), false, Switches::default(), Music { favourite: " Morning radio ", volume: "15", ..Default::default() }).unwrap();
        assert!(add(&store, &["any", "07:00-09:00", "+lead", "Kitchen, Bathroom", "+play", "Morning radio", "+volume", "15"]).is_err(), "the same rule twice");
        // music alone is a rule, and a volume without music is told
        add_rule_from_form_with_music(&store, Trigger::Any, "10:00", "11:00", Choice::Nothing, false, Switches::default(), Music { favourite: "Jazz", volume: "", ..Default::default() }).unwrap();
        assert!(add_rule_from_form_with_music(&store, Trigger::Any, "10:00", "11:00", Choice::Nothing, false, Switches::default(), Music { favourite: "", volume: "15", ..Default::default() }).is_err());
        assert!(add_rule_from_form_with_music(&store, Trigger::Tv, "10:00", "11:00", Choice::Nothing, false, Switches::default(), Music { favourite: "Jazz", volume: "", ..Default::default() }).is_err());
        assert_eq!(store.load_auto().unwrap().rules.len(), 2);
    }

    #[test]
    fn the_window_form_writes_a_ceiling_the_same_way_the_command_line_does() {
        use crate::app::auto::{add, add_rule_from_form_with_music, Choice, Music, Switches};
        use crate::domain::auto::Trigger;
        let store = MemStore::default();
        // a ceiling alone is a rule
        let said = add_rule_from_form_with_music(&store, Trigger::Any, "22:00", "07:00", Choice::Nothing, false, Switches::default(), Music { ceiling: " 30 ", ..Default::default() }).unwrap();
        assert!(said.contains("30"), "{said}");
        assert!(add(&store, &["any", "22:00-07:00", "+ceiling", "30"]).is_err(), "the same rule as the command line writes");
        // with a light, a favourite and a volume the line still reads back whole
        add_rule_from_form_with_music(&store, Trigger::Any, "07:00", "09:00", Choice::Nothing, false, Switches { light: Some(false), lock: None }, Music { favourite: "Radio", volume: "20", ceiling: "40", ..Default::default() }).unwrap();
        let rules = store.load_auto().unwrap().rules;
        assert_eq!(rules.len(), 2);
        assert_eq!(rules[0].ceiling, Some(30));
        assert_eq!((rules[1].ceiling, rules[1].light), (Some(40), Some(false)));
        assert!(rules[1].play.is_some());
        // a ceiling on a rule that groups rooms is allowed (the light and the lock are not)
        add_rule_from_form_with_music(&store, Trigger::Music, "", "", Choice::Join("Den"), false, Switches::default(), Music { ceiling: "35", ..Default::default() }).unwrap();
        assert_eq!(store.load_auto().unwrap().rules[2].ceiling, Some(35));
        // nothing is added for a number that is not 1 to 100: the rule says what to type
        for bad in ["0", "101", "loud", "off", "-5", "3.5"] {
            let e = add_rule_from_form_with_music(&store, Trigger::Any, "10:00", "11:00", Choice::Nothing, false, Switches::default(), Music { ceiling: bad, ..Default::default() }).unwrap_err().to_string();
            assert!(e.contains("+ceiling") && e.contains("1 to 100"), "{bad}: {e}");
        }
        assert_eq!(store.load_auto().unwrap().rules.len(), 3);
    }

    /// An error names only what the form has: with nothing under "More options" (a speaker with a fixed volume and the switch off) the two
    /// mistakes that used to send the person there no longer do, in both languages.
    #[test]
    fn a_rule_mistake_points_to_more_options_only_when_the_form_has_the_row() {
        use crate::app::auto::{add_rule_from_form_with_music, Choice, Music, Switches};
        use crate::domain::auto::Trigger;
        use crate::i18n::msg;
        let store = MemStore::default();
        for language in ["en", "nl"] {
            crate::i18n::tests::in_language(language, || {
                let more = msg!("window-auto-more");
                for (no_options, there) in [(false, true), (true, false)] {
                    let music = Music { no_options, ..Default::default() };
                    let profile = add_rule_from_form_with_music(&store, Trigger::Any, "", "", Choice::Profile(" "), false, Switches::default(), music).unwrap_err().to_string();
                    let keep = add_rule_from_form_with_music(&store, Trigger::Any, "", "", Choice::Nothing, false, Switches::default(), music).unwrap_err().to_string();
                    for said in [&profile, &keep] {
                        assert_eq!(said.contains(&more), there, "{language} no options {no_options}: {said}");
                        assert!(!said.is_empty());
                    }
                    // the advice that is left is still there: pick a profile, and the TV box for the second
                    assert!(keep.contains(&msg!("window-auto-regroup")), "{language}: {keep}");
                }
            });
        }
        assert!(store.load_auto().unwrap().rules.is_empty());
    }

    #[test]
    fn what_a_rule_starts_speaks_the_language() {
        crate::i18n::tests::in_language("xx", || {
            let marked = |s: &str| s.starts_with("xx: ");
            let (sp, store) = rig();
            sp.set_now(NowPlaying { state: Play::Playing, ..Default::default() });
            let said = Auto::default().tick(&sp, &store, &rules(&[LINE]), SEVEN, at(0)).unwrap().unwrap();
            assert!(marked(&said), "{said}");
            for (line, setup) in [(LINE, 0), ("any 07:00-09:00 +play Nothing", 1), ("any 07:00-09:00 +play Focus", 1), (LINE, 2)] {
                let (sp, store) = rig();
                if setup == 2 {
                    sp.refuse_queue(true);
                }
                let said = Auto::default().tick(&sp, &store, &rules(&[line]), SEVEN, at(0)).unwrap().unwrap();
                assert!(marked(&said), "{said}");
            }
            let (sp, store) = rig();
            let mut auto = started(&sp, &store, LINE);
            sp.cut_buttons(true);
            auto.tick(&sp, &store, &rules(&[LINE]), 9 * 60, at(10)).unwrap();
            let said = auto.tick(&sp, &store, &rules(&[LINE]), 9 * 60, at(10) + GRACE).unwrap().unwrap();
            assert!(marked(&said), "{said}");
            sp.cut_buttons(false);
            let said = auto.tick(&sp, &store, &rules(&[LINE]), 9 * 60, at(30) + GRACE).unwrap().unwrap();
            assert!(marked(&said), "{said}");
        });
    }
    #[test]
    fn the_volume_is_read_again_after_the_profile_has_changed_it() {
        let (sp, store) = rig();
        sp.edit(|s| s.volume = 15);
        store.save_profile("loud", &vec![(Setting::Volume, crate::domain::Value::Level(20))]).unwrap();
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["any 07:00-09:00 loud +play \"Morning radio\" +volume 15"]), SEVEN, at(0)).unwrap().unwrap();
        assert_eq!(sp.state().volume, 15, "the profile wrote 20, the rule's own volume wins");
        assert_eq!(sp.media().unwrap().uri, RADIO);
        auto.finish(&sp, &store).unwrap();
        assert_eq!(sp.state().volume, 15, "and 15 is what was there before");
    }

    #[test]
    fn a_busy_room_after_a_group_does_not_claim_nothing_changed() {
        let (sp, store) = rig();
        sp.set_layout_rooms(vec![sp.player().clone(), crate::domain::Player { address: "192.0.2.5".into(), uuid: "RINCON_K".into(), room: "Kitchen".into() }]);
        sp.will_group_with(&["Kitchen"]);
        sp.set_now(NowPlaying { state: Play::Playing, ..Default::default() }.with_source(Source::Spotify));
        let said = Auto::default().tick(&sp, &store, &rules(&["any 07:00-09:00 +lead Kitchen +play \"Morning radio\""]), SEVEN, at(0)).unwrap().unwrap();
        assert!(said.contains("Grouped") && said.contains("already playing") && !said.contains("Nothing was changed"), "{said}");
    }
    #[test]
    fn music_waits_for_a_group_that_waits_for_another_rule_and_starts_once_when_it_is_made() {
        use crate::app::ports::Store;
        let (sp, store) = rig();
        sp.set_layout_rooms(vec![sp.player().clone(), crate::domain::Player { address: "192.0.2.5".into(), uuid: "RINCON_K".into(), room: "Kitchen".into() }]);
        sp.will_group_with(&["Kitchen"]);
        let r = rules(&["any 07:00-09:00 +lead Kitchen +play \"Morning radio\""]);
        let busy = store.lock_raw("grouping").unwrap().got().unwrap();
        let mut auto = Auto::default();
        // the minute the rule begins, and the next: another rule is moving rooms
        let said = auto.tick(&sp, &store, &r, SEVEN, at(0)).unwrap().unwrap();
        assert!(said.contains("tries again"), "{said}");
        assert_eq!(auto.tick(&sp, &store, &r, SEVEN + 1, at(60)).unwrap(), None);
        assert_ne!(sp.media().unwrap().uri, RADIO, "no music while no group");
        assert!(sp.changes().is_empty() && pauses(&sp) == 0);
        // the lock is free: the group is made, and the music starts, once
        drop(busy);
        let said = auto.tick(&sp, &store, &r, SEVEN + 2, at(120)).unwrap().unwrap();
        assert!(said.contains("Grouped") && said.contains("Started Morning radio"), "{said}");
        assert_eq!(sp.media().unwrap().uri, RADIO);
        let plays = sp.actions().iter().filter(|a| *a == "play").count();
        assert_eq!(auto.tick(&sp, &store, &r, SEVEN + 3, at(180)).unwrap(), None);
        assert_eq!(sp.actions().iter().filter(|a| *a == "play").count(), plays, "started once");
        assert_eq!(pauses(&sp), 0, "nothing is paused while the rule is on");
        // and the end of the rule pauses it, as always
        auto.tick(&sp, &store, &r, 9 * 60, at(200)).unwrap();
        auto.tick(&sp, &store, &r, 9 * 60, at(200) + GRACE).unwrap();
        assert_eq!(pauses(&sp), 1);
    }

    #[test]
    fn a_start_that_waited_for_the_group_runs_within_five_minutes_of_the_rule_and_not_after() {
        use crate::app::ports::Store;
        for (late, music) in [(5u16, true), (6, false)] {
            let (sp, store) = rig();
            sp.set_layout_rooms(vec![sp.player().clone(), crate::domain::Player { address: "192.0.2.5".into(), uuid: "RINCON_K".into(), room: "Kitchen".into() }]);
            sp.will_group_with(&["Kitchen"]);
            let r = rules(&["any 07:00-09:00 +lead Kitchen +play \"Morning radio\""]);
            let busy = store.lock_raw("grouping").unwrap().got().unwrap();
            let mut auto = Auto::default();
            auto.tick(&sp, &store, &r, SEVEN, at(0)).unwrap();
            auto.tick(&sp, &store, &r, SEVEN + late - 1, at(10)).unwrap();
            drop(busy);
            let said = auto.tick(&sp, &store, &r, SEVEN + late, at(20)).unwrap().unwrap();
            assert!(said.contains("Grouped"), "{said}");
            assert_eq!(sp.media().unwrap().uri == RADIO, music, "{late} minutes after the start: {said}");
            assert_eq!(pauses(&sp), 0);
        }
    }

    #[test]
    fn a_switch_that_fails_after_a_busy_start_drops_the_deferred_music() {
        use crate::app::ports::Store;
        let (sp, store) = rig();
        // there is no room called Nowhere: the group can't be made once the lock is free
        let r = rules(&["any 07:00-09:00 +lead Nowhere +play \"Morning radio\""]);
        let busy = store.lock_raw("grouping").unwrap().got().unwrap();
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &r, SEVEN, at(0)).unwrap();
        drop(busy);
        assert!(auto.tick(&sp, &store, &r, SEVEN + 1, at(10)).is_err());
        assert_ne!(sp.media().unwrap().uri, RADIO, "no group, no music");
        auto.tick(&sp, &store, &r, SEVEN + 2, at(20)).ok();
        assert_ne!(sp.media().unwrap().uri, RADIO, "and it is not started later");
        assert_eq!(pauses(&sp), 0);
    }

    #[test]
    fn a_start_that_waited_for_the_group_is_forgotten_when_the_rule_is_over() {
        use crate::app::ports::Store;
        let (sp, store) = rig();
        sp.set_layout_rooms(vec![sp.player().clone(), crate::domain::Player { address: "192.0.2.5".into(), uuid: "RINCON_K".into(), room: "Kitchen".into() }]);
        sp.will_group_with(&["Kitchen"]);
        let r = rules(&["any 07:00-09:00 +lead Kitchen +play \"Morning radio\""]);
        let busy = store.lock_raw("grouping").unwrap().got().unwrap();
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &r, SEVEN, at(0)).unwrap();
        // the window passes while the lock is held, and the lock is free after it: no music outside the rule's time
        auto.tick(&sp, &store, &r, 9 * 60 + 5, at(10_000)).unwrap();
        drop(busy);
        auto.tick(&sp, &store, &r, 9 * 60 + 6, at(10_100)).unwrap();
        assert_ne!(sp.media().unwrap().uri, RADIO);
        assert_eq!(pauses(&sp), 0);
    }

    #[test]
    fn a_panic_with_a_pause_that_fails_leaves_the_volume_down_and_recover_puts_it_back() {
        let (sp, store) = rig();
        store.save_auto(&AutoFile { on: true, rules: rules(&[LINE]), unread: vec![] }).unwrap();
        let (wall, clock, stop) = (FixedWall::at(SEVEN), FakeClock::default(), AtomicBool::new(false));
        let env = Env { sp: &sp, store: &store, wall: &wall, clock: &clock, stop: &stop, tick: Duration::from_millis(1), gated: false, window: false, switched: None, lease: None };
        let res = run(&env, &mut FakeWake::default(), &mut |m| {
            if m.text().starts_with("Started Morning radio") {
                sp.cut_buttons(true);
                panic!("a bug in the code that says things");
            }
        });
        assert!(res.is_err());
        assert_eq!((pauses(&sp), sp.state().volume), (0, 15), "no pause got through, so the volume stays down");
        assert_eq!(digest_in_note(&store, &sp), Some(music_digest(RADIO)));
        sp.cut_buttons(false);
        let Recovery::Done(Some(_)) = recover::recover_locked(&sp, &store) else { panic!("there is a note") };
        assert_eq!((pauses(&sp), sp.state().volume, store.note_count()), (1, 33, 0));
    }
}
