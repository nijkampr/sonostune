//! Measuring the room as a use case: get the speaker ready, play pink noise,
//! switch Trueplay on and off underneath it, and always put everything back,
//! including after a failure halfway.

use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::ports::{CurveStore, MediaHost, Microphone, Speaker};
use crate::domain::measurement::{
    analyze, measurement_volume, needs_play, noise_seconds, offset_of, pink, restore_target, rms_db, wav_bytes, Curve,
    Opts, NFFT, WAV_SR,
};
use crate::domain::now::clean_text;
use crate::domain::player::source_label;
use crate::domain::{Family, Setting, State, Trueplay, Value};
use crate::R;

pub const MIC_BLOCKED: &str = "We heard only silence from the microphone, so it is probably blocked. \
On a Mac: System Settings > Privacy & Security > Microphone, then switch on sonostune (or the terminal app \
you started it from). On Windows: Settings > Privacy & security > Microphone, then allow desktop apps. \
Then try again.";

/// A pass the microphone barely heard: the noise stopped, or the mic did.
const TOO_QUIET: &str = "The microphone barely heard the test noise in one of the passes, so the result would \
be meaningless. Check that the speaker is playing and the microphone is not covered, then try again.";

/// The error when a measurement is stopped on purpose.
pub const STOPPED: &str = "stopped before the end, so nothing was saved";

/// Why a measurement can't start now.
#[derive(Debug, PartialEq, Eq)]
pub struct Blocked {
    pub why: String,
    /// True when it's only about something playing: `--force` measures anyway.
    pub can_force: bool,
}

/// The noise would play in every room of the group, so we don't start.
fn grouped_why(room: &str, mates: &[String]) -> String {
    let names = match mates {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    };
    format!("{room} is grouped with {names}. Run sonostune ungroup (or press leave group in the window) first, then try again.")
}

/// Don't play noise over something someone is listening to, or measure
/// something that isn't there. `room` is the name of the room being measured.
pub fn preflight(st: &State, room: &str, force: bool) -> Result<(), Blocked> {
    let hard = |why: &str| Err(Blocked { why: why.into(), can_force: false });
    // not even --force gets past this: it would play noise in rooms nobody chose
    if !st.grouped_with.is_empty() {
        return hard(&grouped_why(room, &st.grouped_with));
    }
    if st.trueplay == Trueplay::NotTuned {
        return hard(crate::domain::setting::NOT_TUNED);
    }
    if st.mute {
        return hard("The speaker is muted. Unmute it, then try again.");
    }
    if force {
        return Ok(());
    }
    if st.caps.tv && !matches!(st.format.family(), Family::Silent) {
        let why = format!(
            "The TV is sending sound ({}). Turn the TV off or pause it, so we only measure our test noise.",
            st.format.name()
        );
        return Err(Blocked { why, can_force: true });
    }
    let tv_idle = st.now == "TV" || st.now.is_empty();
    if st.transport == "PLAYING" && !tv_idle {
        return Err(Blocked { why: format!("Something is playing ({}). Pause it, then try again.", st.now), can_force: true });
    }
    Ok(())
}

/// Run the whole measurement and save the result. `open_mic` is called once
/// the checks have passed.
pub fn measure(
    sp: &dyn Speaker,
    host: &dyn MediaHost,
    store: &dyn CurveStore,
    open_mic: &mut dyn FnMut() -> R<Box<dyn Microphone>>,
    o: &Opts,
    cancel: &AtomicBool,
    log: &mut dyn FnMut(&str),
) -> R<Curve> {
    if o.pairs < 2 {
        return Err("need at least 2 pairs: the null test compares same-setting passes".into());
    }
    if o.secs * f64::from(WAV_SR) < 4.0 * NFFT as f64 {
        return Err("each pass needs at least 3 seconds to be measured reliably".into());
    }
    let before = sp.read()?;
    let room = &sp.player().room;
    preflight(&before, room, o.force).map_err(|b| b.why)?;
    // the state above can be 30 seconds old, so ask again before any noise
    match sp.grouped_with() {
        Ok(mates) if mates.is_empty() => {}
        Ok(mates) => return Err(grouped_why(room, &mates).into()),
        Err(e) => {
            // the sentence for the person stays plain; the cause goes to the log
            log(&format!("couldn't ask which rooms {room} is grouped with: {e}"));
            return Err(format!("Couldn't check whether {room} is grouped with other rooms. Check the network, then try again.").into());
        }
    }
    let prev = sp.media().ok();

    // whatever happens inside, including a bug that panics, we get here and
    // put the speaker back
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        run(sp, host, open_mic, &before, o, cancel, log)
    }))
    .unwrap_or_else(|_| Err("sonostune hit an internal error during the measurement".into()));

    // volume first: that's the one that matters if the speaker stops answering
    let _ = sp.stop();
    let _ = retry(|| sp.write(Setting::Volume, Value::Level(before.volume)));
    let _ = retry(|| sp.write(Setting::Trueplay, Value::On(before.trueplay == Trueplay::On)));
    let ours = host.url_prefix(&sp.player().address);
    let fallback = if before.caps.tv { sp.player().tv_uri() } else { sp.player().queue_uri() };
    let target = restore_target(prev, ours.as_deref(), fallback);
    let set = retry(|| sp.set_media(&target));
    if set.is_ok() && needs_play(&target.uri) {
        let _ = sp.play();
    }
    // read it back rather than trust the write
    let now = sp.media().map(|x| x.uri).unwrap_or_default();
    let stuck = ours.as_deref().is_some_and(|o| now.starts_with(o));
    let fix = "switch it back in the Sonos app";
    let source = if let Err(e) = set {
        format!("NOT restored ({e}): {fix}")
    } else if stuck {
        format!("NOT restored (still on {}): {fix}", clean_text(&source_label(&now)))
    } else if now.is_empty() {
        format!("{} (unverified: couldn't read it back)", clean_text(&source_label(&target.uri)))
    } else {
        clean_text(&source_label(&target.uri))
    };
    let after = sp.read().ok();
    let check = |name: &str, want: String, got: Option<String>| match got {
        Some(g) if g == want => format!("{name} {want}"),
        Some(g) => format!("{name} NOT restored (is {g}, was {want})"),
        None => format!("{name} unverified (couldn't read the speaker)"),
    };
    let tp = check("trueplay", before.trueplay.word().into(), after.as_ref().map(|a| a.trueplay.word().into()));
    let vol = check("volume", before.volume.to_string(), after.as_ref().map(|a| a.volume.to_string()));
    log(&format!("put back: {tp}, {vol}, source {source}"));

    let mut c = res?;
    c.file = Some(store.save_curve(&c)?);
    Ok(c)
}

/// Try a restore step up to three times: one dropped packet shouldn't leave
/// someone's speaker at measurement volume.
fn retry<T>(mut f: impl FnMut() -> R<T>) -> R<T> {
    let mut last = f();
    for wait in [300, 1000] {
        if last.is_ok() {
            break;
        }
        sleep(Duration::from_millis(wait));
        last = f();
    }
    last
}

/// Sleep, but wake up early when the person presses stop.
fn nap(secs: f64, cancel: &AtomicBool) {
    let end = Instant::now() + Duration::from_secs_f64(secs);
    while Instant::now() < end && !cancel.load(Ordering::SeqCst) {
        sleep(Duration::from_millis(50).min(end.saturating_duration_since(Instant::now())));
    }
}

/// Listen for a few seconds without playing anything: does the microphone work?
pub fn mic_check(mic: &mut dyn Microphone, secs: f64) -> R<String> {
    let x = mic.capture(secs);
    if x.iter().all(|&s| s == 0.0) {
        return Err(MIC_BLOCKED.into());
    }
    Ok(format!("the microphone works: {} at {} Hz, room noise {:.1} dBFS", mic.name(), mic.rate(), rms_db(&x)))
}

fn run(
    sp: &dyn Speaker,
    host: &dyn MediaHost,
    open_mic: &mut dyn FnMut() -> R<Box<dyn Microphone>>,
    before: &State,
    o: &Opts,
    cancel: &AtomicBool,
    log: &mut dyn FnMut(&str),
) -> R<Curve> {
    let stopped = || -> R<()> {
        if cancel.load(Ordering::SeqCst) {
            Err(STOPPED.into())
        } else {
            Ok(())
        }
    };
    let mut mic = open_mic()?;
    log(&format!("mic: {} @ {} Hz", mic.name(), mic.rate()));
    log(&format!("listening to the room for {:.0} s (silence)", o.secs));
    let floor = mic.capture_or_stop(o.secs, cancel);
    stopped()?;
    if floor.iter().all(|&s| s == 0.0) {
        return Err(MIC_BLOCKED.into());
    }
    log(&format!("room noise {:.1} dBFS", rms_db(&floor)));
    stopped()?;

    let vol = measurement_volume(o.vol, before.volume);
    sp.write(Setting::Volume, Value::Level(vol))?;
    sp.write(Setting::Trueplay, Value::On(true))?;
    // generous slack: the speaker may take a while to start and buffer
    let total = noise_seconds(o) + 15.0;
    let wav = wav_bytes(&pink((total * WAV_SR as f64) as usize, WAV_SR), WAV_SR);
    let served = host.serve_bytes("pink.wav", wav, &sp.player().address)?;
    sp.play_url(served.url(), "sonostune test noise")?;
    if !wait_playing(sp, Duration::from_secs(8)) {
        return Err("the speaker never started playing the test noise".into());
    }
    nap(o.lead, cancel);

    let (mut on, mut off) = (Vec::new(), Vec::new());
    for i in 0..o.pairs {
        for setting in [true, false] {
            stopped()?;
            sp.write(Setting::Trueplay, Value::On(setting))?;
            let (n, word) = (i * 2 + if setting { 1 } else { 2 }, if setting { "on" } else { "off" });
            let pass = format!("pass {n}/{} trueplay {word:<3}", o.pairs * 2);
            // said before listening, so the line always matches what the speaker is doing now
            log(&format!("pass {n}/{} trueplay {word}, listening", o.pairs * 2));
            nap(o.settle, cancel);
            stopped()?;
            let seg = mic.capture_or_stop(o.secs, cancel);
            stopped()?;
            let short = (seg.len() as f64) < 0.8 * o.secs * f64::from(mic.rate());
            if short || rms_db(&seg) < rms_db(&floor) + 3.0 {
                return Err(TOO_QUIET.into());
            }
            log(&format!("{pass}  heard {:.1} dBFS", rms_db(&seg)));
            if setting {
                on.push(seg)
            } else {
                off.push(seg)
            }
        }
    }
    drop(served);
    let _ = sp.stop();

    let bands = analyze(&on, &off, &floor, mic.rate());
    let offset_db = offset_of(&bands);
    let when = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    Ok(Curve {
        bands,
        offset_db,
        pairs: o.pairs,
        secs: o.secs,
        vol,
        mic: mic.name().to_string(),
        mic_sr: mic.rate(),
        when,
        file: None,
    })
}

fn wait_playing(sp: &dyn Speaker, limit: Duration) -> bool {
    let t0 = Instant::now();
    while t0.elapsed() < limit {
        if sp.transport().is_ok_and(|t| t == "PLAYING") {
            return true;
        }
        sleep(Duration::from_millis(100));
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeHost, FakeMic, FakeSpeaker, MemStore};
    use crate::app::ports::Speaker;
    use crate::domain::{AudioFormat, Capabilities};

    fn quick() -> Opts {
        Opts { secs: 3.0, pairs: 2, settle: 0.0, lead: 0.0, ..Opts::default() }
    }

    fn mic() -> R<Box<dyn Microphone>> {
        Ok(Box::new(FakeMic::default()))
    }

    #[test]
    fn stopping_halfway_still_puts_everything_back() {
        let sp = FakeSpeaker::new();
        sp.edit(|s| {
            s.volume = 30;
            s.format = AudioFormat(0);
            s.transport = "STOPPED".into();
        });
        let (host, store) = (FakeHost::default(), MemStore::default());
        let cancel = AtomicBool::new(false);
        let mut mic = mic;
        let e = measure(&sp, &host, &store, &mut mic, &quick(), &cancel, &mut |l| {
            if l.starts_with("pass 1/") {
                cancel.store(true, Ordering::SeqCst); // Ctrl-C during the first pass
            }
        })
        .unwrap_err();
        assert_eq!(e.to_string(), STOPPED);
        let st = sp.state();
        assert_eq!((st.volume, st.trueplay), (30, Trueplay::On));
        assert_eq!(sp.media().unwrap().uri, sp.player().tv_uri(), "back on the TV input");
        assert_eq!(store.curve_count(), 0, "a stopped run saves nothing");
    }

    #[test]
    fn even_a_crash_inside_puts_everything_back() {
        let sp = FakeSpeaker::new();
        sp.edit(|s| {
            s.volume = 12;
            s.format = AudioFormat(0);
            s.transport = "STOPPED".into();
        });
        let (host, store) = (FakeHost::default(), MemStore::default());
        let mut boom = || -> R<Box<dyn Microphone>> { panic!("a bug in the microphone code") };
        let e = measure(&sp, &host, &store, &mut boom, &quick(), &AtomicBool::new(false), &mut |_| {}).unwrap_err();
        assert!(e.to_string().contains("internal error"), "{e}");
        assert_eq!((sp.state().volume, sp.state().trueplay), (12, Trueplay::On));
        assert_eq!(store.curve_count(), 0);
    }

    #[test]
    fn mic_check_tells_a_working_mic_from_a_blocked_one() {
        let ok = mic_check(&mut FakeMic::default(), 0.2).unwrap();
        assert!(ok.contains("Fake Mic") && ok.contains("48000 Hz"), "{ok}");
        let blocked = mic_check(&mut FakeMic { silent: true, ..FakeMic::default() }, 0.2).unwrap_err();
        assert_eq!(blocked.to_string(), MIC_BLOCKED);
    }

    #[test]
    fn everything_is_put_back_after_a_run_and_the_noise_was_capped() {
        let (sp, store, host) = (FakeSpeaker::new(), MemStore::default(), FakeHost::default());
        sp.edit(|s| s.volume = 60);
        let mut lines = Vec::new();
        let c = measure(&sp, &host, &store, &mut mic, &quick(), &AtomicBool::new(false), &mut |l| lines.push(l.to_string())).unwrap();
        assert_eq!(c.vol, 40, "left at 60, measured at the cap");
        assert!(sp.volumes_written().contains(&40) && !sp.volumes_written().iter().any(|&v| v > 40 && v != 60));
        let st = sp.state();
        assert_eq!((st.volume, st.trueplay), (60, Trueplay::On));
        assert!(sp.media().unwrap().uri.starts_with("x-sonos-htastream:"), "back on the TV");
        assert_eq!(sp.transport().unwrap(), "PLAYING", "the TV input idles in PLAYING");
        assert!(c.file.is_some() && store.curve_count() == 1);
        let last = lines.last().unwrap();
        assert!(last.contains("trueplay on") && last.contains("volume 60") && last.contains("source TV"), "{last}");
    }

    #[test]
    fn a_failure_halfway_still_puts_everything_back() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let host = FakeHost { fail: true, ..FakeHost::default() };
        sp.edit(|s| {
            s.volume = 60;
            s.trueplay = Trueplay::Off;
        });
        let mut lines = Vec::new();
        let e = measure(&sp, &host, &store, &mut mic, &quick(), &AtomicBool::new(false), &mut |l| lines.push(l.to_string())).unwrap_err();
        assert!(e.to_string().contains("serve"), "{e}");
        assert!(sp.volumes_written().contains(&40), "it got as far as setting the volume");
        let st = sp.state();
        assert_eq!((st.volume, st.trueplay), (60, Trueplay::Off));
        assert!(sp.media().unwrap().uri.starts_with("x-sonos-htastream:"));
        assert!(lines.last().unwrap().starts_with("put back:"), "{lines:?}");
        assert_eq!(store.curve_count(), 0);
    }

    #[test]
    fn a_speaker_without_a_tv_input_goes_back_to_its_queue() {
        let (sp, store, host) = (FakeSpeaker::new(), MemStore::default(), FakeHost::default());
        sp.edit(|s| s.caps = Capabilities { tv: false, ..s.caps });
        sp.set_media(&crate::domain::Media::default()).unwrap();
        let mut lines = Vec::new();
        measure(&sp, &host, &store, &mut mic, &quick(), &AtomicBool::new(false), &mut |l| lines.push(l.to_string())).unwrap();
        assert!(sp.media().unwrap().uri.starts_with("x-rincon-queue:"));
        assert!(lines.last().unwrap().contains("source queue"), "{lines:?}");
    }

    #[test]
    fn a_silent_mic_is_explained() {
        let (sp, store, host) = (FakeSpeaker::new(), MemStore::default(), FakeHost::default());
        let mut silent = || -> R<Box<dyn Microphone>> { Ok(Box::new(FakeMic { silent: true, ..FakeMic::default() })) };
        let e = measure(&sp, &host, &store, &mut silent, &quick(), &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string();
        assert!(e.contains("Privacy & Security > Microphone"), "{e}");
    }

    #[test]
    fn preflight_refuses_what_it_should() {
        let ok = State { trueplay: Trueplay::On, ..Default::default() };
        let room = "Living Room";
        assert!(preflight(&ok, room, false).is_ok());
        let untuned = State { trueplay: Trueplay::NotTuned, ..ok.clone() };
        assert!(!preflight(&untuned, room, true).unwrap_err().can_force, "--force can't measure what isn't there");
        let muted = State { mute: true, ..ok.clone() };
        assert!(preflight(&muted, room, true).unwrap_err().why.contains("muted"));
        let tv_on = State { format: AudioFormat(59), ..ok.clone() };
        assert!(preflight(&tv_on, room, false).unwrap_err().can_force);
        assert!(preflight(&tv_on, room, true).is_ok());
        let music = State { transport: "PLAYING".into(), now: "Some Artist · Some Song".into(), ..ok.clone() };
        assert!(preflight(&music, room, false).unwrap_err().why.contains("Some Song"));
        let tv_idle = State { transport: "PLAYING".into(), now: "TV".into(), ..ok };
        assert!(preflight(&tv_idle, room, false).is_ok());
    }

    fn names(n: &[&str]) -> Vec<String> {
        n.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_grouped_room_is_refused_even_with_force() {
        let room = "Living Room";
        let grouped = |n: &[&str]| State { trueplay: Trueplay::On, grouped_with: names(n), ..Default::default() };
        for force in [false, true] {
            let b = preflight(&grouped(&["Kitchen"]), room, force).unwrap_err();
            assert!(!b.can_force, "--force can't play noise in other people's rooms");
            assert_eq!(b.why, "Living Room is grouped with Kitchen. Run sonostune ungroup (or press leave group in the window) first, then try again.");
        }
        assert!(preflight(&grouped(&["Kitchen", "Office"]), room, false).unwrap_err().why.contains("grouped with Kitchen and Office."));
        assert!(preflight(&grouped(&["Kitchen", "Office", "Den"]), room, false).unwrap_err().why.contains("grouped with Kitchen, Office and Den."));
        assert!(preflight(&grouped(&[]), room, false).is_ok());
    }

    /// Refused, and the speaker never heard from us: nothing written, nothing played.
    fn assert_untouched(sp: &FakeSpeaker, store: &MemStore, uri: &str) {
        assert!(sp.writes().is_empty(), "wrote {:?}", sp.writes());
        assert_eq!(sp.state().transport, "PLAYING", "nothing was stopped or started");
        assert_eq!(sp.media().unwrap().uri, uri, "the source was not touched");
        assert_eq!(store.curve_count(), 0);
    }

    #[test]
    fn a_grouped_room_is_not_measured() {
        let (sp, store, host) = (FakeSpeaker::new(), MemStore::default(), FakeHost::default());
        let uri = sp.media().unwrap().uri;
        sp.edit(|s| s.grouped_with = names(&["Kitchen"]));
        let mut mic = mic;
        let o = Opts { force: true, ..quick() };
        let e = measure(&sp, &host, &store, &mut mic, &o, &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string();
        assert_eq!(e, "Fake Room is grouped with Kitchen. Run sonostune ungroup (or press leave group in the window) first, then try again.");
        assert_untouched(&sp, &store, &uri);
    }

    #[test]
    fn a_group_formed_since_the_last_read_is_caught_by_the_fresh_check() {
        // the state we read says "alone", but the fresh question says otherwise
        struct JoinedSince(FakeSpeaker);
        impl Speaker for JoinedSince {
            fn player(&self) -> &crate::domain::Player {
                self.0.player()
            }
            fn read(&self) -> R<State> {
                self.0.read()
            }
            fn write(&self, s: Setting, v: Value) -> R<()> {
                self.0.write(s, v)
            }
            fn input_format(&self) -> R<AudioFormat> {
                self.0.input_format()
            }
            fn media(&self) -> R<crate::domain::Media> {
                self.0.media()
            }
            fn set_media(&self, m: &crate::domain::Media) -> R<()> {
                self.0.set_media(m)
            }
            fn play_url(&self, u: &str, t: &str) -> R<()> {
                self.0.play_url(u, t)
            }
            fn play(&self) -> R<()> {
                self.0.play()
            }
            fn stop(&self) -> R<()> {
                self.0.stop()
            }
            fn transport(&self) -> R<String> {
                self.0.transport()
            }
            fn now_playing(&self) -> R<crate::domain::NowPlaying> {
                self.0.now_playing()
            }
            fn pause(&self) -> R<()> {
                self.0.pause()
            }
            fn next(&self) -> R<()> {
                self.0.next()
            }
            fn previous(&self) -> R<()> {
                self.0.previous()
            }
            fn seek(&self, to: std::time::Duration) -> R<()> {
                self.0.seek(to)
            }
            fn set_sleep_timer(&self, after: Option<std::time::Duration>) -> R<()> {
                self.0.set_sleep_timer(after)
            }
            fn sleep_timer(&self) -> R<Option<std::time::Duration>> {
                self.0.sleep_timer()
            }
            fn grouped_with(&self) -> R<Vec<String>> {
                Ok(names(&["Kitchen", "Office"]))
            }
            fn coordinator_of(&self, uuid: &str) -> R<String> {
                self.0.coordinator_of(uuid)
            }
            fn join(&self, coordinator_uuid: &str) -> R<()> {
                self.0.join(coordinator_uuid)
            }
            fn leave(&self) -> R<()> {
                self.0.leave()
            }
        }
        let (sp, store, host) = (JoinedSince(FakeSpeaker::new()), MemStore::default(), FakeHost::default());
        assert!(sp.read().unwrap().grouped_with.is_empty());
        let uri = sp.media().unwrap().uri;
        let mut mic = mic;
        let e = measure(&sp, &host, &store, &mut mic, &quick(), &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string();
        assert!(e.contains("grouped with Kitchen and Office"), "{e}");
        assert_untouched(&sp.0, &store, &uri);
    }

    #[test]
    fn not_knowing_whether_the_room_is_grouped_is_a_refusal() {
        let (sp, store, host) = (FakeSpeaker::new(), MemStore::default(), FakeHost::default());
        let uri = sp.media().unwrap().uri;
        sp.fail_group_check(true);
        let mut mic = mic;
        let mut lines = Vec::new();
        let e = measure(&sp, &host, &store, &mut mic, &quick(), &AtomicBool::new(false), &mut |l| lines.push(l.to_string())).unwrap_err().to_string();
        assert_eq!(e, "Couldn't check whether Fake Room is grouped with other rooms. Check the network, then try again.");
        assert!(lines.iter().any(|l| l.contains("GetZoneGroupState failed (HTTP 500)")), "the cause is in the log: {lines:?}");
        assert!(!e.contains("HTTP"), "the cause stays out of the sentence for the person");
        assert_untouched(&sp, &store, &uri);
    }

    #[test]
    fn a_room_on_its_own_still_measures() {
        let (sp, store, host) = (FakeSpeaker::new(), MemStore::default(), FakeHost::default());
        sp.edit(|s| s.format = AudioFormat(0));
        let mut mic = mic;
        measure(&sp, &host, &store, &mut mic, &quick(), &AtomicBool::new(false), &mut |_| {}).unwrap();
        assert_eq!(store.curve_count(), 1);
    }
}
