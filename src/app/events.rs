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
    pub fn read(sp: &dyn Speaker) -> R<Seen> {
        let st = sp.read()?;
        let n = playback::now(sp, None)?;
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

/// Say every change until `stop` is set, then hang up on the speaker. `fast` is how often to read while
/// notices don't arrive (they may be blocked); `tick` is how long one wait for a notice lasts, so a stop is
/// noticed within that. `said` gets a sentence about live updates not working, at most once per cause.
/// Fails only if the first reading does: later readings that fail are skipped and tried again.
pub fn run<C: Clock>(
    sp: &dyn Speaker,
    watcher: &mut Watcher<C>,
    stop: &AtomicBool,
    tick: Duration,
    fast: Duration,
    change: &mut dyn FnMut(Change),
    said: &mut dyn FnMut(String),
) -> R<()> {
    let first = Seen::read(sp);
    let mut seen = match first {
        Ok(s) => s,
        Err(e) => {
            watcher.finish();
            return Err(e);
        }
    };
    let mut last = Instant::now();
    if let Some(note) = watcher.take_note() {
        said(note);
    }
    while !stop.load(Ordering::SeqCst) {
        let got = watcher.wait(tick);
        if let Some(note) = watcher.take_note() {
            said(note);
        }
        if stop.load(Ordering::SeqCst) {
            break;
        }
        if got || last.elapsed() >= watcher.interval(fast) {
            last = Instant::now();
            if let Ok(now) = Seen::read(sp) {
                seen.changes_to(&now).into_iter().for_each(&mut *change);
                seen = now;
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
                run(&sp, &mut w, &stop, TICK, FAST, &mut |c| changes.lock().unwrap().push(c), &mut |n| notes.lock().unwrap().push(n)).unwrap();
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
    fn a_reading_that_fails_is_skipped_and_the_next_one_still_reports() {
        let sp = Arc::new(FakeSpeaker::new());
        let events = FakeEvents::new(Duration::from_secs(600));
        let (changes, _) = session(&sp, &events, |sp, ev| {
            sp.edit(|s| s.volume = 7);
            sp.fail_reads(true);
            ev.notify();
            std::thread::sleep(Duration::from_millis(40));
            sp.fail_reads(false);
            ev.notify();
        });
        assert_eq!(changes, vec![Change::Volume(7)], "said once, after the speaker answered again");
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
        assert!(run(&sp, &mut w, &stop, TICK, FAST, &mut |_| {}, &mut |_| {}).is_err());
        assert_eq!(events.shutdowns(), 1);
    }

    #[test]
    fn a_stop_that_is_already_set_ends_it_at_once() {
        let sp = Arc::new(FakeSpeaker::new());
        let events = FakeEvents::new(Duration::from_secs(600));
        let stop = AtomicBool::new(true);
        let mut w = Watcher::start(Arc::new(events.clone()), FakeClock::default());
        run(&sp, &mut w, &stop, TICK, FAST, &mut |_| {}, &mut |_| {}).unwrap();
        assert_eq!(events.shutdowns(), 1);
    }
}
