//! Playing files and playlists from this computer, saying things, and asking before a big change.

use super::*;

/// Play a folder or playlist file track after track. Reads "n" (next), "p"
/// (previous) and "q" (quit) from the keyboard; Ctrl-C stops it like it does
/// for a single file. Ends when the list does, or when something else starts
/// playing on the speaker.
pub(super) fn play_list(room: Option<&str>, path: &Path, shuffle: bool, paint: &Paint) -> R<()> {
    let seed = shuffle.then(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1));
    let found = playlist::load(path, seed)?;
    let (sp, lead) = playing_speaker(room)?;
    let shown = name_of(path);
    let count = found.tracks.len() as i64;
    let head = match lead.playing(&shown) {
        Some(together) => msg!("cli-list-to-play-group", count = count, together = together),
        None => msg!("cli-list-to-play", count = count, room = sp.player().room.as_str()),
    };
    println!("{head}{}", if shuffle { format!(" {}", msg!("cli-shuffled")) } else { String::new() });
    if let Some(left) = found.left_out() {
        println!("{left}");
    }
    let (mut list, first) = ListPlayer::start(&sp, &LocalServer, found.tracks, Instant::now())?;
    println!("{}", paint.dim(&msg!("cli-list-help")));
    let (tx, keys) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let mut step = first;
    loop {
        if let Some(said) = step.say() {
            println!("{said}");
        }
        if step.is_over() {
            return Ok(());
        }
        // wait up to a second for a key; the speaker is asked once per second
        let line = match keys.recv_timeout(Duration::from_secs(1)) {
            Ok(l) => Some(l),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                // no keyboard (input closed): keep playing the list
                std::thread::sleep(Duration::from_secs(1));
                None
            }
        };
        step = match line.as_deref().map(|l| l.trim().to_lowercase()) {
            None => list.poll(&sp, &LocalServer, Instant::now())?,
            Some(k) if k == "n" || k == "next" => list.next(&sp, &LocalServer, Instant::now())?,
            Some(k) if k == "p" || k == "prev" || k == "previous" => list.previous(&sp, &LocalServer, Instant::now())?,
            Some(k) if k == "q" || k == "quit" => list.quit(&sp)?,
            Some(k) if k.is_empty() => Step::Same,
            Some(_) => {
                println!("{}", paint.dim(&msg!("cli-list-help-short")));
                Step::Same
            }
        };
    }
}

/// `--next` goes with a favourite or a playlist only.
pub(super) fn next_needs_a_favourite() -> String {
    msg!("cli-next-needs", flag = "--next", example = "sonostune play --favourite 2 --next", add = "--add")
}

/// The options a web link can't be played with, by name, for the ones that were given.
pub(super) fn link_flags(queue: bool, add: bool, shuffle: bool, timing: bool, yes: bool) -> Vec<String> {
    [(queue, "--queue"), (add, "--add"), (shuffle, "--shuffle"), (timing, "--timing"), (yes, "--yes")].into_iter().filter(|(on, _)| *on).map(|(_, n)| n.to_string()).collect()
}

/// Play a web link (a station or a stream) on the room that leads its group. `used` are the options that were given with it:
/// a link takes none, and that is said before the speaker is asked anything. The speaker plays it from the internet, so the
/// command ends at once.
pub(super) fn play_web(room: Option<&str>, link: &str, used: &[String]) -> R<Placed> {
    if !used.is_empty() {
        return Err(msg!("cli-link-only", flags = list_comma(used), count = (used.len() as i64)).into());
    }
    // checked before the speaker is asked anything
    let ready = web::prepare(&WebLinks, link)?;
    let (sp, lead) = playing_speaker(room)?;
    web_start(&sp, &lead, &ready)
}

/// Start a checked link on `sp`, the room that leads its group.
pub(super) fn web_start(sp: &dyn Speaker, lead: &Lead, ready: &web::Ready) -> R<Placed> {
    web::start(sp, ready)?;
    let message = lead.playing(&ready.title).unwrap_or_else(|| msg!("cli-playing-on", title = ready.title.as_str(), room = sp.player().room.as_str()));
    Ok(Placed::new(&sp.player().room, message).title(&ready.title).then_say(msg!("cli-web-hint", command = "sonostune pause")))
}

/// What to say when a question needs a yes and nobody is at the keyboard.
pub(super) fn needs_yes() -> String {
    msg!("cli-needs-yes")
}

/// Ask a yes or no question on the terminal. Anything but yes is a no. With no terminal (a script, a
/// pipe, cron) it is an error instead, so a script never reads "nothing changed" as success.
pub(super) fn ask(question: &str) -> R<bool> {
    ask_from(question, std::io::stdin().is_terminal(), &mut std::io::stdin().lock())
}

/// Before a command interrupts what plays: when it is a session from another app (the Spotify app, AirPlay) that
/// sonostune can't put back, ask on the terminal, one question for each room. `--anyway` says yes up front. With nobody to
/// ask (a script, a pipe, `--json`) it is the `cant_put_back` error instead, with nothing changed. False: the answer was no.
pub(super) fn go_on_from(found: &[CantPutBack], anyway: bool, terminal: bool, input: &mut dyn std::io::BufRead) -> R<bool> {
    let Some(first) = found.first().filter(|_| !anyway) else { return Ok(true) };
    if !terminal {
        return Err(if found.len() > 1 { Box::new(crate::app::session::CantPutBackMany(found.to_vec())) } else { Box::new(first.clone()) });
    }
    for c in found {
        if !ask_from(&c.question(), true, input)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// [go_on_from] on the real terminal. `json` never asks.
pub(super) fn go_on(found: &[CantPutBack], anyway: bool, json: bool) -> R<bool> {
    go_on_from(found, anyway, !json && std::io::stdin().is_terminal(), &mut std::io::stdin().lock())
}

pub(super) fn ask_from(question: &str, terminal: bool, input: &mut dyn std::io::BufRead) -> R<bool> {
    if !terminal {
        return Err(Coded::boxed(Code::NeedsYes, needs_yes()));
    }
    print!("{question} ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    Ok(input.read_line(&mut line).is_ok() && queue::answered_yes(&line))
}

/// Put a folder, a playlist or one song in the speaker's own queue, then keep
/// serving the files until the queue has moved on to something else, q and
/// Enter, or Ctrl-C. Ctrl-C ends the program and with it the serving; the
/// speaker is left as it is.
pub(super) fn queue_list(room: Option<&str>, path: &Path, shuffle: bool, mode: Mode, yes: bool, paint: &Paint) -> R<()> {
    let seed = shuffle.then(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1));
    let found = if path.is_file() && is_audio(path) {
        Listing { tracks: vec![path.to_path_buf()], ..Default::default() }
    } else {
        playlist::load(path, seed)?
    };
    let (sp, lead) = playing_speaker(room)?;
    println!("{}{}", msg!("cli-queue-to-load", count = (found.tracks.len() as i64), room = sp.player().room.as_str()), if shuffle { format!(" {}", msg!("cli-shuffled")) } else { String::new() });
    if let Some(line) = lead.queue().or_else(|| lead.playing(&name_of(path))) {
        println!("{line}");
    }
    if let Some(left) = found.left_out() {
        println!("{left}");
    }
    if let Some(replacing) = queue::prepare(&sp, mode, yes)? {
        if !ask(&replacing.question())? {
            nothing_changed();
            return Ok(());
        }
    }
    let mut list = queue::load(&sp, &LocalServer, &FileTags, &found.tracks, mode)?;
    println!("{}", list.started());
    println!("{}", paint.dim(&queue::keep_open()));
    let (tx, keys) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    loop {
        let line = match keys.recv_timeout(Duration::from_secs(1)) {
            Ok(l) => Some(l),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                // no keyboard (input closed): keep serving
                std::thread::sleep(Duration::from_secs(1));
                None
            }
        };
        let step = match line.as_deref().map(|l| l.trim().to_lowercase()) {
            None => list.poll(&sp)?,
            Some(k) if k == "q" || k == "quit" => list.quit(&sp)?,
            Some(k) if k.is_empty() => QStep::Same,
            Some(_) => {
                println!("{}", paint.dim(&msg!("cli-queue-help")));
                QStep::Same
            }
        };
        if let Some(said) = list.say(&step) {
            println!("{said}");
        }
        if step.is_over() {
            return Ok(());
        }
    }
}

/// Keep serving until Ctrl-C.
pub(super) fn hold(_served: &dyn Served) -> ! {
    loop {
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// What an announcement plays.
pub(super) enum Heard {
    File(PathBuf),
    Words(String),
}

/// \`say\` and \`announce\`: play it in this room (through the room that leads its group) or in every room, and put
/// everything back. Ctrl-C stops it early, and everything is put back then too. \`json\` keeps stdout clean.
pub(super) fn announced(room: Option<&str>, all: bool, volume: Option<i64>, what: Heard, anyway: bool, json: bool) -> R<announce::Report> {
    if all && room.is_some() {
        return Err(msg!("cli-all-and-room").into());
    }
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let presses = std::sync::atomic::AtomicU8::new(0);
    // Ctrl-C, and also SIGTERM and SIGHUP: the first ends the announcement and puts everything back, a third quits at once
    if let Err(e) = ctrlc::set_handler(move || match stop_signal(&flag, &presses) {
        Signal::Stopping | Signal::Waiting => say_err(&msg!("cli-announce-stopping")),
        Signal::Quit => {
            say_err(&msg!("cli-announce-quitting", command = "sonostune recover"));
            std::process::exit(130);
        }
    }) {
        return Err(msg!("cli-auto-no-ctrlc", why = e.to_string()).into());
    }
    let speakers: Vec<UpnpSpeaker> = if all { found_rooms()?.into_iter().map(UpnpSpeaker::new).collect() } else { vec![playing_speaker(room)?.0] };
    let rooms: Vec<&dyn QueueSpeaker> = speakers.iter().map(|s| s as &dyn QueueSpeaker).collect();
    // before the voice is made or anything plays: a session from another app can't be put back
    let found = announce::cant_put_back(&rooms);
    if !go_on(&found, anyway, json)? {
        return Ok(announce::Report { declined: true, ..announce::Report::default() });
    }
    let (store, o) = (FileStore::open(), announce::Options { anyway: anyway || !found.is_empty(), ..announce::Options::new(volume, &stop) });
    let report = match what {
        Heard::File(file) => announce::announce(&rooms, &LocalServer, &store, &file, &o),
        Heard::Words(words) => {
            // the folder for the sound file goes when we leave, whichever way
            let tmp = Scratch::new()?;
            announce::say(&SystemVoice, &tmp.0, &words, &rooms, &LocalServer, &store, &o)?
        }
    };
    Ok(report)
}

/// What an announcement says in plain words, and a failing exit code when it did not play or something is not back.
pub(super) fn announce_done(report: &announce::Report) -> R<()> {
    if report.declined {
        nothing_changed();
        return Ok(());
    }
    let text = report.text();
    if !text.is_empty() {
        println!("{text}");
    }
    if report.stopped {
        println!("{}", msg!("cli-announce-stopped"));
    }
    match report.any_failed() {
        false => Ok(()),
        true => Err(msg!("announce-some-failed").into()),
    }
}

/// \`--json\` for \`say\` and \`announce\`: the fields of the report, and a failing exit code when it did not play or
/// something is not back.
pub(super) fn json_announced(room: Option<&str>, all: bool, volume: Option<i64>, what: Heard, anyway: bool) -> R<String> {
    let report = announced(room, all, volume, what, anyway, true)?;
    let line = json::announce(&report);
    if report.any_failed() {
        return Err(Box::new(json::Structured(line)));
    }
    Ok(line)
}
