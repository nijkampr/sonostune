//! Measuring the room as a use case: get the speaker ready, play pink noise,
//! switch a setting (Trueplay unless another is named) between two values underneath it, and always put everything back,
//! including after a failure halfway.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::ports::{CurveStore, MediaHost, Microphone, Speaker, Store};
use super::recover::{self, Recovery};
use super::regroup;
use super::retry::retry;
use crate::domain::measurement::{
    analyze, dials_of, measurement_volume, needs_play, noise_seconds, offset_of, pink, restore_target, rms_db, wav_bytes, Curve,
    Opts, MAX_PAIRS, MAX_SECS, MIN_PAIRS, MIN_SECS, WAV_SR,
};
use crate::domain::note::{back_of, kind_of, Back, Job, Layout, Measure, Note};
use crate::domain::Change;
use crate::domain::now::clean_text;
use crate::domain::player::{is_tv, plain_label_after, plain_source_label, source_kind};
use crate::domain::{Family, Media, Setting, State, Value};
use crate::i18n::{list_and, msg};
use crate::R;

pub fn mic_blocked() -> String {
    msg!("measure-mic-blocked")
}

/// The quiet room was recorded for less time than asked: the microphone stopped or was unplugged.
fn short_quiet() -> String {
    msg!("measure-short-quiet")
}

/// A pass the microphone barely heard: the noise stopped, or the mic did.
fn too_quiet() -> String {
    msg!("measure-too-quiet")
}

/// The room is grouped and the person didn't say it may leave its group (or it joined one since we looked).
#[derive(Debug)]
pub struct StillGrouped(pub String);

impl std::fmt::Display for StillGrouped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for StillGrouped {}

/// The measurement ran (it is in `curve` when it finished and was saved) but something is not back the way
/// it was: the volume, Trueplay, what played, or the group. The text says what, and how to fix it.
#[derive(Debug)]
pub struct NotPutBack {
    pub curve: Option<Curve>,
    said: String,
}

impl std::fmt::Display for NotPutBack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.said)
    }
}

impl std::error::Error for NotPutBack {}

/// The error when a measurement is stopped on purpose.
pub fn stopped_text() -> String {
    msg!("measure-stopped")
}

/// Odd values are refused here, before the speaker is touched: a number that isn't one would
/// otherwise get through the comparisons below and panic later, with the volume already changed.
fn check_opts(o: &Opts) -> Result<(), String> {
    if !(MIN_PAIRS..=MAX_PAIRS).contains(&o.pairs) {
        return Err(msg!("measure-bad-pairs", min = (MIN_PAIRS as i64), max = (MAX_PAIRS as i64)));
    }
    if !(MIN_SECS..=MAX_SECS).contains(&o.secs) {
        return Err(msg!("measure-bad-secs", min = format!("{MIN_SECS:.0}"), max = format!("{MAX_SECS:.0}")));
    }
    if !(0.0..=MAX_SECS).contains(&o.settle) || !(0.0..=MAX_SECS).contains(&o.lead) {
        return Err(msg!("measure-bad-waits", max = format!("{MAX_SECS:.0}")));
    }
    if let Some(why) = o.change.problem() {
        return Err(why);
    }
    // a seat name is cleaned before it gets here; a name that is not is refused rather than changed
    if !o.seat.is_empty() && crate::domain::seats::clean_name(&o.seat).as_deref() != Ok(o.seat.as_str()) {
        return Err(msg!("seat-bad-name", max = (crate::domain::seats::MAX_SEAT_CHARS as i64), command = "sonostune measure --seat sofa"));
    }
    Ok(())
}

/// Why a measurement can't start now.
#[derive(Debug, PartialEq, Eq)]
pub struct Blocked {
    pub why: String,
    /// True when it's only about something playing: `--force` measures anyway.
    pub can_force: bool,
    /// True when it's only about the group: the room may leave it for the measurement and go back.
    pub can_ungroup: bool,
}

/// The noise would play in every room of the group, so we don't start.
fn grouped_why(room: &str, mates: &[String]) -> String {
    msg!("measure-grouped", room = room, names = list_and(mates))
}

/// Don't play noise over something someone is listening to, or measure
/// something that isn't there. `room` is the name of the room being measured. A grouped room
/// is only measured when the person said `ungroup`: the noise would play in rooms nobody chose.
pub fn preflight(st: &State, room: &str, force: bool, ungroup: bool, change: &Change) -> Result<(), Blocked> {
    preflight_with(st, room, force, ungroup, change.refuse(st))
}

/// [preflight] for a test without a change: nothing is switched, so a room that was never tuned may do it too.
pub fn preflight_null(st: &State, room: &str, force: bool, ungroup: bool) -> Result<(), Blocked> {
    preflight_with(st, room, force, ungroup, None)
}

fn preflight_with(st: &State, room: &str, force: bool, ungroup: bool, refused: Option<String>) -> Result<(), Blocked> {
    let hard = |why: &str| Err(Blocked { why: why.into(), can_force: false, can_ungroup: false });
    // a layout that could not be read is not "on its own": noise in a group nobody chose is worse than a refusal. Not even --force
    if st.layout_unread {
        return hard(&msg!("measure-cant-check-group", room = room));
    }
    // not even --force gets past this
    if !st.grouped_with.is_empty() && !ungroup {
        return Err(Blocked { why: grouped_why(room, &st.grouped_with), can_force: false, can_ungroup: true });
    }
    // a room never tuned has no Trueplay to switch; it can still measure anything else
    if let Some(why) = refused {
        return hard(&why);
    }
    if st.mute {
        return hard(&if cfg!(target_os = "android") { msg!("measure-muted-phone") } else { msg!("measure-muted", command = "sonostune unmute") });
    }
    if force {
        return Ok(());
    }
    if st.caps.tv && !matches!(st.format.family(), Family::Silent) {
        let why = msg!("measure-tv-sending", format = st.format.name());
        return Err(Blocked { why, can_force: true, can_ungroup: false });
    }
    let tv_idle = st.now_is_tv || st.now.is_empty();
    if st.transport == "PLAYING" && !tv_idle {
        return Err(Blocked { why: msg!("measure-playing", now = st.now.as_str()), can_force: true, can_ungroup: false });
    }
    Ok(())
}

/// What a measurement keeps: the measurements, and the note that lets the next start put the speaker back.
pub trait MeasureStore: CurveStore + Store {}
impl<T: CurveStore + Store> MeasureStore for T {}

/// Where a measurement is, for a caller that shows plain progress and not the numbers (the window). Chosen by the
/// variant, never by the log text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Listening to the quiet room, before any noise.
    Quiet,
    /// Playing noise: pass `n` of `total`.
    Noise { n: usize, total: usize },
    /// The passes are done and the result is being worked out.
    Analysing,
    /// The speaker is being put back, whichever way the run ended.
    PuttingBack,
}

/// Run the whole measurement and save the result. `open_mic` is called once
/// the checks have passed. The caller holds the room's lock.
pub fn measure(
    sp: &dyn Speaker,
    host: &dyn MediaHost,
    store: &dyn MeasureStore,
    open_mic: &mut dyn FnMut() -> R<Box<dyn Microphone>>,
    o: &Opts,
    cancel: &AtomicBool,
    log: &mut dyn FnMut(&str),
) -> R<Curve> {
    measure_staged(sp, host, store, open_mic, o, cancel, log, &mut |_| {})
}

/// `measure`, which also says which stage it is at (see `Stage`) as it goes.
#[allow(clippy::too_many_arguments)]
pub fn measure_staged(
    sp: &dyn Speaker,
    host: &dyn MediaHost,
    store: &dyn MeasureStore,
    open_mic: &mut dyn FnMut() -> R<Box<dyn Microphone>>,
    o: &Opts,
    cancel: &AtomicBool,
    log: &mut dyn FnMut(&str),
    stage: &mut dyn FnMut(Stage),
) -> R<Curve> {
    check_opts(o)?;
    let notes: &dyn Store = store;
    // a clock rule's profile that is on stays on: this would have to put it back first
    if let Some(said) = recover::held_by_clock(sp, notes) {
        return Err(said.into());
    }
    // a note from a run that died comes first: its speaker is put back before we look at it again
    match recover::recover_locked(sp, notes) {
        Recovery::Nothing | Recovery::Done(None) => {}
        Recovery::Done(Some(said)) => log(&said),
        Recovery::Pending(said) => return Err(msg!("measure-pending", said = said).into()),
    }
    let before = sp.read()?;
    let room = &sp.player().room;
    // a measurement raises the volume to its own level: never above the room's ceiling, and said before any noise
    let ceiling_seen = super::ceiling::standing(notes, &sp.player().uuid)?;
    if let Some(ceiling) = ceiling_seen {
        let volume = measurement_volume(o.vol, before.volume);
        if volume > ceiling {
            return Err(msg!("measure-over-ceiling", room = clean_text(room), ceiling = ceiling, volume = volume, command = "sonostune ceiling off").into());
        }
    }
    let allowed = if o.null { preflight_null(&before, room, o.force, o.ungroup) } else { preflight(&before, room, o.force, o.ungroup, &o.change) };
    allowed.map_err(|b| b.why)?;
    // a session from another app can't be loaded again: said before anything changes, even when it is paused or --force is given
    super::session::check(sp, o.anyway)?;
    // the preflight has seen that the speaker has it; reading it is what we put back
    let setting = o.change.setting;
    // A test without a change never writes the setting, so it may run where the setting can't be read (Trueplay in a room
    // that was never tuned). The note then holds the first value as a placeholder, marked null: recovery never writes
    // the setting for a null note, and never names it either.
    let was = match before.value(setting) {
        Some(v) => v,
        None if o.null => o.change.first,
        None => return Err(msg!("measure-cant-read-setting", name = setting.name()).into()),
    };
    // The source is what the speaker goes back to, so it must be readable before anything is changed. (It is read again
    // below, after the room left its group, because that is what the room plays on its own.)
    if sp.media().is_err() {
        return Err(msg!("measure-cant-read-source", room = clean_text(room)).into());
    }
    // the state above can be 30 seconds old, so ask again before any noise
    let layout = match sp.grouped_with() {
        Ok(mates) if mates.is_empty() => None,
        Ok(mates) if !o.ungroup => return Err(Box::new(StillGrouped(grouped_why(room, &mates)))),
        Ok(mates) => Some(regroup::remember(sp, &mates)?),
        Err(e) => {
            // the sentence for the person stays plain; the cause goes to the log
            log(&msg!("measure-log-cant-ask-group", room = room.as_str(), why = e.to_string()));
            return Err(msg!("measure-cant-check-group", room = room.as_str()).into());
        }
    };
    // a stop that came while waiting for the room's lock: nothing has been changed yet, and nothing is
    if cancel.load(Ordering::SeqCst) {
        return Err(stopped_text().into());
    }
    // Written before the first change, taken away once everything is back. If this process is killed in
    // between, the next start puts back what it finds still ours.
    let uuid = sp.player().uuid.clone();
    let ours = host.url_prefix(&sp.player().address);
    let fallback = if before.caps.tv { sp.player().tv_uri() } else { sp.player().queue_uri() };
    let mut note = Note {
        room: uuid.clone(),
        name: clean_text(room),
        since: recover::unix_now(),
        job: Job::Measure(Box::new(Measure {
            volume: before.volume,
            set_volume: measurement_volume(o.vol, before.volume),
            change: o.change,
            was,
            null: o.null,
            media: None,
            named: None,
            open_setting: false,
            only_setting: false,
            fallback: fallback.clone(),
            ours: ours.clone(),
            group: layout.clone(),
        })),
    };
    // without the note a kill could leave the speaker changed, so nothing is changed
    if let Err(e) = notes.save_note(&note) {
        return Err(recover::refuse_no_note(&e.to_string()).into());
    }
    // Out of the group first, so the noise plays in this room only. Whatever goes wrong from here on,
    // the group is put back after everything else, so the volume and Trueplay go back on the right player.
    if let Some(l) = &layout {
        log(&msg!("measure-log-leaving-group", room = room.as_str()));
        let left = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| regroup::take_out(sp)))
            .unwrap_or_else(|_| Err(msg!("measure-internal-group").into()));
        if let Err(e) = left {
            // it may have left after all: look, and put it back if so. Nothing else was touched.
            let now = match put_group_back(sp, l) {
                Ok(_) => {
                    let _ = notes.clear_note(&uuid);
                    msg!("measure-in-group", room = room.as_str())
                }
                Err(by_hand) => by_hand,
            };
            return Err(format!("{e} {now}").into());
        }
    }
    // the source is read after the room left its group, so it joins the note only now. Without it a kill could not say
    // what to start again, and the put-back would pick the TV or the queue: so nothing is played, the group goes back,
    // the note goes, and the run does not start.
    let prev = match sp.media() {
        Ok(m) => m,
        Err(_) => {
            let back = layout.as_ref().map(|l| put_group_back(sp, l));
            let mut said = msg!("measure-cant-read-source", room = clean_text(room));
            match back {
                Some(Err(by_hand)) => said = format!("{said} {by_hand}"),
                _ => {
                    let _ = notes.clear_note(&uuid);
                }
            }
            return Err(said.into());
        }
    };
    // shuffle, repeat and crossfade of the queue go in memory only: the noise replaces the queue and they may not come back with it
    let modes = super::playmode::keep(sp, &prev.uri);
    if let Job::Measure(m) = &mut note.job {
        // what the announcement note keeps and no more: the speaker's description of the music can hold account data
        match back_of(&prev, "", None, None) {
            Back::Source { uri, .. } => m.media = Some(Media { uri, meta: String::new() }),
            Back::Named(_) => m.named = Some(kind_of(&prev.uri)),
            Back::Nothing => {}
        }
        // without the source in the note a kill could leave the noise on the speaker, so nothing is played: the group
        // goes back, the note goes, and the run does not start
        if let Err(e) = notes.save_note(&note) {
            let back = layout.as_ref().map(|l| put_group_back(sp, l));
            let mut said = recover::refuse_no_note(&e.to_string());
            match back {
                Some(Err(by_hand)) => said = format!("{said} {by_hand}"),
                _ => {
                    let _ = notes.clear_note(&uuid);
                }
            }
            return Err(said.into());
        }
    }

    // set by the run: what it saw of the speaker stopping, so the closing words only claim what was seen
    let stopped_it = Cell::new(Stop::Not);
    // whatever happens inside, including a bug that panics, we get here and
    // put the speaker back
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        run(sp, host, open_mic, &before, &prev.uri, o, cancel, log, stage, &stopped_it)
    }))
    .unwrap_or_else(|_| Err(msg!("measure-internal").into()))
    // the seat is kept with the result on every way out, so a result that could not be saved shows it too
    .map(|mut c| {
        c.seat = o.seat.clone();
        c
    });

    // Saved before the put-back writes, for every run that changes a setting: the setting is then ours whatever the volume
    // and the source say, so a kill after some of the writes (or a read that fails at the end) can't leave a note that
    // reads the setting as the person's choice. A normal finish still clears the note below.
    let mut marked = true;
    if !o.null {
        if let Job::Measure(m) = &mut note.job {
            m.open_setting = true;
        }
        if let Err(e) = notes.save_note(&note) {
            log(&msg!("measure-log-open-mark", why = e.to_string()));
            marked = false;
        }
    }
    stage(Stage::PuttingBack);
    let _ = sp.stop();
    // a test without a change wrote nothing to it, so there is nothing to write back
    let put_setting_back = || {
        if !o.null {
            let _ = retry(|| sp.write(setting, was));
        }
    };
    // Without the mark the setting goes first: a kill after the volume and the source were back would leave a note that
    // reads the setting as the person's choice, and the next start would leave it switched. With the mark, the volume goes
    // first: that's the one that matters if the speaker stops answering.
    if !marked {
        put_setting_back();
    }
    // the volume goes back under the ceiling as it stands now, one set or lowered during the run counts
    let back_to = crate::domain::ceiling::capped(before.volume, super::ceiling::standing_or(notes, &sp.player().uuid, ceiling_seen));
    let _ = retry(|| sp.write(Setting::Volume, Value::Level(back_to)));
    if marked {
        put_setting_back();
    }
    // what played before is said again at the end, with what to do: only the TV starts by itself
    let (was_kind, was_name) = source_kind(&prev.uri);
    let (was_session, was_name) = (was_kind == "session", clean_text(&was_name));
    let target = restore_target(Some(prev), ours.as_deref(), fallback);
    let set = retry(|| sp.set_media(&target));
    if set.is_ok() && needs_play(&target.uri) {
        let _ = sp.play();
    }
    // read it back rather than trust the write
    let now = sp.media().map(|x| x.uri).unwrap_or_default();
    let stuck = ours.as_deref().is_some_and(|o| now.starts_with(o));
    let label = clean_text(&plain_source_label(&target.uri));
    // the same name for a sentence that puts it after "on" or "to"
    let said = clean_text(&plain_label_after(&target.uri));
    // what is not back, in words for the person, each with what to do; the log line below keeps the short form
    let mut problems: Vec<String> = Vec::new();
    // when the source is not back the error below has the advice, so the log only says what happened
    let mut source_problem = false;
    let source = if let Err(e) = set {
        // the cause is for the log; the person gets plain words
        source_problem = true;
        problems.push(msg!("measure-not-back-source", kind = was_kind, label = said.as_str()));
        msg!("measure-source-not-restored", why = e.to_string())
    } else if stuck {
        source_problem = true;
        problems.push(msg!("measure-still-noise", kind = was_kind, label = said.as_str()));
        msg!("measure-source-still", label = clean_text(&plain_source_label(&now)))
    } else if now.is_empty() {
        msg!("measure-source-unverified", label = label.as_str())
    } else {
        label.clone()
    };
    if !source_problem {
        problems.extend(super::playmode::restore(sp, modes.as_ref(), room));
    }
    let after = sp.read().ok();
    // `what` is the name of the setting, for the measure-item messages
    let mut check = |what: String, want: String, got: Option<String>, differs: &dyn Fn(&str, &str) -> String| match got {
        Some(g) if g == want => msg!("measure-item-ok", what = what, value = want),
        Some(g) => {
            problems.push(differs(&g, &want));
            msg!("measure-item-not-restored", what = what, got = g, want = want)
        }
        None => msg!("measure-item-unverified", what = what),
    };
    let shown = |s: Setting, v: Value| s.shown(v);
    let tp = check(setting.name(), shown(setting, was), after.as_ref().and_then(|a| a.value(setting)).map(|v| shown(setting, v)), &|got, want| msg!("measure-setting-differs", name = setting.name(), got = got, want = want));
    let vol = check(Setting::Volume.name(), back_to.to_string(), after.as_ref().map(|a| a.volume.to_string()), &|got, want| msg!("measure-volume-differs", got = got, want = want));
    if after.is_none() {
        problems.push(msg!("measure-cant-read-after", name = setting.name()));
    }
    // The speaker answered but not about this setting: it is not known to be back, so the note stays and the next start
    // tries again. (A test without a change never wrote it.)
    // Only a read that failed (it is on `unread`) shrinks the note: a speaker that answers and has no value for it (Trueplay no
    // longer tuned) has nothing the next start could read back, so the note stays whole and the person is told.
    let unread_after = !o.null && after.as_ref().is_some_and(|a| a.unread.contains(&setting));
    let setting_missing = unread_after || (!o.null && after.as_ref().is_some_and(|a| a.value(setting).is_none()));
    if setting_missing {
        problems.push(msg!("measure-cant-read-setting-after", name = setting.name()));
    }
    // the group last: joining takes on what the other room plays, so nothing after it may touch this room
    let group = layout.as_ref().map(|l| put_group_back(sp, l));
    match &group {
        None => log(&msg!("measure-put-back", setting = tp, volume = vol, source = source)),
        Some(Ok(said)) => log(&msg!("measure-put-back-group", setting = tp, volume = vol, source = source, group = said.as_str())),
        Some(Err(_)) => log(&msg!("measure-put-back-group", setting = tp, volume = vol, source = source, group = msg!("measure-group-not-restored"))),
    }

    // Only what was seen is said. The TV input is started again by the put-back, so it needs no words. The music is said to
    // be stopped when the speaker was seen to stop it and says so after the put-back too.
    if stopped_it.get() != Stop::Not && (was_session || !needs_play(&target.uri)) {
        let still_stopped = sp.transport().is_ok_and(|t| t != "PLAYING" && t != "TRANSITIONING");
        let seen = stopped_it.get() == Stop::Seen && still_stopped;
        log(&match (seen, source_problem) {
            (true, false) => msg!("measure-log-start-again", kind = was_kind, source = was_name.as_str()),
            (true, true) => msg!("measure-log-stopped", kind = was_kind, source = was_name.as_str()),
            (false, false) => msg!("measure-log-stop-unconfirmed", kind = was_kind, source = was_name.as_str()),
            (false, true) => msg!("measure-log-stop-unchecked", kind = was_kind, source = was_name.as_str()),
        });
    }
    let by_hand = match group {
        Some(Err(by_hand)) => Some(by_hand),
        _ => None,
    };
    // everything is back: the note goes now, before anything below can return early. Otherwise it stays,
    // and the next start tries again with what still looks like ours.
    if problems.is_empty() && by_hand.is_none() {
        if let Err(e) = notes.clear_note(&uuid) {
            log(&msg!("measure-log-note-stays", why = e.to_string()));
        }
        let mut c = res?;
        // a null test is a check of the method: it is not a measurement of the room, so it is not kept
        if !o.null {
            c.file = Some(store.save_curve(&c)?);
        }
        return Ok(c);
    }
    // Only the setting could not be read: everything else is back, so the note shrinks to the setting. The next start
    // reads it and puts it back while it still has one of our two values; the volume, the source and the group are never
    // looked at again. (`since` stays, so the day limit counts from the start.)
    if unread_after && problems.len() == 1 && by_hand.is_none() {
        if let Job::Measure(m) = &note.job {
            let _ = notes.save_note(&Note { job: Job::Measure(Box::new(m.left_open())), ..note.clone() });
        }
    }
    // something is not back: say what, with the way to fix it, and keep the result
    let problems_empty = problems.is_empty();
    let fixes = problems.into_iter().chain(by_hand).collect::<Vec<_>>().join(" ");
    Err(Box::new(match res {
        Ok(mut c) => {
            c.file = if o.null { None } else { store.save_curve(&c).ok() };
            let said = match (c.file.is_some(), problems_empty) {
                (true, true) => msg!("measure-saved-group", fixes = fixes),
                (true, false) => msg!("measure-saved-speaker", fixes = fixes),
                (false, true) => msg!("measure-done-group", fixes = fixes),
                (false, false) => msg!("measure-done-speaker", fixes = fixes),
            };
            NotPutBack { said, curve: Some(c) }
        }
        // only the group: the sentence stays as it was (what failed, then how to join again)
        Err(e) => {
            let why = crate::i18n::sentence(&e.to_string());
            let said = if problems_empty { msg!("measure-only-group", why = why.as_str(), fixes = fixes) } else { msg!("measure-also-speaker", why = why.as_str(), fixes = fixes) };
            NotPutBack { said, curve: None }
        }
    }))
}

/// The group put back, with a crash in the joining counted as a failure that still says what to do by hand.
pub(super) fn put_group_back(sp: &dyn Speaker, l: &Layout) -> Result<String, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| regroup::put_back(sp, l)))
        .unwrap_or_else(|_| Err(regroup::join_again(sp, l)))
}

/// Sleep, but wake up early when the person presses stop.
fn nap(secs: f64, cancel: &AtomicBool) {
    let end = Instant::now() + Duration::from_secs_f64(secs);
    while Instant::now() < end && !cancel.load(Ordering::SeqCst) {
        sleep(Duration::from_millis(50).min(end.saturating_duration_since(Instant::now())));
    }
}

/// What a test without a change says: between which frequencies a result can be trusted.
pub fn null_verdict(c: &Curve) -> String {
    match c.trusted() {
        Some(t) => msg!("measure-null-trusted", from = format!("{:.0}", t.from_hz), to = format!("{:.0}", t.to_hz), db = format!("{:.1}", t.max_null_db)),
        None => msg!("measure-null-none"),
    }
}

/// Listen for a few seconds without playing anything: does the microphone work?
pub fn mic_check(mic: &mut dyn Microphone, secs: f64) -> R<String> {
    let x = mic.capture(secs);
    if x.iter().all(|&s| s == 0.0) {
        return Err(mic_blocked().into());
    }
    Ok(msg!("measure-mic-works", name = mic.name().to_string(), rate = mic.rate().to_string(), db = format!("{:.1}", rms_db(&x))))
}

#[allow(clippy::too_many_arguments)]
fn run(
    sp: &dyn Speaker,
    host: &dyn MediaHost,
    open_mic: &mut dyn FnMut() -> R<Box<dyn Microphone>>,
    before: &State,
    prev_uri: &str,
    o: &Opts,
    cancel: &AtomicBool,
    log: &mut dyn FnMut(&str),
    stage: &mut dyn FnMut(Stage),
    stopped_it: &Cell<Stop>,
) -> R<Curve> {
    let stopped = || -> R<()> {
        if cancel.load(Ordering::SeqCst) {
            Err(stopped_text().into())
        } else {
            Ok(())
        }
    };
    // read before any noise: a speaker that can't say is saved as unknown, and the measurement goes on
    let software = crate::domain::check::scrub(&sp.software().unwrap_or_default());
    let mut mic = open_mic()?;
    log(&msg!("measure-log-mic", name = mic.name().to_string(), rate = mic.rate().to_string()));
    // a pass with less than one analysis window gives no frames and then "0 bands changed": refuse before anything is touched
    let least = crate::domain::measurement::least_pass_secs(mic.rate());
    if o.secs < least {
        return Err(msg!("measure-pass-too-short", secs = format!("{:.1}", o.secs), rate = mic.rate().to_string(), least = format!("{least:.1}"), flag = "--secs").into());
    }
    // The microphone is open first, so one that won't open never costs the person their music. What plays is stopped before
    // the quiet room is recorded: music in it would count as the room's noise. The note a killed run needs, with the
    // source in it, was saved before `run` was called.
    quiet_the_room(sp, before, prev_uri, stopped_it, cancel, log)?;
    log(&msg!("measure-log-silence", secs = format!("{:.0}", o.secs)));
    stage(Stage::Quiet);
    let floor = mic.capture_or_stop(o.secs, cancel);
    stopped()?;
    if floor.iter().all(|&s| s == 0.0) {
        return Err(mic_blocked().into());
    }
    if (floor.len() as f64) < 0.8 * o.secs * f64::from(mic.rate()) {
        return Err(short_quiet().into());
    }
    log(&msg!("measure-log-noise", db = format!("{:.1}", rms_db(&floor))));
    stopped()?;

    let vol = measurement_volume(o.vol, before.volume);
    sp.write(Setting::Volume, Value::Level(vol))?;
    let change = o.change;
    // the null test changes nothing but the volume, so what the passes show is the method alone
    if !o.null {
        sp.write(change.setting, change.second)?;
    }
    // generous slack: the speaker may take a while to start and buffer
    let total = noise_seconds(o) + 15.0;
    let wav = wav_bytes(&pink((total * WAV_SR as f64) as usize, WAV_SR), WAV_SR);
    let served = host.serve_bytes("pink.wav", wav, &sp.player().address)?;
    sp.play_url(served.url(), "sonostune test noise")?;
    if !wait_playing(sp, start_wait()) {
        // the speaker never asked for the noise: it can't reach this device (a guest network, or a router that keeps devices apart)
        return Err(if served.first_fetch_ms() == 0 { msg!("measure-cant-reach") } else { msg!("measure-no-start") }.into());
    }
    nap(o.lead, cancel);

    let (mut on, mut off) = (Vec::new(), Vec::new());
    for i in 0..o.pairs {
        for setting in [true, false] {
            stopped()?;
            if !o.null {
                sp.write(change.setting, change.at(setting))?;
            }
            let (n, state) = (i * 2 + if setting { 1 } else { 2 }, if o.null { msg!("measure-shown-same") } else { change.shown(change.at(setting)) });
            let total = o.pairs * 2;
            // said before listening, so the line always matches what the speaker is doing now
            stage(Stage::Noise { n, total });
            log(&msg!("measure-log-pass", n = n.to_string(), total = total.to_string(), name = change.setting.name(), state = state.as_str()));
            nap(o.settle, cancel);
            stopped()?;
            let seg = mic.capture_or_stop(o.secs, cancel);
            stopped()?;
            let short = (seg.len() as f64) < 0.8 * o.secs * f64::from(mic.rate());
            if short || rms_db(&seg) < rms_db(&floor) + 3.0 {
                return Err(too_quiet().into());
            }
            log(&msg!("measure-log-heard", n = n.to_string(), total = total.to_string(), name = change.setting.name(), state = state.as_str(), db = format!("{:.1}", rms_db(&seg))));
            if setting {
                on.push(seg)
            } else {
                off.push(seg)
            }
        }
    }
    drop(served);
    let _ = sp.stop();

    stage(Stage::Analysing);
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
        change,
        dials: dials_of(before),
        software,
        room: sp.player().uuid.clone(),
        seat: String::new(), file: None,
    })
}

/// What the run saw of the speaker stopping, for the words at the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    /// Nothing was stopped: the source was not playing, or it is a TV that sends no sound.
    Not,
    /// The speaker was asked to stop and it was not seen to: the state could not be read, or the run was stopped first.
    Unconfirmed,
    /// The speaker was asked to stop and was seen to be stopped (or the TV sound was seen to be gone).
    Seen,
}

/// Stop what plays, so the quiet room is recorded without it. A source that goes on after the stop is refused: a floor
/// with sound in it would be taken for a quiet room. On the TV input the speaker says PLAYING whether or not the TV
/// sends sound, so there it is the format the TV sends that counts (read again: the state from the start can be old):
/// a silent TV needs no stop and is never refused. Anywhere else it is the transport. A speaker that can't be asked
/// (before or after the stop, the transport or the TV format) is asked to stop anyway and not refused, because it is not
/// known to be playing; `stopped_it` then says it was not seen. `prev_uri` is what played when the run started, for the
/// words when the source can't be read again.
fn quiet_the_room(sp: &dyn Speaker, before: &State, prev_uri: &str, stopped_it: &Cell<Stop>, cancel: &AtomicBool, log: &mut dyn FnMut(&str)) -> R<()> {
    let media = sp.media().ok();
    let on_tv = before.caps.tv && media.as_ref().map_or(before.now_is_tv, |m| is_tv(&m.uri));
    // Some(true): sound still comes in. None: the speaker can't say. Before the stop the state from the start stands in
    // for a TV format that can't be read; after it, what is not read is not known.
    let sounding = |first: bool| -> Option<bool> {
        if on_tv {
            let format = match sp.input_format() {
                Ok(f) => f,
                Err(_) if first => before.format,
                Err(_) => return None,
            };
            Some(!matches!(format.family(), Family::Silent))
        } else {
            sp.transport().ok().map(|t| t == "PLAYING" || t == "TRANSITIONING")
        }
    };
    let known = match sounding(true) {
        Some(false) => return Ok(()),
        other => other.is_some(),
    };
    let uri = media.map(|m| m.uri).unwrap_or_else(|| prev_uri.to_string());
    let (kind, name) = source_kind(&uri);
    let name = clean_text(&name);
    log(&msg!("measure-log-stopping", kind = kind, source = name.as_str()));
    // a stop that fails is judged by what the speaker does next, not by the answer
    let _ = sp.stop();
    stopped_it.set(Stop::Unconfirmed);
    if !known {
        return Ok(());
    }
    let end = Instant::now() + stop_wait();
    loop {
        match sounding(false) {
            Some(false) => {
                stopped_it.set(Stop::Seen);
                return Ok(());
            }
            None => return Ok(()),
            Some(true) => {}
        }
        if cancel.load(Ordering::SeqCst) {
            return Ok(());
        }
        if Instant::now() >= end {
            // refused: the words are the error's, not the closing lines'
            stopped_it.set(Stop::Not);
            return Err(msg!("measure-wont-stop", kind = kind, source = name.as_str()).into());
        }
        sleep(Duration::from_millis(100));
    }
}

/// How long the speaker has to stop what it plays.
fn stop_wait() -> Duration {
    if cfg!(test) {
        Duration::from_millis(300)
    } else {
        Duration::from_secs(4)
    }
}

/// How long the speaker has to start playing the noise.
fn start_wait() -> Duration {
    if cfg!(test) {
        Duration::from_millis(300)
    } else {
        Duration::from_secs(8)
    }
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
    use crate::domain::{AudioFormat, Capabilities, Trueplay};
    use std::sync::{Arc, Mutex};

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
        assert_eq!(e.to_string(), stopped_text());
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
    fn the_stages_come_in_order_without_a_number_of_decibels() {
        let (sp, store, host) = (FakeSpeaker::new(), MemStore::default(), FakeHost::default());
        let mut stages = Vec::new();
        let mut lines = Vec::new();
        measure_staged(&sp, &host, &store, &mut mic, &quick(), &AtomicBool::new(false), &mut |l| lines.push(l.to_string()), &mut |s| stages.push(s)).unwrap();
        // two pairs: four passes, after the quiet room
        let noise = |n| Stage::Noise { n, total: 4 };
        assert_eq!(stages, vec![Stage::Quiet, noise(1), noise(2), noise(3), noise(4), Stage::Analysing, Stage::PuttingBack]);
        assert!(lines.iter().any(|l| l.contains("dBFS")), "the command line still gets its numbers");
        // a run that is stopped before the first pass says only that it listened
        let cancel = AtomicBool::new(false);
        let mut seen = Vec::new();
        let e = measure_staged(&sp, &host, &store, &mut mic, &quick(), &cancel, &mut |_| cancel.store(true, Ordering::SeqCst), &mut |s| seen.push(s)).unwrap_err();
        assert!(!e.to_string().is_empty());
        assert_eq!(seen, vec![Stage::Quiet, Stage::PuttingBack], "listened once, then went straight to putting back");
    }

    #[test]
    fn mic_check_tells_a_working_mic_from_a_blocked_one() {
        let ok = mic_check(&mut FakeMic::default(), 0.2).unwrap();
        assert!(ok.contains("Fake Mic") && ok.contains("48000 Hz"), "{ok}");
        let blocked = mic_check(&mut FakeMic { silent: true, ..FakeMic::default() }, 0.2).unwrap_err();
        assert_eq!(blocked.to_string(), mic_blocked());
    }

    #[test]
    fn a_measurement_keeps_where_the_sub_bass_and_treble_were() {
        let (sp, store, host) = (FakeSpeaker::new(), MemStore::default(), FakeHost::default());
        sp.edit(|s| {
            s.sub = 3;
            s.bass = -2;
            s.treble = 4;
        });
        let c = measure(&sp, &host, &store, &mut mic, &quick(), &AtomicBool::new(false), &mut |_| {}).unwrap();
        assert_eq!(c.dials, vec![(Setting::Sub, 3), (Setting::Bass, -2), (Setting::Treble, 4)]);
        // a speaker without a sub leaves the sub out
        let bar = FakeSpeaker::new().without_surrounds_or_sub();
        bar.edit(|s| s.bass = 1);
        let c = measure(&bar, &host, &store, &mut mic, &quick(), &AtomicBool::new(false), &mut |_| {}).unwrap();
        assert!(c.dials.iter().all(|(s, _)| *s != Setting::Sub) && c.dials.contains(&(Setting::Bass, 1)), "{:?}", c.dials);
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
        assert!(last.contains("Trueplay on") && last.contains("volume 60") && last.contains("source TV"), "{last}");
    }

    #[test]
    fn a_measurement_keeps_the_software_version_and_an_update_is_told_before_the_next_one() {
        use crate::app::update_notice::check;
        let (sp, store, host) = (FakeSpeaker::new(), MemStore::default(), FakeHost::default());
        sp.edit(|s| s.volume = 30);
        sp.set_software(Some("98.1-83231 (16.2)"));
        let first = measure(&sp, &host, &store, &mut mic, &quick(), &AtomicBool::new(false), &mut |_| {}).unwrap();
        assert_eq!(first.software, "98.1-83231 (16.2)");
        assert_eq!(check(&sp, &store, &store), None, "nothing changed yet");
        // the speaker updates: it is told, and nothing was played or switched by telling
        sp.set_software(Some("99.9-12345 (17.0)"));
        let writes = sp.writes().len();
        let update = check(&sp, &store, &store).expect("the update is told");
        assert_eq!((update.before.as_str(), update.after.as_str()), ("98.1-83231 (16.2)", "99.9-12345 (17.0)"));
        assert_eq!(sp.writes().len(), writes);
        assert_eq!(store.curve_count(), 1, "no measurement was made by itself");
        // measured again: saved with the new version, compared with the old one, and the notice is over
        let second = measure(&sp, &host, &store, &mut mic, &quick(), &AtomicBool::new(false), &mut |_| {}).unwrap();
        assert_eq!(second.software, "99.9-12345 (17.0)");
        assert_eq!(check(&sp, &store, &store), None);
        let compared = crate::app::compare::compare_saved(&store, None, crate::domain::compare::Which::TrueplayOn).unwrap();
        assert!(compared.software_note.is_some_and(|n| n.contains("98.1-83231") && n.contains("99.9-12345")));
    }

    #[test]
    fn a_speaker_that_cannot_say_its_version_is_still_measured() {
        let (sp, store, host) = (FakeSpeaker::new(), MemStore::default(), FakeHost::default());
        let c = measure(&sp, &host, &store, &mut mic, &quick(), &AtomicBool::new(false), &mut |_| {}).unwrap();
        assert_eq!(c.software, "");
        assert_eq!(store.curve_count(), 1);
    }

    #[test]
    fn a_seat_is_kept_with_the_result_and_the_speaker_is_put_back() {
        let (sp, store, host) = (FakeSpeaker::new(), MemStore::default(), FakeHost::default());
        sp.edit(|s| s.volume = 30);
        let o = Opts { seat: "Sofa".into(), ..quick() };
        let c = measure(&sp, &host, &store, &mut mic, &o, &AtomicBool::new(false), &mut |_| {}).unwrap();
        assert_eq!(c.seat, "Sofa");
        assert_eq!(store.curves(1)[0].seat, "Sofa", "what is saved has the seat too");
        assert_eq!((sp.state().volume, sp.state().trueplay), (30, Trueplay::On));
        // without a seat the result has none
        let plain = measure(&sp, &host, &store, &mut mic, &quick(), &AtomicBool::new(false), &mut |_| {}).unwrap();
        assert_eq!(plain.seat, "");
    }

    #[test]
    fn a_seat_run_that_stops_or_fails_still_puts_everything_back_and_saves_nothing() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.volume = 30);
        let o = Opts { seat: "Sofa".into(), ..quick() };
        let cancel = AtomicBool::new(false);
        let e = measure(&sp, &FakeHost::default(), &store, &mut mic, &o, &cancel, &mut |l| {
            if l.starts_with("pass 1/") {
                cancel.store(true, Ordering::SeqCst);
            }
        })
        .unwrap_err();
        assert_eq!(e.to_string(), stopped_text());
        let failing = FakeHost { fail: true, ..FakeHost::default() };
        assert!(measure(&sp, &failing, &store, &mut mic, &o, &AtomicBool::new(false), &mut |_| {}).is_err());
        assert_eq!((sp.state().volume, sp.state().trueplay), (30, Trueplay::On));
        assert_eq!(store.curve_count(), 0);
    }

    #[test]
    fn a_seat_name_that_was_not_cleaned_is_refused_before_anything_is_touched() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let writes = sp.writes().len();
        for bad in ["  Sofa", "a\nb", &"x".repeat(41)] {
            let o = Opts { seat: bad.into(), ..quick() };
            let e = measure(&sp, &FakeHost::default(), &store, &mut mic, &o, &AtomicBool::new(false), &mut |_| {}).unwrap_err();
            assert!(e.to_string().contains("sonostune measure --seat"), "{e}");
        }
        assert_eq!(sp.writes().len(), writes);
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
    fn a_test_without_a_change_changes_nothing_on_the_speaker_but_the_volume_and_saves_nothing() {
        let (sp, store, host) = (FakeSpeaker::new(), MemStore::default(), FakeHost::default());
        sp.edit(|s| {
            s.volume = 30;
            s.trueplay = Trueplay::Off;
        });
        let mut lines = Vec::new();
        let c = measure(&sp, &host, &store, &mut mic, &Opts { null: true, ..quick() }, &AtomicBool::new(false), &mut |l| lines.push(l.to_string())).unwrap();
        assert!(sp.values_written(Setting::Trueplay).is_empty(), "nothing was switched, so nothing is written back: {:?}", sp.values_written(Setting::Trueplay));
        assert!(lines.iter().any(|l| l.starts_with("pass 1/4") && l.contains("as it is")), "{lines:?}");
        assert_eq!((sp.state().volume, sp.state().trueplay), (30, Trueplay::Off));
        assert!(c.file.is_none() && store.curve_count() == 0, "a check of the method is not a measurement of the room");
        assert_eq!(store.note_count(), 0);
        assert!(!c.bands.is_empty() && c.bands.iter().all(|b| b.diff_db.is_finite()), "there is something to read the answer from");
        let said = null_verdict(&c);
        assert!((said.contains(" Hz to ") && said.contains("repeated steadily")) || said.contains("did not agree"), "{said}");
    }

    #[test]
    fn a_test_without_a_change_is_put_back_on_every_way_out() {
        for way in ["stopped", "failed", "crashed"] {
            let (sp, store) = (FakeSpeaker::new(), MemStore::default());
            sp.edit(|s| {
                s.volume = 25;
                s.trueplay = Trueplay::On;
            });
            let host = FakeHost { fail: way == "failed", ..FakeHost::default() };
            let cancel = AtomicBool::new(false);
            let mut boom = || -> R<Box<dyn Microphone>> { panic!("a bug in the microphone code") };
            let mut quiet = mic;
            let m: &mut dyn FnMut() -> R<Box<dyn Microphone>> = if way == "crashed" { &mut boom } else { &mut quiet };
            let _ = measure(&sp, &host, &store, m, &Opts { null: true, ..quick() }, &cancel, &mut |l| {
                if way == "stopped" && l.starts_with("pass 1/") {
                    cancel.store(true, Ordering::SeqCst);
                }
            });
            assert_eq!((sp.state().volume, sp.state().trueplay), (25, Trueplay::On), "{way}");
            assert_eq!(store.note_count(), 0, "{way}");
            assert_eq!(store.curve_count(), 0, "{way}");
        }
    }

    #[test]
    fn leaving_the_screen_mid_measurement_puts_everything_back() {
        use crate::app::leave::Registry;
        let reg: &'static Registry = Box::leak(Box::new(Registry::new()));
        let (sp, store, host) = (FakeSpeaker::new(), MemStore::default(), FakeHost::default());
        sp.edit(|s| {
            s.volume = 33;
            s.trueplay = Trueplay::On;
        });
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let running = reg.register(&cancel);
        let mut left = None;
        let e = measure(&sp, &host, &store, &mut mic, &quick(), &cancel, &mut |l| {
            if l.starts_with("pass 2/") {
                // onStop: the window goes off the screen while the noise plays
                left = Some(reg.leave(Duration::ZERO));
            }
        })
        .unwrap_err();
        drop(running);
        assert_eq!(left.map(|l| l.stopped), Some(1));
        assert_eq!(e.to_string(), stopped_text());
        assert_eq!((sp.state().volume, sp.state().trueplay), (33, Trueplay::On));
        assert_eq!(sp.media().unwrap().uri, sp.player().tv_uri(), "back on the TV input, not on the noise");
        assert_eq!((store.note_count(), store.curve_count()), (0, 0));
        assert_eq!(reg.running(), 0);
    }

    #[test]
    fn a_speaker_that_never_asks_for_the_noise_gets_the_plain_message_about_the_network() {
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let host = FakeHost { unreachable: true, ..FakeHost::default() };
        sp.stays_stopped(true);
        sp.edit(|s| {
            s.volume = 22;
            s.transport = "STOPPED".into();
        });
        let e = measure(&sp, &host, &store, &mut mic, &quick(), &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string();
        assert!(e.contains("can't reach this device") && e.contains("guest network") && e.contains("try again"), "{e}");
        assert!(!e.contains("firewall"), "{e}");
        assert_eq!(sp.state().volume, 22, "put back");
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_speaker_that_fetched_the_noise_but_never_played_it_keeps_the_old_message() {
        let (sp, store, host) = (FakeSpeaker::new(), MemStore::default(), FakeHost::default());
        sp.stays_stopped(true);
        sp.edit(|s| s.transport = "STOPPED".into());
        let e = measure(&sp, &host, &store, &mut mic, &quick(), &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string();
        assert!(e.contains("never started playing the test noise"), "{e}");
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
        assert!(preflight(&ok, room, false, false, &Change::trueplay()).is_ok());
        let untuned = State { trueplay: Trueplay::NotTuned, ..ok.clone() };
        assert!(!preflight(&untuned, room, true, false, &Change::trueplay()).unwrap_err().can_force, "--force can't measure what isn't there");
        let muted = State { mute: true, ..ok.clone() };
        assert!(preflight(&muted, room, true, false, &Change::trueplay()).unwrap_err().why.contains("muted"));
        let why = preflight(&muted, room, true, false, &Change::trueplay()).unwrap_err().why;
        assert!(why.contains("sonostune unmute") && why.contains("Tap muted in the window"), "{why}");
        // the phone has neither a window nor a command line
        let phone = msg!("measure-muted-phone");
        assert!(phone.contains("Tap muted") && !phone.contains("sonostune") && !phone.contains("window") && !msg!("blind-muted-phone").contains("window"));
        let tv_on = State { format: AudioFormat(59), ..ok.clone() };
        assert!(preflight(&tv_on, room, false, false, &Change::trueplay()).unwrap_err().can_force);
        assert!(preflight(&tv_on, room, true, false, &Change::trueplay()).is_ok());
        let music = State { transport: "PLAYING".into(), now: "Some Artist · Some Song".into(), ..ok.clone() };
        assert!(preflight(&music, room, false, false, &Change::trueplay()).unwrap_err().why.contains("Some Song"));
        let tv_idle = State { transport: "PLAYING".into(), now: "TV".into(), now_is_tv: true, ..ok };
        assert!(preflight(&tv_idle, room, false, false, &Change::trueplay()).is_ok());
    }

    fn names(n: &[&str]) -> Vec<String> {
        n.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_layout_that_could_not_be_read_is_refused_not_taken_for_a_room_on_its_own() {
        let unknown = State { trueplay: Trueplay::On, layout_unread: true, ..Default::default() };
        for (force, ungroup) in [(false, false), (true, false), (false, true), (true, true)] {
            let b = preflight(&unknown, "Living Room", force, ungroup, &Change::trueplay()).unwrap_err();
            assert_eq!(b.why, "Couldn't check whether Living Room is grouped with other rooms. Check the network, then try again.");
            assert!(!b.can_force && !b.can_ungroup, "neither --force nor --ungroup is the way out: it is the network");
            assert!(preflight_null(&unknown, "Living Room", force, ungroup).is_err());
        }
        let alone = State { trueplay: Trueplay::On, ..Default::default() };
        assert!(preflight(&alone, "Living Room", false, false, &Change::trueplay()).is_ok(), "a room that is alone is fine");
    }

    #[test]
    fn a_grouped_room_is_refused_even_with_force() {
        let room = "Living Room";
        let grouped = |n: &[&str]| State { trueplay: Trueplay::On, grouped_with: names(n), ..Default::default() };
        for force in [false, true] {
            let b = preflight(&grouped(&["Kitchen"]), room, force, false, &Change::trueplay()).unwrap_err();
            assert!(!b.can_force, "--force can't play noise in other people's rooms");
            assert_eq!(b.why, "Living Room is grouped with Kitchen. Add --ungroup to take it out of the group for the measurement and put it back after, or run sonostune ungroup first. Then try again.");
        }
        assert!(preflight(&grouped(&["Kitchen", "Office"]), room, false, false, &Change::trueplay()).unwrap_err().why.contains("grouped with Kitchen and Office."));
        assert!(preflight(&grouped(&["Kitchen", "Office", "Den"]), room, false, false, &Change::trueplay()).unwrap_err().why.contains("grouped with Kitchen, Office and Den."));
        assert!(preflight(&grouped(&[]), room, false, false, &Change::trueplay()).is_ok());
    }

    /// Refused, and the speaker never heard from us: nothing written, nothing played.
    fn assert_untouched(sp: &FakeSpeaker, store: &MemStore, uri: &str) {
        assert!(sp.writes().is_empty(), "wrote {:?}", sp.writes());
        assert_eq!(sp.state().transport, "PLAYING", "nothing was stopped or started");
        assert_eq!(sp.media().unwrap().uri, uri, "the source was not touched");
        assert_eq!(store.curve_count(), 0);
    }

    #[test]
    fn a_ceiling_lowered_during_a_measurement_holds_the_volume_that_is_put_back() {
        let run = |at_pass_1: &dyn Fn(&MemStore, &FakeSpeaker)| {
            let (sp, store, host) = (FakeSpeaker::new(), MemStore::default(), FakeHost::default());
            sp.edit(|s| s.volume = 30);
            store.save_ceilings(&crate::domain::ceiling::with(&[], &sp.player().uuid, "Fake Room", Some(50))).unwrap();
            let mut mic = mic;
            let mut lines = Vec::new();
            measure(&sp, &host, &store, &mut mic, &quick(), &AtomicBool::new(false), &mut |l| {
                if l.starts_with("pass 1/") {
                    at_pass_1(&store, &sp);
                }
                lines.push(l.to_string());
            })
            .unwrap();
            (sp.state().volume, store.note_count(), lines.join(" "))
        };
        // lowered to 20 while it ran: back at 20, not at 30, and nothing says it is back at 30
        let (volume, notes, said) = run(&|store, sp| store.save_ceilings(&crate::domain::ceiling::with(&[], &sp.player().uuid, "Fake Room", Some(20))).unwrap());
        assert_eq!((volume, notes), (20, 0), "{said}");
        assert!(!said.contains("differs"), "{said}");
        // a ceiling above the volume changes nothing
        let (volume, _, said) = run(&|store, sp| store.save_ceilings(&crate::domain::ceiling::with(&[], &sp.player().uuid, "Fake Room", Some(80))).unwrap());
        assert_eq!(volume, 30, "{said}");
        // the file can't be read at the end: it still goes back, to the volume it had under the ceiling seen at the start
        let (volume, notes, said) = run(&|store, _| store.fail_ceiling_loads.store(true, std::sync::atomic::Ordering::SeqCst));
        assert_eq!((volume, notes), (30, 0), "{said}");
    }

    #[test]
    fn a_ceiling_file_that_cannot_be_read_at_the_end_holds_the_volume_under_the_ceiling_seen_at_the_start() {
        // the room is at 30, the ceiling at the start 25, the measurement at 20 (under it): the volume goes back, but to 25
        let (sp, store, host) = (FakeSpeaker::new(), MemStore::default(), FakeHost::default());
        sp.edit(|s| s.volume = 30);
        store.save_ceilings(&crate::domain::ceiling::with(&[], &sp.player().uuid, "Fake Room", Some(25))).unwrap();
        let mut mic = mic;
        let mut said = Vec::new();
        measure(&sp, &host, &store, &mut mic, &Opts { vol: Some(20), ..quick() }, &AtomicBool::new(false), &mut |l| {
            if l.starts_with("pass 1/") {
                store.fail_ceiling_loads.store(true, std::sync::atomic::Ordering::SeqCst);
            }
            said.push(l.to_string());
        })
        .unwrap();
        assert_eq!((sp.state().volume, store.note_count()), (25, 0), "{}", said.join(" "));
    }

    #[test]
    fn a_room_with_a_ceiling_under_the_measurement_volume_is_refused_before_any_noise() {
        let (sp, store, host) = (FakeSpeaker::new(), MemStore::default(), FakeHost::default());
        let uri = sp.media().unwrap().uri;
        sp.edit(|s| s.volume = 30);
        let list = crate::domain::ceiling::with(&[], &sp.player().uuid, "Fake Room", Some(20));
        store.save_ceilings(&list).unwrap();
        let mut mic = mic;
        let e = measure(&sp, &host, &store, &mut mic, &quick(), &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string();
        assert!(e.contains("ceiling for Fake Room is 20") && e.contains("needs 30") && e.contains("sonostune ceiling off") && e.contains("Nothing was played"), "{e}");
        assert_untouched(&sp, &store, &uri);
        assert_eq!(sp.state().volume, 30, "the volume was never raised");
    }

    #[test]
    fn a_measurement_is_refused_when_the_ceilings_cannot_be_read() {
        let (sp, store, host) = (FakeSpeaker::new(), MemStore::default(), FakeHost::default());
        let uri = sp.media().unwrap().uri;
        sp.edit(|s| s.volume = 30);
        store.fail_ceiling_loads.store(true, std::sync::atomic::Ordering::SeqCst);
        let mut mic = mic;
        let e = measure(&sp, &host, &store, &mut mic, &quick(), &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string();
        assert!(e.contains("ceilings.txt"), "{e}");
        assert_untouched(&sp, &store, &uri);
    }

    #[test]
    fn a_test_without_a_change_may_run_in_a_room_that_was_never_tuned_and_a_measurement_may_not() {
        let (sp, store, host) = (FakeSpeaker::new(), MemStore::default(), FakeHost::default());
        sp.edit(|s| {
            s.trueplay = Trueplay::NotTuned;
            s.volume = 30;
        });
        let o = Opts { change: Change::levels(Setting::Sub, 0, 4).unwrap(), ..quick() };
        let null = measure(&sp, &host, &store, &mut mic, &Opts { null: true, ..o }, &AtomicBool::new(false), &mut |_| {});
        assert!(null.is_ok(), "{:?}", null.err().map(|e| e.to_string()));
        assert_eq!(sp.state().volume, 30);
        let st = sp.state();
        assert!(preflight(&st, "Room", false, false, &Change::trueplay()).is_err(), "a measurement of Trueplay still needs a tuned room");
        assert!(preflight_null(&st, "Room", false, false).is_ok());
    }

    #[test]
    fn a_test_without_a_change_runs_with_the_default_setting_in_a_room_that_was_never_tuned() {
        let (sp, store, host) = (FakeSpeaker::new(), MemStore::default(), FakeHost::default());
        sp.edit(|s| {
            s.trueplay = Trueplay::NotTuned;
            s.volume = 30;
        });
        let c = measure(&sp, &host, &store, &mut mic, &Opts { null: true, ..quick() }, &AtomicBool::new(false), &mut |_| {});
        assert!(c.is_ok(), "{:?}", c.err().map(|e| e.to_string()));
        assert_eq!((sp.state().volume, sp.state().trueplay), (30, Trueplay::NotTuned));
        assert!(sp.values_written(Setting::Trueplay).is_empty(), "Trueplay was never written");
        assert_eq!(store.note_count(), 0);
        // and a measurement of Trueplay in that room is still refused
        let e = measure(&sp, &host, &store, &mut mic, &quick(), &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string();
        assert!(e.contains("no Trueplay tuning") && e.contains("Tune it in the Sonos app"), "{e}");
    }

    #[test]
    fn a_stop_that_came_before_the_room_left_its_group_changes_nothing() {
        let (sp, store, host) = (follower(), MemStore::default(), FakeHost::default());
        let uri = sp.media().unwrap().uri;
        let mut mic = mic;
        let e = measure(&sp, &host, &store, &mut mic, &ungrouping(), &AtomicBool::new(true), &mut |_| {}).unwrap_err().to_string();
        assert_eq!(e, stopped_text());
        assert_untouched(&sp, &store, &uri);
        assert_eq!(store.note_count(), 0, "no note for a run that never started");
        assert!(sp.changes().is_empty(), "the room never left its group: {:?}", sp.changes());
    }

    #[test]
    fn a_grouped_room_is_not_measured() {
        let (sp, store, host) = (FakeSpeaker::new(), MemStore::default(), FakeHost::default());
        let uri = sp.media().unwrap().uri;
        sp.edit(|s| s.grouped_with = names(&["Kitchen"]));
        let mut mic = mic;
        let o = Opts { force: true, ..quick() };
        let e = measure(&sp, &host, &store, &mut mic, &o, &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string();
        assert_eq!(e, "Fake Room is grouped with Kitchen. Add --ungroup to take it out of the group for the measurement and put it back after, or run sonostune ungroup first. Then try again.");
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
        let e = measure(&sp, &host, &store, &mut mic, &quick(), &AtomicBool::new(false), &mut |_| {}).unwrap_err();
        assert!(e.downcast_ref::<StillGrouped>().is_some(), "a typed refusal, so the window can say it in its own words");
        let e = e.to_string();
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
        // the read already says the layout is unknown, so the refusal comes before the second question and its log line
        assert!(!lines.iter().any(|l| l.starts_with("pass")), "no pass was run: {lines:?}");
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

    // ---- measuring a grouped room with --ungroup

    fn p(room: &str, uuid: &str) -> crate::domain::Player {
        let address = match uuid {
            "RINCON_K" => "192.0.2.20",
            "RINCON_O" => "192.0.2.21",
            ME => "192.0.2.49",
            _ => "192.0.2.9",
        };
        crate::domain::Player { address: address.into(), uuid: uuid.into(), room: room.into() }
    }

    const ME: &str = "RINCON_FAKE01400";

    /// "Fake Room" follows Kitchen; Office follows Kitchen too.
    fn follower() -> FakeSpeaker {
        let sp = FakeSpeaker::new();
        sp.edit(|s| {
            s.volume = 60;
            s.grouped_with = names(&["Kitchen", "Office"]);
        });
        sp.set_layout_rooms(vec![p("Fake Room", ME), p("Kitchen", "RINCON_K"), p("Office", "RINCON_O")]);
        sp.set_coordinator(ME, "RINCON_K");
        sp.set_coordinator("RINCON_O", "RINCON_K");
        sp.will_group_with(&["Kitchen", "Office"]);
        // the devices at the addresses in the layout are still those rooms
        sp.knows("192.0.2.20", "RINCON_K");
        sp.knows("192.0.2.21", "RINCON_O");
        sp
    }

    /// "Fake Room" leads; Kitchen and Office follow it.
    fn leader() -> FakeSpeaker {
        let sp = follower();
        sp.set_coordinator(ME, ME);
        sp.set_coordinator("RINCON_K", ME);
        sp.set_coordinator("RINCON_O", ME);
        sp
    }

    fn ungrouping() -> Opts {
        Opts { ungroup: true, ..quick() }
    }

    /// Run a measurement with --ungroup. `stop`: press stop during the first pass.
    fn run_grouped(sp: &FakeSpeaker, host: &FakeHost, mic: &mut dyn FnMut() -> R<Box<dyn Microphone>>, stop: bool) -> (R<Curve>, Vec<String>, MemStore) {
        let store = MemStore::default();
        let cancel = AtomicBool::new(false);
        let mut lines = Vec::new();
        let r = measure(sp, host, &store, mic, &ungrouping(), &cancel, &mut |l| {
            lines.push(l.to_string());
            if stop && l.starts_with("pass 1/") {
                cancel.store(true, Ordering::SeqCst);
            }
        });
        (r, lines, store)
    }

    /// The follower is back with Kitchen, after volume and Trueplay were put back.
    fn assert_follower_back(sp: &FakeSpeaker) {
        assert_eq!(sp.changes(), ["leave", "join RINCON_K"]);
        assert_eq!(sp.coordinator_of(ME).unwrap(), "RINCON_K");
        assert_eq!(sp.joined_at(), [(60, Trueplay::On)], "the group came back last, after volume and Trueplay");
        assert_eq!(sp.grouped_with().unwrap(), names(&["Kitchen", "Office"]));
        let st = sp.state();
        assert_eq!((st.volume, st.trueplay), (60, Trueplay::On));
    }

    fn assert_leader_back(sp: &FakeSpeaker) {
        assert_eq!(sp.changes(), ["leave", "RINCON_K joins RINCON_FAKE01400", "RINCON_O joins RINCON_FAKE01400"]);
        for m in ["RINCON_K", "RINCON_O"] {
            assert_eq!(sp.coordinator_of(m).unwrap(), ME, "{m} follows the room again");
        }
        assert_eq!(sp.coordinator_of(ME).unwrap(), ME);
        assert_eq!(sp.joined_at(), [(60, Trueplay::On), (60, Trueplay::On)]);
        assert_eq!(sp.state().volume, 60);
    }

    #[test]
    fn a_grouped_room_measures_alone_and_the_group_comes_back_when_finished() {
        let (sp, host) = (follower(), FakeHost::default());
        let (r, lines, store) = run_grouped(&sp, &host, &mut mic, false);
        let c = r.unwrap();
        assert!(c.file.is_some() && store.curve_count() == 1);
        assert_follower_back(&sp);
        assert!(lines.iter().any(|l| l.contains("taking Fake Room out of its group")), "{lines:?}");
        assert!(lines.last().unwrap().contains("group back, Fake Room plays with Kitchen"), "{lines:?}");
    }

    #[test]
    fn the_group_comes_back_when_the_measurement_is_stopped() {
        let (sp, host) = (follower(), FakeHost::default());
        let (r, _, store) = run_grouped(&sp, &host, &mut mic, true);
        assert_eq!(r.unwrap_err().to_string(), stopped_text());
        assert_follower_back(&sp);
        assert_eq!(store.curve_count(), 0);
    }

    #[test]
    fn the_group_comes_back_when_the_measurement_fails() {
        let (sp, host) = (follower(), FakeHost { fail: true, ..FakeHost::default() });
        let (r, _, _) = run_grouped(&sp, &host, &mut mic, false);
        assert!(r.unwrap_err().to_string().contains("serve"));
        assert!(sp.volumes_written().contains(&40), "it got as far as the noise");
        assert_follower_back(&sp);
    }

    #[test]
    fn the_group_comes_back_after_a_crash() {
        let (sp, host) = (follower(), FakeHost::default());
        let mut boom = || -> R<Box<dyn Microphone>> { panic!("a bug in the microphone code") };
        let (r, _, _) = run_grouped(&sp, &host, &mut boom, false);
        assert!(r.unwrap_err().to_string().contains("internal error"));
        assert_follower_back(&sp);
    }

    #[test]
    fn a_room_that_led_its_group_gets_its_rooms_back_on_every_way_out() {
        for way in ["finished", "stopped", "failed", "crashed"] {
            let sp = leader();
            let host = FakeHost { fail: way == "failed", ..FakeHost::default() };
            let mut boom = || -> R<Box<dyn Microphone>> { panic!("a bug") };
            let mut quiet = mic;
            let m: &mut dyn FnMut() -> R<Box<dyn Microphone>> = if way == "crashed" { &mut boom } else { &mut quiet };
            let (r, lines, _) = run_grouped(&sp, &host, m, way == "stopped");
            assert!(lines.last().unwrap().contains("put back:"), "{way}: {lines:?}");
            assert_eq!(r.is_ok(), way == "finished", "{way}");
            assert_leader_back(&sp);
        }
    }

    #[test]
    fn a_group_that_cant_be_put_back_says_which_room_joins_again_and_how() {
        let (sp, host) = (follower(), FakeHost::default());
        sp.fail_join(true);
        let (r, lines, store) = run_grouped(&sp, &host, &mut mic, false);
        let e = r.unwrap_err().to_string();
        assert!(e.starts_with("The measurement is saved, but the group is not back."), "{e}");
        assert!(e.contains(&format!("Couldn't put Fake Room back with Kitchen. To join again, run: sonostune --room {} group {}", crate::app::regroup::shell_word("Fake Room"), crate::app::regroup::shell_word("Kitchen"))), "{e}");
        assert_eq!(store.curve_count(), 1, "the measurement itself is kept");
        assert_eq!(sp.state().volume, 60, "volume still went back");
        assert!(lines.last().unwrap().contains("group NOT restored"), "{lines:?}");

        let sp = leader();
        sp.fail_join(true);
        let (r, _, _) = run_grouped(&sp, &host, &mut mic, true);
        let e = r.unwrap_err().to_string();
        assert!(e.starts_with("Stopped before the end, so nothing was saved. Measure again whenever you like. Couldn't put Kitchen and Office back with Fake Room."), "{e}");
        assert!(e.contains(&format!("sonostune --room {k} group {f} and sonostune --room {o} group {f}", k = crate::app::regroup::shell_word("Kitchen"), f = crate::app::regroup::shell_word("Fake Room"), o = crate::app::regroup::shell_word("Office"))), "{e}");
    }

    #[test]
    fn a_room_that_cant_leave_is_left_as_it_was_and_nothing_plays() {
        let (sp, host) = (follower(), FakeHost::default());
        sp.fail_group_change(true);
        let (r, _, store) = run_grouped(&sp, &host, &mut mic, false);
        let e = r.unwrap_err().to_string();
        assert!(e.starts_with("Couldn't take Fake Room out of its group"), "{e}");
        assert!(e.ends_with("Fake Room is in its group."), "{e}");
        assert!(sp.writes().is_empty() && sp.changes().is_empty());
        assert_eq!(store.curve_count(), 0);

        // accepted, but it stayed in the group: the same
        let sp = follower();
        sp.stay_grouped(true);
        let (r, _, _) = run_grouped(&sp, &host, &mut mic, false);
        assert!(r.unwrap_err().to_string().contains("it stayed in the group"));
        assert!(sp.writes().is_empty());
        assert_eq!(sp.joined_at(), [], "still in its group, so nothing to join");
    }

    #[test]
    fn a_group_we_cant_describe_is_not_touched() {
        // the layout can't be read
        let (sp, host) = (follower(), FakeHost::default());
        sp.no_layout();
        let (r, _, _) = run_grouped(&sp, &host, &mut mic, false);
        assert!(r.unwrap_err().to_string().starts_with("Couldn't work out how Fake Room is grouped, so we can't put the group back afterwards."));
        assert!(sp.writes().is_empty() && sp.changes().is_empty());
        // the layout lists fewer rooms than the speaker says it plays with
        let sp = leader();
        sp.set_layout_rooms(vec![p("Fake Room", ME), p("Kitchen", "RINCON_K")]);
        let (r, _, _) = run_grouped(&sp, &host, &mut mic, false);
        assert!(r.unwrap_err().to_string().starts_with("Couldn't work out how Fake Room is grouped"));
        assert!(sp.writes().is_empty() && sp.changes().is_empty());
    }

    #[test]
    fn ungroup_on_a_room_that_is_alone_changes_nothing_about_groups() {
        let (sp, host) = (FakeSpeaker::new(), FakeHost::default());
        let (r, lines, _) = run_grouped(&sp, &host, &mut mic, false);
        r.unwrap();
        assert!(sp.changes().is_empty());
        assert!(!lines.last().unwrap().contains("group"), "{lines:?}");
    }

    #[test]
    fn saying_ungroup_lifts_only_the_group_refusal() {
        let grouped = State { trueplay: Trueplay::On, grouped_with: names(&["Kitchen"]), ..Default::default() };
        let b = preflight(&grouped, "Living Room", true, false, &Change::trueplay()).unwrap_err();
        assert!(b.can_ungroup && !b.can_force);
        assert!(b.why.contains("--ungroup"), "{}", b.why);
        assert!(preflight(&grouped, "Living Room", false, true, &Change::trueplay()).is_ok());
        let muted = State { mute: true, ..grouped.clone() };
        assert!(preflight(&muted, "Living Room", true, true, &Change::trueplay()).unwrap_err().why.contains("muted"));
        let untuned = State { trueplay: Trueplay::NotTuned, ..grouped };
        assert!(!preflight(&untuned, "Living Room", true, true, &Change::trueplay()).unwrap_err().can_ungroup);
    }

    #[test]
    fn a_crash_in_the_joining_still_says_which_rooms_to_join_again() {
        /// Joining panics; everything else is the fake.
        struct BoomOnJoin(FakeSpeaker);
        impl Speaker for BoomOnJoin {
            fn player(&self) -> &crate::domain::Player { self.0.player() }
            fn read(&self) -> R<State> { self.0.read() }
            fn write(&self, s: Setting, v: Value) -> R<()> { self.0.write(s, v) }
            fn input_format(&self) -> R<AudioFormat> { self.0.input_format() }
            fn media(&self) -> R<crate::domain::Media> { self.0.media() }
            fn set_media(&self, m: &crate::domain::Media) -> R<()> { self.0.set_media(m) }
            fn play_url(&self, u: &str, t: &str) -> R<()> { self.0.play_url(u, t) }
            fn play(&self) -> R<()> { self.0.play() }
            fn stop(&self) -> R<()> { self.0.stop() }
            fn transport(&self) -> R<String> { self.0.transport() }
            fn now_playing(&self) -> R<crate::domain::NowPlaying> { self.0.now_playing() }
            fn pause(&self) -> R<()> { self.0.pause() }
            fn next(&self) -> R<()> { self.0.next() }
            fn previous(&self) -> R<()> { self.0.previous() }
            fn seek(&self, to: std::time::Duration) -> R<()> { self.0.seek(to) }
            fn set_sleep_timer(&self, after: Option<std::time::Duration>) -> R<()> { self.0.set_sleep_timer(after) }
            fn sleep_timer(&self) -> R<Option<std::time::Duration>> { self.0.sleep_timer() }
            fn grouped_with(&self) -> R<Vec<String>> { self.0.grouped_with() }
            fn coordinator_of(&self, uuid: &str) -> R<String> { self.0.coordinator_of(uuid) }
            fn layout_rooms(&self) -> R<Vec<crate::domain::Player>> { self.0.layout_rooms() }
            fn join(&self, _: &str) -> R<()> { panic!("a bug in the joining") }
            fn join_room(&self, _: &crate::domain::Player, _: &str) -> R<()> { panic!("a bug in the joining") }
            fn leave(&self) -> R<()> { self.0.leave() }
        }
        let host = FakeHost::default();
        let sp = BoomOnJoin(leader());
        let store = MemStore::default();
        let e = measure(&sp, &host, &store, &mut mic, &ungrouping(), &AtomicBool::new(false), &mut |_| {}).unwrap_err();
        let g = e.downcast_ref::<NotPutBack>().expect("the error says the group is not back");
        assert!(g.curve.as_ref().is_some_and(|c| c.file.is_some()), "the finished measurement comes with it");
        let said = e.to_string();
        assert!(said.contains("Couldn't put Kitchen and Office back with Fake Room."), "{said}");
        assert!(said.contains("or use the join... menu in the window"), "{said}");
        assert_eq!(sp.0.state().volume, 60);
    }

    /// A run where something breaks in the speaker after pass `at`: from then on `break_it` is in effect.
    fn run_breaking(sp: &FakeSpeaker, at: &str, o: &Opts, break_it: &dyn Fn()) -> (R<Curve>, MemStore) {
        let (host, store) = (FakeHost::default(), MemStore::default());
        let mut mic = mic;
        let r = measure(sp, &host, &store, &mut mic, o, &AtomicBool::new(false), &mut |l| {
            if l.starts_with(at) {
                break_it();
            }
        });
        (r, store)
    }

    #[test]
    fn a_volume_that_cannot_be_put_back_is_an_error_that_says_how_to_fix_it() {
        let sp = FakeSpeaker::new();
        sp.edit(|s| s.volume = 60);
        let (r, store) = run_breaking(&sp, "pass 1/", &quick(), &|| sp.fail_writes_of(Setting::Volume));
        let e = r.unwrap_err();
        let said = e.to_string();
        assert!(said.contains("the speaker is not back the way it was"), "{said}");
        assert!(said.contains("The volume is 40, and it was 60. Set it back to 60."), "{said}");
        let n = e.downcast_ref::<NotPutBack>().expect("typed, so the window knows to stay open");
        assert!(n.curve.as_ref().is_some_and(|c| c.file.is_some()), "the finished measurement is kept");
        assert_eq!(store.curve_count(), 1);
        assert_eq!(sp.state().trueplay, Trueplay::On, "what could be put back was");
    }

    #[test]
    fn trueplay_that_cannot_be_put_back_is_an_error_too() {
        let sp = FakeSpeaker::new();
        sp.edit(|s| s.trueplay = Trueplay::Off);
        // pass 2 is Trueplay on, so the speaker is left on when it was off
        let (r, _) = run_breaking(&sp, "pass 1/", &quick(), &|| sp.fail_writes_of(Setting::Trueplay));
        let said = r.unwrap_err().to_string();
        assert!(said.contains("The Trueplay setting is "), "{said}");
        assert!(said.contains("Set it back to off."), "{said}");
    }

    #[test]
    fn a_failed_run_with_a_volume_that_is_not_back_says_both() {
        let sp = FakeSpeaker::new();
        sp.edit(|s| s.volume = 60);
        let cancel = AtomicBool::new(false);
        let (host, store) = (FakeHost::default(), MemStore::default());
        let mut mic = mic;
        let e = measure(&sp, &host, &store, &mut mic, &quick(), &cancel, &mut |l| {
            if l.starts_with("pass 1/") {
                sp.fail_writes_of(Setting::Volume);
                cancel.store(true, Ordering::SeqCst);
            }
        })
        .unwrap_err();
        let said = e.to_string();
        assert!(said.starts_with("Stopped before the end, so nothing was saved"), "{said}");
        assert!(said.contains("Also, the speaker is not back the way it was. The volume is 40, and it was 60."), "{said}");
        assert!(e.downcast_ref::<NotPutBack>().is_some_and(|n| n.curve.is_none()));
        assert_eq!(store.curve_count(), 0);
    }

    #[test]
    fn a_speaker_that_stops_answering_afterwards_is_not_said_to_be_back() {
        let sp = FakeSpeaker::new();
        let (r, _) = run_breaking(&sp, "pass 1/", &quick(), &|| sp.fail_reads(true));
        let said = r.unwrap_err().to_string();
        assert!(said.contains("couldn't read the speaker afterwards") && said.contains("Check them in the Sonos app."), "{said}");
    }

    #[test]
    fn a_source_that_cannot_be_put_back_is_an_error_and_the_group_message_stays_apart() {
        /// Switching the source back fails; everything else is the fake.
        struct StuckOnNoise(FakeSpeaker);
        impl Speaker for StuckOnNoise {
            fn player(&self) -> &crate::domain::Player { self.0.player() }
            fn read(&self) -> R<State> { self.0.read() }
            fn write(&self, s: Setting, v: Value) -> R<()> { self.0.write(s, v) }
            fn input_format(&self) -> R<AudioFormat> { self.0.input_format() }
            fn media(&self) -> R<crate::domain::Media> { self.0.media() }
            fn set_media(&self, _: &crate::domain::Media) -> R<()> { Err("SetAVTransportURI failed (HTTP 500)".into()) }
            fn play_url(&self, u: &str, t: &str) -> R<()> { self.0.play_url(u, t) }
            fn play(&self) -> R<()> { self.0.play() }
            fn stop(&self) -> R<()> { self.0.stop() }
            fn transport(&self) -> R<String> { self.0.transport() }
            fn now_playing(&self) -> R<crate::domain::NowPlaying> { self.0.now_playing() }
            fn pause(&self) -> R<()> { self.0.pause() }
            fn next(&self) -> R<()> { self.0.next() }
            fn previous(&self) -> R<()> { self.0.previous() }
            fn seek(&self, to: std::time::Duration) -> R<()> { self.0.seek(to) }
            fn set_sleep_timer(&self, after: Option<std::time::Duration>) -> R<()> { self.0.set_sleep_timer(after) }
            fn sleep_timer(&self) -> R<Option<std::time::Duration>> { self.0.sleep_timer() }
            fn grouped_with(&self) -> R<Vec<String>> { self.0.grouped_with() }
            fn coordinator_of(&self, uuid: &str) -> R<String> { self.0.coordinator_of(uuid) }
            fn join(&self, c: &str) -> R<()> { self.0.join(c) }
            fn leave(&self) -> R<()> { self.0.leave() }
        }
        let (sp, host, store) = (StuckOnNoise(FakeSpeaker::new()), FakeHost::default(), MemStore::default());
        let mut mic = mic;
        let mut lines = Vec::new();
        let said = measure(&sp, &host, &store, &mut mic, &quick(), &AtomicBool::new(false), &mut |l| lines.push(l.to_string())).unwrap_err().to_string();
        assert!(!said.contains("HTTP 500"), "the raw error stays out of the text: {said}");
        assert!(lines.last().unwrap().contains("NOT restored (SetAVTransportURI failed (HTTP 500))"), "but it is in the log: {lines:?}");
        assert!(said.contains("The speaker is not back on TV. Switch it back in the Sonos app."), "{said}");
        assert!(!said.contains("group"), "{said}");
    }

    #[test]
    fn a_volume_and_a_group_that_are_both_not_back_are_both_said() {
        let sp = leader();
        sp.edit(|s| s.volume = 60);
        sp.fail_join(true);
        let (host, store) = (FakeHost::default(), MemStore::default());
        let mut mic = mic;
        let said = measure(&sp, &host, &store, &mut mic, &ungrouping(), &AtomicBool::new(false), &mut |l| {
            if l.starts_with("pass 1/") {
                sp.fail_writes_of(Setting::Volume);
            }
        })
        .unwrap_err()
        .to_string();
        assert!(said.contains("The volume is 40, and it was 60."), "{said}");
        assert!(said.contains("Kitchen") && said.contains("Office"), "{said}");
    }

    #[test]
    fn odd_values_are_refused_before_the_speaker_is_touched() {
        let bad = [
            ("secs not a number", Opts { secs: f64::NAN, ..quick() }),
            ("secs infinite", Opts { secs: f64::INFINITY, ..quick() }),
            ("secs just under the shortest pass", Opts { secs: 2.9, ..quick() }),
            ("secs too long", Opts { secs: 61.0, ..quick() }),
            ("settle not a number", Opts { settle: f64::NAN, ..quick() }),
            ("settle negative", Opts { settle: -1.0, ..quick() }),
            ("lead not a number", Opts { lead: f64::NAN, ..quick() }),
            ("lead infinite", Opts { lead: f64::INFINITY, ..quick() }),
            ("one pair", Opts { pairs: 1, ..quick() }),
            ("no pairs", Opts { pairs: 0, ..quick() }),
            ("too many pairs", Opts { pairs: 11, ..quick() }),
        ];
        for (what, o) in bad {
            let (sp, store, host) = (FakeSpeaker::new(), MemStore::default(), FakeHost::default());
            let uri = sp.media().unwrap().uri;
            let mut mic = mic;
            let e = measure(&sp, &host, &store, &mut mic, &o, &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string();
            assert!(e.contains("try again"), "{what}: {e}");
            assert!(!e.contains("null test"), "{what}: {e}");
            assert_untouched(&sp, &store, &uri);
        }
        for good in [Opts { secs: 3.0, pairs: 2, ..quick() }, Opts { secs: 60.0, pairs: 10, settle: 0.0, lead: 0.0, ..quick() }] {
            assert!(check_opts(&good).is_ok());
        }
    }

    #[test]
    fn a_microphone_that_listens_slowly_needs_longer_passes_and_is_refused_before_any_noise() {
        use crate::domain::measurement::least_pass_secs;
        assert_eq!(least_pass_secs(8_000), 5.2);
        assert_eq!(least_pass_secs(48_000), 0.9);
        assert!(least_pass_secs(0).is_infinite());
        /// An 8 kHz microphone.
        struct Slow;
        impl Microphone for Slow {
            fn name(&self) -> &str { "Slow Mic" }
            fn rate(&self) -> u32 { 8_000 }
            fn capture(&mut self, secs: f64) -> Vec<f32> { vec![0.01; (secs * 8_000.0) as usize] }
        }
        for secs in [3.0, 4.1, 5.1] {
            let (sp, store, host) = (FakeSpeaker::new(), MemStore::default(), FakeHost::default());
            let uri = sp.media().unwrap().uri;
            let mut m = || -> R<Box<dyn Microphone>> { Ok(Box::new(Slow)) };
            let e = measure(&sp, &host, &store, &mut m, &Opts { secs, ..quick() }, &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string();
            assert!(e.contains("5.2 seconds") && e.contains("--secs") && e.contains("8000"), "{secs}: {e}");
            assert_eq!(sp.state().volume, 12, "the volume is where it was");
            assert!(sp.volumes_written().iter().all(|&v| v == 12), "no noise volume was ever set: {:?}", sp.volumes_written());
            assert_eq!(sp.media().unwrap().uri, uri);
            assert_eq!(store.curve_count(), 0);
        }
    }

    #[test]
    fn a_room_recording_that_is_cut_short_is_refused_and_nothing_is_changed() {
        /// Hears half of what it was asked for, like a microphone that was unplugged.
        struct HalfMic;
        impl Microphone for HalfMic {
            fn name(&self) -> &str { "Half Mic" }
            fn rate(&self) -> u32 { 48_000 }
            fn capture(&mut self, secs: f64) -> Vec<f32> { vec![0.01; (secs * 24_000.0) as usize] }
        }
        let (sp, store, host) = (FakeSpeaker::new(), MemStore::default(), FakeHost::default());
        let uri = sp.media().unwrap().uri;
        let mut half = || -> R<Box<dyn Microphone>> { Ok(Box::new(HalfMic)) };
        let e = measure(&sp, &host, &store, &mut half, &quick(), &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string();
        assert_eq!(e, short_quiet());
        assert!(e.contains("try again"));
        assert_eq!(sp.state().volume, 12, "the volume is where it was");
        assert!(sp.volumes_written().iter().all(|&v| v == 12), "no noise volume was ever set: {:?}", sp.volumes_written());
        assert_eq!(sp.media().unwrap().uri, uri);
        assert_eq!(store.curve_count(), 0);
    }

    /// The quiet room at gain 0.01, then every pass at `gain` and `len` times the length it was asked for.
    struct PassMic {
        takes: usize,
        gain: f32,
        len: f64,
    }
    impl Microphone for PassMic {
        fn name(&self) -> &str { "Pass Mic" }
        fn rate(&self) -> u32 { 48_000 }
        fn capture(&mut self, secs: f64) -> Vec<f32> {
            let (gain, len) = if self.takes == 0 { (0.01, 1.0) } else { (self.gain, self.len) };
            self.takes += 1;
            let mut s = 0x9E37_79B9_7F4A_7C15u64 ^ self.takes as u64;
            (0..(secs * len * 48_000.0) as usize)
                .map(|_| {
                    s ^= s << 13;
                    s ^= s >> 7;
                    s ^= s << 17;
                    ((s >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0) as f32 * gain
                })
                .collect()
        }
    }

    fn pass_result(gain: f32, len: f64) -> (Result<(), String>, Arc<FakeSpeaker>, MemStore) {
        let (sp, store, host) = (Arc::new(FakeSpeaker::new()), MemStore::default(), FakeHost::default());
        let mut m = move || -> R<Box<dyn Microphone>> { Ok(Box::new(PassMic { takes: 0, gain, len })) };
        let r = measure(&*sp, &host, &store, &mut m, &quick(), &AtomicBool::new(false), &mut |_| {}).map(|_| ()).map_err(|e| e.to_string());
        (r, sp, store)
    }

    #[test]
    fn a_pass_that_is_not_clearly_louder_than_the_room_is_refused_and_everything_is_put_back() {
        // the room is at 0.01 (white noise): 3 dB above it is a gain of 0.01 * 10^(3/20) = 0.01413
        for gain in [0.01f32, 0.0120, 0.0140] {
            let (r, sp, store) = pass_result(gain, 1.0);
            assert_eq!(r.unwrap_err(), too_quiet(), "gain {gain}");
            assert_eq!(sp.state().volume, 12, "the volume is where it was");
            assert_eq!(store.curve_count(), 0, "nothing is saved from a pass nobody heard");
        }
        // a hair above 3 dB is heard
        let (r, sp, store) = pass_result(0.0143, 1.0);
        assert!(r.is_ok(), "{r:?}");
        assert_eq!((sp.state().volume, store.curve_count()), (12, 1));
    }

    #[test]
    fn a_pass_the_microphone_stopped_in_the_middle_of_is_refused_even_when_it_was_loud() {
        // the pass is much louder than the room, but only 70 % of it arrived: a microphone that dropped out
        for len in [0.5, 0.7, 0.79] {
            let (r, sp, store) = pass_result(0.1, len);
            assert_eq!(r.unwrap_err(), too_quiet(), "{len} of the pass");
            assert_eq!(sp.state().volume, 12);
            assert_eq!(store.curve_count(), 0);
        }
        // 80 % is the line: from there it counts as heard
        let (r, _, store) = pass_result(0.1, 0.81);
        assert!(r.is_ok(), "{r:?}");
        assert_eq!(store.curve_count(), 1);
    }

    #[test]
    fn barely_heard_also_says_the_room_may_be_too_noisy() {
        let t = too_quiet();
        assert!(t.contains("speaker is playing") && t.contains("microphone is not covered") && t.contains("too noisy") && t.contains("closer to the speaker"), "{t}");
    }

    #[test]
    fn the_messages_for_a_failed_start_say_what_to_do() {
        for text in [stopped_text().as_str(), short_quiet().as_str(), too_quiet().as_str(), mic_blocked().as_str()] {
            assert!(text.to_lowercase().contains("again") || text.contains("Measure again"), "{text}");
        }
    }


    // ---- the quiet room is recorded after what plays is stopped

    const QUEUE: &str = "x-rincon-queue:RINCON_FAKE01400#0";

    /// A room that plays its queue, as `--force` meets it.
    fn music_room() -> Arc<FakeSpeaker> {
        let sp = FakeSpeaker::new();
        sp.edit(|s| {
            s.volume = 30;
            s.format = AudioFormat(0);
        });
        sp.set_media(&crate::domain::Media { uri: QUEUE.into(), meta: String::new() }).unwrap();
        // after the source: choosing a source stops the speaker
        sp.edit(|s| s.transport = "PLAYING".into());
        Arc::new(sp)
    }

    /// A microphone that writes down what the speaker did when it was opened and each time it records.
    struct SpyMic {
        inner: FakeMic,
        sp: Arc<FakeSpeaker>,
        seen: Arc<Mutex<Vec<String>>>,
        panic_on_capture: bool,
    }

    impl Microphone for SpyMic {
        fn name(&self) -> &str {
            self.inner.name()
        }
        fn rate(&self) -> u32 {
            self.inner.rate()
        }
        fn capture(&mut self, secs: f64) -> Vec<f32> {
            self.seen.lock().unwrap().push(format!("capture {}", self.sp.state().transport));
            if self.panic_on_capture {
                panic!("a bug while recording");
            }
            self.inner.capture(secs)
        }
    }

    /// The opener for a SpyMic, which writes "open PLAYING" (or whatever the speaker did) before it hands the microphone over.
    fn spy(sp: &Arc<FakeSpeaker>, seen: &Arc<Mutex<Vec<String>>>, panic_on_capture: bool) -> impl FnMut() -> R<Box<dyn Microphone>> {
        let (sp, seen) = (sp.clone(), seen.clone());
        move || {
            seen.lock().unwrap().push(format!("open {}", sp.state().transport));
            Ok(Box::new(SpyMic { inner: FakeMic::default(), sp: sp.clone(), seen: seen.clone(), panic_on_capture }))
        }
    }

    fn forced() -> Opts {
        Opts { force: true, ..quick() }
    }

    #[test]
    fn the_quiet_room_is_recorded_after_the_music_stopped_and_the_microphone_opened_first() {
        for null in [false, true] {
            let sp = music_room();
            let (host, store, seen) = (FakeHost::default(), MemStore::default(), Arc::new(Mutex::new(Vec::new())));
            let mut open = spy(&sp, &seen, false);
            let o = Opts { null, ..forced() };
            let mut lines = Vec::new();
            measure(&sp, &host, &store, &mut open, &o, &AtomicBool::new(false), &mut |l| lines.push(l.to_string())).unwrap();
            let before = lines.iter().position(|l| l.starts_with("stopping ")).expect("it says it stops the music");
            assert_eq!(lines[before], "stopping the queue for the quiet room. sonostune does not start it again afterwards");
            let after = lines.iter().find(|l| l.contains("is stopped. Start it again")).expect("it says the music is stopped, after the run");
            assert_eq!(after, "The queue is stopped. Start it again yourself, in the Sonos app.");
            let seen = seen.lock().unwrap().clone();
            assert_eq!(seen.first().map(String::as_str), Some("open PLAYING"), "the microphone opens before anything is stopped (null {null}): {seen:?}");
            assert_eq!(seen.get(1).map(String::as_str), Some("capture STOPPED"), "the quiet room is recorded with nothing playing (null {null}): {seen:?}");
            assert_eq!(sp.media().unwrap().uri, QUEUE, "the queue is back");
            assert_eq!((sp.state().volume, store.note_count()), (30, 0));
        }
    }

    #[test]
    fn a_queue_comes_back_from_a_measurement_with_its_shuffle_repeat_and_crossfade() {
        let sp = music_room();
        sp.have_modes("SHUFFLE_REPEAT_ONE", true);
        sp.modes_reset_by_media(true);
        let (host, store, seen) = (FakeHost::default(), MemStore::default(), Arc::new(Mutex::new(Vec::new())));
        let mut open = spy(&sp, &seen, false);
        let mut lines = Vec::new();
        measure(&sp, &host, &store, &mut open, &forced(), &AtomicBool::new(false), &mut |l| lines.push(l.to_string())).unwrap();
        assert_eq!(sp.media().unwrap().uri, QUEUE);
        assert_eq!(sp.modes_now(), crate::domain::playmode::Modes { mode: crate::domain::playmode::Mode::from_speaker("SHUFFLE_REPEAT_ONE"), crossfade: true });
        // when the speaker will not take them back the person is told, and the run says so rather than "all back"
        let sp = music_room();
        sp.have_modes("SHUFFLE", false);
        sp.modes_reset_by_media(true);
        sp.fail_mode_writes(9);
        let mut open = spy(&sp, &seen, false);
        let e = measure(&sp, &host, &store, &mut open, &forced(), &AtomicBool::new(false), &mut |_| {});
        let said = match e { Ok(_) => String::new(), Err(e) => e.to_string() };
        assert!(said.contains(&msg!("playmode-not-back", room = "Fake Room")), "{said}");
    }

    /// A room on the TV input, which idles in PLAYING, with the TV sending this format (0 is no sound at all).
    fn tv_room(format: i64) -> Arc<FakeSpeaker> {
        let sp = music_room();
        let tv = sp.player().tv_uri();
        sp.edit(|s| {
            s.caps.tv = true;
            s.format = AudioFormat(format);
        });
        sp.set_media(&crate::domain::Media { uri: tv, meta: String::new() }).unwrap();
        sp.edit(|s| s.transport = "PLAYING".into());
        sp
    }

    #[test]
    fn a_silent_tv_is_measured_without_a_stop_and_never_refused() {
        // a Sonos on the TV input says PLAYING with no sound at all, and a stop may not change that
        for force in [false, true] {
            let sp = tv_room(0);
            sp.ignore_stop(true);
            let tv = sp.media().unwrap().uri;
            let (host, store, seen) = (FakeHost::default(), MemStore::default(), Arc::new(Mutex::new(Vec::new())));
            let mut open = spy(&sp, &seen, false);
            let mut lines = Vec::new();
            let o = Opts { force, ..quick() };
            measure(&sp, &host, &store, &mut open, &o, &AtomicBool::new(false), &mut |l| lines.push(l.to_string())).unwrap_or_else(|e| panic!("force {force}: {e}"));
            let seen = seen.lock().unwrap().clone();
            assert_eq!(seen.get(1).map(String::as_str), Some("capture PLAYING"), "force {force}: {seen:?}");
            assert!(!lines.iter().any(|l| l.starts_with("stopping ")), "nothing was stopped: {lines:?}");
            assert_eq!((sp.media().unwrap().uri, sp.state().volume, store.note_count()), (tv, 30, 0));
        }
    }

    #[test]
    fn tv_sound_that_can_be_stopped_is_stopped_for_the_quiet_room() {
        let sp = tv_room(33554434);
        sp.stop_silences_tv(true);
        let tv = sp.media().unwrap().uri;
        let (host, store, seen) = (FakeHost::default(), MemStore::default(), Arc::new(Mutex::new(Vec::new())));
        let mut open = spy(&sp, &seen, false);
        measure(&sp, &host, &store, &mut open, &forced(), &AtomicBool::new(false), &mut |_| {}).unwrap();
        let seen = seen.lock().unwrap().clone();
        assert_eq!(seen.get(1).map(String::as_str), Some("capture STOPPED"), "{seen:?}");
        assert_eq!((sp.media().unwrap().uri, sp.state().transport), (tv, "PLAYING".to_string()), "the TV input is back and idling");
        assert_eq!((sp.state().volume, store.note_count()), (30, 0));
    }

    #[test]
    fn tv_sound_that_keeps_coming_in_is_refused_before_anything_is_recorded() {
        // PCM 2.0: the TV is sending sound, and the stop changes nothing
        let sp = tv_room(33554434);
        sp.ignore_stop(true);
        let tv = sp.media().unwrap().uri;
        let (host, store, seen) = (FakeHost::default(), MemStore::default(), Arc::new(Mutex::new(Vec::new())));
        let mut open = spy(&sp, &seen, false);
        let mut lines = Vec::new();
        let e = measure(&sp, &host, &store, &mut open, &forced(), &AtomicBool::new(false), &mut |l| lines.push(l.to_string())).unwrap_err().to_string();
        assert_eq!(e, "The TV is still sending sound after the speaker was asked to stop, so the quiet room would have sound in it and the result would be meaningless. Turn the TV sound off or switch the TV off, then try again.");
        // the whole of what the person reads: the microphone, the stop, the put-back, and nothing that says the TV is stopped
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(lines[0].starts_with("mic: ") && lines[1] == "stopping the TV sound for the quiet room (the TV input is started again afterwards)" && lines[2].starts_with("put back: "), "{lines:?}");
        assert_eq!(*seen.lock().unwrap(), vec!["open PLAYING".to_string()], "nothing was recorded");
        assert_eq!((sp.media().unwrap().uri, sp.state().volume, store.note_count()), (tv, 30, 0));
    }

    #[test]
    fn a_source_that_will_not_stop_is_refused_before_anything_is_recorded() {
        let sp = music_room();
        sp.ignore_stop(true);
        let (host, store, seen) = (FakeHost::default(), MemStore::default(), Arc::new(Mutex::new(Vec::new())));
        let mut open = spy(&sp, &seen, false);
        let mut lines = Vec::new();
        let e = measure(&sp, &host, &store, &mut open, &forced(), &AtomicBool::new(false), &mut |l| lines.push(l.to_string())).unwrap_err().to_string();
        assert_eq!(e, "The queue was still playing after the speaker was asked to stop, so the quiet room would have sound in it and the result would be meaningless. Pause it in the Sonos app, then try again.");
        // the whole of what the person reads: it never says the queue is stopped, and the put-back line is the last one
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(lines[0].starts_with("mic: ") && lines[1] == "stopping the queue for the quiet room. sonostune does not start it again afterwards" && lines[2].starts_with("put back: "), "{lines:?}");
        assert_eq!(*seen.lock().unwrap(), vec!["open PLAYING".to_string()], "nothing was recorded");
        assert!(sp.volumes_written().iter().all(|&v| v == 30), "no noise volume was set: {:?}", sp.volumes_written());
        assert_eq!((sp.media().unwrap().uri.as_str(), sp.state().volume, store.note_count(), store.curve_count()), (QUEUE, 30, 0, 0));
    }

    #[test]
    fn a_microphone_that_will_not_open_leaves_the_music_alone() {
        let sp = music_room();
        let (host, store, seen) = (FakeHost::default(), MemStore::default(), Arc::new(Mutex::new(Vec::new())));
        let (sp2, seen2) = (sp.clone(), seen.clone());
        let mut broken = move || -> R<Box<dyn Microphone>> {
            seen2.lock().unwrap().push(format!("open {}", sp2.state().transport));
            Err("no microphone".into())
        };
        let e = measure(&sp, &host, &store, &mut broken, &forced(), &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string();
        assert!(e.contains("no microphone"), "{e}");
        assert_eq!(*seen.lock().unwrap(), vec!["open PLAYING".to_string()], "the music still played when the microphone failed");
        assert_eq!((sp.media().unwrap().uri.as_str(), sp.state().volume, store.note_count()), (QUEUE, 30, 0));
    }

    #[test]
    fn a_crash_while_recording_the_quiet_room_puts_the_music_back() {
        let sp = music_room();
        let (host, store, seen) = (FakeHost::default(), MemStore::default(), Arc::new(Mutex::new(Vec::new())));
        let mut open = spy(&sp, &seen, true);
        let e = measure(&sp, &host, &store, &mut open, &forced(), &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string();
        assert!(e.contains("internal error"), "{e}");
        assert_eq!(seen.lock().unwrap().last().map(String::as_str), Some("capture STOPPED"));
        assert_eq!((sp.media().unwrap().uri.as_str(), sp.state().volume, store.note_count()), (QUEUE, 30, 0));
    }

    #[test]
    fn a_stop_while_the_music_is_stopped_for_the_quiet_room_puts_the_music_back() {
        let sp = music_room();
        let (host, store, seen) = (FakeHost::default(), MemStore::default(), Arc::new(Mutex::new(Vec::new())));
        let cancel = AtomicBool::new(false);
        let mut open = spy(&sp, &seen, false);
        let e = measure(&sp, &host, &store, &mut open, &forced(), &cancel, &mut |l| {
            if l.starts_with("stopping ") {
                cancel.store(true, Ordering::SeqCst);
            }
        })
        .unwrap_err();
        assert_eq!(e.to_string(), stopped_text());
        assert_eq!((sp.media().unwrap().uri.as_str(), sp.state().volume, store.note_count()), (QUEUE, 30, 0));
    }

    #[test]
    fn a_run_killed_while_the_quiet_room_is_recorded_is_cleaned_up_at_the_next_start() {
        let sp = music_room();
        let (host, store, seen) = (FakeHost::default(), MemStore::default(), Arc::new(Mutex::new(Vec::new())));
        let mut open = spy(&sp, &seen, false);
        let mut died = None;
        measure(&sp, &host, &store, &mut open, &forced(), &AtomicBool::new(false), &mut |l| {
            if l.contains("(silence)") && died.is_none() {
                died = Some((store.note_text(ME).expect("a note while measuring"), sp.state(), sp.media().unwrap()));
            }
        })
        .unwrap();
        let (note, state, media) = died.expect("it reached the quiet room");
        assert_eq!(state.transport, "STOPPED", "the music was already stopped");
        assert!(note.contains(QUEUE), "the note already says what to start again: {note}");
        let base = FakeSpeaker::new();
        base.edit(|s| {
            s.volume = state.volume;
            s.transport = "STOPPED".into();
        });
        // the quiet room never changed the source: the next start finds it stopped on the queue, leaves it there and clears the note
        base.set_media(&media).unwrap();
        let fresh = MemStore::default();
        fresh.put_note_text(ME, &note);
        let said = said(recover::recover_locked(&base, &fresh));
        assert!(said.contains("stopped for the quiet part") && said.contains("Start it again yourself") && said.contains("choose the speaker again in that app"), "{said}");
        // it is said once that the run ended early: the first sentence says it, the second does not say it again
        assert_eq!(
            said,
            "Last time the measurement of Fake Room ended before it finished (sonostune was closed or the computer lost power). If music was playing, it was stopped for the quiet part, and it stays stopped. Start it again yourself, in the Sonos app. If it is music from an app like Spotify, start it in that app. If it does not start, choose the speaker again in that app."
        );
        assert_eq!((base.media().unwrap().uri.as_str(), base.state().volume), (QUEUE, 30));
        assert_eq!(fresh.note_count(), 0, "the note is gone");
    }

    #[test]
    fn a_run_killed_after_the_put_back_but_before_the_note_went_says_the_music_stays_stopped() {
        let sp = music_room();
        let (host, store, seen) = (FakeHost::default(), MemStore::default(), Arc::new(Mutex::new(Vec::new())));
        let mut open = spy(&sp, &seen, false);
        let mut died = None;
        measure(&sp, &host, &store, &mut open, &forced(), &AtomicBool::new(false), &mut |l| {
            if l.starts_with("put back:") && died.is_none() {
                died = Some((store.note_text(ME).expect("the note is still there"), sp.state(), sp.media().unwrap()));
            }
        })
        .unwrap();
        let (note, state, media) = died.expect("it got to the put-back");
        let base = FakeSpeaker::new();
        base.edit(|s| {
            s.volume = state.volume;
            s.trueplay = state.trueplay;
            s.transport = "STOPPED".into();
        });
        base.set_media(&media).unwrap();
        let fresh = MemStore::default();
        fresh.put_note_text(ME, &note);
        let said = said(recover::recover_locked(&base, &fresh));
        assert!(said.contains("stopped for the quiet part") && said.contains("stays stopped") && said.contains("Start it again yourself"), "{said}");
        assert!(!said.contains("before it changed anything"), "{said}");
        assert_eq!(fresh.note_count(), 0);
    }

    #[test]
    fn a_cut_short_run_that_left_something_changed_does_not_also_say_nothing_was_changed() {
        let sp = music_room();
        let (host, store, seen) = (FakeHost::default(), MemStore::default(), Arc::new(Mutex::new(Vec::new())));
        let mut open = spy(&sp, &seen, false);
        let mut died = None;
        measure(&sp, &host, &store, &mut open, &forced(), &AtomicBool::new(false), &mut |l| {
            if l.contains("(silence)") && died.is_none() {
                died = Some((store.note_text(ME).unwrap(), sp.media().unwrap()));
            }
        })
        .unwrap();
        let (note, media) = died.unwrap();
        let base = FakeSpeaker::new();
        // the person turned the volume since: that is theirs, and it is said
        base.edit(|s| {
            s.volume = 45;
            s.transport = "STOPPED".into();
        });
        base.set_media(&media).unwrap();
        let fresh = MemStore::default();
        fresh.put_note_text(ME, &note);
        let said = said(recover::recover_locked(&base, &fresh));
        assert!(!said.contains("stopped for the quiet part"), "{said}");
        assert_eq!(base.state().volume, 45, "their volume is left alone");
    }

    #[test]
    fn a_run_killed_in_the_noise_says_the_queue_is_selected_again_but_not_started() {
        let sp = music_room();
        let (host, store, seen) = (FakeHost::default(), MemStore::default(), Arc::new(Mutex::new(Vec::new())));
        let mut open = spy(&sp, &seen, false);
        let mut died = None;
        measure(&sp, &host, &store, &mut open, &forced(), &AtomicBool::new(false), &mut |l| {
            if l.starts_with("pass 1/") && died.is_none() {
                died = Some(Died { note: store.note_text(ME).unwrap(), state: sp.state(), media: sp.media().unwrap() });
            }
        })
        .unwrap();
        let (dead, store) = left_behind(&died.unwrap(), FakeSpeaker::new());
        let said = said(recover::recover_locked(&dead, &store));
        assert!(said.contains("is selected again, but it is not started") && said.contains("start it again yourself"), "{said}");
        assert_eq!(dead.media().unwrap().uri, QUEUE);
    }

    #[test]
    fn music_that_was_not_playing_is_not_said_to_be_stopped() {
        let sp = music_room();
        sp.edit(|s| s.transport = "PAUSED_PLAYBACK".into());
        let (host, store, seen) = (FakeHost::default(), MemStore::default(), Arc::new(Mutex::new(Vec::new())));
        let mut open = spy(&sp, &seen, false);
        let mut lines = Vec::new();
        measure(&sp, &host, &store, &mut open, &forced(), &AtomicBool::new(false), &mut |l| lines.push(l.to_string())).unwrap();
        assert!(!lines.iter().any(|l| l.starts_with("stopping ") || l.contains("is stopped. Start it again")), "{lines:?}");
    }

    // ---- what a person is told, for every source and every ending

    /// Run with this speaker and return the lines and the error.
    fn told(sp: &Arc<FakeSpeaker>, o: &Opts) -> (Vec<String>, Option<String>) {
        let (host, store) = (FakeHost::default(), MemStore::default());
        let mut lines = Vec::new();
        let mut open = mic;
        let r = measure(sp.as_ref(), &host, &store, &mut open, o, &AtomicBool::new(false), &mut |l| lines.push(l.to_string()));
        (lines, r.err().map(|e| e.to_string()))
    }

    #[test]
    fn a_radio_station_is_named_as_the_radio_and_its_address_is_never_shown() {
        let sp = room_playing(RADIO);
        let (lines, e) = told(&sp, &forced());
        assert!(e.is_none(), "{e:?}");
        assert!(lines.iter().any(|l| l == "stopping the radio for the quiet room. sonostune does not start it again afterwards"), "{lines:?}");
        assert!(lines.iter().any(|l| l == "The radio is stopped. Start it again yourself, in the Sonos app."), "{lines:?}");
        assert!(lines.iter().any(|l| l == "put back: Trueplay on, volume 30, source radio"), "{lines:?}");
        let sp = room_playing(RADIO);
        sp.ignore_stop(true);
        let (_, e) = told(&sp, &forced());
        let e = e.expect("a station that will not stop is refused");
        assert!(e.starts_with("The radio was still playing") && !e.contains("x-sonosapi") && !e.contains("sid="), "{e}");
    }

    #[test]
    fn each_source_that_will_not_stop_gets_its_own_advice() {
        for (uri, want) in [
            (QUEUE, "Pause it in the Sonos app"),
            (RADIO, "Pause it in the Sonos app"),
            (LINE_IN, "Switch off what is plugged into the line-in"),
            (WEB, "What played (an internet stream) was still playing"),
            ("", "The speaker was still playing after it was asked to stop"),
        ] {
            let sp = room_playing(uri);
            sp.ignore_stop(true);
            let (_, e) = told(&sp, &forced());
            let e = e.unwrap_or_else(|| panic!("{uri} is refused"));
            assert!(e.contains(want) && !e.contains("TV"), "{uri}: {e}");
        }
        let sp = room_playing(SPOTIFY);
        sp.ignore_stop(true);
        let (_, e) = told(&sp, &Opts { anyway: true, ..forced() });
        let e = e.expect("Spotify that will not stop is refused");
        assert!(e.starts_with("Spotify was still playing") && e.contains("Pause it in that app, then try again."), "{e}");
        let tv = tv_room(33554434);
        tv.ignore_stop(true);
        let (_, e) = told(&tv, &forced());
        assert!(e.unwrap().contains("Turn the TV sound off"), "the TV keeps its own advice");
    }

    #[test]
    fn music_started_again_before_the_put_back_is_done_is_never_said_to_be_stopped() {
        for transport in ["PLAYING", "TRANSITIONING"] {
            let sp = room_playing(QUEUE);
            let (host, store) = (FakeHost::default(), MemStore::default());
            let mut open = mic;
            let mut lines = Vec::new();
            // somebody presses play after the music was stopped for the quiet room, while the put-back is finishing
            measure(sp.as_ref(), &host, &store, &mut open, &forced(), &AtomicBool::new(false), &mut |l| {
                if l.starts_with("put back:") {
                    sp.edit(|s| s.transport = transport.into());
                }
                lines.push(l.to_string());
            })
            .unwrap();
            assert!(lines.iter().any(|l| l.starts_with("stopping the queue")), "{transport}: {lines:?}");
            assert!(!lines.iter().any(|l| l.contains(" is stopped. Start it again")), "{transport}: {lines:?}");
        }
    }

    #[test]
    fn a_speaker_that_cannot_be_read_is_asked_to_stop_and_never_said_to_be_stopped() {
        let sp = room_playing(QUEUE);
        sp.fail_transport(true);
        let (lines, _) = told(&sp, &forced());
        assert!(lines.iter().any(|l| l.starts_with("stopping the queue")), "{lines:?}");
        assert!(lines.iter().any(|l| l == "The speaker was asked to stop what played, but sonostune could not check that it did. If it is stopped, start it again yourself, in the Sonos app."), "{lines:?}");
        assert!(!lines.iter().any(|l| l.contains(" is stopped. Start it again")), "{lines:?}");
    }

    #[test]
    fn a_tv_format_that_cannot_be_read_after_the_stop_is_not_taken_for_sound_that_stays() {
        // before the fix the format from the start (sound coming in) was used, and the run was refused for sound it never heard
        let sp = tv_room(33554434);
        sp.fail_format_when_stopped(true);
        let (lines, e) = told(&sp, &forced());
        assert!(e.is_none(), "not refused on a guess: {e:?}");
        assert!(lines.iter().any(|l| l.starts_with("stopping the TV sound")), "{lines:?}");
        assert!(!lines.iter().any(|l| l.contains("is stopped") || l.contains("would not stop")), "the TV comes back by itself and nothing is claimed: {lines:?}");
        assert_eq!(sp.media().unwrap().uri, sp.player().tv_uri());
    }

    #[test]
    fn a_person_who_stops_before_the_speaker_was_seen_to_stop_is_not_told_it_is_stopped() {
        // the stop is asked and the speaker goes on playing: the person stops the run before the speaker gave in
        let sp = room_playing(QUEUE);
        sp.ignore_stop(true);
        let (host, store, cancel) = (FakeHost::default(), MemStore::default(), AtomicBool::new(false));
        let mut lines = Vec::new();
        let mut open = mic;
        let _ = measure(sp.as_ref(), &host, &store, &mut open, &forced(), &cancel, &mut |l| {
            if l.starts_with("stopping ") {
                cancel.store(true, Ordering::SeqCst);
            }
            lines.push(l.to_string());
        });
        assert!(!lines.iter().any(|l| l.contains(" is stopped. Start it again")), "{lines:?}");
        assert!(lines.iter().any(|l| l.contains("could not check that it did")), "{lines:?}");
    }

    const RADIO: &str = "x-sonosapi-stream:s24861?sid=254&flags=8224&sn=0";
    const SPOTIFY: &str = "x-sonos-vli:RINCON_FAKE01400:2,spotify:secret-account-1234";
    const AIRPLAY: &str = "x-sonos-vli:RINCON_FAKE01400:2,airplay:secret-account-1234";
    const LINE_IN: &str = "x-rincon-stream:RINCON_FAKE01400";
    const SERVICE_TRACK: &str = "x-sonos-http:song%3a123.mp4?sid=204&flags=8224&sn=1";
    const WEB: &str = "http://192.0.2.50:5000/stream?token=secret-account-1234";

    /// A room that plays this address.
    fn room_playing(uri: &str) -> Arc<FakeSpeaker> {
        let sp = music_room();
        if crate::domain::Session::of(uri).is_some() {
            sp.plays_session(uri);
        } else {
            sp.set_media(&crate::domain::Media { uri: uri.into(), meta: "<DIDL-Lite>SECRET</DIDL-Lite>".into() }).unwrap();
        }
        sp.edit(|s| s.transport = "PLAYING".into());
        sp
    }

    /// Every source a room can be on, and how the speaker is told to behave. The TV rows are the TV input with and without sound.
    fn every_source() -> Vec<(&'static str, Arc<FakeSpeaker>)> {
        let tv_sound = tv_room(33554434);
        tv_sound.stop_silences_tv(true);
        let tv_stuck = tv_room(33554434);
        tv_stuck.ignore_stop(true);
        let tv_unreadable = tv_room(33554434);
        tv_unreadable.fail_format_when_stopped(true);
        let transport_unreadable = room_playing(SERVICE_TRACK);
        transport_unreadable.fail_transport(true);
        vec![
            ("silent TV", tv_room(0)),
            ("TV with sound that stops", tv_sound),
            ("TV with sound that stays", tv_stuck),
            ("TV format unreadable after the stop", tv_unreadable),
            ("queue", room_playing(QUEUE)),
            ("track from a music service", room_playing(SERVICE_TRACK)),
            ("radio", room_playing(RADIO)),
            ("Spotify app", room_playing(SPOTIFY)),
            ("AirPlay", room_playing(AIRPLAY)),
            ("line-in", room_playing(LINE_IN)),
            ("web stream", room_playing(WEB)),
            ("following another room", room_playing("x-rincon:RINCON_OTHER01400")),
            ("nothing", room_playing("")),
            ("transport unreadable", transport_unreadable),
        ]
    }

    #[derive(Clone, Copy, Debug)]
    enum End {
        Finished,
        StoppedByPerson,
        StopRefused,
        Failed,
        KilledAndRecovered,
    }

    /// Everything a person reads from one run: the lines, the error, and what the next start says after a kill.
    struct Told {
        lines: Vec<String>,
        error: Option<String>,
        recovered: Option<String>,
        transport: String,
    }

    impl Told {
        fn all(&self) -> Vec<&str> {
            self.lines.iter().map(String::as_str).chain(self.error.as_deref()).chain(self.recovered.as_deref()).collect()
        }
        fn says(&self, part: &str) -> bool {
            self.all().iter().any(|l| l.contains(part))
        }
    }

    fn run_to(sp: &Arc<FakeSpeaker>, end: End) -> Told {
        let (host, store) = (FakeHost { fail: matches!(end, End::Failed), ..FakeHost::default() }, MemStore::default());
        let cancel = AtomicBool::new(false);
        let mut lines = Vec::new();
        let mut open = mic;
        if matches!(end, End::StopRefused) {
            sp.ignore_stop(true);
        }
        if matches!(end, End::KilledAndRecovered) {
            // a run that ends before the quiet room (it was refused) leaves nothing to recover
            let Some(d) = try_die_in_quiet_room(sp, &Opts { anyway: true, ..forced() }) else {
                return Told { lines: Vec::new(), error: None, recovered: None, transport: sp.state().transport };
            };
            let (dead, store) = left_behind(&d, FakeSpeaker::new());
            dead.edit(|s| s.transport = d.state.transport.clone());
            let recovered = match recover::recover_locked(&dead, &store) {
                Recovery::Done(m) => m,
                Recovery::Pending(m) => Some(m),
                Recovery::Nothing => None,
            };
            return Told { lines: Vec::new(), error: None, recovered, transport: dead.state().transport };
        }
        let r = measure(sp.as_ref(), &host, &store, &mut open, &Opts { anyway: true, ..forced() }, &cancel, &mut |l| {
            if matches!(end, End::StoppedByPerson) && l.contains("(silence)") {
                cancel.store(true, Ordering::SeqCst);
            }
            lines.push(l.to_string());
        });
        Told { lines, error: r.err().map(|e| e.to_string()), recovered: None, transport: sp.state().transport }
    }

    /// The table: every source against every ending, read as a person would. Nothing may show an address or an account
    /// name, and nothing may say the music is stopped in the same breath as it would not stop.
    #[test]
    fn every_source_and_every_ending_tells_the_truth_and_shows_no_address() {
        let ends = [End::Finished, End::StoppedByPerson, End::StopRefused, End::Failed, End::KilledAndRecovered];
        for end in ends {
            for (name, _) in every_source() {
                // each run gets its own speaker, built again
                let sp = every_source().into_iter().find(|(n, _)| *n == name).unwrap().1;
                let told = run_to(&sp, end);
                println!("\n=== {name} / {end:?}");
                for l in told.all() {
                    println!("  | {l}");
                }
                for l in told.all() {
                    for bad in ["x-", "://", "sid=", "RINCON", "secret", "flags=", "token", "DIDL", "spotify:", "airplay:"] {
                        assert!(!l.contains(bad), "{name} / {end:?} shows {bad}: {l}");
                    }
                }
                let stopped = told.says(" is stopped. Start it again");
                let refused = told.error.as_deref().is_some_and(|e| e.contains("still playing") || e.contains("still sending"));
                let unsure = told.says("could not check that it did");
                assert!(!(stopped && refused) && !(stopped && unsure), "{name} / {end:?} contradicts itself: {:?}", told.all());
                assert!(!(refused && told.says("stays stopped")), "{name} / {end:?}: {:?}", told.all());
                if stopped && !matches!(end, End::KilledAndRecovered) {
                    assert_ne!(told.transport, "PLAYING", "{name} / {end:?} says it is stopped, and it plays");
                }
            }
        }
    }

    // ---- a run that is killed: the note, and the next start

    /// What a run that is killed in its first pass leaves behind: the note it kept, and the speaker as it stood.
    struct Died {
        note: String,
        state: crate::domain::State,
        media: crate::domain::Media,
    }

    /// Run a whole measurement and copy what a kill in the first pass would have left behind.
    fn die_in_first_pass(sp: &FakeSpeaker, o: &Opts) -> Died {
        let (host, store) = (FakeHost::default(), MemStore::default());
        let mut died = None;
        let mut mic = mic;
        let _ = measure(sp, &host, &store, &mut mic, o, &AtomicBool::new(false), &mut |l| {
            if l.starts_with("pass 1/") && died.is_none() {
                died = Some(Died { note: store.note_text(ME).expect("a note while measuring"), state: sp.state(), media: sp.media().unwrap() });
            }
        });
        assert_eq!(store.note_count(), 0, "a run that ends by itself leaves no note");
        died.expect("it reached the first pass")
    }

    /// The same for a run killed while the quiet room is recorded: the music is stopped and nothing else is changed.
    fn die_in_quiet_room(sp: &FakeSpeaker, o: &Opts) -> Died {
        try_die_in_quiet_room(sp, o).expect("it reached the quiet room")
    }

    /// The same, or none when the run ended before the quiet room.
    fn try_die_in_quiet_room(sp: &FakeSpeaker, o: &Opts) -> Option<Died> {
        let (host, store) = (FakeHost::default(), MemStore::default());
        let mut died = None;
        let mut mic = mic;
        let _ = measure(sp, &host, &store, &mut mic, o, &AtomicBool::new(false), &mut |l| {
            if l.contains("(silence)") && died.is_none() {
                died = Some(Died { note: store.note_text(ME).expect("a note while measuring"), state: sp.state(), media: sp.media().unwrap() });
            }
        });
        died
    }

    /// \`base\` as the killed run left it, with its note in a fresh store.
    fn left_behind(d: &Died, base: FakeSpeaker) -> (FakeSpeaker, MemStore) {
        base.edit(|s| {
            s.volume = d.state.volume;
            s.trueplay = d.state.trueplay;
            (s.loudness, s.night, s.sub, s.surround, s.height, s.bass, s.treble) = (d.state.loudness, d.state.night, d.state.sub, d.state.surround, d.state.height, d.state.bass, d.state.treble);
        });
        if crate::domain::Session::of(&d.media.uri).is_some() {
            base.plays_session(&d.media.uri);
        } else {
            base.set_media(&d.media).unwrap();
        }
        let store = MemStore::default();
        store.put_note_text(ME, &d.note);
        (base, store)
    }

    fn tuned_off(volume: i64) -> FakeSpeaker {
        let sp = FakeSpeaker::new();
        sp.edit(|s| {
            s.volume = volume;
            s.trueplay = Trueplay::Off;
            s.format = AudioFormat(0);
            s.transport = "STOPPED".into();
        });
        sp
    }

    fn said(r: Recovery) -> String {
        match r {
            Recovery::Done(Some(m)) => m,
            other => panic!("expected a message, got {other:?}"),
        }
    }

    #[test]
    fn a_normal_run_leaves_no_note_whichever_way_it_ends() {
        for way in ["finished", "stopped", "failed", "crashed"] {
            let sp = tuned_off(60);
            let host = FakeHost { fail: way == "failed", ..FakeHost::default() };
            let store = MemStore::default();
            let cancel = AtomicBool::new(false);
            let mut boom = || -> R<Box<dyn Microphone>> { panic!("a bug") };
            let mut quiet = mic;
            let m: &mut dyn FnMut() -> R<Box<dyn Microphone>> = if way == "crashed" { &mut boom } else { &mut quiet };
            let _ = measure(&sp, &host, &store, m, &quick(), &cancel, &mut |l| {
                if way == "stopped" && l.starts_with("pass 1/") {
                    assert_eq!(store.note_count(), 1, "the note is there while the speaker is changed");
                    cancel.store(true, Ordering::SeqCst);
                }
            });
            assert_eq!(store.note_count(), 0, "{way}");
            assert_eq!((sp.state().volume, sp.state().trueplay), (60, Trueplay::Off), "{way}");
        }
    }

    #[test]
    fn a_run_killed_in_its_first_pass_is_put_back_at_the_next_start() {
        let d = die_in_first_pass(&tuned_off(60), &quick());
        assert_ne!(d.state.volume, 60, "it was at the measurement volume when it died");
        let (dead, store) = left_behind(&d, FakeSpeaker::new());
        assert_ne!(dead.media().unwrap().uri, dead.player().tv_uri(), "still on the noise");
        let m = said(recover::recover_locked(&dead, &store));
        assert!(m.contains("Last time the measurement of Fake Room ended") && m.contains("volume 60") && m.contains("Trueplay off"), "{m}");
        let st = dead.state();
        assert_eq!((st.volume, st.trueplay), (60, Trueplay::Off));
        assert_eq!(dead.media().unwrap().uri, dead.player().tv_uri(), "back on the TV input");
        assert_eq!(store.note_count(), 0);
        assert_eq!(recover::recover_locked(&dead, &store), Recovery::Nothing, "and once is enough");
    }

    #[test]
    fn a_run_killed_between_two_of_its_own_restore_steps_finishes_the_job() {
        let d = die_in_first_pass(&tuned_off(60), &quick());
        let (dead, store) = left_behind(&d, FakeSpeaker::new());
        // the volume was put back, then the process ended: Trueplay and the source were not
        dead.edit(|s| s.volume = 60);
        let m = said(recover::recover_locked(&dead, &store));
        assert!(!m.contains("volume") && m.contains("Trueplay off") && m.contains("the source"), "{m}");
        assert_eq!((dead.state().volume, dead.state().trueplay), (60, Trueplay::Off));
        assert_eq!(dead.media().unwrap().uri, dead.player().tv_uri());
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_run_killed_after_everything_was_back_says_nothing_and_removes_the_note() {
        let d = die_in_first_pass(&tuned_off(60), &quick());
        let (dead, store) = left_behind(&d, tuned_off(60));
        dead.edit(|s| {
            s.volume = 60;
            s.trueplay = Trueplay::Off;
        });
        let tv = dead.player().tv_uri();
        dead.set_media(&crate::domain::Media { uri: tv, meta: String::new() }).unwrap();
        // the TV input idles in PLAYING
        dead.edit(|s| s.transport = "PLAYING".into());
        assert_eq!(recover::recover_locked(&dead, &store), Recovery::Done(None));
        assert!(dead.writes().is_empty());
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_note_that_no_longer_matches_the_speaker_changes_nothing_and_says_so() {
        let d = die_in_first_pass(&tuned_off(60), &quick());
        let (dead, store) = left_behind(&d, FakeSpeaker::new());
        // since then: someone turned it up, switched Trueplay and played Spotify
        dead.edit(|s| {
            s.volume = 55;
            s.trueplay = Trueplay::On;
        });
        dead.set_media(&crate::domain::Media { uri: "x-sonos-spotify:track".into(), meta: String::new() }).unwrap();
        let m = said(recover::recover_locked(&dead, &store));
        assert!(m.contains("Left alone") && m.contains("the volume is 55") && m.contains("Trueplay is on"), "{m}");
        assert!(!m.contains("Put back"), "{m}");
        assert!(dead.writes().is_empty(), "nothing was written");
        assert_eq!(dead.media().unwrap().uri, "x-sonos-spotify:track");
        assert_eq!(store.note_count(), 0, "the note is done with");
    }

    #[test]
    fn the_volume_is_left_alone_when_only_it_changed() {
        let d = die_in_first_pass(&tuned_off(60), &quick());
        let (dead, store) = left_behind(&d, FakeSpeaker::new());
        dead.edit(|s| s.volume = 55);
        let m = said(recover::recover_locked(&dead, &store));
        assert!(m.contains("the volume is 55") && m.contains("Trueplay off") && m.contains("the source"), "still on our noise: {m}");
        assert_eq!(dead.state().volume, 55);
        assert_eq!(dead.media().unwrap().uri, dead.player().tv_uri());
    }

    #[test]
    fn a_stale_note_is_dealt_with_before_a_new_measurement_starts() {
        let d = die_in_first_pass(&tuned_off(60), &quick());
        let (dead, store) = left_behind(&d, FakeSpeaker::new());
        let mut lines = Vec::new();
        let mut m = mic;
        measure(&dead, &FakeHost::default(), &store, &mut m, &quick(), &AtomicBool::new(false), &mut |l| lines.push(l.to_string())).unwrap();
        assert!(lines[0].starts_with("Last time the measurement of Fake Room ended"), "{lines:?}");
        // the new run measured from the restored sound: volume 60, Trueplay off
        assert_eq!((dead.state().volume, dead.state().trueplay), (60, Trueplay::Off));
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn nothing_new_starts_while_the_old_note_cannot_be_dealt_with() {
        let d = die_in_first_pass(&tuned_off(60), &quick());
        let (dead, store) = left_behind(&d, FakeSpeaker::new());
        dead.fail_reads(true);
        let e = measure(&dead, &FakeHost::default(), &store, &mut mic, &quick(), &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string();
        assert!(e.contains("couldn't reach the speaker to put things back") && e.ends_with("Sort that out first, then measure again."), "{e}");
        assert!(dead.writes().is_empty());
        assert_eq!(store.note_text(ME).as_deref(), Some(d.note.as_str()), "the note is still there, untouched");
    }

    #[test]
    fn a_broken_note_is_reported_and_removed_and_a_measurement_goes_on() {
        let sp = tuned_off(60);
        for (what, text) in [("garbage", "hello".to_string()), ("empty", String::new()), ("too big", "x".repeat(crate::domain::note::MAX_NOTE as usize + 1))] {
            let store = MemStore::default();
            store.put_note_text(ME, &text);
            let m = said(recover::recover_locked(&sp, &store));
            assert!(m.contains("couldn't be used") && m.contains("We removed it and changed nothing") && m.contains("Sonos app"), "{what}: {m}");
            assert_eq!(store.note_count(), 0, "{what}");
        }
        assert!(sp.writes().is_empty());
        // a note that is for another room is just as broken
        let d = die_in_first_pass(&tuned_off(60), &quick());
        let store = MemStore::default();
        store.put_note_text(ME, &d.note.replace(ME, "RINCON_SOMEONE_ELSE"));
        assert!(said(recover::recover_locked(&sp, &store)).contains("another room"));
        assert!(sp.writes().is_empty());
    }

    #[test]
    fn a_clock_rules_profile_that_is_on_is_not_put_back_by_a_measurement() {
        let (sp, store) = (tuned_off(60), MemStore::default());
        sp.edit(|s| s.sub = 0);
        store.hold_by_clock(ME);
        let mut m = mic;
        let e = measure(&sp, &FakeHost::default(), &store, &mut m, &quick(), &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string();
        assert!(e.contains("A profile from a clock rule is on Fake Room") && e.contains("nothing was changed"), "{e}");
        assert!(sp.writes().is_empty() && sp.actions().is_empty(), "no noise, no change");
        assert_eq!((sp.state().sub, store.note_count()), (0, 1), "the rule's profile and its note stay");
    }

    #[test]
    fn a_note_that_cannot_take_the_source_stops_the_run_before_any_noise_and_the_group_comes_back() {
        for fail_from in [1, 2] {
            let sp = follower();
            let store = MemStore::default();
            store.fail_note_saves_from.store(fail_from, Ordering::SeqCst);
            let mut m = mic;
            let e = measure(&sp, &FakeHost::default(), &store, &mut m, &ungrouping(), &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string();
            assert!(e.contains("nothing was changed") && e.contains("try again"), "{fail_from}: {e}");
            assert!(sp.actions().is_empty() && sp.writes().is_empty(), "no noise: {:?}", sp.actions());
            assert_eq!(sp.grouped_with().unwrap(), names(&["Kitchen", "Office"]), "{fail_from}: the group is back");
            assert_eq!((sp.state().volume, store.note_count()), (60, 0), "{fail_from}");
        }
    }

    #[test]
    fn without_a_place_for_notes_the_run_does_not_start() {
        let (sp, store) = (tuned_off(60), MemStore::default());
        store.fail_note_saves.store(true, Ordering::SeqCst);
        let mut m = mic;
        let e = measure(&sp, &FakeHost::default(), &store, &mut m, &quick(), &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string();
        assert!(e.contains("nothing was changed") && e.contains("try again"), "{e}");
        assert!(sp.writes().is_empty() && sp.actions().is_empty(), "no noise, no change");
        assert_eq!((sp.state().volume, sp.state().trueplay, store.note_count()), (60, Trueplay::Off, 0));
    }

    #[test]
    fn a_grouped_room_killed_while_alone_gets_its_group_back() {
        let d = die_in_first_pass(&follower(), &ungrouping());
        assert!(d.state.grouped_with.is_empty(), "it was alone when it died");
        let base = follower();
        base.leave().unwrap();
        let (dead, store) = left_behind(&d, base);
        let m = said(recover::recover_locked(&dead, &store));
        assert!(m.contains("group back, Fake Room plays with Kitchen"), "{m}");
        assert_eq!(dead.changes(), ["leave", "join RINCON_K"]);
        assert_eq!(dead.grouped_with().unwrap(), names(&["Kitchen", "Office"]));
        assert_eq!((dead.state().volume, dead.joined_at()), (60, vec![(60, Trueplay::On)]), "the group comes back last");
        assert_eq!(store.note_count(), 0);

        // a room that led its group: its rooms join it again
        let d = die_in_first_pass(&leader(), &ungrouping());
        let base = leader();
        base.leave().unwrap();
        let (dead, store) = left_behind(&d, base);
        assert!(said(recover::recover_locked(&dead, &store)).contains("play with Fake Room"));
        for member in ["RINCON_K", "RINCON_O"] {
            assert_eq!(dead.coordinator_of(member).unwrap(), ME, "{member}");
        }
    }

    /// A run killed in the quiet room, with the music stopped: the one case where recover says the music stays stopped.
    fn killed_in_the_quiet_room(sp: &FakeSpeaker, o: &Opts, base: FakeSpeaker) -> (FakeSpeaker, MemStore) {
        let d = die_in_quiet_room(sp, o);
        let (dead, store) = left_behind(&d, base);
        dead.edit(|s| s.transport = "STOPPED".into());
        (dead, store)
    }

    /// The killed run's note with one thing changed in it.
    fn with_note(d: &Died, f: impl FnOnce(&mut crate::domain::note::Measure)) -> Died {
        let mut note = crate::domain::note::Note::from_text(&d.note).unwrap();
        let crate::domain::note::Job::Measure(m) = &mut note.job else { panic!("a measurement note") };
        f(m);
        Died { note: note.to_text(), state: d.state.clone(), media: d.media.clone() }
    }

    fn measure_of(d: &Died) -> crate::domain::note::Measure {
        let crate::domain::note::Job::Measure(m) = crate::domain::note::Note::from_text(&d.note).unwrap().job else { panic!("a measurement note") };
        *m
    }

    /// What the next start says when only one of the volume, the source and the measured setting is still ours and the
    /// speaker is stopped. The music line ("it stays stopped") must not be said next to a line about what was put back.
    #[test]
    fn the_music_line_is_not_said_next_to_something_that_is_still_changed() {
        let d = die_in_quiet_room(&music_room(), &Opts { vol: Some(40), ..forced() });
        let m = measure_of(&d);
        assert_ne!(m.volume, m.set_volume, "the noise volume differs, so the volume can be ours");
        let ours = m.ours.clone().expect("the note knows what our noise looks like");
        let (volume, setting) = (m.set_volume, if m.change.first != m.was { m.change.first } else { m.change.second });
        // only the volume is still ours
        let (dead, store) = left_behind(&d, FakeSpeaker::new());
        dead.edit(|s| {
            s.volume = volume;
            s.transport = "STOPPED".into();
        });
        let text = said(recover::recover_locked(&dead, &store));
        assert!(text.contains("volume") && !text.contains("stays stopped"), "volume: {text}");
        // only the source is still ours
        let (dead, store) = left_behind(&d, FakeSpeaker::new());
        dead.edit(|s| s.transport = "STOPPED".into());
        dead.set_media(&crate::domain::Media { uri: format!("{ours}pink.wav"), meta: String::new() }).unwrap();
        let text = said(recover::recover_locked(&dead, &store));
        assert!(text.contains("source") && !text.contains("stays stopped"), "source: {text}");
        // only the measured setting is still ours: the note says it is open, and the volume and the source are back
        let open = with_note(&d, |m| m.open_setting = true);
        let (dead, store) = left_behind(&open, FakeSpeaker::new());
        dead.edit(|s| {
            s.transport = "STOPPED".into();
            s.trueplay = if setting == Value::On(true) { Trueplay::On } else { Trueplay::Off };
        });
        assert_ne!(dead.read().unwrap().value(Setting::Trueplay), Some(m.was), "the setting is not what it was");
        let text = said(recover::recover_locked(&dead, &store));
        assert!(text.contains("Trueplay") && !text.contains("stays stopped"), "setting: {text}");
    }

    #[test]
    fn a_tv_input_stopped_in_the_quiet_room_is_started_again_at_the_next_start() {
        let sp = tv_room(33554434);
        sp.stop_silences_tv(true);
        let d = die_in_quiet_room(&sp, &forced());
        assert_eq!(d.state.transport, "STOPPED");
        let (dead, store) = left_behind(&d, FakeSpeaker::new());
        dead.edit(|s| s.transport = "STOPPED".into());
        let text = said(recover::recover_locked(&dead, &store));
        assert!(text.contains("the TV input, playing again") && !text.contains("stays stopped"), "{text}");
        assert_eq!(dead.state().transport, "PLAYING");
        assert_eq!(store.note_count(), 0);
        // the TV comes back only when nobody else took the speaker: another source, or a pause, is the person's
        let other = |uri: &str, transport: &str| {
            let (dead, store) = left_behind(&d, FakeSpeaker::new());
            dead.set_media(&crate::domain::Media { uri: uri.into(), meta: String::new() }).unwrap();
            dead.edit(|s| s.transport = transport.into());
            let shown = recover::recover_locked(&dead, &store);
            (dead.state().transport, format!("{shown:?}"))
        };
        let (transport, shown) = other(QUEUE, "STOPPED");
        assert_eq!(transport, "STOPPED", "the person put the queue on: {shown}");
        let (transport, shown) = other(&sp.player().tv_uri(), "PAUSED_PLAYBACK");
        assert_eq!(transport, "PAUSED_PLAYBACK", "the person paused the TV: {shown}");
        // a TV that does not start is said to stay stopped
        let (dead, store) = left_behind(&d, FakeSpeaker::new());
        dead.edit(|s| s.transport = "STOPPED".into());
        dead.fail_next_plays(1);
        let text = said(recover::recover_locked(&dead, &store));
        assert!(text.contains("stays stopped") && !text.contains("playing again"), "{text}");
    }

    #[test]
    fn a_tv_input_that_does_not_start_at_the_next_start_is_said_to_stay_stopped() {
        let sp = tv_room(33554434);
        sp.stop_silences_tv(true);
        let d = die_in_quiet_room(&sp, &forced());
        let (dead, store) = left_behind(&d, FakeSpeaker::new());
        dead.edit(|s| s.transport = "STOPPED".into());
        // play is accepted and the speaker stays stopped: the answer to play alone does not say it started
        dead.stays_stopped(true);
        let text = said(recover::recover_locked(&dead, &store));
        assert!(text.contains("stays stopped") && !text.contains("playing again"), "{text}");
        assert_eq!(dead.state().transport, "STOPPED");
    }

    #[test]
    fn a_setting_that_cannot_be_read_after_a_kill_in_the_quiet_room_does_not_also_say_nothing_was_changed() {
        let (dead, store) = killed_in_the_quiet_room(&tuned_off(60), &quick(), FakeSpeaker::new());
        dead.fail_reading(&[Setting::Trueplay]);
        let Recovery::Pending(m) = recover::recover_locked(&dead, &store) else { panic!("an unread setting is pending") };
        assert!(m.contains("couldn't read Trueplay") && !m.contains("stopped for the quiet part"), "{m}");
        // read again, the music line is the only thing left to say
        dead.fail_reading(&[]);
        let m = said(recover::recover_locked(&dead, &store));
        assert!(m.contains("stopped for the quiet part"), "{m}");
    }

    #[test]
    fn a_room_taken_out_of_its_group_before_a_kill_in_the_quiet_room_is_rejoined_and_not_called_unchanged() {
        let base = follower();
        base.leave().unwrap();
        let (dead, store) = killed_in_the_quiet_room(&follower(), &ungrouping(), base);
        let m = said(recover::recover_locked(&dead, &store));
        assert!(m.contains("group back") && !m.contains("stopped for the quiet part"), "{m}");
        assert_eq!(dead.grouped_with().unwrap(), names(&["Kitchen", "Office"]));
    }

    #[test]
    fn a_layout_that_cannot_be_read_after_a_kill_in_the_quiet_room_is_joined_by_hand_and_not_called_unchanged() {
        let base = follower();
        base.leave().unwrap();
        let (dead, store) = killed_in_the_quiet_room(&follower(), &ungrouping(), base);
        dead.fail_group_check(true);
        let Recovery::Pending(m) = recover::recover_locked(&dead, &store) else { panic!("the group is not known to be back: pending") };
        assert!(m.contains("couldn't check which rooms Fake Room plays with") && m.contains("sonostune --room") && !m.contains("stopped for the quiet part"), "{m}");
    }

    #[test]
    fn a_layout_that_cannot_be_read_at_the_next_start_neither_groups_nor_ungroups_and_keeps_the_note() {
        let d = die_in_first_pass(&follower(), &ungrouping());
        let base = follower();
        base.leave().unwrap();
        let (dead, store) = left_behind(&d, base);
        dead.fail_group_check(true);
        let Recovery::Pending(m) = recover::recover_locked(&dead, &store) else { panic!("the group is not known to be back: pending") };
        assert!(m.contains("couldn't check which rooms Fake Room plays with") && m.contains("sonostune --room"), "{m}");
        assert_eq!(dead.changes(), ["leave"], "nothing was joined or left on a guess (the one leave is the setup's)");
        assert_eq!(dead.state().volume, 60, "the volume is put back all the same");
        assert_eq!(store.note_count(), 1, "the note stays, so the next start looks again");
        dead.fail_group_check(false);
        let m = said(recover::recover_locked(&dead, &store));
        assert!(m.contains("group back"), "{m}");
        assert_eq!(dead.changes(), ["leave", "join RINCON_K"]);
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_room_that_was_grouped_elsewhere_since_is_not_pulled_back() {
        let d = die_in_first_pass(&follower(), &ungrouping());
        let base = follower();
        base.leave().unwrap();
        let (dead, store) = left_behind(&d, base);
        dead.edit(|s| s.grouped_with = names(&["Bedroom"]));
        let m = said(recover::recover_locked(&dead, &store));
        assert!(m.contains("Left alone") && m.contains("the room is grouped with Bedroom now"), "{m}");
        assert_eq!(dead.changes(), ["leave"], "no join");
    }

    #[test]
    fn a_group_that_would_not_come_back_keeps_the_note_for_the_next_start() {
        let (sp, host) = (follower(), FakeHost::default());
        sp.fail_join(true);
        let (r, _, store) = run_grouped(&sp, &host, &mut mic, false);
        assert!(r.is_err());
        assert_eq!(store.note_count(), 1, "something is not back, so the note stays");
        // the next start, with the speaker answering again
        sp.fail_join(false);
        let m = said(recover::recover_locked(&sp, &store));
        assert!(m.contains("group back"), "{m}");
        assert_eq!(sp.coordinator_of(ME).unwrap(), "RINCON_K");
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_room_that_cant_leave_its_group_leaves_no_note_either() {
        let (sp, host) = (follower(), FakeHost::default());
        sp.fail_group_change(true);
        let (r, _, store) = run_grouped(&sp, &host, &mut mic, false);
        assert!(r.is_err());
        assert_eq!(store.note_count(), 0);
    }


    /// The note a run left, written some time ago.
    fn note_from(secs_ago: u64, text: &str) -> String {
        let n = crate::domain::note::Note::from_text(text).unwrap();
        crate::domain::note::Note { since: recover::unix_now() - secs_ago, ..n }.to_text()
    }

    #[test]
    fn a_group_is_only_put_back_from_a_note_less_than_an_hour_old() {
        let d = die_in_first_pass(&follower(), &ungrouping());
        for (ago, back) in [(0, true), (crate::domain::note::GROUP_FRESH - 60, true), (crate::domain::note::GROUP_FRESH + 60, false)] {
            let base = follower();
            base.leave().unwrap();
            let (dead, store) = left_behind(&d, base);
            store.put_note_text(ME, &note_from(ago, &d.note));
            let m = said(recover::recover_locked(&dead, &store));
            assert_eq!(dead.changes() == ["leave", "join RINCON_K"], back, "{ago} s old: {m}");
            // the volume and the rest still go back from an old enough note: only the group waits for a person
            assert_eq!(dead.state().volume, 60, "{ago}: {m}");
            assert_eq!(m.contains("too old to rejoin"), !back, "{m}");
            assert_eq!(store.note_count(), 0);
        }
    }

    #[test]
    fn a_measurement_note_older_than_a_day_changes_nothing() {
        let d = die_in_first_pass(&tuned_off(60), &quick());
        let (dead, store) = left_behind(&d, FakeSpeaker::new());
        store.put_note_text(ME, &note_from(crate::domain::note::STALE_AFTER + 60, &d.note));
        let m = said(recover::recover_locked(&dead, &store));
        assert!(m.contains("too long ago") && m.contains("the volume was 60"), "{m}");
        assert!(dead.writes().is_empty() && dead.changes().is_empty());
        assert_ne!(dead.media().unwrap().uri, dead.player().tv_uri(), "still where it was left");
        assert_eq!(store.note_count(), 0);
    }


    /// A follower killed while alone, with \`tweak\` done to what answers at the old addresses.
    fn dead_follower(d: &Died, tweak: impl FnOnce(&FakeSpeaker)) -> (FakeSpeaker, MemStore) {
        let base = follower();
        base.leave().unwrap();
        tweak(&base);
        left_behind(d, base)
    }

    #[test]
    fn a_group_is_only_rejoined_when_the_device_at_the_old_address_is_still_that_room() {
        let d = die_in_first_pass(&follower(), &ungrouping());
        // another device has that address now
        let (dead, store) = dead_follower(&d, |s| s.knows("192.0.2.20", "RINCON_SOMEONE_ELSE"));
        let m = said(recover::recover_locked(&dead, &store));
        assert!(m.contains("not put back in its group") && m.contains("not Kitchen any more") && m.contains(&format!("To join again, run: sonostune --room {} group {}", crate::app::regroup::shell_word("Fake Room"), crate::app::regroup::shell_word("Kitchen"))), "{m}");
        assert_eq!(dead.changes(), ["leave"], "nothing was joined");
        assert_eq!(dead.state().volume, 60, "the rest still went back");
        assert_eq!(store.note_count(), 0);
        // nothing answers there
        let (dead, store) = dead_follower(&d, |s| s.nobody_answers());
        let m = said(recover::recover_locked(&dead, &store));
        assert!(m.contains("nothing answered at Kitchen's old address") && m.contains("To join again"), "{m}");
        assert_eq!(dead.changes(), ["leave"]);
        // the right device: joined, as before
        let (dead, store) = dead_follower(&d, |_| {});
        assert!(said(recover::recover_locked(&dead, &store)).contains("group back"));
        assert_eq!(dead.changes(), ["leave", "join RINCON_K"]);
    }

    #[test]
    fn a_room_that_led_is_only_joined_by_rooms_that_are_still_themselves() {
        let d = die_in_first_pass(&leader(), &ungrouping());
        let base = leader();
        base.leave().unwrap();
        base.knows("192.0.2.21", "RINCON_NOT_OFFICE");
        let (dead, store) = left_behind(&d, base);
        let m = said(recover::recover_locked(&dead, &store));
        assert!(m.contains("not Office any more"), "{m}");
        assert!(dead.changes() == ["leave"], "none of the members joined, not even Kitchen: {:?}", dead.changes());
    }

    // ---- measuring a setting other than Trueplay

    fn loudness() -> Change {
        Change::parse(Setting::Loudness, None).unwrap()
    }

    fn sub_0_to_4() -> Change {
        Change::parse(Setting::Sub, Some("0,4")).unwrap()
    }

    /// A speaker that is not tuned (so Trueplay can't be switched), with loudness off and the sub at +2.
    fn untuned(volume: i64) -> FakeSpeaker {
        let sp = FakeSpeaker::new();
        sp.edit(|s| {
            s.volume = volume;
            s.trueplay = Trueplay::NotTuned;
            s.loudness = false;
            s.sub = 2;
            s.format = AudioFormat(0);
            s.transport = "STOPPED".into();
        });
        sp
    }

    fn of(change: Change) -> Opts {
        Opts { change, ..quick() }
    }

    #[test]
    fn a_switch_is_measured_in_a_room_that_was_never_tuned_and_trueplay_is_never_touched() {
        let (sp, store, host) = (untuned(60), MemStore::default(), FakeHost::default());
        let mut lines = Vec::new();
        let c = measure(&sp, &host, &store, &mut mic, &of(loudness()), &AtomicBool::new(false), &mut |l| lines.push(l.to_string())).unwrap();
        assert_eq!(c.change, loudness());
        assert!(!sp.writes().contains(&Setting::Trueplay), "Trueplay was not written: {:?}", sp.writes());
        // before the first pass, then on and off in each of the two pairs, then back to what it was
        assert_eq!(sp.values_written(Setting::Loudness), [true, true, false, true, false, false].map(Value::On));
        assert!(lines.iter().any(|l| l.starts_with("pass 1/4 loudness on, listening")), "{lines:?}");
        assert!(lines.iter().any(|l| l.starts_with("pass 2/4 loudness off, listening")), "{lines:?}");
        assert!(lines.last().unwrap().contains("loudness off") && lines.last().unwrap().contains("volume 60"), "{lines:?}");
        assert_eq!((sp.state().volume, sp.state().loudness, sp.state().trueplay), (60, false, Trueplay::NotTuned));
        assert!(c.file.is_some() && store.curve_count() == 1 && store.note_count() == 0);
    }

    #[test]
    fn two_values_of_a_level_are_measured_and_the_level_goes_back() {
        let (sp, store, host) = (untuned(60), MemStore::default(), FakeHost::default());
        let mut lines = Vec::new();
        let c = measure(&sp, &host, &store, &mut mic, &of(sub_0_to_4()), &AtomicBool::new(false), &mut |l| lines.push(l.to_string())).unwrap();
        assert_eq!(c.change, sub_0_to_4());
        assert_eq!(sp.values_written(Setting::Sub), [4, 4, 0, 4, 0, 2].map(Value::Level));
        assert!(lines.iter().any(|l| l.starts_with("pass 1/4 sub +4, listening")) && lines.iter().any(|l| l.starts_with("pass 2/4 sub +0, listening")), "{lines:?}");
        assert!(lines.last().unwrap().contains("sub +2"), "{lines:?}");
        assert_eq!(sp.state().sub, 2);
    }

    /// One run of a setting, ending in the given way. The speaker must be as it was, and no note left.
    fn way_out(way: &str, change: Change) -> (FakeSpeaker, MemStore) {
        let sp = untuned(60);
        let host = FakeHost { fail: way == "failed", ..FakeHost::default() };
        let store = MemStore::default();
        let cancel = AtomicBool::new(false);
        let mut boom = || -> R<Box<dyn Microphone>> { panic!("a bug") };
        let mut quiet = mic;
        let m: &mut dyn FnMut() -> R<Box<dyn Microphone>> = if way == "crashed" { &mut boom } else { &mut quiet };
        let _ = measure(&sp, &host, &store, m, &of(change), &cancel, &mut |l| {
            if way == "stopped" && l.starts_with("pass 1/") {
                assert_eq!(store.note_count(), 1, "the note is there while the speaker is changed");
                cancel.store(true, Ordering::SeqCst);
            }
        });
        (sp, store)
    }

    #[test]
    fn the_measured_setting_goes_back_when_the_run_finishes() {
        for change in [loudness(), sub_0_to_4()] {
            let (sp, store) = way_out("finished", change);
            assert_eq!((sp.state().loudness, sp.state().sub, sp.state().volume), (false, 2, 60), "{change:?}");
            assert_eq!(store.note_count(), 0);
            assert_eq!(store.curve_count(), 1);
        }
    }

    #[test]
    fn the_measured_setting_goes_back_when_the_run_is_stopped() {
        for change in [loudness(), sub_0_to_4()] {
            let (sp, store) = way_out("stopped", change);
            assert_eq!((sp.state().loudness, sp.state().sub, sp.state().volume), (false, 2, 60), "{change:?}");
            assert_eq!((store.note_count(), store.curve_count()), (0, 0));
        }
    }

    #[test]
    fn the_measured_setting_goes_back_when_the_run_fails() {
        for change in [loudness(), sub_0_to_4()] {
            let (sp, store) = way_out("failed", change);
            assert_eq!((sp.state().loudness, sp.state().sub, sp.state().volume), (false, 2, 60), "{change:?}");
            assert_eq!((store.note_count(), store.curve_count()), (0, 0));
        }
    }

    #[test]
    fn the_measured_setting_goes_back_when_the_run_panics() {
        for change in [loudness(), sub_0_to_4()] {
            let (sp, store) = way_out("crashed", change);
            assert_eq!((sp.state().loudness, sp.state().sub, sp.state().volume), (false, 2, 60), "{change:?}");
            assert_eq!(store.note_count(), 0);
        }
        // and a panic after the setting was switched, in the middle of the passes
        let sp = untuned(60);
        let store = MemStore::default();
        let mut mic = mic;
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            measure(&sp, &FakeHost::default(), &store, &mut mic, &of(loudness()), &AtomicBool::new(false), &mut |l| {
                if l.starts_with("pass 2/") {
                    panic!("a bug in the log");
                }
            })
        }));
        assert!(r.is_ok(), "the use case catches it itself");
        assert_eq!((sp.state().loudness, store.note_count()), (false, 0));
    }

    #[test]
    fn a_setting_that_cannot_be_put_back_says_so_and_the_next_start_does_it() {
        for (change, field) in [(loudness(), Setting::Loudness), (sub_0_to_4(), Setting::Sub)] {
            let sp = untuned(60);
            let (r, store) = run_breaking(&sp, "pass 1/", &of(change), &|| sp.fail_writes_of(field));
            let said = r.unwrap_err().to_string();
            assert!(said.contains(&format!("The {} setting is", field.name())) && said.contains("Set it back to"), "{said}");
            assert_eq!(store.note_count(), 1, "the note stays, so the next start can try again");
            sp.clear_write_failures();
            // the volume and the source are back, but the note was saved with the setting open before the put-back: it
            // still has one of our two values, so it goes back now
            let m = said_by(recover::recover_locked(&sp, &store));
            assert!(m.contains("Put back") && m.contains(&field.name().to_lowercase()), "{m}");
            assert_eq!((sp.state().loudness, sp.state().sub), (false, 2), "{change:?}");
            assert_eq!(store.note_count(), 0);
        }
    }

    #[test]
    fn a_setting_and_a_volume_that_cannot_be_put_back_are_put_back_by_the_next_start() {
        let sp = untuned(60);
        let (r, store) = run_breaking(&sp, "pass 1/", &of(loudness()), &|| {
            sp.fail_writes_of(Setting::Loudness);
            sp.fail_writes_of(Setting::Volume);
        });
        assert!(r.is_err() && store.note_count() == 1);
        assert_eq!((sp.state().loudness, sp.state().volume), (true, 40), "both are still ours");
        sp.clear_write_failures();
        let m = said_by(recover::recover_locked(&sp, &store));
        assert!(m.contains("Put back") && m.contains("loudness off") && m.contains("volume 60"), "{m}");
        assert_eq!((sp.state().loudness, sp.state().volume, store.note_count()), (false, 60, 0));
    }

    fn said_by(r: Recovery) -> String {
        said(r)
    }

    #[test]
    fn a_killed_run_of_another_setting_is_put_back_at_the_next_start() {
        for (change, name) in [(loudness(), "loudness off"), (sub_0_to_4(), "sub +2")] {
            let d = die_in_first_pass(&untuned(60), &of(change));
            assert!(d.state.loudness || d.state.sub != 2, "it was switched when it died");
            let (dead, store) = left_behind(&d, untuned(60));
            let m = said(recover::recover_locked(&dead, &store));
            assert!(m.contains("Put back") && m.contains(name) && m.contains("volume 60") && !m.contains("Trueplay"), "{m}");
            assert_eq!((dead.state().loudness, dead.state().sub, dead.state().volume), (false, 2, 60));
            assert_eq!(dead.media().unwrap().uri, dead.player().tv_uri());
            assert_eq!(store.note_count(), 0);
            assert!(!dead.writes().contains(&Setting::Trueplay));
        }
    }

    #[test]
    fn a_setting_someone_changed_since_is_left_alone_after_a_kill() {
        // the noise is gone and the volume is back: loudness being on is somebody's choice now
        let d = die_in_first_pass(&untuned(60), &of(loudness()));
        let (dead, store) = left_behind(&d, untuned(60));
        dead.edit(|s| s.volume = 60);
        dead.set_media(&crate::domain::Media { uri: dead.player().tv_uri(), meta: String::new() }).unwrap();
        let m = said(recover::recover_locked(&dead, &store));
        assert!(m.contains("Left alone") && m.contains("loudness is on, and it was off"), "{m}");
        assert!(dead.state().loudness && !dead.writes().contains(&Setting::Loudness));
        // a level moved to a value that is neither of the two is left alone even while the noise plays
        let d = die_in_first_pass(&untuned(60), &of(sub_0_to_4()));
        let (dead, store) = left_behind(&d, untuned(60));
        dead.edit(|s| s.sub = 9);
        let m = said(recover::recover_locked(&dead, &store));
        assert!(m.contains("sub is +9, and it was +2"), "{m}");
        assert_eq!(dead.state().sub, 9);
        assert_eq!(dead.state().volume, 60, "the rest still went back");
    }

    #[test]
    fn a_hometheatre_level_is_measured_and_put_back_and_recovered_after_a_kill() {
        let change = Change::parse(Setting::MusicSurround, Some("-2,3")).unwrap();
        let speaker = || {
            let sp = untuned(60);
            sp.edit(|s| s.music_surround = Some(1));
            sp
        };
        let (host, store, sp) = (FakeHost::default(), MemStore::default(), speaker());
        measure(&sp, &host, &store, &mut mic, &of(change), &AtomicBool::new(false), &mut |_| {}).unwrap();
        assert_eq!(sp.state().music_surround, Some(1), "back where it was");
        assert!(sp.values_written(Setting::MusicSurround).contains(&Value::Level(3)) && sp.values_written(Setting::MusicSurround).contains(&Value::Level(-2)));
        assert_eq!(store.note_count(), 0);
        // killed in the first pass: the next start puts it back
        let d = die_in_first_pass(&speaker(), &of(change));
        assert_ne!(d.state.music_surround, Some(1), "it was switched when it died");
        let (dead, store) = left_behind(&d, speaker());
        dead.edit(|s| s.music_surround = d.state.music_surround);
        let m = said(recover::recover_locked(&dead, &store));
        assert!(m.contains("Put back") && m.contains("music surround level +1"), "{m}");
        assert_eq!(dead.state().music_surround, Some(1));
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_setting_the_speaker_lacks_is_refused_before_anything_is_touched() {
        let sp = untuned(60);
        sp.edit(|s| s.caps = Capabilities { sub: false, tv: false, ..s.caps });
        for (change, words) in [(sub_0_to_4(), "no sub"), (Change::parse(Setting::Night, None).unwrap(), "no TV input")] {
            let (host, store) = (FakeHost::default(), MemStore::default());
            let e = measure(&sp, &host, &store, &mut mic, &of(change), &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string();
            assert!(e.contains(words) && e.contains("Pick another setting"), "{e}");
            assert!(sp.writes().is_empty() && store.note_count() == 0 && store.curve_count() == 0);
        }
    }

    #[test]
    fn values_outside_the_range_or_the_same_are_refused_before_anything_is_touched() {
        let sp = untuned(60);
        let level = |a, b| Change { setting: Setting::Sub, first: Value::Level(a), second: Value::Level(b) };
        for (change, words) in [(level(0, 16), "-15 to 15"), (level(-16, 0), "-15 to 15"), (level(3, 3), "same")] {
            let (host, store) = (FakeHost::default(), MemStore::default());
            let e = measure(&sp, &host, &store, &mut mic, &of(change), &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string();
            assert!(e.contains(words), "{e}");
            assert!(sp.writes().is_empty() && store.note_count() == 0);
        }
        let volume = Change { setting: Setting::Volume, first: Value::Level(10), second: Value::Level(20) };
        let e = measure(&sp, &FakeHost::default(), &MemStore::default(), &mut mic, &of(volume), &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string();
        assert!(e.contains("can't be measured"), "{e}");
        assert!(sp.writes().is_empty());
    }

    #[test]
    fn trueplay_is_still_refused_in_a_room_that_was_never_tuned() {
        let sp = untuned(60);
        let e = measure(&sp, &FakeHost::default(), &MemStore::default(), &mut mic, &quick(), &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string();
        assert!(e.contains("Sonos app"), "{e}");
        assert!(sp.writes().is_empty());
    }

    #[test]
    fn a_session_from_another_app_is_not_interrupted_by_a_measurement_without_a_yes() {
        use crate::app::coded::{code_of, Code};
        let (sp, store, host) = (FakeSpeaker::new(), MemStore::default(), FakeHost::default());
        sp.plays_session("x-sonos-vli:RINCON_FAKE01400:2,spotify:6f3a9c");
        let mut mic = mic;
        // --force is about the music playing, not about this: it does not answer the question
        let o = Opts { force: true, ..quick() };
        let e = measure(&sp, &host, &store, &mut mic, &o, &AtomicBool::new(false), &mut |_| {}).unwrap_err();
        assert_eq!(code_of(&*e), Code::CantPutBack);
        assert_untouched(&sp, &store, "x-sonos-vli:RINCON_FAKE01400:2,spotify:6f3a9c");
        assert_eq!(store.note_count(), 0);
        assert!(sp.actions().is_empty(), "{:?}", sp.actions());
    }

    #[test]
    fn going_on_anyway_measures_and_says_which_source_did_not_come_back() {
        let (sp, store, host) = (FakeSpeaker::new(), MemStore::default(), FakeHost::default());
        sp.plays_session("x-sonos-vli:RINCON_FAKE01400:2,spotify:6f3a9c");
        let mut mic = mic;
        let o = Opts { force: true, anyway: true, ..quick() };
        let mut lines = Vec::new();
        let e = measure(&sp, &host, &store, &mut mic, &o, &AtomicBool::new(false), &mut |l| lines.push(l.to_string())).unwrap_err().to_string();
        assert!(!lines.iter().any(|l| l.to_lowercase().contains("switch it back")), "the log does not give the other advice: {lines:?}");
        assert!(e.contains("The speaker is not back on Spotify. Start it again in its app. If it does not start, choose the speaker again in that app."), "{e}");
        assert!(!e.contains("Sonos app"), "one advice, not two: {e}");
        assert!(!e.contains("6f3a9c") && !e.contains("vli"), "the address is never shown: {e}");
    }


    /// Everything a person reads from a run: the log lines, then the error.
    fn all_said(sp: &Arc<FakeSpeaker>, o: &Opts) -> String {
        let (lines, e) = told(sp, o);
        lines.into_iter().chain(e).collect::<Vec<_>>().join("\n")
    }

    const SESSION: &str = "x-sonos-vli:RINCON_FAKE01400:2,spotify:6f3a9c";
    const APP_ADVICE: &str = "choose the speaker again in that app";

    #[test]
    fn app_music_that_is_not_back_gives_its_advice_once_in_everything_the_person_reads() {
        let anyway = || Opts { force: true, anyway: true, ..quick() };
        // the speaker refuses the source: the error has the advice, the log only says it stopped
        let sp = room_playing(SESSION);
        let said = all_said(&sp, &anyway());
        assert_eq!(said.matches(APP_ADVICE).count(), 1, "{said}");
        assert!(said.contains("Spotify is stopped."), "the log still says the music was stopped: {said}");
        assert!(said.contains("The speaker is not back on Spotify. Start it again in its app."), "{said}");
        // the speaker says yes and stays on the noise (the stuck branch, with a session source)
        let sp = room_playing(SESSION);
        sp.ignore_set_media(true);
        let said = all_said(&sp, &anyway());
        assert_eq!(said.matches(APP_ADVICE).count(), 1, "{said}");
        assert!(said.contains("The speaker is still on the test noise. Start Spotify again in its app."), "{said}");
        assert!(said.contains("Spotify is stopped."), "{said}");
        // the stop was not seen: the log says so without advice, the error has it
        let sp = room_playing(SESSION);
        sp.fail_transport(true);
        let said = all_said(&sp, &anyway());
        assert_eq!(said.matches(APP_ADVICE).count(), 1, "{said}");
        assert!(said.contains("could not check that it did"), "the log still says it could not check: {said}");
        assert!(said.contains("The speaker is not back on Spotify."), "{said}");
    }

    #[test]
    fn music_that_is_back_in_order_gives_its_advice_once_in_the_log() {
        // the queue is put back fine: the log line is the only place with the advice
        let said = all_said(&room_playing(QUEUE), &forced());
        assert_eq!(said.matches("Start it again yourself, in the Sonos app.").count(), 1, "{said}");
        assert!(!said.contains("Switch it back"), "{said}");
        // the stop was not seen, and nothing else is wrong: the log line has the advice, once
        let sp = room_playing(QUEUE);
        sp.fail_transport(true);
        let said = all_said(&sp, &forced());
        assert_eq!(said.matches("start it again yourself, in the Sonos app").count(), 1, "{said}");
        assert!(said.contains("could not check that it did"), "{said}");
    }

    #[test]
    fn a_room_with_nothing_selected_ends_on_the_tv_input_or_the_queue_because_a_source_cannot_be_unselected() {
        // A speaker that was never given anything has an empty address. The put-back can only select something, so it
        // takes the TV input (silent until the TV talks) or, without a TV, the queue (the speaker's own, empty at first).
        // Selecting an empty address has not been tried on a real speaker, so nothing tries it.
        for (tv, ends_on) in [(true, "x-sonos-htastream:"), (false, "x-rincon-queue:")] {
            let sp = FakeSpeaker::new();
            sp.edit(|s| {
                s.volume = 30;
                s.format = AudioFormat(0);
                s.caps = Capabilities { tv, ..s.caps };
                s.transport = "STOPPED".into();
            });
            sp.set_media(&crate::domain::Media { uri: String::new(), meta: String::new() }).unwrap();
            let (host, store) = (FakeHost::default(), MemStore::default());
            let mut mic = mic;
            let mut lines = Vec::new();
            measure(&sp, &host, &store, &mut mic, &quick(), &AtomicBool::new(false), &mut |l| lines.push(l.to_string())).unwrap();
            let after = sp.media().unwrap().uri;
            assert!(after.starts_with(ends_on), "tv {tv}: {after}");
            assert_eq!((sp.state().volume, store.note_count()), (30, 0));
            // the log names where it ended, so the person can see it
            assert!(lines.iter().any(|l| l.starts_with("put back:") && l.ends_with(if tv { "source TV" } else { "source queue" })), "{lines:?}");
        }
    }

    #[test]
    fn a_session_that_is_still_on_the_noise_gets_the_app_advice_and_the_rest_the_sonos_app() {
        assert_eq!(
            msg!("measure-still-noise", kind = "session", label = "Spotify"),
            "The speaker is still on the test noise. Start Spotify again in its app. If it does not start, choose the speaker again in that app."
        );
        for kind in ["tv", "queue", "radio", "other"] {
            assert_eq!(msg!("measure-still-noise", kind = kind, label = "TV"), "The speaker is still on the test noise. Switch it back to TV in the Sonos app.", "{kind}");
            assert_eq!(msg!("measure-not-back-source", kind = kind, label = "TV"), "The speaker is not back on TV. Switch it back in the Sonos app.", "{kind}");
        }
    }

    #[test]
    fn in_dutch_a_source_after_op_or_naar_has_its_article_but_a_bare_name_does_not() {
        use crate::domain::player::{label_after_word, plain_label_after};
        crate::i18n::tests::in_language("nl", || {
            let (queue, radio, tv) = ("x-rincon-queue:RINCON_X#0", "x-sonosapi-stream:s24861?sid=254&flags=8224&sn=0", "x-sonos-htastream:RINCON_X:spdif");
            for (uri, tail, bare, not_back, noise) in [
                (queue, "de wachtrij", "wachtrij", "De wachtrij is niet teruggezet. Kies hem weer in de Sonos-app.", "De speaker staat nog op de testruis. Kies de wachtrij weer in de Sonos-app."),
                (radio, "de radio", "radio", "De speaker staat niet terug op de radio. Zet hem terug in de Sonos-app.", "De speaker staat nog op de testruis. Zet hem in de Sonos-app terug op de radio."),
                (tv, "tv", "tv", "De speaker staat niet terug op tv. Zet hem terug in de Sonos-app.", "De speaker staat nog op de testruis. Zet hem in de Sonos-app terug op tv."),
            ] {
                let said = plain_label_after(uri);
                assert_eq!(said, tail);
                assert_eq!(plain_source_label(uri), bare, "the bare name stays for the log, the window and --json");
                assert_eq!(msg!("measure-not-back-source", kind = source_kind(uri).0, label = said.as_str()), not_back);
                assert_eq!(msg!("measure-still-noise", kind = source_kind(uri).0, label = said.as_str()), noise);
            }
            let by_file = label_after_word(queue);
            assert_eq!(by_file, "de wachtrij");
            assert_eq!(msg!("announce-not-back-source", room = "Woonkamer", label = by_file.as_str(), why = "geen antwoord"), "Woonkamer is niet teruggegaan naar de wachtrij (geen antwoord). Start het opnieuw in de Sonos-app. Is het muziek uit een app zoals Spotify en start het niet, kies dan in die app opnieuw de speaker.");
            // a track in the queue is named by its file, so it gets no article
            assert_eq!(label_after_word("x-file-cifs://nas/muziek/lied.mp3"), "lied.mp3");
        });
    }

    #[test]
    fn in_dutch_a_measure_that_cannot_put_the_source_back_names_it_with_its_article() {
        let radio_uri = radio().uri;
        let tv = "x-sonos-htastream:RINCON_FAKE01400:spdif";
        for (uri, not_back, noise) in [
            (QUEUE, "De wachtrij is niet teruggezet. Kies hem weer in de Sonos-app.", "De speaker staat nog op de testruis. Kies de wachtrij weer in de Sonos-app."),
            (radio_uri.as_str(), "De speaker staat niet terug op de radio. Zet hem terug in de Sonos-app.", "De speaker staat nog op de testruis. Zet hem in de Sonos-app terug op de radio."),
            (tv, "De speaker staat niet terug op tv. Zet hem terug in de Sonos-app.", "De speaker staat nog op de testruis. Zet hem in de Sonos-app terug op tv."),
        ] {
            // the speaker refuses to switch back
            let sp = room_playing(uri);
            sp.fail_set_media_from(1);
            let said = crate::i18n::tests::in_language("nl", || all_said(&sp, &forced()));
            assert!(said.contains(not_back), "{uri}: {said}");
            // the speaker says yes and stays on the noise; the log names what it is on, bare
            let sp = room_playing(uri);
            sp.ignore_set_media(true);
            let said = crate::i18n::tests::in_language("nl", || all_said(&sp, &forced()));
            assert!(said.contains(noise), "{uri}: {said}");
            assert!(said.contains("NIET teruggezet (de bron is nog een internetstream)"), "{uri}: {said}");
        }
    }

    #[test]
    fn the_dutch_stop_sentences_say_sonostune_tried() {
        crate::i18n::tests::in_language("nl", || {
            assert_eq!(msg!("measure-log-stop-unchecked", kind = "session", source = "Spotify"), "sonostune probeerde Spotify te stoppen, maar kon niet controleren of dat gelukt is.");
            assert_eq!(msg!("measure-log-stop-unchecked", kind = "other", source = ""), "sonostune probeerde de muziek te stoppen, maar kon niet controleren of dat gelukt is.");
            assert_eq!(
                msg!("measure-log-stop-unconfirmed", kind = "session", source = "Spotify"),
                "sonostune probeerde Spotify te stoppen, maar kon niet controleren of dat gelukt is. Is het gestopt, start het dan zelf opnieuw in de app. Speelt het dan nog niet, kies in die app opnieuw de speaker."
            );
            assert_eq!(
                msg!("measure-log-stop-unconfirmed", kind = "other", source = ""),
                "sonostune probeerde de muziek te stoppen, maar kon niet controleren of dat gelukt is. Is het gestopt, start het dan zelf opnieuw, in de Sonos-app."
            );
        });
    }

    fn radio() -> crate::domain::Media {
        crate::domain::Media { uri: "x-sonosapi-stream:s1?sid=254&sn=7".into(), meta: "<DIDL-Lite>SECRET-ACCOUNT-TOKEN</DIDL-Lite>".into() }
    }

    #[test]
    fn a_source_that_cannot_be_read_stops_the_run_before_any_sound_or_change() {
        let sp = tuned_off(60);
        sp.fail_media(true);
        let store = MemStore::default();
        let mut m = mic;
        let e = measure(&sp, &FakeHost::default(), &store, &mut m, &quick(), &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string();
        assert!(e.contains("can't read what Fake Room is playing") && e.contains("try again"), "{e}");
        assert!(sp.writes().is_empty() && sp.actions().is_empty(), "no sound, no change: {:?}", sp.actions());
        assert_eq!((sp.state().volume, sp.state().trueplay, store.note_count()), (60, Trueplay::Off, 0));
        // a room in a group stays in it: nothing is regrouped either
        let sp = follower();
        sp.fail_media(true);
        let e = measure(&sp, &FakeHost::default(), &store, &mut m, &ungrouping(), &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string();
        assert!(e.contains("can't read what"), "{e}");
        assert!(sp.changes().is_empty() && sp.writes().is_empty(), "{:?}", sp.changes());
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_source_that_can_be_read_only_before_the_room_leaves_its_group_puts_the_group_back_and_stops() {
        // the first read works, the one after leaving the group does not
        let sp = follower();
        let store = MemStore::default();
        let mut m = mic;
        let mut flipped = false;
        let r = measure(&sp, &FakeHost::default(), &store, &mut m, &ungrouping(), &AtomicBool::new(false), &mut |l| {
            if l.contains("out of its group") && !flipped {
                flipped = true;
                sp.fail_media(true);
            }
        });
        // the log line comes before the group is left: the next media read fails
        let e = r.unwrap_err().to_string();
        assert!(e.contains("can't read what"), "{e}");
        assert!(sp.actions().is_empty(), "no noise: {:?}", sp.actions());
        assert_eq!(sp.grouped_with().unwrap(), names(&["Kitchen", "Office"]), "the group is back");
        assert_eq!((sp.state().volume, store.note_count()), (60, 0));
    }

    #[test]
    fn the_note_on_disk_keeps_no_description_of_the_source_and_the_normal_put_back_still_has_all_of_it() {
        let sp = tuned_off(60);
        sp.set_media(&radio()).unwrap();
        let store = MemStore::default();
        let mut m = mic;
        let mut text = String::new();
        measure(&sp, &FakeHost::default(), &store, &mut m, &quick(), &AtomicBool::new(false), &mut |l| {
            if l.starts_with("pass 1/") && text.is_empty() {
                text = store.note_text(ME).unwrap();
            }
        })
        .unwrap();
        assert!(!text.is_empty() && !text.contains("SECRET") && !text.contains("sid=") && !text.contains("DIDL"), "{text}");
        assert_eq!(sp.media().unwrap(), radio(), "from memory, the exact source with its description is back");
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn after_a_kill_a_source_the_note_could_not_keep_is_said_and_not_guessed() {
        let sp = tuned_off(60);
        sp.set_media(&radio()).unwrap();
        let d = die_in_first_pass(&sp, &quick());
        assert!(!d.note.contains("SECRET") && !d.note.contains("sid="), "{}", d.note);
        let (dead, store) = left_behind(&d, tuned_off(60));
        let Recovery::Done(Some(m)) = recover::recover_locked(&dead, &store) else { panic!("it is done, not stuck") };
        assert!(m.contains("was playing before the measurement") && m.contains("The speaker is now set to TV") && m.contains("Start it again in the Sonos app"), "{m}");
        assert!(!m.contains("SECRET") && !m.contains("sid="), "{m}");
        assert_eq!((dead.state().volume, dead.state().trueplay, store.note_count()), (60, Trueplay::Off, 0));
        assert_ne!(dead.media().unwrap().uri, d.media.uri, "the noise is gone");
    }

    #[test]
    fn in_dutch_after_a_kill_the_speaker_is_said_to_be_on_the_tv_or_the_queue_with_its_article() {
        for (tv, now) in [(true, "Nu is de tv gekozen."), (false, "Nu is de wachtrij gekozen.")] {
            let make = || {
                let sp = tuned_off(60);
                sp.edit(|s| s.caps = Capabilities { tv, ..s.caps });
                sp
            };
            let sp = make();
            sp.set_media(&radio()).unwrap();
            let d = die_in_first_pass(&sp, &quick());
            let (dead, store) = left_behind(&d, make());
            let m = crate::i18n::tests::in_language("nl", || {
                let Recovery::Done(Some(m)) = recover::recover_locked(&dead, &store) else { panic!("it is done, not stuck") };
                m
            });
            assert!(m.contains(now), "{m}");
            assert!(!m.contains("op de wachtrij") && !m.contains("op wachtrij"), "{m}");
        }
    }

    #[test]
    fn the_tv_and_the_queue_still_come_back_by_themselves_after_a_kill() {
        for uri in [tuned_off(60).player().tv_uri(), tuned_off(60).player().queue_uri()] {
            let sp = tuned_off(60);
            sp.set_media(&crate::domain::Media { uri: uri.clone(), meta: String::new() }).unwrap();
            let d = die_in_first_pass(&sp, &quick());
            let (dead, store) = left_behind(&d, tuned_off(60));
            let Recovery::Done(Some(m)) = recover::recover_locked(&dead, &store) else { panic!("done") };
            assert!(!m.contains("was playing before"), "{m}");
            assert_eq!(dead.media().unwrap().uri, uri);
        }
    }

    #[test]
    fn a_note_written_by_0_4_0_with_a_whole_source_still_loads_and_puts_it_back() {
        let sp = tuned_off(60);
        sp.set_media(&radio()).unwrap();
        let d = die_in_first_pass(&sp, &quick());
        // 0.4.0 wrote the address and the description, and no `named`
        let mut v: serde_json::Value = serde_json::from_str(&d.note).unwrap();
        v["job"]["media"] = serde_json::json!([radio().uri, radio().meta]);
        v["job"].as_object_mut().unwrap().remove("named");
        let old = serde_json::to_string_pretty(&v).unwrap();
        let loaded = Note::from_text(&old).expect("a note from 0.4.0 still loads");
        assert!(matches!(&loaded.job, Job::Measure(m) if m.media.as_ref() == Some(&radio())));
        let (dead, store) = left_behind(&d, tuned_off(60));
        store.put_note_text(ME, &old);
        // it still puts back what it can: the radio station from the note, with its description
        let _ = recover::recover_locked(&dead, &store);
        assert_eq!(dead.media().unwrap(), radio());
        assert_eq!((dead.state().volume, store.note_count()), (60, 0));
    }

    #[test]
    fn a_setting_that_cannot_be_read_after_the_run_keeps_the_note_and_says_so() {
        let sp = tuned_off(60);
        let store = MemStore::default();
        let mut m = mic;
        let e = measure(&sp, &FakeHost::default(), &store, &mut m, &quick(), &AtomicBool::new(false), &mut |l| {
            if l.starts_with("pass 1/") {
                sp.fail_reading(&[Setting::Trueplay]);
            }
        })
        .unwrap_err()
        .to_string();
        assert!(e.contains("couldn't read Trueplay afterwards"), "{e}");
        assert_eq!(store.note_count(), 1, "kept, so the next start tries again");
    }

    #[test]
    fn a_speaker_that_answers_without_the_setting_keeps_the_whole_note_and_one_that_failed_to_answer_shrinks_it() {
        let run = |setting_failed: bool| {
            let sp = tuned_off(60);
            let store = MemStore::default();
            let mut m = mic;
            let e = measure(&sp, &FakeHost::default(), &store, &mut m, &quick(), &AtomicBool::new(false), &mut |l| {
                if l.starts_with("pass 1/") {
                    if setting_failed {
                        sp.fail_reading(&[Setting::Trueplay]);
                    } else {
                        // answers, but says the room has no tuning now: nothing was unread, and the write is refused
                        sp.fail_writes_of(Setting::Trueplay);
                        sp.edit(|s| s.trueplay = Trueplay::NotTuned);
                    }
                }
            })
            .unwrap_err()
            .to_string();
            assert!(e.contains("couldn't read Trueplay afterwards"), "{e}");
            store.note_text(ME).expect("the note stays")
        };
        let failed = run(true);
        assert!(failed.contains("\"only\": true"), "a read that failed: the note shrinks to the setting: {failed}");
        let answered = run(false);
        assert!(!answered.contains("\"only\": true"), "an answer with no value is not a failed read: the note stays whole: {answered}");
    }

    #[test]
    fn a_note_that_cannot_take_the_open_mark_is_said_and_the_run_still_puts_everything_back() {
        let (sp, store) = (tuned_off(60), MemStore::default());
        let mut lines = Vec::new();
        let mut m = mic;
        let r = measure(&sp, &FakeHost::default(), &store, &mut m, &quick(), &AtomicBool::new(false), &mut |l| {
            lines.push(l.to_string());
            if l.starts_with("pass 1/") {
                store.fail_note_saves.store(true, Ordering::SeqCst);
            }
        });
        assert!(r.is_ok(), "{:?}", r.err().map(|e| e.to_string()));
        let said = lines.iter().find(|l| l.contains("update the note")).unwrap_or_else(|| panic!("said: {lines:?}"));
        assert!(said.contains("check it in the Sonos app"), "{said}");
        assert_eq!((sp.state().volume, sp.state().trueplay, store.note_count()), (60, Trueplay::Off, 0), "everything is back all the same");
    }

    /// A killed run whose Trueplay could not be read at the first start: the volume and the source are back, and the
    /// note holds only Trueplay.
    fn killed_with_trueplay_unread() -> (FakeSpeaker, MemStore) {
        let d = die_in_first_pass(&tuned_off(60), &quick());
        assert_eq!(d.state.trueplay, Trueplay::On, "the run had switched it on");
        let (dead, store) = left_behind(&d, FakeSpeaker::new());
        dead.fail_reading(&[Setting::Trueplay]);
        let Recovery::Pending(m) = recover::recover_locked(&dead, &store) else { panic!("it is not back, so it is pending") };
        assert!(m.contains("couldn't read Trueplay") && m.contains("recover --forget"), "{m}");
        assert_eq!((dead.state().volume, dead.media().unwrap().uri), (60, dead.player().tv_uri()), "what could be put back was");
        let text = store.note_text(ME).expect("the note stays");
        assert!(text.contains("\"only\": true") && text.contains("\"media\": null") && text.contains("\"group\": null"), "{text}");
        (dead, store)
    }

    #[test]
    fn a_trueplay_that_could_not_be_read_is_put_back_at_the_next_start_when_it_still_has_our_value() {
        let (dead, store) = killed_with_trueplay_unread();
        dead.fail_reading(&[]);
        let writes = dead.writes().len();
        let m = said(recover::recover_locked(&dead, &store));
        assert!(m.contains("Trueplay off"), "{m}");
        assert_eq!((dead.state().trueplay, store.note_count()), (Trueplay::Off, 0));
        assert_eq!(dead.writes().len(), writes + 1, "only Trueplay was written: {:?}", dead.writes());
    }

    #[test]
    fn what_the_person_did_in_between_is_theirs_and_trueplay_still_goes_back() {
        let (dead, store) = killed_with_trueplay_unread();
        dead.fail_reading(&[]);
        dead.edit(|s| s.volume = 45);
        let writes = dead.writes().len();
        let m = said(recover::recover_locked(&dead, &store));
        assert!(m.contains("Trueplay off") && !m.contains("volume"), "{m}");
        assert_eq!((dead.state().volume, dead.state().trueplay, store.note_count()), (45, Trueplay::Off, 0));
        assert_eq!(dead.writes().len(), writes + 1, "the volume was never written again: {:?}", dead.writes());
    }

    #[test]
    fn a_setting_the_person_changed_themselves_is_left_alone_and_the_note_goes() {
        // the measured setting is a sub level here: 2 before, switched between 0 and 4, and the person set it to 3
        let sp = FakeSpeaker::new();
        sp.edit(|s| s.sub = 3);
        let store = MemStore::default();
        let m = Measure { volume: 60, set_volume: 40, change: sub_0_to_4(), was: Value::Level(2), null: false, media: None, named: None, open_setting: true, only_setting: true, fallback: sp.player().tv_uri(), ours: None, group: None };
        store.save_note(&Note { room: ME.into(), name: "Fake Room".into(), since: recover::unix_now(), job: Job::Measure(Box::new(m)) }).unwrap();
        let said = said(recover::recover_locked(&sp, &store));
        assert!(said.contains("Left alone") && said.contains("sub"), "{said}");
        assert!(sp.writes().is_empty(), "{:?}", sp.writes());
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_setting_that_stays_unread_ends_with_a_message_after_a_day_and_the_smaller_note_keeps_its_date() {
        let (dead, store) = killed_with_trueplay_unread();
        let since = Note::from_text(&store.note_text(ME).unwrap()).unwrap().since;
        assert!(matches!(recover::recover_locked(&dead, &store), Recovery::Pending(_)), "unread again: still open");
        assert_eq!(Note::from_text(&store.note_text(ME).unwrap()).unwrap().since, since, "the clock does not restart");
        let old = Note { since: recover::unix_now() - crate::domain::note::STALE_AFTER - 60, ..Note::from_text(&store.note_text(ME).unwrap()).unwrap() };
        store.save_note(&old).unwrap();
        let m = said(recover::recover_locked(&dead, &store));
        assert!(m.contains("too long ago") && m.contains("Trueplay"), "{m}");
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_run_that_cannot_read_trueplay_at_its_end_keeps_a_note_with_only_trueplay() {
        let sp = tuned_off(60);
        let store = MemStore::default();
        let mut m = mic;
        let _ = measure(&sp, &FakeHost::default(), &store, &mut m, &quick(), &AtomicBool::new(false), &mut |l| {
            if l.starts_with("pass 1/") {
                sp.fail_reading(&[Setting::Trueplay]);
            }
        });
        let text = store.note_text(ME).unwrap();
        assert!(text.contains("\"only\": true"), "{text}");
        // the person turns the volume; the next start still puts Trueplay back and leaves the volume alone
        sp.fail_reading(&[]);
        sp.edit(|s| {
            s.volume = 45;
            s.trueplay = Trueplay::On;
        });
        let _ = recover::recover_locked(&sp, &store);
        assert_eq!((sp.state().volume, sp.state().trueplay, store.note_count()), (45, Trueplay::Off, 0));
    }

    #[test]
    fn a_source_that_cannot_be_read_after_leaving_the_group_leaves_the_group_as_it_was_even_when_joining_fails() {
        let sp = follower();
        let store = MemStore::default();
        let mut m = mic;
        let mut flipped = false;
        let e = measure(&sp, &FakeHost::default(), &store, &mut m, &ungrouping(), &AtomicBool::new(false), &mut |l| {
            if l.contains("out of its group") && !flipped {
                flipped = true;
                sp.fail_media(true);
                sp.fail_join(true);
            }
        })
        .unwrap_err()
        .to_string();
        assert!(e.contains("can't read what") && e.contains("sonostune --room"), "the way to join again is said: {e}");
        assert!(sp.actions().is_empty() && sp.writes().is_empty(), "no noise, no change");
        // the note stays, with the group in it, so the next start joins again
        assert_eq!(store.note_count(), 1);
        sp.fail_join(false);
        sp.fail_media(false);
        let _ = recover::recover_locked(&sp, &store);
        assert_eq!(sp.grouped_with().unwrap(), names(&["Kitchen", "Office"]), "back in the group");
        assert_eq!((sp.state().volume, store.note_count()), (60, 0));
    }

    #[test]
    fn a_setting_the_speaker_does_not_have_does_not_keep_a_note_and_one_that_keeps_failing_ends_after_a_day() {
        // never tuned and the read answered: nothing to put back, and the note goes
        let d = die_in_first_pass(&tuned_off(60), &quick());
        let (dead, store) = left_behind(&d, FakeSpeaker::new());
        dead.edit(|s| s.trueplay = Trueplay::NotTuned);
        let _ = recover::recover_locked(&dead, &store);
        assert_eq!(store.note_count(), 0);
        // a read that keeps failing: the note stays only until the one-day rule ends it
        let (dead, store) = left_behind(&d, FakeSpeaker::new());
        dead.fail_reading(&[Setting::Trueplay]);
        assert!(matches!(recover::recover_locked(&dead, &store), Recovery::Pending(_)));
        let old = Note::from_text(&d.note).unwrap();
        let old = Note { since: recover::unix_now() - crate::domain::note::STALE_AFTER - 60, ..old };
        store.save_note(&old).unwrap();
        let m = said(recover::recover_locked(&dead, &store));
        assert!(m.contains("too long ago"), "{m}");
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_kill_between_the_put_back_and_the_smaller_note_does_not_lose_trueplay() {
        let d = die_in_first_pass(&tuned_off(60), &quick());
        let (dead, store) = left_behind(&d, FakeSpeaker::new());
        dead.fail_reading(&[Setting::Trueplay]);
        // the first save is the note with the setting open, before the put-back; the smaller note after it never lands
        store.fail_note_saves_from.store(2, Ordering::SeqCst);
        assert!(matches!(recover::recover_locked(&dead, &store), Recovery::Pending(_)));
        let text = store.note_text(ME).unwrap();
        assert!(text.contains("\"open\": true") && !text.contains("\"only\""), "{text}");
        assert_eq!((dead.state().volume, dead.media().unwrap().uri), (60, dead.player().tv_uri()), "volume and source went back");
        // the next start: the volume is the person's now, Trueplay is still ours and goes back
        store.fail_note_saves_from.store(0, Ordering::SeqCst);
        dead.fail_reading(&[]);
        dead.edit(|s| s.volume = 45);
        let m = said(recover::recover_locked(&dead, &store));
        assert!(m.contains("Trueplay off"), "{m}");
        assert_eq!((dead.state().volume, dead.state().trueplay, store.note_count()), (45, Trueplay::Off, 0));
    }

    #[test]
    fn the_setting_goes_back_before_the_volume_when_its_open_mark_could_not_be_saved() {
        // the saves of a run: the note before the source, before the first change, and the open mark before the put-back
        let put_back = |fail_from: usize| {
            let (sp, store) = (tuned_off(60), MemStore::default());
            store.fail_note_saves_from.store(fail_from, Ordering::SeqCst);
            let mut m = mic;
            let at = Cell::new(None);
            let _ = measure_staged(&sp, &FakeHost::default(), &store, &mut m, &quick(), &AtomicBool::new(false), &mut |_| {}, &mut |st| {
                if matches!(st, Stage::PuttingBack) {
                    at.set(Some(sp.writes().len()));
                }
            });
            at.get().map(|n| sp.writes()[n..].to_vec())
        };
        assert_eq!(put_back(0), Some(vec![Setting::Volume, Setting::Trueplay]), "with the mark kept, the volume stays first");
        // a run whose first saves worked and whose last one (the mark) did not
        let lost = (1..=6).filter(|from| put_back(*from) == Some(vec![Setting::Trueplay, Setting::Volume])).count();
        assert!(lost >= 1, "with the mark lost, the setting goes first: a kill after the volume and the source would leave it unclaimed");
    }

    #[test]
    fn the_note_is_open_before_the_put_back_writes_and_a_kill_after_them_writes_over_nothing() {
        let sp = tuned_off(60);
        let store = MemStore::default();
        let mut m = mic;
        let mut at_put_back = None;
        measure_staged(&sp, &FakeHost::default(), &store, &mut m, &quick(), &AtomicBool::new(false), &mut |_| {}, &mut |st| {
            if st == Stage::PuttingBack {
                at_put_back = Some(store.note_text(ME).unwrap());
            }
        })
        .unwrap();
        assert_eq!(store.note_count(), 0, "a normal finish still clears the note");
        let text = at_put_back.expect("the put-back stage was reached");
        assert!(text.contains("\"open\": true") && !text.contains("\"only\""), "{text}");
        // killed right after the volume and the source were put back and before Trueplay was: the person has since
        // turned the volume and started something else
        let dead = tuned_off(60);
        dead.edit(|s| {
            s.volume = 45;
            s.trueplay = Trueplay::On;
        });
        dead.set_media(&radio()).unwrap();
        let store = MemStore::default();
        store.put_note_text(ME, &text);
        let writes = dead.writes().len();
        let _ = recover::recover_locked(&dead, &store);
        assert_eq!((dead.state().volume, dead.media().unwrap(), dead.state().trueplay), (45, radio(), Trueplay::Off));
        assert_eq!(dead.writes().len(), writes + 1, "only Trueplay was written: {:?}", dead.writes());
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_read_that_fails_at_the_end_keeps_the_note_open_so_the_next_start_can_finish() {
        let sp = tuned_off(60);
        let store = MemStore::default();
        let mut m = mic;
        let r = measure_staged(&sp, &FakeHost::default(), &store, &mut m, &quick(), &AtomicBool::new(false), &mut |_| {}, &mut |st| {
            if st == Stage::PuttingBack {
                sp.fail_next_reads(1);
            }
        });
        assert!(r.is_err(), "not said to be back");
        let text = store.note_text(ME).expect("the note stays");
        assert!(text.contains("\"open\": true"), "{text}");
        let _ = recover::recover_locked(&sp, &store);
        assert_eq!((sp.state().trueplay, sp.state().volume, store.note_count()), (Trueplay::Off, 60, 0));
    }
}
