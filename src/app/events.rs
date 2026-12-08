//! `events`: one line for every change on a speaker, for scripts and status bars.
//!
//! Live updates tell us *that* something changed (see `live.rs`); this reads the
//! speaker the way `status` and `now` do and says *what*. We never look at the text of a
//! notice, so nothing the speaker puts in one (account details, service descriptors) can
//! reach the output. Only the fields below are kept: volume, mute, play state, track
//! (title, artist, album), source, the rooms it plays together with, and the TV audio format.
//! The address of what plays is not kept, because a stream address can carry an account key.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::live::{Clock, Watcher};
use super::playback;
use super::ports::Speaker;
use crate::domain::now::clean_text;
use crate::domain::{AudioFormat, Play, Source};
use crate::R;

/// One thing that changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Volume(i64),
    Muted(bool),
    State(Play),
    Track { title: String, artist: String, album: String },
    Source(Source),
    /// The other rooms this room plays together with, sorted. Empty: on its own now.
    Group(Vec<String>),
    /// The TV audio format. Only for a speaker with a TV input.
    Format(AudioFormat),
}

/// What we remember between two readings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    volume: i64,
    muted: bool,
    play: Play,
    title: String,
    artist: String,
    album: String,
    source: Source,
    group: Vec<String>,
    format: Option<AudioFormat>,
}

impl Seen {
    /// Read the speaker. A reading that fails halfway gives nothing: a half reading would look like a change.
    pub fn read(sp: &dyn Speaker, ours: Option<&str>) -> R<Seen> {
        let st = sp.read()?;
        let n = playback::now(sp, ours)?;
        let mut group: Vec<String> = st.grouped_with.iter().map(|r| clean_text(r)).collect();
        group.sort();
        Ok(Seen {
            volume: st.volume,
            muted: st.mute,
            play: n.state,
            title: n.title,
            artist: n.artist,
            album: n.album,
            source: n.source,
            group,
            // a speaker without a TV input has no format to tell
            format: st.caps.tv.then_some(st.format),
        })
    }

    /// Every kind, as it is now: what `--initial` says first. A format only for a speaker with a TV input.
    pub fn all(&self) -> Vec<Change> {
        let mut out = vec![
            Change::Group(self.group.clone()),
            Change::Source(self.source.clone()),
            Change::State(self.play),
            Change::Track { title: self.title.clone(), artist: self.artist.clone(), album: self.album.clone() },
            Change::Volume(self.volume),
            Change::Muted(self.muted),
        ];
        out.extend(self.format.map(Change::Format));
        out
    }

    /// What is different in `now`, in a fixed order.
    pub fn changes_to(&self, now: &Seen) -> Vec<Change> {
        let mut out = Vec::new();
        if self.group != now.group {
            out.push(Change::Group(now.group.clone()));
        }
        if self.source != now.source {
            out.push(Change::Source(now.source.clone()));
        }
        if self.play != now.play {
            out.push(Change::State(now.play));
        }
        if (&self.title, &self.artist, &self.album) != (&now.title, &now.artist, &now.album) {
            out.push(Change::Track { title: now.title.clone(), artist: now.artist.clone(), album: now.album.clone() });
        }
        if self.volume != now.volume {
            out.push(Change::Volume(now.volume));
        }
        if self.muted != now.muted {
            out.push(Change::Muted(now.muted));
        }
        if let Some(f) = now.format.filter(|f| self.format != Some(*f)) {
            out.push(Change::Format(f));
        }
        out
    }
}

/// How `run` goes.
#[derive(Clone, Copy)]
pub struct Plan {
    /// How long one wait for a notice lasts, so a stop is noticed within that.
    pub tick: Duration,
    /// How often to read while notices don't arrive (they may be blocked).
    pub fast: Duration,
    /// The least time between two readings, so a burst of notices is one reading, and a reading that
    /// failed is tried again after this long.
    pub gap: Duration,
    /// Say the current value of every kind first, each marked as initial.
    pub initial: bool,
}

/// Say every change until `stop` is set, then hang up on the speaker. `ours` is how the addresses of our own
/// file server start, so a file we play reads as a file. With `plan.initial`, the first thing said is the current
/// value of every kind (each marked as initial). `change` gets the change and whether it is initial, and
/// answers false when nobody reads the output any more (a closed pipe): that stops the run like `stop` does.
/// `said` gets a sentence about live updates not working, at most once per cause.
/// Fails only if the first reading does: a later reading that fails is tried again after `gap`, so a change
/// is never dropped for one bad answer.
pub fn run<C: Clock>(
    sp: &dyn Speaker,
    ours: Option<&str>,
    watcher: &mut Watcher<C>,
    stop: &AtomicBool,
    plan: Plan,
    change: &mut dyn FnMut(&Change, bool) -> bool,
    said: &mut dyn FnMut(String),
) -> R<()> {
    let mut seen = match Seen::read(sp, ours) {
        Ok(s) => s,
        Err(e) => {
            watcher.finish();
            return Err(e);
        }
    };
    if let Some(note) = watcher.take_note() {
        said(note);
    }
    if plan.initial && !seen.all().iter().all(|c| change(c, true)) {
        stop.store(true, Ordering::SeqCst);
    }
    let mut last = Instant::now();
    // a notice came, or a reading failed, and we have not read since
    let mut wanted = false;
    while !stop.load(Ordering::SeqCst) {
        wanted |= watcher.wait(plan.tick);
        if let Some(note) = watcher.take_note() {
            said(note);
        }
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let waited = last.elapsed();
        if (wanted && waited >= plan.gap) || waited >= watcher.interval(plan.fast) {
            last = Instant::now();
            match Seen::read(sp, ours) {
                Ok(now) => {
                    wanted = false;
                    let said_all = seen.changes_to(&now).iter().all(|c| change(c, false));
                    seen = now;
                    if !said_all {
                        stop.store(true, Ordering::SeqCst);
                    }
                }
                Err(_) => wanted = true,
            }
        }
    }
    watcher.finish();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeClock, FakeEvents, FakeSpeaker};
    use crate::domain::NowPlaying;
    use std::sync::{Arc, Mutex};

    const TICK: Duration = Duration::from_millis(5);
    const FAST: Duration = Duration::from_millis(20);
    const GAP: Duration = Duration::from_millis(10);
    const TIMING: Plan = Plan { tick: TICK, fast: FAST, gap: GAP, initial: false };

    fn playing(title: &str) -> NowPlaying {
        NowPlaying { title: title.into(), artist: "Band".into(), state: Play::Playing, ..Default::default() }.with_source(Source::Queue)
    }

    /// Run `events` against the speaker on a thread; `act` changes things and says when to stop. Returns what was said.
    fn session(sp: &Arc<FakeSpeaker>, events: &FakeEvents, act: impl FnOnce(&FakeSpeaker, &FakeEvents)) -> (Vec<Change>, Vec<String>) {
        let stop = Arc::new(AtomicBool::new(false));
        let (changes, notes) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(Vec::new())));
        let handle = {
            let (sp, events, stop, changes, notes) = (sp.clone(), events.clone(), stop.clone(), changes.clone(), notes.clone());
            std::thread::spawn(move || {
                let mut w = Watcher::start_with(Arc::new(events), FakeClock::default(), stop.clone());
                run(&sp, None, &mut w, &stop, TIMING, &mut |c, _| { changes.lock().unwrap().push(c.clone()); true }, &mut |n| notes.lock().unwrap().push(n)).unwrap();
            })
        };
        std::thread::sleep(Duration::from_millis(40));
        act(sp, events);
        std::thread::sleep(Duration::from_millis(150));
        stop.store(true, Ordering::SeqCst);
        handle.join().unwrap();
        let (c, n) = (changes.lock().unwrap().clone(), notes.lock().unwrap().clone());
        (c, n)
    }

    #[test]
    fn a_volume_change_after_a_notice_is_one_change() {
        let sp = Arc::new(FakeSpeaker::new());
        let events = FakeEvents::new(Duration::from_secs(600));
        let (changes, _) = session(&sp, &events, |sp, ev| {
            sp.edit(|s| s.volume = 41);
            ev.notify();
        });
        assert_eq!(changes, vec![Change::Volume(41)]);
    }

    #[test]
    fn each_kind_of_change_is_said_once_in_order() {
        let sp = Arc::new(FakeSpeaker::new());
        sp.set_now(playing("One"));
        sp.edit(|s| s.caps.tv = true);
        let events = FakeEvents::new(Duration::from_secs(600));
        let (changes, _) = session(&sp, &events, |sp, ev| {
            sp.edit(|s| {
                s.volume += 5;
                s.mute = !s.mute;
                s.format = AudioFormat(59);
                s.grouped_with = vec!["Kitchen".into(), "Den".into()];
            });
            sp.set_now(NowPlaying { title: "Two".into(), artist: "Band".into(), state: Play::Paused, ..Default::default() }.with_source(Source::Spotify));
            ev.notify();
        });
        let before = sp.state();
        assert_eq!(
            changes,
            vec![
                Change::Group(vec!["Den".into(), "Kitchen".into()]),
                Change::Source(Source::Spotify),
                Change::State(Play::Paused),
                Change::Track { title: "Two".into(), artist: "Band".into(), album: String::new() },
                Change::Volume(before.volume),
                Change::Muted(before.mute),
                Change::Format(AudioFormat(59)),
            ]
        );
    }

    #[test]
    fn a_notice_with_nothing_new_says_nothing_and_a_notice_never_reaches_the_output() {
        let sp = Arc::new(FakeSpeaker::new());
        let events = FakeEvents::new(Duration::from_secs(600));
        let (changes, notes) = session(&sp, &events, |_, ev| {
            ev.notify_with("<e:propertyset><Volume>99</Volume><Token>SECRET-TOKEN</Token><ServiceDescriptor>acct=7</ServiceDescriptor></e:propertyset>");
        });
        assert!(changes.is_empty(), "the speaker did not change: {changes:?}");
        assert!(format!("{changes:?}{notes:?}").find("SECRET").is_none());
    }

    #[test]
    fn the_notice_text_is_not_what_we_report() {
        // the notice claims volume 99; the speaker says 64: only the speaker counts
        let sp = Arc::new(FakeSpeaker::new());
        let events = FakeEvents::new(Duration::from_secs(600));
        let (changes, _) = session(&sp, &events, |sp, ev| {
            sp.edit(|s| s.volume = 64);
            ev.notify_with("<e:propertyset><Volume>99</Volume></e:propertyset>");
        });
        assert_eq!(changes, vec![Change::Volume(64)]);
    }

    #[test]
    fn without_live_updates_it_still_sees_changes_and_says_so_once() {
        let sp = Arc::new(FakeSpeaker::new());
        let events = FakeEvents::new(Duration::from_secs(600));
        events.refuse_subscribes(1);
        let (changes, notes) = session(&sp, &events, |sp, _| sp.edit(|s| s.mute = true));
        assert_eq!(changes, vec![Change::Muted(true)]);
        assert_eq!(notes.len(), 1, "{notes:?}");
    }

    #[test]
    fn a_speaker_without_a_tv_input_has_no_format_changes() {
        let sp = Arc::new(FakeSpeaker::new());
        sp.edit(|s| s.caps.tv = false);
        let events = FakeEvents::new(Duration::from_secs(600));
        let (changes, _) = session(&sp, &events, |sp, ev| {
            sp.edit(|s| s.format = AudioFormat(59));
            ev.notify();
        });
        assert!(changes.is_empty(), "{changes:?}");
    }

    #[test]
    fn a_reading_that_fails_after_a_notice_is_tried_again_without_another_notice() {
        let sp = Arc::new(FakeSpeaker::new());
        let events = FakeEvents::new(Duration::from_secs(600));
        let (changes, _) = session(&sp, &events, |sp, ev| {
            sp.edit(|s| s.volume = 7);
            sp.fail_reads(true);
            ev.notify();
            std::thread::sleep(Duration::from_millis(60));
            // no second notice: the change is still said once the speaker answers again
            sp.fail_reads(false);
        });
        assert_eq!(changes, vec![Change::Volume(7)], "said once, after the speaker answered again");
    }

    #[test]
    fn a_burst_of_notices_is_read_no_faster_than_the_gap() {
        let sp = Arc::new(FakeSpeaker::new());
        let events = FakeEvents::new(Duration::from_secs(600));
        let stop = Arc::new(AtomicBool::new(false));
        let gap = Duration::from_millis(100);
        let timing = Plan { tick: TICK, fast: Duration::from_secs(60), gap, initial: false };
        let reads = Arc::new(Mutex::new(Vec::<Instant>::new()));
        let handle = {
            let (sp, events, stop, reads) = (sp.clone(), events.clone(), stop.clone(), reads.clone());
            std::thread::spawn(move || {
                let mut w = Watcher::start_with(Arc::new(events), FakeClock::default(), stop.clone());
                // a change on every reading shows when it was read
                let mut n = 0;
                run(&sp, None, &mut w, &stop, timing, &mut |_, _| { reads.lock().unwrap().push(Instant::now()); true }, &mut |_| {}).unwrap();
                let _ = &mut n;
            })
        };
        std::thread::sleep(Duration::from_millis(30));
        for i in 0..40 {
            sp.edit(|s| s.volume = 10 + i);
            events.notify();
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(150));
        stop.store(true, Ordering::SeqCst);
        handle.join().unwrap();
        let reads = reads.lock().unwrap().clone();
        assert!(!reads.is_empty() && reads.len() <= 4, "40 notices in 200 ms are a few readings, got {}", reads.len());
        assert!(reads.windows(2).all(|w| w[1] - w[0] >= gap.mul_f32(0.9)), "readings closer than the gap");
        assert_eq!(sp.state().volume, 49);
    }

    #[test]
    fn with_initial_every_kind_is_said_first_marked_initial_and_then_the_changes() {
        let sp = Arc::new(FakeSpeaker::new());
        sp.set_now(playing("One"));
        sp.edit(|s| s.caps.tv = true);
        let events = FakeEvents::new(Duration::from_secs(600));
        let stop = Arc::new(AtomicBool::new(false));
        let said = Arc::new(Mutex::new(Vec::<(Change, bool)>::new()));
        let handle = {
            let (sp, events, stop, said) = (sp.clone(), events.clone(), stop.clone(), said.clone());
            std::thread::spawn(move || {
                let mut w = Watcher::start_with(Arc::new(events), FakeClock::default(), stop.clone());
                run(&sp, None, &mut w, &stop, Plan { initial: true, ..TIMING }, &mut |c, i| { said.lock().unwrap().push((c.clone(), i)); true }, &mut |_| {}).unwrap();
            })
        };
        std::thread::sleep(Duration::from_millis(40));
        sp.edit(|s| s.volume = 77);
        events.notify();
        std::thread::sleep(Duration::from_millis(100));
        stop.store(true, Ordering::SeqCst);
        handle.join().unwrap();
        let said = said.lock().unwrap().clone();
        let kinds: Vec<bool> = said.iter().map(|(_, i)| *i).collect();
        assert_eq!(kinds, vec![true, true, true, true, true, true, true, false], "{said:?}");
        assert!(matches!(said[0].0, Change::Group(_)) && matches!(said[6].0, Change::Format(_)));
        assert_eq!(said[7].0, Change::Volume(77));
    }

    #[test]
    fn without_initial_nothing_is_said_at_the_start_and_a_speaker_without_tv_has_no_initial_format() {
        let sp = FakeSpeaker::new();
        sp.edit(|s| s.caps.tv = false);
        let seen = Seen::read(&sp, None).unwrap();
        assert_eq!(seen.all().len(), 6);
        assert!(!seen.all().iter().any(|c| matches!(c, Change::Format(_))));
        let sp = Arc::new(sp);
        let events = FakeEvents::new(Duration::from_secs(600));
        let (changes, _) = session(&sp, &events, |_, _| {});
        assert!(changes.is_empty());
    }

    #[test]
    fn a_reader_that_went_away_ends_the_run_and_hangs_up() {
        let sp = Arc::new(FakeSpeaker::new());
        let events = FakeEvents::new(Duration::from_secs(600));
        let stop = AtomicBool::new(false);
        let mut w = Watcher::start(Arc::new(events.clone()), FakeClock::default());
        let mut calls = 0;
        // nobody reads the first line: the output is closed
        let sp2 = sp.clone();
        let handle = std::thread::scope(|s| {
            let h = s.spawn(|| run(&sp2, None, &mut w, &stop, Plan { initial: true, ..TIMING }, &mut |_, _| { calls += 1; false }, &mut |_| {}));
            h.join().unwrap()
        });
        assert!(handle.is_ok(), "a closed pipe is not an error");
        assert_eq!(calls, 1, "nothing is said after the first refusal");
        assert!(stop.load(Ordering::SeqCst));
        assert_eq!(events.shutdowns(), 1);
    }

    #[test]
    fn a_reader_that_goes_away_on_a_change_ends_the_run_too() {
        let sp = Arc::new(FakeSpeaker::new());
        let events = FakeEvents::new(Duration::from_secs(600));
        let stop = Arc::new(AtomicBool::new(false));
        let handle = {
            let (sp, events, stop) = (sp.clone(), events.clone(), stop.clone());
            std::thread::spawn(move || {
                let mut w = Watcher::start_with(Arc::new(events), FakeClock::default(), stop.clone());
                run(&sp, None, &mut w, &stop, TIMING, &mut |_, _| false, &mut |_| {})
            })
        };
        std::thread::sleep(Duration::from_millis(30));
        sp.edit(|s| s.volume = 5);
        events.notify();
        // it ends by itself, without the stop being set from outside
        let started = Instant::now();
        while !handle.is_finished() && started.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(handle.is_finished());
        assert!(handle.join().unwrap().is_ok());
        assert_eq!(events.shutdowns(), 1);
    }

    #[test]
    fn a_file_we_play_reads_as_a_file_when_the_prefix_is_known() {
        let sp = FakeSpeaker::new();
        sp.set_now(NowPlaying { uri: "http://192.168.1.9:8000/a.mp3".into(), state: Play::Playing, ..Default::default() }.with_source(Source::Stream));
        assert_eq!(Seen::read(&sp, Some("http://192.168.1.9:8000/")).unwrap().source, Source::File);
        assert_eq!(Seen::read(&sp, None).unwrap().source, Source::Stream);
    }

    #[test]
    fn stopping_hangs_up_on_the_speaker() {
        let sp = Arc::new(FakeSpeaker::new());
        let events = FakeEvents::new(Duration::from_secs(600));
        session(&sp, &events, |_, _| {});
        assert_eq!(events.shutdowns(), 1);
    }

    #[test]
    fn the_first_reading_failing_is_an_error_and_still_hangs_up() {
        let sp = Arc::new(FakeSpeaker::new());
        sp.fail_reads(true);
        let events = FakeEvents::new(Duration::from_secs(600));
        let stop = AtomicBool::new(false);
        let mut w = Watcher::start(Arc::new(events.clone()), FakeClock::default());
        assert!(run(&sp, None, &mut w, &stop, TIMING, &mut |_, _| true, &mut |_| {}).is_err());
        assert_eq!(events.shutdowns(), 1);
    }

    #[test]
    fn a_stop_that_is_already_set_ends_it_at_once() {
        let sp = Arc::new(FakeSpeaker::new());
        let events = FakeEvents::new(Duration::from_secs(600));
        let stop = AtomicBool::new(true);
        let mut w = Watcher::start(Arc::new(events.clone()), FakeClock::default());
        run(&sp, None, &mut w, &stop, TIMING, &mut |_, _| true, &mut |_| {}).unwrap();
        assert_eq!(events.shutdowns(), 1);
    }
}
