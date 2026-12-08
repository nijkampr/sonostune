//! Live changes from the speaker.

use super::*;

/// What a stop signal means for `auto`.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Signal {
    /// The first one: stop, and put the sound back.
    Stopping,
    /// Another while that is going on.
    Waiting,
    /// Too impatient: leave without putting it back.
    Quit,
}

/// A stop signal arrived: set the flag the loop watches and say what comes next.
pub(super) fn stop_signal(stop: &AtomicBool, presses: &std::sync::atomic::AtomicU8) -> Signal {
    stop.store(true, Ordering::SeqCst);
    match presses.fetch_add(1, Ordering::SeqCst) {
        0 => Signal::Stopping,
        1 => Signal::Waiting,
        _ => Signal::Quit,
    }
}

/// What an `events` change says, for a person.
pub(super) fn change_text(c: &Change) -> String {
    match c {
        Change::Volume(v) => msg!("cli-events-volume", value = v.to_string()),
        Change::Muted(true) => msg!("cli-events-muted"),
        Change::Muted(false) => msg!("cli-events-unmuted"),
        Change::State(p) => msg!("cli-events-state", state = p.word()),
        Change::Track { title, artist, .. } => {
            let track = [title.as_str(), artist.as_str()].iter().filter(|t| !t.is_empty()).copied().collect::<Vec<_>>().join(" - ");
            if track.is_empty() { msg!("cli-events-track-none") } else { msg!("cli-events-track", track = track) }
        }
        Change::Source(s) => msg!("cli-events-source", source = s.word()),
        Change::Group(rooms) if rooms.is_empty() => msg!("cli-events-group-none"),
        Change::Group(rooms) => msg!("cli-events-group", rooms = rooms.join(", ")),
        Change::Format(f) => msg!("cli-events-format", format = f.name()),
        Change::Reachable(false) => msg!("events-unreachable"),
        Change::Reachable(true) => msg!("events-reachable"),
    }
}

/// `events`: say each change until Ctrl-C. Reads only; nothing on the speaker changes. In JSON mode stdout holds
/// nothing but the JSON lines (the note about live updates goes to stderr). Every line is flushed at once. A
/// closed pipe (`| head -1`) or a signal ends it with exit code 0 after telling the speaker we are done.
pub(super) fn events_cmd(room: Option<&str>, json: bool, initial: bool) -> R<()> {
    let sp = speaker(room)?;
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let presses = std::sync::atomic::AtomicU8::new(0);
    // Ctrl-C, and also SIGTERM and SIGHUP (the terminal closed): the speaker is told we are done before it ends.
    // A second press quits at once; the speaker's subscription then lapses on its own.
    if let Err(e) = ctrlc::set_handler(move || match stop_signal(&flag, &presses) {
        Signal::Stopping | Signal::Waiting => say_err(&msg!("cli-events-stopping")),
        Signal::Quit => {
            say_err(&msg!("cli-events-quitting"));
            std::process::exit(130);
        }
    }) {
        return Err(msg!("cli-auto-no-ctrlc", why = e.to_string()).into());
    }
    let name = sp.player().room.clone();
    if !json && !try_say_line(&msg!("cli-events-start", room = clean_text(&name))) {
        return Ok(());
    }
    let t0 = Instant::now();
    let prefix = ours(&sp);
    let mut watcher = Watcher::start_with(Arc::new(UpnpEvents::new(&sp.player().address)), SystemClock::new(), stop.clone());
    let plan = events::Plan { tick: Duration::from_millis(250), fast: Duration::from_secs(2), gap: Duration::from_millis(250), initial };
    events::run(
        &sp,
        prefix.as_deref(),
        &mut watcher,
        &stop,
        plan,
        &mut |c, first| {
            if json {
                // a script reads the line; a person watching stderr gets the words, with what to check
                if matches!(c, Change::Reachable(_)) {
                    say_err(&change_text(c));
                }
                let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                try_say_line(&json::event(&name, at, c, first))
            } else if first {
                try_say_line(&format!("  {}", msg!("cli-events-initial", what = change_text(c))))
            } else {
                let s = t0.elapsed().as_secs();
                try_say_line(&format!("  {}", msg!("cli-events-line", time = format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60), what = change_text(c))))
            }
        },
        &mut |note| say_err(&note),
    )
}

/// A line on stderr. A closed stderr is nobody's problem here: no panic, and the run goes on.
pub(super) fn say_err(line: &str) {
    let _ = writeln!(std::io::stderr(), "{line}");
}
