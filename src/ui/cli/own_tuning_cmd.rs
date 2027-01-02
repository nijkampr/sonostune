//! `tuning send`, `tuning remove` and `tuning list`: our own room tuning. The work is in `app::own_tuning`; this only reads the
//! file, asks the question, listens for Ctrl-C and shows the result.

use super::*;
use crate::adapters::upnp::UpnpTuningLine;
use crate::app::own_tuning::{self as own, Removed, Replaces, Run, Sent, SendFailed, Source, WAITS};
use crate::app::ports::{OwnTunings, TuningLine};
use crate::domain::own_tuning::{Tuning, MAX_FILE};
use std::io::Read;

/// Read the file and parse it. The name is the file's name without its ending, unless the file says one.
pub(super) fn read_tuning(path: &Path) -> R<Tuning> {
    let shown = clean_text(&path.display().to_string());
    let cant = |why: String| Box::<dyn std::error::Error + Send + Sync>::from(msg!("own-cli-cant-read", file = shown.as_str(), why = why));
    let file = std::fs::File::open(path).map_err(|e| cant(e.to_string()))?;
    // one byte more than allowed, so a file that is too big is noticed without reading all of it
    let mut bytes = Vec::new();
    file.take(MAX_FILE as u64 + 1).read_to_end(&mut bytes).map_err(|e| cant(e.to_string()))?;
    let text = String::from_utf8(bytes).map_err(|_| cant(msg!("own-cli-not-text")))?;
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    Tuning::parse(&text, &stem)
}

/// Ctrl-C and stop signals only set the flag: a send stops at the next step and puts the speakers right, and the clean-up
/// is never cut short. A press while that goes on only says so.
fn stop_flag(removing: bool) -> R<Arc<AtomicBool>> {
    let stop = Arc::new(AtomicBool::new(false));
    let (flag, presses) = (stop.clone(), std::sync::atomic::AtomicU8::new(0));
    ctrlc::set_handler(move || {
        flag.store(true, Ordering::SeqCst);
        if removing {
            // a removal is never stopped: the flag is not looked at, and the person is told so
            say_err(&msg!("own-cli-remove-stopping"));
        } else if presses.fetch_add(1, Ordering::SeqCst) == 0 {
            say_err(&msg!("own-cli-stopping"));
        } else {
            say_err(&msg!("own-cli-still-going"));
        }
    })
    .map_err(|e| msg!("own-cli-no-ctrlc", why = e.to_string()))?;
    Ok(stop)
}

/// What the person is told before the question: what goes, and that it can't come back.
pub(super) fn warning(replaces: &Replaces, room: &str) -> String {
    match replaces {
        Replaces::Ours { number, name } => msg!("own-warn-replaces-ours", room = room, number = i64::from(*number), name = name.as_str()),
        Replaces::Other => msg!("own-warn-replaces-other", room = room),
    }
}

fn warning_remove(replaces: &Replaces, room: &str) -> String {
    match replaces {
        Replaces::Ours { number, name } => msg!("own-warn-removes-ours", room = room, number = i64::from(*number), name = name.as_str()),
        Replaces::Other => msg!("own-warn-removes-other", room = room),
    }
}

/// The result: the text for a person, or the line for `--json`.
pub(super) struct Done {
    pub text: String,
    pub json: String,
}

/// `tuning send`. With `yes` there is no question; `json` never asks and never prints anything but the answer.
pub(super) fn send_cmd(room: Option<&str>, file: Option<PathBuf>, number: Option<u32>, yes: bool, json: bool) -> R<Done> {
    // the file is read and checked before the network is asked anything
    let source = match (file, number) {
        (Some(path), None) => Source::New(read_tuning(&path)?),
        (None, Some(n)) => Source::Number(n),
        _ => return Err(msg!("own-cli-file-or-number", command = "sonostune tuning send <file>").into()),
    };
    let sp = speaker(room)?;
    let line = UpnpTuningLine::new(sp);
    let store = FileStore::open();
    send_with(&line, &store, source, yes, json, &mut std::io::stdin().lock(), std::io::stdin().is_terminal(), &|| stop_flag(false))
}

/// The steps of a send, with the line and the record as the caller gives them, so a test can run it all on fakes.
#[allow(clippy::too_many_arguments)]
pub(super) fn send_with(line: &dyn TuningLine, records: &dyn OwnTunings, source: Source, yes: bool, json: bool, input: &mut dyn std::io::BufRead, terminal: bool, stop: &dyn Fn() -> R<Arc<AtomicBool>>) -> R<Done> {
    let idle = AtomicBool::new(false);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let run = Run { line, records, stop: &idle, now, offset: crate::adapters::clock::local_offset(), waits: WAITS };
    let prepared = own::prepare(&run, source)?;
    let room = clean_text(&prepared.room.room);
    if !json {
        println!("{}", warning(&prepared.replaces, &room));
    }
    if !yes && !ask_from(&msg!("own-ask-send", name = clean_text(&prepared.tuning.name)), terminal && !json, input)? {
        return Ok(Done { text: msg!("own-cancelled"), json: json::ok(&msg!("own-cancelled")) });
    }
    // the flag is made only now: a Ctrl-C at the question ends the program as it always did, nothing has been written
    let flag = stop()?;
    let run = Run { stop: &flag, ..run };
    if !json {
        println!("{}", msg!("own-cli-sending", room = room.as_str()));
    }
    match prepared.go(&run) {
        Ok(sent) => Ok(done_sent(&room, &sent)),
        Err(e) => Err(match e.downcast::<SendFailed>() {
            Ok(failed) if json => Box::new(json::Structured(json::tuning_send_failed(&failed))),
            Ok(failed) => failed as Box<dyn std::error::Error + Send + Sync>,
            Err(other) => other,
        }),
    }
}

fn done_sent(room: &str, sent: &Sent) -> Done {
    Done { text: sent.text(), json: json::tuning_sent(room, sent) }
}

/// `tuning remove`.
pub(super) fn remove_cmd(room: Option<&str>, yes: bool, json: bool) -> R<Done> {
    let sp = speaker(room)?;
    let line = UpnpTuningLine::new(sp);
    let store = FileStore::open();
    remove_with(&line, &store, yes, json, &mut std::io::stdin().lock(), std::io::stdin().is_terminal(), &|| stop_flag(true))
}

pub(super) fn remove_with(line: &dyn TuningLine, records: &dyn OwnTunings, yes: bool, json: bool, input: &mut dyn std::io::BufRead, terminal: bool, stop: &dyn Fn() -> R<Arc<AtomicBool>>) -> R<Done> {
    let idle = AtomicBool::new(false);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let run = Run { line, records, stop: &idle, now, offset: crate::adapters::clock::local_offset(), waits: WAITS };
    let prepared = own::prepare_removal(&run)?;
    let room = clean_text(&prepared.room.room);
    if !json {
        println!("{}", warning_remove(&prepared.replaces, &room));
        if let Some(why) = &prepared.record_unread {
            println!("{}", msg!("own-record-unread", why = why.as_str()));
        }
    }
    if !yes && !ask_from(&msg!("own-ask-remove"), terminal && !json, input)? {
        return Ok(Done { text: msg!("own-cancelled"), json: json::ok(&msg!("own-cancelled")) });
    }
    // removing is never cut short, so the flag is made but not looked at
    let _ = stop()?;
    if !json {
        println!("{}", msg!("own-cli-removing", room = room.as_str()));
    }
    let removed = prepared.go(&run)?;
    finish_removal(&removed, json)
}

/// A removal that was not confirmed is a failure for a script, with the same fields.
fn finish_removal(removed: &Removed, json: bool) -> R<Done> {
    let done = Done { text: removed.text(), json: json::tuning_removed(removed) };
    match (removed.ok(), json) {
        (true, _) => Ok(done),
        (false, true) => Err(Box::new(json::Structured(done.json))),
        (false, false) => Err(Coded::boxed(Code::PartlyDone, done.text)),
    }
}

/// `tuning list`: asks no speaker. `--room` may also be the address or the id of a speaker, as for every command: the rooms we
/// kept (`house`) say which room that is.
pub(super) fn list_cmd(room: Option<&str>, store: &dyn OwnTunings, house: &[Player]) -> R<Done> {
    let wanted = room.map(|w| match find_room(house, w) {
        Found::One(p) => p.room.as_str(),
        _ => w,
    });
    let listed = own::list(store, wanted)?;
    Ok(Done { text: listed.text(crate::adapters::clock::local_offset()), json: json::tuning_list(&listed) })
}
