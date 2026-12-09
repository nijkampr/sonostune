//! Measuring what a setting changed, and showing the measurements.

use super::*;

/// The two files given to `compare`, or none to compare the newest two.
#[cfg(feature = "measure")]
pub(super) fn compare_files(before: Option<PathBuf>, after: Option<PathBuf>) -> R<Option<(PathBuf, PathBuf)>> {
    match (before, after) {
        (Some(a), Some(b)) => Ok(Some((a, b))),
        (None, None) => Ok(None),
        _ => Err(msg!("cli-compare-two", example = "sonostune compare before.csv after.csv").into()),
    }
}

// ------------------------------------------------------------------ --json

/// A fresh private folder for `say`'s files, removed again however we leave.
pub(super) struct Scratch(pub(super) PathBuf);

impl Scratch {
    pub(super) fn new() -> R<Scratch> {
        let base = std::env::temp_dir();
        for n in 0..100u32 {
            let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
            let dir = base.join(format!("sonostune-{}-{nanos:x}-{n}", std::process::id()));
            // create_dir fails if anything, including a planted link, is already there
            #[allow(unused_mut)] // only changed where there are file modes
            let mut make = std::fs::DirBuilder::new();
            // only this person may look in it
            #[cfg(unix)]
            std::os::unix::fs::DirBuilderExt::mode(&mut make, 0o700);
            if make.create(&dir).is_ok() {
                return Ok(Scratch(dir));
            }
        }
        Err(msg!("cli-no-temp-folder").into())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Measuring makes noise, so someone has to say it is fine: at a keyboard by pressing Enter, anywhere else with `--yes`.
#[cfg(feature = "measure")]
pub(super) fn ask_first(yes: bool, at_keyboard: bool) -> R<()> {
    if yes || at_keyboard {
        return Ok(());
    }
    Err(msg!("cli-ask-first").into())
}

#[cfg(feature = "measure")]
#[allow(clippy::too_many_arguments)]
pub(super) fn measure_cmd(
    room: Option<&str>,
    store: &FileStore,
    paint: &Paint,
    volume: Option<i64>,
    secs: f64,
    pairs: usize,
    force: bool,
    ungroup: bool,
    anyway: bool,
    yes: bool,
    mic_test: bool,
    show: Option<String>,
    picture: Option<PathBuf>,
    setting: Option<String>,
    values: Option<String>,
    seat: Option<String>,
) -> R<()> {
    use std::io::{BufRead, Write};
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    use crate::adapters::mic::CpalMic;
    use crate::app::measure::{measure, mic_check, preflight};
    use crate::app::ports::Microphone;
    use crate::domain::measurement::{measurement_volume, noise_seconds, Opts, MAX_PAIRS, MAX_SECS, MIN_PAIRS, MIN_SECS};
    use crate::domain::Change;

    if mic_test {
        println!("{}", msg!("cli-listening-3"));
        println!("{}", mic_check(&mut CpalMic::open()?, 3.0)?);
        return Ok(());
    }
    if let Some(which) = show {
        let c = crate::app::picture::pick(store, &which)?;
        match picture {
            Some(file) => {
                crate::ui::picture::save(&c, crate::adapters::clock::local_offset(), &file, false)?;
                println!("{}", msg!("picture-saved", file = file.display().to_string()));
            }
            None => print_curve(&c, paint),
        }
        return Ok(());
    }
    if !(MIN_SECS..=MAX_SECS).contains(&secs) {
        return Err(msg!("cli-bad-secs", min = format!("{MIN_SECS:.0}"), max = format!("{MAX_SECS:.0}")).into());
    }
    if !(MIN_PAIRS..=MAX_PAIRS).contains(&pairs) {
        return Err(msg!("cli-bad-pairs", min = MIN_PAIRS.to_string(), max = MAX_PAIRS.to_string()).into());
    }
    // what to switch is read before the speaker is asked anything
    let change = match setting {
        None => Change::trueplay(),
        Some(key) => Change::parse(Setting::from_key(&key).ok_or_else(|| msg!("control-no-setting", key = key.as_str()))?, values.as_deref())?,
    };
    // the name is read before the speaker is asked anything
    let seat = seat.map(|s| crate::domain::seats::clean_name(&s)).transpose()?;
    // the noise is never started for nobody: with no one at a keyboard to say it is fine, the person has to say so up front
    ask_first(yes, std::io::stdin().is_terminal())?;
    let sp = speaker(room)?;
    // automatic profiles would change the sound in the middle of the measurement: hold the room's
    // lock while measuring, so none start, and don't measure while another sonostune runs them
    let _auto_lock = auto::measure_guard(store, &sp.player().uuid, &clean_text(&sp.player().room))?;
    let st = sp.read()?;
    if let Err(b) = preflight(&st, &sp.player().room, force, ungroup, &change) {
        let hint = if b.can_force { format!("\n{}", msg!("cli-measure-force")) } else { String::new() };
        return Err(format!("{}{hint}", b.why).into());
    }
    // a session from another app can't be put back: asked before anything is said or played
    let found: Vec<CantPutBack> = crate::app::session::looking(&sp).into_iter().collect();
    if !go_on(&found, anyway, false)? {
        nothing_changed();
        return Ok(());
    }
    let o = Opts { vol: volume, secs, pairs, force, ungroup, anyway: anyway || !found.is_empty(), change, seat: seat.clone().unwrap_or_default(), ..Opts::default() };
    let vol = measurement_volume(volume, st.volume);
    println!("{}", msg!("cli-measure-intro", secs = format!("{secs:.0}"), room = sp.player().room.as_str(), noise = format!("{:.0}", noise_seconds(&o)), vol = vol.to_string()));
    if ungroup && !st.grouped_with.is_empty() {
        println!("{}", msg!("cli-measure-grouped", room = sp.player().room.as_str(), names = crate::app::grouping::names(&st.grouped_with)));
    }
    // told before the noise, never instead of asking: the measurement below still needs the person's yes
    if let Some(line) = update_line(&sp, store, store, &change) {
        println!("{line}");
    }
    println!("{}", msg!("cli-measure-switching", kind = change.kind_key(), name = change.setting.name(), first = change.shown(change.first), second = change.shown(change.second)));
    println!("{}", msg!("cli-measure-restores", name = change.setting.name()));
    // the walk to the seat: the person has the time between this line and Enter
    if let Some(seat) = &seat {
        println!("{}", msg!("cli-measure-seat", seat = seat.as_str()));
    }
    if !yes && std::io::stdin().is_terminal() {
        print!("{} ", msg!("cli-measure-enter"));
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        std::io::stdin().lock().read_line(&mut line)?;
    }

    let cancel = Arc::new(AtomicBool::new(false));
    stop_on_ctrl_c(&cancel, group_hint(&sp, &st, ungroup))?;
    let mut open = || -> R<Box<dyn Microphone>> { Ok(Box::new(CpalMic::open()?)) };
    let c = match measure(&sp, &LocalServer, store, &mut open, &o, &cancel, &mut |m| println!("  {m}")) {
        Ok(c) => c,
        Err(e) => {
            // the group is not back, but a finished measurement is still the result they came for
            if let Some(c) = e.downcast_ref::<crate::app::measure::NotPutBack>().and_then(|g| g.curve.as_ref()) {
                print_curve(c, paint);
            }
            return Err(e);
        }
    };
    print_curve(&c, paint);
    if let Some(seat) = &seat {
        println!("  {}\n", msg!("cli-measure-seat-saved", seat = seat.as_str(), next = format!("sonostune measure --seat {}", another_seat(seat)), compare = "sonostune seats"));
    }
    Ok(())
}

/// Said on the third Ctrl-C: when the room left its group, how to join it again (empty when it did not).
#[cfg(feature = "measure")]
pub(super) fn group_hint(sp: &dyn crate::app::ports::Speaker, st: &State, ungroup: bool) -> String {
    if ungroup && !st.grouped_with.is_empty() {
        let room = clean_text(&sp.player().room);
        let how = match crate::app::regroup::remember(sp, &st.grouped_with) {
            Ok(layout) => crate::app::regroup::join_hint(&room, &layout),
            // we can't say who was with whom, so no command that might be wrong
            Err(_) => msg!("cli-measure-join-menu", command = "sonostune group"),
        };
        format!("\n{}", msg!("cli-measure-out-of-group", room = room.as_str(), how = how))
    } else {
        String::new()
    }
}

/// The first Ctrl-C stops the measurement and puts everything back, the second waits for that, the third quits.
/// Without this handler a Ctrl-C would end the program with the speaker still measuring: don't start then.
#[cfg(feature = "measure")]
pub(super) fn stop_on_ctrl_c(cancel: &std::sync::Arc<std::sync::atomic::AtomicBool>, group_hint: String) -> R<()> {
    use std::sync::atomic::Ordering;
    let flag = cancel.clone();
    let presses = std::sync::atomic::AtomicU8::new(0);
    ctrlc::set_handler(move || {
        flag.store(true, Ordering::SeqCst);
        match presses.fetch_add(1, Ordering::SeqCst) {
            0 => eprintln!("\n{}", msg!("cli-measure-stopping")),
            1 => eprintln!("\n{}", msg!("cli-measure-waiting")),
            _ => {
                eprintln!("\n{}{group_hint}", msg!("cli-measure-quitting"));
                std::process::exit(130);
            }
        }
    })
    .map_err(|e| msg!("cli-measure-no-ctrlc", why = e.to_string()).into())
}

/// Step the sub through a few levels, measure each, and say which is flattest where the sub and the bar meet.
#[cfg(feature = "measure")]
#[allow(clippy::too_many_arguments)]
pub(super) fn sub_helper_cmd(room: Option<&str>, store: &FileStore, volume: Option<i64>, secs: f64, pairs: usize, range: i64, step: i64, force: bool, ungroup: bool, anyway: bool, yes: bool, apply: bool) -> R<()> {
    use std::io::{BufRead, Write};
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    use crate::adapters::mic::CpalMic;
    use crate::app::measure::preflight;
    use crate::app::ports::Microphone;
    use crate::app::subfit::{self, Plan};
    use crate::domain::measurement::{measurement_volume, Opts, MAX_PAIRS, MAX_SECS, MIN_PAIRS, MIN_SECS};
    use crate::domain::Change;

    if !(MIN_SECS..=MAX_SECS).contains(&secs) {
        return Err(msg!("cli-bad-secs", min = format!("{MIN_SECS:.0}"), max = format!("{MAX_SECS:.0}")).into());
    }
    if !(MIN_PAIRS..=MAX_PAIRS).contains(&pairs) {
        return Err(msg!("cli-bad-pairs", min = MIN_PAIRS.to_string(), max = MAX_PAIRS.to_string()).into());
    }
    // the range and the step are checked before anyone is asked anything
    subfit::levels(0, range, step)?;
    ask_first(yes, std::io::stdin().is_terminal())?;
    let sp = speaker(room)?;
    // automatic profiles would change the sound in the middle of the measurement: hold the room's lock
    let _auto_lock = auto::measure_guard(store, &sp.player().uuid, &clean_text(&sp.player().room))?;
    // an old note is dealt with before the speaker is read, so the levels the person agrees to are the real ones
    let subfit::Start { state: st, tried } = subfit::start(&sp, store, range, step, &mut |m| println!("  {m}"))?;
    // the same checks as a measurement of the sub, so a refusal is said before any noise
    let probe = Change { setting: Setting::Sub, first: crate::domain::Value::Level(st.sub), second: crate::domain::Value::Level(tried[0]) };
    if let Err(b) = preflight(&st, &sp.player().room, force, ungroup, &probe) {
        let hint = if b.can_force { format!("\n{}", msg!("cli-measure-force")) } else { String::new() };
        return Err(format!("{}{hint}", b.why).into());
    }
    // a session from another app can't be put back: asked before anything is said or played
    let found: Vec<CantPutBack> = crate::app::session::looking(&sp).into_iter().collect();
    if !go_on(&found, anyway, false)? {
        nothing_changed();
        return Ok(());
    }
    let plan = Plan { opts: Opts { vol: volume, secs, pairs, force, ungroup, anyway: anyway || !found.is_empty(), ..Opts::default() }, range, step };
    println!("{}", subfit::intro(&sp.player().room, st.sub, &tried, subfit::noise_seconds(&plan, tried.len()), measurement_volume(volume, st.volume)));
    if ungroup && !st.grouped_with.is_empty() {
        println!("{}", msg!("cli-measure-grouped", room = sp.player().room.as_str(), names = crate::app::grouping::names(&st.grouped_with)));
    }
    if !yes && std::io::stdin().is_terminal() {
        print!("{} ", msg!("cli-measure-enter"));
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        std::io::stdin().lock().read_line(&mut line)?;
    }
    let cancel = Arc::new(AtomicBool::new(false));
    stop_on_ctrl_c(&cancel, group_hint(&sp, &st, ungroup))?;
    let mut open = || -> R<Box<dyn Microphone>> { Ok(Box::new(CpalMic::open()?)) };
    let out = subfit::fit(&sp, &LocalServer, store, &mut open, &plan, &cancel, &mut |m| println!("  {m}"))?;
    println!();
    println!("{}", out.text());
    let Some(level) = out.better_level() else {
        println!("{}", msg!("subfit-left", now = Setting::Sub.shown(crate::domain::Value::Level(out.was))));
        return Ok(());
    };
    let now = Setting::Sub.shown(crate::domain::Value::Level(out.was));
    // a Ctrl-C while the answer is awaited ends it here: nothing is set
    let stopped = || cancel.load(std::sync::atomic::Ordering::SeqCst);
    let go = if apply {
        true
    } else if std::io::stdin().is_terminal() {
        print!("{} ", msg!("subfit-ask", level = Setting::Sub.shown(crate::domain::Value::Level(level)), now = now.as_str()));
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        std::io::stdin().lock().read_line(&mut line)?;
        line.trim().eq_ignore_ascii_case("y") && !stopped()
    } else {
        false
    };
    if stopped() {
        println!("{}", msg!("subfit-left", now = now.as_str()));
        return Ok(());
    }
    if go {
        println!("{}", subfit::pick(&sp, store, level)?);
    } else {
        println!("{}", msg!("subfit-left", now = now.as_str()));
        println!("{}", msg!("subfit-hint", level = Setting::Sub.shown(crate::domain::Value::Level(level)), command = format!("sonostune sub {level}")));
    }
    Ok(())
}

/// `blind`: the questions go to the screen, or to stderr with --json so that stdout holds only the result.
pub(super) fn blind_cmd(room: Option<&str>, store: &FileStore, setting: &str, values: &[String], rounds: usize, keep: bool, json: bool) -> R<crate::app::blind::Outcome> {
    use crate::app::blind::{self, Opts};
    use crate::domain::blind::Label;
    use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};

    // what to compare and how long is read before the speaker is asked anything. The speaker is read once, by the use case.
    let setting = Setting::from_key(setting).ok_or_else(|| msg!("control-no-setting", key = setting))?;
    let change = blind::parse(setting, values)?;
    blind::check_rounds(rounds)?;
    let sp = speaker(room)?;

    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    let presses = std::sync::atomic::AtomicU8::new(0);
    // without this handler a Ctrl-C would end the program with the setting still switched: don't start then
    if let Err(e) = ctrlc::set_handler(move || match stop_signal(&flag, &presses) {
        Signal::Stopping => eprintln!("\n{}", msg!("cli-blind-stopping")),
        Signal::Waiting => eprintln!("\n{}", msg!("cli-blind-waiting")),
        Signal::Quit => {
            eprintln!("\n{}", msg!("cli-blind-quitting"));
            std::process::exit(130);
        }
    }) {
        return Err(msg!("cli-blind-no-ctrlc", why = e.to_string()).into());
    }

    // the keyboard on a thread of its own, so that a Ctrl-C is noticed while we wait for a line
    let (tx, keys): (_, Receiver<String>) = channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });

    struct Keys<'a> {
        keys: Receiver<String>,
        cancel: &'a AtomicBool,
        keep: bool,
        json: bool,
        shown: bool,
    }
    impl Keys<'_> {
        /// The next line typed; None when stdin ended or a Ctrl-C came.
        fn line(&self) -> Option<String> {
            loop {
                if self.cancel.load(Ordering::SeqCst) {
                    return None;
                }
                match self.keys.recv_timeout(Duration::from_millis(100)) {
                    Ok(l) => return Some(l),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return None,
                }
            }
        }
    }
    impl blind::Judge for Keys<'_> {
        fn judge(&mut self, round: usize, rounds: usize, hear: &mut dyn FnMut(Label) -> R<()>) -> R<Option<crate::domain::blind::Answer>> {
            use crate::domain::blind::Answer;
            blind_say(self.json, &format!("\n{}", msg!("cli-blind-round", round = (round as i64), rounds = (rounds as i64))));
            loop {
                for (label, name) in [(Label::A, "A"), (Label::B, "B")] {
                    hear(label)?;
                    blind_say(self.json, &msg!("cli-blind-listen", label = name));
                    // q stops here too, not only at the question
                    match self.line() {
                        Some(l) if !l.trim().eq_ignore_ascii_case("q") => {}
                        _ => return Ok(None),
                    }
                }
                loop {
                    blind_say(self.json, &msg!("cli-blind-pick"));
                    let Some(answer) = self.line() else { return Ok(None) };
                    match answer.trim().to_lowercase().as_str() {
                        "a" => return Ok(Some(Answer::Prefer(Label::A))),
                        "b" => return Ok(Some(Answer::Prefer(Label::B))),
                        "s" => return Ok(Some(Answer::Same)),
                        "q" => return Ok(None),
                        "r" => break,
                        _ => blind_say(self.json, &msg!("cli-blind-bad-answer")),
                    }
                }
            }
        }

        fn start(&mut self, change: &crate::domain::Change, was: crate::domain::Value, room: &str, rounds: usize) {
            let s = change.setting;
            blind_say(self.json, &msg!("cli-blind-intro", name = s.name(), room = room, rounds = (rounds as i64)));
            blind_say(self.json, &msg!("cli-blind-restores", name = s.name(), value = s.shown(was)));
        }

        fn silent(&mut self, _round: usize) -> R<bool> {
            blind_say(self.json, &msg!("cli-blind-silent"));
            Ok(self.line().is_some_and(|l| !l.trim().eq_ignore_ascii_case("q")))
        }

        fn finish(&mut self, out: &blind::Outcome) -> R<bool> {
            let s = out.change.setting;
            blind_say(self.json, "");
            for l in blind::reveal(out) {
                blind_say(self.json, &l);
            }
            self.shown = true;
            let Some(w) = out.winner else { return Ok(false) };
            if self.keep {
                return Ok(true);
            }
            // a script has no one to ask: it says --keep up front
            if self.json {
                return Ok(false);
            }
            blind_say(self.json, &msg!("cli-blind-keep-ask", name = s.name(), value = s.shown(w), was = s.shown(out.was)));
            Ok(self.line().is_some_and(|l| matches!(l.trim().to_lowercase().as_str(), "y" | "yes")))
        }
    }

    let mut judge = Keys { keys, cancel: &cancel, keep, json, shown: false };
    let seed = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
    let o = Opts { change, rounds, seed };
    let out = blind::blind(&sp, store, &o, &cancel, &mut judge, &mut |m| blind_say(json, m))?;
    // a Ctrl-C ends the questions before the reveal: the rounds so far are still shown
    if !judge.shown && !out.rounds.is_empty() {
        blind_say(json, "");
        for l in blind::reveal(&out) {
            blind_say(json, &l);
        }
    }
    blind_say(json, &blind::closing(&out));
    Ok(out)
}

/// A line for the person: on the screen, or on stderr with --json so that stdout holds only the result.
pub(super) fn blind_say(json: bool, line: &str) {
    if json {
        say_err(line);
    } else {
        let _ = writeln!(std::io::stdout(), "{line}");
    }
}

// ------------------------------------------------------------------ printing

/// The line `sonostune measure` says before the noise when the speaker's software changed since the last Trueplay
/// measurement of this room. Only for a Trueplay measurement: that is the one `compare` can hold against the last.
#[cfg(feature = "measure")]
pub(super) fn update_line(sp: &dyn crate::app::ports::Speaker, curves: &dyn crate::app::ports::CurveStore, store: &dyn crate::app::ports::Store, change: &crate::domain::Change) -> Option<String> {
    if !change.is_trueplay() {
        return None;
    }
    crate::app::update_notice::check(sp, curves, store).map(|u| u.cli_text("sonostune compare"))
}

/// A name to show in the hint for the next seat: one that is not the seat just measured.
#[cfg(feature = "measure")]
pub(super) fn another_seat(seat: &str) -> &'static str {
    if seat.to_lowercase() == "desk" { "sofa" } else { "desk" }
}

/// What `sonostune seats` prints: the seats side by side and where they differ most. Only reads saved files.
#[cfg(feature = "measure")]
pub(super) fn seats_text(store: &dyn crate::app::ports::CurveStore, room_only: bool, paint: &Paint) -> R<String> {
    use crate::domain::compare::Which;

    let which = if room_only { Which::RoomOnly } else { Which::TrueplayOn };
    let found = crate::app::seats::seats(store, which)?;
    let map = &found.map;
    let hz = |hz: f64| if hz >= 1000.0 { format!("{:.1}k", hz / 1000.0) } else { format!("{hz:.0}") };
    let mut s = format!("\n  {}   {}\n\n", paint.bold(&msg!("cli-seats-title")), paint.dim(&which.describe()));
    for skip in &found.skipped {
        s += &format!("  {skip}\n");
    }
    for c in &map.seats {
        let file = c.file.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| msg!("cli-compare-unnamed", when = c.when.to_string()));
        s += &format!("  {}\n", msg!("cli-seats-line", name = c.seat.as_str(), vol = c.vol.to_string(), file = file));
    }
    if found.other_room > 0 {
        s += &format!("  {}\n", msg!("seats-other-room", count = (found.other_room as i64)));
    }
    s += "\n";
    let sentence = if map.nothing_in_common {
        msg!("seats-no-bands")
    } else if map.cannot_judge {
        msg!("seats-cant-judge")
    } else if let Some(w) = &map.widest {
        let db = format!("{:.0}", w.db.max(1.0));
        if (w.to_hz - w.from_hz).abs() < 1.0 {
            msg!("seats-widest-one", hz = hz(w.from_hz), louder = w.louder.as_str(), quieter = w.quieter.as_str(), db = db)
        } else {
            msg!("seats-widest", from = hz(w.from_hz), to = hz(w.to_hz), louder = w.louder.as_str(), quieter = w.quieter.as_str(), db = db)
        }
    } else {
        msg!("seats-none-differ")
    };
    s += &format!("  {sentence}\n");
    if map.too_quiet > 0 {
        s += &format!("  {}\n", msg!("seats-too-quiet", count = (map.too_quiet as i64)));
    }
    // a difference between seats may be the microphone or an update: said plainly, whatever was found
    if map.mixed_mics {
        s += &format!("  {}\n", msg!("seats-different-mic"));
    }
    if map.mixed_software {
        s += &format!("  {}\n", msg!("seats-different-software"));
    }
    let differing: Vec<_> = map.rows.iter().filter(|r| r.differs).collect();
    if !differing.is_empty() {
        s += &format!("\n  {}\n\n", paint.dim(&msg!("cli-seats-table")));
        let width = map.seats.iter().map(|c| c.seat.chars().count()).max().unwrap_or(0).max(7);
        s += &format!("  {:>6}   ", "Hz");
        for c in &map.seats {
            s += &format!("{:>width$}  ", c.seat);
        }
        s += "\n";
        for r in differing {
            s += &format!("  {:>6}   ", hz(r.hz));
            for l in &r.levels {
                s += &format!("{l:>width$.1}  ");
            }
            s += "\n";
        }
    }
    if map.widest.is_some() || map.cannot_judge {
        s += "\n";
        for line in crate::domain::compare::wobble_lines() {
            s += &format!("  {}\n", paint.dim(&line));
        }
    }
    s += "\n";
    Ok(s)
}

/// What `sonostune compare` prints. Only reads saved files.
#[cfg(feature = "measure")]
pub(super) fn compare_text(store: &dyn crate::app::ports::CurveStore, files: Option<(PathBuf, PathBuf)>, room_only: bool, explain: bool, paint: &Paint) -> R<String> {
    use crate::app::compare::compare_saved;
    use crate::domain::compare::Which;

    let which = if room_only { Which::RoomOnly } else { Which::TrueplayOn };
    let c = compare_saved(store, files.as_ref().map(|(a, b)| (a.as_path(), b.as_path())), which)?;
    let name = |c: &crate::domain::measurement::Curve| match &c.file {
        Some(p) => p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        None => msg!("cli-compare-unnamed", when = c.when.to_string()),
    };
    let mut s = format!("\n  {}   {}\n\n", paint.bold(&msg!("cli-compare-title")), paint.dim(&which.describe()));
    for skip in &c.skipped {
        s += &format!("  {skip}\n");
    }
    if !c.skipped.is_empty() {
        s += "\n";
    }
    s += &format!("  {}\n  {}\n", msg!("cli-compare-before", name = name(&c.before)), msg!("cli-compare-after", name = name(&c.after)));
    if let Some(note) = &c.software_note {
        s += &format!("  {note}\n");
    }
    s += "\n";
    s += &format!("  {}\n", c.result.summary());
    let changed: Vec<_> = c.result.bands.iter().filter(|b| b.counts).collect();
    if !changed.is_empty() {
        s += "\n";
        for b in changed {
            let hz = if b.hz >= 1000.0 { format!("{:.1}k", b.hz / 1000.0) } else { format!("{:.0}", b.hz) };
            let way = if b.diff_db > 0.0 { msg!("cli-compare-louder") } else { msg!("cli-compare-quieter") };
            s += &format!("  {hz:>6} Hz  {:+5.1} dB  {way}  {}\n", b.diff_db, paint.dim(&msg!("cli-compare-wobble", db = format!("{:.1}", b.wobble_db))));
        }
    }
    s += "\n";
    if let Some(note) = c.result.overall_note() {
        s += &format!("  {note}\n");
    }
    if c.before.vol != c.after.vol {
        s += &format!("  {}\n", msg!("cli-compare-volumes", before = c.before.vol.to_string(), after = c.after.vol.to_string()));
    }
    // the long explanation is for when it is needed: something is marked, or something couldn't be judged
    let r = &c.result;
    if explain || r.bands.iter().any(|b| b.counts) || r.bands.is_empty() || r.judged < r.bands.len() {
        for line in crate::domain::compare::wobble_lines() {
            s += &format!("  {}\n", paint.dim(&line));
        }
    } else {
        s += &format!("  {}\n", paint.dim(&msg!("cli-compare-explain", command = "sonostune compare --explain")));
    }
    s += "\n";
    Ok(s)
}

/// What `sonostune suggest` prints.
#[cfg(feature = "measure")]
pub(super) fn suggest_text(o: &crate::app::suggest::Outcome, paint: &Paint) -> String {
    use crate::domain::suggest::Verdict;
    let mut s = format!("\n  {}\n\n  {}\n", paint.bold(&msg!("cli-suggest-title")), o.suggested.verdict.say());
    if let Some(old) = o.suggested.age_days.and_then(|d| crate::domain::suggest::age_note_for(&o.suggested.verdict, d, crate::domain::suggest::Surface::Command)) {
        s += &format!("  {old}\n");
    }
    if let Verdict::Try(t) = &o.suggested.verdict {
        s += &format!("  {}\n\n", paint.dim(&t.confidence()));
        match &o.tried {
            Some(done) => s += &format!("  {}\n", crate::app::suggest::tried_text(done)),
            None => s += &format!("  {}\n", msg!("cli-suggest-try", command = "sonostune suggest --try")),
        }
    }
    s + "\n"
}

/// The measurement as a terminal chart: cuts to the left, boosts to the right.
#[cfg(feature = "measure")]
pub(super) fn print_curve(c: &crate::domain::measurement::Curve, paint: &Paint) {
    let half = 22usize;
    let scale = 9.0;
    println!();
    let title = if c.change.is_trueplay() {
        msg!("cli-curve-title")
    } else {
        msg!("cli-curve-title-change", kind = c.change.kind_key(), name = c.change.setting.name(), first = c.change.shown(c.change.first), second = c.change.shown(c.change.second))
    };
    println!(
        "  {}   {}",
        paint.bold(&title),
        paint.dim(&msg!("cli-curve-legend", db = format!("{scale:.0}")))
    );
    println!();
    for b in c.bands.iter().step_by(2) {
        let d = c.shape(b);
        let d = if d.abs() < 0.05 { 0.0 } else { d }; // no "-0.0"
        let sig = b.significant(c.offset_db);
        let n = ((d.abs() / scale) * half as f64).round().min(half as f64) as usize;
        let blocks = if sig { "█" } else { "░" }.repeat(n);
        let blocks = if sig { paint.accent(&blocks) } else { paint.dim(&blocks) };
        let label = if b.hz >= 1000.0 { format!("{:.1}k", b.hz / 1000.0) } else { format!("{:.0}", b.hz) };
        let (l, r) = if d < 0.0 {
            (format!("{}{blocks}", " ".repeat(half - n)), " ".repeat(half))
        } else {
            (" ".repeat(half), format!("{blocks}{}", " ".repeat(half - n)))
        };
        let ci = if b.ci_db.is_finite() { format!("±{:.1}", b.ci_db) } else { String::new() };
        let mark = if sig { " " } else { "~" };
        let low = if b.snr_db < 6.0 { format!(" {}", paint.dim(&msg!("cli-curve-quiet"))) } else { String::new() };
        println!("  {label:>6} Hz {l}│{r} {mark}{d:+5.1} {}{low}", paint.dim(&format!("{ci:>5}")));
    }
    let sig = c.bands.iter().filter(|b| b.significant(c.offset_db)).count();
    println!();
    println!("  {}", msg!("cli-curve-summary", changed = (sig as i64), total = (c.bands.len() as i64), db = format!("{:.1}", c.typical_null_db())));
    println!("  {} {}", msg!("cli-curve-overall", db = format!("{:+.1}", c.offset_db)), paint.dim(&msg!("cli-curve-overall-note")));
    println!("  {}", msg!("cli-curve-run", pairs = (c.pairs as i64), secs = format!("{:.0}", c.secs), vol = c.vol.to_string(), mic = c.mic.as_str(), rate = c.mic_sr.to_string()));
    if let Some(p) = &c.file {
        println!("  {}", paint.dim(&msg!("cli-curve-numbers", file = p.display().to_string())));
    }
}
